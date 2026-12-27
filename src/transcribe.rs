//! "Sous-titres automatiques": what is said in a clip, written by Whisper (speech recognition
//! that works on the computer itself, nothing is sent anywhere). The program (a few MB, built
//! with Bobine's releases) and the voice model (190 MB) are downloaded the first time.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Downloading { done: u64, total: Option<u64> },
    Preparing,
    Listening(f32),
    Done(Vec<Segment>),
    Failed(String),
}

/// A piece of speech: seconds from the start of the passage listened to, and its text.
#[derive(Clone, PartialEq, Debug)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub const LANGUAGES: [(&str, &str); 6] = [("fr", "Français"), ("en", "Anglais"), ("es", "Espagnol"), ("de", "Allemand"), ("it", "Italien"), ("auto", "Reconnaître la langue")];

const MODEL_FILE: &str = "ggml-small-q5_1.bin";
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin";
const MODEL_SIZE: u64 = 190_085_487;

fn program_url() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some("https://github.com/IlyaDiallo/bobine/releases/latest/download/bobine-whisper-windows-x86_64.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("https://github.com/IlyaDiallo/bobine/releases/latest/download/bobine-whisper-linux-x86_64")
    } else {
        None
    }
}

pub fn tool_dir() -> PathBuf {
    crate::ffmpeg_install::data_dir().join("whisper")
}

