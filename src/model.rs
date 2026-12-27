//! Project data: media, tracks, clips, filters, markers and the editing operations.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
    Color,
    Title,
    TestPattern,
    /// A vector animation (Glaxnimate ".rawr"), drawn by Bobine itself; it loops.
    Animation,
}

impl MediaKind {
    pub fn icon(self) -> &'static str {
        match self {
            MediaKind::Video => "🎞",
            MediaKind::Audio => "🎵",
            MediaKind::Image => "🖼",
            MediaKind::Color => "🎨",
            MediaKind::Title => "🔤",
            MediaKind::TestPattern => "📺",
            MediaKind::Animation => "✨",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            MediaKind::Video => "Vidéo",
            MediaKind::Audio => "Son",
            MediaKind::Image => "Photo",
            MediaKind::Color => "Couleur",
            MediaKind::Title => "Titre",
            MediaKind::TestPattern => "Mire",
            MediaKind::Animation => "Animation",
        }
    }
    /// Media that can be stretched to any length.
    pub fn infinite(self) -> bool {
        matches!(
            self,
            MediaKind::Image | MediaKind::Color | MediaKind::Title | MediaKind::TestPattern | MediaKind::Animation
        )
    }
    pub fn is_visual(self) -> bool {
        !matches!(self, MediaKind::Audio)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    pub id: u64,
    pub name: String,
    pub path: Option<String>,
    pub kind: MediaKind,
    pub duration: f64,
    pub duration_known: bool,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
    pub color: [u8; 4],
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum TrackKind {
    Video,
    Audio,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    pub kind: TrackKind,
    pub muted: bool,
    pub hidden: bool,
    pub locked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum TransitionKind {
    Dissolve,
    Wipe,
    DipToBlack,
}

impl TransitionKind {
    pub const ALL: [TransitionKind; 3] = [
        TransitionKind::Dissolve,
        TransitionKind::Wipe,
        TransitionKind::DipToBlack,
    ];
    pub fn label(self) -> &'static str {
        match self {
            TransitionKind::Dissolve => "Fondu enchaîné",
            TransitionKind::Wipe => "Volet de gauche à droite",
            TransitionKind::DipToBlack => "Passage par le noir",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum FilterKind {
    Brightness,
    Contrast,
    Saturation,
    Grayscale,
    Sepia,
    Invert,
    Temperature,
    Vignette,
    Blur,
    Opacity,
    Zoom,
    PositionX,
    PositionY,
    Rotation,
    Mirror,
    Shake,
}

pub struct FilterInfo {
    pub label: &'static str,
    pub help: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub neutral: f32,
    pub suffix: &'static str,
    pub category: &'static str,
}

impl FilterKind {
    pub const COLOR: [FilterKind; 8] = [
        FilterKind::Brightness,
        FilterKind::Contrast,
        FilterKind::Saturation,
        FilterKind::Grayscale,
        FilterKind::Sepia,
        FilterKind::Temperature,
        FilterKind::Invert,
        FilterKind::Vignette,
    ];
    pub const OTHER: [FilterKind; 3] = [FilterKind::Blur, FilterKind::Opacity, FilterKind::Shake];
    pub const TRANSFORM: [FilterKind; 5] = [
        FilterKind::Zoom,
        FilterKind::PositionX,
        FilterKind::PositionY,
        FilterKind::Rotation,
        FilterKind::Mirror,
    ];

    pub fn info(self) -> FilterInfo {
        let f = |label, help, min, max, default, neutral, suffix, category| FilterInfo {
            label,
            help,
            min,
            max,
            default,
            neutral,
            suffix,
            category,
        };
        match self {
            FilterKind::Brightness => f("Luminosité", "Éclaircit ou assombrit l'image.", -1.0, 1.0, 0.15, 0.0, "", "Couleurs"),
            FilterKind::Contrast => f("Contraste", "Écarte ou rapproche les clairs et les sombres.", 0.0, 2.0, 1.25, 1.0, "×", "Couleurs"),
            FilterKind::Saturation => f("Saturation", "Couleurs plus vives (>1) ou plus ternes (<1).", 0.0, 2.0, 1.4, 1.0, "×", "Couleurs"),
            FilterKind::Grayscale => f("Noir et blanc", "Retire les couleurs.", 0.0, 1.0, 1.0, 0.0, "", "Couleurs"),
            FilterKind::Sepia => f("Sépia", "Teinte brune d'une vieille photo.", 0.0, 1.0, 0.8, 0.0, "", "Couleurs"),
            FilterKind::Temperature => f("Température", "Plus chaud (orange) ou plus froid (bleu).", -1.0, 1.0, 0.5, 0.0, "", "Couleurs"),
            FilterKind::Invert => f("Négatif", "Inverse les couleurs.", 0.0, 1.0, 1.0, 0.0, "", "Couleurs"),
            FilterKind::Vignette => f("Vignettage", "Assombrit les bords de l'image.", 0.0, 1.0, 0.6, 0.0, "", "Couleurs"),
            FilterKind::Blur => f("Flou", "Rend l'image floue.", 0.0, 20.0, 4.0, 0.0, " px", "Effets"),
            FilterKind::Opacity => f("Opacité", "Rend le clip transparent pour voir la piste en dessous.", 0.0, 1.0, 0.7, 1.0, "", "Effets"),
            FilterKind::Zoom => f("Taille", "Agrandit ou réduit l'image.", 0.1, 4.0, 1.2, 1.0, "×", "Taille et position"),
            FilterKind::PositionX => f("Position horizontale", "Décale l'image vers la gauche ou la droite.", -1.0, 1.0, 0.0, 0.0, "", "Taille et position"),
            FilterKind::PositionY => f("Position verticale", "Décale l'image vers le haut ou le bas.", -1.0, 1.0, 0.0, 0.0, "", "Taille et position"),
            FilterKind::Rotation => f("Rotation", "Fait tourner l'image.", -180.0, 180.0, 10.0, 0.0, "°", "Taille et position"),
            FilterKind::Mirror => f("Miroir", "Retourne l'image horizontalement.", 0.0, 1.0, 1.0, 0.0, "", "Taille et position"),
            FilterKind::Shake => f("Tremblement", "Fait trembler l'image, comme une caméra tenue à la main (faible) ou un choc (fort).", 0.0, 1.0, 0.4, 0.0, "", "Effets"),
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    pub kind: FilterKind,
    pub enabled: bool,
    pub value: f32,
    /// (time inside the clip in seconds, value), sorted by time.
    #[serde(default)]
    pub keyframes: Vec<(f64, f32)>,
}

impl Filter {
    pub fn new(kind: FilterKind) -> Self {
        Filter {
            kind,
            enabled: true,
            value: kind.info().default,
            keyframes: Vec::new(),
        }
    }
    pub fn value_at(&self, local_t: f64) -> f32 {
        if self.keyframes.is_empty() {
            return self.value;
        }
        let k = &self.keyframes;
        if local_t <= k[0].0 {
            return k[0].1;
        }
        for w in k.windows(2) {
            if local_t <= w[1].0 {
                let span = (w[1].0 - w[0].0).max(1e-6);
                let a = ((local_t - w[0].0) / span) as f32;
                return w[0].1 + (w[1].1 - w[0].1) * a;
            }
        }
        k[k.len() - 1].1
    }
    pub fn set_keyframe(&mut self, t: f64, v: f32, tolerance: f64) {
        if let Some(k) = self.keyframes.iter_mut().find(|k| (k.0 - t).abs() <= tolerance) {
            k.1 = v;
        } else {
            self.keyframes.push((t, v));
            self.keyframes.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum TextPos {
    Top,
    Center,
    Bottom,
    BottomLeft,
}

impl TextPos {
    pub const ALL: [TextPos; 4] = [TextPos::Top, TextPos::Center, TextPos::Bottom, TextPos::BottomLeft];
    pub fn label(self) -> &'static str {
        match self {
            TextPos::Top => "En haut",
            TextPos::Center => "Au centre",
            TextPos::Bottom => "En bas",
            TextPos::BottomLeft => "En bas à gauche",
        }
    }
}

/// Fonts for titles and thumbnails. All but "Classique" are bundled (free licences, see README).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum FontChoice {
    #[default]
    Classique,
    Affiche,
    Etroite,
    Bd,
    Feutre,
    Elegante,
}

impl FontChoice {
    pub const ALL: [FontChoice; 6] = [FontChoice::Classique, FontChoice::Affiche, FontChoice::Etroite, FontChoice::Bd, FontChoice::Feutre, FontChoice::Elegante];
    pub fn label(self) -> &'static str {
        match self {
            FontChoice::Classique => "Classique",
            FontChoice::Affiche => "Affiche",
            FontChoice::Etroite => "Étroite",
            FontChoice::Bd => "Bande dessinée",
            FontChoice::Feutre => "Feutre",
            FontChoice::Elegante => "Élégante",
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            FontChoice::Classique => "Simple et très lisible",
            FontChoice::Affiche => "Grosses lettres serrées, idéale pour les vignettes",
            FontChoice::Etroite => "Fine et haute, tout en majuscules",
            FontChoice::Bd => "Comme dans une bulle de bande dessinée",
            FontChoice::Feutre => "Écrit à la main au gros feutre",
            FontChoice::Elegante => "Lettres attachées",
        }
    }
    /// Name used for the font in the interface.
    pub fn family(self) -> &'static str {
        match self {
            FontChoice::Classique => "classique",
            FontChoice::Affiche => "Anton",
            FontChoice::Etroite => "Bebas Neue",
            FontChoice::Bd => "Bangers",
            FontChoice::Feutre => "Permanent Marker",
            FontChoice::Elegante => "Lobster",
        }
    }
    pub fn bytes(self) -> Option<&'static [u8]> {
        Some(match self {
            FontChoice::Classique => return None,
            FontChoice::Affiche => include_bytes!("../assets/fonts/anton-Anton-Regular.ttf"),
            FontChoice::Etroite => include_bytes!("../assets/fonts/bebasneue-BebasNeue-Regular.ttf"),
            FontChoice::Bd => include_bytes!("../assets/fonts/bangers-Bangers-Regular.ttf"),
            FontChoice::Feutre => include_bytes!("../assets/fonts/permanentmarker-PermanentMarker-Regular.ttf"),
            FontChoice::Elegante => include_bytes!("../assets/fonts/lobster-Lobster-Regular.ttf"),
        })
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub text: String,
    #[serde(default)]
    pub font: FontChoice,
    /// Height of a line as a fraction of the picture height.
    pub size: f32,
    pub color: [u8; 4],
    pub background: bool,
    pub bg_color: [u8; 4],
    pub shadow: bool,
    pub pos: TextPos,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            text: "Mon titre".into(),
            font: FontChoice::Classique,
            size: 0.10,
            color: [255, 255, 255, 255],
            background: false,
            bg_color: [0, 0, 0, 160],
            shadow: true,
            pos: TextPos::Center,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: u64,
    pub media: u64,
    pub track: usize,
    pub start: f64,
    pub src_in: f64,
    pub src_out: f64,
    pub speed: f64,
    pub volume: f32,
    pub muted: bool,
    pub fade_in: f64,
    pub fade_out: f64,
    pub transition: TransitionKind,
    /// In magnetic mode: how much this clip overlaps the previous one.
    pub transition_len: f64,
    pub filters: Vec<Filter>,
    pub text: Option<TextStyle>,
    #[serde(default)]
    pub look: Option<String>,
    /// Voice pitch, in semitones (+ higher, − lower), without changing the speed.
    #[serde(default)]
    pub pitch: f32,
    /// Change the pitch of the voice only (approximately), leaving the rest of the sound as it is.
    #[serde(default)]
    pub pitch_voice_only: bool,
    /// Progressive zooms towards points of the picture, one after the other.
    #[serde(default, alias = "zoom", deserialize_with = "zoom_list")]
    pub zooms: Vec<ZoomMove>,
}

/// Reads the zooms of a project: a list, or the single zoom of projects saved by 0.4.4.
fn zoom_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ZoomMove>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    match v {
        serde_json::Value::Null => Ok(Vec::new()),
        serde_json::Value::Array(_) => serde_json::from_value(v).map_err(serde::de::Error::custom),
        _ => serde_json::from_value(v).map(|z| vec![z]).map_err(serde::de::Error::custom),
    }
}

/// "Zoom progressif": from `start` the picture grows smoothly, gliding towards `target`, until
/// `end` where it reaches `amount` (the full zoom). With `back`, it zooms out again between the
/// two times given and is back at 1× at the second one; without it, it stays zoomed (until the
/// next zoom, which glides from here). Times are in the source file (seconds), so cutting or
/// trimming the clip keeps the zooms where they were in the film.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ZoomMove {
    pub start: f64,
    pub end: f64,
    pub amount: f32,
    /// The point to zoom on, as fractions of the picture (0..1, from the top left).
    pub target: [f32; 2],
    /// Zoom out: when it starts, and when the picture is back at 1×.
    #[serde(default)]
    pub back: Option<[f64; 2]>,
}

impl ZoomMove {
    /// The view at full zoom: factor and centre (kept inside the picture).
    pub fn full(&self) -> (f32, f32, f32) {
        let z = self.amount.max(1.0);
        let half = 0.5 / z;
        (z, self.target[0].clamp(half, 1.0 - half), self.target[1].clamp(half, 1.0 - half))
    }

    /// When this zoom is over (back at 1×, or full zoom reached when it stays).
    pub fn last_time(&self) -> f64 {
        self.back.map(|b| b[1]).unwrap_or(self.end)
    }
}

/// The moments where the view changes, in order: (source time, zoom, centre x, centre y).
pub fn zoom_keys(zooms: &[ZoomMove]) -> Vec<(f64, f32, f32, f32)> {
    let mut sorted: Vec<&ZoomMove> = zooms.iter().collect();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut keys: Vec<(f64, f32, f32, f32)> = Vec::new();
    let mut state = (1.0f32, 0.5f32, 0.5f32);
    let mut last_t = f64::NEG_INFINITY;
    let mut push = |keys: &mut Vec<(f64, f32, f32, f32)>, t: f64, s: (f32, f32, f32), last_t: &mut f64| {
        let t = t.max(*last_t);
        *last_t = t;
        keys.push((t, s.0, s.1, s.2));
    };
    for z in sorted {
        push(&mut keys, z.start, state, &mut last_t);
        state = z.full();
        push(&mut keys, z.end, state, &mut last_t);
        if let Some([b0, b1]) = z.back {
            push(&mut keys, b0, state, &mut last_t);
            state = (1.0, 0.5, 0.5);
            push(&mut keys, b1, state, &mut last_t);
        }
    }
    keys
}

/// Zoom factor and centre of the view (fractions of the picture) at source time `src_t`.
pub fn zoom_at(zooms: &[ZoomMove], src_t: f64) -> (f32, f32, f32) {
    let keys = zoom_keys(zooms);
    let mut prev = (f64::NEG_INFINITY, 1.0f32, 0.5f32, 0.5f32);
    for k in keys {
        if src_t < k.0 {
            if prev.0 == f64::NEG_INFINITY {
                return (prev.1, prev.2, prev.3);
            }
            let p = ((src_t - prev.0) / (k.0 - prev.0)).clamp(0.0, 1.0) as f32;
            let p = p * p * (3.0 - 2.0 * p);
            let z = prev.1 + (k.1 - prev.1) * p;
            let half = 0.5 / z;
            let c = |a: f32, b: f32| (a + (b - a) * p).clamp(half, 1.0 - half);
            return (z, c(prev.2, k.2), c(prev.3, k.3));
        }
        prev = k;
    }
    (prev.1, prev.2, prev.3)
}

impl Clip {
    /// The zoom in progress at time `t` of the film (or the next one, or the last one).
    pub fn zoom_index_at(&self, t: f64) -> Option<usize> {
        if self.zooms.is_empty() {
            return None;
        }
        let s = self.src_time(t);
        Some(self.zooms.iter().rposition(|z| z.start <= s).unwrap_or(0))
    }

    pub fn duration(&self) -> f64 {
        ((self.src_out - self.src_in) / self.speed).max(0.0)
    }
    pub fn end(&self) -> f64 {
        self.start + self.duration()
    }
    pub fn contains(&self, t: f64) -> bool {
        t >= self.start && t < self.end()
    }
    pub fn src_time(&self, t: f64) -> f64 {
        self.src_in + (t - self.start) * self.speed
    }
    pub fn filter_value(&self, kind: FilterKind, local_t: f64) -> f32 {
        let neutral = kind.info().neutral;
        let mut v = neutral;
        for f in self.filters.iter().filter(|f| f.enabled && f.kind == kind) {
            v = f.value_at(local_t);
        }
        v
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub time: f64,
    pub label: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Format {
    Landscape,
    Portrait,
    Square,
    Classic,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Landscape, Format::Portrait, Format::Square, Format::Classic];
    pub fn size(self) -> (u32, u32) {
        match self {
            Format::Landscape => (1920, 1080),
            Format::Portrait => (1080, 1920),
            Format::Square => (1080, 1080),
            Format::Classic => (1440, 1080),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Format::Landscape => "Paysage 16:9",
            Format::Portrait => "Portrait 9:16",
            Format::Square => "Carré 1:1",
            Format::Classic => "Classique 4:3",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Format::Landscape => "Ordinateur, TV, YouTube",
            Format::Portrait => "Téléphone, stories, Reels",
            Format::Square => "Publications sur les réseaux",
            Format::Classic => "Anciennes vidéos, diaporamas",
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub media: Vec<Media>,
    pub tracks: Vec<Track>,
    pub clips: Vec<Clip>,
    pub markers: Vec<Marker>,
    pub next_id: u64,
    pub magnetic: bool,
    /// The video's thumbnail ("vignette"), kept with the project so it can be changed later.
    #[serde(default)]
    pub thumbnail: Option<crate::thumb::ThumbDoc>,
}

pub const MAIN_TRACK: usize = 0;

impl Project {
    pub fn new(format: Format) -> Self {
        let (width, height) = format.size();
        Project {
            name: "Sans titre".into(),
            format,
            width,
            height,
            fps: 25.0,
            media: Vec::new(),
            tracks: vec![
                Track { name: "Vidéo".into(), kind: TrackKind::Video, muted: false, hidden: false, locked: false },
                Track { name: "Titres".into(), kind: TrackKind::Video, muted: false, hidden: false, locked: false },
                Track { name: "Son".into(), kind: TrackKind::Audio, muted: false, hidden: false, locked: false },
            ],
            clips: Vec::new(),
            markers: Vec::new(),
            next_id: 1,
            magnetic: true,
            thumbnail: None,
        }
    }

    pub fn set_format(&mut self, format: Format) {
        self.format = format;
        let (w, h) = format.size();
        self.width = w;
        self.height = h;
    }

    pub fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn media(&self, id: u64) -> Option<&Media> {
        self.media.iter().find(|m| m.id == id)
    }
    pub fn clip(&self, id: u64) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }
    pub fn clip_mut(&mut self, id: u64) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    pub fn duration(&self) -> f64 {
        self.clips.iter().map(|c| c.end()).fold(0.0, f64::max)
    }

    pub fn frame(&self) -> f64 {
        1.0 / self.fps
    }

    pub fn track_end(&self, track: usize) -> f64 {
        self.clips
            .iter()
            .filter(|c| c.track == track)
            .map(|c| c.end())
            .fold(0.0, f64::max)
    }

    /// The display order of tracks: video tracks top-most first, then audio tracks.
    pub fn track_order(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.tracks.len())
            .filter(|&i| self.tracks[i].kind == TrackKind::Video)
            .collect();
        v.reverse();
        v.extend((0..self.tracks.len()).filter(|&i| self.tracks[i].kind == TrackKind::Audio));
        v
    }

    pub fn first_track_of(&self, kind: TrackKind, except_main: bool) -> Option<usize> {
        (0..self.tracks.len()).find(|&i| self.tracks[i].kind == kind && !(except_main && i == MAIN_TRACK))
    }

    /// Active clips on a track at time t, oldest first.
    pub fn clips_at(&self, track: usize, t: f64) -> Vec<&Clip> {
        let mut v: Vec<&Clip> = self.clips.iter().filter(|c| c.track == track && c.contains(t)).collect();
        v.sort_by(|a, b| a.start.total_cmp(&b.start));
        v
    }

    pub fn is_magnetic(&self, track: usize) -> bool {
        self.magnetic && track == MAIN_TRACK
    }

    /// Close gaps on the main track when the magnetic mode is on.
    pub fn pack(&mut self) {
        if !self.magnetic {
            return;
        }
        let mut idx: Vec<usize> = (0..self.clips.len()).filter(|&i| self.clips[i].track == MAIN_TRACK).collect();
        idx.sort_by(|&a, &b| self.clips[a].start.total_cmp(&self.clips[b].start));
        let mut t = 0.0f64;
        for (n, &i) in idx.iter().enumerate() {
            let c = &mut self.clips[i];
            let overlap = if n == 0 { 0.0 } else { c.transition_len.min(c.duration() * 0.5) };
            c.start = (t - overlap).max(0.0);
            t = c.start + c.duration();
        }
    }

    pub fn make_clip(&mut self, media_id: u64, track: usize, start: f64) -> Option<Clip> {
        let m = self.media(media_id)?.clone();
        let len = if m.kind.infinite() && m.kind != MediaKind::Animation { 5.0 } else { m.duration };
        let id = self.new_id();
        Some(Clip {
            id,
            media: media_id,
            track,
            start,
            src_in: 0.0,
            src_out: len,
            speed: 1.0,
            volume: 1.0,
            muted: false,
            fade_in: 0.0,
            fade_out: 0.0,
            transition: TransitionKind::Dissolve,
            transition_len: 0.0,
            filters: Vec::new(),
            text: if m.kind == MediaKind::Title { Some(TextStyle::default()) } else { None },
            look: None,
            pitch: 0.0,
            pitch_voice_only: false,
            zooms: Vec::new(),
        })
    }

    /// Insert a clip; on a magnetic track it is slotted between the neighbours nearest to `start`.
    pub fn insert_clip(&mut self, mut clip: Clip) -> u64 {
        if self.is_magnetic(clip.track) {
            let t = clip.start;
            let mut best = None;
            for c in self.clips.iter().filter(|c| c.track == MAIN_TRACK) {
                if c.contains(t) {
                    let mid = c.start + c.duration() * 0.5;
                    best = Some(if t < mid { c.start - 0.0005 } else { c.end() - 0.0005 });
                }
            }
            clip.start = best.unwrap_or(t);
        }
        let id = clip.id;
        self.clips.push(clip);
        self.pack();
        id
    }

    pub fn split(&mut self, clip_id: u64, t: f64) -> Option<u64> {
        let fr = self.frame();
        let c = self.clip(clip_id)?.clone();
        if t <= c.start + fr * 0.5 || t >= c.end() - fr * 0.5 {
            return None;
        }
        let cut_src = c.src_time(t);
        let offset = t - c.start;
        let new_id = self.new_id();
        let mut right = c.clone();
        right.id = new_id;
        right.start = t;
        right.src_in = cut_src;
        right.fade_in = 0.0;
        right.transition_len = 0.0;
        for f in &mut right.filters {
            let at = f.value_at(offset);
            f.keyframes.retain(|k| k.0 >= offset);
            for k in &mut f.keyframes {
                k.0 -= offset;
            }
            if !f.keyframes.is_empty() && f.keyframes[0].0 > 0.0 {
                f.keyframes.insert(0, (0.0, at));
            }
        }
        if let Some(l) = self.clip_mut(clip_id) {
            l.src_out = cut_src;
            l.fade_out = 0.0;
            for f in &mut l.filters {
                let at = f.value_at(offset);
                f.keyframes.retain(|k| k.0 <= offset);
                if !f.keyframes.is_empty() {
                    f.keyframes.push((offset, at));
                }
            }
        }
        self.clips.push(right);
        self.pack();
        Some(new_id)
    }

    /// Remove a clip. With `close_gap`, later clips on the same track move left.
    pub fn remove_clip(&mut self, clip_id: u64, close_gap: bool) {
        let Some(c) = self.clip(clip_id).cloned() else { return };
        self.clips.retain(|x| x.id != clip_id);
        if close_gap && !self.is_magnetic(c.track) {
            let d = c.duration();
            for x in self.clips.iter_mut().filter(|x| x.track == c.track && x.start >= c.end() - 1e-6) {
                x.start -= d;
            }
        }
        if !close_gap && self.is_magnetic(c.track) {
            // "Lift" on a magnetic track: leave a gap filled with black.
            let black = self.ensure_black_media();
            if let Some(mut gap) = self.make_clip(black, MAIN_TRACK, c.start) {
                gap.src_out = c.duration();
                self.clips.push(gap);
            }
        }
        self.pack();
    }

    /// Delete several clips at once, keeping sound and picture in sync.
    /// The rest of the film moves left only when the removed time range ends up empty on
    /// *every* track (the same length was removed everywhere). Otherwise a gap is left
    /// (black on the main track). Returns the length closed (0 when a gap was left).
    pub fn delete_clips(&mut self, ids: &[u64]) -> f64 {
        let gone: Vec<Clip> = self.clips.iter().filter(|c| ids.contains(&c.id)).cloned().collect();
        if gone.is_empty() {
            return 0.0;
        }
        let eps = self.frame() * 0.5;
        // Stretches of time removed (touching clips merge into one stretch).
        let mut spans: Vec<(f64, f64)> = gone.iter().map(|c| (c.start, c.end())).collect();
        spans.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (a, b) in spans {
            match merged.last_mut() {
                Some(last) if a <= last.1 + eps => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        let max_tr = gone.iter().map(|c| c.transition_len).fold(0.0, f64::max);
        self.clips.retain(|c| !ids.contains(&c.id));
        let mut closed = 0.0;
        let mut kept: Vec<(f64, f64)> = Vec::new();
        for &(a, b) in merged.iter().rev() {
            let blocked = self.clips.iter().any(|c| {
                let overlap = c.end().min(b) - c.start.max(a);
                // On the magnetic track neighbours only overlap by their transitions.
                let tolerated = if self.is_magnetic(c.track) { c.transition_len.max(max_tr) + eps } else { eps };
                overlap > tolerated || (self.tracks[c.track].locked && c.start >= b - eps)
            });
            if blocked {
                kept.push((a, b));
                continue;
            }
            let d = b - a;
            closed += d;
            for c in self.clips.iter_mut().filter(|c| c.start >= b - eps - c.transition_len) {
                if c.start >= a {
                    c.start = (c.start - d).max(0.0);
                }
            }
            for m in &mut self.markers {
                if m.time >= b {
                    m.time -= d;
                } else if m.time > a {
                    m.time = a;
                }
            }
        }
        if self.magnetic && !kept.is_empty() {
            let black = self.ensure_black_media();
            for c in gone.iter().filter(|c| c.track == MAIN_TRACK) {
                if kept.iter().any(|&(a, b)| c.start >= a - eps && c.end() <= b + eps) {
                    // The removed clip overlapped its predecessor by its transition: keep timing exact.
                    let ov = if c.start <= eps { 0.0 } else { c.transition_len.min(c.duration() * 0.5) };
                    if let Some(mut gap) = self.make_clip(black, MAIN_TRACK, c.start + ov) {
                        gap.src_out = c.duration() - ov;
                        self.clips.push(gap);
                    }
                }
            }
        }
        self.pack();
        closed
    }

    /// Clips on other tracks lying inside the time range of `id` (same place in the film).
    /// The clips of the main track, in their order.
    pub fn main_order(&self) -> Vec<u64> {
        let mut v: Vec<&Clip> = self.clips.iter().filter(|c| c.track == MAIN_TRACK).collect();
        v.sort_by(|a, b| a.start.total_cmp(&b.start));
        v.into_iter().map(|c| c.id).collect()
    }

    /// Where a clip dragged over the magnetic track should go, with the pointer at time `t`:
    /// it takes the place of a neighbour once the pointer passes that neighbour's middle.
    pub fn place_for_pointer(&self, id: u64, t: f64) -> usize {
        let order = self.main_order();
        let mid = |c: &Clip| c.start + c.duration() * 0.5;
        let Some(cur) = order.iter().position(|&x| x == id) else {
            return order.iter().filter_map(|&x| self.clip(x)).filter(|c| mid(c) < t).count();
        };
        let mut best = cur;
        for (i, &x) in order.iter().enumerate() {
            let Some(c) = self.clip(x) else { continue };
            if x == id {
                continue;
            }
            if i < cur && t < mid(c) {
                best = best.min(i);
            }
            if i > cur && t > mid(c) {
                best = if best > cur { best.max(i) } else if best == cur { i } else { best };
            }
        }
        best
    }

    /// Put a main-track clip at place `k` (0 = first). What sits on top of a clip that moves
    /// (a title over it, its separated sound) moves with it. Returns true if the order changed.
    pub fn move_to_place(&mut self, id: u64, k: usize) -> bool {
        if !self.magnetic || self.clip(id).map(|c| c.track) != Some(MAIN_TRACK) {
            return false;
        }
        let before = self.main_order();
        let mut order = before.clone();
        let Some(cur) = order.iter().position(|&x| x == id) else { return false };
        order.remove(cur);
        order.insert(k.min(order.len()), id);
        let riders: Vec<(u64, f64, Vec<u64>)> = order.iter().filter_map(|&m| self.clip(m).map(|c| (m, c.start, self.clips_aligned_with(m)))).collect();
        for (n, &m) in order.iter().enumerate() {
            if let Some(c) = self.clip_mut(m) {
                c.start = n as f64;
                if n == 0 {
                    c.transition_len = 0.0;
                }
            }
        }
        self.pack();
        let mut moved = std::collections::HashSet::new();
        for (m, old, on_top) in riders {
            let delta = self.clip(m).map(|c| c.start).unwrap_or(old) - old;
            for o in on_top {
                if moved.insert(o) {
                    if let Some(c) = self.clip_mut(o) {
                        c.start = (c.start + delta).max(0.0);
                    }
                }
            }
        }
        order != before
    }

    pub fn clips_aligned_with(&self, id: u64) -> Vec<u64> {
        let Some(c) = self.clip(id) else { return Vec::new() };
        let eps = self.frame() * 0.5;
        self.clips
            .iter()
            .filter(|o| o.id != id && o.track != c.track && !self.tracks[o.track].locked && o.start >= c.start - eps && o.end() <= c.end() + eps)
            .map(|o| o.id)
            .collect()
    }

    fn ensure_black_media(&mut self) -> u64 {
        if let Some(m) = self.media.iter().find(|m| m.kind == MediaKind::Color && m.name == "Noir") {
            return m.id;
        }
        let id = self.new_id();
        self.media.push(Media {
            id,
            name: "Noir".into(),
            path: None,
            kind: MediaKind::Color,
            duration: 3600.0,
            duration_known: true,
            width: 0,
            height: 0,
            has_audio: false,
            color: [0, 0, 0, 255],
        });
        id
    }

    pub fn duplicate_clip(&mut self, clip_id: u64) -> Option<u64> {
        let mut c = self.clip(clip_id)?.clone();
        c.id = self.new_id();
        c.start = c.end() - 0.0001;
        c.transition_len = 0.0;
        if !self.is_magnetic(c.track) {
            c.start = self.track_end(c.track).max(c.start);
        }
        let id = c.id;
        self.clips.push(c);
        self.pack();
        Some(id)
    }

    pub fn add_media(&mut self, mut m: Media) -> u64 {
        m.id = self.new_id();
        let id = m.id;
        self.media.push(m);
        id
    }

    pub fn remove_media(&mut self, id: u64) {
        self.clips.retain(|c| c.media != id);
        self.media.retain(|m| m.id != id);
        self.pack();
    }
}

pub fn fmt_time(t: f64) -> String {
    let t = t.max(0.0);
    let s = t.floor() as u64;
    let tenths = ((t - s as f64) * 10.0).floor() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02},{}", s / 60, s % 60, tenths)
    }
}

pub fn fmt_timecode(t: f64, fps: f64) -> String {
    let t = t.max(0.0);
    let total_frames = (t * fps + 1e-6).floor() as u64;
    let f = total_frames % fps.round() as u64;
    let s = (t + 1e-9).floor() as u64;
    format!("{:02}:{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60, f)
}
