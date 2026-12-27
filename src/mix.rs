//! The project's sound mix as FFmpeg arguments.
//!
//! Each audible clip opens its file at the right place (so FFmpeg does not decode it from the
//! start), the filter graph goes through a temporary file when it is long, and projects with many
//! clips are mixed in groups first: Windows refuses command lines over 32 767 characters.

use crate::model::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Most clips mixed by one FFmpeg run.
pub const GROUP: usize = 40;
/// Longest filter graph written on the command line itself.
const INLINE_GRAPH: usize = 6000;
const STEREO: &str = "aformat=sample_rates=48000:channel_layouts=stereo";

/// One sound of the mix: a part of a file, changed and placed at its time.
#[derive(Clone, Debug)]
pub struct Part {
    pub path: String,
    /// Where FFmpeg starts reading the file, and for how long.
    pub seek: f64,
    pub dur: Option<f64>,
    /// Filters from the file's sound to the placed sound (no labels around it).
    pub chain: String,
    /// Project time where this sound starts.
    pub start: f64,
}

/// A temporary file, removed when dropped.
pub struct TempFile(pub PathBuf);

impl TempFile {
    pub fn new(ext: &str) -> TempFile {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        TempFile(std::env::temp_dir().join(format!("bobine-{}-{n}.{ext}", std::process::id())))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// FFmpeg arguments mixing some parts into the output label [aout].
pub struct Graph {
    pub args: Vec<String>,
    _file: Option<TempFile>,
}

/// Files whose seeking is only approximate: they are read from the start, as before.
fn seeks_well(path: &str) -> bool {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    !matches!(ext.as_str(), "mp3" | "mp2" | "aac" | "adts" | "ac3")
}

/// Every audible clip between `start` and `end`, in time order.
pub fn parts(p: &Project, start: f64, end: f64) -> Vec<Part> {
    let mut out = Vec::new();
    for (k, c) in p.clips.iter().enumerate() {
        let Some(m) = p.media(c.media) else { continue };
        let Some(path) = &m.path else { continue };
        if !m.has_audio || c.muted || c.volume <= 0.0 || p.tracks.get(c.track).map(|t| t.muted).unwrap_or(false) {
            continue;
        }
        if c.end() <= start || c.start >= end {
            continue;
        }
        let delay = ((c.start - start).max(0.0) * 1000.0).round() as u64;
        let skip_out = (start - c.start).max(0.0);
        let from = c.src_in + skip_out * c.speed;
        let seek = if seeks_well(path) { (from - 0.5).max(0.0) } else { 0.0 };
        let mut chain = format!("atrim=start={:.3}:end={:.3},asetpts=N/SR/TB", from - seek, c.src_out - seek);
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
        chain += &format!(",{STEREO}");
        if c.pitch.abs() >= 0.05 {
            let shift = crate::export::pitch_filter(c.pitch);
            if c.pitch_voice_only {
                // The voice sits in the middle of the sound and in the 120–6000 Hz band: that part is
                // taken out, changed, and put back over the rest (left exactly as it was).
                chain += &format!(
                    ",asplit=2[po{k}][pm{k}];\
                     [pm{k}]pan=mono|c0=0.5*c0+0.5*c1,highpass=f=120,highpass=f=120,lowpass=f=6000,lowpass=f=6000,asplit=2[pb{k}][pv{k}];\
                     [po{k}][pb{k}]amerge=inputs=2,pan=stereo|c0=c0-c2|c1=c1-c2[pr{k}];\
                     [pv{k}]{shift},pan=stereo|c0=c0|c1=c0[ps{k}];\
                     [pr{k}][ps{k}]amix=inputs=2:normalize=0:duration=first"
                );
            } else {
                chain += &format!(",{shift}");
            }
            chain += &format!(",{STEREO}");
        }
        chain += &format!(",adelay={delay}|{delay}");
        let dur = c.src_out - seek + 0.5;
        out.push(Part { path: path.clone(), seek, dur: Some(dur), chain, start: c.start.max(start) });
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

/// Mix the labelled sounds into [aout]. The timestamps are rebuilt from the sample count:
/// some camera and MP3 files carry odd ones, which otherwise cut the sound short in the MP4.
pub fn mix_filter(labels: &[String]) -> String {
    format!("{}amix=inputs={}:normalize=0:duration=longest,asetpts=N/SR/TB[aout]", labels.join(""), labels.len())
}

/// The graph's text alone (inputs numbered from `first`).
pub fn graph_text(parts: &[Part], first: usize) -> String {
    graph_text_with(parts, first, false)
}

/// Same, with endless silence after the sounds when `pad` (the output must then be cut with -t).
fn graph_text_with(parts: &[Part], first: usize, pad: bool) -> String {
    let mut filters = Vec::new();
    let mut labels = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let n = first + i;
        filters.push(format!("[{n}:a]{}[a{n}]", part.chain));
        labels.push(format!("[a{n}]"));
    }
    let mut mix = mix_filter(&labels);
    if pad {
        mix = mix.replace("[aout]", ",apad[aout]");
    }
    filters.push(mix);
    filters.join(";")
}

/// The input arguments for these parts.
pub fn input_args(parts: &[Part]) -> Vec<String> {
    let mut args = Vec::new();
    for part in parts {
        if part.seek > 0.0 {
            args.extend(["-ss".into(), format!("{:.3}", part.seek)]);
        }
        if let Some(d) = part.dur {
            args.extend(["-t".into(), format!("{d:.3}")]);
        }
        args.extend(["-i".into(), part.path.clone()]);
    }
    args
}

/// Inputs, filter graph and "-map [aout]" for these parts (inputs numbered from `first`).
pub fn graph(parts: &[Part], first: usize) -> Graph {
    graph_with(parts, first, false)
}

/// Same, with silence after the last sound (to be cut with -t).
pub fn graph_padded(parts: &[Part], first: usize) -> Graph {
    graph_with(parts, first, true)
}

fn graph_with(parts: &[Part], first: usize, pad: bool) -> Graph {
    let mut args = input_args(parts);
    let text = graph_text_with(parts, first, pad);
    let mut file = None;
    if text.len() <= INLINE_GRAPH {
        args.extend(["-filter_complex".into(), text]);
    } else {
        let f = TempFile::new("txt");
        match std::fs::write(&f.0, &text) {
            Ok(()) => {
                args.extend([script_option().into(), f.0.to_string_lossy().into_owned()]);
                file = Some(f);
            }
            Err(_) => args.extend(["-filter_complex".into(), text]),
        }
    }
    args.extend(["-map".into(), "[aout]".into()]);
    Graph { args, _file: file }
}

/// How this FFmpeg reads a filter graph from a file (the option changed in FFmpeg 7).
fn script_option() -> &'static str {
    static O: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    O.get_or_init(|| {
        let major = crate::media::tools().and_then(|t| {
            let o = crate::media::command(&t.ffmpeg).arg("-version").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            let v = text.lines().next()?.split_whitespace().nth(2)?.trim_start_matches(['n', 'N']).to_string();
            v.split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u32>().ok()
        });
        match major {
            Some(v) if v < 7 => "-filter_complex_script",
            _ => "-/filter_complex",
        }
    })
}

/// Bring the number of parts down to at most `GROUP` by mixing groups of them into temporary
/// FLAC files first. The files are kept in `temps` (removed when it is dropped).
pub fn premix(mut parts: Vec<Part>, temps: &mut Vec<TempFile>, cancel: &AtomicBool) -> Result<Vec<Part>, String> {
    if parts.len() <= GROUP {
        return Ok(parts);
    }
    let tools = crate::media::tools().ok_or("FFmpeg n'est pas installé")?;
    while parts.len() > GROUP {
        let mut next = Vec::new();
        for group in parts.chunks(GROUP) {
            if cancel.load(Ordering::Relaxed) {
                return Err("annulé".into());
            }
            let f = TempFile::new("flac");
            let g = graph(group, 0);
            let out = crate::media::command(&tools.ffmpeg)
                .args(["-y", "-v", "error", "-nostdin"])
                .args(&g.args)
                .args(["-c:a", "flac"])
                .arg(&f.0)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .output()
                .map_err(|e| format!("FFmpeg n'a pas démarré : {e}"))?;
            if !out.status.success() {
                let msg = String::from_utf8_lossy(&out.stderr);
                return Err(crate::render::shorten(msg.lines().last().unwrap_or("échec du mélange du son"), 160));
            }
            next.push(Part {
                path: f.0.to_string_lossy().into_owned(),
                seek: 0.0,
                dur: None,
                chain: STEREO.into(),
                start: group.iter().map(|x| x.start).fold(f64::INFINITY, f64::min),
            });
            temps.push(f);
        }
        parts = next;
    }
    Ok(parts)
}

/// For live playback: the parts heard from `start`, at most about `GROUP` of them, and the time
/// where the next ones begin (the sound must be restarted there).
pub fn window(mut parts: Vec<Part>, start: f64, end: f64) -> (Vec<Part>, f64) {
    if parts.len() <= GROUP {
        return (parts, end);
    }
    // Leave at least one second of sound, even when many clips start together.
    let until = parts.iter().skip(GROUP).map(|x| x.start).find(|t| *t > start + 1.0).unwrap_or(end).min(end);
    parts.retain(|x| x.start < until);
    (parts, until)
}
