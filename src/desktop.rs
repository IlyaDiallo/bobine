//! On Linux, when Bobine is started from a downloaded folder (not installed by the package),
//! it adds itself to the applications menu with its icon, pointing to where it is.

pub fn register() {
    #[cfg(target_os = "linux")]
    {
        let Ok(exe) = std::env::current_exe() else { return };
        if exe.starts_with("/usr") || exe.starts_with("/opt") || exe.to_string_lossy().contains("/target/") {
            return;
        }
        let home = match std::env::var_os("HOME") {
            Some(h) => std::path::PathBuf::from(h),
            None => return,
        };
        let data = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
        let quoted: String = exe.to_string_lossy().chars().flat_map(|c| if matches!(c, '"' | '`' | '$' | '\\') { vec!['\\', c] } else { vec![c] }).collect();
        let entry = include_str!("../assets/linux/bobine.desktop").replace("Exec=bobine %f", &format!("Exec=\"{quoted}\" %f"));
        let file = data.join("applications/bobine.desktop");
        if std::fs::read_to_string(&file).ok().as_deref() != Some(entry.as_str()) {
            let _ = std::fs::create_dir_all(data.join("applications"));
            let _ = std::fs::write(&file, entry);
        }
        for size in [48u32, 128, 256] {
            let icon = data.join(format!("icons/hicolor/{size}x{size}/apps/bobine.png"));
            if !icon.exists() {
                let _ = std::fs::create_dir_all(icon.parent().unwrap());
                let _ = crate::icon::draw(size).save(&icon);
            }
        }
    }
}
