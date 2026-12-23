fn main() {
    // What is built for, which may differ from where it is built.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        return helper();
    }
    // Icon, version and manifest are parts of a Windows program only.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    embed_resource::compile("assets/app.rc", embed_resource::NONE).manifest_optional().unwrap();
    let folder = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{folder}\\app.manifest");
}

/// Builds the small library that asks macOS what is playing. The program
/// carries it inside itself.
fn helper() {
    const SOURCE: &str = "src/mac/sources/media.m";
    println!("cargo:rerun-if-changed={SOURCE}");
    let out = std::env::var("OUT_DIR").unwrap();
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x86_64",
    };
    let built = std::process::Command::new("clang")
        .args(["-O2", "-fobjc-arc", "-dynamiclib", "-arch", arch, "-mmacosx-version-min=13.0"])
        .args(["-framework", "AppKit", SOURCE, "-o", &format!("{out}/media.dylib")])
        .status()
        .expect("clang, from the Xcode command line tools, is needed");
    assert!(built.success(), "the media helper did not compile");
}
