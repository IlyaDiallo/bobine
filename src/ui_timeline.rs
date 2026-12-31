//! The timeline: tracks, clips, ruler, playhead, drag & drop, trimming and snapping.

use crate::app::*;
use crate::features::Feature;
use crate::model::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Shape, Stroke, StrokeKind};

const HEADER: f32 = 136.0;
const RULER: f32 = 26.0;
const SCROLLBAR: f32 = 10.0;
const PLAYHEAD: Color32 = Color32::from_rgb(255, 72, 72);

#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Left,
    Body,
    Right,
}

fn clip_color(kind: MediaKind, media_color: [u8; 4]) -> Color32 {
    match kind {
        MediaKind::Video => Color32::from_rgb(52, 98, 170),
        MediaKind::Image => Color32::from_rgb(38, 128, 132),
        MediaKind::Title => Color32::from_rgb(126, 76, 178),
        MediaKind::Audio => Color32::from_rgb(46, 140, 86),
        MediaKind::TestPattern => Color32::from_rgb(90, 96, 110),
        MediaKind::Animation => Color32::from_rgb(170, 110, 40),
        MediaKind::Color => {
            let c = media_color;
            Color32::from_rgb(c[0], c[1], c[2])
        }
    }
}

fn readable_on(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 160.0 { Color32::from_rgb(20, 20, 24) } else { Color32::WHITE }
}

impl App {
    pub fn timeline(&mut self, ui: &mut egui::Ui) {
        self.timeline_toolbar(ui);
        ui.add_space(2.0);
        self.timeline_canvas(ui);
    }

