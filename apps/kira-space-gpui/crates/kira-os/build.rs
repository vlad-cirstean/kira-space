//! Compiles the one Objective-C file. A type check of the macOS target on another system has no
//! SDK and skips it; nothing is linked there.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=src/auth/local_auth.m");
    let target = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let host = env::var("HOST").unwrap_or_default();
    if target != "macos" || !host.contains("apple") {
        return;
    }
    cc::Build::new()
        .file("src/auth/local_auth.m")
        .flag("-fobjc-arc")
        .compile("kira_local_auth");
    println!("cargo::rustc-link-lib=framework=Foundation");
    println!("cargo::rustc-link-lib=framework=LocalAuthentication");
}
