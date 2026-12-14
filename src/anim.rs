//! Vector animations made with Glaxnimate (".rawr" files, used by Shotcut projects).
//! The file is JSON: compositions of layers and groups holding shapes (rectangles, ellipses,
//! polygons/stars, bezier paths) painted by fills and strokes, with animatable properties.
//! A fill or stroke paints, at its own place in the stacking order, every shape listed after it
//! in the same group (sub-groups included).

use image::RgbaImage;
use serde_json::Value;
use std::path::Path;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub struct Animation {
    doc: Value,
    pub width: f64,
    pub height: f64,
    pub fps: f64,
    pub first: f64,
    pub last: f64,
}

impl Animation {
    pub fn load(path: &Path) -> Result<Animation, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("fichier illisible ({e})"))?;
        Self::from_json(&text)
    }

    pub fn from_json(text: &str) -> Result<Animation, String> {
        let doc: Value = serde_json::from_str(text).map_err(|_| "animation illisible (format Glaxnimate attendu)".to_string())?;
        let main = doc["assets"]["compositions"]["values"].get(0).ok_or("animation vide")?;
        let num = |v: &Value, d: f64| v.as_f64().unwrap_or(d);
        let anim = Animation {
            width: num(&main["width"], 1920.0).max(1.0),
            height: num(&main["height"], 1080.0).max(1.0),
            fps: num(&main["fps"], 60.0).max(1.0),
            first: num(&main["animation"]["first_frame"], 0.0),
            last: num(&main["animation"]["last_frame"], 180.0),
            doc,
        };
        Ok(anim)
    }

    pub fn duration(&self) -> f64 {
        ((self.last - self.first) / self.fps).max(1.0 / self.fps)
    }

    /// Draw the picture at `t` seconds (looping) on a transparent `w`×`h` picture.
    pub fn render(&self, t: f64, w: u32, h: u32) -> RgbaImage {
        let (w, h) = (w.max(1), h.max(1));
        let Some(mut pm) = Pixmap::new(w, h) else { return RgbaImage::new(w, h) };
        let span = (self.last - self.first).max(1.0);
        let frame = self.first + (t.max(0.0) * self.fps).rem_euclid(span);
        let s = (w as f64 / self.width).min(h as f64 / self.height) as f32;
        let ox = (w as f32 - self.width as f32 * s) * 0.5;
        let oy = (h as f32 - self.height as f32 * s) * 0.5;
        let base = Transform::from_row(s, 0.0, 0.0, s, ox, oy);
        if let Some(main) = self.doc["assets"]["compositions"]["values"].get(0) {
            if let Some(shapes) = main["shapes"].as_array() {
                self.draw(shapes, frame, base, 1.0, &mut pm, 0);
            }
        }
        let mut out = RgbaImage::new(w, h);
        for (dst, src) in out.pixels_mut().zip(pm.pixels()) {
            let c = src.demultiply();
            *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
        }
        out
    }

    fn draw(&self, shapes: &[Value], frame: f64, xf: Transform, opacity: f32, pm: &mut Pixmap, depth: u32) {
        if depth > 16 {
            return;
        }
        for (i, s) in shapes.iter().enumerate() {
            if s["visible"].as_bool() == Some(false) {
                continue;
            }
            match s["__type__"].as_str().unwrap_or("") {
                "Group" | "Layer" => {
                    if s["__type__"] == "Layer" && (s["render"].as_bool() == Some(false) || !in_range(&s["animation"], frame)) {
                        continue;
                    }
                    let op = opacity * prop_f(&s["opacity"], frame, 1.0) as f32;
                    if let Some(children) = s["shapes"].as_array() {
                        self.draw(children, frame, xf.pre_concat(transform(&s["transform"], frame)), op, pm, depth + 1);
                    }
                }
                "PreCompLayer" => {
                    let uuid = s["composition"].as_str().unwrap_or("");
                    let comp = self.doc["assets"]["compositions"]["values"].as_array().and_then(|v| v.iter().find(|c| c["uuid"].as_str() == Some(uuid)));
                    if let Some(comp) = comp {
                        let start = s["timing"]["start_time"].as_f64().unwrap_or(0.0);
                        let stretch = s["timing"]["stretch"].as_f64().unwrap_or(1.0).max(1e-6);
                        let local = (frame - start) / stretch;
                        let op = opacity * prop_f(&s["opacity"], frame, 1.0) as f32;
                        if let Some(children) = comp["shapes"].as_array() {
                            self.draw(children, local, xf.pre_concat(transform(&s["transform"], frame)), op, pm, depth + 1);
                        }
                    }
                }
                "Fill" | "Stroke" => {
                    let mut pb = PathBuilder::new();
                    collect(&shapes[i + 1..], frame, Transform::identity(), &mut pb, 0);
                    let Some(path) = pb.finish() else { continue };
                    let color = self.color_of(s, frame);
                    let alpha = (color[3] as f32 / 255.0) * opacity * prop_f(&s["opacity"], frame, 1.0) as f32;
                    let mut paint = Paint::default();
                    paint.anti_alias = true;
                    paint.set_color_rgba8(color[0], color[1], color[2], (alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
                    if s["__type__"] == "Fill" {
                        let rule = if s["fill_rule"].as_str() == Some("EvenOdd") { FillRule::EvenOdd } else { FillRule::Winding };
                        pm.fill_path(&path, &paint, rule, xf, None);
                    } else {
                        let width = prop_f(&s["width"], frame, 1.0) as f32;
                        if width <= 0.0 {
                            continue;
                        }
                        let stroke = Stroke {
                            width,
                            miter_limit: (s["miter_limit"].as_f64().unwrap_or(4.0) as f32).max(1.0),
                            line_cap: match s["cap"].as_str() {
                                Some("RoundCap") => LineCap::Round,
                                Some("SquareCap") => LineCap::Square,
                                _ => LineCap::Butt,
                            },
                            line_join: match s["join"].as_str() {
                                Some("RoundJoin") => LineJoin::Round,
                                Some("BevelJoin") => LineJoin::Bevel,
                                _ => LineJoin::Miter,
                            },
                            dash: None,
                        };
                        pm.stroke_path(&path, &paint, &stroke, xf, None);
                    }
                }
                _ => {}
            }
        }
    }

    /// The colour of a fill or stroke; a named colour of the document ("use") wins.
    fn color_of(&self, s: &Value, frame: f64) -> [u8; 4] {
        if let Some(uuid) = s["use"].as_str() {
            if let Some(named) = self.doc["assets"]["colors"]["values"].as_array().and_then(|v| v.iter().find(|c| c["uuid"].as_str() == Some(uuid))) {
                if let Some(c) = prop(&named["color"], frame).as_str().and_then(parse_color) {
                    return c;
                }
            }
            // A gradient: use its first colour stop.
            for g in self.doc["assets"]["gradients"]["values"].as_array().into_iter().flatten() {
                if g["uuid"].as_str() == Some(uuid) {
                    let cuuid = g["colors"].as_str().unwrap_or("");
                    for gc in self.doc["assets"]["gradient_colors"]["values"].as_array().into_iter().flatten() {
                        if gc["uuid"].as_str() == Some(cuuid) {
                            let stops = prop(&gc["colors"], frame);
                            if let Some(c) = stops.as_array().and_then(|a| a.first()).and_then(|st| st["color"].as_str().or(st[1].as_str())).and_then(parse_color) {
                                return c;
                            }
                        }
                    }
                }
            }
        }
        prop(&s["color"], frame).as_str().and_then(parse_color).unwrap_or([0, 0, 0, 255])
    }
}

fn in_range(anim: &Value, frame: f64) -> bool {
    match (anim["first_frame"].as_f64(), anim["last_frame"].as_f64()) {
        (Some(a), Some(b)) => frame >= a && frame <= b,
        _ => true,
    }
}

/// Glaxnimate colours: "#rrggbb" or "#aarrggbb".
fn parse_color(s: &str) -> Option<[u8; 4]> {
    let h = s.trim().trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        8 => Some([byte(2)?, byte(4)?, byte(6)?, byte(0)?]),
        _ => None,
    }
}

