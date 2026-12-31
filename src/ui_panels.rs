//! Top bar, guide, status bar, file bin, player and welcome screen.

use crate::app::*;
use crate::export::JobStatus;
use crate::features::*;
use crate::media;
use crate::model::*;
use crate::render::shorten;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Margin, Rect, RichText, Sense, Stroke, StrokeKind};

pub fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(BG1).corner_radius(8).inner_margin(Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).strong().size(15.0));
        ui.add_space(2.0);
        add(ui);
    });
    ui.add_space(6.0);
}

pub fn color_edit(ui: &mut egui::Ui, c: &mut [u8; 4]) -> bool {
    let mut col = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    let r = egui::color_picker::color_edit_button_srgba(ui, &mut col, egui::color_picker::Alpha::OnlyBlend);
    if r.changed() {
        *c = col.to_srgba_unmultiplied();
        true
    } else {
        false
    }
}

/// Font menu: each name is written in its own font.
pub fn font_combo(ui: &mut egui::Ui, id: &str, f: &mut FontChoice) -> bool {
    let fam = |c: FontChoice| if c.bytes().is_some() { egui::FontFamily::Name(c.family().into()) } else { egui::FontFamily::Proportional };
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(RichText::new(f.label()).family(fam(*f)).size(16.0)).width(170.0).show_ui(ui, |ui| {
        for c in FontChoice::ALL {
            if ui.selectable_value(f, c, RichText::new(c.label()).family(fam(c)).size(19.0)).on_hover_text(c.tip()).changed() {
                changed = true;
            }
        }
    });
    changed
}

pub fn accent_button(text: &str, size: f32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).strong().size(size).color(Color32::from_rgb(35, 20, 8)))
        .fill(ACCENT)
        .corner_radius(8)
}

impl App {
    fn emoji_texture(&mut self, ctx: &egui::Context, c: char) -> egui::TextureId {
        self.emoji_tex
            .entry(c)
            .or_insert_with(|| {
                let img = crate::emoji::picture(c, 48).unwrap_or_else(|| std::sync::Arc::new(image::RgbaImage::new(1, 1)));
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                ctx.load_texture(format!("emoji{}", c as u32), ci, egui::TextureOptions::LINEAR)
            })
            .id()
    }

    /// A toggle button with a colour smiley in front of its text.
    pub fn emoji_toggle(&mut self, ui: &mut egui::Ui, selected: bool, text: &str) -> egui::Response {
        let tex = self.emoji_texture(ui.ctx(), '😀');
        ui.add(egui::Button::image_and_text(egui::Image::from_texture((tex, vec2(17.0, 17.0))), text).selected(selected))
    }

