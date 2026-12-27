//! Reading media files: kind, duration, pictures; optional video decoding through FFmpeg.

use crate::model::*;
use crate::render::{self, FrameSource, TextRenderer};
use image::RgbaImage;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Child, ChildStdout, Stdio};
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct Tools {
    pub ffmpeg: String,
    pub ffprobe: String,
}

static TOOLS: RwLock<Option<Option<Tools>>> = RwLock::new(None);

/// FFmpeg, looked for first in the app's own folder (automatic install), then on the system.
pub fn tools() -> Option<Tools> {
    if let Some(t) = TOOLS.read().unwrap().as_ref() {
        return t.clone();
    }
    let found = detect();
    *TOOLS.write().unwrap() = Some(found.clone());
    found
}

/// Look again (after an automatic install).
pub fn refresh_tools() -> Option<Tools> {
    *TOOLS.write().unwrap() = None;
    tools()
}

fn detect() -> Option<Tools> {
    let ok = |bin: &str| {
        crate::media::command(bin)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    let exe = if cfg!(windows) { ".exe" } else { "" };
    let local = crate::ffmpeg_install::bin_dir();
    let lf = local.join(format!("ffmpeg{exe}"));
    let lp = local.join(format!("ffprobe{exe}"));
    if lf.exists() && ok(&lf.to_string_lossy()) {
        let probe = if lp.exists() { lp.to_string_lossy().into_owned() } else { String::new() };
        return Some(Tools { ffmpeg: lf.to_string_lossy().into_owned(), ffprobe: probe });
    }
    if ok("ffmpeg") {
        Some(Tools { ffmpeg: "ffmpeg".into(), ffprobe: if ok("ffprobe") { "ffprobe".into() } else { String::new() } })
    } else {
        None
    }
}

pub fn kind_for_path(path: &Path) -> Option<MediaKind> {
    let e = ext(path);
    if IMAGE_EXT.contains(&e.as_str()) {
        Some(MediaKind::Image)
    } else if VIDEO_EXT.contains(&e.as_str()) {
        Some(MediaKind::Video)
    } else if AUDIO_EXT.contains(&e.as_str()) {
        Some(MediaKind::Audio)
    } else if e == "rawr" {
        Some(MediaKind::Animation)
    } else {
        None
    }
}

const IMAGE_EXT: [&str; 7] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "jfif"];
const VIDEO_EXT: [&str; 12] = ["mp4", "mov", "m4v", "mkv", "webm", "avi", "mts", "m2ts", "mpg", "mpeg", "wmv", "3gp"];
const AUDIO_EXT: [&str; 9] = ["mp3", "wav", "ogg", "flac", "m4a", "aac", "opus", "wma", "aiff"];

pub fn is_supported(path: &Path) -> bool {
    let e = ext(path);
    IMAGE_EXT.contains(&e.as_str()) || VIDEO_EXT.contains(&e.as_str()) || AUDIO_EXT.contains(&e.as_str()) || e == "rawr"
}

fn ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}

