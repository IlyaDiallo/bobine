//! The thumbnail editor window ("🖼 Vignette"): background, texts, pictures, arrows, lines,
//! rectangles and circles, moved with the mouse; edges snap to the thumbnail's edges and centre.

use crate::app::*;
use crate::model::*;
use crate::thumb::*;
use crate::ui_panels::{accent_button, color_edit, font_combo, section};
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, TextureOptions};
use std::path::PathBuf;
use std::sync::Arc;

/// What a mouse drag on the thumbnail is doing.
#[derive(Clone)]
pub enum ThumbDrag {
    Move { id: u64, grab: [f32; 2], orig: ThumbItem },
    /// Corner of a box (0 top-left, 1 top-right, 2 bottom-right, 3 bottom-left) or end of a segment (0 / 1).
    Handle { id: u64, which: usize, orig: ThumbItem },
}

const SNAP_PX: f32 = 9.0;
const HANDLE_PX: f32 = 7.0;

impl App {
    pub fn open_thumbnail(&mut self) {
        if self.p.thumbnail.is_none() {
            let mut doc = ThumbDoc::default();
            if self.p.clips.iter().any(|c| self.p.media(c.media).map(|m| m.kind.is_visual()).unwrap_or(false)) {
                doc.background = ThumbBg::Frame(self.t);
            }
            self.checkpoint("Créer la vignette");
            self.p.thumbnail = Some(doc);
        }
        self.thumb_open = true;
    }

    pub fn thumb_delete_selected(&mut self) {
        if let (Some(id), Some(doc)) = (self.thumb_sel, self.p.thumbnail.as_ref()) {
            let mut doc = doc.clone();
            doc.items.retain(|i| i.id != id);
            self.checkpoint("Vignette");
            self.p.thumbnail = Some(doc);
            self.thumb_sel = None;
        }
    }

    /// The film picture used as background, at `w`×`h` (kept until the time or the film changes).
    fn thumb_film_frame(&mut self, t: f64, w: u32, h: u32) -> Arc<image::RgbaImage> {
        if let Some((k, kw, krev, img)) = &self.thumb_frame {
            if (*k - t).abs() < 1e-6 && *kw == w && *krev == self.film_rev() {
                return img.clone();
            }
        }
        self.store.fps = self.p.fps;
        let text = self.store.text.clone();
        let img = Arc::new(crate::render::render_frame(&self.p, t.clamp(0.0, self.p.duration().max(0.0)), w, h, &mut self.store, &text));
        self.thumb_frame = Some((t, w, self.film_rev(), img.clone()));
        img
    }

    /// Changes when the film itself changes (not when only the thumbnail does).
    fn film_rev(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for c in &self.p.clips {
            c.id.hash(&mut h);
            c.start.to_bits().hash(&mut h);
            c.src_in.to_bits().hash(&mut h);
            c.src_out.to_bits().hash(&mut h);
            c.track.hash(&mut h);
            c.filters.len().hash(&mut h);
            c.look.hash(&mut h);
        }
        h.finish()
    }

    /// Draw the thumbnail at the given size (for the editor or for saving).
    pub fn render_thumbnail(&mut self, doc: &ThumbDoc, w: u32, h: u32) -> image::RgbaImage {
        let frame = match doc.background {
            ThumbBg::Frame(t) => Some(self.thumb_film_frame(t, w.max(1280), h.max(720))),
            _ => None,
        };
        let text = self.store.text.clone();
        render(doc, w, h, frame.as_deref(), &mut self.thumb_images, &text)
    }

    pub fn thumbnail_window(&mut self, ctx: &egui::Context) {
        if !self.thumb_open {
            return;
        }
        let mut open = true;
        egui::Window::new("🖼 Vignette de la vidéo")
            .collapsible(false)
            .resizable(true)
            .default_size([1180.0, 700.0])
            .min_size([760.0, 440.0])
            .open(&mut open)
            .show(ctx, |ui| self.thumbnail_ui(ui));
        if !open {
            self.thumb_open = false;
            self.thumb_drag = None;
        }
    }

