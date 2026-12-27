//! CPU picture engine: draws one frame of the project (tracks, filters, transitions, titles).
//! The same code feeds the preview and the export, so what you see is what you get.

use crate::model::*;
use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use image::RgbaImage;
use std::sync::Arc;

#[derive(Clone)]
pub struct TextRenderer {
    font: FontArc,
    /// The "Classique" font (found on the computer).
    base: FontArc,
}

/// Size of an emoji inside text, and the room it takes, as fractions of the font size.
const EMOJI_SIZE: f32 = 0.84;
const EMOJI_ADVANCE: f32 = 0.96;

impl TextRenderer {
    pub fn new() -> Self {
        let font = Self::system_font();
        TextRenderer { base: font.clone(), font }
    }

    /// The same renderer, writing with another font.
    pub fn with_font(&self, choice: FontChoice) -> TextRenderer {
        static BUNDLED: std::sync::OnceLock<Vec<(FontChoice, FontArc)>> = std::sync::OnceLock::new();
        let bundled = BUNDLED.get_or_init(|| FontChoice::ALL.iter().filter_map(|f| Some((*f, FontArc::try_from_slice(f.bytes()?).ok()?))).collect());
        let font = bundled.iter().find(|(f, _)| *f == choice).map(|(_, a)| a.clone()).unwrap_or_else(|| self.base.clone());
        TextRenderer { font, base: self.base.clone() }
    }

    fn system_font() -> FontArc {
        let candidates = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
            "C:\\Windows\\Fonts\\arialbd.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        ];
        for c in candidates {
            if let Ok(bytes) = std::fs::read(c) {
                if let Ok(font) = FontArc::try_from_vec(bytes) {
                    return font;
                }
            }
        }
        FontArc::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).expect("bundled font")
    }

    fn line_width(&self, line: &str, px: f32) -> f32 {
        let f = self.font.as_scaled(PxScale::from(px));
        let mut w = 0.0;
        let mut prev = None;
        for ch in line.chars() {
            if ch == '\u{FE0F}' {
                continue;
            }
            if crate::emoji::is_emoji(ch) {
                w += px * EMOJI_ADVANCE;
                prev = None;
                continue;
            }
            let id = f.glyph_id(ch);
            if let Some(p) = prev {
                w += f.kern(p, id);
            }
            w += f.h_advance(id);
            prev = Some(id);
        }
        w
    }

    pub fn line_height(&self, px: f32) -> f32 {
        let f = self.font.as_scaled(PxScale::from(px));
        f.ascent() - f.descent() + f.line_gap()
    }

    /// Size of a (multi-line) text block.
    pub fn measure(&self, text: &str, px: f32) -> (f32, f32) {
        let lines: Vec<&str> = text.split('\n').collect();
        let w = lines.iter().map(|l| self.line_width(l, px)).fold(0.0, f32::max);
        (w, self.line_height(px) * lines.len() as f32)
    }

    /// Draw text with its top-left corner at (x, y); lines are centred inside the block when `center`.
    /// Emojis are drawn in colour (their colour does not follow `color`).
    pub fn draw(&self, img: &mut RgbaImage, text: &str, px: f32, x: f32, y: f32, color: [u8; 4], center: bool) {
        self.draw_ex(img, text, px, x, y, color, center, true);
    }

    /// Only the letters (for outlines and shadows): emojis leave their room empty.
    pub fn draw_letters(&self, img: &mut RgbaImage, text: &str, px: f32, x: f32, y: f32, color: [u8; 4], center: bool) {
        self.draw_ex(img, text, px, x, y, color, center, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ex(&self, img: &mut RgbaImage, text: &str, px: f32, x: f32, y: f32, color: [u8; 4], center: bool, emojis: bool) {
        let (bw, _) = self.measure(text, px);
        let f = self.font.as_scaled(PxScale::from(px));
        let lh = self.line_height(px);
        let (iw, ih) = (img.width() as i32, img.height() as i32);
        for (n, line) in text.split('\n').enumerate() {
            let lw = self.line_width(line, px);
            let mut caret = if center { x + (bw - lw) * 0.5 } else { x };
            let base = y + n as f32 * lh + f.ascent();
            let mut prev = None;
            for ch in line.chars() {
                if ch == '\u{FE0F}' {
                    continue;
                }
                if crate::emoji::is_emoji(ch) {
                    let e = (px * EMOJI_SIZE).round().max(1.0);
                    if emojis {
                        if let Some(pic) = crate::emoji::picture(ch, e as u32) {
                            let ex = (caret + (px * EMOJI_ADVANCE - e) * 0.5).round() as i32;
                            let ey = (base - e * 0.86).round() as i32;
                            let alpha = color[3] as f32 / 255.0;
                            for (sx, sy, p) in pic.enumerate_pixels() {
                                let (dx, dy) = (ex + sx as i32, ey + sy as i32);
                                if p[3] == 0 || dx < 0 || dy < 0 || dx >= iw || dy >= ih {
                                    continue;
                                }
                                blend_px(img.get_pixel_mut(dx as u32, dy as u32), [p[0], p[1], p[2], 255], p[3] as f32 / 255.0 * alpha);
                            }
                        }
                    }
                    caret += px * EMOJI_ADVANCE;
                    prev = None;
                    continue;
                }
                let id = f.glyph_id(ch);
                if let Some(p) = prev {
                    caret += f.kern(p, id);
                }
                let g = id.with_scale_and_position(PxScale::from(px), ab_glyph::point(caret, base));
                caret += f.h_advance(id);
                prev = Some(id);
                if let Some(o) = self.font.outline_glyph(g) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, cov| {
                        let px_x = b.min.x as i32 + gx as i32;
                        let px_y = b.min.y as i32 + gy as i32;
                        if px_x < 0 || px_y < 0 || px_x >= iw || px_y >= ih {
                            return;
                        }
                        let a = cov.clamp(0.0, 1.0) * color[3] as f32 / 255.0;
                        blend_px(img.get_pixel_mut(px_x as u32, px_y as u32), color, a);
                    });
                }
            }
        }
    }
}

