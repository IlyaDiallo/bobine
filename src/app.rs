//! The main window: state, editing actions, playback and the overall layout.

use crate::export::{self, Codec, ExportSettings, Job, JobStatus};
use crate::features::*;
use crate::media::{self, MediaStore};
use crate::model::*;
use crate::render::{self, TextRenderer};
use crate::LaunchOptions;
use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, TextureHandle, TextureOptions, Vec2};
use image::RgbaImage;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Timeline zoom, in pixels per second: from about 10 hours on one screen to a few frames.
pub const MIN_PPS: f32 = 0.02;
pub const MAX_PPS: f32 = 600.0;
pub const ACCENT: Color32 = Color32::from_rgb(255, 140, 64);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(150, 78, 30);
pub const BLUE: Color32 = Color32::from_rgb(86, 156, 255);
pub const GREEN: Color32 = Color32::from_rgb(90, 200, 130);
pub const BG0: Color32 = Color32::from_rgb(23, 25, 30);
pub const BG1: Color32 = Color32::from_rgb(31, 34, 41);
pub const BG2: Color32 = Color32::from_rgb(42, 46, 55);
pub const BG3: Color32 = Color32::from_rgb(56, 61, 73);
pub const TEXT: Color32 = Color32::from_rgb(230, 232, 236);
pub const WEAK: Color32 = Color32::from_rgb(150, 156, 168);