/// The value of an animatable property at `frame` (keyframes are blended linearly).
fn prop(p: &Value, frame: f64) -> Value {
    if let Some(kfs) = p["keyframes"].as_array() {
        if kfs.is_empty() {
            return p["value"].clone();
        }
        let time = |k: &Value| k["time"].as_f64().unwrap_or(0.0);
        if frame <= time(&kfs[0]) {
            return kfs[0]["value"].clone();
        }
        for pair in kfs.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let (ta, tb) = (time(a), time(b));
            if frame >= ta && frame <= tb {
                if a["transition"]["hold"].as_bool() == Some(true) || tb <= ta {
                    return a["value"].clone();
                }
                return lerp(&a["value"], &b["value"], (frame - ta) / (tb - ta));
            }
        }
        return kfs[kfs.len() - 1]["value"].clone();
    }
    p["value"].clone()
}

fn lerp(a: &Value, b: &Value, f: f64) -> Value {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            serde_json::json!(x + (y - x) * f)
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut o = x.clone();
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    o.insert(k.clone(), lerp(v, w, f));
                }
            }
            Value::Object(o)
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => Value::Array(x.iter().zip(y).map(|(v, w)| lerp(v, w, f)).collect()),
        (Value::String(x), Value::String(y)) => match (parse_color(x), parse_color(y)) {
            (Some(c), Some(d)) => {
                let m = |i: usize| (c[i] as f64 + (d[i] as f64 - c[i] as f64) * f).round() as u8;
                Value::String(format!("#{:02x}{:02x}{:02x}{:02x}", m(3), m(0), m(1), m(2)))
            }
            _ => a.clone(),
        },
        _ => if f < 0.5 { a.clone() } else { b.clone() },
    }
}

