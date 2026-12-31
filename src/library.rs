//! « Bibliothèque »: a folder of files shared by all projects (logos, music, intros…).
//! Files are put in it by copy, and added to a project from it like any other file.

use std::path::{Path, PathBuf};

/// The library folder: chosen in the settings, otherwise « Bobine - bibliothèque » in the
/// person's Videos folder.
pub fn default_dir() -> PathBuf {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into());
    let videos = ["Vidéos", "Videos"].iter().map(|d| PathBuf::from(&home).join(d)).find(|p| p.is_dir()).unwrap_or_else(|| PathBuf::from(&home));
    videos.join("Bobine - bibliothèque")
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub icon: &'static str,
    pub size: u64,
}

fn icon_of(path: &Path) -> &'static str {
    let e = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match e.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "jfif" => "🖼",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" | "opus" | "wma" | "aiff" => "🎵",
        "rawr" => "✨",
        _ => "🎞",
    }
}

/// The files of the library (its sub-folders too, two levels deep), sorted by name.
pub fn list(dir: &Path) -> Vec<Entry> {
    fn walk(dir: &Path, depth: u32, out: &mut Vec<Entry>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 2 {
                    walk(&p, depth + 1, out);
                }
            } else if crate::media::is_supported(&p) {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(Entry { icon: icon_of(&p), path: p, name, size });
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 0, &mut out);
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// "12,3 Mo".
pub fn size_text(n: u64) -> String {
    let mb = n as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} Go", mb / 1000.0).replace('.', ",")
    } else if mb >= 0.1 {
        format!("{mb:.1} Mo").replace('.', ",")
    } else {
        format!("{} ko", (n / 1000).max(1))
    }
}

/// Show the folder in the file manager.
pub fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = crate::media::command(program).arg(dir).spawn();
}
