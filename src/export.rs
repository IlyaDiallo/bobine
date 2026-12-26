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
}

impl Codec {
    pub fn label(self) -> &'static str {
        match self {
            Codec::H264 => "MP4 – H.264 (le plus compatible)",
            Codec::H265 => "MP4 – H.265 (fichier plus léger)",
            Codec::Vp9 => "WebM – VP9 (pour le web)",
            Codec::PngSequence => "Suite d'images PNG (sans FFmpeg)",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Codec::H264 | Codec::H265 => "mp4",
            Codec::Vp9 => "webm",
            Codec::PngSequence => "",
        }
    }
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
    let mut cmd = crate::media::command(&tools.ffmpeg);
    cmd.args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{}", s.fps), "-i", "-"]);
    // Audio: every clip with sound, placed at its time.
    let (inputs, mut filters, labels) = audio_graph(p, s.start, s.end, 1);
    for i in &inputs {
        cmd.args(["-i", i]);
    }
    if !labels.is_empty() {
        filters.push(mix_filter(&labels));
        cmd.args(["-filter_complex", &filters.join(";"), "-map", "0:v", "-map", "[aout]"]);
    }
    match s.codec {
        Codec::H264 => cmd.args(["-c:v", "libx264", "-preset", "medium", "-crf", &s.crf.to_string(), "-pix_fmt", "yuv420p"]),
        Codec::H265 => cmd.args(["-c:v", "libx265", "-preset", "medium", "-crf", &s.crf.to_string(), "-pix_fmt", "yuv420p", "-tag:v", "hvc1"]),
        _ => cmd.args(["-c:v", "libvpx-vp9", "-b:v", "0", "-crf", &s.crf.to_string(), "-pix_fmt", "yuv420p"]),
    };
    if !labels.is_empty() {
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

/// FFmpeg audio graph mixing every audible clip between `start` and `end`, each placed at its time.
/// Returns the input files, the filter chains and their output labels (inputs numbered from `first`).
pub fn audio_graph(p: &Project, start: f64, end: f64, first: usize) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut inputs = Vec::new();
    let mut filters = Vec::new();
    let mut labels = Vec::new();
    let mut input = first;
    for c in &p.clips {
        let Some(m) = p.media(c.media) else { continue };
        let Some(path) = &m.path else { continue };
        if !m.has_audio || c.muted || c.volume <= 0.0 || p.tracks.get(c.track).map(|t| t.muted).unwrap_or(false) {
            continue;
        }
        if c.end() <= start || c.start >= end {
            continue;
        }
        inputs.push(path.clone());
        let delay = ((c.start - start).max(0.0) * 1000.0).round() as u64;
        let skip_out = (start - c.start).max(0.0);
        let mut chain = format!("[{input}:a]atrim=start={:.3}:end={:.3},asetpts=N/SR/TB", c.src_in + skip_out * c.speed, c.src_out);
        let mut sp = c.speed;
        while sp > 2.0 {
            chain += ",atempo=2.0";
            sp /= 2.0;
        }
        while sp < 0.5 {
            chain += ",atempo=0.5";
            sp /= 0.5;
        }
        if (sp - 1.0).abs() > 1e-3 {
            chain += &format!(",atempo={sp:.4}");
        }
        chain += &format!(",volume={:.3}", c.volume);
        if c.fade_in > skip_out {
            chain += &format!(",afade=t=in:d={:.3}", c.fade_in - skip_out);
        }
        if c.fade_out > 0.0 {
            let st = (c.duration() - c.fade_out - skip_out).max(0.0);
            chain += &format!(",afade=t=out:st={:.3}:d={:.3}", st, c.fade_out.min(c.duration() - skip_out));
        }
        chain += ",aformat=sample_rates=48000:channel_layouts=stereo";
        let n = input;
        if c.pitch.abs() >= 0.05 {
            let shift = pitch_filter(c.pitch);
            if c.pitch_voice_only {
                // The voice sits in the middle of the sound and in the 120–6000 Hz band: that part is
                // taken out, changed, and put back over the rest (left exactly as it was).
                chain += &format!(
                    ",asplit=2[po{n}][pm{n}];\
                     [pm{n}]pan=mono|c0=0.5*c0+0.5*c1,highpass=f=120,highpass=f=120,lowpass=f=6000,lowpass=f=6000,asplit=2[pb{n}][pv{n}];\
                     [po{n}][pb{n}]amerge=inputs=2,pan=stereo|c0=c0-c2|c1=c1-c2[pr{n}];\
                     [pv{n}]{shift},pan=stereo|c0=c0|c1=c0[ps{n}];\
                     [pr{n}][ps{n}]amix=inputs=2:normalize=0:duration=first"
                );
            } else {
                chain += &format!(",{shift}");
            }
            chain += ",aformat=sample_rates=48000:channel_layouts=stereo";
        }
        chain += &format!(",adelay={delay}|{delay}[a{input}]");
        filters.push(chain);
        labels.push(format!("[a{input}]"));
        input += 1;
    }
    (inputs, filters, labels)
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

/// Mix the labelled sounds into [aout]. The timestamps are rebuilt from the sample count:
/// some camera and MP3 files carry odd ones, which otherwise cut the sound short in the MP4.
pub fn mix_filter(labels: &[String]) -> String {
    format!("{}amix=inputs={}:normalize=0:duration=longest,asetpts=N/SR/TB[aout]", labels.join(""), labels.len())
}
