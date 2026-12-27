//! Windows (export, tools & level, help, unsaved-changes question) and notifications.

use crate::app::*;
use crate::export::Codec;
use crate::features::*;
use crate::media;
use crate::model::*;
use crate::ui_panels::accent_button;
use eframe::egui::{self, vec2, Align2, Color32, FontId, Margin, RichText, Stroke, StrokeKind};

impl App {
    pub fn windows(&mut self, ctx: &egui::Context) {
        self.thumbnail_window(ctx);
        if self.export.open {
            let mut open = true;
            egui::Window::new("⬆ Exporter la vidéo")
                .collapsible(false)
                .resizable(false)
                .default_width(560.0)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .open(&mut open)
                .show(ctx, |ui| self.export_ui(ui));
            if !open {
                self.export.open = false;
            }
        }
        if self.show_tools {
            let mut open = true;
            egui::Window::new("⚙ Outils et niveau")
                .collapsible(false)
                .default_width(520.0)
                .default_height(560.0)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .open(&mut open)
                .show(ctx, |ui| self.tools_ui(ui));
            self.show_tools &= open;
        }
        if self.show_help {
            let mut open = true;
            egui::Window::new("❓ Aide")
                .collapsible(false)
                .default_width(520.0)
                .default_height(520.0)
                .open(&mut open)
                .show(ctx, |ui| self.help_ui(ui));
            self.show_help &= open;
        }
        if self.show_rec {
            let mut open = true;
            egui::Window::new("🎤 Enregistrer un son")
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .anchor(Align2::CENTER_TOP, vec2(0.0, 140.0))
                .open(&mut open)
                .show(ctx, |ui| self.record_ui(ui));
            if !open {
                if self.rec.is_some() {
                    // Closing the window throws the recording away.
                    if let Some(r) = self.rec.take() {
                        r.stop();
                        let path = r.path.clone();
                        drop(r);
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(400));
                            let _ = std::fs::remove_file(path);
                        });
                    }
                    self.playing = false;
                }
                self.show_rec = false;
            }
        }
        if self.recovery.is_some() {
            let (n, name) = self.recovery.as_ref().map(|p| (p.clips.len(), p.name.clone())).unwrap_or_default();
            egui::Modal::new(egui::Id::new("recovery")).show(ctx, |ui| {
                ui.set_width(440.0);
                ui.heading("🛟 Récupérer votre travail ?");
                ui.label(format!("Bobine s'est fermée la dernière fois sans que le projet « {name} » ({n} clip(s)) soit enregistré. Une copie automatique a été gardée."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(accent_button("Récupérer", 14.0)).clicked() {
                        self.restore_recovery();
                        crate::safety::clear_recovery();
                    }
                    if ui.button("Non, repartir de zéro").clicked() {
                        self.recovery = None;
                        crate::safety::clear_recovery();
                    }
                });
            });
        }
        if self.ask_ffmpeg {
            let source = crate::ffmpeg_install::sources();
            egui::Modal::new(egui::Id::new("ask_ffmpeg")).show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading("Installer FFmpeg ?");
                match &source {
                    Ok((site, _)) => {
                        ui.label(format!(
                            "Bobine va télécharger FFmpeg (environ 40 à 80 Mo) depuis le site {site}, puis l'installer dans votre dossier personnel. Aucun mot de passe n'est demandé et rien d'autre n'est modifié sur l'ordinateur."
                        ));
                        ui.label(RichText::new("Ensuite : aperçu des vidéos, durées exactes et export MP4 avec le son.").color(WEAK));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.add(accent_button("⬇ Installer", 14.0)).clicked() {
                                self.start_ffmpeg_install();
                            }
                            if ui.button("Annuler").clicked() {
                                self.ask_ffmpeg = false;
                            }
                        });
                    }
                    Err(e) => {
                        ui.label(e.as_str());
                        if ui.button("Fermer").clicked() {
                            self.ask_ffmpeg = false;
                        }
                    }
                }
            });
        }
        if let Some(what) = self.pending {
            egui::Modal::new(egui::Id::new("pending")).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading("Enregistrer les modifications ?");
                ui.label("Votre projet contient des changements qui ne sont pas encore enregistrés.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(accent_button("💾 Enregistrer", 14.0)).clicked() && self.save(false) {
                        self.pending = None;
                        self.run_pending(what);
                    }
                    if ui.button("Ne pas enregistrer").clicked() {
                        self.pending = None;
                        self.run_pending(what);
                    }
                    if ui.button("Annuler").clicked() {
                        self.pending = None;
                    }
                });
            });
        }
    }

    fn export_ui(&mut self, ui: &mut egui::Ui) {
        let ff = media::tools().is_some();
        if !ff {
            egui::Frame::new().fill(Color32::from_rgb(70, 46, 20)).corner_radius(8).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("⚠ FFmpeg n'est pas installé sur cet ordinateur").strong());
                ui.label("Impossible pour l'instant de créer un fichier vidéo MP4. Vous pouvez exporter une suite d'images PNG (une par image du film) ou l'image affichée, ou installer FFmpeg en un clic.");
                if let Some((txt, _)) = self.ffmpeg_progress_text() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(txt);
                    });
                } else if ui.add(accent_button("⬇ Installer FFmpeg automatiquement", 14.0)).clicked() {
                    self.ask_ffmpeg = true;
                }
            });
            ui.add_space(6.0);
        }
        ui.label(RichText::new("1. À quoi servira la vidéo ?").strong().size(15.0));
        let purposes = [
            ("💻", "Ordinateur / TV", "Haute définition"),
            ("🌐", "Partage rapide", "Fichier léger, 720p"),
            ("📱", "Réseaux sociaux", "1080 px, format du projet"),
            ("⭐", "Qualité maximale", "Pleine résolution"),
            ("🎵", "Son seulement", "Fichier MP3, sans l'image"),
        ];
        egui::Grid::new("purpose").num_columns(2).spacing(vec2(8.0, 8.0)).show(ui, |ui| {
            for (i, (icon, t, d)) in purposes.iter().enumerate() {
                let on = self.export.purpose == i;
                let b = egui::Button::new(RichText::new(format!("{icon}  {t}\n{d}")).color(if on { Color32::WHITE } else { TEXT })).selected(on).min_size(vec2(255.0, 46.0));
                let sound = i == crate::app::SOUND_ONLY;
                let r = ui.add_enabled(ff || !sound, b);
                let r = if sound { r.on_hover_text("Le son du montage seul (musique, voix…), dans un fichier MP3 lisible partout.").on_disabled_hover_text("Installez d'abord FFmpeg.") } else { r };
                if r.clicked() {
                    self.apply_purpose(i);
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("2. Où l'enregistrer ?").strong().size(15.0));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.export.settings.path).desired_width(400.0));
            if ui.button("Choisir…").clicked() {
                let current = std::path::PathBuf::from(&self.export.settings.path);
                let dir = current.parent().map(|p| p.to_path_buf());
                let file = current.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let mut dlg = rfd::FileDialog::new();
                if let Some(d) = &dir {
                    dlg = dlg.set_directory(d);
                }
                let picked = if self.export.settings.codec == Codec::PngSequence {
                    dlg.set_title("Dossier où créer les images").pick_folder().map(|d| d.join(if file.is_empty() { "images".to_string() } else { file.clone() }))
                } else {
                    let ext = self.export.settings.codec.extension();
                    let (title, kind) = if self.export.settings.codec.audio_only() { ("Enregistrer le son", "Son") } else { ("Enregistrer la vidéo", "Vidéo") };
                    dlg.set_title(title).set_file_name(&file).add_filter(kind, &[ext]).save_file()
                };
                if let Some(p) = picked {
                    self.export.settings.path = p.to_string_lossy().into_owned();
                    self.fix_export_extension();
                }
            }
        });
        if self.export.settings.codec == Codec::PngSequence {
            ui.label(RichText::new("Un dossier de ce nom sera créé avec une image PNG par image du film.").small().color(WEAK));
        }
        if self.on(Feature::ExportAdvanced) {
            ui.add_space(6.0);
            let mut whole = self.export.whole;
            let mut codec = self.export.settings.codec;
            egui::CollapsingHeader::new(RichText::new("⚙ Réglages détaillés").strong()).default_open(true).show(ui, |ui| {
                let st = &mut self.export.settings;
                egui::Grid::new("adv").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                    ui.label("Format");
                    egui::ComboBox::from_id_salt("codec").selected_text(codec.label()).width(300.0).show_ui(ui, |ui| {
                        for k in Codec::ALL {
                            ui.add_enabled_ui(ff || k == Codec::PngSequence, |ui| {
                                ui.selectable_value(&mut codec, k, k.label());
                            });
                        }
                    });
                    ui.end_row();
                    if !codec.audio_only() {
                        ui.label("Résolution");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut st.width).range(16..=7680));
                            ui.label("×");
                            ui.add(egui::DragValue::new(&mut st.height).range(16..=4320));
                        });
                        ui.end_row();
                        ui.label("Images / s");
                        egui::ComboBox::from_id_salt("efps").selected_text(format!("{}", st.fps)).show_ui(ui, |ui| {
                            for v in [24.0, 25.0, 30.0, 50.0, 60.0] {
                                ui.selectable_value(&mut st.fps, v, format!("{v}"));
                            }
                        });
                        ui.end_row();
                        ui.label("Qualité (CRF)");
                        ui.add(egui::Slider::new(&mut st.crf, 0..=40).text("plus petit = meilleur"));
                        ui.end_row();
                    }
                    if codec != Codec::Wav && codec != Codec::PngSequence {
                        ui.label("Son");
                        egui::ComboBox::from_id_salt("abr").selected_text(format!("{} kb/s", st.audio_kbps)).show_ui(ui, |ui| {
                            for v in [96, 128, 192, 256, 320] {
                                ui.selectable_value(&mut st.audio_kbps, v, format!("{v} kb/s"));
                            }
                        });
                        ui.end_row();
                    }
                    ui.label("Plage");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut whole, true, "Tout");
                        ui.radio_value(&mut whole, false, "De");
                        let end = st.end;
                        ui.add_enabled(!whole, egui::DragValue::new(&mut st.start).range(0.0..=end).speed(0.1).suffix(" s"));
                        ui.label("à");
                        let start = st.start;
                        ui.add_enabled(!whole, egui::DragValue::new(&mut st.end).range(start..=36000.0).speed(0.1).suffix(" s"));
                    });
                    ui.end_row();
                });
            });
            self.export.whole = whole;
            if codec != self.export.settings.codec {
                self.export.settings.codec = codec;
                self.fix_export_extension();
            }
        }
        let st = &self.export.settings;
        ui.add_space(6.0);
        let summary = if st.codec.audio_only() {
            format!("Son seulement · {} kb/s · durée {} · {}", st.audio_kbps, fmt_time(self.p.duration()), st.codec.label())
        } else {
            format!("{} × {} · {} images/s · durée {} · {}", st.width, st.height, st.fps, fmt_time(self.p.duration()), st.codec.label())
        };
        ui.label(RichText::new(summary).small().color(WEAK));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.add(accent_button("⬆ Lancer l'export", 15.5).min_size(vec2(180.0, 36.0))).clicked() {
                self.start_export();
            }
            if ui.button("🖼 Enregistrer l'image affichée").on_hover_text("Une seule image PNG, à la position de la ligne rouge.").clicked() {
                self.save_still();
            }
            if ui.button("Fermer").clicked() {
                self.export.open = false;
            }
        });
    }

    fn tools_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
            ui.label(RichText::new("Votre niveau").strong().size(15.0));
            ui.horizontal(|ui| {
                for l in Level::ALL {
                    let on = self.s.level == l;
                    let b = egui::Button::new(RichText::new(format!("{}  {}", l.icon(), l.label())).size(15.0).strong()).selected(on).min_size(vec2(160.0, 34.0));
                    if ui.add(b).on_hover_text(l.describe()).clicked() {
                        self.s.set_level(l);
                        self.s.save();
                    }
                }
            });
            ui.label(RichText::new(self.s.level.describe()).color(WEAK));
            ui.separator();
            ui.label(RichText::new("Ou choisissez outil par outil :").strong());
            for l in Level::ALL {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("{} Prévu à partir du niveau {}", l.icon(), l.label())).color(WEAK).strong());
                for f in Feature::ALL.into_iter().filter(|f| f.level() == l) {
                    let mut on = self.s.enabled(f);
                    if ui.checkbox(&mut on, format!("{} {}", f.icon(), f.label())).on_hover_text(f.describe()).changed() {
                        self.s.set_enabled(f, on);
                        self.s.save();
                    }
                    ui.indent(("d", f as u32), |ui| {
                        ui.label(RichText::new(f.describe()).small().color(WEAK));
                    });
                }
            }
            ui.separator();
            if ui.button("↺ Revenir aux outils prévus pour mon niveau").clicked() {
                self.s.overrides.clear();
                self.s.save();
            }
            let mut compact = self.s.compact();
            if ui
                .checkbox(&mut compact, "Interface compacte : boutons en icônes, sans aides générales")
                .on_hover_text("Masque le guide, la ligne d'astuces, les sous-titres des pistes, « Bon à savoir » et les suggestions ; les boutons ne gardent que leur icône (le nom s'affiche au survol). Activée d'office au niveau Expert.")
                .changed()
            {
                self.s.compact_ui = Some(compact);
                self.s.save();
            }
            let mut guide = self.s.show_guide;
            if ui.checkbox(&mut guide, "Afficher le guide en 4 étapes").changed() {
                self.s.show_guide = guide;
                self.s.save();
            }
            let mut sugg = !self.s.suggestions_off;
            if ui.checkbox(&mut sugg, "Me proposer de nouveaux outils au fil de mon utilisation").changed() {
                self.s.suggestions_off = !sugg;
                self.s.save();
            }
            ui.label(RichText::new("Changer de niveau ne supprime rien : les réglages déjà faits restent appliqués.").small().color(WEAK));
        });
    }

    fn help_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::CollapsingHeader::new(RichText::new("🚀 Démarrer en une minute").strong()).default_open(true).show(ui, |ui| {
                for (n, t) in [
                    "Cliquez sur « 📂 Importer des fichiers » (ou glissez vos fichiers dans la fenêtre). Un fichier zip est ouvert pour vous : ses photos, vidéos et sons sont importés.",
                    "Cliquez sur « ➕ Ajouter » sous chaque fichier : il se place à la suite sur la frise.",
                    "Déplacez la ligne rouge, puis « ✂ Couper ici ». Supprimez les morceaux inutiles avec « 🗑 ».",
                    "Ajoutez un titre (« 🔤 Titre ») et un style (panneau de droite).",
                    "Cliquez sur « ⬆ Exporter la vidéo ».",
                ]
                .iter()
                .enumerate()
                {
                    ui.label(format!("{}. {t}", n + 1));
                }
            });
            egui::CollapsingHeader::new(RichText::new("⌨ Raccourcis clavier").strong()).default_open(true).show(ui, |ui| {
                egui::Grid::new("keys").striped(true).show(ui, |ui| {
                    for (k, d) in [
                        ("Espace", "Lecture / pause"),
                        ("S", "Couper à la ligne rouge"),
                        ("Suppr", "Supprimer le clip choisi"),
                        ("Ctrl+Z / Ctrl+Maj+Z", "Annuler / rétablir"),
                        ("Ctrl+S", "Enregistrer le projet"),
                        ("Ctrl + clic", "Choisir plusieurs clips (Ctrl+A : tous)"),
                        ("Ctrl+C / Ctrl+X / Ctrl+V", "Copier / couper / coller des clips (collés à la ligne rouge)"),
                        ("Ctrl+I", "Importer des fichiers"),
                        ("Ctrl+E", "Exporter la vidéo"),
                        ("Flèches gauche / droite", "Reculer / avancer d'1 s (Maj : 5 s)"),
                        ("Flèches haut / bas", "Point de coupe précédent / suivant"),
                        ("Début / Fin", "Aller au début / à la fin"),
                        ("+ / −, Ctrl+molette", "Zoom de la frise"),
                        ("M", "Marqueur (niveau Intermédiaire)"),
                        (", / .", "Image précédente / suivante (Expert)"),
                        ("I / O", "Début / fin d'extrait (aperçu Extrait)"),
                        ("F ou F11", "Aperçu en plein écran (Échap pour revenir)"),
                        ("Échap", "Désélectionner, fermer les fenêtres"),
                    ] {
                        ui.label(RichText::new(k).monospace());
                        ui.label(d);
                        ui.end_row();
                    }
                });
            });
            egui::CollapsingHeader::new(RichText::new("🌱 Les niveaux").strong()).show(ui, |ui| {
                for l in Level::ALL {
                    ui.label(format!("{} {} : {}", l.icon(), l.label(), l.describe()));
                }
                ui.label("Vous pouvez aussi activer un seul outil à la fois depuis le panneau de droite ou ⚙ Outils.");
            });
            egui::CollapsingHeader::new(RichText::new("🎞 Vidéo, son et FFmpeg").strong()).show(ui, |ui| {
                ui.label("Les photos, titres, fonds de couleur et mires s'affichent toujours.");
                ui.label("Pour voir les images des vidéos dans l'aperçu et exporter en MP4 avec le son, l'outil gratuit FFmpeg doit être installé sur l'ordinateur.");
                ui.label(if media::tools().is_some() { "✔ FFmpeg est détecté." } else { "✖ FFmpeg n'est pas détecté pour l'instant." });
                if media::tools().is_none() && !self.ffmpeg_installing() && ui.button("⬇ Installer FFmpeg automatiquement").clicked() {
                    self.ask_ffmpeg = true;
                }
                ui.label("L'aperçu est muet : le son est mixé lors de l'export.");
            });
            egui::CollapsingHeader::new(RichText::new("🔄 Mises à jour").strong()).show(ui, |ui| {
                use crate::updater::{InstallKind, UpdState};
                ui.label(format!("Vous utilisez Bobine {}.", crate::updater::VERSION));
                if crate::updater::install_kind() == InstallKind::None {
                    ui.label(RichText::new("Cette copie de Bobine a été construite à partir du code : elle ne se met pas à jour toute seule.").color(WEAK));
                } else {
                    let mut auto = self.s.auto_update;
                    if ui.checkbox(&mut auto, "Rechercher les nouvelles versions automatiquement (une fois par jour)").changed() {
                        self.s.auto_update = auto;
                        self.s.save();
                    }
                    ui.label(RichText::new("Une nouvelle version se télécharge en arrière-plan, puis s'installe quand vous fermez Bobine.").small().color(WEAK));
                    match self.upd_state() {
                        Some(UpdState::Checking) => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Recherche…");
                            });
                        }
                        Some(UpdState::Downloading { version, .. }) => {
                            ui.label(format!("⬇ Téléchargement de la version {version}…"));
                        }
                        Some(UpdState::Ready { version, .. }) => {
                            if ui.add(accent_button(&format!("🔄 Installer la version {version} et redémarrer"), 14.0)).clicked() {
                                self.update_and_restart();
                            }
                        }
                        other => {
                            if let Some(UpdState::UpToDate) = other {
                                ui.label(RichText::new("✔ Bobine est à jour.").color(GREEN));
                            }
                            if ui.button("🔍 Rechercher maintenant").clicked() {
                                self.check_update(true);
                            }
                        }
                    }
                }
            });
            egui::CollapsingHeader::new(RichText::new("📜 Crédits").strong()).show(ui, |ui| {
                ui.label("Polices Anton, Bebas Neue, Bangers et Lobster : licence SIL Open Font License 1.1. Police Permanent Marker : licence Apache 2.0.");
                ui.label("Émojis : Twemoji, © Twitter, Inc. et autres contributeurs, licence CC-BY 4.0.");
                ui.label("Sous-titres automatiques : whisper.cpp (licence MIT) et le modèle Whisper « small » d'OpenAI (licence MIT), téléchargés à la première utilisation.");
            });
        });
    }

    pub fn overlays(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop")));
            let r = ctx.content_rect();
            p.rect_filled(r, 0.0, Color32::from_black_alpha(170));
            p.rect_stroke(r.shrink(20.0), 16.0, Stroke::new(3.0, ACCENT), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, "Déposez vos fichiers (ou un zip, ou des sous-titres .srt) pour les importer", FontId::proportional(28.0), Color32::WHITE);
        }
        if !self.toasts.is_empty() {
            egui::Area::new(egui::Id::new("toasts")).anchor(Align2::CENTER_TOP, vec2(0.0, 100.0)).order(egui::Order::Foreground).interactable(false).show(ctx, |ui| {
                for t in &self.toasts {
                    let fill = match t.kind {
                        ToastKind::Info => Color32::from_rgb(40, 52, 74),
                        ToastKind::Success => Color32::from_rgb(28, 70, 48),
                        ToastKind::Warn => Color32::from_rgb(92, 58, 22),
                    };
                    egui::Frame::new().fill(fill).corner_radius(10).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.set_max_width(560.0);
                        ui.label(RichText::new(&t.text).color(Color32::WHITE));
                    });
                    ui.add_space(4.0);
                }
            });
        }
        if let Some(i) = self.suggestion {
            let sg = &SUGGESTIONS[i];
            let mut act = None;
            egui::Area::new(egui::Id::new("suggest")).anchor(Align2::RIGHT_TOP, vec2(-16.0, 110.0)).order(egui::Order::Foreground).show(ctx, |ui| {
                egui::Frame::new().fill(Color32::from_rgb(36, 44, 60)).stroke(Stroke::new(1.5, BLUE)).corner_radius(12).inner_margin(Margin::same(14)).show(ui, |ui| {
                    ui.set_width(320.0);
                    ui.label(RichText::new(sg.title).strong().size(16.0));
                    ui.label(sg.text);
                    for f in sg.features {
                        ui.label(RichText::new(format!("{} {}", f.icon(), f.label())).color(BLUE));
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.add(accent_button("Activer", 14.0)).clicked() {
                            act = Some(0);
                        }
                        if ui.button("Plus tard").clicked() {
                            act = Some(1);
                        }
                        if ui.button("Ne plus proposer").clicked() {
                            act = Some(2);
                        }
                    });
                });
            });
            match act {
                Some(0) => self.accept_suggestion(i),
                Some(1) => self.snooze_suggestion(i, false),
                Some(2) => self.snooze_suggestion(i, true),
                _ => {}
            }
        }
    }

    fn record_ui(&mut self, ui: &mut egui::Ui) {
        ui.set_width(400.0);
        let at = fmt_time(if self.rec.is_some() { self.rec_at } else { self.t });
        match &self.rec {
            None => {
                ui.label(format!("Le son du micro sera placé sur une piste Son, à la ligne rouge ({at})."));
                ui.add_space(4.0);
                ui.checkbox(&mut self.rec_play, "▶ Lire le montage pendant l'enregistrement")
                    .on_hover_text("Pratique pour commenter les images. Mettez un casque, sinon le micro enregistre aussi le son du montage.");
                ui.add_space(8.0);
                if ui.add(accent_button("⏺  Démarrer l'enregistrement", 16.0).min_size(vec2(380.0, 40.0))).clicked() {
                    self.start_recording();
                }
                if let Some(e) = &self.rec_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("⚠ {e}")).color(Color32::from_rgb(255, 170, 90)));
                }
            }
            Some(r) => {
                let secs = r.seconds();
                let stopping = r.stopping();
                ui.horizontal(|ui| {
                    let blink = (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
                    ui.label(RichText::new("⏺").size(22.0).color(if blink { Color32::from_rgb(235, 60, 60) } else { Color32::from_rgb(120, 40, 40) }));
                    ui.label(RichText::new(format!("{}", fmt_time(secs))).size(22.0).monospace().strong());
                    ui.label(RichText::new(if stopping { "finalisation…" } else { "enregistrement en cours" }).color(WEAK));
                });
                if r.has_meter {
                    let lvl = r.level().clamp(0.0, 1.0).sqrt();
                    let (rect, _) = ui.allocate_exact_size(vec2(380.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, BG2);
                    let color = if lvl > 0.92 { Color32::from_rgb(235, 70, 60) } else if lvl > 0.7 { Color32::from_rgb(240, 200, 70) } else { GREEN };
                    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(rect.width() * lvl, rect.height())), 4.0, color);
                    ui.label(RichText::new("Parlez : la barre doit bouger. Si elle devient rouge, éloignez-vous du micro.").small().color(WEAK));
                }
                ui.add_space(8.0);
                if ui.add_enabled(!stopping, egui::Button::new(RichText::new("⏹  Arrêter et placer sur la frise").size(16.0)).min_size(vec2(380.0, 40.0))).clicked() {
                    self.stop_recording();
                }
            }
        }
    }
}