/// Results of work done in the background.
pub enum Bg {
    Picked(Vec<PathBuf>),
    OpenPicked(Option<PathBuf>),
    /// Files read, and messages about the zips opened on the way (text, is a warning).
    Probed(Vec<(PathBuf, Result<Media, String>, Option<RgbaImage>)>, Vec<(String, bool)>),
    Thumb(u64, Option<RgbaImage>),
    Wave(u64, Option<Vec<u8>>),
    ThumbPicked(Option<PathBuf>, bool),
    ThumbSaveTo(Option<PathBuf>),
    /// Files copied into the project's folder: (old path, new path), and the failures.
    Gathered(Vec<(String, String)>, Vec<String>),
    /// Files copied into the library (how many) and the failures.
    LibraryAdded(usize, Vec<String>),
    /// The library folder chosen in the dialog.
    LibraryDir(Option<PathBuf>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Clip,
    History,
    Jobs,
    Scopes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PlayerMode {
    Project,
    Source,
}

#[derive(Clone, Copy)]
pub enum DragKind {
    Move { clip: u64, grab_dt: f64 },
    TrimLeft { clip: u64 },
    TrimRight { clip: u64 },
    Scrub,
    Scrollbar { grab: f32 },
}

pub struct Drag {
    pub kind: DragKind,
    pub orig: Option<Clip>,
    pub changed: bool,
    /// The black hole next to a trimmed clip, as it was: lengthening the clip eats into it.
    pub filler: Option<Clip>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Info,
    Success,
    Warn,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub until: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Pending {
    New,
    Open,
    Quit,
}

pub struct ExportUi {
    pub open: bool,
    pub purpose: usize,
    pub settings: ExportSettings,
    pub whole: bool,
}

pub struct App {
    pub p: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub rev: u64,
    pub s: Settings,
    pub undo: Vec<(String, Project)>,
    pub redo: Vec<(String, Project)>,
    last_cp: (String, f64),

    pub t: f64,
    pub playing: bool,
    pub loop_play: bool,
    last_time: Option<f64>,

    pub mode: PlayerMode,
    pub src_media: Option<u64>,
    pub src_t: f64,
    pub src_in: f64,
    pub src_out: Option<f64>,

    pub sel: Option<u64>,
    /// Other selected clips (besides `sel`, the one shown in the settings panel).
    pub sel_more: Vec<u64>,
    /// Width of the right panel at the last frame (to keep room for the player).
    pub right_w: f32,
    pub thumb_open: bool,
    pub thumb_sel: Option<u64>,
    pub thumb_drag: Option<crate::ui_thumb::ThumbDrag>,
    pub thumb_tex: Option<(crate::thumb::ThumbDoc, u64, TextureHandle)>,
    pub thumb_frame: Option<(f64, u32, u64, Arc<RgbaImage>)>,
    pub thumb_images: crate::thumb::ImageCache,
    pub thumb_guides: Vec<(bool, f32)>,
    pub thumb_out_h: u32,
    /// Colour emoji pictures for the pickers, and which picker is open.
    pub emoji_tex: HashMap<char, TextureHandle>,
    pub emoji_open: Option<&'static str>,
    pub pps: f32,
    pub scroll: f64,
    pub drag: Option<Drag>,
    pub snap_line: Option<f64>,
    pub ctx_clip: Option<u64>,
    pub ctx_track: Option<usize>,

    pub store: MediaStore,
    pub thumbs: HashMap<u64, TextureHandle>,
    /// Pictures of the video clips on the timeline, each at its own moment.
    pub film: crate::filmstrip::Filmstrip,
    /// The application's icon, shown at the top left instead of its name.
    pub logo: Option<TextureHandle>,
    /// Sound peaks of each media (see media::waveform), drawn in the clips of sound tracks.
    pub waves: HashMap<u64, Arc<Vec<u8>>>,
    pub wave_tried: HashSet<u64>,
    thumb_tried: HashSet<u64>,
    preview: Option<TextureHandle>,
    last_key: Option<crate::preview::FrameKey>,
    pub last_frame: Option<Arc<RgbaImage>>,
    /// Makes the preview pictures in the background (none in screenshot mode and tests: drawn directly).
    pub(crate) pv: Option<crate::preview::Worker>,
    pv_project: Option<(u64, Arc<Project>)>,
    /// Changes when the video readers must restart.
    media_gen: u64,

    pub right_tab: RightTab,
    pub export: ExportUi,
    pub jobs: Vec<Job>,
    pub show_tools: bool,
    /// « Mes fichiers » shows the library (files shared by all projects) instead of the project's.
    pub show_library: bool,
    pub library: Vec<crate::library::Entry>,
    pub library_scan: f64,
    pub show_help: bool,
    pub pending: Option<Pending>,
    allow_close: bool,
    pub toasts: Vec<Toast>,
    pub suggestion: Option<usize>,
    snoozed: Vec<&'static str>,
    pub welcome_format: Format,
    pub safe_guides: bool,
    pub focus_title: bool,
    pub now: f64,
    color_cycle: usize,

    pub pending_open_path: Option<PathBuf>,
    pub ff_install: Option<Arc<std::sync::Mutex<crate::ffmpeg_install::InstallState>>>,
    /// Automatic update: its progress, whether to install it now (and restart), what was said.
    pub upd: Option<Arc<std::sync::Mutex<crate::updater::UpdState>>>,
    pub update_now: bool,
    /// Choosing the zoom's target point with a click in the player.
    pub zoom_pick: bool,
    /// « Couper les blancs »: settings, and the clip whose quiet parts are shown in red.
    pub silence: crate::silence::SilenceSettings,
    pub silence_preview: Option<u64>,
    /// Copying files into the project's folder: files done, out of how many.
    pub gather_job: Option<(Arc<std::sync::atomic::AtomicUsize>, usize)>,
    pub gather_after_save: bool,
    /// « Mes fichiers »: all (0), only inside the project's folder (1), only outside (2).
    pub loc_filter: u8,
    /// Longest side of the player's picture on screen, in real pixels (last frame).
    pub player_px: f32,
    /// The preview fills the whole screen; when the mouse last moved there.
    pub fullscreen: bool,
    pub fs_moved: f64,
    /// When the window or the panels last changed (saved a moment later).
    pub layout_changed: Option<f64>,
    /// Inside / outside answers, by project and file (asking the disk every frame is slow).
    pub outside_cache: std::cell::RefCell<HashMap<(PathBuf, String), bool>>,
    /// Scroll the clip settings to this section on the next frame (« blancs », « sous-titres »).
    pub section_focus: Option<&'static str>,
    /// « Sous-titres automatiques »: the clip being listened to, and how far it is.
    pub transcribe: Option<(u64, Arc<std::sync::Mutex<crate::transcribe::State>>)>,
    pub transcribe_lang: usize,
    /// Which zoom of the selected clip the player click sets the point of.
    pub zoom_edit: usize,
    /// Scroll the clip settings to the zoom section on the next frame.
    pub zoom_focus: bool,
    /// Time under the mouse at the last right click in the timeline.
    pub ctx_time: f64,
    /// The selected title as it was when chosen: once it changes, its settings become the defaults.
    title_watch: Option<(u64, TitleDefaults)>,
    title_defaults_unsaved: bool,
    pub upd_manual: bool,
    upd_said: bool,
    pub ask_ffmpeg: bool,
    pub recovery: Option<Project>,
    bg_tx: std::sync::mpsc::Sender<Bg>,
    bg_rx: std::sync::mpsc::Receiver<Bg>,
    pub busy: Vec<String>,
    pub file_dates: HashMap<u64, u64>,
    #[cfg(test)]
    pub test_rects: Vec<(String, egui::Rect)>,
    audio: Option<(crate::audio::Playback, f64, (u64, bool, Option<u64>))>,
    last_play_t: f64,
    pub listen: Option<(u64, crate::audio::Playback, f64)>,
    pub rec: Option<crate::audio::Recording>,
    pub show_rec: bool,
    pub rec_play: bool,
    pub rec_at: f64,
    pub rec_error: Option<String>,
    pub place_after_import: Vec<(String, f64)>,
    pub clipboard: Vec<Clip>,
    warned_no_sound: bool,
    last_autosave: f64,
    autosaved_rev: u64,
    pub ctx_clone: Option<egui::Context>,

    pub screenshot: Option<PathBuf>,
    frames: u32,
    shot_done: Arc<AtomicBool>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: LaunchOptions) -> Self {
        Self::with_context(&cc.egui_ctx, opts)
    }

    pub fn with_context(egui_ctx: &egui::Context, opts: LaunchOptions) -> Self {
        setup_style(egui_ctx);
        let (bg_tx, bg_rx) = std::sync::mpsc::channel();
        let mut s = Settings::load();
        if let Some(l) = opts.level {
            s.set_level(l);
        }
        let text = TextRenderer::new();
        let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into());
        let videos = ["Vidéos", "Videos"].iter().map(|d| PathBuf::from(&home).join(d)).find(|p| p.is_dir()).unwrap_or_else(|| PathBuf::from(&home));
        let mut app = App {
            p: Project::new(Format::Landscape),
            path: None,
            dirty: false,
            rev: 0,
            s,
            undo: Vec::new(),
            redo: Vec::new(),
            last_cp: (String::new(), -10.0),
            t: 0.0,
            playing: false,
            loop_play: false,
            last_time: None,
            mode: PlayerMode::Project,
            src_media: None,
            src_t: 0.0,
            src_in: 0.0,
            src_out: None,
            sel: None,
            sel_more: Vec::new(),
            right_w: 340.0,
            thumb_open: false,
            thumb_sel: None,
            thumb_drag: None,
            thumb_tex: None,
            thumb_frame: None,
            thumb_images: Default::default(),
            thumb_guides: Vec::new(),
            thumb_out_h: 720,
            emoji_tex: HashMap::new(),
            emoji_open: None,
            pps: 60.0,
            scroll: 0.0,
            drag: None,
            snap_line: None,
            ctx_clip: None,
            ctx_track: None,
            store: MediaStore::new(text.clone()),
            thumbs: HashMap::new(),
            film: Default::default(),
            logo: None,
            waves: HashMap::new(),
            wave_tried: HashSet::new(),
            thumb_tried: HashSet::new(),
            preview: None,
            last_key: None,
            last_frame: None,
            pv: if cfg!(test) || opts.screenshot.is_some() { None } else { Some(crate::preview::Worker::start(text.clone(), Some(egui_ctx.clone()))) },
            pv_project: None,
            media_gen: 0,
            right_tab: RightTab::Clip,
            export: ExportUi {
                open: false,
                purpose: 0,
                settings: ExportSettings {
                    path: videos.join("ma-video.mp4").to_string_lossy().into_owned(),
                    width: 1920,
                    height: 1080,
                    fps: 25.0,
                    codec: if media::tools().is_some() { Codec::H264 } else { Codec::PngSequence },
                    crf: 20,
                    audio_kbps: 192,
                    start: 0.0,
                    end: 0.0,
                },
                whole: true,
            },
            jobs: Vec::new(),
            show_tools: false,
            show_library: false,
            library: Vec::new(),
            library_scan: -10.0,
            show_help: false,
            pending: None,
            allow_close: false,
            toasts: Vec::new(),
            suggestion: None,
            snoozed: Vec::new(),
            welcome_format: Format::Landscape,
            safe_guides: false,
            focus_title: false,
            now: 0.0,
            color_cycle: 0,
            pending_open_path: None,
            ff_install: None,
            upd: None,
            update_now: false,
            zoom_pick: false,
            silence: Default::default(),
            silence_preview: None,
            gather_job: None,
            gather_after_save: false,
            loc_filter: 0,
            player_px: 960.0,
            fullscreen: false,
            fs_moved: 0.0,
            layout_changed: None,
            outside_cache: Default::default(),
            section_focus: None,
            transcribe: None,
            transcribe_lang: 0,
            zoom_edit: 0,
            zoom_focus: false,
            ctx_time: 0.0,
            title_watch: None,
            title_defaults_unsaved: false,
            upd_manual: false,
            upd_said: false,
            ask_ffmpeg: false,
            recovery: None,
            bg_tx,
            bg_rx,
            busy: Vec::new(),
            file_dates: HashMap::new(),
            #[cfg(test)]
            test_rects: Vec::new(),
            audio: None,
            last_play_t: -1.0,
            listen: None,
            rec: None,
            show_rec: false,
            rec_play: false,
            rec_at: 0.0,
            rec_error: None,
            place_after_import: Vec::new(),
            clipboard: Vec::new(),
            warned_no_sound: false,
            last_autosave: 0.0,
            autosaved_rev: 0,
            ctx_clone: Some(egui_ctx.clone()),
            screenshot: opts.screenshot.clone(),
            frames: 0,
            shot_done: Arc::new(AtomicBool::new(false)),
        };
        if opts.screenshot.is_none() && !opts.demo {
            app.recovery = std::fs::read_to_string(crate::safety::recovery_file())
                .ok()
                .and_then(|s| serde_json::from_str::<Project>(&s).ok())
                .filter(|p| !p.clips.is_empty() || !p.media.is_empty());
        }
        // FFmpeg (needed for videos and sound) installs itself the first time, without a question.
        let auto_ffmpeg = !cfg!(test) && opts.screenshot.is_none() && std::env::var_os("BOBINE_NO_AUTO_FFMPEG").is_none();
        if auto_ffmpeg && media::tools().is_none() && crate::ffmpeg_install::sources().is_ok() {
            app.start_ffmpeg_install();
        }
        // New version: looked for once a day.
        if auto_ffmpeg && std::env::var_os("BOBINE_NO_UPDATE").is_none() {
            crate::updater::clean_up();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            if app.s.auto_update && now.saturating_sub(app.s.last_update_check) > 20 * 3600 && crate::updater::install_kind() != crate::updater::InstallKind::None {
                app.s.last_update_check = now;
                app.s.save();
                app.check_update(false);
            }
        }
        let reopen = app.s.reopen_last && app.recovery.is_none() && opts.screenshot.is_none() && !opts.demo && !cfg!(test);
        let last = app.recent_projects().into_iter().next();
        if let Some(path) = opts.open {
            app.open_path(path);
            // Pictures for checks can show the silences of the first clip.
            if opts.screenshot.is_some() && std::env::var_os("BOBINE_SHOT_SILENCE").is_some() {
                if let Some(id) = app.p.main_order().first().copied() {
                    app.analyse_silences(id);
                }
            }
        } else if let (true, Some(last)) = (reopen, last) {
            app.open_path(last.into());
        } else if opts.demo {
            app.build_demo();
            if opts.screenshot.is_some() && std::env::var_os("BOBINE_SHOT_FULLSCREEN").is_some() {
                app.fullscreen = true;
            }
            // Pictures for checks can show a progressive zoom on the first clip.
            if opts.screenshot.is_some() && std::env::var_os("BOBINE_SHOT_ZOOM").is_some() {
                if let Some(id) = app.p.main_order().first().copied() {
                    let t = app.p.clip(id).map(|c| c.start + 1.0).unwrap_or(0.0);
                    app.add_zoom_at(id, t);
                    app.toasts.clear();
                }
            }
        }
        app
    }

    // ---------- feature helpers ----------

    pub fn on(&self, f: Feature) -> bool {
        self.s.enabled(f)
    }

    pub fn enable(&mut self, f: Feature) {
        self.s.set_enabled(f, true);
        self.s.save();
        self.toast(format!("✅ Outil activé : {}", f.label()), ToastKind::Success);
    }

    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        let until = self.now + if kind == ToastKind::Warn { 7.0 } else { 4.0 };
        self.toasts.push(Toast { text: text.into(), kind, until });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn milestone(&mut self, f: impl FnOnce(&mut Milestones)) {
        f(&mut self.s.milestones);
        self.s.save();
    }

    // ---------- undo / redo ----------

    /// Save the current state before a change, so it can be undone.
    pub fn checkpoint(&mut self, label: &str) {
        let coalesce = self.last_cp.0 == label && (self.now - self.last_cp.1) < 1.0;
        if !coalesce {
            self.undo.push((label.to_string(), self.p.clone()));
            if self.undo.len() > 300 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.last_cp = (label.to_string(), self.now);
        self.dirty = true;
        self.rev += 1;
    }

    pub fn changed(&mut self) {
        self.rev += 1;
        self.dirty = true;
    }

    pub fn do_undo(&mut self) {
        if let Some((label, prev)) = self.undo.pop() {
            let cur = std::mem::replace(&mut self.p, prev);
            self.redo.push((label.clone(), cur));
            self.after_history_jump();
            self.toast(format!("⟲ Annulé : {label}"), ToastKind::Info);
        }
    }

    pub fn do_redo(&mut self) {
        if let Some((label, next)) = self.redo.pop() {
            let cur = std::mem::replace(&mut self.p, next);
            self.undo.push((label.clone(), cur));
            self.after_history_jump();
            self.toast(format!("⟳ Rétabli : {label}"), ToastKind::Info);
        }
    }

    fn after_history_jump(&mut self) {
        self.last_cp = (String::new(), -10.0);
        self.rev += 1;
        self.dirty = true;
        if let Some(id) = self.sel {
            if self.p.clip(id).is_none() {
                self.sel = None;
            }
        }
    }

    pub fn commit_clip(&mut self, c: Clip, label: &str) {
        self.checkpoint(label);
        let repack = self.p.clip(c.id).map(|o| o.duration() != c.duration() || o.transition_len != c.transition_len).unwrap_or(false);
        if let Some(x) = self.p.clip_mut(c.id) {
            *x = c;
        }
        if repack {
            self.p.pack();
        }
    }

    // ---------- media ----------

    pub fn import_dialog(&mut self) {
        let mut exts: Vec<&str> = vec!["png", "jpg", "jpeg", "gif", "bmp", "webp", "mp4", "mov", "m4v", "mkv", "webm", "avi", "mts", "mpg", "mp3", "wav", "ogg", "flac", "m4a", "aac", "opus", "rawr", "zip", "srt"];
        let upper: Vec<String> = exts.iter().map(|e| e.to_uppercase()).collect();
        let upper_refs: Vec<&str> = upper.iter().map(|s| s.as_str()).collect();
        exts.extend(upper_refs);
        if self.busy.iter().any(|b| b == "dialog") {
            return;
        }
        let exts: Vec<String> = exts.iter().map(|s| s.to_string()).collect();
        self.busy.push("dialog".into());
        self.background(move || {
            let files = rfd::FileDialog::new()
                .set_title("Choisissez vos vidéos, photos et sons")
                .add_filter("Vidéos, photos, sons, zip et sous-titres (.srt)", &exts)
                .add_filter("Tous les fichiers", &["*"])
                .pick_files();
            Bg::Picked(files.unwrap_or_default())
        });
    }

    /// Run slow work (file windows, reading files, thumbnails) away from the window, so it never freezes.
    pub fn background(&self, job: impl FnOnce() -> Bg + Send + 'static) {
        let tx = self.bg_tx.clone();
        let ctx = self.ctx_clone.clone();
        std::thread::spawn(move || {
            let r = job();
            let _ = tx.send(r);
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                Bg::Picked(files) => {
                    self.busy.retain(|b| b != "dialog");
                    if !files.is_empty() {
                        self.import_paths(files);
                    }
                }
                Bg::OpenPicked(path) => {
                    self.busy.retain(|b| b != "dialog");
                    if let Some(p) = path {
                        self.open_path(p);
                    }
                }
                Bg::Probed(results, notes) => {
                    self.busy.retain(|b| b != "import");
                    for (text, warn) in notes {
                        self.toast(text, if warn { ToastKind::Warn } else { ToastKind::Success });
                    }
                    let before: HashSet<u64> = self.p.media.iter().map(|m| m.id).collect();
                    self.finish_import(results);
                    let added: Vec<u64> = self.p.media.iter().filter(|m| !before.contains(&m.id) && m.path.is_some()).map(|m| m.id).collect();
                    if self.s.copy_imports && !added.is_empty() {
                        if self.path.is_some() {
                            self.gather_files(Some(added));
                        } else if !self.gather_after_save {
                            self.gather_after_save = true;
                            self.toast("📥 Les fichiers seront copiés dans le dossier du projet quand vous l'enregistrerez.", ToastKind::Info);
                        }
                    }
                }
                Bg::LibraryAdded(n, errors) => {
                    self.busy.retain(|b| b != "library");
                    self.library_scan = -10.0;
                    if n > 0 {
                        self.toast(format!("📚 {n} fichier(s) mis dans la bibliothèque : ils sont disponibles dans tous vos projets."), ToastKind::Success);
                    }
                    if let Some(e) = errors.first() {
                        self.toast(format!("⚠ {e}"), ToastKind::Warn);
                    }
                }
                Bg::LibraryDir(dir) => {
                    self.busy.retain(|b| b != "dialog");
                    if let Some(d) = dir {
                        self.s.library_dir = Some(d.to_string_lossy().into_owned());
                        self.s.save();
                        self.library_scan = -10.0;
                    }
                }
                Bg::Gathered(moved, errors) => {
                    self.gather_job = None;
                    self.busy.retain(|b| b != "gather");
                    self.apply_gathered(moved, errors);
                }
                Bg::ThumbPicked(file, background) => {
                    self.busy.retain(|b| b != "dialog");
                    self.thumb_picked(file, background);
                }
                Bg::ThumbSaveTo(path) => {
                    self.busy.retain(|b| b != "dialog");
                    self.thumb_save_to(path);
                }
                Bg::Wave(id, peaks) => {
                    self.busy.retain(|b| b != &format!("wave{id}"));
                    if let Some(p) = peaks {
                        self.waves.insert(id, Arc::new(p));
                    }
                }
                Bg::Thumb(id, img) => {
                    self.busy.retain(|b| b != &format!("thumb{id}"));
                    if let Some(img) = img {
                        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                        let tex = ctx.load_texture(format!("thumb{id}"), ci, TextureOptions::LINEAR);
                        self.thumbs.insert(id, tex);
                    }
                }
            }
        }
        if !self.busy.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    pub fn import_paths(&mut self, paths: Vec<PathBuf>) {
        let mut files = Vec::new();
        for path in paths {
            if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("srt")).unwrap_or(false) {
                self.import_srt(&path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("bobine") || e.eq_ignore_ascii_case("mlt")).unwrap_or(false) {
                self.pending_open_path = Some(path);
                self.request(Pending::Open);
                continue;
            }
            files.push(path);
        }
        if files.is_empty() {
            return;
        }
        self.busy.push("import".into());
        self.background(move || {
            // Zips: take out the pictures, videos and sounds, then import those.
            let mut notes = Vec::new();
            let mut list = Vec::new();
            for p in files {
                if !crate::unzip::is_zip(&p) {
                    list.push(p);
                    continue;
                }
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                match crate::unzip::extract(&p) {
                    Ok(u) if u.files.is_empty() => notes.push((format!("⚠ « {name} » ne contient ni photo, ni vidéo, ni son."), true)),
                    Ok(u) => {
                        let n = u.files.len();
                        let folder = u.folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let mut text = format!("📦 « {name} » : {n} fichier{} sorti{} du zip, rangé{} dans le dossier « {folder} ».", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" });
                        if u.skipped > 0 {
                            text.push_str(&format!(" {} autre{} fichier{} ignoré{} (ni photo, ni vidéo, ni son).", u.skipped, if u.skipped > 1 { "s" } else { "" }, if u.skipped > 1 { "s" } else { "" }, if u.skipped > 1 { "s" } else { "" }));
                        }
                        notes.push((text, false));
                        list.extend(u.files);
                    }
                    Err(e) => notes.push((format!("⚠ « {name} » n'a pas pu être ouvert : {e}."), true)),
                }
            }
            let files = list;
            let results = files.into_iter().map(|p| {
                let r = media::probe(&p);
                let img = match &r {
                    Ok(m) if m.kind == MediaKind::Image => media::load_image(&p.to_string_lossy()),
                    _ => None,
                };
                (p, r, img)
            }).collect();
            Bg::Probed(results, notes)
        });
    }

    fn finish_import(&mut self, results: Vec<(PathBuf, Result<Media, String>, Option<RgbaImage>)>) {
        let mut ok = 0;
        let mut first = None;
        for (path, result, img) in results {
            match result {
                Ok(m) => {
                    if ok == 0 {
                        self.checkpoint("Importer des fichiers");
                    }
                    // A new file hidden by the type filter would look lost: show everything.
                    if !self.s.bin_filter.keeps(m.kind) {
                        self.s.bin_filter = BinFilter::All;
                    }
                    let id = self.p.add_media(m);
                    first.get_or_insert(id);
                    let key = path.to_string_lossy().into_owned();
                    if let Some(k) = self.place_after_import.iter().position(|(p, _)| *p == key) {
                        let (_, at) = self.place_after_import.remove(k);
                        self.place_recording(id, at);
                    }
                    if let Some(img) = img {
                        self.store.images.insert(id, Arc::new(img));
                    }
                    if let Some(m) = self.p.media(id).cloned() {
                        if !m.duration_known && m.kind != MediaKind::Image {
                            self.toast(
                                format!("⚠ Durée de « {} » estimée à {} s : ajustez-la sur la frise si besoin (FFmpeg absent).", render::shorten(&m.name, 30), m.duration as u32),
                                ToastKind::Warn,
                            );
                        }
                    }
                    ok += 1;
                }
                Err(e) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.toast(format!("⚠ « {name} » n'a pas pu être importé : {e}"), ToastKind::Warn);
                }
            }
        }
        if ok > 0 {
            self.milestone(|m| m.imported += 1);
            self.toast(
                format!("📥 {ok} fichier{} ajouté{} à « Mes fichiers ». Cliquez sur ➕ pour le placer sur la frise.", if ok > 1 { "s" } else { "" }, if ok > 1 { "s" } else { "" }),
                ToastKind::Success,
            );
        }
    }

    pub fn thumb(&mut self, ctx: &egui::Context, id: u64) -> Option<TextureHandle> {
        if let Some(t) = self.thumbs.get(&id) {
            return Some(t.clone());
        }
        if self.thumb_tried.contains(&id) {
            return None;
        }
        self.thumb_tried.insert(id);
        let m = self.p.media(id)?.clone();
        if matches!(m.kind, MediaKind::Video | MediaKind::Image | MediaKind::Animation) {
            // Reading a video or a large photo can take a while: do it in the background.
            if self.busy.iter().filter(|b| b.starts_with("thumb")).count() >= 2 {
                self.thumb_tried.remove(&id);
                return None;
            }
            let text = self.store.text.clone();
            self.busy.push(format!("thumb{id}"));
            self.background(move || Bg::Thumb(id, media::thumbnail_of(&m, &text)));
            return None;
        }
        let img = self.store.thumbnail(&m)?;
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        let tex = ctx.load_texture(format!("thumb{id}"), ci, TextureOptions::LINEAR);
        self.thumbs.insert(id, tex.clone());
        Some(tex)
    }

    /// Read a media's waveform in the background (two at a time).
    pub fn request_wave(&mut self, id: u64) {
        if self.waves.contains_key(&id) || self.wave_tried.contains(&id) || media::tools().is_none() {
            return;
        }
        if self.busy.iter().filter(|b| b.starts_with("wave")).count() >= 2 {
            return;
        }
        let Some(path) = self.p.media(id).and_then(|m| m.path.clone()) else {
            self.wave_tried.insert(id);
            return;
        };
        self.wave_tried.insert(id);
        self.busy.push(format!("wave{id}"));
        self.background(move || Bg::Wave(id, media::waveform(&path)));
    }

    /// Every 20 s, keep a recovery copy of unsaved work; drop background video readers while minimized.
    fn autosave(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() {
            return;
        }
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if minimized {
            self.playing = false;
            self.store.reset_video_cache();
            self.media_gen += 1;
        }
        if self.dirty && self.rev != self.autosaved_rev && self.now - self.last_autosave > 20.0 {
            if let Ok(json) = serde_json::to_string(&self.p) {
                crate::safety::write_recovery(&json);
            }
            self.autosaved_rev = self.rev;
            self.last_autosave = self.now;
        } else if !self.dirty && self.autosaved_rev != 0 {
            crate::safety::clear_recovery();
            self.autosaved_rev = 0;
        }
    }

    pub fn restore_recovery(&mut self) {
        if let Some(p) = self.recovery.take() {
            self.reset_project(p);
            for m in self.p.media.clone() {
                self.store.ensure_loaded(&m);
            }
            self.path = None;
            self.dirty = true;
            self.toast("🛟 Travail récupéré. Pensez à l'enregistrer.", ToastKind::Success);
        }
    }

    /// Start, restart or stop the preview sound to match the player.
    fn sync_audio(&mut self) {
        if !self.playing || self.screenshot.is_some() {
            self.audio = None;
            self.last_play_t = -1.0;
            return;
        }
        self.listen = None;
        let key = (self.rev, self.mode == PlayerMode::Source, self.src_media);
        let t = self.cur_time();
        let jumped = self.last_play_t >= 0.0 && (t - self.last_play_t).abs() > 0.05;
        let need = match &self.audio {
            None => self.last_play_t < 0.0 || jumped,
            // With many clips, the sound is played in stretches: start the next one in time.
            Some((pb, _, k)) => *k != key || jumped || (pb.until < self.p.duration() - 0.01 && t >= pb.until - 0.005),
        };
        if !need {
            return;
        }
        self.last_play_t = t;
        if media::tools().is_none() {
            self.audio = None;
            let has_sound = self.p.clips.iter().any(|c| self.p.media(c.media).map(|m| m.has_audio).unwrap_or(false));
            if has_sound && !self.warned_no_sound {
                self.warned_no_sound = true;
                self.toast("🔇 Pour entendre le son pendant la lecture, installez FFmpeg (bouton en bas à droite).", ToastKind::Info);
            }
            return;
        }
        let pb = if self.mode == PlayerMode::Source {
            let m = self.src_media.and_then(|id| self.p.media(id)).cloned();
            match m {
                Some(m) if m.has_audio => m.path.as_deref().and_then(|path| crate::audio::play_file(path, t, self.src_out.filter(|o| *o > t))),
                _ => None,
            }
        } else {
            crate::audio::play_project(&self.p, t, self.p.duration())
        };
        self.audio = pb.map(|pb| (pb, t, key));
    }

    /// Listen to a file from "Mes fichiers" without placing it.
    pub fn toggle_listen(&mut self, id: u64) {
        if self.listen.as_ref().map(|l| l.0 == id).unwrap_or(false) {
            self.listen = None;
            return;
        }
        self.listen = None;
        let Some(m) = self.p.media(id).cloned() else { return };
        let Some(path) = m.path.clone() else { return };
        if media::tools().is_none() {
            self.ask_ffmpeg = true;
            self.toast("🔇 Pour écouter les fichiers, installez d'abord FFmpeg.", ToastKind::Info);
            return;
        }
        self.playing = false;
        self.audio = None;
        match crate::audio::play_file(&path, 0.0, None) {
            Some(pb) => self.listen = Some((id, pb, m.duration)),
            None => self.toast("⚠ Impossible de lire le son de ce fichier.", ToastKind::Warn),
        }
    }

    pub fn start_ffmpeg_install(&mut self) {
        self.ask_ffmpeg = false;
        if self.ffmpeg_installing() {
            return;
        }
        let ctx = self.ctx_clone.clone();
        self.ff_install = Some(crate::ffmpeg_install::start(move || {
            if let Some(c) = &ctx {
                c.request_repaint();
            }
        }));
        self.toast("⬇ Installation de FFmpeg (pour les vidéos et le son) : vous pouvez déjà travailler.", ToastKind::Info);
    }

    /// Look for a new version (and download it). `manual`: say the result even when up to date.
    pub fn check_update(&mut self, manual: bool) {
        use crate::updater::UpdState;
        if matches!(self.upd_state(), Some(UpdState::Checking | UpdState::Downloading { .. } | UpdState::Ready { .. })) {
            return;
        }
        self.upd_manual = manual;
        self.upd_said = false;
        let ctx = self.ctx_clone.clone();
        self.upd = Some(crate::updater::start(move || {
            if let Some(c) = &ctx {
                c.request_repaint();
            }
        }));
    }

    pub fn upd_state(&self) -> Option<crate::updater::UpdState> {
        self.upd.as_ref().map(|s| s.lock().unwrap().clone())
    }

    /// Install the downloaded update now: close (after asking to save) and restart.
    pub fn update_and_restart(&mut self) {
        self.update_now = true;
        if self.dirty && !self.p.clips.is_empty() {
            self.pending = Some(Pending::Quit);
        } else {
            self.allow_close = true;
        }
    }

    /// Remember the settings of a title as soon as it is changed (saved once the mouse is released).
    fn watch_title_defaults(&mut self, ctx: &egui::Context) {
        let now = self.sel.and_then(|id| self.p.clip(id)).and_then(|c| TitleDefaults::of(c).map(|d| (c.id, d)));
        match (&self.title_watch, now) {
            (Some((id, before)), Some((nid, d))) if *id == nid => {
                if *before != d {
                    self.s.title_defaults = Some(d.clone());
                    self.title_watch = Some((nid, d));
                    self.title_defaults_unsaved = true;
                }
            }
            (_, now) => self.title_watch = now,
        }
        if self.title_defaults_unsaved && !ctx.input(|i| i.pointer.any_down()) {
            self.title_defaults_unsaved = false;
            self.s.save();
        }
    }

    fn poll_update(&mut self) {
        use crate::updater::{InstallKind, UpdState};
        let Some(st) = self.upd_state() else { return };
        if self.upd_said {
            return;
        }
        match st {
            UpdState::Ready { version, .. } => {
                self.upd_said = true;
                let how = if crate::updater::install_kind() == InstallKind::LinuxPackage {
                    "cliquez sur « 🔄 Mettre à jour » en bas à droite (le mot de passe de l'ordinateur sera demandé)."
                } else {
                    "elle s'installera quand vous fermerez Bobine, ou tout de suite avec « 🔄 Mettre à jour » en bas à droite."
                };
                self.toast(format!("🎁 La version {version} de Bobine est prête : {how}"), ToastKind::Success);
            }
            UpdState::UpToDate => {
                self.upd_said = true;
                if self.upd_manual {
                    self.toast(format!("✅ Bobine est à jour (version {}).", crate::updater::VERSION), ToastKind::Success);
                }
            }
            UpdState::Failed(e) => {
                self.upd_said = true;
                if self.upd_manual {
                    self.toast(format!("⚠ Recherche de mise à jour impossible : {e}"), ToastKind::Warn);
                }
            }
            _ => {}
        }
    }

    pub fn ffmpeg_installing(&self) -> bool {
        use crate::ffmpeg_install::InstallState::*;
        self.ff_install.as_ref().map(|s| matches!(*s.lock().unwrap(), Downloading { .. } | Extracting)).unwrap_or(false)
    }

    pub fn ffmpeg_progress_text(&self) -> Option<(String, Option<f32>)> {
        use crate::ffmpeg_install::InstallState::*;
        let st = self.ff_install.as_ref()?.lock().unwrap().clone();
        match st {
            Downloading { done, total } => {
                let mb = |b: u64| b as f32 / 1_048_576.0;
                Some(match total {
                    Some(t) if t > 0 => (format!("FFmpeg : {:.0} / {:.0} Mo", mb(done), mb(t)), Some(done as f32 / t as f32)),
                    _ => (format!("FFmpeg : {:.0} Mo", mb(done)), None),
                })
            }
            Extracting => Some(("FFmpeg : installation…".into(), None)),
            _ => None,
        }
    }

    fn poll_ffmpeg_install(&mut self) {
        use crate::ffmpeg_install::InstallState::*;
        let Some(st) = self.ff_install.as_ref().map(|s| s.lock().unwrap().clone()) else { return };
        match st {
            Done => {
                self.ff_install = None;
                if media::refresh_tools().is_some() {
                    self.store.reset_video_cache();
                    self.media_gen += 1;
                    self.thumbs.clear();
                    self.thumb_tried.clear();
                    self.wave_tried.clear();
                    for m in self.p.media.iter_mut() {
                        if m.kind != MediaKind::Image && !m.kind.infinite() {
                            if let Some(path) = m.path.clone() {
                                if let Ok(fresh) = media::probe(std::path::Path::new(&path)) {
                                    m.duration = fresh.duration;
                                    m.duration_known = fresh.duration_known;
                                    m.width = fresh.width;
                                    m.height = fresh.height;
                                    m.has_audio = fresh.has_audio;
                                    m.kind = fresh.kind;
                                }
                            }
                        }
                    }
                    self.export.settings.codec = Codec::H264;
                    self.fix_export_extension();
                    self.rev += 1;
                    self.toast("✅ FFmpeg est installé : aperçu des vidéos et export MP4 disponibles.", ToastKind::Success);
                } else {
                    self.toast("⚠ FFmpeg a été installé mais n'est pas détecté.", ToastKind::Warn);
                }
            }
            Failed(e) => {
                self.ff_install = None;
                self.toast(format!("⚠ Installation de FFmpeg impossible : {e}"), ToastKind::Warn);
            }
            _ => {}
        }
    }

    pub fn forget_thumb(&mut self, id: u64) {
        self.thumbs.remove(&id);
        self.thumb_tried.remove(&id);
    }

    pub fn add_generated(&mut self, kind: MediaKind) -> u64 {
        const PALETTE: [([u8; 3], &str); 6] = [
            ([24, 38, 84], "Bleu nuit"),
            ([232, 110, 60], "Orange"),
            ([30, 120, 90], "Vert sapin"),
            ([245, 245, 240], "Blanc cassé"),
            ([120, 40, 90], "Prune"),
            ([10, 10, 12], "Noir profond"),
        ];
        let (color, name) = match kind {
            MediaKind::Color => {
                let (c, n) = PALETTE[self.color_cycle % PALETTE.len()];
                self.color_cycle += 1;
                ([c[0], c[1], c[2], 255], n.to_string())
            }
            MediaKind::TestPattern => ([0, 0, 0, 255], "Mire de couleurs".to_string()),
            _ => ([0, 0, 0, 0], "Titre".to_string()),
        };
        self.p.add_media(Media {
            id: 0,
            name,
            path: None,
            kind,
            duration: 3600.0,
            duration_known: true,
            width: 0,
            height: 0,
            has_audio: false,
            color,
        })
    }

    /// Place a media on the timeline. Without a target, it goes where a beginner expects it.
    pub fn add_to_timeline(&mut self, media_id: u64, target: Option<(usize, f64)>) -> Option<u64> {
        let m = self.p.media(media_id)?.clone();
        self.checkpoint("Ajouter un clip");
        let want = if m.kind == MediaKind::Audio { TrackKind::Audio } else { TrackKind::Video };
        let (track, time) = match target {
            Some((tr, tm)) if self.p.tracks.get(tr).map(|t| t.kind == want && !t.locked).unwrap_or(false) => (tr, tm),
            Some((_, tm)) => (self.default_track(&m), tm),
            None => {
                let tr = self.default_track(&m);
                let tm = if m.kind == MediaKind::Title { self.t } else { self.p.track_end(tr) };
                (tr, tm)
            }
        };
        let mut c = self.p.make_clip(media_id, track, time.max(0.0))?;
        if m.kind == MediaKind::Title {
            c.src_out = 4.0;
            c.fade_in = 0.4;
            c.fade_out = 0.4;
            // Same look as the last title changed: only the text starts empty.
            if let Some(d) = &self.s.title_defaults {
                c.text = Some(d.style.clone());
                c.fade_in = d.fade_in.min(c.duration() * 0.5);
                c.fade_out = d.fade_out.min(c.duration() * 0.5);
            }
        }
        let id = self.p.insert_clip(c);
        self.sel = Some(id);
        self.milestone(|x| x.placed += 1);
        Some(id)
    }

    /// Insert a file at time `t`: pictures and videos go on the main track (the clip there is
    /// cut in two and the rest moves right, other tracks too with « Toutes les pistes »);
    /// sounds and titles are simply placed at `t` on their track.
    pub fn insert_media_at(&mut self, media_id: u64, t: f64) -> Option<u64> {
        let m = self.p.media(media_id)?.clone();
        if matches!(m.kind, MediaKind::Audio | MediaKind::Title) || !self.p.magnetic {
            let tr = self.default_track(&m);
            return self.add_to_timeline(media_id, Some((tr, t)));
        }
        self.checkpoint("Insérer un fichier");
        let c = self.p.make_clip(media_id, MAIN_TRACK, t.max(0.0))?;
        let id = self.p.insert_at(c, t.max(0.0), self.s.all_tracks);
        self.sel = Some(id);
        self.sel_more.clear();
        self.milestone(|x| x.placed += 1);
        Some(id)
    }

    /// Fill a black hole with a file (a picture takes its exact length).
    pub fn fill_gap_with(&mut self, gap: u64, media_id: u64) -> Option<u64> {
        self.checkpoint("Remplir un trou");
        let id = self.p.fill_gap(gap, media_id);
        match id {
            Some(id) => {
                self.sel = Some(id);
                self.sel_more.clear();
                self.milestone(|x| x.placed += 1);
            }
            None => {
                self.undo.pop();
            }
        }
        id
    }

    /// The library folder (files shared by all projects).
    pub fn library_dir(&self) -> PathBuf {
        self.s.library_dir.as_ref().map(PathBuf::from).unwrap_or_else(crate::library::default_dir)
    }

    /// Read the library's list again (every few seconds while it is shown).
    pub fn refresh_library(&mut self, force: bool) {
        if force || self.now - self.library_scan > 3.0 {
            self.library_scan = self.now;
            self.library = crate::library::list(&self.library_dir());
        }
    }

    /// Copy files of the project into the library, in the background.
    pub fn add_to_library(&mut self, ids: &[u64]) {
        let dir = self.library_dir();
        let files: Vec<String> = ids
            .iter()
            .filter_map(|id| self.p.media(*id))
            .filter_map(|m| m.path.clone())
            .filter(|f| !std::path::Path::new(f).starts_with(&dir))
            .collect();
        if files.is_empty() || self.busy.iter().any(|b| b == "library") {
            return;
        }
        self.busy.push("library".into());
        self.background(move || {
            let (moved, errors) = crate::gather::copy_files(files, dir, std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)));
            Bg::LibraryAdded(moved.len(), errors)
        });
    }

    /// Choose another folder for the library.
    pub fn pick_library_dir(&mut self) {
        if self.busy.iter().any(|b| b == "dialog") {
            return;
        }
        self.busy.push("dialog".into());
        let start = self.library_dir();
        self.background(move || Bg::LibraryDir(rfd::FileDialog::new().set_title("Dossier de la bibliothèque").set_directory(start.parent().unwrap_or(&start)).pick_folder()));
    }

    /// Files that can fill a hole or be inserted on the main track (pictures and videos).
    pub fn visual_media(&self) -> Vec<Media> {
        self.p.media.iter().filter(|m| m.kind.is_visual() && m.kind != MediaKind::Title && !(m.kind == MediaKind::Color && m.name == "Noir" && m.path.is_none())).cloned().collect()
    }

    fn default_track(&mut self, m: &Media) -> usize {
        match m.kind {
            MediaKind::Audio => match self.p.first_track_of(TrackKind::Audio, false) {
                Some(t) => t,
                None => {
                    self.p.tracks.push(Track { name: "Son".into(), kind: TrackKind::Audio, muted: false, hidden: false, locked: false });
                    self.p.tracks.len() - 1
                }
            },
            MediaKind::Title => match self.p.first_track_of(TrackKind::Video, true) {
                Some(t) => t,
                None => {
                    self.p.tracks.push(Track { name: "Titres".into(), kind: TrackKind::Video, muted: false, hidden: false, locked: false });
                    self.p.tracks.len() - 1
                }
            },
            _ => MAIN_TRACK,
        }
    }

    pub fn add_title(&mut self) {
        let id = self.add_generated(MediaKind::Title);
        if let Some(c) = self.add_to_timeline(id, None) {
            self.sel = Some(c);
            self.right_tab = RightTab::Clip;
            self.focus_title = true;
            self.milestone(|m| m.titles += 1);
            self.toast("🔤 Titre ajouté : écrivez votre texte dans le panneau de droite.", ToastKind::Success);
        }
    }

    pub fn add_color_or_pattern(&mut self, kind: MediaKind) {
        let id = self.add_generated(kind);
        self.add_to_timeline(id, None);
    }

    // ---------- editing ----------

    /// Every selected clip, the main one first.
    pub fn selection(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self.sel.into_iter().collect();
        v.extend(self.sel_more.iter().copied().filter(|id| Some(*id) != self.sel && self.p.clip(*id).is_some()));
        v
    }

    pub fn is_selected(&self, id: u64) -> bool {
        self.sel == Some(id) || self.sel_more.contains(&id)
    }

    /// Select a clip. `add` (Ctrl or Maj) adds it to / removes it from the selection.
    /// With "Toutes les pistes", what lies at the same place on the other tracks comes along.
    pub fn select_clip(&mut self, id: u64, add: bool) {
        if add {
            if self.sel == Some(id) {
                self.sel = if self.sel_more.is_empty() { None } else { Some(self.sel_more.remove(0)) };
            } else if let Some(k) = self.sel_more.iter().position(|x| *x == id) {
                self.sel_more.remove(k);
            } else {
                if let Some(old) = self.sel {
                    self.sel_more.push(old);
                }
                self.sel = Some(id);
            }
        } else {
            self.sel = Some(id);
            self.sel_more = if self.s.all_tracks { self.p.clips_aligned_with(id) } else { Vec::new() };
        }
    }

    pub fn select_all(&mut self) {
        let ids: Vec<u64> = self.p.clips.iter().filter(|c| !self.p.tracks[c.track].locked).map(|c| c.id).collect();
        if let Some((first, rest)) = ids.split_first() {
            self.sel = Some(*first);
            self.sel_more = rest.to_vec();
        }
    }

    pub fn split_at_playhead(&mut self) {
        let t = self.t;
        let under = |c: &Clip| c.contains(t) && !self.p.tracks[c.track].locked;
        let chosen: Vec<u64> = self.selection().into_iter().filter(|id| self.p.clip(*id).map(|c| under(c)).unwrap_or(false)).collect();
        let targets: Vec<u64> = if self.s.all_tracks || chosen.is_empty() {
            self.p.clips.iter().filter(|c| under(c)).map(|c| c.id).collect()
        } else {
            chosen
        };
        if targets.is_empty() {
            self.toast("✂ Placez d'abord la ligne rouge (tête de lecture) sur un clip.", ToastKind::Info);
            return;
        }
        self.checkpoint("Couper");
        let mut any = false;
        for id in targets {
            if let Some(n) = self.p.split(id, t) {
                any = true;
                if self.sel == Some(id) {
                    self.sel = Some(n);
                }
                for x in self.sel_more.iter_mut().filter(|x| **x == id) {
                    *x = n;
                }
            }
        }
        if any {
            self.milestone(|m| m.cuts += 1);
        } else {
            self.undo.pop();
            self.toast("✂ Trop près du bord du clip pour couper ici.", ToastKind::Info);
        }
    }

    /// Add a progressive zoom to a clip, starting at time `t` of the film: 2 s to zoom in,
    /// 2 s zoomed, 1.5 s back to 1× (shorter if the clip ends sooner); then wait for a click on
    /// the point to zoom on in the player. Several zooms can follow each other on a clip.
    pub fn add_zoom_at(&mut self, id: u64, t: f64) {
        let Some(mut c) = self.p.clip(id).cloned() else { return };
        if !self.s.enabled(Feature::ZoomIn) {
            self.s.set_enabled(Feature::ZoomIn, true);
            self.s.save();
        }
        let dur = c.duration();
        let a = (t - c.start).clamp(0.0, (dur - 0.5).max(0.0));
        let b = (a + 2.0).min(dur);
        let back = if b + 3.5 <= dur {
            Some([b + 2.0, b + 3.5])
        } else if dur - b >= 1.0 {
            Some([b + (dur - b) * 0.4, dur])
        } else {
            None
        };
        let src = |l: f64| c.src_in + l * c.speed;
        let z = ZoomMove { start: src(a), end: src(b), amount: 2.0, target: [0.5, 0.4], back: back.map(|[x, y]| [src(x), src(y)]) };
        c.zooms.push(z.clone());
        c.zooms.sort_by(|x, y| x.start.total_cmp(&y.start));
        self.zoom_edit = c.zooms.iter().position(|x| *x == z).unwrap_or(0);
        self.commit_clip(c.clone(), "Zoom progressif");
        self.show_zoom_settings(id);
        self.zoom_pick = true;
        self.t = c.start + a;
        self.toast("🔍 Zoom ajouté : cliquez dans l'image du lecteur sur le point où zoomer (un visage…).", ToastKind::Info);
    }

    /// Show the clip's zoom settings on the right.
    pub fn show_zoom_settings(&mut self, id: u64) {
        self.sel = Some(id);
        self.sel_more.clear();
        self.right_tab = RightTab::Clip;
        self.mode = PlayerMode::Project;
        self.playing = false;
        self.zoom_focus = true;
    }

    /// Wait for a click in the player on the point zoom number `k` should aim at.
    pub fn pick_zoom_point(&mut self, id: u64, k: usize) {
        let Some(c) = self.p.clip(id).cloned() else { return };
        self.show_zoom_settings(id);
        self.zoom_pick = true;
        self.zoom_edit = k;
        if let Some(z) = c.zooms.get(k) {
            let local = ((z.end - c.src_in) / c.speed).clamp(0.0, (c.duration() - 0.01).max(0.0));
            self.t = c.start + local;
        }
        self.toast("🎯 Cliquez dans l'image du lecteur sur le point où zoomer.", ToastKind::Info);
    }

    pub fn remove_zoom(&mut self, id: u64, k: usize) {
        let Some(mut c) = self.p.clip(id).cloned() else { return };
        if k < c.zooms.len() {
            c.zooms.remove(k);
        }
        self.zoom_pick = false;
        self.zoom_edit = 0;
        self.commit_clip(c, "Retirer le zoom");
    }

    /// Zoom number `k` goes back to 1× from time `t` of the film (over 1.5 s at most).
    pub fn zoom_back_at(&mut self, id: u64, k: usize, t: f64) {
        let Some(mut c) = self.p.clip(id).cloned() else { return };
        let s = c.src_time(t.clamp(c.start, c.end()));
        let Some(z) = c.zooms.get_mut(k) else { return };
        let b0 = s.max(z.end);
        let b1 = (b0 + 1.5 * c.speed).min(c.src_out).max(b0 + 0.1);
        z.back = Some([b0, b1]);
        self.commit_clip(c, "Zoom progressif");
    }

    /// « Couper les blancs »: read the clip's sound (in the background) and show its quiet parts.
    pub fn analyse_silences(&mut self, clip_id: u64) {
        let Some(c) = self.p.clip(clip_id).cloned() else { return };
        if !self.s.enabled(Feature::SilenceCut) {
            self.s.set_enabled(Feature::SilenceCut, true);
            self.s.save();
        }
        self.sel = Some(clip_id);
        self.right_tab = RightTab::Clip;
        self.silence_preview = Some(clip_id);
        self.section_focus = Some("blancs");
        let id = c.media;
        if self.waves.contains_key(&id) || self.busy.contains(&format!("wave{id}")) {
            return;
        }
        if media::tools().is_none() {
            self.toast("Il faut d'abord installer FFmpeg pour lire le son (bouton en bas à droite).", ToastKind::Info);
            return;
        }
        let Some(path) = self.p.media(id).and_then(|m| m.path.clone()) else { return };
        self.wave_tried.insert(id);
        self.busy.push(format!("wave{id}"));
        self.background(move || Bg::Wave(id, media::waveform(&path)));
    }

    /// The quiet parts of a clip (seconds of its file), once its sound has been read.
    pub fn silence_parts(&self, clip_id: u64) -> Option<Vec<(f64, f64)>> {
        let c = self.p.clip(clip_id)?;
        let peaks = self.waves.get(&c.media)?;
        Some(crate::silence::quiet_parts(peaks, c.src_in, c.src_out, self.silence))
    }

    pub fn cut_silences(&mut self, clip_id: u64) {
        let Some(parts) = self.silence_parts(clip_id) else { return };
        if parts.is_empty() {
            self.toast("Aucun blanc trouvé avec ces réglages.", ToastKind::Info);
            return;
        }
        let end = self.p.clip(clip_id).map(|c| c.end()).unwrap_or(0.0);
        let track = self.p.clip(clip_id).map(|c| c.track).unwrap_or(MAIN_TRACK);
        self.checkpoint("Couper les blancs");
        let everywhere = self.s.silence_all_tracks;
        let removed = if everywhere { self.p.cut_parts_everywhere(clip_id, &parts) } else { self.p.cut_out_parts(clip_id, &parts) };
        self.silence_preview = None;
        self.rev += 1;
        let later_elsewhere = !everywhere && self.p.is_magnetic(track) && self.p.clips.iter().any(|o| o.track != track && o.end() > end - removed + 0.01 && o.start >= end - 0.01);
        let mut msg = format!("✂ {} blanc{} coupé{}{} : {} en moins.", parts.len(), if parts.len() > 1 { "s" } else { "" }, if parts.len() > 1 { "s" } else { "" }, if everywhere { " sur toutes les pistes" } else { "" }, crate::model::fmt_time(removed));
        if later_elsewhere {
            msg += "\nLa suite du montage a avancé : vérifiez les titres et les sons placés après ce clip.";
        }
        self.toast(msg, ToastKind::Success);
    }

    /// Characters per subtitle line for this project's shape.
    fn subtitle_chars(&self) -> usize {
        ((self.p.width as f32 / self.p.height.max(1) as f32 * 30.0) as usize).clamp(16, 52)
    }

    /// « Sous-titres automatiques »: listen to the clip (in the background).
    pub fn start_transcription(&mut self, clip_id: u64) {
        let Some(c) = self.p.clip(clip_id).cloned() else { return };
        if !self.s.enabled(Feature::Transcribe) {
            self.s.set_enabled(Feature::Transcribe, true);
            self.s.save();
        }
        self.sel = Some(clip_id);
        self.right_tab = RightTab::Clip;
        if self.transcribe.as_ref().is_some_and(|(_, st)| !matches!(*st.lock().unwrap(), crate::transcribe::State::Done(_) | crate::transcribe::State::Failed(_))) {
            self.toast("Des sous-titres sont déjà en cours d'écriture : attendez qu'ils soient finis.", ToastKind::Info);
            return;
        }
        self.section_focus = Some("sous-titres");
        let Some(path) = self.p.media(c.media).and_then(|m| m.path.clone()) else { return };
        let lang = crate::transcribe::LANGUAGES[self.transcribe_lang.min(crate::transcribe::LANGUAGES.len() - 1)].0;
        let ctx = self.ctx_clone.clone();
        let st = crate::transcribe::start(path, c.src_in, c.src_out, lang, self.subtitle_chars(), move || {
            if let Some(c) = &ctx {
                c.request_repaint();
            }
        });
        self.transcribe = Some((clip_id, st));
    }

    fn poll_transcription(&mut self) {
        let Some((id, st)) = self.transcribe.clone() else { return };
        let state = st.lock().unwrap().clone();
        match state {
            crate::transcribe::State::Done(segs) => {
                self.transcribe = None;
                let n = self.add_subtitles(id, &segs);
                if n == 0 {
                    self.toast("Aucune parole reconnue dans ce clip.", ToastKind::Info);
                } else {
                    self.toast(format!("💬 {n} sous-titre{} ajouté{} sur la piste « Sous-titres ». Cliquez sur l'un d'eux pour corriger son texte.", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }), ToastKind::Success);
                }
            }
            crate::transcribe::State::Failed(e) => {
                self.transcribe = None;
                self.toast(format!("Sous-titres impossibles : {e}."), ToastKind::Warn);
            }
            _ => {}
        }
    }