    fn thumbnail_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mut doc) = self.p.thumbnail.clone() else {
            self.thumb_open = false;
            return;
        };
        let before = doc.clone();
        let tools_w = 300.0;
        // Two fixed areas that exactly fill the window: they can never make it grow by themselves.
        let area = ui.available_rect_before_wrap();
        let gap = 12.0;
        let cw = (area.width() - tools_w - gap).max(320.0);
        let ch = (cw * 9.0 / 16.0).min(area.height() - 56.0).max(180.0);
        let cw = ch * 16.0 / 9.0;
        let left = Rect::from_min_size(area.min, vec2(cw, area.height()));
        let right = Rect::from_min_max(pos2(area.right() - tools_w, area.top()), area.max);
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::top_down(egui::Align::Min)));
        self.thumb_canvas(&mut lui, &mut doc, vec2(cw, ch));
        lui.label(
            RichText::new("Cliquez sur un élément pour le choisir, glissez-le pour le déplacer, tirez ses poignées pour le redimensionner. Les bords s'aimantent aux bords et au centre de la vignette.")
                .small()
                .color(WEAK),
        );
        let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::top_down(egui::Align::Min)));
        rui.set_clip_rect(right.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut rui, |ui| self.thumb_tools(ui, &mut doc));
        ui.advance_cursor_after_rect(area);
        if doc != before {
            self.checkpoint("Vignette");
            self.p.thumbnail = Some(doc);
        }
    }

    fn thumb_canvas(&mut self, ui: &mut egui::Ui, doc: &mut ThumbDoc, size: egui::Vec2) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        #[cfg(test)]
        self.test_rects.push(("thumb_canvas".into(), rect));
        // Picture (re-drawn only when something changed).
        let key = (doc.clone(), self.film_rev());
        let stale = self.thumb_tex.as_ref().map(|(d, r, _)| (d, *r) != (&key.0, key.1)).unwrap_or(true);
        if stale {
            let img = self.render_thumbnail(doc, 960, 540);
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            let tex = ui.ctx().load_texture("thumbnail", ci, TextureOptions::LINEAR);
            self.thumb_tex = Some((key.0, key.1, tex));
        }
        let painter = ui.painter_at(rect.expand(12.0));
        if let Some((_, _, tex)) = &self.thumb_tex {
            painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, BG3), StrokeKind::Outside);

        let to_s = |p: [f32; 2]| pos2(rect.left() + p[0] * rect.width(), rect.top() + p[1] * rect.height());
        let to_n = |p: egui::Pos2| [(p.x - rect.left()) / rect.width(), (p.y - rect.top()) / rect.height()];
        let text = self.store.text.clone();
        let handles = |it: &ThumbItem| -> Vec<[f32; 2]> {
            if it.kind.is_segment() {
                vec![it.a, it.b]
            } else if it.kind == ThumbKind::Text {
                let (_, hi) = it.bounds(&text);
                vec![hi]
            } else {
                let (lo, hi) = it.bounds(&text);
                vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
            }
        };
        let hit_item = |doc: &ThumbDoc, p: egui::Pos2| -> Option<u64> {
            for it in doc.items.iter().rev() {
                if it.kind.is_segment() {
                    let (a, b) = (to_s(it.a), to_s(it.b));
                    let ab = b - a;
                    let f = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    let d = (a + ab * f - p).length();
                    if d <= (it.width * rect.height() * 0.5).max(8.0) {
                        return Some(it.id);
                    }
                } else {
                    let (lo, hi) = it.bounds(&text);
                    if Rect::from_min_max(to_s(lo), to_s(hi)).expand(4.0).contains(p) {
                        return Some(it.id);
                    }
                }
            }
            None
        };

        // ---------- mouse ----------
        if resp.drag_started() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                let mut started = None;
                if let Some(it) = self.thumb_sel.and_then(|id| doc.items.iter().find(|i| i.id == id)) {
                    for (k, h) in handles(it).iter().enumerate() {
                        if (to_s(*h) - p).length() <= HANDLE_PX + 3.0 {
                            let which = if it.kind == ThumbKind::Text { 2 } else { k };
                            started = Some(ThumbDrag::Handle { id: it.id, which, orig: it.clone() });
                        }
                    }
                }
                if started.is_none() {
                    if let Some(id) = hit_item(doc, p) {
                        self.thumb_sel = Some(id);
                        let orig = doc.items.iter().find(|i| i.id == id).cloned().unwrap();
                        started = Some(ThumbDrag::Move { id, grab: to_n(p), orig });
                    } else {
                        self.thumb_sel = None;
                    }
                }
                self.thumb_drag = started;
            }
        }
        self.thumb_guides.clear();
        if resp.dragged() {
            if let (Some(p), Some(drag)) = (resp.interact_pointer_pos(), self.thumb_drag.clone()) {
                let n = to_n(p);
                let (tx, ty) = (SNAP_PX / rect.width(), SNAP_PX / rect.height());
                // Snap targets: the thumbnail's edges and centre, and the other items' edges.
                let id_now = match &drag {
                    ThumbDrag::Move { id, .. } | ThumbDrag::Handle { id, .. } => *id,
                };
                let mut xs = vec![0.0, 0.5, 1.0];
                let mut ys = vec![0.0, 0.5, 1.0];
                for o in doc.items.iter().filter(|o| o.id != id_now) {
                    let (lo, hi) = o.bounds(&text);
                    xs.extend([lo[0], hi[0], (lo[0] + hi[0]) * 0.5]);
                    ys.extend([lo[1], hi[1], (lo[1] + hi[1]) * 0.5]);
                }
                let best = |cands: &[f32], targets: &[f32], thr: f32| -> Option<(f32, f32)> {
                    let mut b: Option<(f32, f32)> = None;
                    for c in cands {
                        for t in targets {
                            let d = t - c;
                            if d.abs() <= thr && b.map(|x| d.abs() < x.0.abs()).unwrap_or(true) {
                                b = Some((d, *t));
                            }
                        }
                    }
                    b
                };
                let mut guides = Vec::new();
                match drag {
                    ThumbDrag::Move { id, grab, orig } => {
                        let (dx, dy) = (n[0] - grab[0], n[1] - grab[1]);
                        let mut it = orig.clone();
                        it.a = [orig.a[0] + dx, orig.a[1] + dy];
                        it.b = [orig.b[0] + dx, orig.b[1] + dy];
                        let (lo, hi) = it.bounds(&text);
                        let mut sx = 0.0;
                        let mut sy = 0.0;
                        if let Some((d, t)) = best(&[lo[0], hi[0], (lo[0] + hi[0]) * 0.5], &xs, tx) {
                            sx = d;
                            guides.push((true, t));
                        }
                        if let Some((d, t)) = best(&[lo[1], hi[1], (lo[1] + hi[1]) * 0.5], &ys, ty) {
                            sy = d;
                            guides.push((false, t));
                        }
                        it.a = [it.a[0] + sx, it.a[1] + sy];
                        it.b = [it.b[0] + sx, it.b[1] + sy];
                        if let Some(x) = doc.item_mut(id) {
                            *x = it;
                        }
                    }
                    ThumbDrag::Handle { id, which, orig } => {
                        let mut q = n;
                        if let Some((d, t)) = best(&[q[0]], &xs, tx) {
                            q[0] += d;
                            guides.push((true, t));
                        }
                        if let Some((d, t)) = best(&[q[1]], &ys, ty) {
                            q[1] += d;
                            guides.push((false, t));
                        }
                        // Pictures and circles keep their proportions (Maj frees a circle into an oval).
                        let shift = ui.input(|i| i.modifiers.shift);
                        let image_ratio = if orig.kind == ThumbKind::Image {
                            self.thumb_images.get(&orig.path).map(|i| i.height() as f32 / i.width().max(1) as f32 * 16.0 / 9.0)
                        } else if orig.kind == ThumbKind::Emoji {
                            Some(16.0 / 9.0)
                        } else if orig.kind == ThumbKind::Ellipse && !shift {
                            let w = (orig.b[0] - orig.a[0]).abs();
                            (w > 1e-4).then(|| (orig.b[1] - orig.a[1]).abs() / w)
                        } else {
                            None
                        };
                        let mut it = orig.clone();
                        if it.kind.is_segment() {
                            if which == 0 {
                                it.a = q;
                            } else {
                                it.b = q;
                            }
                        } else if it.kind == ThumbKind::Text {
                            let (_, oh) = text_size(&orig, &text);
                            let nh = (q[1] - orig.a[1]).max(0.02);
                            it.size = (orig.size * nh / oh.max(1e-3)).clamp(0.02, 0.6);
                            guides.clear();
                        } else {
                            let (mut lo, mut hi) = orig.bounds(&text);
                            match which {
                                0 => lo = q,
                                1 => {
                                    hi[0] = q[0];
                                    lo[1] = q[1];
                                }
                                2 => hi = q,
                                _ => {
                                    lo[0] = q[0];
                                    hi[1] = q[1];
                                }
                            }
                            // Height follows width.
                            if let Some(r) = image_ratio {
                                let h = (hi[0] - lo[0]).abs() * r;
                                if which <= 1 {
                                    lo[1] = hi[1] - h;
                                } else {
                                    hi[1] = lo[1] + h;
                                }
                            }
                            it.a = [lo[0].min(hi[0]), lo[1].min(hi[1])];
                            it.b = [lo[0].max(hi[0]), lo[1].max(hi[1])];
                        }
                        if let Some(x) = doc.item_mut(id) {
                            *x = it;
                        }
                    }
                }
                self.thumb_guides = guides;
            }
        }
        if resp.drag_stopped() {
            self.thumb_drag = None;
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                self.thumb_sel = hit_item(doc, p);
            }
        }
        // Cursor: hand over items, arrows over handles.
        if let Some(p) = resp.hover_pos() {
            let on_handle = self
                .thumb_sel
                .and_then(|id| doc.items.iter().find(|i| i.id == id))
                .map(|it| handles(it).iter().any(|h| (to_s(*h) - p).length() <= HANDLE_PX + 3.0))
                .unwrap_or(false);
            if on_handle {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            } else if hit_item(doc, p).is_some() {
                ui.ctx().set_cursor_icon(if self.thumb_drag.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }
        }

        // ---------- overlay: snap guides, selection ----------
        for (vertical, t) in &self.thumb_guides {
            let (a, b) = if *vertical { (to_s([*t, 0.0]), to_s([*t, 1.0])) } else { (to_s([0.0, *t]), to_s([1.0, *t])) };
            painter.line_segment([a, b], Stroke::new(1.5, Color32::from_rgb(255, 220, 60)));
        }
        if let Some(it) = self.thumb_sel.and_then(|id| doc.items.iter().find(|i| i.id == id)) {
            if !it.kind.is_segment() {
                let (lo, hi) = it.bounds(&text);
                painter.rect_stroke(Rect::from_min_max(to_s(lo), to_s(hi)), 0.0, Stroke::new(1.0, Color32::from_white_alpha(200)), StrokeKind::Outside);
            }
            for h in handles(it) {
                let c = to_s(h);
                painter.circle_filled(c, HANDLE_PX, ACCENT);
                painter.circle_stroke(c, HANDLE_PX, Stroke::new(1.5, Color32::WHITE));
            }
        }
    }

    fn thumb_tools(&mut self, ui: &mut egui::Ui, doc: &mut ThumbDoc) {
        ui.spacing_mut().slider_width = 120.0;
        section(ui, "🖼 Fond", |ui| {
            let mode = match doc.background {
                ThumbBg::Color(_) => 0,
                ThumbBg::Frame(_) => 1,
                ThumbBg::File(_) => 2,
            };
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(mode == 1, "🎞 Image de la vidéo").clicked() && mode != 1 {
                    doc.background = ThumbBg::Frame(self.t);
                }
                if ui.selectable_label(mode == 2, "📂 Fichier").clicked() {
                    self.thumb_pick_image(true);
                }
                if ui.selectable_label(mode == 0, "🎨 Couleur unie").clicked() && mode != 0 {
                    doc.background = ThumbBg::Color([24, 32, 58, 255]);
                }
            });
            match &mut doc.background {
                ThumbBg::Color(c) => {
                    ui.horizontal(|ui| {
                        ui.label("Couleur");
                        color_edit(ui, c);
                    });
                }
                ThumbBg::Frame(t) => {
                    let total = self.p.duration().max(0.04);
                    ui.horizontal(|ui| {
                        ui.label("Moment");
                        ui.add(egui::Slider::new(t, 0.0..=total).custom_formatter(|v, _| fmt_time(v)));
                    });
                    if ui.button("📍 Prendre l'image à la ligne rouge").on_hover_text("Utilise l'image affichée dans le lecteur").clicked() {
                        *t = self.t;
                    }
                }
                ThumbBg::File(p) => {
                    let name = std::path::Path::new(p.as_str()).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    ui.label(RichText::new(name).color(WEAK));
                }
            }
        });
        section(ui, "➕ Ajouter", |ui| {
            ui.horizontal_wrapped(|ui| {
                let add = |doc: &mut ThumbDoc, k: ThumbKind| Some(doc.add(k));
                let mut new_id = None;
                if ui.button("🔤 Texte").clicked() {
                    new_id = add(doc, ThumbKind::Text);
                }
                if ui.button("🖼 Image…").on_hover_text("Une photo ou un logo par-dessus le fond").clicked() {
                    self.thumb_pick_image(false);
                }
                if ui.button("➡ Flèche").clicked() {
                    new_id = add(doc, ThumbKind::Arrow);
                }
                if ui.button("📏 Trait").clicked() {
                    new_id = add(doc, ThumbKind::Line);
                }
                if ui.button("⬜ Rectangle").clicked() {
                    new_id = add(doc, ThumbKind::Rect);
                }
                if ui.button("⭕ Cercle").on_hover_text("Un cercle qui reste rond. Maintenez Maj en tirant un coin pour en faire un ovale.").clicked() {
                    new_id = add(doc, ThumbKind::Ellipse);
                }
                let open = self.emoji_open == Some("thumb_add");
                if self.emoji_toggle(ui, open, "Émoji").on_hover_text("Un émoji en couleur, que l'on peut agrandir").clicked() {
                    self.emoji_open = if open { None } else { Some("thumb_add") };
                }
                if new_id.is_some() {
                    self.thumb_sel = new_id;
                }
            });
            if self.emoji_open == Some("thumb_add") {
                ui.label(RichText::new("Cliquez sur un émoji pour l'ajouter :").small().color(WEAK));
                if let Some(c) = self.emoji_grid(ui) {
                    let id = doc.add(ThumbKind::Emoji);
                    if let Some(it) = doc.item_mut(id) {
                        it.text = c.to_string();
                    }
                    self.thumb_sel = Some(id);
                    self.emoji_open = None;
                }
            }
        });
        let sel = self.thumb_sel.and_then(|id| doc.items.iter().position(|i| i.id == id));
        if let Some(k) = sel {
            let kind = doc.items[k].kind;
            let mut act: Option<&str> = None;
            section(ui, &format!("✏ {}", kind.label()), |ui| {
                let it = &mut doc.items[k];
                match kind {
                    ThumbKind::Text => {
                        ui.add(egui::TextEdit::multiline(&mut it.text).desired_rows(2).desired_width(f32::INFINITY));
                        ui.horizontal(|ui| {
                            ui.label("Police");
                            font_combo(ui, "thumb_font", &mut it.font);
                        });
                        let open = self.emoji_open == Some("thumb_text");
                        if self.emoji_toggle(ui, open, "Ajouter un émoji au texte").clicked() {
                            self.emoji_open = if open { None } else { Some("thumb_text") };
                        }
                        if open {
                            if let Some(c) = self.emoji_grid(ui) {
                                it.text.push(c);
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.label("Taille");
                            let mut pct = it.size * 100.0;
                            if ui.add(egui::Slider::new(&mut pct, 2.0..=40.0).suffix(" %").max_decimals(0)).changed() {
                                it.size = pct / 100.0;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Couleur");
                            color_edit(ui, &mut it.color);
                            let mut has = it.outline.is_some();
                            if ui.checkbox(&mut has, "Contour").changed() {
                                it.outline = if has { Some([0, 0, 0, 255]) } else { None };
                            }
                            if let Some(o) = it.outline.as_mut() {
                                color_edit(ui, o);
                            }
                        });
                    }
                    ThumbKind::Emoji => {
                        ui.label(RichText::new("Tirez un coin pour l'agrandir. Pour le changer, cliquez sur un autre émoji :").small().color(WEAK));
                        if let Some(c) = self.emoji_grid(ui) {
                            it.text = c.to_string();
                        }
                    }
                    ThumbKind::Image => {
                        let name = std::path::Path::new(&it.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        ui.label(RichText::new(name).color(WEAK));
                        ui.label(RichText::new("Tirez un coin pour la redimensionner (elle garde ses proportions).").small().color(WEAK));
                    }
                    _ => {
                        ui.horizontal(|ui| {
                            ui.label(if kind.is_segment() { "Couleur" } else { "Bord" });
                            color_edit(ui, &mut it.color);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Épaisseur");
                            let min = if kind.is_segment() { 0.3 } else { 0.0 };
                            let mut pct = it.width * 100.0;
                            if ui.add(egui::Slider::new(&mut pct, min..=8.0).suffix(" %").max_decimals(1)).changed() {
                                it.width = pct / 100.0;
                            }
                        });
                        if matches!(kind, ThumbKind::Rect | ThumbKind::Ellipse) {
                            // Background of the shape: a colour and its opacity (0 % = no background).
                            let mut f = it.fill.unwrap_or([0, 0, 0, 0]);
                            ui.horizontal(|ui| {
                                ui.label("Fond");
                                let mut opaque = [f[0], f[1], f[2], 255];
                                if color_edit(ui, &mut opaque) {
                                    f = [opaque[0], opaque[1], opaque[2], if f[3] == 0 { 255 } else { f[3] }];
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Opacité");
                                let mut pct = (f[3] as f32 / 255.0 * 100.0).round();
                                if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").max_decimals(0)).on_hover_text("0 % : pas de fond, 100 % : fond plein").changed() {
                                    f[3] = (pct / 100.0 * 255.0).round() as u8;
                                }
                            });
                            it.fill = if f[3] == 0 && it.fill.is_none() { None } else { Some(f) };
                        }
                    }
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("⬆ Devant").on_hover_text("Passe par-dessus les autres éléments").clicked() {
                        act = Some("front");
                    }
                    if ui.button("⬇ Derrière").on_hover_text("Passe sous les autres éléments").clicked() {
                        act = Some("back");
                    }
                    if ui.button("⎘ Copie").clicked() {
                        act = Some("copy");
                    }
                    if ui.button("🗑 Supprimer").on_hover_text("Touche Suppr").clicked() {
                        act = Some("delete");
                    }
                });
            });
            match act {
                Some("front") => {
                    let it = doc.items.remove(k);
                    doc.items.push(it);
                }
                Some("back") => {
                    let it = doc.items.remove(k);
                    doc.items.insert(0, it);
                }
                Some("copy") => {
                    let mut it = doc.items[k].clone();
                    it.id = doc.next_id;
                    doc.next_id += 1;
                    for p in [&mut it.a, &mut it.b] {
                        p[0] += 0.03;
                        p[1] += 0.03;
                    }
                    self.thumb_sel = Some(it.id);
                    doc.items.push(it);
                }
                Some("delete") => {
                    doc.items.remove(k);
                    self.thumb_sel = None;
                }
                _ => {}
            }
        } else if !doc.items.is_empty() {
            ui.label(RichText::new("Cliquez sur un élément de la vignette pour le régler.").color(WEAK));
        }
        section(ui, "💾 Enregistrer", |ui| {
            ui.horizontal(|ui| {
                ui.label("Taille");
                ui.selectable_value(&mut self.thumb_out_h, 720, "1280 × 720");
                ui.selectable_value(&mut self.thumb_out_h, 1080, "1920 × 1080");
            });
            if ui.add(accent_button("💾  Enregistrer la vignette…", 14.0)).on_hover_text("En PNG ou JPG, prête pour YouTube ou les réseaux").clicked() {
                self.thumb_save_dialog();
            }
        });
    }

    fn thumb_pick_image(&mut self, background: bool) {
        if self.busy.iter().any(|b| b == "dialog") {
            return;
        }
        self.busy.push("dialog".into());
        self.background(move || {
            let file = rfd::FileDialog::new()
                .set_title(if background { "Choisissez l'image de fond" } else { "Choisissez une image à ajouter" })
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif", "PNG", "JPG", "JPEG", "WEBP"])
                .pick_file();
            Bg::ThumbPicked(file, background)
        });
    }

    pub fn thumb_picked(&mut self, file: Option<PathBuf>, background: bool) {
        let Some(path) = file else { return };
        let p = path.to_string_lossy().into_owned();
        let Some(img) = self.thumb_images.get(&p) else {
            self.toast("⚠ Cette image n'a pas pu être lue.", ToastKind::Warn);
            return;
        };
        let mut doc = self.p.thumbnail.clone().unwrap_or_default();
        if background {
            doc.background = ThumbBg::File(p);
        } else {
            let id = doc.add(ThumbKind::Image);
            if let Some(it) = doc.item_mut(id) {
                it.path = p;
                let w = 0.4;
                let h = w * img.height() as f32 / img.width().max(1) as f32 * 16.0 / 9.0;
                it.a = [0.5 - w * 0.5, 0.5 - h * 0.5];
                it.b = [0.5 + w * 0.5, 0.5 + h * 0.5];
            }
            self.thumb_sel = Some(id);
        }
        self.checkpoint("Vignette");
        self.p.thumbnail = Some(doc);
    }

    fn thumb_save_dialog(&mut self) {
        if self.busy.iter().any(|b| b == "dialog") {
            return;
        }
        self.busy.push("dialog".into());
        let name = format!("{} - vignette.png", self.p.name);
        let dir = self.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf()));
        self.background(move || {
            let mut d = rfd::FileDialog::new().set_title("Enregistrer la vignette").set_file_name(name).add_filter("PNG", &["png"]).add_filter("JPG", &["jpg", "jpeg"]);
            if let Some(dir) = dir {
                d = d.set_directory(dir);
            }
            Bg::ThumbSaveTo(d.save_file())
        });
    }

    pub fn thumb_save_to(&mut self, path: Option<PathBuf>) {
        let Some(mut path) = path else { return };
        let Some(doc) = self.p.thumbnail.clone() else { return };
        let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
            path.set_extension("png");
        }
        let h = self.thumb_out_h.max(360);
        let w = h * 16 / 9;
        let img = self.render_thumbnail(&doc, w, h);
        let result = if matches!(ext.as_str(), "jpg" | "jpeg") {
            image::DynamicImage::ImageRgba8(img).to_rgb8().save(&path)
        } else {
            img.save(&path)
        };
        match result {
            Ok(()) => self.toast(format!("🖼 Vignette enregistrée : {}", path.display()), ToastKind::Success),
            Err(e) => self.toast(format!("⚠ La vignette n'a pas pu être enregistrée : {e}"), ToastKind::Warn),
        }
    }
}