/// Work out what a file is and how long it lasts.
pub fn probe(path: &Path) -> Result<Media, String> {
    let e = ext(path);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("fichier").to_string();
    let mut m = Media {
        id: 0,
        name,
        path: Some(path.to_string_lossy().into_owned()),
        kind: MediaKind::Video,
        duration: 10.0,
        duration_known: false,
        width: 0,
        height: 0,
        has_audio: false,
        color: [0, 0, 0, 255],
    };
    if !path.exists() {
        return Err("fichier introuvable".into());
    }
    if IMAGE_EXT.contains(&e.as_str()) {
        let (w, h) = image::image_dimensions(path).map_err(|e| format!("image illisible ({e})"))?;
        m.kind = MediaKind::Image;
        m.width = w;
        m.height = h;
        m.duration = 3600.0;
        m.duration_known = true;
        return Ok(m);
    }
    if e == "rawr" {
        let a = crate::anim::Animation::load(path)?;
        m.kind = MediaKind::Animation;
        m.width = a.width as u32;
        m.height = a.height as u32;
        m.duration = a.duration();
        m.duration_known = true;
        return Ok(m);
    }
    if AUDIO_EXT.contains(&e.as_str()) {
        m.kind = MediaKind::Audio;
        m.has_audio = true;
        m.duration = 30.0;
    } else if VIDEO_EXT.contains(&e.as_str()) {
        m.kind = MediaKind::Video;
        m.has_audio = true;
    } else {
        return Err("type de fichier non pris en charge".into());
    }
    if let Some(info) = ffprobe(path) {
        m.duration = info.0;
        m.duration_known = true;
        m.width = info.1;
        m.height = info.2;
        m.has_audio = info.3;
        // The extension can lie (e.g. ".mpeg" files holding only MP3 sound): trust the content.
        if m.kind == MediaKind::Video && info.1 == 0 && info.3 {
            m.kind = MediaKind::Audio;
        } else if m.kind == MediaKind::Audio && info.1 > 0 && !AUDIO_EXT.contains(&e.as_str()) {
            m.kind = MediaKind::Video;
        }
        return Ok(m);
    }
    if matches!(e.as_str(), "mp4" | "mov" | "m4v" | "m4a" | "3gp") {
        if let Some((d, w, h, audio)) = mp4_info(path) {
            m.duration = d;
            m.duration_known = true;
            m.width = w;
            m.height = h;
            m.has_audio = audio;
        }
    } else if e == "wav" {
        if let Some(d) = wav_duration(path) {
            m.duration = d;
            m.duration_known = true;
        }
    }
    Ok(m)
}

fn ffprobe(path: &Path) -> Option<(f64, u32, u32, bool)> {
    let t = tools()?;
    if t.ffprobe.is_empty() {
        return None;
    }
    let out = crate::media::command(&t.ffprobe)
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .output()
        .ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let d: f64 = v["format"]["duration"].as_str()?.parse().ok()?;
    let mut w = 0;
    let mut h = 0;
    let mut audio = false;
    for s in v["streams"].as_array()? {
        match s["codec_type"].as_str() {
            // Cover pictures inside sound files are not a video.
            Some("video") if w == 0 && s["disposition"]["attached_pic"].as_i64() != Some(1) => {
                w = s["width"].as_u64().unwrap_or(0) as u32;
                h = s["height"].as_u64().unwrap_or(0) as u32;
            }
            Some("audio") => audio = true,
            _ => {}
        }
    }
    Some((d, w, h, audio))
}

/// Duration and size of an MP4/MOV file, read from its header boxes.
fn mp4_info(path: &Path) -> Option<(f64, u32, u32, bool)> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut hdr = [0u8; 8];
        f.read_exact(&mut hdr).ok()?;
        let mut size = u32::from_be_bytes(hdr[0..4].try_into().ok()?) as u64;
        let mut hlen = 8;
        if size == 1 {
            let mut big = [0u8; 8];
            f.read_exact(&mut big).ok()?;
            size = u64::from_be_bytes(big);
            hlen = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < hlen {
            return None;
        }
        if &hdr[4..8] == b"moov" {
            let body = (size - hlen).min(64 * 1024 * 1024) as usize;
            let mut buf = vec![0u8; body];
            f.read_exact(&mut buf).ok()?;
            return parse_moov(&buf);
        }
        pos += size;
    }
    None
}

fn parse_moov(buf: &[u8]) -> Option<(f64, u32, u32, bool)> {
    let mut dur = None;
    let mut w = 0;
    let mut h = 0;
    walk(buf, &mut |kind, body| match kind {
        b"mvhd" => {
            let v = body.first().copied().unwrap_or(0);
            let (ts, d) = if v == 1 {
                (be32(body, 20)? as f64, be64(body, 24)? as f64)
            } else {
                (be32(body, 12)? as f64, be32(body, 16)? as f64)
            };
            if ts > 0.0 {
                dur = Some(d / ts);
            }
            Some(())
        }
        b"tkhd" => {
            let v = body.first().copied().unwrap_or(0);
            let off = if v == 1 { 4 + 32 + 8 + 2 + 2 + 2 + 2 + 36 } else { 4 + 20 + 8 + 2 + 2 + 2 + 2 + 36 };
            let tw = be32(body, off)? >> 16;
            let th = be32(body, off + 4)? >> 16;
            if tw > w {
                w = tw;
                h = th;
            }
            Some(())
        }
        _ => Some(()),
    });
    let audio = buf.windows(4).any(|x| x == b"soun");
    Some((dur?, w, h, audio))
}

