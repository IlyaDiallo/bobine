//! One-click FFmpeg install into the user's own folder (no administrator password).
//! Uses the system's `curl` and `tar`, present on current Linux, macOS and Windows 10+.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

#[derive(Clone, PartialEq, Debug)]
pub enum InstallState {
    Downloading { done: u64, total: Option<u64> },
    Extracting,
    Done,
    Failed(String),
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("BOBINE_DATA_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if cfg!(windows) {
        if let Some(d) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(d).join("Bobine");
        }
    }
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/Bobine");
    }
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("bobine")
}

pub fn bin_dir() -> PathBuf {
    data_dir().join("ffmpeg")
}

/// Where the ready-made FFmpeg comes from on this computer.
pub fn sources() -> Result<(&'static str, Vec<&'static str>), String> {
    if cfg!(target_os = "linux") {
        if cfg!(target_arch = "x86_64") {
            return Ok(("johnvansickle.com", vec!["https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz"]));
        }
        if cfg!(target_arch = "aarch64") {
            return Ok(("johnvansickle.com", vec!["https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-arm64-static.tar.xz"]));
        }
    }
    if cfg!(windows) {
        return Ok(("gyan.dev", vec!["https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"]));
    }
    if cfg!(target_os = "macos") {
        return Ok(("evermeet.cx", vec!["https://evermeet.cx/ffmpeg/getrelease/zip", "https://evermeet.cx/ffmpeg/getrelease/ffprobe/zip"]));
    }
    Err("installation automatique non prévue pour ce système : installez FFmpeg avec le gestionnaire de logiciels".into())
}

pub fn start(on_change: impl Fn() + Send + 'static) -> Arc<Mutex<InstallState>> {
    let state = Arc::new(Mutex::new(InstallState::Downloading { done: 0, total: None }));
    let st = state.clone();
    std::thread::spawn(move || {
        let r = run(&st, &on_change);
        *st.lock().unwrap() = match r {
            Ok(()) => InstallState::Done,
            Err(e) => InstallState::Failed(e),
        };
        on_change();
    });
    state
}

fn content_length(url: &str) -> Option<u64> {
    let out = crate::media::command("curl").args(["-sIL", "--max-time", "20", url]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") { v.trim().parse::<u64>().ok() } else { None }
        })
        .filter(|&n| n > 0)
        .last()
}

fn run(state: &Mutex<InstallState>, on_change: &dyn Fn()) -> Result<(), String> {
    let (_, urls) = sources()?;
    if crate::media::command("curl").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        return Err("l'outil de téléchargement « curl » est introuvable sur cet ordinateur".into());
    }
    let work = data_dir().join("telechargement");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("x")).map_err(|e| format!("dossier impossible à créer : {e}"))?;

    let totals: Vec<Option<u64>> = urls.iter().map(|u| content_length(u)).collect();
    let grand_total = if totals.iter().all(|t| t.is_some()) { Some(totals.iter().map(|t| t.unwrap()).sum()) } else { None };
    let mut before = 0u64;
    for (i, url) in urls.iter().enumerate() {
        let ext = if url.ends_with(".tar.xz") { "tar.xz" } else { "zip" };
        let archive = work.join(format!("ffmpeg{i}.{ext}"));
        let mut child = crate::media::command("curl")
            .args(["-L", "--fail", "-s", "--retry", "2", "-o"])
            .arg(&archive)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("téléchargement impossible : {e}"))?;
        loop {
            let size = std::fs::metadata(&archive).map(|m| m.len()).unwrap_or(0);
            *state.lock().unwrap() = InstallState::Downloading { done: before + size, total: grand_total };
            on_change();
            match child.try_wait() {
                Ok(Some(st)) => {
                    if !st.success() {
                        return Err("le téléchargement a échoué (vérifiez la connexion internet)".into());
                    }
                    break;
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(250)),
                Err(e) => return Err(e.to_string()),
            }
        }
        before += std::fs::metadata(&archive).map(|m| m.len()).unwrap_or(0);
        *state.lock().unwrap() = InstallState::Extracting;
        on_change();
        let ok = crate::media::command("tar")
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(work.join("x"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return Err("l'archive téléchargée n'a pas pu être décompressée".into());
        }
    }

    let exe = if cfg!(windows) { ".exe" } else { "" };
    let bin = bin_dir();
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    for name in ["ffmpeg", "ffprobe"] {
        let file = format!("{name}{exe}");
        let found = find(&work.join("x"), &file).ok_or_else(|| format!("{file} absent de l'archive"))?;
        let dest = bin.join(&file);
        let _ = std::fs::remove_file(&dest);
        std::fs::copy(&found, &dest).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    let works = crate::media::command(bin.join(format!("ffmpeg{exe}")))
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if works {
        Ok(())
    } else {
        Err("FFmpeg a été téléchargé mais ne démarre pas sur cet ordinateur".into())
    }
}

fn find(dir: &Path, file: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find(&p, file) {
                return Some(f);
            }
        } else if p.file_name().map(|n| n == file).unwrap_or(false) {
            return Some(p);
        }
    }
    None
}