    /// Put the recognised speech of a clip on the « Sous-titres » track, as titles at the
    /// bottom of the picture (replacing the subtitles already there for this clip).
    pub fn add_subtitles(&mut self, clip_id: u64, segs: &[crate::transcribe::Segment]) -> usize {
        let Some(c) = self.p.clip(clip_id).cloned() else { return 0 };
        let items: Vec<(f64, f64, String)> = segs.iter().map(|s| (c.start + s.start / c.speed, (c.start + s.end / c.speed).min(c.end()), s.text.clone())).collect();
        self.place_subtitles(items, (c.start, c.end()), "Sous-titres automatiques")
    }

    /// Import a .srt subtitle file: its lines become titles on the « Sous-titres » track, at
    /// their times from the start of the film.
    pub fn import_srt(&mut self, path: &std::path::Path) {
        let segs = std::fs::read(path).map(|b| crate::transcribe::parse_srt(&b)).unwrap_or_default();
        if segs.is_empty() {
            self.toast(format!("Aucun sous-titre lisible dans « {} ».", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()), ToastKind::Warn);
            return;
        }
        let max = self.subtitle_chars();
        let items: Vec<(f64, f64, String)> = segs.iter().map(|s| (s.start, s.end, s.text.lines().map(|l| crate::transcribe::wrap(l, max)).collect::<Vec<_>>().join("\n"))).collect();
        let span = (segs[0].start, segs.iter().map(|s| s.end).fold(0.0, f64::max));
        let n = self.place_subtitles(items, span, "Importer des sous-titres");
        let film = self.p.duration();
        let mut msg = format!("💬 {n} sous-titre{} importé{} sur la piste « Sous-titres ».", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" });
        if film > 0.0 && span.1 > film + 1.0 {
            msg += " Certains vont au-delà de la fin du montage actuel.";
        }
        self.toast(msg, ToastKind::Success);
    }

    /// Titles at the bottom of the picture on the « Sous-titres » track, one per (start, end,
    /// text) in film time; the subtitles already there between `span` are replaced.
    pub fn place_subtitles(&mut self, items: Vec<(f64, f64, String)>, span: (f64, f64), label: &str) -> usize {
        self.checkpoint(label);
        let track = match self.p.tracks.iter().position(|t| t.name == "Sous-titres" && t.kind == TrackKind::Video) {
            Some(t) => t,
            None => {
                self.p.tracks.push(Track { name: "Sous-titres".into(), kind: TrackKind::Video, muted: false, hidden: false, locked: false });
                self.p.tracks.len() - 1
            }
        };
        let eps = 0.01;
        self.p.clips.retain(|o| !(o.track == track && o.start >= span.0 - eps && o.end() <= span.1 + eps));
        let media = match self.p.media.iter().find(|m| m.kind == MediaKind::Title && m.name == "Sous-titres") {
            Some(m) => m.id,
            None => self.p.add_media(Media { id: 0, name: "Sous-titres".into(), path: None, kind: MediaKind::Title, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [0, 0, 0, 0] }),
        };
        let mut placed = 0;
        for i in 0..items.len() {
            let (a, mut b, ref text) = items[i];
            if let Some(next) = items.get(i + 1) {
                if next.0 > a {
                    b = b.min(next.0);
                }
            }
            if b > span.1 {
                b = span.1;
            }
            if b - a < 0.2 || a < 0.0 {
                continue;
            }
            // Another clip already on the track at that moment (outside the span): skip.
            if self.p.clips.iter().any(|o| o.track == track && o.start < b - eps && o.end() > a + eps) {
                continue;
            }
            let Some(mut t) = self.p.make_clip(media, track, a) else { continue };
            t.src_out = t.src_in + (b - a);
            t.fade_in = 0.0;
            t.fade_out = 0.0;
            t.text = Some(TextStyle { text: text.clone(), size: 0.055, background: true, bg_color: [0, 0, 0, 150], shadow: false, pos: TextPos::Bottom, ..TextStyle::default() });
            self.p.clips.push(t);
            placed += 1;
        }
        self.rev += 1;
        placed
    }

    /// The folder of the project, once it has been saved.
    pub fn project_dir(&self) -> Option<PathBuf> {
        self.path.as_ref().and_then(|p| p.parent()).map(|d| d.to_path_buf())
    }

    /// A file of the project that is outside its folder (only once the project is saved).
    pub fn is_outside(&self, m: &Media) -> bool {
        match (&m.path, &self.path) {
            (Some(f), Some(project)) => *self.outside_cache.borrow_mut().entry((project.clone(), f.clone())).or_insert_with(|| !crate::gather::is_inside(f, project)),
            _ => false,
        }
    }

    /// Copy files of the project into its folder (the given ones, or all those outside), in
    /// the background; the project then uses the copies.
    pub fn gather_files(&mut self, ids: Option<Vec<u64>>) {
        let Some(project) = self.path.clone() else {
            self.gather_after_save = true;
            self.toast("Enregistrez d'abord le projet : ses fichiers seront copiés à côté de lui.", ToastKind::Info);
            self.request_save_as();
            return;
        };
        if self.gather_job.is_some() {
            return;
        }
        let mut files: Vec<String> = self
            .p
            .media
            .iter()
            .filter(|m| ids.as_ref().is_none_or(|v| v.contains(&m.id)) && self.is_outside(m))
            .filter_map(|m| m.path.clone())
            .filter(|f| std::path::Path::new(f).is_file())
            .collect();
        files.sort();
        files.dedup();
        if files.is_empty() {
            if ids.is_none() {
                self.toast("✔ Tous les fichiers sont déjà dans le dossier du projet.", ToastKind::Success);
            }
            return;
        }
        let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        self.gather_job = Some((done.clone(), files.len()));
        self.busy.push("gather".into());
        let dest = crate::gather::files_dir(&project);
        self.background(move || {
            let (moved, errors) = crate::gather::copy_files(files, dest, done);
            Bg::Gathered(moved, errors)
        });
    }

    fn apply_gathered(&mut self, moved: Vec<(String, String)>, errors: Vec<String>) {
        if !moved.is_empty() {
            self.checkpoint("Copier les fichiers dans le projet");
            for m in &mut self.p.media {
                if let Some(new) = m.path.as_ref().and_then(|p| moved.iter().find(|(old, _)| old == p)).map(|(_, n)| n.clone()) {
                    m.path = Some(new);
                }
            }
            self.rev += 1;
            self.dirty = true;
            if self.path.is_some() {
                self.save(false);
            }
            let dir = self.path.as_ref().map(|p| crate::gather::files_dir(p)).and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
            let n = moved.len();
            self.toast(format!("📥 {n} fichier{} copié{} dans « {dir} ». Les originaux n'ont pas bougé.", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }), ToastKind::Success);
        }
        if !errors.is_empty() {
            self.toast(format!("⚠ Copie impossible : {}", errors.join(" · ")), ToastKind::Warn);
        }
    }