fn blend_px(p: &mut image::Rgba<u8>, c: [u8; 4], a: f32) {
    if a <= 0.0 {
        return;
    }
    let da = p[3] as f32 / 255.0;
    let out_a = a + da * (1.0 - a);
    if out_a <= 0.0 {
        return;
    }
    for i in 0..3 {
        let v = (c[i] as f32 * a + p[i] as f32 * da * (1.0 - a)) / out_a;
        p[i] = v.round().clamp(0.0, 255.0) as u8;
    }
    p[3] = (out_a * 255.0).round() as u8;
}

fn fill_rect(img: &mut RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 4]) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let a = c[3] as f32 / 255.0;
    for y in (y0.max(0.0) as i32)..(y1.min(h as f32) as i32) {
        for x in (x0.max(0.0) as i32)..(x1.min(w as f32) as i32) {
            blend_px(img.get_pixel_mut(x as u32, y as u32), c, a);
        }
    }
}

/// A title drawn on a transparent picture of the project size.
pub fn render_title(style: &TextStyle, w: u32, h: u32, text: &TextRenderer) -> RgbaImage {
    let text = &text.with_font(style.font);
    let mut img = RgbaImage::new(w, h);
    let content = if style.text.trim().is_empty() { " " } else { style.text.as_str() };
    let px = (style.size * h as f32).max(4.0);
    let (tw, th) = text.measure(content, px);
    let margin = h as f32 * 0.07;
    let (x, y) = match style.pos {
        TextPos::Top => ((w as f32 - tw) * 0.5, margin),
        TextPos::Center => ((w as f32 - tw) * 0.5, (h as f32 - th) * 0.5),
        TextPos::Bottom => ((w as f32 - tw) * 0.5, h as f32 - th - margin),
        TextPos::BottomLeft => (margin, h as f32 - th - margin),
    };
    if style.background {
        let pad = px * 0.35;
        fill_rect(&mut img, x - pad, y - pad * 0.5, x + tw + pad, y + th + pad * 0.5, style.bg_color);
    }
    if style.shadow {
        let off = (px * 0.05).max(1.0);
        text.draw_letters(&mut img, content, px, x + off, y + off, [0, 0, 0, 170], true);
    }
    text.draw(&mut img, content, px, x, y, style.color, true);
    img
}

