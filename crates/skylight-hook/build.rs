fn main() {
    println!("cargo:rerun-if-changed=hook.manifest");
    let folder = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bin=skylight-hook=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=skylight-hook=/MANIFESTINPUT:{folder}\\hook.manifest");
}