    /// Ask where to save the project (used before copying its files next to it).
    fn request_save_as(&mut self) {
        if !cfg!(test) && self.screenshot.is_none() && !self.save(true) {
            self.gather_after_save = false;
        }
    }

    /// Keep the window (size, place, maximized) and the panel sizes for next time — not while
    /// the preview is in full screen, nor in check pictures.
    fn remember_layout(&mut self, ctx: &egui::Context, panels: [f32; 3]) {
        if self.screenshot.is_some() || self.fullscreen || self.now < 1.0 {
            return;
        }
        let (inner, outer, maximized, fullscreen, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.maximized.unwrap_or(false), v.fullscreen.unwrap_or(false), v.minimized.unwrap_or(false))
        });
        if fullscreen || minimized {
            return;
        }
        let mut changed = false;
        let round = |v: f32| v.round();
        let panels = panels.map(round);
        if self.s.panels != Some(panels) {
            self.s.panels = Some(panels);
            changed = true;
        }
        if let Some(inner) = inner {
            let old = self.s.window;
            // Maximized: keep the normal size and place for when it is no longer.
            let w = if maximized {
                old.map(|o| crate::features::WindowState { maximized: true, ..o }).unwrap_or(crate::features::WindowState { size: [round(inner.width()), round(inner.height())], pos: None, maximized: true })
            } else {
                crate::features::WindowState { size: [round(inner.width()), round(inner.height())], pos: outer.map(|o| [round(o.min.x), round(o.min.y)]), maximized: false }
            };
            if old != Some(w) {
                self.s.window = Some(w);
                changed = true;
            }
        }
        if changed {
            self.layout_changed = Some(self.now);
        }
        if let Some(t) = self.layout_changed {
            if self.now - t > 1.5 {
                self.s.save();
                self.layout_changed = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
    }

    /// The preview on the whole screen, or back to the editing window.
    pub fn set_fullscreen(&mut self, on: bool) {
        if self.fullscreen == on {
            return;
        }
        self.fullscreen = on;
        self.fs_moved = self.now;
        self.drag = None;
        if let Some(ctx) = &self.ctx_clone {
            if self.screenshot.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
            }
        }
    }

    fn fullscreen_keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        let (esc, f, space, left, right, home) = ctx.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::F) || i.key_pressed(Key::F11),
                i.key_pressed(Key::Space) || i.key_pressed(Key::K),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::Home),
            )
        });
        if esc || f {
            self.set_fullscreen(false);
        }
        if space {
            self.toggle_play();
        }
        let now = self.cur_time();
        if left {
            self.seek((now - 5.0).max(0.0));
        }
        if right {
            self.seek(now + 5.0);
        }
        if home {
            self.seek(0.0);
        }
        if left || right || space || home {
            self.fs_moved = self.now;
        }
    }

    /// Change the place of a clip on the magnetic track (0 = first).
    pub fn move_clip_place(&mut self, id: u64, k: usize) {
        self.checkpoint("Changer l'ordre des clips");
        if self.p.move_to_place(id, k) {
            self.sel = Some(id);
            if let Some(c) = self.p.clip(id) {
                self.t = c.start;
            }
            self.rev += 1;
        }
    }

    pub fn delete_selected(&mut self, close_gap: bool) {
        let all = self.selection();
        if all.is_empty() {
            self.toast("Cliquez d'abord sur un clip de la frise pour le choisir.", ToastKind::Info);
            return;
        }
        let ids: Vec<u64> = all.iter().copied().filter(|id| self.p.clip(*id).map(|c| !self.p.tracks[c.track].locked).unwrap_or(false)).collect();
        if ids.is_empty() {
            self.toast("🔒 Cette piste est verrouillée.", ToastKind::Info);
            return;
        }
        self.checkpoint(if ids.len() > 1 { "Supprimer des clips" } else { "Supprimer un clip" });
        if close_gap {
            let closed = self.p.delete_clips(&ids);
            let others = self.p.clips.iter().any(|c| c.track != MAIN_TRACK);
            if closed <= 0.0 && others {
                self.toast(
                    "Un vide est laissé pour que le son reste calé sur l'image.\nPour refermer, supprimez le même passage sur toutes les pistes (coupez avec « 🔗 Toutes les pistes », ou Ctrl + clic pour choisir plusieurs clips).",
                    ToastKind::Info,
                );
            }
        } else {
            for id in ids {
                self.p.remove_clip(id, false);
            }
        }
        self.sel = None;
        self.sel_more.clear();
    }

    /// After the settings panel changed the main clip, give the same change to the other selected clips.
    pub fn apply_to_others(&mut self, before: &Clip, after: &Clip) {
        let others: Vec<u64> = self.selection().into_iter().filter(|id| *id != after.id).collect();
        if others.is_empty() {
            return;
        }
        let style_changed = match (&before.text, &after.text) {
            (Some(x), Some(y)) => TextStyle { text: String::new(), ..x.clone() } != TextStyle { text: String::new(), ..y.clone() },
            _ => false,
        };
        let mut repack = false;
        for id in others {
            let Some(o) = self.p.clip_mut(id) else { continue };
            if after.fade_in != before.fade_in {
                o.fade_in = after.fade_in.min(o.duration() * 0.5);
            }
            if after.fade_out != before.fade_out {
                o.fade_out = after.fade_out.min(o.duration() * 0.5);
            }
            if after.volume != before.volume {
                o.volume = after.volume;
            }
            if after.muted != before.muted {
                o.muted = after.muted;
            }
            if after.speed != before.speed {
                o.speed = after.speed;
                repack = true;
            }
            if after.transition != before.transition {
                o.transition = after.transition;
            }
            if after.transition_len != before.transition_len {
                o.transition_len = after.transition_len.min(o.duration() * 0.5);
                repack = true;
            }
            if after.look != before.look {
                o.look = after.look.clone();
            }
            if after.pitch != before.pitch {
                o.pitch = after.pitch;
            }
            if after.pitch_voice_only != before.pitch_voice_only {
                o.pitch_voice_only = after.pitch_voice_only;
            }
            if style_changed {
                if let (Some(dst), Some(src)) = (o.text.as_mut(), after.text.as_ref()) {
                    let text = std::mem::take(&mut dst.text);
                    *dst = TextStyle { text, ..src.clone() };
                }
            }
            if after.filters != before.filters {
                o.filters.retain(|f| !before.filters.iter().any(|b| b.kind == f.kind) || after.filters.iter().any(|a| a.kind == f.kind));
                for f in &after.filters {
                    let unchanged = before.filters.iter().any(|b| b == f);
                    if unchanged {
                        continue;
                    }
                    match o.filters.iter_mut().find(|x| x.kind == f.kind) {
                        Some(x) => *x = f.clone(),
                        None => o.filters.push(f.clone()),
                    }
                }
            }
        }
        if repack {
            self.p.pack();
        }
        self.rev += 1;
    }

    // ---------- copy / paste ----------

    pub fn copy_selected(&mut self) -> bool {
        let mut clips: Vec<Clip> = self.selection().into_iter().filter_map(|id| self.p.clip(id).cloned()).collect();
        if clips.is_empty() {
            self.toast("Cliquez d'abord sur un clip (Ctrl + clic pour en choisir plusieurs).", ToastKind::Info);
            return false;
        }
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        let n = clips.len();
        self.clipboard = clips;
        self.toast(format!("📋 {n} clip{} copié{}. Placez la ligne rouge puis Ctrl+V pour coller.", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }), ToastKind::Info);
        true
    }

    pub fn cut_selected(&mut self) {
        if self.copy_selected() {
            self.delete_selected(true);
        }
    }

    /// Paste the copied clips at the playhead, each on its own track, keeping their spacing.
    pub fn paste(&mut self) {
        if self.clipboard.is_empty() {
            self.toast("Rien à coller : choisissez des clips puis Ctrl+C.", ToastKind::Info);
            return;
        }
        self.checkpoint("Coller");
        let base = self.clipboard.iter().map(|c| c.start).fold(f64::INFINITY, f64::min);
        let at = self.t;
        let mut new_ids = Vec::new();
        for c in self.clipboard.clone() {
            if self.p.media(c.media).is_none() {
                continue;
            }
            let mut n = c.clone();
            n.id = self.p.new_id();
            n.start = at + (c.start - base);
            let usable = self.p.tracks.get(n.track).map(|t| !t.locked).unwrap_or(false);
            if !usable {
                let m = self.p.media(c.media).cloned().unwrap();
                n.track = self.default_track(&m);
            }
            new_ids.push(self.p.insert_clip(n));
        }
        if let Some((first, rest)) = new_ids.split_first() {
            self.sel = Some(*first);
            self.sel_more = rest.to_vec();
        }
    }

    // ---------- recording ----------

    pub fn start_recording(&mut self) {
        self.rec_error = None;
        let dir = crate::ffmpeg_install::data_dir().join("enregistrements");
        let mut n = 1;
        let path = loop {
            let p = dir.join(format!("Enregistrement {n}.wav"));
            if !p.exists() {
                break p;
            }
            n += 1;
        };
        self.listen = None;
        self.mode = PlayerMode::Project;
        self.rec_at = self.t;
        match crate::audio::record(path) {
            Ok(r) => {
                self.rec = Some(r);
                if self.rec_play && !self.playing {
                    self.toggle_play();
                }
            }
            Err(e) => self.rec_error = Some(e),
        }
    }

    pub fn stop_recording(&mut self) {
        if let Some(r) = &self.rec {
            r.stop();
        }
        if self.rec_play {
            self.playing = false;
        }
    }

    fn poll_recording(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.rec else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        let Some(result) = r.take_result() else { return };
        self.rec = None;
        self.playing = false;
        match result {
            Ok(path) => {
                self.show_rec = false;
                self.place_after_import.push((path.to_string_lossy().into_owned(), self.rec_at));
                self.import_paths(vec![path]);
            }
            Err(e) => self.rec_error = Some(e),
        }
    }

    /// A sound track with nothing between `at` and `end` (a new one if needed).
    fn free_sound_track(&mut self, at: f64, end: f64) -> usize {
        let free = (0..self.p.tracks.len()).find(|&ti| {
            let t = &self.p.tracks[ti];
            t.kind == TrackKind::Audio && !t.locked && !self.p.clips.iter().any(|c| c.track == ti && c.start < end && c.end() > at)
        });
        match free {
            Some(t) => t,
            None => {
                let n = self.p.tracks.iter().filter(|t| t.kind == TrackKind::Audio).count() + 1;
                self.p.tracks.push(Track { name: if n == 1 { "Son".into() } else { format!("Son {n}") }, kind: TrackKind::Audio, muted: false, hidden: false, locked: false });
                self.p.tracks.len() - 1
            }
        }
    }

    /// Video clips (among `ids`) whose sound can be put on a sound track of its own.
    pub fn sound_separable(&self, ids: &[u64]) -> Vec<u64> {
        ids.iter()
            .copied()
            .filter(|id| {
                self.p.clip(*id).is_some_and(|c| !c.muted && self.p.media(c.media).is_some_and(|m| m.kind == MediaKind::Video && m.has_audio && m.path.is_some()))
            })
            .collect()
    }

    /// "Séparer le son": the sound of each video clip goes onto a sound track, at exactly the same
    /// place, and the video's own sound is switched off. The new sound clips are selected.
    pub fn separate_sound(&mut self, ids: &[u64]) {
        let ids = self.sound_separable(ids);
        if ids.is_empty() {
            return;
        }
        self.checkpoint("Séparer le son");
        let mut made = Vec::new();
        for id in ids {
            let Some(v) = self.p.clip(id).cloned() else { continue };
            let Some(m) = self.p.media(v.media).cloned() else { continue };
            // One sound entry per film file, reused if the sound was already separated once.
            let sound = match self.p.media.iter().find(|x| x.kind == MediaKind::Audio && x.path == m.path && x.name.ends_with("(son)")) {
                Some(x) => x.id,
                None => self.p.add_media(Media { id: 0, name: format!("{} (son)", m.name), kind: MediaKind::Audio, width: 0, height: 0, ..m.clone() }),
            };
            let track = self.free_sound_track(v.start, v.end());
            let mut a = v.clone();
            a.id = self.p.new_id();
            a.media = sound;
            a.track = track;
            a.filters.clear();
            a.text = None;
            a.look = None;
            a.transition_len = 0.0;
            self.p.clips.push(a.clone());
            made.push(a.id);
            if let Some(x) = self.p.clip_mut(id) {
                x.muted = true;
                x.pitch = 0.0;
            }
        }
        self.rev += 1;
        if let Some((first, rest)) = made.split_first() {
            self.sel = Some(*first);
            self.sel_more = rest.iter().copied().collect();
        }
        let n = made.len();
        self.toast(
            if n > 1 {
                format!("🔊 Le son de {n} clips est maintenant sur une piste Son, au même endroit. Le son des vidéos est coupé.")
            } else {
                "🔊 Le son est maintenant sur une piste Son, au même endroit : réglez-le ou déplacez-le librement. Le son de la vidéo est coupé.".into()
            },
            ToastKind::Success,
        );
    }

    /// Put a fresh recording on a sound track at `at`, on a free track (a new one if needed).
    fn place_recording(&mut self, media_id: u64, at: f64) {
        let Some(m) = self.p.media(media_id).cloned() else { return };
        let end = at + m.duration;
        let track = self.free_sound_track(at, end);
        if let Some(id) = self.add_to_timeline(media_id, Some((track, at))) {
            self.select_clip(id, false);
            self.sel_more.clear();
            self.toast("🎤 Enregistrement placé sur la piste Son, à l'endroit où il a commencé.", ToastKind::Success);
        }
    }

    pub fn add_marker(&mut self) {
        self.checkpoint("Ajouter un marqueur");
        let n = self.p.markers.len() + 1;
        self.p.markers.push(Marker { time: self.t, label: format!("Repère {n}") });
        self.p.markers.sort_by(|a, b| a.time.total_cmp(&b.time));
    }

    pub fn edit_points(&self) -> Vec<f64> {
        let mut v: Vec<f64> = vec![0.0];
        for c in &self.p.clips {
            v.push(c.start);
            v.push(c.end());
        }
        for m in &self.p.markers {
            v.push(m.time);
        }
        v.sort_by(|a, b| a.total_cmp(b));
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        v
    }

    pub fn jump_edit(&mut self, forward: bool) {
        let pts = self.edit_points();
        let eps = 1e-3;
        let t = if forward {
            pts.into_iter().find(|&x| x > self.t + eps).unwrap_or(self.p.duration())
        } else {
            pts.into_iter().rev().find(|&x| x < self.t - eps).unwrap_or(0.0)
        };
        self.seek(t);
    }

    pub fn seek(&mut self, t: f64) {
        if self.mode == PlayerMode::Source {
            let d = self.src_media.and_then(|id| self.p.media(id)).map(|m| m.duration).unwrap_or(0.0);
            self.src_t = t.clamp(0.0, d.max(0.0));
        } else {
            self.t = t.clamp(0.0, self.p.duration().max(0.0));
        }
    }

    pub fn cur_time(&self) -> f64 {
        if self.mode == PlayerMode::Source { self.src_t } else { self.t }
    }

    pub fn total_time(&self) -> f64 {
        if self.mode == PlayerMode::Source {
            self.src_media.and_then(|id| self.p.media(id)).map(|m| if m.kind.infinite() { 10.0 } else { m.duration }).unwrap_or(0.0)
        } else {
            self.p.duration()
        }
    }

    pub fn toggle_play(&mut self) {
        if self.total_time() <= 0.0 {
            self.toast("▶ Rien à lire pour l'instant : placez d'abord un fichier sur la frise.", ToastKind::Info);
            return;
        }
        self.playing = !self.playing;
        if self.playing {
            if self.cur_time() >= self.total_time() - 1e-3 {
                self.seek(0.0);
            }
            self.last_time = None;
            if self.s.milestones.played == 0 {
                self.milestone(|m| m.played += 1);
            }
        }
    }

    pub fn open_source(&mut self, id: u64) {
        self.src_media = Some(id);
        self.mode = PlayerMode::Source;
        self.src_t = 0.0;
        self.src_in = 0.0;
        self.src_out = None;
        self.playing = false;
    }

    /// Show a file in the player (with its sound) before placing it.
    pub fn preview_media(&mut self, id: u64) {
        self.listen = None;
        self.open_source(id);
        if self.p.media(id).map(|m| m.kind == MediaKind::Video || m.kind == MediaKind::Audio).unwrap_or(false) {
            self.toggle_play();
        }
    }

    /// Files of "Mes fichiers" in the chosen order.
    pub fn sorted_media(&mut self) -> Vec<Media> {
        let mut items: Vec<Media> = self.p.media.iter().filter(|m| m.kind != MediaKind::Title).cloned().collect();
        for m in &items {
            if !self.file_dates.contains_key(&m.id) {
                let d = m
                    .path
                    .as_ref()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .and_then(|md| md.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                self.file_dates.insert(m.id, d);
            }
        }
        let date = |m: &Media| (*self.file_dates.get(&m.id).unwrap_or(&0), m.id);
        let name = |m: &Media| m.name.to_lowercase();
        match self.s.bin_sort {
            crate::features::BinSort::NewestFirst => items.sort_by(|a, b| date(b).cmp(&date(a))),
            crate::features::BinSort::OldestFirst => items.sort_by(|a, b| date(a).cmp(&date(b))),
            crate::features::BinSort::LastImported => items.sort_by(|a, b| b.id.cmp(&a.id)),
            crate::features::BinSort::NameAz => items.sort_by(|a, b| name(a).cmp(&name(b))),
            crate::features::BinSort::NameZa => items.sort_by(|a, b| name(b).cmp(&name(a))),
        }
        items
    }

    pub fn add_source_selection(&mut self) {
        let Some(mid) = self.src_media else { return };
        let Some(m) = self.p.media(mid).cloned() else { return };
        let total = if m.kind.infinite() { 5.0 } else { m.duration };
        let out = self.src_out.unwrap_or(total).max(self.src_in + 0.04);
        let inn = self.src_in;
        if let Some(cid) = self.add_to_timeline(mid, None) {
            if let Some(c) = self.p.clip_mut(cid) {
                c.src_in = inn;
                c.src_out = out;
            }
            self.p.pack();
            self.mode = PlayerMode::Project;
            self.toast("➕ Sélection ajoutée à la frise.", ToastKind::Success);
        }
    }

    // ---------- projects ----------

    pub fn request(&mut self, what: Pending) {
        if self.dirty && !(self.p.clips.is_empty() && self.p.media.is_empty()) {
            self.pending = Some(what);
        } else {
            self.run_pending(what);
        }
    }

    pub fn run_pending(&mut self, what: Pending) {
        match what {
            Pending::New => {
                self.reset_project(Project::new(self.p.format));
                self.path = None;
            }
            Pending::Open => {
                if let Some(p) = self.pending_open_path.take() {
                    self.open_path(p);
                    return;
                }
                if self.busy.iter().any(|b| b == "dialog") {
                    return;
                }
                self.busy.push("dialog".into());
                self.background(|| {
                    Bg::OpenPicked(rfd::FileDialog::new()
                        .set_title("Ouvrir un projet")
                        .add_filter("Projets Bobine ou Shotcut", &["bobine", "mlt", "MLT"])
                        .add_filter("Projet Bobine", &["bobine"])
                        .add_filter("Projet Shotcut / MLT", &["mlt", "MLT"])
                        .pick_file())
                });
            }
            Pending::Quit => {
                self.allow_close = true;
            }
        }
    }

    fn reset_project(&mut self, p: Project) {
        self.p = p;
        self.undo.clear();
        self.redo.clear();
        self.sel = None;
        self.t = 0.0;
        self.scroll = 0.0;
        self.playing = false;
        self.mode = PlayerMode::Project;
        self.src_media = None;
        self.thumbs.clear();
        self.thumb_tried.clear();
        self.store.images.clear();
        self.dirty = false;
        self.rev += 1;
        self.store.fps = self.p.fps;
    }

    pub fn open_path(&mut self, path: PathBuf) {
        if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("mlt")).unwrap_or(false) {
            match crate::mlt::import(&path) {
                Ok(rep) => {
                    self.reset_project(rep.project);
                    for m in self.p.media.clone() {
                        self.store.ensure_loaded(&m);
                    }
                    self.remember_recent(&path);
                    self.path = None;
                    self.dirty = true;
                    self.toast(format!("📂 Projet Shotcut importé : {}. Enregistrez-le pour le garder au format Bobine.", rep.notes.join(" · ")), ToastKind::Success);
                }
                Err(e) => self.toast(format!("⚠ Impossible d'importer ce projet Shotcut : {e}"), ToastKind::Warn),
            }
            return;
        }
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Project>(&s).map_err(|e| e.to_string())) {
            Ok(mut p) => {
                let found = crate::gather::relink(&mut p, &path);
                self.reset_project(p);
                if found > 0 {
                    self.dirty = true;
                    self.toast(format!("📁 {found} fichier{} retrouvé{} dans le dossier du projet (il a été déplacé).", if found > 1 { "s" } else { "" }, if found > 1 { "s" } else { "" }), ToastKind::Info);
                }
                let missing: Vec<String> = self
                    .p
                    .media
                    .iter()
                    .filter(|m| m.path.as_ref().map(|x| !std::path::Path::new(x).exists()).unwrap_or(false))
                    .map(|m| m.name.clone())
                    .collect();
                for m in self.p.media.clone() {
                    self.store.ensure_loaded(&m);
                }
                self.remember_recent(&path);
                self.path = Some(path);
                if missing.is_empty() {
                    self.toast("📂 Projet ouvert.", ToastKind::Success);
                } else {
                    self.toast(format!("⚠ Fichiers introuvables : {}", missing.join(", ")), ToastKind::Warn);
                }
            }
            Err(e) => self.toast(format!("⚠ Impossible d'ouvrir ce projet : {e}"), ToastKind::Warn),
        }
    }

    /// Recent projects that still exist, newest first.
    pub fn recent_projects(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        self.s.recent.iter().filter(|p| std::path::Path::new(p).exists() && seen.insert(p.as_str())).cloned().collect()
    }

    /// Open a recent project (after offering to save the current one).
    pub fn open_recent(&mut self, path: &str) {
        self.pending_open_path = Some(path.into());
        self.request(Pending::Open);
    }

    pub fn forget_recent(&mut self, path: &str) {
        self.s.recent.retain(|x| x != path);
        self.s.save();
    }

    fn remember_recent(&mut self, path: &std::path::Path) {
        let s = path.to_string_lossy().into_owned();
        self.s.recent.retain(|x| x != &s);
        self.s.recent.insert(0, s);
        self.s.recent.truncate(6);
        self.s.save();
    }

    pub fn save(&mut self, save_as: bool) -> bool {
        let first = self.path.is_none();
        let path = if save_as || self.path.is_none() {
            let name = format!("{}.bobine", if self.p.name.trim().is_empty() { "projet" } else { self.p.name.trim() });
            rfd::FileDialog::new().set_title("Enregistrer le projet").set_file_name(name).add_filter("Projet Bobine", &["bobine"]).save_file()
        } else {
            self.path.clone()
        };
        let Some(mut path) = path else { return false };
        if path.extension().is_none() {
            path.set_extension("bobine");
        }
        if self.path.is_none() || save_as {
            if let Some(stem) = path.file_stem() {
                self.p.name = stem.to_string_lossy().into_owned();
            }
        }
        match serde_json::to_string_pretty(&self.p).map_err(|e| e.to_string()).and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.dirty = false;
                self.remember_recent(&path);
                self.path = Some(path);
                self.toast("💾 Projet enregistré.", ToastKind::Success);
                if std::mem::take(&mut self.gather_after_save) || self.s.copy_imports && (save_as || first) {
                    self.gather_files(None);
                }
                true
            }
            Err(e) => {
                self.toast(format!("⚠ Enregistrement impossible : {e}"), ToastKind::Warn);
                false
            }
        }
    }

    pub fn start_project(&mut self, format: Format) {
        self.p.set_format(format);
        self.changed();
    }

    pub fn build_demo(&mut self) {
        let mut p = Project::new(Format::Landscape);
        p.name = "Exemple".into();
        self.reset_project(p);
        let blue = self.add_generated(MediaKind::Color);
        let orange = self.add_generated(MediaKind::Color);
        let pattern = self.add_generated(MediaKind::TestPattern);
        let mk = |app: &mut App, m: u64, len: f64| {
            let mut c = app.p.make_clip(m, MAIN_TRACK, 1000.0).unwrap();
            c.src_out = len;
            c
        };
        let mut c1 = mk(self, blue, 4.0);
        c1.fade_in = 1.0;
        self.p.insert_clip(c1);
        let mut c2 = mk(self, pattern, 4.0);
        c2.transition_len = 1.0;
        c2.look = Some("Rétro".into());
        c2.filters = look_filters("Rétro");
        self.p.insert_clip(c2);
        let mut c3 = mk(self, orange, 5.0);
        c3.transition_len = 1.0;
        c3.transition = TransitionKind::Wipe;
        c3.fade_out = 1.5;
        self.p.insert_clip(c3);
        let t1 = self.add_generated(MediaKind::Title);
        let mut tc = self.p.make_clip(t1, 1, 0.5).unwrap();
        tc.src_out = 4.5;
        tc.fade_in = 0.5;
        tc.fade_out = 0.5;
        tc.text = Some(TextStyle { text: "Mes vacances\nà la mer".into(), size: 0.12, ..Default::default() });
        let title_id = self.p.insert_clip(tc);
        let t2 = self.add_generated(MediaKind::Title);
        let mut tc2 = self.p.make_clip(t2, 1, 9.0).unwrap();
        tc2.src_out = 3.0;
        tc2.text = Some(TextStyle { text: "Fin".into(), pos: TextPos::Bottom, background: true, ..Default::default() });
        self.p.insert_clip(tc2);
        self.t = 2.0;
        self.sel = Some(title_id);
        self.dirty = false;
        self.rev += 1;
    }

    // ---------- per-frame logic ----------

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frames += 1;
        ctx.request_repaint();
        if self.shot_done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // Give background work (thumbnails, waveforms) a few more seconds to finish.
        let waiting = !self.busy.is_empty() && self.frames < 600;
        if !waiting && self.frames >= 120 && (self.frames - 120) % 60 == 0 {
            let done = self.shot_done.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for c in &img.pixels {
                    buf.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
                }
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Some(im) = RgbaImage::from_raw(w as u32, h as u32, buf) {
                    if im.save(&path).is_ok() {
                        done.store(true, Ordering::SeqCst);
                    }
                }
            });
        }
        if self.frames > 1500 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn handle_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.screenshot.is_none() && !self.allow_close && self.dirty && !self.p.clips.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn handle_dropped(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.import_paths(dropped);
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        if ctx.input_mut(|i| i.consume_shortcut(&cmd_shift(Key::Z))) || ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::Y))) {
            self.do_redo();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::Z))) {
            self.do_undo();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd_shift(Key::S))) {
            self.save(true);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::S))) {
            self.save(false);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::O))) {
            self.request(Pending::Open);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::I))) {
            self.import_dialog();
        }
        if !ctx.egui_wants_keyboard_input() && !self.thumb_open && ctx.input(|i| i.key_pressed(egui::Key::F11) || i.key_pressed(egui::Key::F) && i.modifiers.is_none()) {
            self.set_fullscreen(true);
            return;
        }
        // While the thumbnail editor is open, the film's keys are off (Suppr removes the chosen element).
        if self.thumb_open {
            if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
                self.thumb_delete_selected();
            }
            return;
        }
        if !ctx.egui_wants_keyboard_input() && ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::A))) {
            self.select_all();
        }
        if !ctx.egui_wants_keyboard_input() {
            // egui turns Ctrl+C / X / V into Copy / Cut / Paste events.
            let (copy, cut, paste) = ctx.input_mut(|i| {
                let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy)) || i.consume_shortcut(&cmd(Key::C));
                let cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut)) || i.consume_shortcut(&cmd(Key::X));
                let paste = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) || i.consume_shortcut(&cmd(Key::V));
                (copy, cut, paste)
            });
            if copy {
                self.copy_selected();
            }
            if cut {
                self.cut_selected();
            }
            if paste {
                self.paste();
            }
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::E))) {
            self.open_export();
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (space, s, del, left, right, up, down, home, end, m, i_key, o_key, comma, period, k, l, esc, plus, minus, shift) = ctx.input(|i| {
            (
                i.key_pressed(Key::Space),
                i.key_pressed(Key::S) && i.modifiers.is_none(),
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::End),
                i.key_pressed(Key::M) && i.modifiers.is_none(),
                i.key_pressed(Key::I) && i.modifiers.is_none(),
                i.key_pressed(Key::O) && i.modifiers.is_none(),
                i.key_pressed(Key::Comma),
                i.key_pressed(Key::Period),
                i.key_pressed(Key::K),
                i.key_pressed(Key::L) && i.modifiers.is_none(),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals),
                i.key_pressed(Key::Minus),
                i.modifiers.shift,
            )
        });
        if space {
            self.toggle_play();
        }
        if s && self.mode == PlayerMode::Project {
            self.split_at_playhead();
        }
        if del {
            self.delete_selected(!shift || !self.on(Feature::FreePlacement));
        }
        let fr = self.p.frame();
        let step = if shift { 5.0 } else { 1.0 };
        if left {
            self.seek(self.cur_time() - step);
        }
        if right {
            self.seek(self.cur_time() + step);
        }
        if self.on(Feature::Timecode) {
            if comma {
                self.seek(self.cur_time() - fr);
            }
            if period {
                self.seek(self.cur_time() + fr);
            }
            if k {
                self.playing = false;
            }
            if l && !self.playing {
                self.toggle_play();
            }
        }
        if up {
            self.jump_edit(false);
        }
        if down {
            self.jump_edit(true);
        }
        if home {
            self.seek(0.0);
        }
        if end {
            self.seek(self.total_time());
        }
        if m && self.on(Feature::Markers) {
            self.add_marker();
        }
        if self.mode == PlayerMode::Source {
            if i_key {
                self.src_in = self.src_t;
            }
            if o_key {
                self.src_out = Some(self.src_t);
            }
        }
        if plus {
            self.pps = (self.pps * 1.25).min(MAX_PPS);
        }
        if minus {
            self.pps = (self.pps / 1.25).max(MIN_PPS);
        }
        if esc {
            self.sel = None;
            self.sel_more.clear();
            self.export.open = false;
            self.show_help = false;
            self.show_tools = false;
        }
    }

    fn advance_playback(&mut self, ctx: &egui::Context) {
        if !self.playing {
            self.last_time = None;
            return;
        }
        let now = self.now;
        if let Some(prev) = self.last_time {
            let dt = (now - prev).min(0.25);
            let total = self.total_time();
            let mut nt = self.cur_time() + dt;
            let mut looped = false;
            // The picture follows the sound when there is sound.
            if let Some((pb, origin, _)) = &self.audio {
                if pb.waiting() {
                    nt = self.cur_time();
                } else if let Some(c) = pb.clock() {
                    nt = origin + c;
                }
            }
            if self.mode == PlayerMode::Source {
                if let Some(out) = self.src_out {
                    if nt >= out {
                        nt = if self.loop_play { self.src_in } else { out };
                        self.audio = None;
                        looped = self.loop_play;
                        if !self.loop_play {
                            self.playing = false;
                        }
                    }
                }
            }
            if nt >= total {
                if self.loop_play {
                    nt = 0.0;
                    self.audio = None;
                    looped = true;
                } else {
                    nt = total;
                    self.playing = false;
                }
            }
            self.seek(nt);
            self.last_play_t = if looped { -1.0 } else { self.cur_time() };
        }
        self.last_time = Some(now);
        ctx.request_repaint();
    }

    fn poll_jobs(&mut self) {
        let mut notes = Vec::new();
        let mut any_running = false;
        for j in &mut self.jobs {
            match j.status() {
                JobStatus::Running => any_running = true,
                st if !j.notified => {
                    j.notified = true;
                    notes.push((st, j.path.clone()));
                }
                _ => {}
            }
        }
        for (st, path) in notes {
            match st {
                JobStatus::Done => {
                    self.milestone(|m| m.exported += 1);
                    self.toast(format!("✅ Export terminé : {path}"), ToastKind::Success);
                }
                JobStatus::Failed(e) => self.toast(format!("⚠ L'export a échoué : {e}"), ToastKind::Warn),
                JobStatus::Cancelled => self.toast("Export annulé.", ToastKind::Info),
                JobStatus::Running => {}
            }
        }
        if any_running {
            // keep the progress moving
        }
    }

    fn check_suggestions(&mut self) {
        if self.suggestion.is_some() || self.s.suggestions_off || self.s.compact() || self.screenshot.is_some() {
            return;
        }
        for (i, sg) in SUGGESTIONS.iter().enumerate() {
            if self.s.dismissed.iter().any(|d| d == sg.id) || self.snoozed.contains(&sg.id) {
                continue;
            }
            if sg.features.iter().all(|f| self.s.enabled(*f)) {
                continue;
            }
            if (sg.ready)(&self.s.milestones) {
                self.suggestion = Some(i);
                break;
            }
        }
    }

    pub fn accept_suggestion(&mut self, i: usize) {
        let sg = &SUGGESTIONS[i];
        for f in sg.features {
            self.s.set_enabled(*f, true);
        }
        self.s.dismissed.push(sg.id.to_string());
        self.s.save();
        let names: Vec<&str> = sg.features.iter().map(|f| f.label()).collect();
        self.toast(format!("✅ Nouveaux outils : {}", names.join(", ")), ToastKind::Success);
        self.suggestion = None;
    }

    pub fn snooze_suggestion(&mut self, i: usize, forever: bool) {
        let sg = &SUGGESTIONS[i];
        if forever {
            self.s.dismissed.push(sg.id.to_string());
            self.s.save();
        } else {
            self.snoozed.push(sg.id);
        }
        self.suggestion = None;
    }

    /// Render the preview picture when something changed.
    pub fn update_preview(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        // Playing or dragging on the timeline: a lighter picture, quicker to make.
        let dragging = self.drag.is_some();
        let lively = self.playing || dragging;
        // As sharp as the player on screen (in real pixels), a bit lighter while playing and
        // lighter still while dragging.
        let screen = self.player_px.max(320.0);
        let long_side = if !(lively && self.pv.is_some()) {
            screen.clamp(640.0, 1920.0)
        } else if dragging {
            480.0
        } else {
            (screen * 0.75).clamp(480.0, 1280.0)
        };
        let (pw, ph) = preview_size(&self.p, self.mode, self.src_media.and_then(|id| self.p.media(id)), long_side);
        let t = self.cur_time();
        let fps = self.preview_fps();
        let frame_idx = (t * fps).floor() as i64;
        // While choosing the zoom's point, the selected clip is shown without its zoom.
        let picking = self.zoom_pick && self.mode == PlayerMode::Project && self.sel.and_then(|id| self.p.clip(id)).is_some_and(|c| !c.zooms.is_empty());
        // The picture numbers depend on the preview's rate: each rate has its own pictures.
        let key = ((self.rev * 2 + picking as u64) * 2 + self.s.smooth_preview as u64, frame_idx, self.mode == PlayerMode::Source, self.src_media, pw, ph);
        // Pictures made in the background since last time.
        if let Some(d) = self.pv.as_ref().and_then(|w| w.latest()) {
            let ci = egui::ColorImage::from_rgba_unmultiplied([d.img.width() as usize, d.img.height() as usize], d.img.as_raw());
            match &mut self.preview {
                Some(tex) => tex.set(ci, TextureOptions::LINEAR),
                None => self.preview = Some(ctx.load_texture("preview", ci, TextureOptions::LINEAR)),
            }
            self.last_frame = Some(d.img);
        }
        if self.last_key == Some(key) && (self.preview.is_some() || self.pv.is_some()) {
            return self.preview.clone();
        }
        self.last_key = Some(key);
        self.store.fps = fps;
        // The project to draw (the file preview is a small project holding just that file).
        let (project, t) = if self.mode == PlayerMode::Source {
            match self.src_media.and_then(|id| self.p.media(id)).cloned() {
                Some(m) => {
                    let mut tp = Project::new(self.p.format);
                    tp.width = pw;
                    tp.height = ph;
                    tp.fps = fps;
                    tp.media.push(m.clone());
                    if let Some(mut c) = tp.make_clip(m.id, MAIN_TRACK, 0.0) {
                        c.src_out = m.duration;
                        if m.kind == MediaKind::Title {
                            c.text = Some(TextStyle::default());
                        }
                        tp.clips.push(c);
                    }
                    (Some(Arc::new(tp)), t.min(m.duration - 1e-3).max(0.0))
                }
                None => (None, t),
            }
        } else {
            let fresh = self.pv_project.as_ref().filter(|(r, p)| *r == key.0 && p.fps == fps).map(|(_, p)| p.clone());
            let p = fresh.unwrap_or_else(|| {
                let mut copy = self.p.clone();
                copy.fps = fps;
                if picking {
                    if let Some(c) = self.sel.and_then(|id| copy.clip_mut(id)) {
                        c.zooms.clear();
                    }
                }
                let p = Arc::new(copy);
                self.pv_project = Some((key.0, p.clone()));
                p
            });
            (Some(p), t)
        };
        match (&self.pv, project) {
            (Some(w), Some(project)) => {
                w.request(crate::preview::Request { project, key, t, playing: self.playing, generation: self.media_gen });
            }
            (_, project) => {
                // Screenshot mode and tests: drawn right away.
                let text = self.store.text.clone();
                let img = match project {
                    Some(p) => render::render_frame(&p, t, pw, ph, &mut self.store, &text),
                    None => RgbaImage::new(pw, ph),
                };
                self.store.prune();
                let ci = egui::ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], img.as_raw());
                match &mut self.preview {
                    Some(tex) => tex.set(ci, TextureOptions::LINEAR),
                    None => self.preview = Some(ctx.load_texture("preview", ci, TextureOptions::LINEAR)),
                }
                self.last_frame = Some(Arc::new(img));
            }
        }
        self.preview.clone()
    }
}