pub fn test_pattern(w: u32, h: u32) -> RgbaImage {
    let bars: [[u8; 3]; 7] = [
        [192, 192, 192],
        [192, 192, 0],
        [0, 192, 192],
        [0, 192, 0],
        [192, 0, 192],
        [192, 0, 0],
        [0, 0, 192],
    ];
    RgbaImage::from_fn(w, h, |x, y| {
        if y < h * 3 / 4 {
            let b = bars[(x * 7 / w).min(6) as usize];
            image::Rgba([b[0], b[1], b[2], 255])
        } else {
            let v = (x * 255 / w.max(1)) as u8;
            image::Rgba([v, v, v, 255])
        }
    })
}

/// Picture shown for a video when no decoder is available.
pub fn video_placeholder(media: &Media, w: u32, h: u32, text: &TextRenderer) -> RgbaImage {
    let seed = media.id.wrapping_mul(2654435761) as u32;
    let c1 = [40 + (seed % 60) as u8, 50 + ((seed >> 8) % 60) as u8, 90 + ((seed >> 16) % 80) as u8];
    let c2 = [c1[2] / 3, c1[0] / 2, c1[1] / 2];
    let mut img = RgbaImage::from_fn(w, h, |x, y| {
        let a = (x as f32 / w as f32 + y as f32 / h as f32) * 0.5;
        image::Rgba([
            (c1[0] as f32 * (1.0 - a) + c2[0] as f32 * a) as u8,
            (c1[1] as f32 * (1.0 - a) + c2[1] as f32 * a) as u8,
            (c1[2] as f32 * (1.0 - a) + c2[2] as f32 * a) as u8,
            255,
        ])
    });
    let px = h as f32 * 0.07;
    let name = shorten(&media.name, 34);
    let (tw, _) = text.measure(&name, px);
    text.draw(&mut img, &name, px, (w as f32 - tw) * 0.5, h as f32 * 0.38, [255, 255, 255, 235], true);
    let note = "Aperçu indisponible : installez FFmpeg";
    let px2 = h as f32 * 0.045;
    let (tw2, _) = text.measure(note, px2);
    text.draw(&mut img, note, px2, (w as f32 - tw2) * 0.5, h as f32 * 0.52, [255, 255, 255, 170], true);
    img
}

pub fn shorten(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n - 1).collect();
        t.push('…');
        t
    }
}

/// Where a layer's pixels come from.
pub enum Source<'a> {
    Solid([u8; 4]),
    Image(&'a RgbaImage),
}

struct LayerParams {
    opacity: f32,
    wipe: Option<f32>,
    dim: f32,
}

/// Something that can give the picture of a media at a given time inside it.
pub trait FrameSource {
    fn frame(&mut self, media: &Media, clip: &Clip, src_t: f64, w: u32, h: u32) -> Option<Arc<RgbaImage>>;
}

