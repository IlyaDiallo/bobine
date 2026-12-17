//! Importing a .zip (for example photos downloaded from Google Photos or sent by a friend):
//! the pictures, videos and sounds inside are taken out into a folder next to the zip,
//! with the same name, then imported like ordinary files.

use std::path::{Path, PathBuf};

pub struct Unzipped {
    /// The media files taken out, sorted by name.
    pub files: Vec<PathBuf>,
    pub folder: PathBuf,
    /// Other files left inside the zip (notes, descriptions…).
    pub skipped: usize,
}

pub fn is_zip(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false)
}

/// Where the files of `zip` go: a folder next to it, or the program's own folder when that is not possible.
fn destination(zip: &Path) -> PathBuf {
    let stem = zip.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "zip".into());
    let next_to = zip.with_file_name(&stem);
    if (next_to.is_dir() || !next_to.exists()) && std::fs::create_dir_all(&next_to).is_ok() {
        let probe = next_to.join(".bobine-test");
        if std::fs::write(&probe, b"").is_ok() {
            let _ = std::fs::remove_file(probe);
            return next_to;
        }
    }
    crate::ffmpeg_install::data_dir().join("zips").join(stem)
}

pub fn extract(zip: &Path) -> Result<Unzipped, String> {
    let file = std::fs::File::open(zip).map_err(|e| format!("lecture impossible ({e})"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| "ce n'est pas un fichier zip valide".to_string())?;
    let folder = destination(zip);
    let mut files = Vec::new();
    let mut skipped = 0;
    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        if entry.is_dir() {
            continue;
        }
        // Never write outside the folder, and leave out hidden and system files.
        let Some(rel) = entry.enclosed_name() else {
            skipped += 1;
            continue;
        };
        let hidden = rel.components().any(|c| {
            let s = c.as_os_str().to_string_lossy();
            s.starts_with('.') || s == "__MACOSX"
        });
        if hidden {
            continue;
        }
        if !crate::media::is_supported(&rel) {
            skipped += 1;
            continue;
        }
        let out = folder.join(&rel);
        let same = std::fs::metadata(&out).map(|m| m.len() == entry.size()).unwrap_or(false);
        if !same {
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("dossier impossible à créer ({e})"))?;
            }
            let tmp = out.with_extension("bobine-part");
            let mut w = std::fs::File::create(&tmp).map_err(|e| format!("écriture impossible ({e})"))?;
            if let Err(e) = std::io::copy(&mut entry, &mut w) {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("fichier abîmé dans le zip ({e})"));
            }
            drop(w);
            std::fs::rename(&tmp, &out).map_err(|e| format!("écriture impossible ({e})"))?;
        }
        files.push(out);
    }
    files.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    if files.is_empty() {
        let _ = std::fs::remove_dir(&folder);
    }
    Ok(Unzipped { files, folder, skipped })
}