fn prop_f(p: &Value, frame: f64, default: f64) -> f64 {
    prop(p, frame).as_f64().unwrap_or(default)
}

fn prop_xy(p: &Value, frame: f64, kx: &str, ky: &str, default: (f64, f64)) -> (f64, f64) {
    let v = prop(p, frame);
    (v[kx].as_f64().unwrap_or(default.0), v[ky].as_f64().unwrap_or(default.1))
}

/// position · rotation · scale · (−anchor)
fn transform(t: &Value, frame: f64) -> Transform {
    if t.is_null() {
        return Transform::identity();
    }
    let (px, py) = prop_xy(&t["position"], frame, "x", "y", (0.0, 0.0));
    let (ax, ay) = prop_xy(&t["anchor_point"], frame, "x", "y", (0.0, 0.0));
    let (sx, sy) = prop_xy(&t["scale"], frame, "x", "y", (1.0, 1.0));
    let rot = prop_f(&t["rotation"], frame, 0.0) as f32;
    Transform::from_translate(px as f32, py as f32)
        .pre_concat(Transform::from_rotate(rot))
        .pre_concat(Transform::from_scale(sx as f32, sy as f32))
        .pre_concat(Transform::from_translate(-ax as f32, -ay as f32))
}

fn map(t: &Transform, x: f64, y: f64) -> (f32, f32) {
    let (x, y) = (x as f32, y as f32);
    (t.sx * x + t.kx * y + t.tx, t.ky * x + t.sy * y + t.ty)
}

