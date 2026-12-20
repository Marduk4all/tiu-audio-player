// Windows: das Programm-Symbol (assets/icon.ico, gleiche Zeichnung wie icon.png und icon.icns) und die
// Versionsangaben in die .exe einbetten, damit Explorer, Desktop-Verknüpfungen und der Task-Manager es zeigen.
// Auf anderen Systemen und beim Cross-Build für sie passiert nichts.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "TIU Audio Player");
            res.set("FileDescription", "TIU Audio Player");
            res.compile().expect("Windows-Ressourcen (Symbol) konnten nicht eingebettet werden");
        }
    }
}
