// Gives the Windows program its icon and name (shown in the Explorer and the taskbar).
fn main() {
    println!("cargo:rerun-if-changed=assets/icon/bobine.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon/bobine.ico");
        res.set("FileDescription", "Bobine – montage vidéo");
        res.set("ProductName", "Bobine");
        if let Err(e) = res.compile() {
            // Without the resource tools the program still works, only without its icon;
            // the release builds (CI) must have it.
            if std::env::var_os("CI").is_some() {
                panic!("icône Windows non ajoutée : {e}");
            }
            println!("cargo:warning=icône Windows non ajoutée : {e}");
        }
    }
}
