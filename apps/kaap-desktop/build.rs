//! Gives the main thread of the desktop binary the same stack on every system.
//!
//! Blitz lays out and paints a document with one function call per level of
//! nesting, on the main thread. Linux and macOS give that thread 8 MiB;
//! Windows gives it 1 MiB unless the executable asks for more. The limits of
//! `kaap-render` are measured against 8 MiB (ADR 0015).

/// Stack reserved for the main thread, in bytes. Reserved address space is
/// only committed as it is used.
const MAIN_STACK_BYTES: u32 = 8 * 1024 * 1024;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:{MAIN_STACK_BYTES}");
    } else {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,{MAIN_STACK_BYTES}");
    }
}