impl App {
    /// Pictures per second of the preview: the project's, or twice it (up to 60) when "Fluide" is on.
    pub fn preview_fps(&self) -> f64 {
        let f = self.p.fps.max(1.0);
        if self.s.smooth_preview {
            (f * 2.0).min(60.0).max(f)
        } else {
            f
        }
    }

    /// Turn the smoother preview on or off (remembered for next time).
    pub fn set_smooth_preview(&mut self, on: bool) {
        self.s.smooth_preview = on;
        self.s.save();
        self.last_key = None;
        self.pv_project = None;
    }
}

/// The export choice "Son seulement".
pub const SOUND_ONLY: usize = 4;

impl App {
    pub fn open_export(&mut self) {
        if self.p.clips.is_empty() {
            self.toast("⬆ Placez d'abord au moins un fichier sur la frise.", ToastKind::Info);
            return;
        }
        self.export.open = true;
        self.export.settings.end = self.p.duration();
        self.apply_purpose(self.export.purpose);
    }

    pub fn apply_purpose(&mut self, i: usize) {
        self.export.purpose = i;
        if i == SOUND_ONLY {
            if media::tools().is_some() {
                if !self.export.settings.codec.audio_only() {
                    self.export.settings.codec = Codec::Mp3;
                }
                self.export.settings.audio_kbps = self.export.settings.audio_kbps.max(192);
                self.fix_export_extension();
                return;
            }
            self.export.purpose = 0;
            return self.apply_purpose(0);
        }
        if self.export.settings.codec.audio_only() {
            self.export.settings.codec = Codec::H264;
        }
        let (maxdim, crf) = match i {
            0 => (1920, 20),
            1 => (1280, 26),
            2 => (1080, 23),
            _ => (self.p.width.max(self.p.height), 16),
        };
        let s = maxdim as f32 / self.p.width.max(self.p.height) as f32;
        self.export.settings.width = ((self.p.width as f32 * s) as u32) & !1;
        self.export.settings.height = ((self.p.height as f32 * s) as u32) & !1;
        self.export.settings.crf = crf;
        self.export.settings.fps = self.p.fps;
        if media::tools().is_none() {
            self.export.settings.codec = Codec::PngSequence;
        }
        self.fix_export_extension();
    }

