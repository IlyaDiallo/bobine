//! Automatic updates from the project's GitHub releases.
//! Once a day Bobine looks for a newer version; if there is one it downloads it quietly,
//! then installs it when Bobine closes (or right away with the "Mettre à jour" button).
//! How it installs depends on how Bobine was installed: Windows installer, .deb package,
//! or a folder unpacked by hand (the program file is simply replaced).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

const LATEST: &str = "https://api.github.com/repos/IlyaDiallo/bobine/releases/latest";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, PartialEq, Debug)]
pub enum UpdState {
    Checking,
    UpToDate,
    Downloading { version: String, done: u64, total: Option<u64> },
    /// Downloaded and ready to install (`staged` is the installer, package or new program file).
    Ready { version: String, staged: PathBuf },
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallKind {
    WindowsInstaller,
    WindowsFolder,
    LinuxPackage,
    LinuxFolder,
    /// A version being built from the source code, or another system: no automatic update.
    None,
}

pub fn install_kind() -> InstallKind {
    let Ok(exe) = std::env::current_exe() else { return InstallKind::None };
    if exe.to_string_lossy().contains("target") && exe.parent().and_then(|d| d.file_name()).map(|n| n == "debug" || n == "release").unwrap_or(false) {
        return InstallKind::None;
    }
    if cfg!(windows) {
        let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        return if dir.join("unins000.exe").exists() { InstallKind::WindowsInstaller } else { InstallKind::WindowsFolder };
    }
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return if exe.starts_with("/usr") { InstallKind::LinuxPackage } else { InstallKind::LinuxFolder };
    }
    InstallKind::None
}

fn asset_name(kind: InstallKind) -> Option<&'static str> {
    Some(match kind {
        InstallKind::WindowsInstaller => "bobine-installation-windows-x86_64.exe",
        InstallKind::WindowsFolder => "bobine-windows-x86_64.zip",
        InstallKind::LinuxPackage => "bobine-installation-linux-x86_64.deb",
        InstallKind::LinuxFolder => "bobine-linux-x86_64.tar.gz",
        InstallKind::None => return None,
    })
}

fn numbers(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect()
}

/// Is version `a` newer than version `b`?
pub fn newer(a: &str, b: &str) -> bool {
    let (x, y) = (numbers(a), numbers(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q {
            return p > q;
        }
    }
    false
}

/// The latest published version, and the download address of the file for this installation.
fn latest(kind: InstallKind) -> Result<(String, String, Option<u64>), String> {
    let out = crate::media::command("curl")
        .args(["-sL", "--fail", "--max-time", "30", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: bobine-updater", LATEST])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "l'outil de téléchargement « curl » est introuvable".to_string())?;
    if !out.status.success() {
        return Err("impossible de joindre le site des mises à jour (connexion internet ?)".into());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "réponse illisible du site des mises à jour".to_string())?;
    let version = v["tag_name"].as_str().ok_or("aucune version publiée")?.trim_start_matches('v').to_string();
    let want = asset_name(kind).ok_or("mise à jour automatique non prévue pour cette installation")?;
    let asset = v["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"].as_str() == Some(want)));
    match asset {
        Some(a) => Ok((version, a["browser_download_url"].as_str().unwrap_or_default().to_string(), a["size"].as_u64())),
        // A version published without the file for this installation: nothing to install.
        None => Ok((VERSION.to_string(), String::new(), None)),
    }
}

pub fn start(on_change: impl Fn() + Send + 'static) -> Arc<Mutex<UpdState>> {
    let state = Arc::new(Mutex::new(UpdState::Checking));
    let st = state.clone();
    std::thread::spawn(move || {
        let r = run(install_kind(), VERSION, &st, &on_change);
        if let Err(e) = r {
            *st.lock().unwrap() = UpdState::Failed(e);
        }
        on_change();
    });
    state
}

pub fn run(kind: InstallKind, current: &str, state: &Mutex<UpdState>, on_change: &dyn Fn()) -> Result<(), String> {
    let (version, url, total) = latest(kind)?;
    if !newer(&version, current) || url.is_empty() {
        *state.lock().unwrap() = UpdState::UpToDate;
        return Ok(());
    }
    let dir = crate::ffmpeg_install::data_dir().join("mise-a-jour").join(&version);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("dossier impossible à créer : {e}"))?;
    let file = dir.join(asset_name(kind).unwrap_or("bobine"));
    let mut child = crate::media::command("curl")
        .args(["-L", "--fail", "-s", "--retry", "2", "-o"])
        .arg(&file)
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("téléchargement impossible : {e}"))?;
    loop {
        let done = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
        *state.lock().unwrap() = UpdState::Downloading { version: version.clone(), done, total };
        on_change();
        match child.try_wait() {
            Ok(Some(st)) if st.success() => break,
            Ok(Some(_)) => return Err("le téléchargement de la mise à jour a échoué".into()),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(300)),
            Err(e) => return Err(e.to_string()),
        }
    }
    if let Some(t) = total {
        if std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0) != t {
            return Err("la mise à jour téléchargée est incomplète".into());
        }
    }
    // Folders unpacked by hand: take the new program file out of the archive now.
    let staged = if matches!(kind, InstallKind::WindowsFolder | InstallKind::LinuxFolder) {
        let ok = crate::media::command("tar").arg("-xf").arg(&file).arg("-C").arg(&dir).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        let exe = dir.join("bobine").join(if cfg!(windows) { "bobine.exe" } else { "bobine" });
        if !ok || !exe.exists() {
            return Err("la mise à jour n'a pas pu être décompressée".into());
        }
        exe
    } else {
        file
    };
    *state.lock().unwrap() = UpdState::Ready { version, staged };
    Ok(())
}