fn walk(buf: &[u8], f: &mut dyn FnMut(&[u8; 4], &[u8]) -> Option<()>) {
    let mut p = 0usize;
    while p + 8 <= buf.len() {
        let size = u32::from_be_bytes(buf[p..p + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = buf[p + 4..p + 8].try_into().unwrap();
        if size < 8 || p + size > buf.len() {
            return;
        }
        let body = &buf[p + 8..p + size];
        let _ = f(&kind, body);
        if matches!(&kind, b"trak" | b"mdia" | b"minf") {
            walk(body, f);
        }
        p += size;
    }
}

fn be32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn be64(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

fn wav_duration(path: &Path) -> Option<f64> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    f.by_ref().take(1 << 20).read_to_end(&mut buf).ok()?;
    let total = f.metadata().ok()?.len();
    if buf.len() < 12 || &buf[0..4] != b"RIFF" {
        return None;
    }
    let mut p = 12;
    let mut byte_rate = 0u32;
    while p + 8 <= buf.len() {
        let id = &buf[p..p + 4];
        let size = u32::from_le_bytes(buf[p + 4..p + 8].try_into().ok()?) as usize;
        if id == b"fmt " {
            byte_rate = u32::from_le_bytes(buf.get(p + 16..p + 20)?.try_into().ok()?);
        } else if id == b"data" {
            if byte_rate == 0 {
                return None;
            }
            let data = (size as u64).min(total - p as u64 - 8);
            return Some(data as f64 / byte_rate as f64);
        }
        p += 8 + size + (size & 1);
    }
    None
}

pub fn load_image(path: &str) -> Option<RgbaImage> {
    let img = image::open(path).ok()?.to_rgba8();
    let max = 1920;
    if img.width() > max || img.height() > max {
        let s = max as f32 / img.width().max(img.height()) as f32;
        let (w, h) = (((img.width() as f32 * s) as u32).max(1), ((img.height() as f32 * s) as u32).max(1));
        Some(image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle))
    } else {
        Some(img)
    }
}

pub fn fit_thumb(img: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let s = (w as f32 / img.width() as f32).min(h as f32 / img.height() as f32);
    let (nw, nh) = (((img.width() as f32 * s) as u32).max(1), ((img.height() as f32 * s) as u32).max(1));
    image::imageops::resize(img, nw, nh, image::imageops::FilterType::Triangle)
}

/// One running FFmpeg process that reads a video forward, frame after frame.
struct Decoder {
    child: Child,
    out: ChildStdout,
    w: u32,
    h: u32,
    step: f64,
    next_t: f64,
    last: Option<Arc<RgbaImage>>,
    path: String,
}

impl Decoder {
    fn open(path: &str, t: f64, w: u32, h: u32, fps: f64) -> Option<Decoder> {
        let tools = tools()?;
        // Shrink first, then convert the colours: about twice as fast as the other way round in HD.
        let vf = format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease:flags=bilinear,format=rgba,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black@0"
        );
        let mut cmd = crate::media::command(&tools.ffmpeg);
        cmd.args(["-v", "error", "-nostdin"]);
        // Windows: let the graphics card decode the video when it can (FFmpeg falls back on its own).
        if cfg!(windows) {
            cmd.args(["-hwaccel", "auto"]);
        }
        let mut child = cmd
            .args(["-ss", &format!("{:.3}", t.max(0.0)), "-i", path, "-an", "-vf", &vf])
            .args(["-r", &format!("{fps}"), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        Some(Decoder { child, out, w, h, step: 1.0 / fps, next_t: t.max(0.0), last: None, path: path.to_string() })
    }

    fn read(&mut self) -> bool {
        let mut buf = vec![0u8; (self.w * self.h * 4) as usize];
        if self.out.read_exact(&mut buf).is_err() {
            return false;
        }
        self.last = RgbaImage::from_raw(self.w, self.h, buf).map(Arc::new);
        self.next_t += self.step;
        true
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Pictures of every media, ready for the picture engine.
pub struct MediaStore {
    pub images: HashMap<u64, Arc<RgbaImage>>,
    placeholders: HashMap<(u64, u32, u32), Arc<RgbaImage>>,
    patterns: HashMap<(u32, u32), Arc<RgbaImage>>,
    decoders: HashMap<u64, Decoder>,
    used: HashSet<u64>,
    pub anims: HashMap<u64, Arc<crate::anim::Animation>>,
    anim_frames: HashMap<(u64, u32, u32), (i64, Arc<RgbaImage>)>,
    pub text: TextRenderer,
    pub fps: f64,
}

impl MediaStore {
    pub fn new(text: TextRenderer) -> Self {
        MediaStore {
            images: HashMap::new(),
            placeholders: HashMap::new(),
            patterns: HashMap::new(),
            decoders: HashMap::new(),
            used: HashSet::new(),
            anims: HashMap::new(),
            anim_frames: HashMap::new(),
            text,
            fps: 25.0,
        }
    }

    /// A copy for a background export (shares the decoded pictures).
    pub fn fork(&self) -> Self {
        let mut s = MediaStore::new(self.text.clone());
        s.images = self.images.clone();
        s.anims = self.anims.clone();
        s.fps = self.fps;
        s
    }

    pub fn ensure_loaded(&mut self, m: &Media) {
        if m.kind == MediaKind::Image && !self.images.contains_key(&m.id) {
            if let Some(img) = m.path.as_deref().and_then(load_image) {
                self.images.insert(m.id, Arc::new(img));
            }
        }
    }

    /// Forget video pictures (after FFmpeg was installed).
    pub fn reset_video_cache(&mut self) {
        self.placeholders.clear();
        self.decoders.clear();
    }

    /// Drop decoders that were not used since the last call.
    pub fn prune(&mut self) {
        let used = std::mem::take(&mut self.used);
        self.decoders.retain(|k, _| used.contains(k));
    }

    pub fn thumbnail(&mut self, m: &Media) -> Option<RgbaImage> {
        if m.kind == MediaKind::Video {
            return thumbnail_of(m, &self.text);
        }
        let (w, h) = (160, 90);
        match m.kind {
            MediaKind::Image => {
                self.ensure_loaded(m);
                self.images.get(&m.id).map(|i| fit_thumb(i, w, h))
            }
            MediaKind::Video => {
                if tools().is_some() {
                    let t = (m.duration * 0.2).min(1.0);
                    let mut d = Decoder::open(m.path.as_deref()?, t, w, h, 25.0)?;
                    if d.read() {
                        return d.last.as_deref().cloned();
                    }
                }
                Some(render::video_placeholder(m, w, h, &self.text))
            }
            MediaKind::TestPattern => Some(render::test_pattern(w, h)),
            MediaKind::Color => Some(RgbaImage::from_pixel(w, h, image::Rgba(m.color))),
            MediaKind::Animation => thumbnail_of(m, &self.text),
            _ => None,
        }
    }
}

impl FrameSource for MediaStore {
    fn frame(&mut self, media: &Media, clip: &Clip, src_t: f64, w: u32, h: u32) -> Option<Arc<RgbaImage>> {
        match media.kind {
            MediaKind::Image => {
                self.ensure_loaded(media);
                self.images.get(&media.id).cloned()
            }
            MediaKind::Animation => {
                if !self.anims.contains_key(&media.id) {
                    let a = crate::anim::Animation::load(Path::new(media.path.as_deref()?)).ok()?;
                    self.anims.insert(media.id, Arc::new(a));
                }
                let a = self.anims.get(&media.id)?.clone();
                let n = (src_t * a.fps).floor() as i64;
                let key = (media.id, w, h);
                if let Some((k, img)) = self.anim_frames.get(&key) {
                    if *k == n {
                        return Some(img.clone());
                    }
                }
                let img = Arc::new(a.render(n as f64 / a.fps, w, h));
                self.anim_frames.insert(key, (n, img.clone()));
                Some(img)
            }
            MediaKind::TestPattern => Some(
                self.patterns
                    .entry((w, h))
                    .or_insert_with(|| Arc::new(render::test_pattern(w, h)))
                    .clone(),
            ),
            MediaKind::Video => {
                let path = media.path.clone()?;
                if tools().is_some() {
                    self.used.insert(clip.id);
                    let fps = self.fps;
                    let restart = match self.decoders.get(&clip.id) {
                        None => true,
                        Some(d) => {
                            d.path != path
                                || (d.step * fps - 1.0).abs() > 1e-6
                                || d.w != w
                                || d.h != h
                                || src_t < d.next_t - 1.5 * d.step
                                || src_t > d.next_t + 1.0
                        }
                    };
                    if restart {
                        self.decoders.remove(&clip.id);
                        if let Some(d) = Decoder::open(&path, src_t, w, h, fps) {
                            self.decoders.insert(clip.id, d);
                        }
                    }
                    if let Some(d) = self.decoders.get_mut(&clip.id) {
                        while d.next_t <= src_t + d.step * 0.5 || d.last.is_none() {
                            if !d.read() {
                                break;
                            }
                        }
                        if let Some(l) = &d.last {
                            return Some(l.clone());
                        }
                    }
                }
                let key = (media.id, w, h);
                let text = self.text.clone();
                Some(
                    self.placeholders
                        .entry(key)
                        .or_insert_with(|| Arc::new(render::video_placeholder(media, w, h, &text)))
                        .clone(),
                )
            }
            _ => None,
        }
    }
}

/// Small picture of a photo or a video (safe to call from a background thread).
pub fn thumbnail_of(m: &Media, text: &TextRenderer) -> Option<RgbaImage> {
    let (w, h) = (160, 90);
    match m.kind {
        MediaKind::Image => {
            let img = image::open(m.path.as_deref()?).ok()?;
            Some(img.thumbnail(w * 2, h * 2).to_rgba8()).map(|i| fit_thumb(&i, w, h))
        }
        MediaKind::Video => {
            if tools().is_some() {
                let t = (m.duration * 0.2).min(1.0);
                if let Some(mut d) = Decoder::open(m.path.as_deref()?, t, w, h, 25.0) {
                    if d.read() {
                        return d.last.as_deref().cloned();
                    }
                }
            }
            Some(render::video_placeholder(m, w, h, text))
        }
        MediaKind::Animation => {
            let a = crate::anim::Animation::load(Path::new(m.path.as_deref()?)).ok()?;
            Some(a.render(a.duration() * 0.5, w, h))
        }
        _ => None,
    }
}

/// One picture of a video at `t` seconds, `w`×`h` (black bars keep its shape), for the timeline.
pub fn frame_image(path: &str, t: f64, w: u32, h: u32) -> Option<RgbaImage> {
    let tools = tools()?;
    let vf = format!("scale={w}:{h}:force_original_aspect_ratio=decrease:flags=bilinear,format=rgba,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black");
    let mut child = command(&tools.ffmpeg)
        .args(["-v", "error", "-nostdin", "-ss", &format!("{:.3}", t.max(0.0)), "-i", path, "-an", "-sn", "-vf", &vf])
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let ok = child.stdout.take().map(|mut o| o.read_exact(&mut buf).is_ok()).unwrap_or(false);
    let _ = child.kill();
    let _ = child.wait();
    if ok {
        RgbaImage::from_raw(w, h, buf)
    } else {
        None
    }
}

/// Peaks of a file's sound, one value (0..255) per 1/100 s, for drawing its waveform.
pub const WAVE_RATE: f64 = 100.0;

pub fn waveform(path: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let t = tools()?;
    let mut child = command(&t.ffmpeg)
        .args(["-v", "error", "-nostdin", "-i", path, "-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    const PER: usize = 80; // 8000 Hz / 100
    let mut peaks = Vec::new();
    let mut buf = vec![0u8; PER * 2 * 256];
    let mut carry: Vec<u8> = Vec::new();
    let mut peak = 0u16;
    let mut n = 0usize;
    loop {
        let r = match out.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(r) => r,
        };
        carry.extend_from_slice(&buf[..r]);
        let whole = carry.len() / 2 * 2;
        for pair in carry[..whole].chunks_exact(2) {
            let v = i16::from_le_bytes([pair[0], pair[1]]).unsigned_abs();
            peak = peak.max(v);
            n += 1;
            if n == PER {
                peaks.push(((peak as u32 * 255) / 32768).min(255) as u8);
                peak = 0;
                n = 0;
            }
        }
        carry.drain(..whole);
    }
    if n > 0 {
        peaks.push(((peak as u32 * 255) / 32768).min(255) as u8);
    }
    let _ = child.wait();
    if peaks.is_empty() { None } else { Some(peaks) }
}

/// Start an outside program without showing a console window (Windows).
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}
