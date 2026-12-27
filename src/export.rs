//! Export jobs running in the background.

use crate::media::{self, MediaStore};
use crate::model::*;
use crate::render;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    H264,
    H265,
    Vp9,
    PngSequence,
    /// Sound only.
    Mp3,
    Wav,
}

impl Codec {
    pub fn label(self) -> &'static str {
        match self {
            Codec::H264 => "MP4 – H.264 (le plus compatible)",
            Codec::H265 => "MP4 – H.265 (fichier plus léger)",
            Codec::Vp9 => "WebM – VP9 (pour le web)",
            Codec::PngSequence => "Suite d'images PNG (sans FFmpeg)",
            Codec::Mp3 => "MP3 – son seulement",
            Codec::Wav => "WAV – son seulement, sans perte",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Codec::H264 | Codec::H265 => "mp4",
            Codec::Vp9 => "webm",
            Codec::PngSequence => "",
            Codec::Mp3 => "mp3",
            Codec::Wav => "wav",
        }
    }
    /// Only the sound, no picture.
    pub fn audio_only(self) -> bool {
        matches!(self, Codec::Mp3 | Codec::Wav)
    }
    pub const ALL: [Codec; 6] = [Codec::H264, Codec::H265, Codec::Vp9, Codec::Mp3, Codec::Wav, Codec::PngSequence];
}

#[derive(Clone)]
pub struct ExportSettings {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec: Codec,
    pub crf: u32,
    pub audio_kbps: u32,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, PartialEq)]
pub enum JobStatus {
    Running,
    Done,
    Failed(String),
    Cancelled,
}

pub struct Job {
    pub name: String,
    pub path: String,
    pub progress: Arc<Mutex<f32>>,
    pub status: Arc<Mutex<JobStatus>>,
    pub cancel: Arc<AtomicBool>,
    pub notified: bool,
}

impl Job {
    pub fn progress(&self) -> f32 {
        *self.progress.lock().unwrap()
    }
    pub fn status(&self) -> JobStatus {
        self.status.lock().unwrap().clone()
    }
}

pub fn start(project: Project, store: MediaStore, s: ExportSettings, ctx: eframe::egui::Context) -> Job {
    let progress = Arc::new(Mutex::new(0.0));
    let status = Arc::new(Mutex::new(JobStatus::Running));
    let cancel = Arc::new(AtomicBool::new(false));
    let job = Job {
        name: PathBuf::from(&s.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        path: s.path.clone(),
        progress: progress.clone(),
        status: status.clone(),
        cancel: cancel.clone(),
        notified: false,
    };
    std::thread::spawn(move || {
        let r = run(&project, store, &s, &progress, &cancel);
        *status.lock().unwrap() = match r {
            Ok(()) if cancel.load(Ordering::Relaxed) => JobStatus::Cancelled,
            Ok(()) => JobStatus::Done,
            Err(e) => JobStatus::Failed(e),
        };
        ctx.request_repaint();
    });
    job
}

fn run(p: &Project, mut store: MediaStore, s: &ExportSettings, progress: &Mutex<f32>, cancel: &AtomicBool) -> Result<(), String> {
    store.fps = s.fps;
    let frames = (((s.end - s.start) * s.fps).ceil() as u64).max(1);
    let (w, h) = (s.width & !1, s.height & !1);
    let text = store.text.clone();
    if s.codec == Codec::PngSequence {
        let dir = PathBuf::from(&s.path);
        std::fs::create_dir_all(&dir).map_err(|e| format!("dossier impossible à créer : {e}"))?;
        for i in 0..frames {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let t = s.start + i as f64 / s.fps;
            let img = render::render_frame(p, t, w, h, &mut store, &text);
            img.save(dir.join(format!("image_{:05}.png", i + 1))).map_err(|e| e.to_string())?;
            *progress.lock().unwrap() = (i + 1) as f32 / frames as f32;
        }
        return Ok(());
    }
    let tools = media::tools().ok_or("FFmpeg n'est pas installé")?;
    if s.codec.audio_only() {
        return run_sound(p, s, &tools.ffmpeg, progress, cancel);
    }
    // Audio: every clip with sound, placed at its time (mixed in groups first when there are many).
    let mut temps = Vec::new();
    let parts = match crate::mix::premix(crate::mix::parts(p, s.start, s.end), &mut temps, cancel) {
        Ok(parts) => parts,
        Err(_) if cancel.load(Ordering::Relaxed) => return Ok(()),
        Err(e) => return Err(e),
    };
    let has_sound = !parts.is_empty();
    let sound = crate::mix::graph(&parts, 1);
    let mut cmd = crate::media::command(&tools.ffmpeg);
    cmd.args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{}", s.fps), "-i", "-"]);
    if has_sound {
        cmd.args(&sound.args).args(["-map", "0:v"]);
    }
    match s.codec {
        Codec::H264 => cmd.args(["-c:v", "libx264", "-preset", "medium", "-crf", &s.crf.to_string(), "-pix_fmt", "yuv420p"]),
        Codec::H265 => cmd.args(["-c:v", "libx265", "-preset", "medium", "-crf", &s.crf.to_string(), "-pix_fmt", "yuv420p", "-tag:v", "hvc1"]),
        _ => cmd.args(["-c:v", "libvpx-vp9", "-b:v", "0", "-crf", &s.crf.to_string(), "-pix_fmt", "yuv420p"]),
    };
    if has_sound {
        let ac = if s.codec == Codec::Vp9 { "libopus" } else { "aac" };
        cmd.args(["-c:a", ac, "-b:a", &format!("{}k", s.audio_kbps)]);
    }
    cmd.args(["-t", &format!("{:.3}", s.end - s.start)]);
    cmd.arg(&s.path);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("FFmpeg n'a pas démarré : {e}"))?;
    let mut stdin = child.stdin.take().ok_or("FFmpeg indisponible")?;
    for i in 0..frames {
        if cancel.load(Ordering::Relaxed) {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&s.path);
            return Ok(());
        }
        let t = s.start + i as f64 / s.fps;
        let img = render::render_frame(p, t, w, h, &mut store, &text);
        if stdin.write_all(img.as_raw()).is_err() {
            break;
        }
        *progress.lock().unwrap() = (i + 1) as f32 / frames as f32;
    }
    drop(stdin);
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr);
        Err(render::shorten(msg.lines().last().unwrap_or("échec de FFmpeg"), 160))
    }
}

