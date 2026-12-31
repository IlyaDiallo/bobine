//! Right panel: clip settings, project settings, history, exports, histogram.

use crate::app::*;
use crate::export::JobStatus;
use crate::features::*;
use crate::model::*;
use crate::render::shorten;
use crate::ui_panels::{accent_button, color_edit, section};
use eframe::egui::{self, pos2, vec2, Color32, Margin, RichText, Sense, Stroke};
use std::sync::atomic::Ordering;

enum Act {
    Split,
    Delete,
    Enable(Feature),
    Look,
    Filter,
    Transition,
    SeparateSound,
    PlayZoom(f64),
    AddZoom(f64),
    FindSilences,
    CutSilences,
    Transcribe,
}

fn filter_row(ui: &mut egui::Ui, f: &mut Filter, local: f64, inside: bool, kf: bool, fr: f64) -> bool {
    let info = f.kind.info();
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.checkbox(&mut f.enabled, "").on_hover_text("Activer / désactiver ce filtre");
        ui.label(RichText::new(info.label).strong()).on_hover_text(info.help);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("✖").on_hover_text("Retirer ce filtre").clicked() {
                remove = true;
            }
        });
    });
    if f.kind == FilterKind::Mirror {
        let mut on = f.value > 0.5;
        if ui.checkbox(&mut on, "Retourner l'image").changed() {
            f.value = if on { 1.0 } else { 0.0 };
        }
        return remove;
    }
    let mut v = f.value_at(local);
    if ui.add(egui::Slider::new(&mut v, info.min..=info.max).suffix(info.suffix).max_decimals(2)).changed() {
        if f.keyframes.is_empty() || !inside {
            f.value = v;
        } else {
            f.set_keyframe(local, v, fr * 0.5);
        }
    }
    if kf {
        ui.horizontal(|ui| {
            let at_kf = f.keyframes.iter().any(|k| (k.0 - local).abs() <= fr * 0.5);
            let label = if at_kf { "♦ Image clé ici" } else { "◊ Ajouter une image clé" };
            if ui
                .add_enabled(inside, egui::Button::new(label).small())
                .on_hover_text("Mémorise cette valeur à cet instant. Entre deux images clés, la valeur change progressivement.")
                .on_disabled_hover_text("Placez la tête de lecture sur ce clip pour animer.")
                .clicked()
            {
                f.set_keyframe(local, v, fr * 0.5);
            }
            if !f.keyframes.is_empty() {
                ui.label(RichText::new(format!("{} image(s) clé(s)", f.keyframes.len())).small().color(WEAK));
                if ui.small_button("Effacer").on_hover_text("Supprime l'animation et garde la valeur actuelle.").clicked() {
                    f.value = v;
                    f.keyframes.clear();
                }
            }
        });
    }
    remove
}

