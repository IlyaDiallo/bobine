//! Files of a project kept in its own folder: copy the files added from elsewhere into
//! « <nom du projet> - fichiers » next to the project, tell which ones are outside, and find
//! them again when the project folder has been moved (another computer, a USB key…).

use crate::model::Project;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// The folder the project's files are copied into.
pub fn files_dir(project: &Path) -> PathBuf {
    let stem = project.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "projet".into());
    project.parent().unwrap_or(Path::new(".")).join(format!("{stem} - fichiers"))
}

fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Is this file inside the project's folder (or one of its sub-folders)?
pub fn is_inside(file: &str, project: &Path) -> bool {
    let Some(dir) = project.parent() else { return false };
    real(Path::new(file)).starts_with(real(dir))
}

/// Copy files into `dest`. A file already there with the same name and size is reused; another
/// one with the same name gets « (2) », « (3) »… Returns (old path, new path) for each copied
/// file and the messages for the ones that could not be copied. `done` counts the files handled.
pub fn copy_files(files: Vec<String>, dest: PathBuf, done: Arc<AtomicUsize>) -> (Vec<(String, String)>, Vec<String>) {
    let mut moved = Vec::new();
    let mut errors = Vec::new();
    if let Err(e) = std::fs::create_dir_all(&dest) {
        return (moved, vec![format!("dossier impossible à créer : {e}")]);
    }
    for f in files {
        let src = Path::new(&f);
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "fichier".into());
        let size = std::fs::metadata(src).map(|m| m.len()).ok();
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.clone(), String::new()),
        };
        let mut target = dest.join(&name);
        let mut n = 2;
        let result = loop {
            match std::fs::metadata(&target) {
                Ok(m) if Some(m.len()) == size => break Ok(()),
                Ok(_) => {
                    target = dest.join(format!("{stem} ({n}){ext}"));
                    n += 1;
                }
                Err(_) => break std::fs::copy(src, &target).map(|_| ()).map_err(|e| e.to_string()),
            }
        };
        match result {
            Ok(()) => moved.push((f.clone(), target.to_string_lossy().into_owned())),
            Err(e) => errors.push(format!("{name} : {e}")),
        }
        done.fetch_add(1, Ordering::Relaxed);
    }
    (moved, errors)
}

/// Files of the project that are not where they were: look for them by name in the project's
/// folder and its « … - fichiers » folders. Returns how many were found again.
pub fn relink(p: &mut Project, project: &Path) -> usize {
    let Some(dir) = project.parent() else { return 0 };
    let mut places = vec![files_dir(project), dir.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() && path.file_name().is_some_and(|n| n.to_string_lossy().ends_with(" - fichiers")) && !places.contains(&path) {
                places.push(path);
            }
        }
    }
    let mut found = 0;
    for m in &mut p.media {
        let Some(old) = m.path.clone() else { continue };
        if Path::new(&old).exists() {
            continue;
        }
        // The name, whichever system wrote the path (« \ » or « / »).
        let name = old.rsplit(['/', '\\']).next().unwrap_or(&old).to_string();
        if let Some(hit) = places.iter().map(|d| d.join(&name)).find(|c| c.is_file()) {
            m.path = Some(hit.to_string_lossy().into_owned());
            found += 1;
        }
    }
    found
}
