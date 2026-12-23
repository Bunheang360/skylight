fn main() {
    // Icon, version and manifest are parts of a Windows program only.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=hook.manifest");
    let folder = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bin=skylight-hook=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=skylight-hook=/MANIFESTINPUT:{folder}\\hook.manifest");
}