    pub fn fix_export_extension(&mut self) {
        let mut pb = PathBuf::from(&self.export.settings.path);
        let ext = self.export.settings.codec.extension();
        if ext.is_empty() {
            pb.set_extension("");
        } else {
            pb.set_extension(ext);
        }
        self.export.settings.path = pb.to_string_lossy().into_owned();
    }

    pub fn start_export(&mut self) {
        let mut s = self.export.settings.clone();
        if self.export.whole || !self.on(Feature::ExportAdvanced) {
            s.start = 0.0;
            s.end = self.p.duration();
        }
        if s.end <= s.start {
            self.toast("⚠ La plage à exporter est vide.", ToastKind::Warn);
            return;
        }
        if let Some(dir) = PathBuf::from(&s.path).parent() {
            if !dir.as_os_str().is_empty() && !dir.exists() {
                self.toast("⚠ Le dossier de destination n'existe pas.", ToastKind::Warn);
                return;
            }
        }
        let job = export::start(self.p.clone(), self.store.fork(), s, self.ctx_clone.clone().unwrap());
        self.jobs.push(job);
        self.export.open = false;
        self.toast("⏳ Export lancé : vous pouvez continuer à travailler pendant ce temps.", ToastKind::Info);
    }

    pub fn save_still(&mut self) {
        let Some(path) = rfd::FileDialog::new().set_title("Enregistrer l'image actuelle").set_file_name("image.png").add_filter("Image PNG", &["png"]).save_file() else {
            return;
        };
        let text = self.store.text.clone();
        let img = render::render_frame(&self.p, self.t, self.p.width, self.p.height, &mut self.store, &text);
        match img.save(&path) {
            Ok(()) => self.toast(format!("🖼 Image enregistrée : {}", path.display()), ToastKind::Success),
            Err(e) => self.toast(format!("⚠ {e}"), ToastKind::Warn),
        }
    }
}

