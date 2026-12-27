//! The program's icon, drawn from simple shapes: an orange film reel with a waving film strip
//! on a deep blue rounded square. The same drawing gives the window icon and the icon files
//! used by the installers (written by the `make_icon_files` test).

use image::RgbaImage;
use tiny_skia::{Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, Shader, SpreadMode, Stroke, Transform};

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let k = 0.5523 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn circle(cx: f32, cy: f32, r: f32) -> Option<tiny_skia::Path> {
    PathBuilder::from_circle(cx, cy, r)
}

fn solid(r: u8, g: u8, b: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    p.set_color_rgba8(r, g, b, 255);
    p
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    p.set_color_rgba8(r, g, b, a);
    p
}

/// Point and direction of a cubic curve at `t`.
fn bezier(p: [(f32, f32); 4], t: f32) -> ((f32, f32), (f32, f32)) {
    let u = 1.0 - t;
    let x = u * u * u * p[0].0 + 3.0 * u * u * t * p[1].0 + 3.0 * u * t * t * p[2].0 + t * t * t * p[3].0;
    let y = u * u * u * p[0].1 + 3.0 * u * u * t * p[1].1 + 3.0 * u * t * t * p[2].1 + t * t * t * p[3].1;
    let dx = 3.0 * u * u * (p[1].0 - p[0].0) + 6.0 * u * t * (p[2].0 - p[1].0) + 3.0 * t * t * (p[3].0 - p[2].0);
    let dy = 3.0 * u * u * (p[1].1 - p[0].1) + 6.0 * u * t * (p[2].1 - p[1].1) + 3.0 * t * t * (p[3].1 - p[2].1);
    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
    ((x, y), (dx / l, dy / l))
}

