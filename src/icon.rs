//! The program's icon, drawn from simple shapes: an orange film reel with a film strip
//! on a dark blue rounded square. The same drawing gives the window icon and the icon files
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

/// The icon at `size`×`size` pixels.
pub fn draw(size: u32) -> RgbaImage {
    let mut pm = Pixmap::new(size, size).expect("icon size");
    let s = size as f32;
    let id = Transform::identity();
    // Background: dark blue rounded square with a soft vertical gradient.
    let m = s * 0.04;
    if let Some(bg) = rounded_rect(m, m, s - 2.0 * m, s - 2.0 * m, s * 0.2) {
        let mut p = Paint::default();
        p.anti_alias = true;
        p.shader = LinearGradient::new(
            Point::from_xy(0.0, m),
            Point::from_xy(0.0, s - m),
            vec![GradientStop::new(0.0, Color::from_rgba8(40, 56, 104, 255)), GradientStop::new(1.0, Color::from_rgba8(18, 24, 44, 255))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(Color::from_rgba8(30, 40, 70, 255)));
        pm.fill_path(&bg, &p, FillRule::Winding, id, None);
    }
    let (cx, cy, r) = (s * 0.43, s * 0.43, s * 0.29);
    // Film strip leaving the reel towards the bottom right.
    let strip_top = cy + r * 0.62;
    let strip_h = s * 0.15;
    if let Some(strip) = Rect::from_xywh(cx, strip_top, s * 0.47, strip_h).map(PathBuilder::from_rect) {
        pm.fill_path(&strip, &solid(245, 232, 210), FillRule::Winding, id, None);
        let hole = s * 0.03;
        let mut x = cx + r * 0.9;
        while x + hole < s * 0.9 {
            for y in [strip_top + strip_h * 0.17, strip_top + strip_h * 0.83 - hole] {
                if let Some(h) = rounded_rect(x, y, hole, hole, hole * 0.25) {
                    pm.fill_path(&h, &solid(30, 40, 72), FillRule::Winding, id, None);
                }
            }
            x += hole * 2.0;
        }
    }
    // The reel: orange disc with a darker rim, five holes and a hub.
    if let Some(disc) = circle(cx, cy, r) {
        pm.fill_path(&disc, &solid(255, 140, 64), FillRule::Winding, id, None);
        pm.stroke_path(&disc, &solid(214, 98, 34), &Stroke { width: s * 0.025, ..Default::default() }, id, None);
    }
    for k in 0..5 {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 5.0;
        if let Some(h) = circle(cx + a.cos() * r * 0.55, cy + a.sin() * r * 0.55, r * 0.22) {
            pm.fill_path(&h, &solid(30, 40, 76), FillRule::Winding, id, None);
        }
    }
    if let Some(hub) = circle(cx, cy, r * 0.13) {
        pm.fill_path(&hub, &solid(255, 236, 214), FillRule::Winding, id, None);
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
