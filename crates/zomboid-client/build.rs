//! The main thread's stack on Windows: the linker's default is 1 MiB, and `--menu` makes the world scene inside the
//! window's event handler (menu::run), deeper than `main` itself, which overflowed it. Linux's main thread takes its
//! stack from the process limit (8 MiB by default), not from the linker.
fn main() {
    const STACK: u32 = 64 * 1024 * 1024;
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