/// The previous program file, kept aside while the new one takes its place.
fn old_path(exe: &Path) -> PathBuf {
    exe.with_file_name(if cfg!(windows) { "bobine.ancien.exe" } else { "bobine.ancien" })
}

/// Put `new` in place of the program file `exe` (works while it is running).
pub fn swap_program(exe: &Path, new: &Path) -> Result<(), String> {
    let old = old_path(exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("le programme ne peut pas être remplacé ({e})"))?;
    if let Err(e) = std::fs::copy(new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("le programme ne peut pas être remplacé ({e})"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(exe, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// Install a downloaded update. Called as Bobine closes; `relaunch` starts the new version after.
pub fn apply(staged: &Path, relaunch: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    match install_kind() {
        InstallKind::WindowsInstaller => {
            let mut c = crate::media::command(staged);
            c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]);
            if relaunch {
                c.arg("/RELANCE=oui");
            }
            c.spawn().map_err(|e| format!("l'installeur ne démarre pas ({e})"))?;
        }
        InstallKind::WindowsFolder | InstallKind::LinuxFolder => {
            swap_program(&exe, staged)?;
            if relaunch {
                let _ = crate::media::command(&exe).spawn();
            }
        }
        InstallKind::LinuxPackage => {
            // The system asks for the password, installs the package, then Bobine restarts.
            let script = if relaunch { "pkexec apt-get install -y \"$1\" && exec bobine" } else { "pkexec apt-get install -y \"$1\"" };
            let started = std::process::Command::new("sh").arg("-c").arg(script).arg("sh").arg(staged).stdin(Stdio::null()).spawn().is_ok();
            if !started {
                std::process::Command::new("xdg-open").arg(staged).spawn().map_err(|e| e.to_string())?;
            }
        }
        InstallKind::None => return Err("mise à jour automatique non prévue pour cette installation".into()),
    }
    Ok(())
}

/// After an update: remove the previous program file and old downloads.
pub fn clean_up() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&exe));
    }
    let dir = crate::ffmpeg_install::data_dir().join("mise-a-jour");
    if let Ok(list) = std::fs::read_dir(&dir) {
        for e in list.flatten() {
            if !newer(&e.file_name().to_string_lossy(), VERSION) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}
