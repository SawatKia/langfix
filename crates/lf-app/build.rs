fn main() {
    println!("cargo:rerun-if-changed=langfix.manifest");
    // Only Microsoft's linker takes a manifest directly. Without one LangFix works the same and
    // its dialog has the old Windows look.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}\\langfix.manifest");
    }
}