pub fn render_frame(p: &Project, t: f64, w: u32, h: u32, src: &mut dyn FrameSource, text: &TextRenderer) -> RgbaImage {
    let mut canvas = vec![[0.0f32, 0.0, 0.0]; (w * h) as usize];
    let mut layer = vec![[0u8; 4]; (w * h) as usize];
    let video_tracks: Vec<usize> = (0..p.tracks.len()).filter(|&i| p.tracks[i].kind == TrackKind::Video).collect();
    for ti in video_tracks {
        if p.tracks[ti].hidden {
            continue;
        }
        let active = p.clips_at(ti, t);
        let n = active.len();
        for (k, clip) in active.iter().enumerate() {
            let Some(media) = p.media(clip.media) else { continue };
            if !media.kind.is_visual() {
                continue;
            }
            let local = t - clip.start;
            let mut lp = LayerParams { opacity: 1.0, wipe: None, dim: 1.0 };
            // Fades.
            if clip.fade_in > 0.0 && local < clip.fade_in {
                lp.opacity *= (local / clip.fade_in) as f32;
            }
            let to_end = clip.end() - t;
            if clip.fade_out > 0.0 && to_end < clip.fade_out {
                lp.opacity *= (to_end / clip.fade_out) as f32;
            }
            // Transition with the previous overlapping clip.
            if n > 1 {
                let newer = active[n - 1];
                let older = active[0];
                let span = (older.end() - newer.start).max(1e-6);
                let prog = ((t - newer.start) / span).clamp(0.0, 1.0) as f32;
                let kind = newer.transition;
                let is_newer = k == n - 1;
                match kind {
                    TransitionKind::Dissolve => {
                        if is_newer {
                            lp.opacity *= prog;
                        }
                    }
                    TransitionKind::Wipe => {
                        if is_newer {
                            lp.wipe = Some(prog);
                        }
                    }
                    TransitionKind::DipToBlack => {
                        if is_newer {
                            if prog < 0.5 {
                                continue;
                            }
                            lp.dim = (prog - 0.5) * 2.0;
                        } else {
                            if prog >= 0.5 {
                                continue;
                            }
                            lp.dim = 1.0 - prog * 2.0;
                        }
                    }
                }
            }
            if lp.opacity <= 0.001 {
                continue;
            }
            let src_t = clip.src_time(t);
            let frame;
            let source = match media.kind {
                MediaKind::Color => Source::Solid(media.color),
                MediaKind::Title => {
                    let style = clip.text.clone().unwrap_or_default();
                    frame = Arc::new(render_title(&style, w, h, text));
                    Source::Image(&frame)
                }
                _ => match {
                    // Zooming in: read the video bigger (up to its own size) so the zoom stays sharp.
                    let most = clip.zooms.iter().map(|z| z.amount).fold(1.0f32, f32::max);
                    let k = match media.kind {
                        MediaKind::Video if media.width > w && most > 1.0 => most.clamp(1.0, 3.0).min(media.width as f32 / w as f32),
                        _ => 1.0,
                    };
                    src.frame(media, clip, src_t, (w as f32 * k).round() as u32, (h as f32 * k).round() as u32)
                } {
                    Some(f) => {
                        frame = f;
                        Source::Image(&frame)
                    }
                    None => continue,
                },
            };
            let camera = Some(crate::model::zoom_at(&clip.zooms, src_t)).filter(|c| !clip.zooms.is_empty() && c.0 > 1.0001);
            draw_layer(&mut canvas, &mut layer, w, h, &source, clip, local, &lp, camera);
        }
    }
    let mut out = RgbaImage::new(w, h);
    for (i, px) in out.pixels_mut().enumerate() {
        let c = canvas[i];
        *px = image::Rgba([to_u8(c[0]), to_u8(c[1]), to_u8(c[2]), 255]);
    }
    out
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

#[allow(clippy::too_many_arguments)]
fn draw_layer(
    canvas: &mut [[f32; 3]],
    layer: &mut [[u8; 4]],
    w: u32,
    h: u32,
    source: &Source,
    clip: &Clip,
    local: f64,
    lp: &LayerParams,
    camera: Option<(f32, f32, f32)>,
) {
    let fv = |k: FilterKind| clip.filter_value(k, local);
    let zoom = fv(FilterKind::Zoom).max(0.01);
    let posx = fv(FilterKind::PositionX);
    let posy = fv(FilterKind::PositionY);
    let rot = fv(FilterKind::Rotation).to_radians();
    let mirror = fv(FilterKind::Mirror) > 0.5;
    // Shake: a jittery offset and tilt that never repeats exactly, a little enlarged so the
    // edges stay filled.
    let shake = fv(FilterKind::Shake).clamp(0.0, 1.0);
    let (zoom, posx, posy, rot) = if shake > 0.001 {
        let t = local as f32 + (clip.id % 97) as f32 * 1.37;
        let n = |a: f32, b: f32, c: f32| (t * a).sin() * 0.5 + (t * b + 1.3).sin() * 0.3 + (t * c + 2.1).sin() * 0.2;
        let amp = 0.035 * shake;
        (zoom * (1.0 + 2.2 * amp), posx + amp * n(17.0, 29.0, 43.0), posy + amp * n(19.0, 31.0, 47.0), rot + (1.5 * shake * n(11.0, 23.0, 37.0)).to_radians())
    } else {
        (zoom, posx, posy, rot)
    };
    let (sw, sh) = match source {
        Source::Solid(_) => (w as f32, h as f32),
        Source::Image(img) => (img.width() as f32, img.height() as f32),
    };
    let fit = (w as f32 / sw).min(h as f32 / sh) * zoom;
    let cx = w as f32 * 0.5 + posx * w as f32 * 0.5;
    let cy = h as f32 * 0.5 + posy * h as f32 * 0.5;
    let (sin, cos) = (-rot).sin_cos();

    // 1) Resample the source into the layer buffer.
    let (wf, hf) = (w as f32, h as f32);
    par_rows(layer, w, h, |y0, rows| {
    for (ry_, row) in rows.chunks_mut(w as usize).enumerate() {
        let y = y0 + ry_ as u32;
        for x in 0..w {
            let (mut px, mut py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Progressive zoom: look at a smaller part of the picture, around the camera centre.
            if let Some((z, ccx, ccy)) = camera {
                px = ((px / wf - 0.5) / z + ccx) * wf;
                py = ((py / hf - 0.5) / z + ccy) * hf;
            }
            let mut dx = px - cx;
            let dy0 = py - cy;
            let rx = dx * cos - dy0 * sin;
            let ry = dx * sin + dy0 * cos;
            dx = if mirror { -rx } else { rx };
            let sx = dx / fit + sw * 0.5;
            let sy = ry / fit + sh * 0.5;
            row[x as usize] = if sx < 0.0 || sy < 0.0 || sx >= sw || sy >= sh {
                [0, 0, 0, 0]
            } else {
                match source {
                    Source::Solid(c) => *c,
                    Source::Image(img) => sample(img, sx, sy),
                }
            };
        }
    }
    });

    // 2) Blur.
    let blur = fv(FilterKind::Blur);
    if blur > 0.3 {
        let r = ((blur / 640.0) * w as f32).round().max(1.0) as i32;
        box_blur(layer, w as i32, h as i32, r);
    }

    // 3) Colour filters and blend.
    let bright = fv(FilterKind::Brightness);
    let contrast = fv(FilterKind::Contrast);
    let sat = fv(FilterKind::Saturation);
    let gray = fv(FilterKind::Grayscale);
    let sepia = fv(FilterKind::Sepia);
    let invert = fv(FilterKind::Invert);
    let temp = fv(FilterKind::Temperature);
    let vig = fv(FilterKind::Vignette);
    let opacity = (lp.opacity * fv(FilterKind::Opacity)).clamp(0.0, 1.0);
    let any_color = bright != 0.0 || contrast != 1.0 || sat != 1.0 || gray > 0.0 || sepia > 0.0 || invert > 0.0 || temp != 0.0;
    let wipe_x = lp.wipe.map(|p| p * w as f32);
    let layer: &[[u8; 4]] = layer;
    let (dim, w_us) = (lp.dim, w as usize);
    par_rows(canvas, w, h, |y0, rows| {
    for (ry_, crow) in rows.chunks_mut(w_us).enumerate() {
        let y = y0 + ry_ as u32;
        let lrow = &layer[y as usize * w_us..(y as usize + 1) * w_us];
        for x in 0..w {
            if let Some(wx) = wipe_x {
                if x as f32 >= wx {
                    continue;
                }
            }
            let s = lrow[x as usize];
            if s[3] == 0 {
                continue;
            }
            let mut r = s[0] as f32 / 255.0;
            let mut g = s[1] as f32 / 255.0;
            let mut b = s[2] as f32 / 255.0;
            if any_color {
                r += bright;
                g += bright;
                b += bright;
                if contrast != 1.0 {
                    r = (r - 0.5) * contrast + 0.5;
                    g = (g - 0.5) * contrast + 0.5;
                    b = (b - 0.5) * contrast + 0.5;
                }
                let l = 0.299 * r + 0.587 * g + 0.114 * b;
                if sat != 1.0 {
                    r = l + (r - l) * sat;
                    g = l + (g - l) * sat;
                    b = l + (b - l) * sat;
                }
                if gray > 0.0 {
                    let l = 0.299 * r + 0.587 * g + 0.114 * b;
                    r += (l - r) * gray;
                    g += (l - g) * gray;
                    b += (l - b) * gray;
                }
                if sepia > 0.0 {
                    let sr = 0.393 * r + 0.769 * g + 0.189 * b;
                    let sg = 0.349 * r + 0.686 * g + 0.168 * b;
                    let sb = 0.272 * r + 0.534 * g + 0.131 * b;
                    r += (sr - r) * sepia;
                    g += (sg - g) * sepia;
                    b += (sb - b) * sepia;
                }
                if temp != 0.0 {
                    r += temp * 0.12;
                    b -= temp * 0.12;
                }
                if invert > 0.0 {
                    r += (1.0 - 2.0 * r) * invert;
                    g += (1.0 - 2.0 * g) * invert;
                    b += (1.0 - 2.0 * b) * invert;
                }
            }
            if vig > 0.0 {
                let nx = (x as f32 / w as f32 - 0.5) * 2.0;
                let ny = (y as f32 / h as f32 - 0.5) * 2.0;
                let d = ((nx * nx + ny * ny) * 0.5).sqrt();
                let k = ((d - 0.35) / 0.65).clamp(0.0, 1.0);
                let f = 1.0 - vig * k * k * (3.0 - 2.0 * k);
                r *= f;
                g *= f;
                b *= f;
            }
            r = r.clamp(0.0, 1.0) * dim;
            g = g.clamp(0.0, 1.0) * dim;
            b = b.clamp(0.0, 1.0) * dim;
            let a = s[3] as f32 / 255.0 * opacity;
            let c = &mut crow[x as usize];
            c[0] += (r - c[0]) * a;
            c[1] += (g - c[1]) * a;
            c[2] += (b - c[2]) * a;
        }
    }
    });
}

/// Run `f(first row, rows)` over bands of rows of a picture buffer, on several processor cores
/// for big pictures.
fn par_rows<T: Send>(buf: &mut [T], w: u32, h: u32, f: impl Fn(u32, &mut [T]) + Sync) {
    let (w, h) = (w as usize, h as usize);
    let buf = &mut buf[..w * h];
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
    if cores <= 1 || w * h < 120_000 {
        f(0, buf);
        return;
    }
    let band = h.div_ceil(cores);
    std::thread::scope(|sc| {
        for (i, chunk) in buf.chunks_mut(band * w).enumerate() {
            let f = &f;
            sc.spawn(move || f((i * band) as u32, chunk));
        }
    });
}

#[inline]
fn sample(img: &RgbaImage, sx: f32, sy: f32) -> [u8; 4] {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let fx = (sx - 0.5).max(0.0);
    let fy = (sy - 0.5).max(0.0);
    let x0 = (fx as i32).min(w - 1);
    let y0 = (fy as i32).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let ax = fx - x0 as f32;
    let ay = fy - y0 as f32;
    let raw = img.as_raw();
    let at = |x: i32, y: i32| -> &[u8] {
        let i = ((y * w + x) * 4) as usize;
        &raw[i..i + 4]
    };
    let (p00, p10, p01, p11) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    let mut out = [0u8; 4];
    for c in 0..4 {
        let top = p00[c] as f32 + (p10[c] as f32 - p00[c] as f32) * ax;
        let bot = p01[c] as f32 + (p11[c] as f32 - p01[c] as f32) * ax;
        out[c] = (top + (bot - top) * ay).round() as u8;
    }
    out
}

fn box_blur(buf: &mut [[u8; 4]], w: i32, h: i32, r: i32) {
    let mut tmp = vec![[0u8; 4]; buf.len()];
    let div = (2 * r + 1) as u32;
    for pass in 0..2 {
        let (src, dst): (&[[u8; 4]], &mut [[u8; 4]]) = if pass == 0 { (&*buf, &mut tmp) } else { (&tmp, &mut *buf) };
        // pass 0: horizontal into tmp; pass 1: vertical back into buf
        let (outer, inner) = if pass == 0 { (h, w) } else { (w, h) };
        for o in 0..outer {
            let idx = |i: i32| -> usize {
                let i = i.clamp(0, inner - 1);
                if pass == 0 { (o * w + i) as usize } else { (i * w + o) as usize }
            };
            let mut acc = [0u32; 4];
            for i in -r..=r {
                let p = src[idx(i)];
                for c in 0..4 {
                    acc[c] += p[c] as u32;
                }
            }
            for i in 0..inner {
                let mut px = [0u8; 4];
                for c in 0..4 {
                    px[c] = (acc[c] / div) as u8;
                }
                dst[idx(i)] = px;
                let add = src[idx(i + r + 1)];
                let sub = src[idx(i - r)];
                for c in 0..4 {
                    acc[c] = acc[c] + add[c] as u32 - sub[c] as u32;
                }
            }
        }
    }
}

/// Luma histogram (256 bins) of a picture.
pub fn histogram(img: &RgbaImage) -> [[u32; 256]; 4] {
    let mut hst = [[0u32; 256]; 4];
    for p in img.pixels() {
        let l = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) as usize;
        hst[0][l.min(255)] += 1;
        hst[1][p[0] as usize] += 1;
        hst[2][p[1] as usize] += 1;
        hst[3][p[2] as usize] += 1;
    }
    hst
}