/// Add the outlines of `shapes` (and of their sub-groups) to `pb`, in the styler's space.
fn collect(shapes: &[Value], frame: f64, rel: Transform, pb: &mut PathBuilder, depth: u32) {
    if depth > 16 {
        return;
    }
    for s in shapes {
        if s["visible"].as_bool() == Some(false) {
            continue;
        }
        match s["__type__"].as_str().unwrap_or("") {
            "Group" | "Layer" => {
                if let Some(children) = s["shapes"].as_array() {
                    collect(children, frame, rel.pre_concat(transform(&s["transform"], frame)), pb, depth + 1);
                }
            }
            "Rect" => {
                let (cx, cy) = prop_xy(&s["position"], frame, "x", "y", (0.0, 0.0));
                let (w, h) = prop_xy(&s["size"], frame, "width", "height", (0.0, 0.0));
                let r = prop_f(&s["rounded"], frame, 0.0).clamp(0.0, w.min(h) * 0.5);
                rounded_rect(pb, &rel, cx - w * 0.5, cy - h * 0.5, w, h, r);
            }
            "Ellipse" => {
                let (cx, cy) = prop_xy(&s["position"], frame, "x", "y", (0.0, 0.0));
                let (w, h) = prop_xy(&s["size"], frame, "width", "height", (0.0, 0.0));
                ellipse(pb, &rel, cx, cy, w * 0.5, h * 0.5);
            }
            "PolyStar" => {
                let (cx, cy) = prop_xy(&s["position"], frame, "x", "y", (0.0, 0.0));
                let n = prop_f(&s["points"], frame, 5.0).round().max(3.0) as usize;
                let outer = prop_f(&s["outer_radius"], frame, 0.0);
                let inner = prop_f(&s["inner_radius"], frame, 0.0);
                let star = s["type"].as_str() != Some("Polygon");
                let start = (prop_f(&s["angle"], frame, 0.0) - 90.0).to_radians();
                let steps = if star { n * 2 } else { n };
                let step = std::f64::consts::TAU / steps as f64;
                for k in 0..steps {
                    let r = if star && k % 2 == 1 { inner } else { outer };
                    let a = start + step * k as f64;
                    let (x, y) = map(&rel, cx + r * a.cos(), cy + r * a.sin());
                    if k == 0 {
                        pb.move_to(x, y);
                    } else {
                        pb.line_to(x, y);
                    }
                }
                pb.close();
            }
            "Path" => {
                let shape = prop(&s["shape"], frame);
                let pts = shape["points"].as_array().cloned().unwrap_or_default();
                if pts.len() < 2 {
                    continue;
                }
                let xy = |v: &Value| (v["x"].as_f64().unwrap_or(0.0), v["y"].as_f64().unwrap_or(0.0));
                let (x0, y0) = map(&rel, xy(&pts[0]["pos"]).0, xy(&pts[0]["pos"]).1);
                pb.move_to(x0, y0);
                let closed = shape["closed"].as_bool().unwrap_or(false);
                let count = if closed { pts.len() } else { pts.len() - 1 };
                for k in 0..count {
                    let a = &pts[k];
                    let b = &pts[(k + 1) % pts.len()];
                    let (c1x, c1y) = map(&rel, xy(&a["tan_out"]).0, xy(&a["tan_out"]).1);
                    let (c2x, c2y) = map(&rel, xy(&b["tan_in"]).0, xy(&b["tan_in"]).1);
                    let (ex, ey) = map(&rel, xy(&b["pos"]).0, xy(&b["pos"]).1);
                    pb.cubic_to(c1x, c1y, c2x, c2y, ex, ey);
                }
                if closed {
                    pb.close();
                }
            }
            _ => {}
        }
    }
}

const K: f64 = 0.552_284_75;

fn ellipse(pb: &mut PathBuilder, t: &Transform, cx: f64, cy: f64, rx: f64, ry: f64) {
    let p = |x: f64, y: f64| map(t, x, y);
    let (x, y) = p(cx + rx, cy);
    pb.move_to(x, y);
    let quads = [
        ((cx + rx, cy + ry * K), (cx + rx * K, cy + ry), (cx, cy + ry)),
        ((cx - rx * K, cy + ry), (cx - rx, cy + ry * K), (cx - rx, cy)),
        ((cx - rx, cy - ry * K), (cx - rx * K, cy - ry), (cx, cy - ry)),
        ((cx + rx * K, cy - ry), (cx + rx, cy - ry * K), (cx + rx, cy)),
    ];
    for (a, b, c) in quads {
        let (a, b, c) = (p(a.0, a.1), p(b.0, b.1), p(c.0, c.1));
        pb.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
    }
    pb.close();
}

fn rounded_rect(pb: &mut PathBuilder, t: &Transform, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let p = |x: f64, y: f64| map(t, x, y);
    if r <= 0.0 {
        let pts = [p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)];
        pb.move_to(pts[0].0, pts[0].1);
        for q in &pts[1..] {
            pb.line_to(q.0, q.1);
        }
        pb.close();
        return;
    }
    let k = r * (1.0 - K);
    let start = p(x + r, y);
    pb.move_to(start.0, start.1);
    let segs = [
        ((x + w - r, y), (x + w - k, y), (x + w, y + k), (x + w, y + r)),
        ((x + w, y + h - r), (x + w, y + h - k), (x + w - k, y + h), (x + w - r, y + h)),
        ((x + r, y + h), (x + k, y + h), (x, y + h - k), (x, y + h - r)),
        ((x, y + r), (x, y + k), (x + k, y), (x + r, y)),
    ];
    for (l, c1, c2, e) in segs {
        let (l, c1, c2, e) = (p(l.0, l.1), p(c1.0, c1.1), p(c2.0, c2.1), p(e.0, e.1));
        pb.line_to(l.0, l.1);
        pb.cubic_to(c1.0, c1.1, c2.0, c2.1, e.0, e.1);
    }
    pb.close();
}
