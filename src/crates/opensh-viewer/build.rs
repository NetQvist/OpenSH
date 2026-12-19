//! Reserves an 8 MB main-thread stack on Windows, where the default is 1 MB (Linux already
//! gives 8 MB). The game and the viewer start the renderer on the main thread; in a debug build our own
//! frames fill most of 1 MB, and some drivers (the D3D12 one on NVIDIA) then overflow it while
//! creating the device (documentation/building.md, "Main-thread stack").

fn main() {
    const STACK: u32 = 8 * 1024 * 1024;
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" {
        if env == "msvc" {
            println!("cargo:rustc-link-arg-bins=/STACK:{STACK}");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,{STACK}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
