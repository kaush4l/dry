//! Builds the page's wasm (`web/`: dry_core's pets and terminal screen, for the browser) and puts
//! it where `src/assets.rs` takes it into this program. One `cargo build` makes both.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let web = here.join("web");
    println!("cargo::rerun-if-changed={}", web.join("src").display());
    println!("cargo::rerun-if-changed={}", web.join("Cargo.toml").display());
    // dry_core compiles in the themes and pets: a change there changes the wasm.
    for shipped in ["../../themes", "../../pets", "../../crates/core/src"] {
        println!("cargo::rerun-if-changed={}", here.join(shipped).display());
    }

    let cargo = std::env::var("CARGO").unwrap_or("cargo".into());
    let status = Command::new(cargo)
        .current_dir(&web)
        .args(["build", "--release", "--target", "wasm32-unknown-unknown"])
        // This build's own settings are not the wasm's.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET")
        .status()
        .expect("cargo runs");
    assert!(status.success(), "the page's wasm (web/) did not build");

    let built = web.join("target/wasm32-unknown-unknown/release/dry_topcoat_web.wasm");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("dry.wasm");
    std::fs::copy(&built, &out).unwrap_or_else(|e| panic!("{}: {e}", built.display()));
}
