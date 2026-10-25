// Sous Windows, intègre l'icône et la version dans SyncFiles.exe
// (macOS les prend dans SyncFiles.app, voir scripts/build-macos-app.sh).
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "SyncFiles");
        res.set("FileDescription", "SyncFiles");
        res.compile().expect("ressources Windows (icône)");
    }
}
