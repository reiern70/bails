//! Sets the cfg `released` in a package of crates.io, which has files that `cargo package` adds and no checkout has.

use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(released)");
    if [".cargo_vcs_info.json", "Cargo.toml.orig"]
        .iter()
        .any(|file| Path::new(file).exists())
    {
        println!("cargo::rustc-cfg=released");
    }
}
