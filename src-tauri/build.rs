fn main() {
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let file = "src/desktop/activity/usage.c";
        println!("cargo:rerun-if-changed={file}");
        cc::Build::new().file(file).compile("guard_usage");
    }
    tauri_build::build()
}