/// Export the project's sound alone (MP3 or WAV), as long as the chosen range.
fn run_sound(p: &Project, s: &ExportSettings, ffmpeg: &str, progress: &Mutex<f32>, cancel: &AtomicBool) -> Result<(), String> {
    let mut temps = Vec::new();
    let parts = match crate::mix::premix(crate::mix::parts(p, s.start, s.end), &mut temps, cancel) {
        Ok(parts) => parts,
        Err(_) if cancel.load(Ordering::Relaxed) => return Ok(()),
        Err(e) => return Err(e),
    };
    if parts.is_empty() {
        return Err("ce projet n'a pas de son à exporter".into());
    }
    let len = s.end - s.start;
    // Silence after the last sound, so the file lasts as long as the film.
    let g = crate::mix::graph_padded(&parts, 0);
    let mut cmd = crate::media::command(ffmpeg);
    cmd.args(["-y", "-v", "error", "-nostdin", "-nostats", "-progress", "pipe:1"]).args(&g.args);
    match s.codec {
        Codec::Wav => cmd.args(["-c:a", "pcm_s16le"]),
        _ => cmd.args(["-c:a", "libmp3lame", "-b:a", &format!("{}k", s.audio_kbps)]),
    };
    cmd.args(["-ac", "2", "-ar", "48000", "-t", &format!("{len:.3}")]).arg(&s.path);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("FFmpeg n'a pas démarré : {e}"))?;
    let mut err = child.stderr.take();
    let err_text = std::thread::spawn(move || {
        let mut t = String::new();
        if let Some(e) = err.as_mut() {
            let _ = std::io::Read::read_to_string(e, &mut t);
        }
        t
    });
    if let Some(out) = child.stdout.take() {
        use std::io::BufRead;
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&s.path);
                return Ok(());
            }
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
                *progress.lock().unwrap() = ((us / 1e6) / len).clamp(0.0, 1.0) as f32;
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let msg = err_text.join().unwrap_or_default();
    if status.success() {
        *progress.lock().unwrap() = 1.0;
        Ok(())
    } else {
        Err(render::shorten(msg.lines().last().unwrap_or("échec de FFmpeg"), 160))
    }
}

/// FFmpeg's best pitch changer, when this copy of FFmpeg has it.
fn has_rubberband() -> bool {
    static R: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *R.get_or_init(|| {
        let Some(t) = crate::media::tools() else { return false };
        crate::media::command(&t.ffmpeg)
            .args(["-hide_banner", "-filters"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.split_whitespace().nth(1) == Some("rubberband")))
            .unwrap_or(false)
    })
}

/// Change the pitch by `semitones` without changing the speed.
pub fn pitch_filter(semitones: f32) -> String {
    let f = 2f64.powf(semitones.clamp(-12.0, 12.0) as f64 / 12.0);
    if has_rubberband() {
        format!("rubberband=pitch={f:.5}:pitchq=quality")
    } else {
        // Play faster or slower (pitch moves), then bring the speed back.
        format!("asetrate={:.0},aresample=48000,atempo={:.5}", 48000.0 * f, 1.0 / f)
    }
}

