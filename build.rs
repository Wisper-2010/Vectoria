//! Icon and version info for vectoria.exe.
//!
//! `assets/app.res` is prebuilt from `assets/app.rc`:
//!   rc /fo app.res app.rc      (rc.exe comes with the Windows SDK)

fn main() {
    println!("cargo:rerun-if-changed=assets/app.res");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") == "windows" && var("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins={}/assets/app.res", var("CARGO_MANIFEST_DIR"));
    }
}