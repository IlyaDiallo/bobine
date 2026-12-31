//! Experience levels, the tools each level shows, and the gentle suggestions that unlock more.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Debug)]
pub enum Level {
    Beginner,
    Intermediate,
    Expert,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Beginner, Level::Intermediate, Level::Expert];
    pub fn label(self) -> &'static str {
        match self {
            Level::Beginner => "Débutant",
            Level::Intermediate => "Intermédiaire",
            Level::Expert => "Expert",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Level::Beginner => "🌱",
            Level::Intermediate => "🌿",
            Level::Expert => "🌳",
        }
    }
    pub fn describe(self) -> &'static str {
        match self {
            Level::Beginner => "L'essentiel : importer, placer, couper, ajouter un titre, un style et exporter.",
            Level::Intermediate => "Ajoute les filtres, les transitions, la vitesse, les marqueurs et plusieurs pistes.",
            Level::Expert => "Tout : images clés, taille et position, historique, analyse de l'image, export détaillé.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub enum Feature {
    Looks,
    Titles,
    Fades,
    Filters,
    Transitions,
    Speed,
    SourceTrim,
    Markers,
    MultiTrack,
    FreePlacement,
    Keyframes,
    Transform,
    TrackControls,
    History,
    Jobs,
    Scopes,
    Timecode,
    ExportAdvanced,
    Thumbnail,
    Voice,
    ZoomIn,
    SilenceCut,
    Transcribe,
}

impl Feature {
    pub const ALL: [Feature; 23] = [
        Feature::Looks,
        Feature::Titles,
        Feature::Fades,
        Feature::Filters,
        Feature::Transitions,
        Feature::Speed,
        Feature::SourceTrim,
        Feature::Markers,
        Feature::MultiTrack,
        Feature::FreePlacement,
        Feature::Keyframes,
        Feature::Transform,
        Feature::TrackControls,
        Feature::History,
        Feature::Jobs,
        Feature::Scopes,
        Feature::Timecode,
        Feature::ExportAdvanced,
        Feature::Thumbnail,
        Feature::Voice,
        Feature::ZoomIn,
        Feature::SilenceCut,
        Feature::Transcribe,
    ];

    pub fn level(self) -> Level {
        use Feature::*;
        match self {
            Looks | Titles | Fades => Level::Beginner,
            Filters | Transitions | Speed | SourceTrim | Markers | MultiTrack | FreePlacement | Thumbnail | Voice | ZoomIn | SilenceCut | Transcribe => Level::Intermediate,
            _ => Level::Expert,
        }
    }

