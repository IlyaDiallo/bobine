//! Sound in the preview: FFmpeg mixes the audio, and it is played through the system's sound
//! output (ALSA, which PipeWire and PulseAudio also serve). The playback position is reported
//! back so the picture follows the sound.

use crate::media;
use crate::model::*;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub const RATE: u32 = 48_000;

pub struct Playback {
    stop: Arc<AtomicBool>,
    pos: Arc<AtomicU64>,
    finished: Arc<AtomicBool>,
    has_clock: bool,
    started: Instant,
    /// Project time where this sound stops and must be started again (more clips follow).
    pub until: f64,
    /// Keeps the filter graph's temporary file while FFmpeg runs.
    graph: Option<crate::mix::Graph>,
}

impl Playback {
    /// Seconds of sound already heard, once the sound has started.
    pub fn clock(&self) -> Option<f64> {
        let v = f64::from_bits(self.pos.load(Ordering::Relaxed));
        if v.is_nan() || self.finished.load(Ordering::Relaxed) || !self.has_clock {
            None
        } else {
            Some(v.max(0.0))
        }
    }
    /// True while FFmpeg is still opening the files (the picture should wait).
    pub fn waiting(&self) -> bool {
        self.has_clock
            && f64::from_bits(self.pos.load(Ordering::Relaxed)).is_nan()
            && !self.finished.load(Ordering::Relaxed)
            && self.started.elapsed().as_secs_f64() < 1.5
    }
    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Play the project's mix from `start` (seconds) to `end`. With many clips, only the first ones
/// are played: the playback's `until` tells when to start it again.
pub fn play_project(p: &Project, start: f64, end: f64) -> Option<Playback> {
    let (parts, until) = crate::mix::window(crate::mix::parts(p, start, end), start, end);
    if parts.is_empty() {
        return None;
    }
    let g = crate::mix::graph(&parts, 0);
    let mut args = g.args.clone();
    args.extend(["-t".into(), format!("{:.3}", (until - start).max(0.05))]);
    let mut pb = start_ffmpeg(args)?;
    pb.until = until;
    pb.graph = Some(g);
    Some(pb)
}

/// Play one file from `from` to `to` (seconds inside the file).
pub fn play_file(path: &str, from: f64, to: Option<f64>) -> Option<Playback> {
    let mut args: Vec<String> = vec!["-ss".into(), format!("{:.3}", from.max(0.0)), "-i".into(), path.into(), "-vn".into()];
    if let Some(to) = to {
        args.extend(["-t".into(), format!("{:.3}", (to - from).max(0.05))]);
    }
    start_ffmpeg(args)
}

fn start_ffmpeg(args: Vec<String>) -> Option<Playback> {
    let tools = media::tools()?;
    let mut cmd = crate::media::command(&tools.ffmpeg);
    cmd.args(["-v", "error", "-nostdin"]).args(&args);
    cmd.args(["-ac", "2", "-ar", &RATE.to_string(), "-f", "s16le", "-"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let stop = Arc::new(AtomicBool::new(false));
    let pos = Arc::new(AtomicU64::new(f64::NAN.to_bits()));
    let finished = Arc::new(AtomicBool::new(false));
    if let Some(alsa) = alsa() {
        let child = cmd.spawn().ok()?;
        let (s, p, f) = (stop.clone(), pos.clone(), finished.clone());
        std::thread::spawn(move || {
            run_alsa(alsa, child, &s, &p);
            f.store(true, Ordering::Relaxed);
        });
        return Some(Playback { stop, pos, finished, has_clock: true, started: Instant::now(), until: f64::INFINITY, graph: None });
    }
    // Windows: its built-in sound output (always there), with a precise clock like ALSA.
    #[cfg(windows)]
    {
        let child = cmd.spawn().ok()?;
        let (s, p, f) = (stop.clone(), pos.clone(), finished.clone());
        std::thread::spawn(move || {
            winmm::run(child, &s, &p);
            f.store(true, Ordering::Relaxed);
        });
        return Some(Playback { stop, pos, finished, has_clock: true, started: Instant::now(), until: f64::INFINITY, graph: None });
    }
    // Other systems: hand the sound to ffplay if it is there. No precise clock then.
    #[allow(unreachable_code)]
    let ffplay = std::path::Path::new(&tools.ffmpeg).with_file_name(if cfg!(windows) { "ffplay.exe" } else { "ffplay" });
    let player = if ffplay.exists() { ffplay.to_string_lossy().into_owned() } else { "ffplay".into() };
    let mut child = cmd.spawn().ok()?;
    let out = child.stdout.take()?;
    let mut play = crate::media::command(player)
        .args(["-v", "error", "-nodisp", "-autoexit", "-f", "s16le", "-ar", &RATE.to_string(), "-ch_layout", "stereo", "-i", "-"])
        .stdin(Stdio::from(out))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (s, f) = (stop.clone(), finished.clone());
    std::thread::spawn(move || {
        loop {
            if s.load(Ordering::Relaxed) {
                let _ = play.kill();
                let _ = child.kill();
                break;
            }
            if let Ok(Some(_)) = play.try_wait() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
        let _ = play.wait();
        f.store(true, Ordering::Relaxed);
    });
    Some(Playback { stop, pos, finished, has_clock: false, started: Instant::now(), until: f64::INFINITY, graph: None })
}

// ---------- Windows sound output (WinMM, part of every Windows) ----------

#[cfg(windows)]
mod winmm {
    use super::RATE;
    use std::io::Read;
    use std::process::Child;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    #[repr(C)]
    struct WaveFormatEx {
        format_tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        data: *mut u8,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut WaveHdr,
        reserved: usize,
    }

    #[repr(C)]
    struct MmTime {
        kind: u32,
        value: u32,
        extra: u32,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutOpen(h: *mut isize, device: u32, fmt: *const WaveFormatEx, callback: usize, instance: usize, flags: u32) -> u32;
        fn waveOutPrepareHeader(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutUnprepareHeader(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutWrite(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutReset(h: isize) -> u32;
        fn waveOutClose(h: isize) -> u32;
        fn waveOutGetPosition(h: isize, t: *mut MmTime, size: u32) -> u32;
    }

    const WAVE_MAPPER: u32 = u32::MAX;
    const WHDR_DONE: u32 = 1;
    const TIME_SAMPLES: u32 = 2;
    /// 4 buffers of 1/20 s: little delay, no gaps.
    const BUFFERS: usize = 4;
    const FRAMES: usize = RATE as usize / 20;

    fn done(h: &WaveHdr) -> bool {
        unsafe { std::ptr::read_volatile(&h.flags) & WHDR_DONE != 0 }
    }

    pub fn run(mut child: Child, stop: &AtomicBool, pos: &AtomicU64) {
        let Some(mut out) = child.stdout.take() else { return };
        let fmt = WaveFormatEx { format_tag: 1, channels: 2, samples_per_sec: RATE, avg_bytes_per_sec: RATE * 4, block_align: 4, bits_per_sample: 16, cb_size: 0 };
        let mut dev: isize = 0;
        if unsafe { waveOutOpen(&mut dev, WAVE_MAPPER, &fmt, 0, 0, 0) } != 0 {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        let hsize = std::mem::size_of::<WaveHdr>() as u32;
        let mut bufs: Vec<Vec<u8>> = (0..BUFFERS).map(|_| vec![0u8; FRAMES * 4]).collect();
        let mut hdrs: Vec<Box<WaveHdr>> = (0..BUFFERS)
            .map(|_| Box::new(WaveHdr { data: std::ptr::null_mut(), buffer_length: 0, bytes_recorded: 0, user: 0, flags: WHDR_DONE, loops: 0, next: std::ptr::null_mut(), reserved: 0 }))
            .collect();
        let mut prepared = [false; BUFFERS];
        let mut queued_any = false;
        let mut ended = false;
        let mut k = 0;
        let report = |dev: isize| {
            let mut t = MmTime { kind: TIME_SAMPLES, value: 0, extra: 0 };
            if unsafe { waveOutGetPosition(dev, &mut t, std::mem::size_of::<MmTime>() as u32) } == 0 && t.kind == TIME_SAMPLES {
                pos.store((t.value as f64 / RATE as f64).to_bits(), Ordering::Relaxed);
            }
        };
        while !stop.load(Ordering::Relaxed) && !ended {
            // Wait for this buffer to be played before filling it again.
            while !done(&hdrs[k]) && !stop.load(Ordering::Relaxed) {
                if queued_any {
                    report(dev);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if prepared[k] {
                unsafe { waveOutUnprepareHeader(dev, &mut *hdrs[k], hsize) };
                prepared[k] = false;
            }
            let buf = &mut bufs[k];
            let mut filled = 0;
            while filled < buf.len() {
                match out.read(&mut buf[filled..]) {
                    Ok(0) | Err(_) => {
                        ended = true;
                        break;
                    }
                    Ok(n) => filled += n,
                }
            }
            let filled = filled / 4 * 4;
            if filled > 0 {
                let h = &mut hdrs[k];
                h.data = buf.as_mut_ptr();
                h.buffer_length = filled as u32;
                h.flags = 0;
                unsafe {
                    if waveOutPrepareHeader(dev, &mut **h, hsize) == 0 {
                        prepared[k] = true;
                        if waveOutWrite(dev, &mut **h, hsize) == 0 {
                            queued_any = true;
                        } else {
                            h.flags = WHDR_DONE;
                        }
                    } else {
                        h.flags = WHDR_DONE;
                    }
                }
            }
            k = (k + 1) % BUFFERS;
        }
        // Let the end play out, unless stopped.
        while !stop.load(Ordering::Relaxed) && hdrs.iter().any(|h| !done(h)) {
            report(dev);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        unsafe {
            waveOutReset(dev);
            for (i, h) in hdrs.iter_mut().enumerate() {
                if prepared[i] {
                    waveOutUnprepareHeader(dev, &mut **h, hsize);
                }
            }
            waveOutClose(dev);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

// ---------- ALSA, loaded at run time (no build-time dependency) ----------

type Pcm = *mut std::ffi::c_void;

struct Alsa {
    _lib: libloading::Library,
    open: unsafe extern "C" fn(*mut Pcm, *const std::ffi::c_char, i32, i32) -> i32,
    set_params: unsafe extern "C" fn(Pcm, i32, i32, u32, u32, i32, u32) -> i32,
    writei: unsafe extern "C" fn(Pcm, *const std::ffi::c_void, std::ffi::c_ulong) -> std::ffi::c_long,
    readi: unsafe extern "C" fn(Pcm, *mut std::ffi::c_void, std::ffi::c_ulong) -> std::ffi::c_long,
    recover: unsafe extern "C" fn(Pcm, i32, i32) -> i32,
    delay: unsafe extern "C" fn(Pcm, *mut std::ffi::c_long) -> i32,
    drop_: unsafe extern "C" fn(Pcm) -> i32,
    drain: unsafe extern "C" fn(Pcm) -> i32,
    close: unsafe extern "C" fn(Pcm) -> i32,
}

fn alsa() -> Option<&'static Alsa> {
    static A: OnceLock<Option<Alsa>> = OnceLock::new();
    A.get_or_init(|| unsafe {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let lib = libloading::Library::new("libasound.so.2").ok()?;
        macro_rules! sym {
            ($n:literal) => {
                *lib.get($n).ok()?
            };
        }
        Some(Alsa {
            open: sym!(b"snd_pcm_open\0"),
            set_params: sym!(b"snd_pcm_set_params\0"),
            writei: sym!(b"snd_pcm_writei\0"),
            readi: sym!(b"snd_pcm_readi\0"),
            recover: sym!(b"snd_pcm_recover\0"),
            delay: sym!(b"snd_pcm_delay\0"),
            drop_: sym!(b"snd_pcm_drop\0"),
            drain: sym!(b"snd_pcm_drain\0"),
            close: sym!(b"snd_pcm_close\0"),
            _lib: lib,
        })
    })
    .as_ref()
}

const SND_PCM_STREAM_PLAYBACK: i32 = 0;
const SND_PCM_STREAM_CAPTURE: i32 = 1;
const SND_PCM_FORMAT_S16_LE: i32 = 2;
const SND_PCM_ACCESS_RW_INTERLEAVED: i32 = 3;

fn run_alsa(a: &Alsa, mut child: Child, stop: &AtomicBool, pos: &AtomicU64) {
    let Some(mut out) = child.stdout.take() else { return };
    let mut pcm: Pcm = std::ptr::null_mut();
    let ok = unsafe {
        (a.open)(&mut pcm, c"default".as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) >= 0
            && (a.set_params)(pcm, SND_PCM_FORMAT_S16_LE, SND_PCM_ACCESS_RW_INTERLEAVED, 2, RATE, 1, 120_000) >= 0
    };
    if !ok {
        if !pcm.is_null() {
            unsafe { (a.close)(pcm) };
        }
        let _ = child.kill();
        let _ = child.wait();
        return;
    }
    const FRAMES: usize = 1024;
    let mut buf = vec![0u8; FRAMES * 4];
    let mut written: u64 = 0;
    let mut ended = false;
    while !stop.load(Ordering::Relaxed) {
        // Fill one chunk (FFmpeg may hand over less at a time).
        let mut filled = 0;
        while filled < buf.len() {
            match out.read(&mut buf[filled..]) {
                Ok(0) | Err(_) => {
                    ended = true;
                    break;
                }
                Ok(n) => filled += n,
            }
        }
        let frames = filled / 4;
        let mut off = 0;
        while off < frames && !stop.load(Ordering::Relaxed) {
            let r = unsafe { (a.writei)(pcm, buf[off * 4..].as_ptr() as *const _, (frames - off) as std::ffi::c_ulong) };
            if r < 0 {
                if unsafe { (a.recover)(pcm, r as i32, 1) } < 0 {
                    ended = true;
                    break;
                }
                continue;
            }
            off += r as usize;
            written += r as u64;
            let mut d: std::ffi::c_long = 0;
            let pending = if unsafe { (a.delay)(pcm, &mut d) } >= 0 { d.max(0) as u64 } else { 0 };
            let heard = written.saturating_sub(pending) as f64 / RATE as f64;
            pos.store(heard.to_bits(), Ordering::Relaxed);
        }
        if ended {
            break;
        }
    }
    unsafe {
        if stop.load(Ordering::Relaxed) {
            (a.drop_)(pcm);
        } else {
            (a.drain)(pcm);
        }
        (a.close)(pcm);
    }
    let _ = child.kill();
    let _ = child.wait();
}

// ---------- recording from the microphone ----------

/// A sound being recorded from the system's microphone into a WAV file (mono, 48 kHz).
pub struct Recording {
    stop: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    frames: Arc<AtomicU64>,
    result: Arc<Mutex<Option<Result<std::path::PathBuf, String>>>>,
    pub path: std::path::PathBuf,
    pub has_meter: bool,
}

impl Recording {
    pub fn seconds(&self) -> f64 {
        self.frames.load(Ordering::Relaxed) as f64 / RATE as f64
    }
    /// Loudness of the last moment, 0..1 (for the level meter).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    /// The finished file (or why it failed), once recording has ended.
    pub fn take_result(&self) -> Option<Result<std::path::PathBuf, String>> {
        self.result.lock().ok()?.take()
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn wav_header(data_bytes: u32) -> [u8; 44] {
    let mut h = [0u8; 44];
    let byte_rate = RATE * 2;
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data_bytes).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&1u16.to_le_bytes());
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    h
}

/// Start recording the microphone into `path`.
pub fn record(path: std::path::PathBuf) -> Result<Recording, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("dossier impossible à créer : {e}"))?;
    }
    let rec = Recording {
        stop: Arc::new(AtomicBool::new(false)),
        level: Arc::new(AtomicU32::new(0)),
        frames: Arc::new(AtomicU64::new(0)),
        result: Arc::new(Mutex::new(None)),
        path: path.clone(),
        has_meter: alsa().is_some(),
    };
    let (stop, level, frames, result) = (rec.stop.clone(), rec.level.clone(), rec.frames.clone(), rec.result.clone());
    if let Some(a) = alsa() {
        // Open the microphone here, so a missing one is reported at once.
        let mut pcm: Pcm = std::ptr::null_mut();
        let ok = unsafe {
            (a.open)(&mut pcm, c"default".as_ptr(), SND_PCM_STREAM_CAPTURE, 0) >= 0
                && (a.set_params)(pcm, SND_PCM_FORMAT_S16_LE, SND_PCM_ACCESS_RW_INTERLEAVED, 1, RATE, 1, 100_000) >= 0
        };
        if !ok {
            if !pcm.is_null() {
                unsafe { (a.close)(pcm) };
            }
            return Err("aucun micro n'a pu être ouvert. Vérifiez qu'un micro est branché et autorisé dans les réglages du son.".into());
        }
        let pcm_addr = pcm as usize;
        std::thread::spawn(move || {
            let pcm = pcm_addr as Pcm;
            let r = capture_alsa(a, pcm, &path, &stop, &level, &frames);
            unsafe {
                (a.drop_)(pcm);
                (a.close)(pcm);
            }
            if let Ok(mut g) = result.lock() {
                *g = Some(r.map(|_| path));
            }
        });
        return Ok(rec);
    }
    // Other systems: FFmpeg records from the default input device.
    let tools = media::tools().ok_or("FFmpeg est nécessaire pour enregistrer sur ce système.")?;
    let input: Vec<String> = if cfg!(target_os = "macos") {
        vec!["-f".into(), "avfoundation".into(), "-i".into(), ":0".into()]
    } else if cfg!(windows) {
        let name = windows_mic(&tools.ffmpeg).ok_or("aucun micro trouvé.")?;
        vec!["-f".into(), "dshow".into(), "-i".into(), format!("audio={name}")]
    } else {
        vec!["-f".into(), "pulse".into(), "-i".into(), "default".into()]
    };
    let mut child = crate::media::command(&tools.ffmpeg)
        .args(["-v", "error", "-y"])
        .args(&input)
        .args(["-ac", "1", "-ar", &RATE.to_string(), "-c:a", "pcm_s16le"])
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("FFmpeg n'a pas pu démarrer : {e}"))?;
    std::thread::spawn(move || {
        let started = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) {
                if let Some(mut i) = child.stdin.take() {
                    use std::io::Write;
                    let _ = i.write_all(b"q");
                }
                break;
            }
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
            frames.store((started.elapsed().as_secs_f64() * RATE as f64) as u64, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let out = child.wait_with_output();
        let r = match out {
            Ok(_) if path.exists() => Ok(path),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("enregistrement impossible").to_string()),
            Err(e) => Err(e.to_string()),
        };
        if let Ok(mut g) = result.lock() {
            *g = Some(r);
        }
    });
    Ok(rec)
}

fn windows_mic(ffmpeg: &str) -> Option<String> {
    let o = crate::media::command(ffmpeg).args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]).output().ok()?;
    let text = String::from_utf8_lossy(&o.stderr).into_owned();
    text.lines().find(|l| l.contains("(audio)")).and_then(|l| l.split('"').nth(1)).map(|s| s.to_string())
}

fn capture_alsa(a: &Alsa, pcm: Pcm, path: &std::path::Path, stop: &AtomicBool, level: &AtomicU32, frames: &AtomicU64) -> Result<(), String> {
    use std::io::{Seek, SeekFrom, Write};
    let file = std::fs::File::create(path).map_err(|e| format!("fichier impossible à créer : {e}"))?;
    let mut w = std::io::BufWriter::new(file);
    w.write_all(&wav_header(0)).map_err(|e| e.to_string())?;
    const CHUNK: usize = 2400; // 50 ms
    let mut buf = vec![0i16; CHUNK];
    let mut total: u64 = 0;
    let mut bytes = Vec::with_capacity(CHUNK * 2);
    while !stop.load(Ordering::Relaxed) {
        let r = unsafe { (a.readi)(pcm, buf.as_mut_ptr() as *mut _, CHUNK as std::ffi::c_ulong) };
        if r < 0 {
            if unsafe { (a.recover)(pcm, r as i32, 1) } < 0 {
                break;
            }
            continue;
        }
        let n = r as usize;
        let peak = buf[..n].iter().map(|v| (*v as i32).unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0;
        level.store(peak.to_bits(), Ordering::Relaxed);
        bytes.clear();
        for v in &buf[..n] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        w.write_all(&bytes).map_err(|e| e.to_string())?;
        total += n as u64;
        frames.store(total, Ordering::Relaxed);
    }
    let data = (total * 2).min(u32::MAX as u64 - 64) as u32;
    let mut f = w.into_inner().map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    f.write_all(&wav_header(data)).map_err(|e| e.to_string())?;
    if total == 0 {
        return Err("le micro n'a rien envoyé.".into());
    }
    Ok(())
}