    fn timeline_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Rarely used buttons shrink to their icon when the window is not wide enough.
            let cui = self.s.compact();
            let compact = cui || (self.on(Feature::MultiTrack) && ui.available_width() < 1700.0);
            let lb = |icon: &str, text: &str| if compact { icon.to_string() } else { format!("{icon} {text}") };
            // In the compact interface the main buttons show only their icon too.
            let lc = |icon: &str, text: &str| if cui { icon.to_string() } else { format!("{icon} {text}") };
            if !cui {
                ui.label(RichText::new("🎞 Frise de montage").strong().size(15.0));
                ui.add_space(8.0);
            }
            let cut_tip = if self.s.all_tracks {
                "Coupe en deux, à la ligne rouge, tout ce qui se trouve sur toutes les pistes (touche S)."
            } else {
                "Coupe en deux le clip choisi situé sous la ligne rouge (touche S)."
            };
            if ui.button(lc("✂", "Couper ici")).on_hover_text(cut_tip).clicked() {
                self.split_at_playhead();
            }
            let mut all = self.s.all_tracks;
            if ui
                .toggle_value(&mut all, lc("🔗", "Toutes les pistes"))
                .on_hover_text(
                    "Activé : « Couper ici » coupe toutes les pistes ensemble, et cliquer sur un clip choisit aussi ce qui est au même endroit sur les autres pistes.\n\
                     Ainsi, supprimer enlève le même passage partout et la suite se rapproche sans décaler le son par rapport à l'image.\n\
                     Désactivé : chaque piste se coupe et se choisit séparément ; une suppression laisse alors un vide.\n\
                     Astuce : Ctrl + clic ajoute ou retire un clip du choix, Ctrl + A choisit tout.",
                )
                .changed()
            {
                self.s.all_tracks = all;
                self.s.save();
                if let Some(id) = self.sel {
                    self.select_clip(id, false);
                }
            }
            let has_sel = self.sel.is_some();
            let n_sel = self.selection().len();
            let tip = "Supprime les clips choisis (touche Suppr ; Ctrl + clic pour en choisir plusieurs). La suite se rapproche seulement si le même passage est enlevé sur toutes les pistes ; sinon un vide est laissé pour garder le son calé sur l'image.";
            if ui.add_enabled(has_sel, egui::Button::new(lc("🗑", "Supprimer"))).on_hover_text(tip).on_disabled_hover_text("Cliquez d'abord sur un clip.").clicked() {
                self.delete_selected(true);
            }
            if self.on(Feature::FreePlacement)
                && ui
                    .add_enabled(has_sel, egui::Button::new(lb("⊟", "Retirer")))
                    .on_hover_text("Retire le clip en laissant un vide à sa place (Maj+Suppr).")
                    .clicked()
            {
                self.delete_selected(false);
            }
            if n_sel > 1 {
                ui.label(RichText::new(format!("{n_sel} clips choisis")).color(ACCENT)).on_hover_text("Les réglages du panneau de droite s'appliquent à tous. Échap pour annuler le choix.");
            }
            if self.on(Feature::Markers) && ui.button(lb("🚩", "Marqueur")).on_hover_text("Pose un repère à la tête de lecture (touche M).").clicked() {
                self.add_marker();
            }
            if self.on(Feature::FreePlacement) {
                let mut mag = self.p.magnetic;
                if ui
                    .toggle_value(&mut mag, lb("📎", "Aimant"))
                    .on_hover_text("Activé : les clips de la piste Vidéo se collent les uns aux autres, sans trou.\nDésactivé : placement libre.")
                    .changed()
                {
                    self.checkpoint("Aimant");
                    self.p.magnetic = mag;
                    self.p.pack();
                }
            }
            if self.on(Feature::MultiTrack) {
                if ui.button(if compact { "➕🎞".to_string() } else { "➕ Piste vidéo".to_string() }).on_hover_text("Ajoute une piste au-dessus pour superposer des images.").clicked() {
                    self.checkpoint("Ajouter une piste");
                    let n = self.p.tracks.iter().filter(|t| t.kind == TrackKind::Video).count() + 1;
                    self.p.tracks.push(Track { name: format!("Vidéo {n}"), kind: TrackKind::Video, muted: false, hidden: false, locked: false });
                }
                if ui.button(if compact { "➕🎵".to_string() } else { "➕ Piste audio".to_string() }).on_hover_text("Ajoute une piste pour un autre son (voix, bruitages…).").clicked() {
                    self.checkpoint("Ajouter une piste");
                    let n = self.p.tracks.iter().filter(|t| t.kind == TrackKind::Audio).count() + 1;
                    self.p.tracks.push(Track { name: format!("Son {n}"), kind: TrackKind::Audio, muted: false, hidden: false, locked: false });
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let width = ui.available_width().max(200.0) + 400.0;
                if ui.button(lc("↔", "Tout voir")).on_hover_text("Tout voir : ajuste le zoom pour voir tout le montage.").clicked() {
                    let _ = width;
                    self.fit_all((ui.ctx().content_rect().width() - HEADER - 40.0).max(200.0));
                }
                let mut z = self.pps.ln();
                if ui
                    .add(egui::Slider::new(&mut z, MIN_PPS.ln()..=MAX_PPS.ln()).show_value(false))
                    .on_hover_text("Zoom de la frise (Ctrl + molette, touches + et −)")
                    .changed()
                {
                    self.pps = z.exp();
                }
                ui.label("🔍");
            });
        });
    }

    /// « Tout voir »: the whole film in `canvas` pixels of timeline.
    pub fn fit_all(&mut self, canvas: f32) {
        let d = self.p.duration().max(5.0);
        self.pps = (canvas / d as f32 * 0.95).clamp(MIN_PPS, MAX_PPS);
        self.scroll = 0.0;
    }

    fn snap(&self, t: f64, exclude: Option<u64>) -> (f64, Option<f64>) {
        let thr = 9.0 / self.pps as f64;
        let mut best: Option<(f64, f64)> = None;
        let mut consider = |c: f64| {
            let d = (c - t).abs();
            if d <= thr && best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, c));
            }
        };
        consider(0.0);
        consider(self.t);
        for m in &self.p.markers {
            consider(m.time);
        }
        for c in &self.p.clips {
            if Some(c.id) == exclude {
                continue;
            }
            consider(c.start);
            consider(c.end());
        }
        match best {
            Some((_, c)) => (c, Some(c)),
            None => (t, None),
        }
    }

    fn timeline_canvas(&mut self, ui: &mut egui::Ui) {
        let order = self.p.track_order();
        // Sound tracks are a little taller, to show the waveform.
        let heights: Vec<f32> = order.iter().map(|&i| if i == MAIN_TRACK { 72.0 } else if self.p.tracks[i].kind == TrackKind::Audio { 62.0 } else { 46.0 }).collect();
        let tracks_h: f32 = heights.iter().sum();
        let avail = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(vec2(avail.x, avail.y.max(120.0)), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let x0 = rect.left() + HEADER;
        let canvas = Rect::from_min_max(pos2(x0, rect.top()), pos2(rect.right(), rect.bottom() - SCROLLBAR));
        let tracks_area = Rect::from_min_max(pos2(rect.left(), rect.top() + RULER), pos2(rect.right(), rect.bottom() - SCROLLBAR));
        let max_v = (tracks_h - tracks_area.height()).max(0.0);
        let mut vscroll = ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new("tl_vscroll"))).unwrap_or(0.0).clamp(0.0, max_v);
        // Pictures for checks can show the bottom tracks (sound).
        if self.screenshot.is_some() && std::env::var_os("BOBINE_SHOT_TIMELINE_BOTTOM").is_some() {
            vscroll = max_v;
        }

        // Wheel: zoom with Ctrl, vertical over the headers, horizontal elsewhere.
        if resp.hovered() {
            let (delta, zoom, hover) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
            if zoom != 1.0 {
                if let Some(h) = hover {
                    let t_at = self.scroll + ((h.x - x0) / self.pps) as f64;
                    self.pps = (self.pps * zoom).clamp(MIN_PPS, MAX_PPS);
                    self.scroll = (t_at - ((h.x - x0) / self.pps) as f64).max(0.0);
                }
            } else if hover.map(|h| h.x < x0).unwrap_or(false) && max_v > 0.0 {
                vscroll = (vscroll - delta.y).clamp(0.0, max_v);
            } else {
                let d = if delta.x.abs() > 0.0 { delta.x } else { delta.y };
                self.scroll = (self.scroll - (d / self.pps) as f64).max(0.0);
            }
        }
        // Follow the playhead while playing.
        if self.playing && self.mode == PlayerMode::Project {
            let x = x0 + ((self.t - self.scroll) as f32) * self.pps;
            if x > canvas.right() - 20.0 || x < x0 {
                self.scroll = (self.t - (canvas.width() * 0.1 / self.pps) as f64).max(0.0);
            }
        }

        let pps = self.pps;
        let scroll = self.scroll;
        let to_x = move |t: f64| x0 + ((t - scroll) as f32) * pps;
        let to_t = move |x: f32| scroll + ((x - x0) / pps) as f64;

        // Rows.
        let mut rows: Vec<(usize, Rect)> = Vec::new();
        let mut y = tracks_area.top() - vscroll;
        for (k, &ti) in order.iter().enumerate() {
            rows.push((ti, Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), heights[k]))));
            y += heights[k];
        }
        let row_of = |ti: usize| rows.iter().find(|r| r.0 == ti).map(|r| r.1);
        #[cfg(test)]
        for (ti, r) in &rows {
            // Track rows, with x = time 0 and the width of one second (for checks).
            self.test_rects.push((format!("track{ti}"), Rect::from_min_size(pos2(to_x(0.0), r.top()), vec2(pps, r.height()))));
        }
        let row_at = |py: f32| rows.iter().find(|r| r.1.y_range().contains(py) && tracks_area.y_range().contains(py)).map(|r| r.0);

        // Hit testing.
        let hit = |app: &App, pos: egui::Pos2| -> Option<(u64, Zone)> {
            if pos.x < x0 || !tracks_area.contains(pos) {
                return None;
            }
            let ti = row_at(pos.y)?;
            let mut found = None;
            for c in app.p.clips.iter().filter(|c| c.track == ti) {
                let (xs, xe) = (to_x(c.start), to_x(c.end()));
                if pos.x >= xs - 3.0 && pos.x <= xe + 3.0 {
                    let w = xe - xs;
                    let edge = if w > 24.0 { 7.0 } else { (w / 4.0).max(2.0) };
                    let z = if pos.x - xs < edge {
                        Zone::Left
                    } else if xe - pos.x < edge {
                        Zone::Right
                    } else {
                        Zone::Body
                    };
                    found = Some((c.id, z));
                }
            }
            found
        };

        let hover = ui.input(|i| i.pointer.hover_pos());
        if let Some(h) = hover {
            if rect.contains(h) && self.drag.is_none() {
                match hit(self, h) {
                    Some((id, z)) if !self.p.clip(id).map(|c| self.p.tracks[c.track].locked).unwrap_or(true) => {
                        ui.ctx().set_cursor_icon(if z == Zone::Body { egui::CursorIcon::Grab } else { egui::CursorIcon::ResizeHorizontal });
                    }
                    _ => {}
                }
            }
        }

        // ---------- interactions ----------
        if resp.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).or(hover).unwrap_or(rect.center());
            self.playing = false;
            if origin.y > rect.bottom() - SCROLLBAR - 1.0 {
                self.drag = Some(Drag { kind: DragKind::Scrollbar { grab: origin.x }, orig: None, changed: false, filler: None });
            } else if origin.x < x0 {
                self.drag = None;
            } else if origin.y < rect.top() + RULER {
                self.drag = Some(Drag { kind: DragKind::Scrub, orig: None, changed: false, filler: None });
            } else {
                match hit(self, origin) {
                    Some((id, zone)) if !self.p.clip(id).map(|c| self.p.tracks[c.track].locked).unwrap_or(true) => {
                        let c = self.p.clip(id).cloned();
                        if !self.is_selected(id) {
                            self.select_clip(id, ui.input(|i| i.modifiers.command || i.modifiers.shift));
                        } else if self.sel != Some(id) {
                            // Show the grabbed clip in the settings panel, keep the others chosen.
                            let old = self.sel.replace(id);
                            self.sel_more.retain(|x| *x != id);
                            self.sel_more.extend(old);
                        }
                        let kind = match zone {
                            Zone::Left => DragKind::TrimLeft { clip: id },
                            Zone::Right => DragKind::TrimRight { clip: id },
                            Zone::Body => DragKind::Move { clip: id, grab_dt: to_t(origin.x) - c.as_ref().map(|c| c.start).unwrap_or(0.0) },
                        };
                        // A black hole next to the trimmed side: lengthening the clip eats into it.
                        let filler = match zone {
                            Zone::Left => self.p.filler_next_to(id, false),
                            Zone::Right => self.p.filler_next_to(id, true),
                            Zone::Body => None,
                        };
                        self.drag = Some(Drag { kind, orig: c, changed: false, filler });
                    }
                    _ => self.drag = Some(Drag { kind: DragKind::Scrub, orig: None, changed: false, filler: None }),
                }
            }
            if matches!(self.drag.as_ref().map(|d| d.kind), Some(DragKind::Scrub)) {
                self.mode = PlayerMode::Project;
            }
        }
        if resp.dragged() {
            if let (Some(pos), Some(drag)) = (resp.interact_pointer_pos(), self.drag.as_ref()) {
                let kind = drag.kind;
                let orig = drag.orig.clone();
                let filler = drag.filler.clone();
                let changed = drag.changed;
                let fr = self.p.frame();
                match kind {
                    DragKind::Scrub => {
                        let (t, _) = self.snap(to_t(pos.x).max(0.0), None);
                        self.t = t.clamp(0.0, self.p.duration().max(0.0));
                        self.snap_line = None;
                    }
                    DragKind::Scrollbar { .. } => {
                        let total = (self.p.duration() + 10.0).max((canvas.width() / pps) as f64);
                        let dx = resp.drag_delta().x;
                        self.scroll = (self.scroll + (dx / canvas.width()) as f64 * total).max(0.0);
                    }
                    DragKind::Move { clip, grab_dt } => {
                        let Some(o) = orig else { return };
                        if !changed {
                            self.checkpoint("Déplacer un clip");
                        }
                        let raw = (to_t(pos.x) - grab_dt).max(0.0);
                        let (s1, l1) = self.snap(raw, Some(clip));
                        let (e1, l2) = self.snap(raw + o.duration(), Some(clip));
                        let (ns, line) = match (l1, l2) {
                            (Some(_), Some(_)) if (e1 - raw - o.duration()).abs() < (s1 - raw).abs() => (e1 - o.duration(), l2),
                            (Some(_), _) => (s1, l1),
                            (None, Some(_)) => (e1 - o.duration(), l2),
                            _ => (raw, None),
                        };
                        let mut track = self.p.clip(clip).map(|c| c.track).unwrap_or(o.track);
                        if let Some(ti) = row_at(pos.y) {
                            let tk = &self.p.tracks[ti];
                            if tk.kind == self.p.tracks[o.track].kind && !tk.locked {
                                track = ti;
                            }
                        }
                        if self.p.is_magnetic(track) {
                            // Magnetic track: the clip changes place with its neighbours as it is dragged.
                            let ptr = to_t(pos.x).max(0.0);
                            let k = self.p.place_for_pointer(clip, ptr);
                            if let Some(c) = self.p.clip_mut(clip) {
                                if c.track != track {
                                    c.track = track;
                                    c.start = -1.0;
                                }
                            }
                            self.p.move_to_place(clip, k);
                            self.snap_line = None;
                            self.rev += 1;
                        } else {
                            if let Some(c) = self.p.clip_mut(clip) {
                                c.start = ns.max(0.0);
                                c.track = track;
                            }
                            if self.p.is_magnetic(o.track) {
                                self.p.pack();
                            }
                            self.snap_line = line;
                            self.rev += 1;
                        }
                    }
                    DragKind::TrimLeft { clip } => {
                        let Some(o) = orig else { return };
                        if !changed {
                            self.checkpoint("Raccourcir un clip");
                        }
                        let infinite = self.p.media(o.media).map(|m| m.kind.infinite()).unwrap_or(true);
                        let (mut ns, line) = self.snap(to_t(pos.x), Some(clip));
                        let min_start = if infinite { 0.0 } else { (o.start - o.src_in / o.speed).max(0.0) };
                        let lo = min_start.min(o.start);
                        ns = ns.min(o.end() - fr).max(lo);
                        if let Some(c) = self.p.clip_mut(clip) {
                            c.src_in = o.src_in + (ns - o.start) * o.speed;
                            c.start = ns;
                            c.fade_in = c.fade_in.min(c.duration() * 0.5);
                        }
                        if let Some(f) = &filler {
                            let grow = self.p.clip(clip).map(|c| c.duration()).unwrap_or(0.0) - o.duration();
                            self.p.set_filler_len(f, f.duration() - grow);
                        }
                        if self.p.is_magnetic(o.track) {
                            self.p.pack();
                        }
                        self.snap_line = line;
                        self.rev += 1;
                    }
                    DragKind::TrimRight { clip } => {
                        let Some(o) = orig else { return };
                        if !changed {
                            self.checkpoint("Raccourcir un clip");
                        }
                        let m = self.p.media(o.media).cloned();
                        let unlimited = m.as_ref().map(|m| m.kind.infinite() || !m.duration_known).unwrap_or(true);
                        let (mut ne, line) = self.snap(to_t(pos.x), Some(clip));
                        let max_end = if unlimited { f64::INFINITY } else { o.start + (m.map(|m| m.duration).unwrap_or(0.0) - o.src_in) / o.speed };
                        ne = ne.clamp(o.start + fr, max_end.max(o.start + fr));
                        if let Some(c) = self.p.clip_mut(clip) {
                            c.src_out = c.src_in + (ne - c.start) * c.speed;
                            c.fade_out = c.fade_out.min(c.duration() * 0.5);
                        }
                        if let Some(f) = &filler {
                            let grow = self.p.clip(clip).map(|c| c.duration()).unwrap_or(0.0) - o.duration();
                            self.p.set_filler_len(f, f.duration() - grow);
                        }
                        if self.p.is_magnetic(o.track) {
                            self.p.pack();
                        }
                        self.snap_line = line;
                        self.rev += 1;
                    }
                }
                if let Some(d) = self.drag.as_mut() {
                    if !matches!(kind, DragKind::Scrub | DragKind::Scrollbar { .. }) {
                        d.changed = true;
                    }
                }
            }
        }
        if resp.drag_stopped() {
            if let Some(d) = self.drag.take() {
                if d.changed {
                    self.p.pack();
                    self.rev += 1;
                    if let (DragKind::Move { .. }, Some(o)) = (d.kind, d.orig) {
                        if let Some(c) = self.p.clip(o.id) {
                            if self.p.is_magnetic(c.track) && !self.p.is_magnetic(o.track) {
                                self.toast("📎 Le clip s'est inséré dans la piste Vidéo.", ToastKind::Info);
                            }
                        }
                    }
                }
            }
            self.snap_line = None;
        }
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if pos.x < x0 {
                    self.header_click(pos, &rows, rect);
                } else if pos.y < rect.top() + RULER {
                    self.mode = PlayerMode::Project;
                    self.t = to_t(pos.x).clamp(0.0, self.p.duration());
                } else if let Some((id, _)) = hit(self, pos) {
                    self.select_clip(id, ui.input(|i| i.modifiers.command || i.modifiers.shift));
                    self.right_tab = RightTab::Clip;
                } else {
                    self.sel = None;
                    self.mode = PlayerMode::Project;
                    self.t = to_t(pos.x).clamp(0.0, self.p.duration());
                }
            }
        }
        if resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if let Some((id, _)) = hit(self, pos) {
                    if let Some(c) = self.p.clip(id) {
                        let t = to_t(pos.x).clamp(c.start, c.end());
                        self.t = t;
                    }
                }
            }
        }
        if resp.secondary_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.ctx_clip = hit(self, pos).map(|h| h.0);
                self.ctx_time = to_t(pos.x).max(0.0);
                self.ctx_track = row_at(pos.y);
                if let Some(id) = self.ctx_clip {
                    if !self.is_selected(id) {
                        self.select_clip(id, false);
                    }
                }
                if pos.x >= x0 && self.ctx_clip.is_none() {
                    self.t = to_t(pos.x).clamp(0.0, self.p.duration());
                }
            }
        }
        resp.context_menu(|ui| self.timeline_menu(ui));

        // Drop of a file from "Mes fichiers".
        let mut ghost: Option<(Rect, String)> = None;
        if let Some(payload) = resp.dnd_hover_payload::<u64>() {
            if let (Some(pos), Some(m)) = (hover, self.p.media(*payload)) {
                let want = if m.kind == MediaKind::Audio { TrackKind::Audio } else { TrackKind::Video };
                let ti = row_at(pos.y).filter(|&t| self.p.tracks[t].kind == want).unwrap_or(if want == TrackKind::Audio {
                    self.p.first_track_of(TrackKind::Audio, false).unwrap_or(MAIN_TRACK)
                } else {
                    MAIN_TRACK
                });
                let fills = m.kind.is_visual() && m.kind != MediaKind::Title;
                let gap = hit(self, pos).map(|h| h.0).and_then(|id| self.p.clip(id).cloned()).filter(|c| fills && self.p.is_filler(c));
                if let (Some(g), Some(r)) = (&gap, row_of(MAIN_TRACK)) {
                    // Over a black hole: the file will take its place.
                    ghost = Some((Rect::from_min_max(pos2(to_x(g.start), r.top() + 3.0), pos2(to_x(g.end()), r.bottom() - 3.0)), format!("Remplir le trou : {}", m.name)));
                } else if let Some(r) = row_of(ti) {
                    let len = if m.kind.infinite() { 5.0 } else { m.duration };
                    let xs = to_x(to_t(pos.x).max(0.0));
                    ghost = Some((Rect::from_min_max(pos2(xs, r.top() + 3.0), pos2(xs + len as f32 * pps, r.bottom() - 3.0)), m.name.clone()));
                }
            }
        }
        if let Some(payload) = resp.dnd_release_payload::<u64>() {
            if let Some(pos) = hover.or(resp.interact_pointer_pos()) {
                let (t, _) = self.snap(to_t(pos.x).max(0.0), None);
                let ti = row_at(pos.y).unwrap_or(MAIN_TRACK);
                let fills = self.p.media(*payload).is_some_and(|m| m.kind.is_visual() && m.kind != MediaKind::Title);
                let under = hit(self, pos).map(|h| h.0).and_then(|id| self.p.clip(id).cloned());
                match under {
                    Some(g) if fills && self.p.is_filler(&g) => {
                        self.fill_gap_with(g.id, *payload);
                    }
                    Some(c) if fills && c.track == MAIN_TRACK && self.p.is_magnetic(MAIN_TRACK) => {
                        // Between two clips: before or after the one under the pointer; the
                        // rest of the film (other tracks too) makes room.
                        let at = if to_t(pos.x) < c.start + c.duration() * 0.5 { c.start } else { c.end() };
                        self.insert_media_at(*payload, at);
                    }
                    _ => {
                        self.add_to_timeline(*payload, Some((ti, t)));
                    }
                }
            }
        }

        // ---------- painting ----------
        painter.rect_filled(rect, 6.0, Color32::from_rgb(20, 22, 27));
        let pc = painter.with_clip_rect(Rect::from_min_max(pos2(x0, tracks_area.top()), canvas.max));
        for (k, (ti, r)) in rows.iter().enumerate() {
            let tr = &self.p.tracks[*ti];
            let fill = if k % 2 == 0 { Color32::from_rgb(27, 30, 36) } else { Color32::from_rgb(24, 26, 32) };
            pc.rect_filled(Rect::from_min_max(pos2(x0, r.top()), pos2(rect.right(), r.bottom())), 0.0, fill);
            pc.line_segment([pos2(x0, r.bottom()), pos2(rect.right(), r.bottom())], Stroke::new(1.0, Color32::from_rgb(36, 39, 46)));
            if tr.locked {
                let mut x = x0 - ((r.top() as i32) % 14) as f32;
                while x < rect.right() {
                    pc.line_segment([pos2(x, r.bottom()), pos2(x + r.height(), r.top())], Stroke::new(1.0, Color32::from_rgb(40, 40, 46)));
                    x += 14.0;
                }
            }
        }

        // Ruler.
        let ruler = Rect::from_min_max(pos2(x0, rect.top()), pos2(rect.right(), rect.top() + RULER));
        painter.rect_filled(ruler, 0.0, Color32::from_rgb(33, 36, 44));
        let steps = [self.p.frame(), 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0, 1800.0, 3600.0, 7200.0];
        let major = steps.iter().copied().find(|s| *s as f32 * pps >= 72.0).unwrap_or(14400.0);
        let minor = major / 5.0;
        let rp = painter.with_clip_rect(ruler);
        let t_end = to_t(rect.right());
        let mut tk = (scroll / minor).floor() * minor;
        while tk <= t_end {
            let x = to_x(tk);
            let is_major = ((tk / major).round() * major - tk).abs() < minor * 0.1;
            let h = if is_major { 10.0 } else { 5.0 };
            rp.line_segment([pos2(x, ruler.bottom() - h), pos2(x, ruler.bottom())], Stroke::new(1.0, Color32::from_rgb(110, 116, 128)));
            if is_major {
                let label = if major < 1.0 { fmt_time(tk) } else { let s = tk.round() as u64; format!("{}:{:02}", s / 60, s % 60) };
                rp.text(pos2(x + 3.0, ruler.top() + 3.0), Align2::LEFT_TOP, label, FontId::proportional(11.0), Color32::from_rgb(170, 175, 186));
            }
            tk += minor;
        }

        // Clips.
        let sel = self.sel;
        let more = self.sel_more.clone();
        let mut want_waves: Vec<u64> = Vec::new();
        let show_kf = self.on(Feature::Keyframes);
        let has_ffmpeg = crate::media::tools().is_some();
        for c in &self.p.clips {
            let Some(r) = row_of(c.track) else { continue };
            let Some(m) = self.p.media(c.media) else { continue };
            let (xs, xe) = (to_x(c.start), to_x(c.end()));
            if xe < x0 || xs > rect.right() {
                continue;
            }
            let cr = Rect::from_min_max(pos2(xs, r.top() + 3.0), pos2(xe.max(xs + 2.0), r.bottom() - 3.0));
            let base = clip_color(m.kind, m.color);
            let clip_p = pc.with_clip_rect(cr.intersect(pc.clip_rect()));
            pc.rect_filled(cr, 5.0, base.gamma_multiply(0.75));
            // Filmstrip: a video shows, in each tile, the film at that moment; other pictures repeat.
            let thumb = self.thumbs.get(&m.id).cloned();
            let strip_path = m.path.clone().filter(|_| m.kind == MediaKind::Video && has_ffmpeg);
            if (thumb.is_some() || strip_path.is_some()) && matches!(m.kind, MediaKind::Video | MediaKind::Image | MediaKind::TestPattern | MediaKind::Animation) && cr.height() > 30.0 {
                let th = cr.height() - 18.0;
                let tw = th * 16.0 / 9.0;
                // Seconds of film per tile, and the grid of times they are read at.
                let per_tile = tw as f64 / pps as f64 * c.speed.abs().max(1e-3);
                let grid = crate::filmstrip::grid(per_tile);
                let mut x = cr.left();
                let first = ((x0 - cr.left()) / tw).floor().max(0.0);
                x += first * tw;
                let mut n = 0;
                while x < cr.right().min(rect.right()) && n < 200 {
                    let mut tex = None;
                    if let Some(path) = &strip_path {
                        let mid = ((x + tw * 0.5 - cr.left()) as f64 / pps as f64).min(c.duration());
                        let src_t = (c.src_in + mid * c.speed).clamp(0.0, (m.duration - 0.05).max(0.0));
                        tex = self.film.picture(m.id, path, crate::filmstrip::snap(src_t, grid));
                    }
                    if let Some(tex) = tex.or_else(|| thumb.clone()) {
                        clip_p.image(tex.id(), Rect::from_min_size(pos2(x, cr.top() + 18.0), vec2(tw, th)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(200));
                    }
                    x += tw;
                    n += 1;
                }
            }
            // Label band.
            let band = Rect::from_min_max(cr.min, pos2(cr.right(), cr.top() + 18.0));
            clip_p.rect_filled(band, egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, base);
            let fg = readable_on(base);
            let name = match &c.text {
                Some(t) => format!("🔤 {}", t.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("(titre sans texte)")),
                None => format!("{} {}", m.kind.icon(), m.name),
            };
            clip_p.text(pos2(cr.left().max(x0) + 5.0, cr.top() + 2.0), Align2::LEFT_TOP, name, FontId::proportional(12.0), fg);
            // Badges.
            let mut badges = String::new();
            if (c.speed - 1.0).abs() > 1e-3 {
                badges += &format!("{}× ", (c.speed * 100.0).round() / 100.0);
            }
            if !c.filters.is_empty() {
                badges += "✨";
            }
            if c.muted {
                badges += "🔇";
            }
            if !c.zooms.is_empty() {
                badges += "🔍";
            }
            if !badges.is_empty() {
                clip_p.text(pos2(cr.right() - 4.0, cr.top() + 2.0), Align2::RIGHT_TOP, badges, FontId::proportional(11.0), fg);
            }
            // Audio: waveform (scaled by the clip's volume and fades) and volume line.
            if m.kind == MediaKind::Audio {
                let body = Rect::from_min_max(pos2(cr.left(), cr.top() + 18.0), cr.max);
                match self.waves.get(&m.id) {
                    Some(peaks) if body.height() > 6.0 => {
                        let mut mesh = egui::Mesh::default();
                        let color = Color32::from_rgb(170, 225, 185).gamma_multiply(if c.muted { 0.35 } else { 0.85 });
                        let x_from = body.left().max(x0).floor();
                        let x_to = body.right().min(rect.right()).ceil();
                        let dt = 1.0 / pps as f64;
                        let mut x = x_from;
                        while x < x_to {
                            let t0 = to_t(x).max(c.start);
                            let t1 = (t0 + dt).min(c.end());
                            let (a, b) = (c.src_time(t0) * crate::media::WAVE_RATE, c.src_time(t1) * crate::media::WAVE_RATE);
                            let (i0, i1) = (a.floor().max(0.0) as usize, (b.ceil() as usize).max(a.floor() as usize + 1));
                            let peak = peaks.get(i0..i1.min(peaks.len())).and_then(|s| s.iter().max()).copied().unwrap_or(0) as f64 / 255.0;
                            // Fades lower the level too.
                            let local = t0 - c.start;
                            let mut gain = c.volume as f64;
                            if c.fade_in > 0.0 && local < c.fade_in {
                                gain *= local / c.fade_in;
                            }
                            if c.fade_out > 0.0 && c.end() - t0 < c.fade_out {
                                gain *= (c.end() - t0) / c.fade_out;
                            }
                            // Level on a 48 dB scale, like a sound meter: quiet passages stay visible.
                            let lin = (peak * gain).min(1.0);
                            let level = if lin <= 0.0 { 0.0 } else { ((20.0 * lin.log10() + 48.0) / 48.0).clamp(0.0, 1.0) };
                            let hgt = level as f32 * (body.height() - 2.0);
                            if hgt > 0.0 {
                                mesh.add_colored_rect(Rect::from_min_max(pos2(x, body.bottom() - 1.0 - hgt), pos2(x + 1.0, body.bottom() - 1.0)), color);
                            }
                            x += 1.0;
                        }
                        clip_p.add(Shape::mesh(mesh));
                    }
                    Some(_) => {}
                    None => want_waves.push(m.id),
                }
                let vy = body.bottom() - (body.height() - 4.0) * (c.volume / 2.0).clamp(0.0, 1.0) - 2.0;
                let fi = c.fade_in as f32 * pps;
                let fo = c.fade_out as f32 * pps;
                clip_p.add(Shape::line(
                    vec![pos2(cr.left(), body.bottom()), pos2(cr.left() + fi, vy), pos2(cr.right() - fo, vy), pos2(cr.right(), body.bottom())],
                    Stroke::new(1.5, Color32::from_rgb(190, 240, 205)),
                ));
            } else {
                // Fades as dark triangles.
                if c.fade_in > 0.0 {
                    let fw = c.fade_in as f32 * pps;
                    clip_p.add(Shape::convex_polygon(vec![cr.left_top(), pos2(cr.left() + fw, cr.top()), cr.left_bottom()], Color32::from_black_alpha(110), Stroke::NONE));
                }
                if c.fade_out > 0.0 {
                    let fw = c.fade_out as f32 * pps;
                    clip_p.add(Shape::convex_polygon(vec![pos2(cr.right() - fw, cr.top()), cr.right_top(), cr.right_bottom()], Color32::from_black_alpha(110), Stroke::NONE));
                }
            }
            // Transition overlap with the previous clip.
            if let Some(prev_end) = self.p.clips.iter().filter(|o| o.track == c.track && o.id != c.id && o.start < c.start && o.end() > c.start).map(|o| o.end()).reduce(f64::max) {
                let or = Rect::from_min_max(pos2(xs, cr.top()), pos2(to_x(prev_end.min(c.end())), cr.bottom()));
                pc.rect_filled(or, 3.0, Color32::from_white_alpha(40));
                pc.line_segment([or.left_top(), or.right_bottom()], Stroke::new(1.5, Color32::from_white_alpha(160)));
                pc.line_segment([or.left_bottom(), or.right_top()], Stroke::new(1.5, Color32::from_white_alpha(160)));
            }
            // Progressive zooms: a yellow curve of the zoom level (up = zoomed in), with each
            // zoom's magnification at its start.
            if !c.zooms.is_empty() {
                let gx = |sv: f64| to_x(c.start + (sv - c.src_in) / c.speed).clamp(cr.left(), cr.right());
                let top = (cr.top() + 22.0).min(cr.bottom() - 6.0);
                let bot = cr.bottom() - 2.0;
                let most = c.zooms.iter().map(|z| z.amount).fold(1.0f32, f32::max).max(1.01);
                let gy = |z: f32| bot - (z - 1.0) / (most - 1.0) * (bot - top);
                let col = Color32::from_rgb(255, 220, 60);
                let fill = Color32::from_rgba_unmultiplied(255, 210, 40, 55);
                let mut pts = vec![pos2(cr.left(), bot)];
                for (t, z, _, _) in crate::model::zoom_keys(&c.zooms) {
                    pts.push(pos2(gx(t), gy(z)));
                }
                let last_y = pts.last().map(|p| p.y).unwrap_or(bot);
                pts.push(pos2(cr.right(), last_y));
                for w in pts.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if b.x > a.x + 0.3 {
                        clip_p.add(Shape::convex_polygon(vec![pos2(a.x, bot), a, b, pos2(b.x, bot)], fill, Stroke::NONE));
                    }
                }
                clip_p.add(Shape::line(pts.clone(), Stroke::new(4.0, Color32::from_black_alpha(140))));
                clip_p.add(Shape::line(pts.clone(), Stroke::new(2.5, col)));
                for p in &pts[1..pts.len() - 1] {
                    clip_p.circle_filled(*p, 3.0, col);
                }
                if cr.width() > 50.0 && cr.height() > 34.0 {
                    for z in &c.zooms {
                        let lx = (gx(z.start) + 4.0).min(cr.right() - 44.0).max(cr.left() + 2.0);
                        let label = format!("🔍 {}×", (z.amount * 10.0).round() / 10.0);
                        let g = clip_p.layout_no_wrap(label, FontId::proportional(11.0), Color32::from_rgb(30, 24, 0));
                        let lr = Rect::from_min_size(pos2(lx, top - 2.0), g.size() + vec2(6.0, 2.0));
                        clip_p.rect_filled(lr, 3.0, col);
                        clip_p.galley(lr.min + vec2(3.0, 1.0), g, Color32::from_rgb(30, 24, 0));
                    }
                }
            }
            // « Couper les blancs »: what will be cut, in red.
            if self.silence_preview == Some(c.id) {
                if let Some(parts) = self.silence_parts(c.id) {
                    let red = Color32::from_rgb(235, 70, 70);
                    for (a, b) in parts {
                        let xa = to_x(c.start + (a - c.src_in) / c.speed).max(cr.left());
                        let xb = to_x(c.start + (b - c.src_in) / c.speed).min(cr.right());
                        if xb > xa {
                            let r = Rect::from_min_max(pos2(xa, cr.top() + 18.0), pos2(xb, cr.bottom()));
                            clip_p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(150, 20, 20, 215));
                            let mut hx = r.left() - r.height();
                            while hx < r.right() {
                                let a = pos2(hx.max(r.left()), r.bottom() - (hx.max(r.left()) - hx));
                                let bx = (hx + r.height()).min(r.right());
                                let b = pos2(bx, r.bottom() - (bx - hx));
                                clip_p.line_segment([a, b], Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 120, 120, 150)));
                                hx += 8.0;
                            }
                            clip_p.line_segment([r.left_top(), r.right_top()], Stroke::new(3.0, red));
                            if r.width() > 14.0 {
                                clip_p.text(r.center(), Align2::CENTER_CENTER, "✂", FontId::proportional(12.0), Color32::WHITE);
                            }
                        }
                    }
                }
            }
            // Keyframes.
            if show_kf {
                for f in &c.filters {
                    for k in &f.keyframes {
                        let kx = to_x(c.start + k.0);
                        let ky = cr.bottom() - 6.0;
                        clip_p.add(Shape::convex_polygon(
                            vec![pos2(kx, ky - 4.0), pos2(kx + 4.0, ky), pos2(kx, ky + 4.0), pos2(kx - 4.0, ky)],
                            Color32::from_rgb(255, 210, 80),
                            Stroke::new(1.0, Color32::BLACK),
                        ));
                    }
                }
            }
            let (stroke, w) = if Some(c.id) == sel {
                (Color32::WHITE, 2.5)
            } else if more.contains(&c.id) {
                (Color32::from_rgb(255, 214, 120), 2.5)
            } else {
                (Color32::from_black_alpha(120), 1.0)
            };
            pc.rect_stroke(cr, 5.0, Stroke::new(w, stroke), StrokeKind::Inside);
            if self.p.tracks[c.track].hidden || self.p.tracks[c.track].muted && m.kind == MediaKind::Audio {
                pc.rect_filled(cr, 5.0, Color32::from_black_alpha(120));
            }
        }

        for id in want_waves {
            self.request_wave(id);
        }

        // Empty timeline hint.
        if self.p.clips.is_empty() {
            if let Some(r) = row_of(MAIN_TRACK) {
                let hint = Rect::from_min_max(pos2(x0 + 8.0, r.top() + 6.0), pos2(rect.right() - 8.0, r.bottom() - 6.0));
                pc.rect_stroke(hint, 8.0, Stroke::new(1.5, Color32::from_rgb(80, 86, 100)), StrokeKind::Inside);
                pc.text(hint.center(), Align2::CENTER_CENTER, "Glissez ici vos fichiers depuis « Mes fichiers », ou cliquez sur ➕ Ajouter", FontId::proportional(15.0), WEAK);
            }
        }

        if let Some((g, name)) = ghost {
            pc.rect_filled(g, 5.0, ACCENT.gamma_multiply(0.35));
            pc.rect_stroke(g, 5.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            pc.text(g.left_top() + vec2(5.0, 3.0), Align2::LEFT_TOP, name, FontId::proportional(12.0), Color32::WHITE);
        }

        // Markers.
        for m in &self.p.markers {
            let x = to_x(m.time);
            if x < x0 || x > rect.right() {
                continue;
            }
            painter.add(Shape::convex_polygon(
                vec![pos2(x, ruler.top() + 12.0), pos2(x + 9.0, ruler.top() + 16.0), pos2(x, ruler.top() + 20.0)],
                ACCENT,
                Stroke::NONE,
            ));
            pc.line_segment([pos2(x, tracks_area.top()), pos2(x, tracks_area.bottom())], Stroke::new(1.0, ACCENT.gamma_multiply(0.45)));
        }
        if let Some(st) = self.snap_line {
            let x = to_x(st);
            painter.line_segment([pos2(x, rect.top()), pos2(x, canvas.bottom())], Stroke::new(1.5, Color32::from_rgb(255, 220, 60)));
        }
        // Playhead.
        let px = to_x(self.t);
        if px >= x0 - 1.0 && px <= rect.right() {
            painter.line_segment([pos2(px, rect.top()), pos2(px, canvas.bottom())], Stroke::new(2.0, PLAYHEAD));
            painter.add(Shape::convex_polygon(
                vec![pos2(px - 7.0, rect.top()), pos2(px + 7.0, rect.top()), pos2(px, rect.top() + 11.0)],
                PLAYHEAD,
                Stroke::NONE,
            ));
        }

        // Track headers.
        let hp = painter.with_clip_rect(Rect::from_min_max(pos2(rect.left(), tracks_area.top()), pos2(x0, tracks_area.bottom())));
        painter.rect_filled(Rect::from_min_max(rect.min, pos2(x0, rect.top() + RULER)), 0.0, Color32::from_rgb(33, 36, 44));
        let tc = if self.on(Feature::Timecode) { fmt_timecode(self.t, self.p.fps) } else { fmt_time(self.t) };
        painter.text(pos2(rect.left() + 8.0, rect.top() + RULER * 0.5), Align2::LEFT_CENTER, tc, FontId::monospace(12.5), PLAYHEAD);
        let controls = self.on(Feature::TrackControls);
        for (ti, r) in &rows {
            let tr = &self.p.tracks[*ti];
            let hr = Rect::from_min_max(r.min, pos2(x0 - 1.0, r.max.y));
            hp.rect_filled(hr, 0.0, BG1);
            hp.line_segment([hr.left_bottom(), hr.right_bottom()], Stroke::new(1.0, Color32::from_rgb(40, 44, 52)));
            let icon = if tr.kind == TrackKind::Audio { "🎵" } else if *ti == MAIN_TRACK { "🎞" } else { "🔤" };
            hp.text(pos2(hr.left() + 8.0, hr.top() + 7.0), Align2::LEFT_TOP, format!("{icon} {}", tr.name), FontId::proportional(13.5), TEXT);
            let sub = if *ti == MAIN_TRACK && self.p.magnetic { "aimantée" } else if tr.kind == TrackKind::Audio { "musique, voix, bruitages" } else { "superposée" };
            if !self.s.compact() && (r.height() > 50.0 || !controls) {
                hp.text(pos2(hr.left() + 8.0, hr.top() + 26.0), Align2::LEFT_TOP, sub, FontId::proportional(11.0), WEAK);
            }
            if controls {
                for (k, (on, a, b)) in Self::header_icons(tr).iter().enumerate() {
                    let ir = Self::icon_rect(hr, k);
                    hp.rect_filled(ir, 4.0, if *on { ACCENT_DARK } else { BG2 });
                    hp.text(ir.center(), Align2::CENTER_CENTER, if *on { *a } else { *b }, FontId::proportional(12.0), TEXT);
                }
            }
        }
        painter.line_segment([pos2(x0, rect.top()), pos2(x0, canvas.bottom())], Stroke::new(1.0, Color32::from_rgb(50, 54, 64)));

        // Scrollbar.
        let sb = Rect::from_min_max(pos2(x0, rect.bottom() - SCROLLBAR + 2.0), pos2(rect.right(), rect.bottom()));
        painter.rect_filled(sb, 4.0, Color32::from_rgb(30, 33, 40));
        let visible = (canvas.width() / pps) as f64;
        let total = (self.p.duration() + 10.0).max(visible).max(scroll + visible);
        let tx = sb.left() + (scroll / total) as f32 * sb.width();
        let tw = ((visible / total) as f32 * sb.width()).max(24.0);
        painter.rect_filled(Rect::from_min_size(pos2(tx, sb.top()), vec2(tw, sb.height())), 4.0, BG3);

        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("tl_vscroll"), vscroll));
    }

    fn header_icons(tr: &Track) -> Vec<(bool, &'static str, &'static str)> {
        let mut v = vec![(tr.locked, "🔒", "🔓")];
        if tr.kind == TrackKind::Video {
            v.push((tr.hidden, "🚫", "👁"));
        } else {
            v.push((tr.muted, "🔇", "🔊"));
        }
        v
    }

    fn icon_rect(hr: Rect, k: usize) -> Rect {
        Rect::from_center_size(pos2(hr.right() - 16.0 - k as f32 * 24.0, hr.bottom() - 14.0), vec2(21.0, 19.0))
    }

    fn header_click(&mut self, pos: egui::Pos2, rows: &[(usize, Rect)], rect: Rect) {
        if !self.on(Feature::TrackControls) {
            return;
        }
        for (ti, r) in rows {
            let hr = Rect::from_min_max(r.min, pos2(rect.left() + HEADER - 1.0, r.max.y));
            for k in 0..2 {
                if Self::icon_rect(hr, k).contains(pos) {
                    self.checkpoint("Réglage de piste");
                    let tr = &mut self.p.tracks[*ti];
                    match (k, tr.kind) {
                        (0, _) => tr.locked = !tr.locked,
                        (_, TrackKind::Video) => tr.hidden = !tr.hidden,
                        _ => tr.muted = !tr.muted,
                    }
                    return;
                }
            }
        }
    }

    /// "Insérer ici" / "Remplir ce trou": the files to choose from.
    fn media_choice(&mut self, ui: &mut egui::Ui, label: &str, tip: &str, gap: Option<u64>, at: f64) {
        let files = if gap.is_some() { self.visual_media() } else { self.p.media.iter().filter(|m| !(m.kind == MediaKind::Color && m.name == "Noir" && m.path.is_none())).cloned().collect() };
        let r = ui.add_enabled_ui(!files.is_empty(), |ui| {
            ui.menu_button(label, |ui| {
                ui.set_min_width(220.0);
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for m in &files {
                        if ui.button(format!("{} {}", m.kind.icon(), crate::render::shorten(&m.name, 34))).clicked() {
                            match gap {
                                Some(g) => {
                                    self.fill_gap_with(g, m.id);
                                }
                                None => {
                                    self.insert_media_at(m.id, at);
                                }
                            }
                            ui.close();
                        }
                    }
                });
            })
        });
        r.response.on_hover_text(tip).on_disabled_hover_text("Importez d'abord des fichiers dans « Mes fichiers ».");
    }

    fn timeline_menu(&mut self, ui: &mut egui::Ui) {
        if let Some(gap) = self.ctx_clip.filter(|id| self.p.clip(*id).is_some_and(|c| self.p.is_filler(c))) {
            self.media_choice(ui, "🖼 Remplir ce trou avec…", "Le fichier prend exactement la place du trou noir : rien d'autre ne bouge.", Some(gap), 0.0);
            ui.separator();
        } else {
            let at = self.ctx_time;
            self.media_choice(ui, "⤵ Insérer ici…", "Insère un fichier à cet endroit : le clip est coupé en deux si besoin et la suite se décale (les autres pistes aussi avec « Toutes les pistes »).", None, at);
            ui.separator();
        }
        if let Some(id) = self.ctx_clip {
            if ui.button("✂ Couper ici").clicked() {
                self.split_at_playhead();
                ui.close();
            }
            let _ = id;
            if ui.button("📋 Copier (Ctrl+C)").clicked() {
                self.copy_selected();
                ui.close();
            }
            if ui.button("✂ Couper (Ctrl+X)").on_hover_text("Copie puis supprime, pour coller ailleurs").clicked() {
                self.cut_selected();
                ui.close();
            }
            let n = self.selection().len();
            if ui.button(if n > 1 { format!("🗑 Supprimer les {n} clips") } else { "🗑 Supprimer".to_string() }).clicked() {
                self.delete_selected(true);
                ui.close();
            }
            if self.on(Feature::FreePlacement) && ui.button("⊟ Retirer en laissant un vide").clicked() {
                self.delete_selected(false);
                ui.close();
            }
            let sound = self.p.clip(id).and_then(|c| self.p.media(c.media)).map(|m| m.has_audio && m.path.is_some() && matches!(m.kind, MediaKind::Video | MediaKind::Audio)).unwrap_or(false);
            if sound && n == 1 {
                ui.separator();
                if ui.button("✂ Couper les blancs…").on_hover_text("Montre en rouge les passages sans son de ce clip, puis les retire d'un coup.").clicked() {
                    self.analyse_silences(id);
                    ui.close();
                }
                if ui.button("💬 Sous-titres automatiques…").on_hover_text("Écrit ce qui est dit dans ce clip, en titres placés au bon moment.").clicked() {
                    self.start_transcription(id);
                    ui.close();
                }
            }
            let visual = self.p.clip(id).and_then(|c| self.p.media(c.media)).map(|m| m.kind.is_visual() && m.kind != MediaKind::Title).unwrap_or(false);
            if visual {
                ui.separator();
                let here = self.ctx_time;
                let k = self.p.clip(id).and_then(|c| c.zoom_index_at(here));
                if ui.button("🔍 Ajouter un zoom progressif ici").on_hover_text("Rapprochez-vous en douceur d'un point de l'image (un visage…), à partir de cet endroit du clip. Plusieurs zooms peuvent s'enchaîner.").clicked() {
                    self.add_zoom_at(id, here);
                    ui.close();
                }
                if let (Some(k), Some(c)) = (k, self.p.clip(id).cloned()) {
                    let many = c.zooms.len() > 1;
                    let title = if many { format!("🔍 Zoom {} (sous la souris)", k + 1) } else { "🔍 Zoom progressif".to_string() };
                    ui.menu_button(title, |ui| {
                        if ui.button("✏ Régler les moments et le grossissement").clicked() {
                            self.zoom_edit = k;
                            self.show_zoom_settings(id);
                            ui.close();
                        }
                        if ui.button("🎯 Changer le point visé").clicked() {
                            self.pick_zoom_point(id, k);
                            ui.close();
                        }
                        if ui.button("⏩ Faire commencer ce zoom ici").clicked() {
                            let mut nc = c.clone();
                            let t_src = nc.src_time(here.clamp(nc.start, nc.end()));
                            let src_out = nc.src_out;
                            if let Some(z) = nc.zooms.get_mut(k) {
                                let d = t_src - z.start;
                                let shift = d.min(src_out - z.last_time()).max(-z.start);
                                z.start += shift;
                                z.end += shift;
                                if let Some(b) = z.back.as_mut() {
                                    b[0] += shift;
                                    b[1] += shift;
                                }
                            }
                            self.commit_clip(nc, "Zoom progressif");
                            ui.close();
                        }
                        if ui.button("↩ Revenir à 1× à partir d'ici").on_hover_text("L'image revient à sa taille normale en 1,5 seconde à partir de cet endroit.").clicked() {
                            self.zoom_back_at(id, k, here);
                            ui.close();
                        }
                        if ui.button("▶ Voir le zoom").clicked() {
                            let local = (c.zooms[k].start - c.src_in) / c.speed;
                            self.zoom_pick = false;
                            self.mode = PlayerMode::Project;
                            self.t = c.start + (local - 1.0).max(0.0);
                            if !self.playing {
                                self.toggle_play();
                            }
                            ui.close();
                        }
                        if ui.button("🗑 Retirer ce zoom").clicked() {
                            self.remove_zoom(id, k);
                            ui.close();
                        }
                    });
                }
            }
            if self.p.clip(id).map(|c| self.p.is_magnetic(c.track)).unwrap_or(false) {
                let order = self.p.main_order();
                let place = order.iter().position(|&x| x == id).unwrap_or(0);
                ui.separator();
                if ui.add_enabled(place > 0, egui::Button::new("⬅ Mettre avant le clip précédent")).on_hover_text("Échange ce clip avec celui qui est juste avant. Vous pouvez aussi le glisser à sa nouvelle place.").clicked() {
                    self.move_clip_place(id, place - 1);
                    ui.close();
                }
                if ui.add_enabled(place + 1 < order.len(), egui::Button::new("➡ Mettre après le clip suivant")).on_hover_text("Échange ce clip avec celui qui est juste après.").clicked() {
                    self.move_clip_place(id, place + 1);
                    ui.close();
                }
            }
            let sel = self.selection();
            if !self.sound_separable(&sel).is_empty() {
                ui.separator();
                if ui.button("🔊 Séparer le son").on_hover_text("Place le son de la vidéo sur une piste Son, au même endroit, pour le régler ou le déplacer à part.").clicked() {
                    self.separate_sound(&sel);
                    ui.close();
                }
            }
            if self.on(Feature::Fades) {
                ui.separator();
                if ui.button(if n > 1 { "🌗 Fondu au début et à la fin de chaque clip (1 s)" } else { "🌗 Fondu au début et à la fin (1 s)" }).clicked() {
                    self.checkpoint("Fondus");
                    for cid in self.selection() {
                        if let Some(c) = self.p.clip_mut(cid) {
                            let f = (c.duration() * 0.3).min(1.0);
                            c.fade_in = f;
                            c.fade_out = f;
                        }
                    }
                    ui.close();
                }
            }
        } else {
            if ui.button("📍 Placer la tête de lecture ici").clicked() {
                ui.close();
            }
            if !self.clipboard.is_empty() && ui.button(format!("📋 Coller ici (Ctrl+V) – {} clip(s)", self.clipboard.len())).clicked() {
                self.paste();
                ui.close();
            }
            if self.on(Feature::Markers) && ui.button("🚩 Ajouter un marqueur ici").clicked() {
                self.add_marker();
                ui.close();
            }
            if self.on(Feature::MultiTrack) {
                if let Some(ti) = self.ctx_track {
                    let empty = !self.p.clips.iter().any(|c| c.track == ti);
                    let can = ti != MAIN_TRACK && empty && self.p.tracks.iter().filter(|t| t.kind == self.p.tracks[ti].kind).count() > 1;
                    if ui.add_enabled(can, egui::Button::new("✖ Supprimer cette piste")).on_disabled_hover_text("Seule une piste vide (autre que la piste Vidéo) peut être supprimée.").clicked() {
                        self.checkpoint("Supprimer une piste");
                        self.p.tracks.remove(ti);
                        for c in &mut self.p.clips {
                            if c.track > ti {
                                c.track -= 1;
                            }
                        }
                        ui.close();
                    }
                }
            }
        }
    }
}