    pub fn label(self) -> &'static str {
        use Feature::*;
        match self {
            Looks => "Styles en un clic",
            Titles => "Titres et textes",
            Fades => "Fondus d'ouverture et de fermeture",
            Filters => "Filtres",
            Transitions => "Transitions entre clips",
            Speed => "Vitesse (ralenti, accéléré)",
            SourceTrim => "Aperçu source avec points d'entrée / sortie",
            Markers => "Marqueurs sur la frise",
            MultiTrack => "Pistes supplémentaires",
            FreePlacement => "Placement libre (désactiver l'aimant)",
            Keyframes => "Images clés (animation des réglages)",
            Transform => "Taille, position et rotation",
            TrackControls => "Verrouiller / masquer / couper le son des pistes",
            History => "Historique des actions",
            Jobs => "Liste des exports en cours",
            Scopes => "Analyse de l'image (histogramme)",
            Timecode => "Affichage image par image",
            ExportAdvanced => "Réglages d'export détaillés",
            Thumbnail => "Vignette de la vidéo",
            Voice => "Voix plus grave ou plus aiguë",
            ZoomIn => "Zoom progressif",
            SilenceCut => "Couper les blancs",
            Transcribe => "Sous-titres automatiques",
        }
    }

    pub fn icon(self) -> &'static str {
        use Feature::*;
        match self {
            Looks => "✨",
            Titles => "🔤",
            Fades => "🌗",
            Filters => "🔆",
            Transitions => "🔀",
            Speed => "⏩",
            SourceTrim => "🎯",
            Markers => "🚩",
            MultiTrack => "☰",
            FreePlacement => "📎",
            Keyframes => "♦",
            Transform => "📐",
            TrackControls => "🔒",
            History => "🕘",
            Jobs => "📋",
            Scopes => "📊",
            Timecode => "⏱",
            ExportAdvanced => "⚙",
            Thumbnail => "🖼",
            Voice => "🎤",
            ZoomIn => "🔍",
            SilenceCut => "✂",
            Transcribe => "💬",
        }
    }

    pub fn describe(self) -> &'static str {
        use Feature::*;
        match self {
            Looks => "Donnez une ambiance à un clip (noir et blanc, chaud, rétro…) d'un seul clic.",
            Titles => "Ajoutez un texte par-dessus la vidéo.",
            Fades => "Faites apparaître ou disparaître un clip en douceur.",
            Filters => "Réglez finement la lumière, les couleurs, le flou…",
            Transitions => "Enchaînez deux clips en fondu ou avec un volet.",
            Speed => "Accélérez ou ralentissez un clip.",
            SourceTrim => "Choisissez le début et la fin d'un fichier avant de le placer.",
            Markers => "Posez des repères (touche M) pour vous retrouver.",
            MultiTrack => "Superposez plusieurs vidéos, images et sons.",
            FreePlacement => "Placez les clips où vous voulez, en laissant des espaces.",
            Keyframes => "Faites évoluer un réglage dans le temps (zoom progressif…).",
            Transform => "Recadrez, déplacez, faites tourner l'image.",
            TrackControls => "Protégez une piste, cachez-la ou coupez son son.",
            History => "Revenez à n'importe quelle étape de votre travail.",
            Jobs => "Suivez et annulez les exports en arrière-plan.",
            Scopes => "Vérifiez l'exposition avec un histogramme.",
            Timecode => "Temps au format hh:mm:ss:images et déplacement image par image.",
            ExportAdvanced => "Choisissez codec, débit, résolution et cadence.",
            Thumbnail => "Créez l'image d'aperçu de la vidéo (16:9) : fond, textes, images, flèches et formes.",
            Voice => "Changez la hauteur d'une voix sans changer sa vitesse, si possible sans toucher au reste du son.",
            ZoomIn => "Zoomez en douceur sur un point de l'image (un visage…) pendant un passage du clip.",
            SilenceCut => "Retirez d'un coup les passages sans son (silences, hésitations) d'une vidéo ou d'un son.",
            Transcribe => "Écrivez automatiquement ce qui est dit, en titres placés au bon moment.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct WindowState {
    /// Inside size (logical points).
    pub size: [f32; 2],
    /// Top left corner on the screen, when the system tells it (not under Wayland).
    pub pos: Option<[f32; 2]>,
    pub maximized: bool,
}