/// The icon at `size`×`size` pixels.
pub fn draw(size: u32) -> RgbaImage {
    let mut pm = Pixmap::new(size, size).expect("icon size");
    let s = size as f32;
    let id = Transform::identity();
    let small = size <= 32;
    // Background: deep blue rounded square with a soft vertical gradient.
    let m = s * 0.04;
    let bg = rounded_rect(m, m, s - 2.0 * m, s - 2.0 * m, s * 0.22);
    let mut mask = tiny_skia::Mask::new(size, size);
    if let (Some(bg), Some(mask)) = (&bg, mask.as_mut()) {
        let mut p = Paint::default();
        p.anti_alias = true;
        p.shader = LinearGradient::new(
            Point::from_xy(0.0, m),
            Point::from_xy(0.0, s - m),
            vec![GradientStop::new(0.0, Color::from_rgba8(44, 62, 120, 255)), GradientStop::new(1.0, Color::from_rgba8(16, 21, 40, 255))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(Color::from_rgba8(30, 40, 70, 255)));
        pm.fill_path(bg, &p, FillRule::Winding, id, None);
        mask.fill_path(bg, FillRule::Winding, true, id);
    }
    let mask = mask.as_ref();
    let (cx, cy, r) = (s * 0.43, s * 0.43, s * 0.29);
    // A glow behind the reel.
    if let Some(glow) = circle(cx, cy, r * 1.7) {
        let mut p = Paint::default();
        p.anti_alias = true;
        if let Some(sh) = tiny_skia::RadialGradient::new(
            Point::from_xy(cx, cy),
            Point::from_xy(cx, cy),
            r * 1.7,
            vec![GradientStop::new(0.0, Color::from_rgba8(110, 150, 255, 70)), GradientStop::new(1.0, Color::from_rgba8(110, 150, 255, 0))],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            p.shader = sh;
            pm.fill_path(&glow, &p, FillRule::Winding, id, mask);
        }
    }
    // The film strip: leaves the bottom of the reel and waves out of the picture, bottom right.
    let strip_w = s * 0.17;
    // Its start stays hidden under the reel (the strip's lower edge follows the reel's bottom).
    let y0 = cy + r - strip_w * 0.62;
    let curve = [(cx - r * 0.1, y0), (cx + r * 1.0, y0), (s * 0.66, s * 0.98), (s * 1.04, s * 0.72)];
    let mut pb = PathBuilder::new();
    pb.move_to(curve[0].0, curve[0].1);
    pb.cubic_to(curve[1].0, curve[1].1, curve[2].0, curve[2].1, curve[3].0, curve[3].1);
    if let Some(path) = pb.finish() {
        let edge = Stroke { width: strip_w + s * 0.02, line_cap: tiny_skia::LineCap::Butt, ..Default::default() };
        pm.stroke_path(&path, &solid(12, 16, 30), &edge, id, mask);
        let body = Stroke { width: strip_w, line_cap: tiny_skia::LineCap::Butt, ..Default::default() };
        pm.stroke_path(&path, &solid(246, 234, 214), &body, id, mask);
        // Pictures along the strip, and perforations on both sides.
        let mut pts = Vec::new();
        let mut len = 0.0;
        let mut last = bezier(curve, 0.0).0;
        for i in 0..=400 {
            let (p, d) = bezier(curve, i as f32 / 400.0);
            len += ((p.0 - last.0).powi(2) + (p.1 - last.1).powi(2)).sqrt();
            last = p;
            pts.push((len, p, d));
        }
        let hole = s * 0.028;
        let step = s * if small { 0.09 } else { 0.06 };
        let frame = step * 2.0;
        let mut at = r * 0.75;
        let mut k = 0;
        while at < len {
            let Some(&(_, p, d)) = pts.iter().find(|q| q.0 >= at) else { break };
            let angle = d.1.atan2(d.0).to_degrees();
            let place = Transform::from_rotate_at(angle, 0.0, 0.0).post_translate(p.0, p.1);
            if !small {
                for side in [-1.0f32, 1.0] {
                    if let Some(h) = rounded_rect(-hole * 0.5, side * strip_w * 0.36 - hole * 0.5, hole, hole, hole * 0.3) {
                        pm.fill_path(&h, &solid(24, 32, 62), FillRule::Winding, place, mask);
                    }
                }
            }
            if k % 2 == 0 {
                let fh = strip_w * if small { 0.6 } else { 0.48 };
                if let Some(f) = rounded_rect(step * 0.2, -fh * 0.5, frame - step * 0.4, fh, s * 0.01) {
                    pm.fill_path(&f, &rgba(255, 150, 70, 150), FillRule::Winding, place, mask);
                }
            }
            at += step;
            k += 1;
        }
    }
    // The reel's shadow, then the reel: an orange disc lit from the top left.
    if let Some(sh) = circle(cx + s * 0.015, cy + s * 0.025, r * 1.02) {
        pm.fill_path(&sh, &rgba(0, 0, 0, 90), FillRule::Winding, id, mask);
    }
    if let Some(disc) = circle(cx, cy, r) {
        let mut p = Paint::default();
        p.anti_alias = true;
        p.shader = LinearGradient::new(
            Point::from_xy(cx - r, cy - r),
            Point::from_xy(cx + r, cy + r),
            vec![GradientStop::new(0.0, Color::from_rgba8(255, 178, 96, 255)), GradientStop::new(1.0, Color::from_rgba8(238, 104, 36, 255))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(Color::from_rgba8(255, 140, 64, 255)));
        pm.fill_path(&disc, &p, FillRule::Winding, id, None);
        pm.stroke_path(&disc, &solid(196, 80, 26), &Stroke { width: s * 0.025, ..Default::default() }, id, None);
    }
    if !small {
        if let Some(ring) = circle(cx, cy, r * 0.84) {
            pm.stroke_path(&ring, &rgba(160, 60, 16, 110), &Stroke { width: s * 0.01, ..Default::default() }, id, None);
        }
    }
    for k in 0..5 {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 5.0;
        let (hx, hy) = (cx + a.cos() * r * 0.55, cy + a.sin() * r * 0.55);
        if let Some(h) = circle(hx, hy, r * 0.21) {
            pm.fill_path(&h, &solid(24, 32, 64), FillRule::Winding, id, None);
            if !small {
                pm.stroke_path(&h, &rgba(255, 220, 180, 120), &Stroke { width: s * 0.006, ..Default::default() }, Transform::from_translate(s * 0.003, s * 0.004), None);
            }
        }
    }
    if let Some(hub) = circle(cx, cy, r * 0.15) {
        pm.fill_path(&hub, &solid(255, 238, 218), FillRule::Winding, id, None);
    }
    if let Some(axle) = circle(cx, cy, r * 0.055) {
        pm.fill_path(&axle, &solid(150, 64, 24), FillRule::Winding, id, None);
    }
    // A thin light edge along the top of the square.
    if let Some(bg) = &bg {
        pm.stroke_path(bg, &rgba(255, 255, 255, 28), &Stroke { width: s * 0.008, ..Default::default() }, id, None);
    }
    RgbaImage::from_fn(size, size, |x, y| {
        let c = pm.pixel(x, y).map(|p| p.demultiply()).unwrap_or(tiny_skia::ColorU8::from_rgba(0, 0, 0, 0));
        image::Rgba([c.red(), c.green(), c.blue(), c.alpha()])
    })
}

/// The window icon.
pub fn window_icon() -> eframe::egui::IconData {
    let img = draw(128);
    eframe::egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}