pub fn program_path() -> PathBuf {
    if let Some(p) = std::env::var_os("BOBINE_WHISPER") {
        return PathBuf::from(p);
    }
    tool_dir().join(if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" })
}

pub fn model_path() -> PathBuf {
    if let Some(p) = std::env::var_os("BOBINE_WHISPER_MODEL") {
        return PathBuf::from(p);
    }
    tool_dir().join(MODEL_FILE)
}

/// Program and voice model already on this computer.
pub fn installed() -> bool {
    program_path().is_file() && std::fs::metadata(model_path()).map(|m| m.len() > 50_000_000).unwrap_or(false)
}

/// Listen to `from`..`to` (seconds) of a file in the background.
pub fn start(path: String, from: f64, to: f64, lang: &'static str, line_chars: usize, on_change: impl Fn() + Send + 'static) -> Arc<Mutex<State>> {
    let state = Arc::new(Mutex::new(State::Preparing));
    let st = state.clone();
    std::thread::spawn(move || {
        let r = run(&st, &on_change, &path, from, to, lang, line_chars);
        *st.lock().unwrap() = match r {
            Ok(segs) => State::Done(segs),
            Err(e) => State::Failed(e),
        };
        on_change();
    });
    state
}

fn download(url: &str, dest: &PathBuf, total: Option<u64>, before: u64, grand: Option<u64>, state: &Mutex<State>, on_change: &dyn Fn()) -> Result<(), String> {
    let part = dest.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let mut child = crate::media::command("curl")
        .args(["-L", "--fail", "-s", "--retry", "2", "-o"])
        .arg(&part)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "l'outil de téléchargement « curl » est introuvable sur cet ordinateur".to_string())?;
    loop {
        let size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        *state.lock().unwrap() = State::Downloading { done: before + size, total: grand };
        on_change();
        match child.try_wait() {
            Ok(Some(st)) if st.success() => break,
            Ok(Some(_)) => {
                let _ = std::fs::remove_file(&part);
                return Err("le téléchargement a échoué (vérifiez la connexion internet)".into());
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(250)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if let Some(t) = total {
        if got != t {
            let _ = std::fs::remove_file(&part);
            return Err("le fichier téléchargé est incomplet, réessayez".into());
        }
    }
    let _ = std::fs::remove_file(dest);
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

fn install(state: &Mutex<State>, on_change: &dyn Fn()) -> Result<(), String> {
    std::fs::create_dir_all(tool_dir()).map_err(|e| format!("dossier impossible à créer : {e}"))?;
    let program = program_path();
    let need_program = !program.is_file();
    let need_model = !std::fs::metadata(model_path()).map(|m| m.len() > 50_000_000).unwrap_or(false);
    let program_size = 4_000_000u64;
    let grand = Some(if need_program { program_size } else { 0 } + if need_model { MODEL_SIZE } else { 0 });
    if need_program {
        let url = program_url().ok_or("les sous-titres automatiques ne sont pas prévus pour ce système")?;
        download(url, &program, None, 0, grand, state, on_change)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755));
        }
    }
    if need_model {
        let before = if need_program { program_size } else { 0 };
        download(MODEL_URL, &model_path(), Some(MODEL_SIZE), before, grand, state, on_change)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run(state: &Mutex<State>, on_change: &dyn Fn(), path: &str, from: f64, to: f64, lang: &str, line_chars: usize) -> Result<Vec<Segment>, String> {
    let tools = crate::media::tools().ok_or("il faut d'abord installer FFmpeg (bouton en bas à droite)")?;
    if !installed() {
        install(state, on_change)?;
    }
    *state.lock().unwrap() = State::Preparing;
    on_change();
    let work = std::env::temp_dir().join(format!("bobine-sous-titres-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let wav = work.join("son.wav");
    let ok = crate::media::command(&tools.ffmpeg)
        .args(["-v", "error", "-nostdin", "-y", "-ss", &format!("{from:.3}"), "-t", &format!("{:.3}", (to - from).max(0.1)), "-i", path, "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
        .arg(&wav)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_dir_all(&work);
        return Err("le son de ce clip n'a pas pu être lu".into());
    }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    let out = work.join("texte");
    *state.lock().unwrap() = State::Listening(0.0);
    on_change();
    let mut child = crate::media::command(program_path())
        .arg("-m")
        .arg(model_path())
        .arg("-f")
        .arg(&wav)
        .args(["-l", lang, "-t", &threads.to_string(), "-ml", &(line_chars * 2).to_string(), "-sow", "-oj", "-pp", "-np", "-of"])
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("la reconnaissance de la parole ne démarre pas : {e}"))?;
    if let Some(err) = child.stderr.take() {
        use std::io::BufRead;
        for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
            if let Some(p) = line.split("progress =").nth(1).and_then(|v| v.trim().trim_end_matches('%').trim().parse::<f32>().ok()) {
                *state.lock().unwrap() = State::Listening((p / 100.0).clamp(0.0, 1.0));
                on_change();
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let json = std::fs::read_to_string(work.join("texte.json"));
    let _ = std::fs::remove_dir_all(&work);
    if !status.success() {
        return Err("la reconnaissance de la parole s'est arrêtée sur une erreur".into());
    }
    let json = json.map_err(|_| "la reconnaissance de la parole n'a rien rendu".to_string())?;
    Ok(parse(&json, line_chars))
}

/// The pieces of speech in Whisper's JSON answer, with the text cut into lines.
pub fn parse(json: &str, line_chars: usize) -> Vec<Segment> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let Some(list) = v.get("transcription").and_then(|t| t.as_array()) else { return Vec::new() };
    list.iter()
        .filter_map(|s| {
            let from = s.pointer("/offsets/from")?.as_f64()? / 1000.0;
            let to = s.pointer("/offsets/to")?.as_f64()? / 1000.0;
            let text = s.get("text")?.as_str()?.trim().to_string();
            // Not speech: silence marks, music notes, or nothing at all.
            let bare = text.trim_matches(|c: char| !c.is_alphanumeric());
            if bare.is_empty() || text.starts_with('[') && text.ends_with(']') || text.starts_with('(') && text.ends_with(')') && !text[1..].contains('(') {
                return None;
            }
            Some(Segment { start: from, end: to.max(from + 0.2), text: wrap(&text, line_chars) })
        })
        .collect()
}

/// Cut a text into lines of at most `max` characters, at spaces.
pub fn wrap(text: &str, max: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= max => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines.join("\n")
}

/// Subtitles from a .srt file (CapCut, YouTube…): times in seconds and text, in order.
pub fn parse_srt(bytes: &[u8]) -> Vec<Segment> {
    // UTF-8 (with or without its mark), else the old Western encoding (each byte a letter).
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    };
    let time = |s: &str| -> Option<f64> {
        let s = s.trim().replace(',', ".");
        let mut parts = s.split(':').rev();
        let sec: f64 = parts.next()?.trim().parse().ok()?;
        let min: f64 = parts.next().map(|m| m.trim().parse().ok()).unwrap_or(Some(0.0))?;
        let hour: f64 = parts.next().map(|h| h.trim().parse().ok()).unwrap_or(Some(0.0))?;
        Some(hour * 3600.0 + min * 60.0 + sec)
    };
    // Formatting marks: <i>, </b>, <font …>, {\an8}…
    let clean = |l: &str| -> String {
        let mut out = String::new();
        let mut skip: Option<char> = None;
        for ch in l.chars() {
            match (skip, ch) {
                (None, '<') => skip = Some('>'),
                (None, '{') => skip = Some('}'),
                (Some(end), c) if c == end => skip = None,
                (Some(_), _) => {}
                (None, c) => out.push(c),
            }
        }
        out.trim().to_string()
    };
    let mut segs = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if let Some((a, b)) = lines[i].split_once("-->") {
            let b = b.split_whitespace().next().unwrap_or("");
            if let (Some(start), Some(end)) = (time(a), time(b)) {
                let mut body = Vec::new();
                i += 1;
                while i < lines.len() && !lines[i].trim().is_empty() {
                    // A block without its blank line: the next number and time line start a new one.
                    if lines[i].trim().chars().all(|c| c.is_ascii_digit()) && lines.get(i + 1).is_some_and(|n| n.contains("-->")) {
                        break;
                    }
                    let l = clean(lines[i]);
                    if !l.is_empty() {
                        body.push(l);
                    }
                    i += 1;
                }
                if !body.is_empty() && end > start {
                    segs.push(Segment { start, end, text: body.join("\n") });
                }
                continue;
            }
        }
        i += 1;
    }
    segs.sort_by(|a, b| a.start.total_cmp(&b.start));
    segs
}