impl WindowState {
    /// Something sensible to open with (a screen unplugged since, a tiny window…).
    pub fn usable(&self) -> Option<WindowState> {
        let ok = |v: f32| v.is_finite();
        if !self.size.iter().all(|v| ok(*v)) {
            return None;
        }
        let size = [self.size[0].clamp(980.0, 8000.0), self.size[1].clamp(620.0, 5000.0)];
        let pos = self.pos.filter(|p| p.iter().all(|v| ok(*v) && *v > -200.0 && *v < 10000.0));
        Some(WindowState { size, pos, maximized: self.maximized })
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Milestones {
    pub imported: u32,
    pub placed: u32,
    pub cuts: u32,
    pub titles: u32,
    pub looks: u32,
    pub filters: u32,
    pub played: u32,
    pub exported: u32,
    pub transitions: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub level: Level,
    pub overrides: Vec<(Feature, bool)>,
    pub milestones: Milestones,
    pub dismissed: Vec<String>,
    pub show_guide: bool,
    pub recent: Vec<String>,
    #[serde(default)]
    pub suggestions_off: bool,
    #[serde(default)]
    pub bin_sort: BinSort,
    #[serde(default)]
    pub bin_filter: BinFilter,
    /// "Toutes les pistes": cut every track together and select what lines up on other tracks.
    #[serde(default = "yes")]
    pub all_tracks: bool,
    /// « Couper les blancs »: remove the same moments from the other tracks too.
    #[serde(default = "yes")]
    pub silence_all_tracks: bool,
    /// Smoother preview: twice the project's frame rate (up to 60), when the computer keeps up.
    #[serde(default)]
    pub smooth_preview: bool,
    /// "Interface compacte": fewer general hints, icon buttons. None = on at the Expert level only.
    #[serde(default)]
    pub compact_ui: Option<bool>,
    /// The library folder (files shared by all projects); None = the default one.
    #[serde(default)]
    pub library_dir: Option<String>,
    /// Look for a new version once a day, download it and install it when Bobine closes.
    #[serde(default = "yes")]
    pub auto_update: bool,
    /// When updates were last looked for (seconds since 1970).
    #[serde(default)]
    pub last_update_check: u64,
    /// Settings of the last title changed: new titles start with them (text excepted).
    #[serde(default)]
    pub title_defaults: Option<TitleDefaults>,
    /// Reopen the last project when Bobine starts.
    #[serde(default)]
    pub reopen_last: bool,
    /// Copy the files added into the project's folder.
    #[serde(default)]
    pub copy_imports: bool,
    /// The window as it was left (size, position, maximized) — never the full screen.
    #[serde(default)]
    pub window: Option<WindowState>,
    /// Widths of « Mes fichiers » and the settings panel, height of the timeline.
    #[serde(default)]
    pub panels: Option<[f32; 3]>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleDefaults {
    /// Font, size, colours, shadow, banner and position (the text itself is left empty).
    pub style: crate::model::TextStyle,
    pub fade_in: f64,
    pub fade_out: f64,
}

impl TitleDefaults {
    pub fn of(c: &crate::model::Clip) -> Option<TitleDefaults> {
        let mut style = c.text.clone()?;
        style.text.clear();
        Some(TitleDefaults { style, fade_in: c.fade_in, fade_out: c.fade_out })
    }
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum BinSort {
    #[default]
    NewestFirst,
    OldestFirst,
    LastImported,
    NameAz,
    NameZa,
}

/// Which files "Mes fichiers" shows.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum BinFilter {
    #[default]
    All,
    Videos,
    Sounds,
    Others,
}

impl BinFilter {
    pub const ALL: [BinFilter; 4] = [BinFilter::All, BinFilter::Videos, BinFilter::Sounds, BinFilter::Others];
    pub fn label(self) -> &'static str {
        match self {
            BinFilter::All => "Tout",
            BinFilter::Videos => "🎞 Vidéos",
            BinFilter::Sounds => "🎵 Sons",
            BinFilter::Others => "🖼 Autres",
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            BinFilter::All => "Montrer tous les fichiers",
            BinFilter::Videos => "Montrer seulement les vidéos",
            BinFilter::Sounds => "Montrer seulement les sons (musiques, voix, enregistrements)",
            BinFilter::Others => "Montrer les photos, animations, fonds de couleur et mires",
        }
    }
    pub fn keeps(self, kind: crate::model::MediaKind) -> bool {
        use crate::model::MediaKind;
        match self {
            BinFilter::All => true,
            BinFilter::Videos => kind == MediaKind::Video,
            BinFilter::Sounds => kind == MediaKind::Audio,
            BinFilter::Others => !matches!(kind, MediaKind::Video | MediaKind::Audio),
        }
    }
}

impl BinSort {
    pub const ALL: [BinSort; 5] = [BinSort::NewestFirst, BinSort::OldestFirst, BinSort::LastImported, BinSort::NameAz, BinSort::NameZa];
    pub fn label(self) -> &'static str {
        match self {
            BinSort::NewestFirst => "Plus récents d'abord",
            BinSort::OldestFirst => "Plus anciens d'abord",
            BinSort::LastImported => "Derniers importés d'abord",
            BinSort::NameAz => "Nom, de A à Z",
            BinSort::NameZa => "Nom, de Z à A",
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            level: Level::Beginner,
            overrides: Vec::new(),
            milestones: Milestones::default(),
            dismissed: Vec::new(),
            show_guide: true,
            recent: Vec::new(),
            suggestions_off: false,
            bin_sort: BinSort::NewestFirst,
            bin_filter: BinFilter::All,
            all_tracks: true,
            silence_all_tracks: true,
            smooth_preview: false,
            compact_ui: None,
            library_dir: None,
            auto_update: true,
            last_update_check: 0,
            title_defaults: None,
            reopen_last: false,
            copy_imports: false,
            window: None,
            panels: None,
        }
    }
}

impl Settings {
    /// Compact interface: chosen in ⚙ Outils, otherwise on at the Expert level.
    pub fn compact(&self) -> bool {
        self.compact_ui.unwrap_or(self.level == Level::Expert)
    }