/// Size of the preview picture, `long_side` pixels on its longest side (never more than the
/// film itself).
pub fn preview_size(p: &Project, mode: PlayerMode, m: Option<&Media>, long_side: f32) -> (u32, u32) {
    let (w, h) = match (mode, m) {
        (PlayerMode::Source, Some(m)) if m.width > 0 && m.height > 0 => (m.width, m.height),
        _ => (p.width, p.height),
    };
    let s = long_side.min(w.max(h) as f32) / w.max(h) as f32;
    (((w as f32 * s) as u32).max(2), ((h as f32 * s) as u32).max(2))
}

pub const LOOKS: [(&str, &str); 9] = [
    ("Original", "🔄"),
    ("Noir et blanc", "⚫"),
    ("Sépia", "🕑"),
    ("Vif", "🌈"),
    ("Doux", "☁"),
    ("Chaud", "☀"),
    ("Froid", "❄"),
    ("Rétro", "📼"),
    ("Nuit", "🌙"),
];

pub fn look_filters(name: &str) -> Vec<Filter> {
    let f = |k: FilterKind, v: f32| Filter { kind: k, enabled: true, value: v, keyframes: vec![] };
    use FilterKind::*;
    match name {
        "Noir et blanc" => vec![f(Grayscale, 1.0), f(Contrast, 1.1)],
        "Sépia" => vec![f(Sepia, 0.85)],
        "Vif" => vec![f(Saturation, 1.5), f(Contrast, 1.15)],
        "Doux" => vec![f(Contrast, 0.85), f(Brightness, 0.05), f(Saturation, 0.85)],
        "Chaud" => vec![f(Temperature, 0.55), f(Saturation, 1.1)],
        "Froid" => vec![f(Temperature, -0.55)],
        "Rétro" => vec![f(Sepia, 0.45), f(Vignette, 0.6), f(Contrast, 0.9)],
        "Nuit" => vec![f(Brightness, -0.2), f(Temperature, -0.5), f(Saturation, 0.7)],
        _ => vec![],
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [
        ("ui", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
        ("ui", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        ("ui", "/usr/share/fonts/noto/NotoSans-Regular.ttf"),
        ("ui", "C:\\Windows\\Fonts\\segoeui.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, name.to_owned());
            break;
        }
    }
    // The title / thumbnail fonts, so the font menu shows each name in its own look.
    for f in FontChoice::ALL {
        if let Some(bytes) = f.bytes() {
            fonts.font_data.insert(f.family().to_owned(), Arc::new(egui::FontData::from_static(bytes)));
            let mut list = vec![f.family().to_owned()];
            list.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
            fonts.families.insert(egui::FontFamily::Name(f.family().into()), list);
        }
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.global_style()).clone();
    use egui::{FontFamily::Proportional, FontId, TextStyle as TS};
    style.text_styles = [
        (TS::Heading, FontId::new(20.0, Proportional)),
        (TS::Body, FontId::new(14.5, Proportional)),
        (TS::Button, FontId::new(14.5, Proportional)),
        (TS::Small, FontId::new(12.0, Proportional)),
        (TS::Monospace, FontId::new(13.5, egui::FontFamily::Monospace)),
    ]
    .into();
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.slider_width = 170.0;
    style.spacing.interact_size.y = 26.0;
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.panel_fill = BG0;
    v.window_fill = BG1;
    v.extreme_bg_color = Color32::from_rgb(16, 17, 21);
    v.faint_bg_color = BG1;
    v.override_text_color = None;
    v.selection.bg_fill = Color32::from_rgb(52, 98, 170);
    v.selection.stroke = Stroke::new(1.0, BLUE);
    v.hyperlink_color = BLUE;
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.noninteractive.bg_fill = BG1;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(48, 52, 62));
    v.widgets.inactive.bg_fill = BG2;
    v.widgets.inactive.weak_bg_fill = BG2;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = BG3;
    v.widgets.hovered.weak_bg_fill = BG3;
    v.widgets.active.bg_fill = Color32::from_rgb(70, 76, 90);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(70, 76, 90);
    ctx.set_global_style(style);
    // Always dark, even when the computer is in light mode (else bold texts turn black).
    ctx.set_theme(egui::ThemePreference::Dark);
    // Dark window title bar too (Windows draws it white when the computer is in light mode).
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.layout_changed.is_some() {
            self.s.save();
        }
        crate::safety::end_session();
        // A downloaded update installs as Bobine closes (the package one only when asked: it needs the password).
        if let Some(crate::updater::UpdState::Ready { staged, .. }) = self.upd_state() {
            if self.update_now || crate::updater::install_kind() != crate::updater::InstallKind::LinuxPackage {
                if let Err(e) = crate::updater::apply(&staged, self.update_now) {
                    crate::safety::log(&format!("mise à jour non installée : {e}"));
                }
            }
        }
        if self.screenshot.is_none() && self.recovery.is_none() {
            crate::safety::clear_recovery();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.ctx_clone = Some(ctx.clone());
        self.now = ctx.input(|i| i.time);
        if self.sel.is_none() {
            self.sel_more.clear();
        } else {
            let (sel, p) = (self.sel, &self.p);
            self.sel_more.retain(|id| Some(*id) != sel && p.clip(*id).is_some());
        }
        self.handle_screenshot(&ctx);
        // Check pictures can show the thumbnail editor with a few elements.
        if self.screenshot.is_some() && self.frames == 2 && std::env::var_os("BOBINE_SHOT_THUMBNAIL").is_some() {
            self.open_thumbnail();
            if let Some(doc) = self.p.thumbnail.as_mut() {
                let t = doc.add(crate::thumb::ThumbKind::Text);
                if let Some(it) = doc.item_mut(t) {
                    it.text = "MES VACANCES 🔥".into();
                }
                let e = doc.add(crate::thumb::ThumbKind::Emoji);
                if let Some(it) = doc.item_mut(e) {
                    it.text = "😎".into();
                }
                let a = doc.add(crate::thumb::ThumbKind::Arrow);
                let r = doc.add(crate::thumb::ThumbKind::Rect);
                if let Some(it) = doc.item_mut(r) {
                    it.a = [0.0, 0.72];
                    it.b = [1.0, 1.0];
                    it.fill = Some([0, 0, 0, 150]);
                    it.width = 0.0;
                }
                doc.add(crate::thumb::ThumbKind::Ellipse);
                let _ = a;
                self.thumb_sel = Some(if std::env::var_os("BOBINE_SHOT_THUMBNAIL_TEXT").is_some() { t } else { r });
                if std::env::var_os("BOBINE_SHOT_THUMBNAIL_TEXT").is_some() {
                    self.emoji_open = Some("thumb_text");
                }
            }
        }
        self.handle_close(&ctx);
        self.autosave(&ctx);
        self.poll_background(&ctx);
        self.poll_recording(&ctx);
        self.handle_dropped(&ctx);
        if self.fullscreen {
            self.fullscreen_keys(&ctx);
        } else {
            self.handle_keys(&ctx);
        }
        self.sync_audio();
        if let Some((_, pb, _)) = &self.listen {
            if pb.finished() {
                self.listen = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        self.advance_playback(&ctx);
        self.film.poll(&ctx);
        self.poll_jobs();
        self.poll_ffmpeg_install();
        self.poll_update();
        self.poll_transcription();
        self.watch_title_defaults(&ctx);
        self.check_suggestions();
        if self.jobs.iter().any(|j| j.status() == JobStatus::Running) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        self.toasts.retain(|t| t.until > self.now);
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        if self.fullscreen {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::BLACK)).show(ui, |ui| self.fullscreen_view(ui));
            self.overlays(&ctx);
            return;
        }
        egui::Panel::top("top")
            .frame(egui::Frame::new().fill(BG1).inner_margin(Margin::symmetric(12, 8)))
            .show(ui, |ui| self.top_bar(ui));
        if self.s.show_guide && !self.s.compact() {
            egui::Panel::top("guide")
                .frame(egui::Frame::new().fill(BG0).inner_margin(Margin::symmetric(12, 6)))
                .show(ui, |ui| self.guide(ui));
        }
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(BG1).inner_margin(Margin::symmetric(12, 4)))
            .show(ui, |ui| self.status_bar(ui));
        // The player always keeps room: side panels and the timeline cannot swallow it.
        const PLAYER_MIN_W: f32 = 420.0;
        const PLAYER_MIN_H: f32 = 300.0;
        const LEFT_MIN: f32 = 230.0;
        const RIGHT_MIN: f32 = 280.0;
        let timeline_max = (ui.available_height() - PLAYER_MIN_H).max(190.0);
        let saved = self.s.panels.unwrap_or([290.0, 340.0, 300.0]);
        let tl = egui::Panel::bottom("timeline")
            .resizable(true)
            .default_size(saved[2])
            .min_size(190.0)
            .max_size(timeline_max)
            .frame(egui::Frame::new().fill(BG0).inner_margin(Margin::symmetric(8, 6)))
            .show(ui, |ui| self.timeline(ui));
        let total_w = ui.available_width();
        let left_max = (total_w - PLAYER_MIN_W - self.right_w.max(RIGHT_MIN)).max(LEFT_MIN);
        let left = egui::Panel::left("bin")
            .resizable(true)
            .default_size(saved[0])
            .min_size(LEFT_MIN)
            .max_size(left_max)
            .frame(egui::Frame::new().fill(BG0).inner_margin(Margin::same(10)))
            .show(ui, |ui| self.bin(ui));
        let right_max = (total_w - left.response.rect.width() - PLAYER_MIN_W).max(RIGHT_MIN);
        let right = egui::Panel::right("props")
            .resizable(true)
            .default_size(saved[1])
            .min_size(RIGHT_MIN)
            .max_size(right_max)
            .frame(egui::Frame::new().fill(BG0).inner_margin(Margin::same(10)))
            .show(ui, |ui| self.right_panel(ui));
        self.right_w = right.response.rect.width();
        self.remember_layout(&ctx, [left.response.rect.width(), self.right_w, tl.response.rect.height()]);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(18, 19, 23)).inner_margin(Margin::same(10)))
            .show(ui, |ui| self.player(ui));

        self.windows(&ctx);
        self.overlays(&ctx);
    }
}

