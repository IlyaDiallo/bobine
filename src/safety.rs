//! Crash safety: a crash report file, and an automatic recovery copy of the project.

use std::path::PathBuf;

pub fn crash_log() -> PathBuf {
    crate::ffmpeg_install::data_dir().join("plantages.txt")
}

pub fn recovery_file() -> PathBuf {
    crate::ffmpeg_install::data_dir().join("recuperation.bobine")
}

/// Write the cause of any crash to a file the person (or a helper) can read later.
pub fn install_crash_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = crash_log();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let bt = std::backtrace::Backtrace::force_capture();
        let text = format!("=== plantage (horodatage unix {when}, version {}) ===\n{info}\n{bt}\n\n", env!("CARGO_PKG_VERSION"));
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = f.write_all(text.as_bytes());
        }
        default(info);
    }));
}

pub fn write_recovery(json: &str) {
    let path = recovery_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

pub fn clear_recovery() {
    let _ = std::fs::remove_file(recovery_file());
}

fn session_file() -> PathBuf {
    crate::ffmpeg_install::data_dir().join("session-en-cours")
}

pub fn log(text: &str) {
    let path = crash_log();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "=== {text} (horodatage unix {when}) ===\n");
    }
}

/// Note that the app is running; if the previous run never ended normally, say so in the log.
pub fn start_session() {
    let f = session_file();
    if let Ok(prev) = std::fs::read_to_string(&f) {
        let pid = prev.trim();
        let alive = !pid.is_empty() && std::path::Path::new(&format!("/proc/{pid}")).exists() && pid != std::process::id().to_string();
        if !alive {
            log(&format!("la session précédente (processus {pid}, démarrée à {}) s'est arrêtée sans fermeture normale ni erreur du programme : arrêt forcé par le système (mémoire saturée, session graphique coupée) ou plantage d'une bibliothèque", std::fs::metadata(&f).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)));
        }
    }
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&f, std::process::id().to_string());
}

pub fn end_session() {
    let _ = std::fs::remove_file(session_file());
}
