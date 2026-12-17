//! Video thumbnails ("vignettes", 16:9 pictures): a background (colour, picture file or a frame
//! of the film) with texts, pictures, arrows, lines, rectangles and circles on top.
//! Positions are fractions of the picture (0..1), so any output size gives the same result.

use crate::model::FontChoice;
use crate::render::TextRenderer;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub enum ThumbBg {
    Color([u8; 4]),
    File(String),
    /// A frame of the film, at this time (seconds).
    Frame(f64),
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ThumbKind {
    Text,
    Image,
    Arrow,
    Line,
    Rect,
    Ellipse,
    /// A colour emoji (kept square).
    Emoji,
}

impl ThumbKind {
    pub fn label(self) -> &'static str {
        match self {
            ThumbKind::Text => "Texte",
            ThumbKind::Image => "Image",
            ThumbKind::Arrow => "Flèche",
            ThumbKind::Line => "Trait",
            ThumbKind::Rect => "Rectangle",
            ThumbKind::Ellipse => "Cercle",
            ThumbKind::Emoji => "Émoji",
        }
    }
    /// Items drawn from one point to another (the others fill a box).
    pub fn is_segment(self) -> bool {
        matches!(self, ThumbKind::Arrow | ThumbKind::Line)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct ThumbItem {
    pub id: u64,
    pub kind: ThumbKind,
    /// Box: top-left / bottom-right corners. Segment: start / end. Text: top-left (b is computed).
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub color: [u8; 4],
    /// Line width, as a fraction of the picture height.
    pub width: f32,
    pub fill: Option<[u8; 4]>,
    pub text: String,
    /// Text height, as a fraction of the picture height.
    pub size: f32,
    pub outline: Option<[u8; 4]>,
    pub path: String,
    #[serde(default)]
    pub font: FontChoice,
}

impl ThumbItem {
    pub fn new(id: u64, kind: ThumbKind) -> Self {
        let (a, b) = match kind {
            ThumbKind::Arrow => ([0.30, 0.65], [0.62, 0.40]),
            ThumbKind::Line => ([0.25, 0.80], [0.75, 0.80]),
            ThumbKind::Text => ([0.06, 0.08], [0.6, 0.25]),
            // A true circle on a 16:9 picture: as many pixels high as wide.
            ThumbKind::Ellipse => ([0.40, 0.5 - 0.1 * 16.0 / 9.0], [0.60, 0.5 + 0.1 * 16.0 / 9.0]),
            ThumbKind::Emoji => ([0.78, 0.5 - 0.08 * 16.0 / 9.0], [0.94, 0.5 + 0.08 * 16.0 / 9.0]),
            _ => ([0.35, 0.30], [0.65, 0.70]),
        };
        ThumbItem {
            id,
            kind,
            a,
            b,
            color: match kind {
                ThumbKind::Text => [255, 255, 255, 255],
                ThumbKind::Arrow | ThumbKind::Ellipse => [235, 40, 40, 255],
                _ => [255, 214, 0, 255],
            },
            width: if kind == ThumbKind::Arrow { 0.025 } else { 0.012 },
            fill: None,
            text: if kind == ThumbKind::Text { "Votre texte".into() } else { String::new() },
            size: 0.13,
            outline: if kind == ThumbKind::Text { Some([0, 0, 0, 255]) } else { None },
            path: String::new(),
            font: if kind == ThumbKind::Text { FontChoice::Affiche } else { FontChoice::Classique },
        }
    }

    /// The box covered, as (min, max) fractions; texts are measured.
    pub fn bounds(&self, text: &TextRenderer) -> ([f32; 2], [f32; 2]) {
        match self.kind {
            ThumbKind::Text => {
                let (w, h) = text_size(self, text);
                (self.a, [self.a[0] + w, self.a[1] + h])
            }
            _ => ([self.a[0].min(self.b[0]), self.a[1].min(self.b[1])], [self.a[0].max(self.b[0]), self.a[1].max(self.b[1])]),
        }
    }
}

/// Size of a text item as fractions of the picture (measured at 720 px high, 16:9).
pub fn text_size(it: &ThumbItem, text: &TextRenderer) -> (f32, f32) {
    let h = 720.0;
    let px = it.size * h;
    let t = if it.text.is_empty() { " " } else { &it.text };
    let (w, th) = text.with_font(it.font).measure(t, px);
    (w / (h * 16.0 / 9.0), th / h)
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct ThumbDoc {
    pub background: ThumbBg,
    pub items: Vec<ThumbItem>,
    pub next_id: u64,
}

impl Default for ThumbDoc {
    fn default() -> Self {
        ThumbDoc { background: ThumbBg::Color([24, 32, 58, 255]), items: Vec::new(), next_id: 1 }
    }
}

impl ThumbDoc {
    pub fn add(&mut self, kind: ThumbKind) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(ThumbItem::new(id, kind));
        id
    }
    pub fn item_mut(&mut self, id: u64) -> Option<&mut ThumbItem> {
        self.items.iter_mut().find(|i| i.id == id)
    }
}

/// Picture files used by thumbnails, loaded once.
#[derive(Default)]
pub struct ImageCache {
    map: HashMap<String, Option<Arc<RgbaImage>>>,
}

impl ImageCache {
    pub fn get(&mut self, path: &str) -> Option<Arc<RgbaImage>> {
        self.map
            .entry(path.to_string())
            .or_insert_with(|| {
                let img = image::open(path).ok()?;
                let img = if img.width() > 2560 || img.height() > 2560 { img.resize(2560, 2560, image::imageops::FilterType::Triangle) } else { img };
                Some(Arc::new(img.to_rgba8()))
            })
            .clone()
    }
}

/// Draw the thumbnail at `w`×`h`. `frame` is the film picture when the background is a frame.
pub fn render(doc: &ThumbDoc, w: u32, h: u32, frame: Option<&RgbaImage>, images: &mut ImageCache, text: &TextRenderer) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
    match &doc.background {
        ThumbBg::Color(c) => img = RgbaImage::from_pixel(w, h, image::Rgba([c[0], c[1], c[2], 255])),
        ThumbBg::File(p) => {
            if let Some(src) = images.get(p) {
                cover(&mut img, &src);
            }
        }
        ThumbBg::Frame(_) => {
            if let Some(f) = frame {
                cover(&mut img, f);
            }
        }
    }
    let (wf, hf) = (w as f32, h as f32);
    for it in &doc.items {
        match it.kind {
            ThumbKind::Text => {
                let text = &text.with_font(it.font);
                let px = it.size * hf;
                let (x, y) = (it.a[0] * wf, it.a[1] * hf);
                if let Some(o) = it.outline {
                    let r = (px * 0.06).max(1.0);
                    for k in 0..16 {
                        let ang = k as f32 / 16.0 * std::f32::consts::TAU;
                        text.draw_letters(&mut img, &it.text, px, x + r * ang.cos(), y + r * ang.sin(), o, false);
                    }
                }
                text.draw(&mut img, &it.text, px, x, y, it.color, false);
            }
            ThumbKind::Image => {
                let Some(src) = images.get(&it.path) else { continue };
                let (lo, hi) = it.bounds(text);
                let (bx, by) = ((lo[0] * wf).round() as i64, (lo[1] * hf).round() as i64);
                let (bw, bh) = (((hi[0] - lo[0]) * wf).round().max(1.0) as u32, ((hi[1] - lo[1]) * hf).round().max(1.0) as u32);
                if bw > 8000 || bh > 8000 {
                    continue;
                }
                let scaled = image::imageops::resize(src.as_ref(), bw, bh, image::imageops::FilterType::Triangle);
                over(&mut img, &scaled, bx, by);
            }
            ThumbKind::Emoji => {
                let Some(c) = it.text.chars().next() else { continue };
                let (lo, hi) = it.bounds(text);
                let (bw, bh) = ((hi[0] - lo[0]) * wf, (hi[1] - lo[1]) * hf);
                let side = bw.min(bh).round().clamp(1.0, 4000.0);
                if let Some(pic) = crate::emoji::picture(c, side as u32) {
                    let x = (lo[0] * wf + (bw - side) * 0.5).round() as i64;
                    let y = (lo[1] * hf + (bh - side) * 0.5).round() as i64;
                    over(&mut img, &pic, x, y);
                }
            }
            _ => {
                if let Some((pm, x, y)) = shape(it, wf, hf) {
                    let layer = RgbaImage::from_fn(pm.width(), pm.height(), |px, py| {
                        let c = pm.pixel(px, py).map(|p| p.demultiply()).unwrap_or(tiny_skia::ColorU8::from_rgba(0, 0, 0, 0));
                        image::Rgba([c.red(), c.green(), c.blue(), c.alpha()])
                    });
                    over(&mut img, &layer, x, y);
                }
            }
        }
    }
    img
}

/// Fill the picture with `src`, cropped to keep its proportions.
fn cover(dst: &mut RgbaImage, src: &RgbaImage) {
    let (w, h) = dst.dimensions();
    let s = (w as f32 / src.width() as f32).max(h as f32 / src.height() as f32);
    let (sw, sh) = ((src.width() as f32 * s).ceil() as u32, (src.height() as f32 * s).ceil() as u32);
    let scaled = image::imageops::resize(src, sw.max(1), sh.max(1), image::imageops::FilterType::Triangle);
    let (ox, oy) = ((sw as i64 - w as i64) / 2, (sh as i64 - h as i64) / 2);
    for (x, y, p) in dst.enumerate_pixels_mut() {
        let q = scaled.get_pixel((x as i64 + ox).clamp(0, sw as i64 - 1) as u32, (y as i64 + oy).clamp(0, sh as i64 - 1) as u32);
        *p = image::Rgba([q[0], q[1], q[2], 255]);
    }
}

/// Paint `src` (straight alpha) over `dst` with its top-left corner at (x, y).
fn over(dst: &mut RgbaImage, src: &RgbaImage, x: i64, y: i64) {
    let (dw, dh) = (dst.width() as i64, dst.height() as i64);
    for (sx, sy, s) in src.enumerate_pixels() {
        let a = s[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        let (px, py) = (x + sx as i64, y + sy as i64);
        if px < 0 || py < 0 || px >= dw || py >= dh {
            continue;
        }
        let d = dst.get_pixel_mut(px as u32, py as u32);
        for i in 0..3 {
            d[i] = (s[i] as f32 * a + d[i] as f32 * (1.0 - a)).round() as u8;
        }
        d[3] = 255;
    }
}

/// Rasterise a shape into a small picture covering just its area; returns it with its position.
fn shape(it: &ThumbItem, wf: f32, hf: f32) -> Option<(Pixmap, i64, i64)> {
    let sw = (it.width * hf).max(1.0);
    let (ax, ay, bx, by) = (it.a[0] * wf, it.a[1] * hf, it.b[0] * wf, it.b[1] * hf);
    let head = if it.kind == ThumbKind::Arrow { sw * 3.2 } else { 0.0 };
    let pad = sw + head + 4.0;
    let (x0, y0) = ((ax.min(bx) - pad).floor().max(0.0), (ay.min(by) - pad).floor().max(0.0));
    let (x1, y1) = ((ax.max(bx) + pad).ceil().min(wf), (ay.max(by) + pad).ceil().min(hf));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut pm = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32)?;
    let xf = Transform::from_translate(-x0, -y0);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color_rgba8(it.color[0], it.color[1], it.color[2], it.color[3]);
    let stroke = Stroke { width: sw, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    match it.kind {
        ThumbKind::Line => {
            let mut pb = PathBuilder::new();
            pb.move_to(ax, ay);
            pb.line_to(bx, by);
            pm.stroke_path(&pb.finish()?, &paint, &stroke, xf, None);
        }
        ThumbKind::Arrow => {
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt().max(1e-3);
            let (ux, uy) = (dx / len, dy / len);
            let hl = head.min(len * 0.6);
            let hw = hl * 0.62;
            let (base_x, base_y) = (bx - ux * hl, by - uy * hl);
            let mut pb = PathBuilder::new();
            pb.move_to(ax, ay);
            pb.line_to(base_x + ux * hl * 0.2, base_y + uy * hl * 0.2);
            pm.stroke_path(&pb.finish()?, &paint, &Stroke { line_cap: LineCap::Butt, ..stroke.clone() }, xf, None);
            let mut tri = PathBuilder::new();
            tri.move_to(bx, by);
            tri.line_to(base_x - uy * hw, base_y + ux * hw);
            tri.line_to(base_x + uy * hw, base_y - ux * hw);
            tri.close();
            pm.fill_path(&tri.finish()?, &paint, FillRule::Winding, xf, None);
        }
        ThumbKind::Rect | ThumbKind::Ellipse => {
            let r = tiny_skia::Rect::from_ltrb(ax.min(bx), ay.min(by), ax.max(bx).max(ax.min(bx) + 1.0), ay.max(by).max(ay.min(by) + 1.0))?;
            let path = if it.kind == ThumbKind::Rect { PathBuilder::from_rect(r) } else { PathBuilder::from_oval(r)? };
            if let Some(f) = it.fill {
                let mut fp = Paint::default();
                fp.anti_alias = true;
                fp.set_color_rgba8(f[0], f[1], f[2], f[3]);
                pm.fill_path(&path, &fp, FillRule::Winding, xf, None);
            }
            if it.width > 0.0 {
                pm.stroke_path(&path, &paint, &Stroke { line_join: LineJoin::Miter, ..stroke }, xf, None);
            }
        }
        _ => return None,
    }
    Some((pm, x0 as i64, y0 as i64))
}