impl App {
    pub fn right_panel(&mut self, ui: &mut egui::Ui) {
        let mut tabs = vec![(RightTab::Clip, "🔧 Réglages")];
        if self.on(Feature::History) {
            tabs.push((RightTab::History, "🕘 Historique"));
        }
        if self.on(Feature::Jobs) {
            tabs.push((RightTab::Jobs, "📋 Exports"));
        }
        if self.on(Feature::Scopes) {
            tabs.push((RightTab::Scopes, "📊 Analyse"));
        }
        if !tabs.iter().any(|t| t.0 == self.right_tab) {
            self.right_tab = RightTab::Clip;
        }
        if tabs.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for (t, l) in &tabs {
                    ui.selectable_value(&mut self.right_tab, *t, *l);
                }
            });
            ui.separator();
        }
        match self.right_tab {
            RightTab::Clip => self.clip_panel(ui),
            RightTab::History => self.history_panel(ui),
            RightTab::Jobs => self.jobs_panel(ui),
            RightTab::Scopes => self.scopes_panel(ui),
        }
    }

    fn clip_panel(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.sel else {
            self.project_panel(ui);
            return;
        };
        let Some(orig) = self.p.clip(id).cloned() else {
            self.sel = None;
            return;
        };
        let Some(media) = self.p.media(orig.media).cloned() else { return };
        let mut c = orig.clone();
        let mut mcolor = media.color;
        let mut acts: Vec<Act> = Vec::new();
        let local = (self.t - c.start).clamp(0.0, c.duration());
        let inside = c.contains(self.t);
        let fr = self.p.frame();
        let track_name = self.p.tracks[c.track].name.clone();
        let has_prev = self.p.clips.iter().any(|x| x.track == c.track && x.id != c.id && x.start < c.start);
        let magnetic = self.p.is_magnetic(c.track);
        let focus_title = std::mem::take(&mut self.focus_title);
        let s = self.s.clone();
        let kf = s.enabled(Feature::Keyframes);

        ui.horizontal(|ui| {
            let title = match &c.text {
                Some(t) => shorten(t.text.lines().next().unwrap_or("Titre"), 26),
                None => shorten(&media.name, 26),
            };
            ui.label(RichText::new(format!("{} {}", media.kind.icon(), title)).size(17.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("✖").on_hover_text("Fermer (Échap)").clicked() {
                    self.sel = None;
                }
            });
        });
        let n_sel = self.selection().len();
        if n_sel > 1 {
            egui::Frame::new().fill(ACCENT_DARK).corner_radius(6).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("✔ {n_sel} clips choisis")).strong().color(Color32::WHITE));
                    ui.label(RichText::new("ce que vous changez ici s'applique à tous (fondus, volume, vitesse, filtres, transitions…).").color(Color32::WHITE));
                    if ui.small_button("Ne garder que celui-ci").clicked() {
                        self.sel_more.clear();
                    }
                });
            });
            ui.add_space(4.0);
        }
        ui.label(RichText::new(format!("Piste « {} » · {} – {} · durée {}", track_name, fmt_time(c.start), fmt_time(c.end()), fmt_time(c.duration()))).small().color(WEAK));
        if self.p.is_filler(&c) {
            ui.label(RichText::new("⬛ Trou laissé pour garder le son calé. Glissez une image ou une vidéo dessus pour le remplir (clic droit : « Remplir ce trou avec… »), ou allongez le clip voisin : le trou se réduit d'autant.").small().color(ACCENT));
        }
        // The compact interface leaves cutting and deleting to the timeline's buttons.
        if !s.compact() {
            ui.horizontal(|ui| {
                if ui.button("✂ Couper ici").on_hover_text("Coupe ce clip en deux à la ligne rouge (S)").clicked() {
                    acts.push(Act::Split);
                }
                if ui.button(if n_sel > 1 { format!("🗑 Supprimer les {n_sel}") } else { "🗑 Supprimer".to_string() }).clicked() {
                    acts.push(Act::Delete);
                }
            });
        }
        ui.add_space(4.0);

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if s.enabled(Feature::Titles) {
                if let Some(ts) = c.text.as_mut() {
                    section(ui, "🔤 Texte", |ui| {
                        let te = ui.add(egui::TextEdit::multiline(&mut ts.text).desired_rows(2).desired_width(f32::INFINITY).hint_text("Écrivez votre texte…"));
                        if focus_title {
                            te.request_focus();
                        }
                        ui.horizontal(|ui| {
                            ui.label("Police");
                            crate::ui_panels::font_combo(ui, "title_font", &mut ts.font);
                        });
                        let open = self.emoji_open == Some("title");
                        if self.emoji_toggle(ui, open, "Ajouter un émoji").clicked() {
                            self.emoji_open = if open { None } else { Some("title") };
                        }
                        if open {
                            if let Some(e) = self.emoji_grid(ui) {
                                ts.text.push(e);
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.label("Taille");
                            let mut pct = ts.size * 100.0;
                            if ui.add(egui::Slider::new(&mut pct, 3.0..=30.0).suffix(" %").max_decimals(0)).changed() {
                                ts.size = pct / 100.0;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Couleur");
                            color_edit(ui, &mut ts.color);
                            ui.checkbox(&mut ts.shadow, "Ombre");
                            ui.checkbox(&mut ts.background, "Bandeau");
                            if ts.background {
                                color_edit(ui, &mut ts.bg_color);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Position");
                            for p in TextPos::ALL {
                                ui.selectable_value(&mut ts.pos, p, p.label());
                            }
                        });
                    });
                }
            }
            if media.kind == MediaKind::Color {
                section(ui, "🎨 Couleur du fond", |ui| {
                    ui.horizontal(|ui| {
                        color_edit(ui, &mut mcolor);
                        ui.label(RichText::new("Change tous les clips de ce fond.").small().color(WEAK));
                    });
                });
            }
            if media.kind.infinite() {
                section(ui, "⏱ Durée", |ui| {
                    let mut d = c.duration();
                    ui.horizontal(|ui| {
                        if ui.add(egui::DragValue::new(&mut d).range(0.2..=3600.0).speed(0.05).suffix(" s").max_decimals(1)).changed() {
                            c.src_out = c.src_in + d * c.speed;
                        }
                        for v in [2.0, 3.0, 5.0, 10.0] {
                            if ui.small_button(format!("{v} s")).clicked() {
                                c.src_out = c.src_in + v * c.speed;
                            }
                        }
                    });
                    ui.label(RichText::new("Vous pouvez aussi tirer le bord du clip sur la frise.").small().color(WEAK));
                });
            }
            if media.has_audio {
                section(ui, "🔊 Son", |ui| {
                    ui.horizontal(|ui| {
                        let mut pct = c.volume * 100.0;
                        if ui.add_enabled(!c.muted, egui::Slider::new(&mut pct, 0.0..=200.0).suffix(" %").max_decimals(0)).changed() {
                            c.volume = pct / 100.0;
                        }
                        ui.checkbox(&mut c.muted, "Muet");
                    });
                    if media.kind == MediaKind::Video && !c.muted {
                        if ui.button("🔊 Séparer le son").on_hover_text("Place le son de la vidéo sur une piste Son, au même endroit, pour le régler ou le déplacer à part. Le son de la vidéo est alors coupé.").clicked() {
                            acts.push(Act::SeparateSound);
                        }
                    }
                });
            }
            if media.has_audio && s.enabled(Feature::Voice) {
                section(ui, "🎤 Voix", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Hauteur");
                        ui.add(
                            egui::Slider::new(&mut c.pitch, -12.0..=12.0)
                                .step_by(0.5)
                                .custom_formatter(|v, _| if v.abs() < 0.05 { "normale".into() } else { format!("{v:+.1} demi-tons") }),
                        )
                        .on_hover_text("Plus haut : voix plus aiguë. Plus bas : voix plus grave. La vitesse ne change pas.\n12 demi-tons = une octave.");
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (label, v) in [("Grave", -4.0), ("Normale", 0.0), ("Aiguë", 4.0)] {
                            if ui.selectable_label((c.pitch - v).abs() < 0.05, label).clicked() {
                                c.pitch = v;
                            }
                        }
                    });
                    ui.add_enabled(c.pitch.abs() >= 0.05, egui::Checkbox::new(&mut c.pitch_voice_only, "Seulement la voix"))
                        .on_hover_text("Change surtout la voix et laisse le reste du son (musique, ambiance) tel quel. Résultat approximatif : il marche mieux avec une voix bien au centre et une musique en stéréo.");
                    ui.label(RichText::new("Le changement s'entend à la lecture et dans la vidéo exportée.").small().color(WEAK));
                });
            }
            if s.enabled(Feature::SilenceCut) && media.has_audio && media.path.is_some() && matches!(media.kind, MediaKind::Video | MediaKind::Audio) {
                section(ui, "✂ Couper les blancs", |ui| {
                    if self.section_focus == Some("blancs") {
                        self.section_focus = None;
                        ui.scroll_to_cursor(Some(egui::Align::Min));
                    }
                    let reading = self.busy.contains(&format!("wave{}", media.id));
                    let shown = self.silence_preview == Some(id);
                    if !shown {
                        ui.label(RichText::new("Retire d'un coup les passages sans son (silences, hésitations). Vous verrez d'abord en rouge ce qui sera coupé.").small().color(WEAK));
                        if ui.button("🔍 Chercher les blancs").clicked() {
                            acts.push(Act::FindSilences);
                        }
                    } else if reading || !self.waves.contains_key(&media.id) {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Écoute du son…");
                        });
                    } else {
                        let mut st = self.silence;
                        egui::Grid::new("silence").num_columns(2).show(ui, |ui| {
                            ui.label("Niveau du blanc").on_hover_text("Les sons plus faibles que ce niveau comptent comme des blancs. Montez-le s'il y a un bruit de fond.");
                            ui.add(egui::Slider::new(&mut st.threshold_db, -55.0..=-15.0).step_by(1.0).suffix(" dB"));
                            ui.end_row();
                            ui.label("Durée minimale").on_hover_text("Les blancs plus courts sont gardés (respirations entre les mots).");
                            ui.add(egui::Slider::new(&mut st.min_len, 0.3..=3.0).step_by(0.1).suffix(" s"));
                            ui.end_row();
                            ui.label("Marge gardée").on_hover_text("Un peu de silence gardé de chaque côté, pour ne pas couper le début ou la fin des mots.");
                            ui.add(egui::Slider::new(&mut st.margin, 0.0..=0.5).step_by(0.05).suffix(" s"));
                            ui.end_row();
                        });
                        self.silence = st;
                        let mut all = self.s.silence_all_tracks;
                        if ui
                            .checkbox(&mut all, "🔗 Couper aussi les autres pistes au même moment")
                            .on_hover_text("Les mêmes passages sont retirés de toutes les pistes (vidéo, titres, sons), pour que tout reste calé. Décochez pour ne couper que ce clip.")
                            .changed()
                        {
                            self.s.silence_all_tracks = all;
                            self.s.save();
                        }
                        let parts = self.silence_parts(id).unwrap_or_default();
                        let total: f64 = parts.iter().map(|(a, b)| (b - a) / c.speed).sum();
                        if parts.is_empty() {
                            ui.label(RichText::new("Aucun blanc trouvé : baissez la durée minimale ou montez le niveau.").color(WEAK));
                        } else {
                            ui.label(format!("{} blanc{} en rouge sur la frise, {} en tout.", parts.len(), if parts.len() > 1 { "s" } else { "" }, fmt_time(total)));
                        }
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!parts.is_empty(), accent_button(&format!("✂ Couper {} blanc{}", parts.len(), if parts.len() > 1 { "s" } else { "" }), 14.0)).clicked() {
                                acts.push(Act::CutSilences);
                            }
                            if ui.button("Annuler").clicked() {
                                self.silence_preview = None;
                            }
                        });
                    }
                });
            }
            if s.enabled(Feature::Transcribe) && media.has_audio && media.path.is_some() && matches!(media.kind, MediaKind::Video | MediaKind::Audio) {
                section(ui, "💬 Sous-titres automatiques", |ui| {
                    if self.section_focus == Some("sous-titres") {
                        self.section_focus = None;
                        ui.scroll_to_cursor(Some(egui::Align::Min));
                    }
                    use crate::transcribe::{State, LANGUAGES};
                    let job = self.transcribe.as_ref().filter(|(cid, _)| *cid == id).map(|(_, st)| st.lock().unwrap().clone());
                    match job {
                        Some(State::Downloading { done, total }) => {
                            let mb = |b: u64| format!("{:.0} Mo", b as f64 / 1e6);
                            let frac = total.map(|t| done as f32 / t.max(1) as f32).unwrap_or(0.0);
                            ui.label("Première fois : téléchargement de la reconnaissance de la parole…");
                            ui.add(egui::ProgressBar::new(frac).text(match total { Some(t) => format!("{} / {}", mb(done), mb(t)), None => mb(done) }));
                        }
                        Some(State::Preparing) | Some(State::Listening(_)) => {
                            let p = if let Some(State::Listening(p)) = job { p } else { 0.0 };
                            ui.label("Écoute de ce qui est dit…");
                            ui.add(egui::ProgressBar::new(p).show_percentage().animate(true));
                        }
                        _ => {
                            ui.label(RichText::new("Écrit ce qui est dit dans ce clip, en titres placés en bas de l'image au bon moment. Tout se passe sur cet ordinateur.").small().color(WEAK));
                            ui.horizontal(|ui| {
                                ui.label("Langue parlée");
                                let mut k = self.transcribe_lang.min(LANGUAGES.len() - 1);
                                egui::ComboBox::from_id_salt("transcribe_lang").selected_text(LANGUAGES[k].1).show_ui(ui, |ui| {
                                    for (i, (_, name)) in LANGUAGES.iter().enumerate() {
                                        ui.selectable_value(&mut k, i, *name);
                                    }
                                });
                                self.transcribe_lang = k;
                            });
                            let first = !crate::transcribe::installed();
                            let b = ui.add(accent_button("💬 Écrire les sous-titres", 14.0));
                            let b = if first { b.on_hover_text("La première fois, environ 190 Mo sont téléchargés (une seule fois).") } else { b };
                            if b.clicked() {
                                acts.push(Act::Transcribe);
                            }
                            if first {
                                ui.label(RichText::new("La première fois : environ 190 Mo à télécharger.").small().color(WEAK));
                            }
                        }
                    }
                });
            }
            if s.enabled(Feature::ZoomIn) && media.kind.is_visual() {
                section(ui, "🔍 Zoom progressif", |ui| {
                    if self.zoom_focus {
                        self.zoom_focus = false;
                        ui.scroll_to_cursor(Some(egui::Align::Min));
                    }
                    let dur = c.duration();
                    let speed = c.speed;
                    let src_in = c.src_in;
                    let to_src = move |l: f64| src_in + l * speed;
                    let to_local = move |sv: f64| ((sv - src_in) / speed).clamp(0.0, dur);
                    if c.zooms.is_empty() {
                        ui.label(RichText::new("Rapprochez-vous en douceur d'un point de l'image (un visage…), puis revenez à l'image entière. Vous pouvez en enchaîner plusieurs.").small().color(WEAK));
                        if ui.button("➕ Ajouter un zoom progressif").clicked() {
                            acts.push(Act::AddZoom(c.start + if inside { local } else { 0.0 }));
                        }
                    }
                    let n = c.zooms.len();
                    let mut remove = None;
                    for k in 0..n {
                        let mut z = c.zooms[k].clone();
                        if n > 1 {
                            if k > 0 {
                                ui.separator();
                            }
                            ui.label(RichText::new(format!("Zoom {}", k + 1)).strong());
                        }
                        let mut t = [to_local(z.start), to_local(z.end), z.back.map(|b| to_local(b[0])).unwrap_or(0.0), z.back.map(|b| to_local(b[1])).unwrap_or(0.0)];
                        let mut back = z.back.is_some();
                        egui::Grid::new(("zoom", k)).num_columns(3).show(ui, |ui| {
                            let mut row = |ui: &mut egui::Ui, label: &str, tip: &str, v: &mut f64| {
                                ui.label(label).on_hover_text(tip);
                                ui.add(egui::Slider::new(v, 0.0..=dur).custom_formatter(|v, _| fmt_time(v)));
                                if ui.small_button("📍").on_hover_text("À la ligne rouge").clicked() && inside {
                                    *v = local;
                                }
                                ui.end_row();
                            };
                            row(ui, "Départ du zoom", "Le moment où l'image commence à grossir.", &mut t[0]);
                            row(ui, "Zoom maximal", "Le moment où le grossissement maximal est atteint.", &mut t[1]);
                            ui.label("Grossissement");
                            ui.add(egui::Slider::new(&mut z.amount, 1.1..=4.0).step_by(0.1).suffix(" ×"));
                            ui.end_row();
                            ui.label("");
                            ui.checkbox(&mut back, "↩ Revenir à l'image entière (1×)").on_hover_text("Sans retour, l'image reste grossie jusqu'à la fin du clip ou jusqu'au zoom suivant.");
                            ui.end_row();
                            if back {
                                if z.back.is_none() {
                                    t[2] = (t[1] + 1.0).min(dur);
                                    t[3] = (t[2] + 1.5).min(dur);
                                }
                                row(ui, "Départ du retour", "Le moment où l'image commence à revenir.", &mut t[2]);
                                row(ui, "Fin (retour à 1×)", "Le moment où l'image entière est revenue.", &mut t[3]);
                            }
                        });
                        // Keep the moments in order, at least 0.1 s apart.
                        let gap = 0.1f64.min(dur / 4.0);
                        let m = if back { 4 } else { 2 };
                        for i in 1..m {
                            if t[i] < t[i - 1] + gap {
                                t[i] = (t[i - 1] + gap).min(dur);
                            }
                        }
                        for i in (0..m - 1).rev() {
                            if t[i] > t[i + 1] - gap {
                                t[i] = (t[i + 1] - gap).max(0.0);
                            }
                        }
                        z.start = to_src(t[0]);
                        z.end = to_src(t[1]);
                        z.back = if back { Some([to_src(t[2]), to_src(t[3])]) } else { None };
                        ui.horizontal_wrapped(|ui| {
                            let picking = self.zoom_pick && self.zoom_edit == k;
                            let label = if picking { "🎯 Cliquez sur le point dans le lecteur…" } else { "🎯 Point visé" };
                            if ui.selectable_label(picking, label).on_hover_text("Puis cliquez dans l'image du lecteur, par exemple sur un visage.").clicked() {
                                if picking {
                                    self.zoom_pick = false;
                                } else {
                                    self.zoom_pick = true;
                                    self.zoom_edit = k;
                                }
                            }
                            if ui.button("▶ Voir").on_hover_text("Lit le passage de ce zoom").clicked() {
                                acts.push(Act::PlayZoom(c.start + (t[0] - 1.0).max(0.0)));
                            }
                            if ui.button("🗑").on_hover_text("Retirer ce zoom").clicked() {
                                remove = Some(k);
                            }
                        });
                        c.zooms[k] = z;
                    }
                    if let Some(k) = remove {
                        c.zooms.remove(k);
                        self.zoom_pick = false;
                        self.zoom_edit = 0;
                    }
                    if !c.zooms.is_empty() {
                        ui.add_space(4.0);
                        let after = c.zooms.iter().map(|z| to_local(z.last_time())).fold(0.0f64, f64::max);
                        let at = if inside && local > after { local } else { (after + 0.5).min((dur - 0.5).max(0.0)) };
                        let room = dur - after > 0.6;
                        if ui.add_enabled(room, egui::Button::new("➕ Enchaîner un autre zoom")).on_hover_text("Ajoute un zoom après le dernier (ou à la ligne rouge si elle est plus loin). Sans retour à 1× avant, l'image glisse directement d'un point à l'autre.").on_disabled_hover_text("Plus de place après le dernier zoom dans ce clip.").clicked() {
                            acts.push(Act::AddZoom(c.start + at));
                        }
                    }
                });
            }
            if s.enabled(Feature::Fades) {
                section(ui, "🌗 Fondus", |ui| {
                    let maxf = (c.duration() * 0.5).min(5.0).max(0.0);
                    egui::Grid::new("fades").num_columns(2).show(ui, |ui| {
                        ui.label("Apparition");
                        ui.add(egui::Slider::new(&mut c.fade_in, 0.0..=maxf).suffix(" s").max_decimals(1));
                        ui.end_row();
                        ui.label("Disparition");
                        ui.add(egui::Slider::new(&mut c.fade_out, 0.0..=maxf).suffix(" s").max_decimals(1));
                        ui.end_row();
                    });
                });
            }
            if s.enabled(Feature::Looks) && media.kind.is_visual() && media.kind != MediaKind::Title {
                section(ui, "✨ Style", |ui| {
                    ui.label(RichText::new("Une ambiance en un clic :").small().color(WEAK));
                    egui::Grid::new("looks").num_columns(3).spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                        for (i, (name, icon)) in LOOKS.iter().enumerate() {
                            let cur = c.look.as_deref().unwrap_or("Original") == *name;
                            let b = egui::Button::new(format!("{icon} {name}")).selected(cur).min_size(vec2(92.0, 28.0));
                            if ui.add(b).clicked() && !cur {
                                c.filters.retain(|f| !FilterKind::COLOR.contains(&f.kind));
                                if *name == "Original" {
                                    c.look = None;
                                } else {
                                    c.filters.extend(look_filters(name));
                                    c.look = Some(name.to_string());
                                    acts.push(Act::Look);
                                }
                            }
                            if i % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                });
            }
            if s.enabled(Feature::Speed) && !media.kind.infinite() {
                section(ui, "⏩ Vitesse", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (v, l) in [(0.25, "¼×"), (0.5, "½×"), (1.0, "1×"), (2.0, "2×"), (4.0, "4×")] {
                            if ui.selectable_label((c.speed - v).abs() < 1e-3, l).clicked() {
                                c.speed = v;
                            }
                        }
                    });
                    ui.add(egui::Slider::new(&mut c.speed, 0.1..=8.0).logarithmic(true).suffix("×").max_decimals(2));
                    ui.label(RichText::new("En dessous de 1× : ralenti. Au-dessus : accéléré.").small().color(WEAK));
                });
            }
            if s.enabled(Feature::Transitions) && media.kind.is_visual() {
                section(ui, "🔀 Transition d'entrée", |ui| {
                    if !has_prev {
                        ui.label(RichText::new("C'est le premier clip de la piste : pas de transition d'entrée.").color(WEAK));
                        return;
                    }
                    egui::ComboBox::from_id_salt("trans").selected_text(c.transition.label()).show_ui(ui, |ui| {
                        for k in TransitionKind::ALL {
                            ui.selectable_value(&mut c.transition, k, k.label());
                        }
                    });
                    if magnetic {
                        let maxl = (c.duration() * 0.5).min(3.0);
                        let before = c.transition_len;
                        ui.horizontal(|ui| {
                            ui.label("Durée");
                            ui.add(egui::Slider::new(&mut c.transition_len, 0.0..=maxl).suffix(" s").max_decimals(1));
                        });
                        if c.transition_len == 0.0 && ui.button("Ajouter un fondu enchaîné d'1 s").clicked() {
                            c.transition_len = 1.0f64.min(maxl);
                        }
                        if before == 0.0 && c.transition_len > 0.0 {
                            acts.push(Act::Transition);
                        }
                    } else {
                        ui.label(RichText::new("Faites chevaucher ce clip avec le précédent sur la même piste : la transition se fait dans la partie commune.").small().color(WEAK));
                    }
                });
            }
            if s.enabled(Feature::Filters) && media.kind.is_visual() {
                section(ui, "🔆 Filtres", |ui| {
                    let mut remove = None;
                    let mut any = false;
                    for (i, f) in c.filters.iter_mut().enumerate() {
                        if FilterKind::TRANSFORM.contains(&f.kind) {
                            continue;
                        }
                        any = true;
                        ui.push_id(i, |ui| {
                            if filter_row(ui, f, local, inside, kf, fr) {
                                remove = Some(i);
                            }
                        });
                        ui.separator();
                    }
                    if let Some(i) = remove {
                        c.filters.remove(i);
                    }
                    if !any {
                        ui.label(RichText::new("Aucun filtre pour l'instant.").color(WEAK));
                    }
                    ui.menu_button("➕ Ajouter un filtre", |ui| {
                        for (cat, kinds) in [("Couleurs", &FilterKind::COLOR[..]), ("Effets", &FilterKind::OTHER[..])] {
                            ui.label(RichText::new(cat).small().color(WEAK));
                            for k in kinds {
                                if ui.button(k.info().label).on_hover_text(k.info().help).clicked() {
                                    c.filters.push(Filter::new(*k));
                                    acts.push(Act::Filter);
                                    ui.close();
                                }
                            }
                        }
                    });
                });
            }
            if s.enabled(Feature::Transform) && media.kind.is_visual() {
                section(ui, "📐 Taille et position", |ui| {
                    for k in FilterKind::TRANSFORM {
                        ui.push_id(format!("{k:?}"), |ui| {
                            if let Some(i) = c.filters.iter().position(|f| f.kind == k) {
                                if filter_row(ui, &mut c.filters[i], local, inside, kf, fr) {
                                    c.filters.remove(i);
                                }
                            } else {
                                let info = k.info();
                                let mut v = info.neutral;
                                let changed = if k == FilterKind::Mirror {
                                    let mut on = false;
                                    let r = ui.checkbox(&mut on, "Miroir (retourner l'image)").changed();
                                    v = 1.0;
                                    r
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.label(info.label);
                                        ui.add(egui::Slider::new(&mut v, info.min..=info.max).suffix(info.suffix).max_decimals(2)).changed()
                                    })
                                    .inner
                                };
                                if changed {
                                    c.filters.push(Filter { kind: k, enabled: true, value: v, keyframes: vec![] });
                                }
                            }
                        });
                    }
                    if kf {
                        if !s.compact() {
                        ui.label(RichText::new("Astuce : une image clé au début et une à la fin du clip avec deux tailles différentes = zoom progressif.").small().color(WEAK));
                        }
                    }
                });
            }
            let relevant = [Feature::Fades, Feature::Looks, Feature::Filters, Feature::Transitions, Feature::Speed, Feature::Transform, Feature::Keyframes];
            let missing: Vec<Feature> = relevant.into_iter().filter(|f| !s.enabled(*f)).collect();
            if !missing.is_empty() {
                egui::Frame::new().stroke(Stroke::new(1.0, BG3)).corner_radius(8).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("🔓 Encore plus de réglages").strong());
                    ui.label(RichText::new("Activez-les seulement quand vous en avez besoin :").small().color(WEAK));
                    for f in missing {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} {}", f.icon(), f.label())).on_hover_text(f.describe());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Activer").on_hover_text(f.describe()).clicked() {
                                    acts.push(Act::Enable(f));
                                }
                            });
                        });
                    }
                });
            }
        });

        if c != orig {
            let after = c.clone();
            self.commit_clip(c, "Régler le clip");
            self.apply_to_others(&orig, &after);
        }
        if mcolor != media.color {
            self.checkpoint("Couleur du fond");
            if let Some(m) = self.p.media.iter_mut().find(|m| m.id == media.id) {
                m.color = mcolor;
            }
            self.forget_thumb(media.id);
        }
        for a in acts {
            match a {
                Act::Split => self.split_at_playhead(),
                Act::Delete => self.delete_selected(true),
                Act::Enable(f) => self.enable(f),
                Act::Look => self.milestone(|m| m.looks += 1),
                Act::Filter => self.milestone(|m| m.filters += 1),
                Act::Transition => self.milestone(|m| m.transitions += 1),
                Act::PlayZoom(t) => {
                    self.zoom_pick = false;
                    self.t = t;
                    if !self.playing {
                        self.toggle_play();
                    }
                }
                Act::AddZoom(t) => self.add_zoom_at(id, t),
                Act::FindSilences => self.analyse_silences(id),
                Act::CutSilences => self.cut_silences(id),
                Act::Transcribe => self.start_transcription(id),
                Act::SeparateSound => {
                    let sel = self.selection();
                    self.separate_sound(&sel);
                }
            }
        }
    }

    fn project_panel(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("🔧 Réglages").size(17.0).strong());
            let cui = self.s.compact();
            if !cui {
                ui.label(RichText::new("Cliquez sur un clip de la frise pour le régler ici.").color(WEAK));
            }
            ui.add_space(6.0);
            let mut name = self.p.name.clone();
            let mut format = self.p.format;
            let mut fps = self.p.fps;
            let show_fps = self.on(Feature::ExportAdvanced) || self.on(Feature::Timecode);
            let stats = format!(
                "Durée totale {} · {} clip(s) · {} fichier(s)",
                fmt_time(self.p.duration()),
                self.p.clips.len(),
                self.p.media.iter().filter(|m| m.kind != MediaKind::Title).count()
            );
            section(ui, "🎬 Projet", |ui| {
                egui::Grid::new("proj").num_columns(2).show(ui, |ui| {
                    ui.label("Nom");
                    ui.text_edit_singleline(&mut name);
                    ui.end_row();
                    ui.label("Forme");
                    egui::ComboBox::from_id_salt("fmt").selected_text(format.label()).show_ui(ui, |ui| {
                        for f in Format::ALL {
                            ui.selectable_value(&mut format, f, format!("{} – {}", f.label(), f.hint()));
                        }
                    });
                    ui.end_row();
                    if show_fps {
                        ui.label("Images / s");
                        egui::ComboBox::from_id_salt("fps").selected_text(format!("{fps}")).show_ui(ui, |ui| {
                            for v in [24.0, 25.0, 30.0, 50.0, 60.0] {
                                ui.selectable_value(&mut fps, v, format!("{v}"));
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.label(RichText::new(stats).small().color(WEAK));
            });
            if name != self.p.name {
                self.checkpoint("Renommer le projet");
                self.p.name = name;
            }
            if format != self.p.format {
                self.checkpoint("Changer la forme");
                self.p.set_format(format);
            }
            if fps != self.p.fps {
                self.checkpoint("Images par seconde");
                self.p.fps = fps;
            }
            if !cui {
            section(ui, "💡 Bon à savoir", |ui| {
                for tip in [
                    "La ligne rouge est la tête de lecture : c'est là que se font les coupes.",
                    "Tirez le bord d'un clip pour le raccourcir ou l'allonger.",
                    "Faites glisser un clip pour changer l'ordre.",
                    "Une erreur ? « ⟲ Annuler » (Ctrl+Z) répare tout.",
                ] {
                    ui.label(format!("• {tip}"));
                }
            });
            }
            if self.on(Feature::Markers) {
                let mut markers = self.p.markers.clone();
                let mut remove = None;
                let mut goto = None;
                section(ui, "🚩 Marqueurs", |ui| {
                    if markers.is_empty() {
                        ui.label(RichText::new("Aucun marqueur. Touche M pour en poser un.").color(WEAK));
                    }
                    for (i, m) in markers.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button(fmt_time(m.time)).on_hover_text("Aller à ce marqueur").clicked() {
                                goto = Some(m.time);
                            }
                            ui.add(egui::TextEdit::singleline(&mut m.label).desired_width(150.0));
                            if ui.small_button("✖").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = remove {
                    markers.remove(i);
                }
                if markers != self.p.markers {
                    self.checkpoint("Marqueurs");
                    self.p.markers = markers;
                }
                if let Some(t) = goto {
                    self.mode = PlayerMode::Project;
                    self.t = t;
                }
            }
        });
    }

    fn history_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Cliquez sur une étape pour y revenir.").color(WEAK));
        let mut undo_n = None;
        let mut redo_n = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if ui.selectable_label(self.undo.is_empty(), "🏁 Début").clicked() {
                undo_n = Some(self.undo.len());
            }
            let n = self.undo.len();
            for (i, (label, _)) in self.undo.iter().enumerate() {
                if ui.selectable_label(i + 1 == n, format!("{}. {}", i + 1, label)).clicked() {
                    undo_n = Some(n - 1 - i);
                }
            }
            for (k, (label, _)) in self.redo.iter().rev().enumerate() {
                if ui.add(egui::Button::new(RichText::new(format!("{}. {}", n + k + 1, label)).color(WEAK)).frame(false)).on_hover_text("Étape annulée : cliquez pour la rétablir").clicked() {
                    redo_n = Some(k + 1);
                }
            }
        });
        for _ in 0..undo_n.unwrap_or(0) {
            self.do_undo();
        }
        for _ in 0..redo_n.unwrap_or(0) {
            self.do_redo();
        }
    }

    fn jobs_panel(&mut self, ui: &mut egui::Ui) {
        if self.jobs.is_empty() {
            ui.label(RichText::new("Aucun export pour l'instant.").color(WEAK));
            return;
        }
        for j in self.jobs.iter().rev() {
            egui::Frame::new().fill(BG1).corner_radius(8).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(&j.name).strong());
                ui.label(RichText::new(shorten(&j.path, 48)).small().color(WEAK)).on_hover_text(&j.path);
                match j.status() {
                    JobStatus::Running => {
                        ui.add(egui::ProgressBar::new(j.progress()).show_percentage());
                        if ui.small_button("Annuler").clicked() {
                            j.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                    JobStatus::Done => {
                        ui.label(RichText::new("✅ Terminé").color(GREEN));
                    }
                    JobStatus::Failed(e) => {
                        ui.label(RichText::new(format!("⚠ Échec : {e}")).color(ACCENT));
                    }
                    JobStatus::Cancelled => {
                        ui.label(RichText::new("Annulé").color(WEAK));
                    }
                }
            });
            ui.add_space(4.0);
        }
    }

    fn scopes_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Histogramme de l'image affichée").strong());
        let Some(img) = &self.last_frame else { return };
        let h = crate::render::histogram(img);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 6.0, Color32::from_rgb(10, 10, 12));
        let max = h.iter().flat_map(|c| c.iter()).copied().max().unwrap_or(1).max(1) as f32;
        let colors = [Color32::from_white_alpha(200), Color32::from_rgb(230, 70, 70), Color32::from_rgb(70, 210, 90), Color32::from_rgb(80, 130, 255)];
        for (ch, col) in colors.iter().enumerate() {
            let pts: Vec<egui::Pos2> = (0..256)
                .map(|i| {
                    let v = (h[ch][i] as f32 / max).sqrt();
                    pos2(r.left() + r.width() * i as f32 / 255.0, r.bottom() - 4.0 - v * (r.height() - 8.0))
                })
                .collect();
            p.add(egui::Shape::line(pts, Stroke::new(if ch == 0 { 2.0 } else { 1.0 }, *col)));
        }
        ui.label(RichText::new("À gauche les zones sombres, à droite les zones claires. Une courbe collée à droite indique une image trop exposée.").small().color(WEAK));
    }
}