    /// A grid of the colour emojis; returns the one clicked.
    pub fn emoji_grid(&mut self, ui: &mut egui::Ui) -> Option<char> {
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            for (c, _) in crate::emoji::ALL {
                let tex = self.emoji_texture(ui.ctx(), *c);
                let b = egui::Button::image(egui::Image::from_texture((tex, vec2(26.0, 26.0)))).frame(false);
                if ui.add(b).clicked() {
                    picked = Some(*c);
                }
            }
        });
        picked
    }

    pub fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // The icon alone: the name shows on hover.
            let logo = self
                .logo
                .get_or_insert_with(|| {
                    let img = crate::icon::draw(64);
                    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    ui.ctx().load_texture("logo", ci, egui::TextureOptions::LINEAR)
                })
                .clone();
            ui.add(egui::Image::new(&logo).fit_to_exact_size(vec2(28.0, 28.0))).on_hover_text(format!("Bobine {}", env!("CARGO_PKG_VERSION")));
            let name = format!("{}{}", self.p.name, if self.dirty { " •" } else { "" });
            ui.label(RichText::new(name).color(WEAK)).on_hover_text(match &self.path {
                Some(p) => format!("{}{}", p.display(), if self.dirty { "\n• modifications non enregistrées" } else { "" }),
                None => "Projet pas encore enregistré".into(),
            });
            ui.add_space(6.0);
            ui.separator();
            let cui = self.s.compact();
            let compact = cui || ui.ctx().content_rect().width() < 1560.0;
            if ui.button(if compact { "📄" } else { "📄 Nouveau" }).on_hover_text("Nouveau projet").clicked() {
                self.request(Pending::New);
            }
            if ui.button(if compact { "📂" } else { "📂 Ouvrir" }).on_hover_text("Ouvrir un projet enregistré (Ctrl+O)").clicked() {
                self.request(Pending::Open);
            }
            let recent = self.recent_projects();
            if !recent.is_empty() {
                ui.menu_button(if compact { "🕘" } else { "🕘 Récents" }, |ui| {
                    ui.set_min_width(260.0);
                    ui.label(RichText::new("Projets récents").small().color(WEAK));
                    for r in &recent {
                        let current = self.path.as_ref().map(|p| p.to_string_lossy() == r.as_str()).unwrap_or(false);
                        let b = ui.add_enabled(!current, egui::Button::new(format!("🎬 {}", project_name(r))).frame(false)).on_hover_text(r.as_str());
                        if b.clicked() {
                            self.open_recent(r);
                            ui.close();
                        }
                    }
                    ui.separator();
                    let mut auto = self.s.reopen_last;
                    if ui.checkbox(&mut auto, "Rouvrir le dernier projet au démarrage").changed() {
                        self.s.reopen_last = auto;
                        self.s.save();
                    }
                })
                .response
                .on_hover_text("Rouvrir un projet récent");
            }
            if ui.button(if compact { "💾" } else { "💾 Enregistrer" }).on_hover_text("Enregistrer le projet (Ctrl+S)").clicked() {
                self.save(false);
            }
            ui.separator();
            let undo_tip = self.undo.last().map(|(l, _)| format!("Annuler « {l} » (Ctrl+Z)")).unwrap_or_else(|| "Rien à annuler".into());
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(if compact { "⟲" } else { "⟲ Annuler" })).on_hover_text(&undo_tip).on_disabled_hover_text(&undo_tip).clicked() {
                self.do_undo();
            }
            let redo_tip = self.redo.last().map(|(l, _)| format!("Rétablir « {l} » (Ctrl+Maj+Z)")).unwrap_or_else(|| "Rien à rétablir".into());
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(if compact { "⟳" } else { "⟳ Rétablir" })).on_hover_text(&redo_tip).on_disabled_hover_text(&redo_tip).clicked() {
                self.do_redo();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(accent_button("⬆  Exporter la vidéo", 15.5).min_size(vec2(0.0, 32.0))).on_hover_text("Créer le fichier vidéo final (Ctrl+E)").clicked() {
                    self.open_export();
                }
                if self.on(Feature::Thumbnail)
                    && ui
                        .selectable_label(self.thumb_open, if compact { "🖼" } else { "🖼 Vignette" })
                        .on_hover_text("Créer l'image d'aperçu de la vidéo (16:9)")
                        .clicked()
                {
                    if self.thumb_open {
                        self.thumb_open = false;
                    } else {
                        self.open_thumbnail();
                    }
                }
                ui.add_space(4.0);
                if ui.selectable_label(self.show_help, if cui { "❓" } else { "❓ Aide" }).on_hover_text("Premiers pas et raccourcis clavier").clicked() {
                    self.show_help = !self.show_help;
                }
                if ui.selectable_label(self.show_tools, "⚙ Outils").on_hover_text("Choisir les outils affichés, outil par outil").clicked() {
                    self.show_tools = !self.show_tools;
                }
                ui.add_space(8.0);
                if cui {
                    // One small menu instead of the three level buttons.
                    let cur = self.s.level;
                    ui.menu_button(RichText::new(format!("{} {} ⏷", cur.icon(), cur.label())).color(GREEN), |ui| {
                        for l in Level::ALL {
                            if ui.selectable_label(l == cur, format!("{} {}", l.icon(), l.label())).on_hover_text(l.describe()).clicked() && l != cur {
                                self.s.set_level(l);
                                self.s.save();
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text("Votre niveau : il choisit les outils affichés.");
                    return;
                }
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for l in Level::ALL.iter().rev() {
                        let on = self.s.level == *l;
                        let b = egui::Button::new(RichText::new(format!("{} {}", l.icon(), l.label())).color(if on { Color32::from_rgb(12, 30, 18) } else { TEXT }).strong())
                            .fill(if on { GREEN } else { BG2 })
                            .corner_radius(6);
                        if ui.add(b).on_hover_text(l.describe()).clicked() && !on {
                            self.s.set_level(*l);
                            self.s.save();
                            self.toast(format!("{} Niveau {} : {}", l.icon(), l.label(), l.describe()), ToastKind::Info);
                        }
                    }
                });
                if !compact {
                    ui.label(RichText::new("Niveau").color(WEAK));
                }
            });
        });
    }

    pub fn guide(&mut self, ui: &mut egui::Ui) {
        let m = &self.s.milestones;
        let has_media = self.p.media.iter().any(|x| x.kind != MediaKind::Title);
        let steps = [
            ("Importer", has_media),
            ("Placer sur la frise", !self.p.clips.is_empty()),
            ("Couper, titrer, embellir", m.cuts > 0 || m.titles > 0 || m.looks > 0 || m.filters > 0),
            ("Exporter", m.exported > 0),
        ];
        let current = steps.iter().position(|s| !s.1);
        ui.horizontal(|ui| {
            for (i, (label, done)) in steps.iter().enumerate() {
                let is_cur = current == Some(i);
                let (fill, fg) = if *done {
                    (Color32::from_rgb(30, 64, 45), GREEN)
                } else if is_cur {
                    (ACCENT_DARK, Color32::WHITE)
                } else {
                    (BG1, WEAK)
                };
                let txt = format!("{}  {}", if *done { "✔".to_string() } else { (i + 1).to_string() }, label);
                egui::Frame::new().fill(fill).corner_radius(12).inner_margin(Margin::symmetric(10, 3)).show(ui, |ui| {
                    ui.label(RichText::new(txt).color(fg).strong());
                });
                if i < 3 {
                    ui.label(RichText::new("›").color(WEAK));
                }
            }
            ui.add_space(10.0);
            let hint = match current {
                Some(0) => "👉 Cliquez sur « 📂 Importer des fichiers » à gauche, ou glissez vos fichiers dans la fenêtre.",
                Some(1) => "👉 Cliquez sur « ➕ Ajouter » sous un fichier, ou faites-le glisser sur la frise en bas.",
                Some(2) => "👉 Placez la ligne rouge puis « ✂ Couper ici », ajoutez un titre ou choisissez un style à droite.",
                Some(_) => "👉 Quand tout vous plaît, cliquez sur « ⬆ Exporter la vidéo » en haut à droite.",
                None => "🎉 Bravo, vous connaissez l'essentiel ! D'autres outils vous attendent dans ⚙ Outils.",
            };
            ui.label(RichText::new(hint).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("✖ Masquer le guide").on_hover_text("Vous pourrez le réafficher dans ⚙ Outils.").clicked() {
                    self.s.show_guide = false;
                    self.s.save();
                }
            });
        });
    }

    pub fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if !self.s.compact() {
                ui.label(RichText::new("Astuce : Espace = lecture / pause · S = couper · Suppr = supprimer · Ctrl + clic = choisir plusieurs clips · Ctrl+C / Ctrl+V = copier / coller · Ctrl+Z = annuler").small().color(WEAK));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.dirty {
                    ui.label(RichText::new("● Modifications non enregistrées").small().color(ACCENT));
                } else if self.path.is_some() {
                    ui.label(RichText::new("✔ Enregistré").small().color(GREEN));
                }
                ui.separator();
                match self.upd_state() {
                    Some(crate::updater::UpdState::Ready { version, .. }) => {
                        if ui.add(accent_button("🔄 Mettre à jour", 12.5)).on_hover_text(format!("Installe la version {version} et redémarre Bobine (votre projet est enregistré avant).")).clicked() {
                            self.update_and_restart();
                        }
                        ui.separator();
                    }
                    Some(crate::updater::UpdState::Downloading { version, done, total }) => {
                        if let Some(t) = total.filter(|t| *t > 0) {
                            ui.add(egui::ProgressBar::new(done as f32 / t as f32).desired_width(80.0));
                        } else {
                            ui.spinner();
                        }
                        ui.label(RichText::new(format!("Mise à jour {version}")).small()).on_hover_text("La nouvelle version se télécharge : vous pouvez continuer à travailler.");
                        ui.separator();
                    }
                    _ => {}
                }
                if media::tools().is_some() {
                    ui.label(RichText::new("FFmpeg ✔").small().color(GREEN)).on_hover_text("Lecture des vidéos et export MP4 disponibles.");
                } else if let Some((txt, frac)) = self.ffmpeg_progress_text() {
                    if let Some(f) = frac {
                        ui.add(egui::ProgressBar::new(f).desired_width(110.0));
                    } else {
                        ui.spinner();
                    }
                    ui.label(RichText::new(txt).small());
                } else {
                    if ui.small_button("⬇ Installer FFmpeg").on_hover_text("Télécharge et installe FFmpeg automatiquement dans votre dossier personnel.").clicked() {
                        self.ask_ffmpeg = true;
                    }
                    ui.label(RichText::new("FFmpeg absent").small().color(ACCENT)).on_hover_text(
                        "Sans FFmpeg, les vidéos s'affichent comme des vignettes et l'export produit des images PNG.\nInstallez FFmpeg puis relancez l'application pour l'aperçu vidéo et l'export MP4.",
                    );
                }
                for j in self.jobs.iter().filter(|j| j.status() == JobStatus::Running) {
                    ui.separator();
                    ui.add(egui::ProgressBar::new(j.progress()).desired_width(120.0).show_percentage());
                    ui.label(RichText::new(format!("Export : {}", shorten(&j.name, 24))).small());
                }
            });
        });
    }

    pub fn bin(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("📁 Mes fichiers").size(18.0).strong());
        ui.add_space(4.0);
        let cui = self.s.compact();
        let mut copy = self.s.copy_imports;
        let where_tip = match &self.path {
            Some(p) => format!("Les fichiers ajoutés sont copiés dans :\n{}\nLe projet utilise alors les copies : vous pouvez déplacer ou transférer le dossier du projet sans rien perdre.", crate::gather::files_dir(p).display()),
            None => "Les fichiers ajoutés seront copiés à côté du projet quand vous l'enregistrerez.".to_string(),
        };
        // Right to left: the small options menu first, then the button takes exactly what is left
        // (the panel must never grow by itself).
        let h = if cui { 34.0 } else { 42.0 };
        ui.allocate_ui_with_layout(vec2(ui.available_width(), h), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if cui {
                // The copy option lives in a small menu next to the button.
                ui.menu_button(RichText::new(if copy { "📥" } else { "⏷" }).size(15.0), |ui| {
                    if ui.checkbox(&mut copy, "📥 Copier les ajouts dans le dossier du projet").on_hover_text(where_tip.clone()).changed() {
                        self.s.copy_imports = copy;
                        self.s.save();
                    }
                })
                .response
                .on_hover_text(if copy { "Options d'import : les ajouts sont copiés dans le dossier du projet" } else { "Options d'import" });
            }
            let w = ui.available_width();
            if ui
                .add_sized([w, h], egui::Button::new(RichText::new("📂  Importer des fichiers").size(if cui { 15.0 } else { 16.0 }).strong()).fill(BG3).stroke(Stroke::new(1.5, ACCENT)).corner_radius(8))
                .on_hover_text("Vidéos, photos ou sons (Ctrl+I).\nVous pouvez aussi les glisser dans la fenêtre.")
                .clicked()
            {
                self.import_dialog();
            }
        });
        if self.busy.iter().any(|b| b == "import") {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Lecture des fichiers en cours…").color(ACCENT));
            });
        }
        if !cui && ui.checkbox(&mut copy, RichText::new("📥 Copier les ajouts dans le dossier du projet").small()).on_hover_text(where_tip).changed() {
            self.s.copy_imports = copy;
            self.s.save();
        }
        if let Some((done, total)) = &self.gather_job {
            let k = done.load(std::sync::atomic::Ordering::Relaxed);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(format!("Copie dans le dossier du projet… {k} / {total}")).color(ACCENT));
            });
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            let lb = |icon: &str, text: &str| if cui { icon.to_string() } else { format!("{icon} {text}") };
            if self.on(Feature::Titles) && ui.button(lb("🔤", "Titre")).on_hover_text("Ajoute un texte sur la vidéo, à la ligne rouge.").clicked() {
                self.add_title();
            }
            if ui.button(lb("🎨", "Fond de couleur")).on_hover_text("Ajoute un fond uni à la fin du montage (pratique sous un titre).").clicked() {
                self.add_color_or_pattern(MediaKind::Color);
            }
            if ui.button(lb("🎤", "Micro")).on_hover_text("Enregistre un son avec le micro de l'ordinateur (voix off, commentaire…) et le place sur la frise.").clicked() {
                self.show_rec = true;
                self.rec_error = None;
            }
            let lib = self.show_library;
            if ui
                .selectable_label(lib, lb("📚", "Bibliothèque"))
                .on_hover_text("Fichiers communs à tous vos projets (logo, musique, générique…). Cliquez encore pour revenir aux fichiers du projet.")
                .clicked()
            {
                self.show_library = !lib;
                self.library_scan = -10.0;
            }
            if self.s.level >= Level::Intermediate && ui.button(lb("📺", "Mire")).on_hover_text("Ajoute des barres de couleur de test.").clicked() {
                self.add_color_or_pattern(MediaKind::TestPattern);
            }
        });
        ui.separator();
        if self.show_library {
            self.library_view(ui);
            return;
        }
        let items = self.sorted_media();
        if items.is_empty() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::click());
            let p = ui.painter();
            p.rect_filled(r, 10.0, BG1);
            p.rect_stroke(r, 10.0, Stroke::new(1.5, if resp.hovered() { ACCENT } else { BG3 }), StrokeKind::Inside);
            p.text(r.center() - vec2(0.0, 34.0), Align2::CENTER_CENTER, "⬇", FontId::proportional(34.0), WEAK);
            p.text(r.center() + vec2(0.0, 6.0), Align2::CENTER_CENTER, "Glissez ici vos vidéos,", FontId::proportional(14.5), TEXT);
            p.text(r.center() + vec2(0.0, 26.0), Align2::CENTER_CENTER, "photos et sons", FontId::proportional(14.5), TEXT);
            p.text(r.center() + vec2(0.0, 52.0), Align2::CENTER_CENTER, "ou cliquez pour les choisir", FontId::proportional(12.0), WEAK);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.import_dialog();
            }
            return;
        }
        // One row (wrapping only when narrow): type filters with counts, then the sort order.
        let total = items.len();
        let filter = self.s.bin_filter;
        let shown_n = items.iter().filter(|m| filter.keeps(m.kind)).count();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for f in crate::features::BinFilter::ALL {
                let n = items.iter().filter(|m| f.keeps(m.kind)).count();
                if f != crate::features::BinFilter::All && n == 0 && filter != f {
                    continue;
                }
                let on = filter == f;
                let label = RichText::new(format!("{} {n}", f.label())).small();
                if ui.add(egui::Button::new(if on { label.color(Color32::WHITE) } else { label }).selected(on).corner_radius(10)).on_hover_text(f.tip()).clicked() && !on {
                    self.s.bin_filter = f;
                    self.s.save();
                }
            }
            if shown_n != total {
                ui.label(RichText::new(format!("{shown_n} sur {total}")).small().color(WEAK));
            }
            ui.add_space(6.0);
            let mut sort = self.s.bin_sort;
            egui::ComboBox::from_id_salt("bin_sort")
                .selected_text(sort.label())
                .show_ui(ui, |ui| {
                    for k in crate::features::BinSort::ALL {
                        ui.selectable_value(&mut sort, k, k.label());
                    }
                })
                .response
                .on_hover_text("Ordre des fichiers (les dates sont celles des fichiers sur l'ordinateur)");
            if sort != self.s.bin_sort {
                self.s.bin_sort = sort;
                self.s.save();
            }
        });
        // Where the files are: inside the project's folder or not (once the project is saved).
        let outside_n = items.iter().filter(|m| self.is_outside(m)).count();
        let with_path = items.iter().filter(|m| m.path.is_some()).count();
        if self.path.is_some() && (outside_n > 0 || self.loc_filter != 0) && with_path > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let inside_n = with_path - outside_n;
                for (k, label, tip) in [
                    (1u8, format!("📁 Dans le projet {inside_n}"), "Seulement les fichiers rangés dans le dossier du projet (cliquez encore pour tout revoir)"),
                    (2, format!("↗ Ailleurs {outside_n}"), "Seulement les fichiers ailleurs sur l'ordinateur : ils manqueront si vous transférez le dossier du projet (cliquez encore pour tout revoir)"),
                ] {
                    let on = self.loc_filter == k;
                    if !on && (k == 1 && inside_n == 0 || k == 2 && outside_n == 0) {
                        continue;
                    }
                    let mut text = RichText::new(label).small();
                    if on {
                        text = text.color(Color32::WHITE);
                    } else if k == 2 {
                        text = text.color(ACCENT);
                    }
                    if ui.add(egui::Button::new(text).selected(on).corner_radius(10)).on_hover_text(tip).clicked() {
                        self.loc_filter = if on { 0 } else { k };
                    }
                }
                if outside_n > 0 && self.gather_job.is_none() && ui.add(egui::Button::new(RichText::new(format!("📥 Copier ({outside_n})")).small()).corner_radius(10)).on_hover_text("Copie dans le dossier du projet les fichiers qui sont ailleurs ; le projet utilisera les copies. Les originaux ne bougent pas.").clicked() {
                    self.gather_files(None);
                }
            });
        }
        let filter = self.s.bin_filter;
        let loc = if self.path.is_some() { self.loc_filter } else { 0 };
        let items: Vec<Media> = items
            .into_iter()
            .filter(|m| filter.keeps(m.kind))
            .filter(|m| match loc {
                1 => m.path.is_some() && !self.is_outside(m),
                2 => self.is_outside(m),
                _ => true,
            })
            .collect();
        if items.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new("Aucun fichier de ce type.").color(WEAK));
            if ui.button("Tout montrer").clicked() {
                self.s.bin_filter = crate::features::BinFilter::All;
                self.loc_filter = 0;
                self.s.save();
            }
            return;
        }
        const CARD: f32 = 265.0;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let gap = 6.0;
            let width = ui.available_width();
            let cols = (((width + gap) / (CARD + gap)).floor() as usize).max(1);
            let card_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
            // Each card gets exactly its slot: it can never push the panel wider.
            for row in items.chunks(cols) {
                let origin = ui.cursor().min;
                let mut row_h: f32 = 0.0;
                for (k, m) in row.iter().enumerate() {
                    let slot = Rect::from_min_size(pos2(origin.x + k as f32 * (card_w + gap), origin.y), vec2(card_w, 10_000.0));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(slot).layout(egui::Layout::top_down(egui::Align::Min)));
                    child.set_clip_rect(slot.intersect(ui.clip_rect()));
                    self.media_card(&mut child, m);
                    row_h = row_h.max(child.min_rect().height());
                }
                ui.advance_cursor_after_rect(Rect::from_min_size(origin, vec2(width, row_h)));
            }
        });
    }

    /// The library: files shared by all projects, each one added to this project in a click.
    fn library_view(&mut self, ui: &mut egui::Ui) {
        self.refresh_library(false);
        let dir = self.library_dir();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("📚 Bibliothèque").strong());
            if ui.small_button("📂 Ouvrir le dossier").on_hover_text(format!("{}\nPosez-y vos fichiers communs : ils apparaissent ici.", dir.display())).clicked() {
                crate::library::open_folder(&dir);
            }
            if ui.small_button("Changer…").on_hover_text("Choisir un autre dossier pour la bibliothèque").clicked() {
                self.pick_library_dir();
            }
        });
        if self.busy.iter().any(|b| b == "library") {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Copie dans la bibliothèque…").color(ACCENT));
            });
        }
        if self.library.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("La bibliothèque est vide.").color(TEXT));
            ui.label(RichText::new("Clic droit sur un fichier du projet : « 📚 Mettre dans la bibliothèque », ou posez des fichiers dans son dossier.").small().color(WEAK));
            return;
        }
        if !self.s.compact() {
            ui.label(RichText::new("Fichiers communs à tous vos projets.").small().color(WEAK));
        }
        let in_project: std::collections::HashSet<String> = self.p.media.iter().filter_map(|m| m.path.clone()).collect();
        let mut add: Option<std::path::PathBuf> = None;
        let entries = self.library.clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for e in &entries {
                egui::Frame::new().fill(BG1).corner_radius(6).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(e.icon).size(16.0));
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(RichText::new(&e.name).strong()).truncate()).on_hover_text(e.path.display().to_string());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(crate::library::size_text(e.size)).small().color(WEAK));
                                let here = in_project.contains(&e.path.to_string_lossy().into_owned());
                                if here {
                                    ui.label(RichText::new("✔ dans le projet").small().color(GREEN));
                                } else if ui.small_button("➕ Ajouter au projet").on_hover_text("Le fichier rejoint « Mes fichiers » de ce projet.").clicked() {
                                    add = Some(e.path.clone());
                                }
                            });
                        });
                    });
                });
                ui.add_space(3.0);
            }
        });
        if let Some(p) = add {
            self.import_paths(vec![p]);
            self.toast("📚 Ajouté au projet : retrouvez-le dans les fichiers du projet (cliquez à nouveau sur « Bibliothèque »).", ToastKind::Info);
        }
    }

    fn media_card(&mut self, ui: &mut egui::Ui, m: &Media) {
        let thumb = self.thumb(&ui.ctx().clone(), m.id);
        let outside = self.is_outside(m);
        let missing = m.path.as_ref().is_some_and(|p| !std::path::Path::new(p).exists());
        let mut gather = false;
        let used = self.p.clips.iter().filter(|c| c.media == m.id).count();
        let source_on = self.on(Feature::SourceTrim);
        let mut add = false;
        let mut src = false;
        let mut remove = false;
        let mut listen = false;
        let mut view = false;
        let viewable = m.kind != MediaKind::Audio || m.path.is_some();
        let viewing = self.mode == PlayerMode::Source && self.src_media == Some(m.id);
        let listening = self.listen.as_ref().filter(|l| l.0 == m.id).map(|l| l.1.clock().unwrap_or(0.0));
        let mut over_button = false;
        let mut insert_btn = false;
        let mut to_library = false;
        let cui = self.s.compact();
        // The card itself senses dragging *below* its buttons, so every click on a button lands on it.
        let resp = ui
            .scope_builder(egui::UiBuilder::new().id_salt(("media", m.id)).sense(Sense::click_and_drag()), |ui| {
                egui::Frame::new().fill(BG1).corner_radius(8).inner_margin(Margin::same(6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, tr) = ui.allocate_exact_size(vec2(88.0, 50.0), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(r, 4.0, Color32::from_rgb(12, 12, 14));
                        if viewing {
                            p.rect_stroke(r.expand(2.0), 5.0, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
                        }
                        if let Some(t) = &thumb {
                            let sz = t.size_vec2();
                            let s = (r.width() / sz.x).min(r.height() / sz.y);
                            p.image(t.id(), Rect::from_center_size(r.center(), sz * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        } else {
                            p.text(r.center(), Align2::CENTER_CENTER, m.kind.icon(), FontId::proportional(22.0), WEAK);
                        }
                        if viewable && tr.hovered() {
                            p.circle_filled(r.center(), 14.0, Color32::from_black_alpha(160));
                            p.text(r.center() + vec2(1.5, 0.0), Align2::CENTER_CENTER, "▶", FontId::proportional(15.0), Color32::WHITE);
                        }
                        over_button |= tr.hovered() && viewable;
                        if viewable && tr.on_hover_text("Voir ce fichier dans l'aperçu").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            view = true;
                        }
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(RichText::new(&m.name).strong()).truncate()).on_hover_text(m.path.clone().unwrap_or_else(|| m.name.clone()));
                            let dur = if m.kind.infinite() {
                                "durée libre".to_string()
                            } else {
                                format!("{}{}", fmt_time(m.duration), if m.duration_known { "" } else { " (estimée)" })
                            };
                            if let Some(pos) = listening {
                                ui.label(RichText::new(format!("🔊 {} / {}", fmt_time(pos), fmt_time(m.duration))).small().color(ACCENT));
                            } else if cui {
                                // Compact: the "add" button and the use count sit on the type line.
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{} {}", m.kind.icon(), dur)).small().color(WEAK)).on_hover_text(m.kind.label());
                                    let b = ui.small_button("➕");
                                    over_button |= b.hovered();
                                    if b.on_hover_text("Ajouter à la frise (à la fin du montage). Clic droit sur la carte : autres actions.").clicked() {
                                        add = true;
                                    }
                                    if used > 0 {
                                        ui.label(RichText::new(format!("✔ ×{used}")).small().color(GREEN)).on_hover_text("Nombre d'utilisations sur la frise");
                                    }
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{} {} · {}", m.kind.icon(), m.kind.label(), dur)).small().color(WEAK));
                                    if used > 0 {
                                        ui.label(RichText::new(format!("✔ ×{used}")).small().color(GREEN)).on_hover_text("Nombre d'utilisations sur la frise");
                                    }
                                });
                            }
                            if missing {
                                ui.label(RichText::new("⚠ fichier introuvable").small().color(Color32::from_rgb(240, 90, 90))).on_hover_text(format!("Ce fichier n'est plus à cet endroit :\n{}", m.path.clone().unwrap_or_default()));
                            } else if outside {
                                ui.label(RichText::new("↗ hors du projet").small().color(ACCENT)).on_hover_text(format!("Ce fichier est ailleurs que dans le dossier du projet :\n{}\nClic droit : « Copier dans le dossier du projet ».", m.path.clone().unwrap_or_default()));
                            }
                        });
                    });
                    // Buttons on their own row, across the whole card (not in the compact interface).
                    if !cui {
                    ui.horizontal_wrapped(|ui| {
                        if m.kind != MediaKind::Audio {
                            let b = ui.small_button(if viewing { "👁" } else { "▶" });
                            #[cfg(test)]
                            self.test_rects.push((format!("voir{}", m.id), b.rect));
                            over_button |= b.hovered();
                            if b.on_hover_text("Voir ce fichier (avec son son) dans l'aperçu, sans le placer sur la frise").clicked() {
                                view = true;
                            }
                        } else if m.has_audio && m.path.is_some() {
                            let (label, tip) = if listening.is_some() { ("⏹ Arrêter", "Arrêter l'écoute") } else { ("🔊 Écouter", "Écouter le son de ce fichier sans le placer sur la frise") };
                            let b = ui.small_button(label);
                            over_button |= b.hovered();
                            if b.on_hover_text(tip).clicked() {
                                listen = true;
                            }
                        }
                        let b = ui.small_button("➕ Ajouter");
                        over_button |= b.hovered();
                        if b.on_hover_text("Ajouter à la frise (à la fin du montage)").clicked() {
                            add = true;
                        }
                        let b = ui.small_button("⤵ Insérer");
                        over_button |= b.hovered();
                        if b.on_hover_text("Insérer à la ligne rouge : le clip sous la ligne est coupé en deux et la suite se décale (clic droit : « Insérer au début »).").clicked() {
                            insert_btn = true;
                        }
                    });
                    }
                });
            })
            .response;
        #[cfg(test)]
        self.test_rects.push((format!("card{}", m.id), resp.rect));
        if resp.drag_started() {
            egui::DragAndDrop::set_payload(ui.ctx(), m.id);
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new(("media_drag", m.id)));
                let painter = ui.ctx().layer_painter(layer);
                let galley = painter.layout_no_wrap(format!("{} {}", m.kind.icon(), shorten(&m.name, 28)), FontId::proportional(14.0), Color32::WHITE);
                let r = Rect::from_min_size(pos + vec2(14.0, 10.0), galley.size() + vec2(16.0, 10.0));
                painter.rect_filled(r, 6.0, ACCENT.gamma_multiply(0.9));
                painter.galley(r.min + vec2(8.0, 5.0), galley, Color32::WHITE);
            }
        } else if resp.contains_pointer() && !over_button && !ui.ctx().is_being_dragged(resp.id) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let can_listen = m.kind == MediaKind::Audio && m.has_audio && m.path.is_some();
        let mut insert_at: Option<f64> = None;
        let playhead = self.t;
        resp.context_menu(|ui| {
            if ui.button("➕ Ajouter à la fin de la frise").clicked() {
                add = true;
                ui.close();
            }
            if ui.button("⤵ Insérer à la ligne rouge").on_hover_text("Le clip sous la ligne rouge est coupé en deux et la suite se décale.").clicked() {
                insert_at = Some(playhead);
                ui.close();
            }
            if ui.button("⏮ Insérer au début").clicked() {
                insert_at = Some(0.0);
                ui.close();
            }
            if m.path.is_some() && ui.button("📚 Mettre dans la bibliothèque").on_hover_text("Copie ce fichier dans la bibliothèque, pour le retrouver dans tous vos projets.").clicked() {
                to_library = true;
                ui.close();
            }
            if m.kind != MediaKind::Audio && ui.button("▶ Voir dans l'aperçu").clicked() {
                view = true;
                ui.close();
            }
            if can_listen && ui.button(if listening.is_some() { "⏹ Arrêter l'écoute" } else { "🔊 Écouter" }).clicked() {
                listen = true;
                ui.close();
            }
            if source_on && ui.button("🎯 Choisir un extrait").clicked() {
                src = true;
                ui.close();
            }
            if outside && !missing && ui.button("📥 Copier dans le dossier du projet").on_hover_text("Le projet utilisera la copie ; l'original ne bouge pas.").clicked() {
                gather = true;
                ui.close();
            }
            if ui.button("🗑 Retirer du projet").on_hover_text("Le fichier reste sur votre ordinateur.").clicked() {
                remove = true;
                ui.close();
            }
        });
        ui.add_space(4.0);
        if gather {
            self.gather_files(Some(vec![m.id]));
        }
        if listen {
            self.toggle_listen(m.id);
        }
        if view {
            self.preview_media(m.id);
        }
        if add {
            self.add_to_timeline(m.id, None);
        }
        if insert_btn {
            insert_at = Some(self.t);
        }
        if to_library {
            self.add_to_library(&[m.id]);
        }
        if let Some(t) = insert_at {
            self.insert_media_at(m.id, t);
        }
        if src {
            self.open_source(m.id);
        }
        if remove {
            if listening.is_some() {
                self.listen = None;
            }
            self.checkpoint("Retirer un fichier");
            self.p.remove_media(m.id);
            self.forget_thumb(m.id);
            if self.sel.and_then(|id| self.p.clip(id)).is_none() {
                self.sel = None;
            }
            if self.src_media == Some(m.id) {
                self.src_media = None;
                self.mode = PlayerMode::Project;
            }
        }
    }

    pub fn player(&mut self, ui: &mut egui::Ui) {
        #[cfg(test)]
        self.test_rects.push(("player".into(), ui.max_rect()));
        let has_any = !self.p.clips.is_empty() || self.p.media.iter().any(|m| m.kind != MediaKind::Title);
        if !has_any {
            self.welcome(ui);
            return;
        }
        if self.src_media.is_some() {
            ui.horizontal(|ui| {
                if ui.selectable_label(self.mode == PlayerMode::Project, "🎬 Montage").on_hover_text("Voir le montage complet").clicked() {
                    self.mode = PlayerMode::Project;
                    self.playing = false;
                }
                let name = self.src_media.and_then(|id| self.p.media(id)).map(|m| shorten(&m.name, 30)).unwrap_or_default();
                if ui.selectable_label(self.mode == PlayerMode::Source, format!("👁 Fichier : {name}")).on_hover_text("Le fichier choisi dans « Mes fichiers »").clicked() {
                    self.mode = PlayerMode::Source;
                    self.playing = false;
                }
            });
        } else {
            self.mode = PlayerMode::Project;
        }
        let ctx = ui.ctx().clone();
        let tex = self.update_preview(&ctx);
        let tex_size = tex.as_ref().map(|t| t.size_vec2());
        let avail = ui.available_size();
        let controls_h = if self.mode == PlayerMode::Source { 120.0 } else { 80.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(avail.x, (avail.y - controls_h).max(80.0)), Sense::click());
        {
            // How big the picture really is on screen, for a preview just as sharp.
            let (w, h) = (self.p.width.max(1) as f32, self.p.height.max(1) as f32);
            let fit = ((rect.width() - 8.0) / w).min((rect.height() - 8.0) / h).max(0.0);
            self.player_px = w.max(h) * fit * ui.ctx().pixels_per_point();
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, Color32::from_rgb(10, 10, 12));
        if let Some(tex) = tex {
            let sz = tex.size_vec2();
            let s = ((rect.width() - 8.0) / sz.x).min((rect.height() - 8.0) / sz.y);
            let r = Rect::from_center_size(rect.center(), sz * s);
            painter.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            if self.safe_guides && self.on(Feature::Scopes) {
                let st = Stroke::new(1.0, Color32::from_white_alpha(70));
                for k in 1..3 {
                    let x = r.left() + r.width() * k as f32 / 3.0;
                    let y = r.top() + r.height() * k as f32 / 3.0;
                    painter.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], st);
                    painter.line_segment([pos2(r.left(), y), pos2(r.right(), y)], st);
                }
                painter.rect_stroke(r.shrink2(r.size() * 0.05), 0.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 200, 0, 120)), StrokeKind::Inside);
            }
            if resp.hovered() && !self.playing {
                painter.circle_filled(rect.center(), 34.0, Color32::from_black_alpha(140));
                painter.text(rect.center() + vec2(3.0, 0.0), Align2::CENTER_CENTER, "▶", FontId::proportional(32.0), Color32::WHITE);
            }
        }
        if self.mode == PlayerMode::Project && self.p.clips.is_empty() {
            painter.text(rect.center() + vec2(0.0, 60.0), Align2::CENTER_CENTER, "Placez un fichier sur la frise pour le voir ici", FontId::proportional(15.0), WEAK);
        }
        // Choosing the zoom's target point: a click in the picture sets it.
        let k = self.zoom_edit;
        let zoom_clip = self.sel.filter(|_| self.zoom_pick && self.mode == PlayerMode::Project).and_then(|id| self.p.clip(id)).filter(|c| c.zooms.get(k).is_some()).cloned();
        if let (Some(c), Some(sz)) = (&zoom_clip, tex_size) {
            let s = ((rect.width() - 8.0) / sz.x).min((rect.height() - 8.0) / sz.y);
            let r = Rect::from_center_size(rect.center(), sz * s);
            let z = c.zooms[k].clone();
            let mark = pos2(r.left() + z.target[0] * r.width(), r.top() + z.target[1] * r.height());
            // The part of the picture that will fill the screen at full zoom.
            let (_, cx, cy) = z.full();
            #[cfg(test)]
            self.test_rects.push(("player_image".into(), r));
            let view = Rect::from_center_size(pos2(r.left() + cx * r.width(), r.top() + cy * r.height()), r.size() / z.amount.max(1.0));
            painter.rect_stroke(view, 2.0, Stroke::new(2.0, Color32::from_rgb(255, 220, 60)), StrokeKind::Outside);
            painter.circle_stroke(mark, 12.0, Stroke::new(2.5, Color32::from_rgb(255, 220, 60)));
            painter.circle_filled(mark, 3.0, Color32::from_rgb(255, 220, 60));
            let what = if c.zooms.len() > 1 { format!("Cliquez sur le point où zoomer (zoom {})", k + 1) } else { "Cliquez sur le point où zoomer".to_string() };
            painter.text(r.left_top() + vec2(10.0, 10.0), Align2::LEFT_TOP, what, FontId::proportional(15.0), Color32::from_rgb(255, 220, 60));
            let resp = resp.on_hover_cursor(egui::CursorIcon::Crosshair);
            if resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let target = [((p.x - r.left()) / r.width()).clamp(0.0, 1.0), ((p.y - r.top()) / r.height()).clamp(0.0, 1.0)];
                    let mut nc = c.clone();
                    if let Some(z) = nc.zooms.get_mut(k) {
                        z.target = target;
                    }
                    self.commit_clip(nc, "Zoom progressif");
                    self.zoom_pick = false;
                    self.toast("🔍 Point du zoom choisi : cliquez sur « ▶ Voir le zoom » pour le regarder.", ToastKind::Success);
                }
            }
        } else if resp.on_hover_text("Cliquez pour lire / mettre en pause (Espace)").clicked() {
            self.toggle_play();
        }
        ui.add_space(6.0);
        self.scrub_bar(ui);
        ui.add_space(4.0);
        self.transport(ui);
    }

    /// The preview alone on the whole screen; the controls show when the mouse moves.
    pub fn fullscreen_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let resp = ui.interact(rect, egui::Id::new("fullscreen_picture"), Sense::click());
        let (w, h) = (self.p.width.max(1) as f32, self.p.height.max(1) as f32);
        let fit = (rect.width() / w).min(rect.height() / h);
        self.player_px = w.max(h) * fit * ctx.pixels_per_point();
        let tex = self.update_preview(&ctx);
        let painter = ui.painter_at(rect);
        if let Some(tex) = &tex {
            let sz = tex.size_vec2();
            let s = (rect.width() / sz.x).min(rect.height() / sz.y);
            painter.image(tex.id(), Rect::from_center_size(rect.center(), sz * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        #[cfg(test)]
        self.test_rects.push(("fullscreen".into(), rect));
        let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed());
        if moved {
            self.fs_moved = self.now;
        }
        let show = !self.playing || self.now - self.fs_moved < 2.5;
        if resp.double_clicked() {
            self.set_fullscreen(false);
            return;
        }
        if resp.clicked() {
            self.toggle_play();
        }
        if !show {
            ctx.set_cursor_icon(egui::CursorIcon::None);
            if self.playing {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 96.0), rect.max);
        painter.rect_filled(bar, 0.0, Color32::from_black_alpha(170));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(24.0, 12.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        self.scrub_bar(&mut child);
        child.add_space(8.0);
        child.horizontal(|ui| {
            let now = self.cur_time();
            let play = egui::Button::new(RichText::new(if self.playing { "⏸" } else { "▶" }).size(22.0).color(Color32::from_rgb(35, 20, 8))).fill(ACCENT).corner_radius(20).min_size(vec2(60.0, 38.0));
            if ui.add(play).on_hover_text("Lecture / pause (Espace)").clicked() {
                self.toggle_play();
            }
            if ui.add(egui::Button::new(RichText::new("⏪ 5 s").size(15.0)).min_size(vec2(60.0, 34.0))).clicked() {
                self.seek((now - 5.0).max(0.0));
            }
            if ui.add(egui::Button::new(RichText::new("5 s ⏩").size(15.0)).min_size(vec2(60.0, 34.0))).clicked() {
                self.seek(now + 5.0);
            }
            ui.label(RichText::new(format!("{} / {}", fmt_time(now), fmt_time(self.total_time()))).monospace().size(15.0).color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let b = ui.add(egui::Button::new(RichText::new("✖ Quitter le plein écran").size(15.0)).min_size(vec2(0.0, 34.0))).on_hover_text("Échap ou double-clic sur l'image");
                #[cfg(test)]
                self.test_rects.push(("fullscreen_exit".into(), b.rect));
                if b.clicked() {
                    self.set_fullscreen(false);
                }
            });
        });
    }

    fn scrub_bar(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click_and_drag());
        let total = self.total_time().max(0.001);
        let p = ui.painter();
        let bar = Rect::from_min_max(pos2(r.left(), r.center().y - 3.0), pos2(r.right(), r.center().y + 3.0));
        p.rect_filled(bar, 3.0, BG2);
        let tx = r.left() + (self.cur_time() / total) as f32 * r.width();
        if self.mode == PlayerMode::Source {
            let ix = r.left() + (self.src_in / total) as f32 * r.width();
            let ox = r.left() + (self.src_out.unwrap_or(total) / total) as f32 * r.width();
            p.rect_filled(Rect::from_min_max(pos2(ix, bar.top() - 3.0), pos2(ox, bar.bottom() + 3.0)), 3.0, BLUE.gamma_multiply(0.6));
        } else {
            p.rect_filled(Rect::from_min_max(bar.min, pos2(tx, bar.max.y)), 3.0, ACCENT);
            for m in &self.p.markers {
                let x = r.left() + (m.time / total) as f32 * r.width();
                p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(2.0, ACCENT.gamma_multiply(0.7)));
            }
        }
        p.circle_filled(pos2(tx, r.center().y), if resp.hovered() || resp.dragged() { 8.0 } else { 6.5 }, Color32::WHITE);
        if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.seek(((pos.x - r.left()) / r.width()) as f64 * total);
            }
        }
    }

    fn transport(&mut self, ui: &mut egui::Ui) {
        let tc = self.on(Feature::Timecode);
        let fr = self.p.frame();
        ui.horizontal(|ui| {
            let now = self.cur_time();
            let total = self.total_time();
            let full = ui.available_width();
            let left = ui.cursor().left();
            let txt = if tc { format!("{} / {}", fmt_timecode(now, self.p.fps), fmt_timecode(total, self.p.fps)) } else { format!("{} / {}", fmt_time(now), fmt_time(total)) };
            ui.label(RichText::new(txt).monospace().size(14.0).color(TEXT));
            let used = ui.cursor().left() - left;
            let group = if tc { 450.0 } else { 350.0 } + if self.s.compact() { 70.0 } else { 0.0 };
            ui.add_space(((full - group) * 0.5 - used).max(8.0));
            let big = |t: &str| egui::Button::new(RichText::new(t.to_string()).size(18.0)).min_size(vec2(40.0, 34.0));
            if ui.add(big("⏮")).on_hover_text("Aller au début (Début)").clicked() {
                self.seek(0.0);
            }
            if ui.add(big("⏪")).on_hover_text("Point de coupe précédent (flèche haut)").clicked() {
                if self.mode == PlayerMode::Project {
                    self.jump_edit(false);
                } else {
                    self.seek(now - 1.0);
                }
            }
            if tc && ui.add(big("◀|")).on_hover_text("Image précédente ( , )").clicked() {
                self.seek(now - fr);
            }
            let play = egui::Button::new(RichText::new(if self.playing { "⏸" } else { "▶" }).size(22.0).color(Color32::from_rgb(35, 20, 8)))
                .fill(ACCENT)
                .corner_radius(20)
                .min_size(vec2(60.0, 38.0));
            if ui.add(play).on_hover_text("Lecture / pause (Espace)").clicked() {
                self.toggle_play();
            }
            if tc && ui.add(big("|▶")).on_hover_text("Image suivante ( . )").clicked() {
                self.seek(now + fr);
            }
            if ui.add(big("⏩")).on_hover_text("Point de coupe suivant (flèche bas)").clicked() {
                if self.mode == PlayerMode::Project {
                    self.jump_edit(true);
                } else {
                    self.seek(now + 1.0);
                }
            }
            if ui.add(big("⏭")).on_hover_text("Aller à la fin (Fin)").clicked() {
                self.seek(total);
            }
            ui.toggle_value(&mut self.loop_play, RichText::new("🔁").size(16.0)).on_hover_text("Lire en boucle");
            if ui.add(egui::Button::new(RichText::new("⛶").size(18.0)).min_size(vec2(40.0, 34.0))).on_hover_text("Plein écran (touche F) ; Échap pour revenir").clicked() {
                self.set_fullscreen(true);
            }
            let cui = self.s.compact();
            let mut smooth = self.s.smooth_preview;
            let fps = if smooth { self.preview_fps() } else { (self.p.fps * 2.0).min(60.0).max(self.p.fps) };
            let smooth_tip = format!(
                "Aperçu fluide : {fps} images par seconde au lieu de {}, si l'ordinateur suit.\nUtile pour les vidéos filmées en 50 ou 60 images/s. Ne change pas la vidéo exportée.",
                self.p.fps
            );
            let guides_tip = "Repères : une grille des tiers et la zone de sécurité.";
            if cui {
                // Compact: small icon toggles right after the other buttons.
                if ui.toggle_value(&mut smooth, RichText::new("🎞").size(15.0)).on_hover_text(&smooth_tip).changed() {
                    self.set_smooth_preview(smooth);
                }
                if self.on(Feature::Scopes) {
                    ui.toggle_value(&mut self.safe_guides, RichText::new("⊞").size(15.0)).on_hover_text(guides_tip);
                }
            } else {
                let room = ui.available_width();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if room > 60.0 && ui.toggle_value(&mut smooth, RichText::new("🎞 Fluide").size(13.0)).on_hover_text(&smooth_tip).changed() {
                        self.set_smooth_preview(smooth);
                    }
                    if self.on(Feature::Scopes) && room > 110.0 {
                        ui.toggle_value(&mut self.safe_guides, "⊞ Repères").on_hover_text(guides_tip);
                    }
                    if room > 220.0 || (!self.on(Feature::Scopes) && room > 100.0) {
                        ui.label(RichText::new(self.p.format.label()).small().color(WEAK)).on_hover_text("Forme de la vidéo (modifiable à droite quand aucun clip n'est choisi)");
                    }
                });
            }
        });
        if self.mode == PlayerMode::Source && !self.on(Feature::SourceTrim) {
            ui.horizontal(|ui| {
                if ui.add(accent_button("➕ Ajouter à la frise", 14.0)).on_hover_text("Place tout le fichier à la fin du montage").clicked() {
                    self.add_source_selection();
                }
                if ui.button("⟲ Revenir au montage").clicked() {
                    self.mode = PlayerMode::Project;
                    self.playing = false;
                }
            });
        }
        if self.mode == PlayerMode::Source && self.on(Feature::SourceTrim) {
            ui.horizontal(|ui| {
                let total = self.total_time();
                if ui.button("📌 Début ici (I)").on_hover_text("L'extrait commencera à cet instant.").clicked() {
                    self.src_in = self.src_t;
                }
                if ui.button("📌 Fin ici (O)").on_hover_text("L'extrait s'arrêtera à cet instant.").clicked() {
                    self.src_out = Some(self.src_t);
                }
                let out = self.src_out.unwrap_or(total);
                ui.label(RichText::new(format!("Extrait : {} – {} ({})", fmt_time(self.src_in), fmt_time(out), fmt_time((out - self.src_in).max(0.0)))).color(WEAK));
                if ui.add(accent_button("➕ Ajouter l'extrait à la frise", 14.0)).clicked() {
                    self.add_source_selection();
                }
            });
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.06).clamp(8.0, 40.0));
                ui.label(RichText::new("Bienvenue 👋").size(30.0).strong());
                ui.label(RichText::new("Créez votre vidéo en quatre étapes : importer, placer, couper, exporter.").size(16.0).color(WEAK));
                ui.add_space(18.0);
                self.recent_cards(ui);
                ui.label(RichText::new("1. Choisissez la forme de votre vidéo").strong().size(16.0));
                ui.add_space(6.0);
                let card = vec2(128.0, 118.0);
                let total = card.x * 4.0 + 3.0 * 10.0;
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - total) * 0.5).max(0.0));
                    for f in Format::ALL {
                        let (r, resp) = ui.allocate_exact_size(card, Sense::click());
                        let on = self.p.format == f;
                        let p = ui.painter();
                        p.rect_filled(r, 10.0, if on { Color32::from_rgb(60, 42, 28) } else if resp.hovered() { BG2 } else { BG1 });
                        p.rect_stroke(r, 10.0, Stroke::new(if on { 2.0 } else { 1.0 }, if on { ACCENT } else { BG3 }), StrokeKind::Inside);
                        let (w, h) = f.size();
                        let s = 46.0 / w.max(h) as f32;
                        let ir = Rect::from_center_size(pos2(r.center().x, r.top() + 36.0), vec2(w as f32 * s, h as f32 * s));
                        p.rect_stroke(ir, 3.0, Stroke::new(2.0, if on { ACCENT } else { TEXT }), StrokeKind::Inside);
                        p.text(pos2(r.center().x, r.top() + 74.0), Align2::CENTER_CENTER, f.label(), FontId::proportional(13.5), TEXT);
                        p.text(pos2(r.center().x, r.top() + 94.0), Align2::CENTER_CENTER, shorten(f.hint(), 22), FontId::proportional(10.5), WEAK);
                        if resp.on_hover_text(f.hint()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.start_project(f);
                        }
                        ui.add_space(10.0 - ui.spacing().item_spacing.x);
                    }
                });
                ui.add_space(20.0);
                ui.label(RichText::new("2. Ajoutez vos fichiers").strong().size(16.0));
                ui.add_space(6.0);
                if ui.add(accent_button("📂  Importer mes vidéos, photos et sons", 16.5).min_size(vec2(360.0, 48.0))).clicked() {
                    self.import_dialog();
                }
                ui.label(RichText::new("…ou glissez-les directement dans cette fenêtre").color(WEAK));
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - 380.0) * 0.5).max(0.0));
                    if ui.add(egui::Button::new("✨ Essayer avec un exemple").min_size(vec2(185.0, 34.0))).on_hover_text("Ouvre un petit montage déjà prêt pour découvrir l'outil.").clicked() {
                        self.build_demo();
                    }
                    if ui.add(egui::Button::new("📁 Ouvrir un projet").min_size(vec2(185.0, 34.0))).clicked() {
                        self.request(Pending::Open);
                    }
                });
            });
        });
    }

    /// "Reprendre un projet": the recent projects as large cards at the top of the welcome screen.
    fn recent_cards(&mut self, ui: &mut egui::Ui) {
        let recent = self.recent_projects();
        if recent.is_empty() {
            return;
        }
        ui.label(RichText::new("Reprendre un projet").strong().size(16.0));
        ui.add_space(6.0);
        let card = vec2(250.0, 66.0);
        let gap = 10.0;
        let per_row = (((ui.available_width() + gap) / (card.x + gap)).floor() as usize).clamp(1, 3);
        let mut open = None;
        let mut forget = None;
        for (row, chunk) in recent.chunks(per_row).enumerate() {
            let total = chunk.len() as f32 * card.x + (chunk.len() as f32 - 1.0) * gap;
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - total) * 0.5).max(0.0));
                for (k, r) in chunk.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(card, Sense::click());
                    #[cfg(test)]
                    self.test_rects.push((format!("recent{}", row * per_row + k), rect));
                    let first = row == 0 && k == 0;
                    let p = ui.painter();
                    p.rect_filled(rect, 10.0, if resp.hovered() { BG2 } else { BG1 });
                    p.rect_stroke(rect, 10.0, Stroke::new(if first { 2.0 } else { 1.0 }, if first { ACCENT } else { BG3 }), StrokeKind::Inside);
                    p.text(pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, "🎬", FontId::proportional(22.0), if first { ACCENT } else { TEXT });
                    p.text(pos2(rect.left() + 48.0, rect.top() + 22.0), Align2::LEFT_CENTER, shorten(&project_name(r), 24), FontId::proportional(15.0), TEXT);
                    p.text(pos2(rect.left() + 48.0, rect.top() + 45.0), Align2::LEFT_CENTER, modified_ago(r), FontId::proportional(12.0), WEAK);
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{r}\nClic droit : retirer de la liste"));
                    if resp.clicked() {
                        open = Some(r.clone());
                    }
                    resp.context_menu(|ui| {
                        if ui.button("✖ Retirer de la liste").on_hover_text("Le fichier du projet n'est pas supprimé.").clicked() {
                            forget = Some(r.clone());
                            ui.close();
                        }
                    });
                    ui.add_space(gap - ui.spacing().item_spacing.x);
                }
            });
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
        let mut auto = self.s.reopen_last;
        if ui.checkbox(&mut auto, "Rouvrir automatiquement le dernier projet au démarrage").changed() {
            self.s.reopen_last = auto;
            self.s.save();
        }
        ui.add_space(14.0);
        ui.separator();
        ui.add_space(10.0);
        ui.label(RichText::new("…ou commencez une nouvelle vidéo").size(15.0).color(WEAK));
        ui.add_space(8.0);
        if let Some(r) = open {
            self.open_recent(&r);
        }
        if let Some(r) = forget {
            self.forget_recent(&r);
        }
    }
}

fn project_name(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// "modifié il y a 3 jours" from the file's date.
fn modified_ago(path: &str) -> String {
    let Some(age) = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()) else {
        return String::new();
    };
    let s = age.as_secs();
    let plural = |n: u64, one: &str, many: &str| if n > 1 { format!("{n} {many}") } else { format!("{n} {one}") };
    match s {
        0..=59 => "modifié à l'instant".into(),
        60..=3599 => format!("modifié il y a {}", plural(s / 60, "minute", "minutes")),
        3600..=86_399 => format!("modifié il y a {}", plural(s / 3600, "heure", "heures")),
        86_400..=172_799 => "modifié hier".into(),
        172_800..=1_209_599 => format!("modifié il y a {} jours", s / 86_400),
        1_209_600..=5_183_999 => format!("modifié il y a {} semaines", s / 604_800),
        _ => format!("modifié il y a {}", plural(s / 2_592_000, "mois", "mois")),
    }
}