    pub fn enabled(&self, f: Feature) -> bool {
        if let Some((_, on)) = self.overrides.iter().find(|(x, _)| *x == f) {
            return *on;
        }
        self.level >= f.level()
    }

    pub fn set_enabled(&mut self, f: Feature, on: bool) {
        self.overrides.retain(|(x, _)| *x != f);
        if on != (self.level >= f.level()) {
            self.overrides.push((f, on));
        }
    }

    pub fn set_level(&mut self, level: Level) {
        self.level = level;
        // Keep only the personal choices that still differ from the new level.
        let level = self.level;
        self.overrides.retain(|(f, on)| *on != (level >= f.level()));
    }

    fn path() -> Option<PathBuf> {
        Self::path_for(cfg!(windows), |k| std::env::var_os(k))
    }

    /// Where the settings file lives, from the environment (Windows has no HOME: the settings
    /// go to the person's roaming application folder).
    pub fn path_for(windows: bool, env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
        if let Some(base) = env("XDG_CONFIG_HOME") {
            return Some(PathBuf::from(base).join("bobine").join("settings.json"));
        }
        if windows {
            if let Some(d) = env("APPDATA").or_else(|| env("LOCALAPPDATA")) {
                return Some(PathBuf::from(d).join("Bobine").join("settings.json"));
            }
        }
        let home = env("HOME").or_else(|| env("USERPROFILE"))?;
        Some(PathBuf::from(home).join(".config").join("bobine").join("settings.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(p, s);
            }
        }
    }
}

pub struct Suggestion {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub features: &'static [Feature],
    pub ready: fn(&Milestones) -> bool,
}

pub const SUGGESTIONS: [Suggestion; 5] = [
    Suggestion {
        id: "filters",
        title: "Vous maîtrisez la coupe 👏",
        text: "Envie d'aller plus loin ? Activez les filtres et les transitions pour soigner vos enchaînements.",
        features: &[Feature::Filters, Feature::Transitions],
        ready: |m| m.cuts >= 2 && m.placed >= 2,
    },
    Suggestion {
        id: "tracks",
        title: "Bravo pour vos titres !",
        text: "Activez les pistes supplémentaires et les marqueurs pour superposer images, logos et sons.",
        features: &[Feature::MultiTrack, Feature::Markers],
        ready: |m| m.titles >= 2 || (m.titles >= 1 && m.placed >= 4),
    },
    Suggestion {
        id: "speed",
        title: "Vous aimez les effets ✨",
        text: "Essayez la vitesse (ralenti / accéléré) et le choix précis du début et de la fin de chaque fichier.",
        features: &[Feature::Speed, Feature::SourceTrim],
        ready: |m| m.filters + m.looks >= 3,
    },
    Suggestion {
        id: "keyframes",
        title: "Prêt pour l'animation ?",
        text: "Les images clés et les réglages de taille / position permettent par exemple un zoom progressif.",
        features: &[Feature::Keyframes, Feature::Transform],
        ready: |m| m.filters >= 4 && m.transitions >= 1,
    },
    Suggestion {
        id: "export",
        title: "Première vidéo exportée 🎉",
        text: "Voulez-vous choisir vous-même la qualité, le format et suivre vos exports ?",
        features: &[Feature::ExportAdvanced, Feature::Jobs],
        ready: |m| m.exported >= 1,
    },
];
