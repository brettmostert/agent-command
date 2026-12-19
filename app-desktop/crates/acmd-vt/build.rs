//! Locates and links the prebuilt `libghostty-vt` static library.
//!
//! Lookup order:
//! 1. `GHOSTTY_VT_LIB` environment variable (exact library file or directory).
//! 2. `../../../build/ghostty/vt/lib` produced by `scripts/build-ghostty.sh`.

use std::env;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_ghostty_vt)");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=GHOSTTY_VT_LIB");
    println!("cargo:rerun-if-env-changed=ACMD_REQUIRE_GHOSTTY_VT");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    let lib_file = find_library(&target_os, &target_env);
    let Some((src_file, lib_name)) = lib_file else {
        if env::var_os("ACMD_REQUIRE_GHOSTTY_VT").is_some_and(|v| !v.is_empty() && v != "0") {
            eprintln!(
                "acmd-vt build.rs: ACMD_REQUIRE_GHOSTTY_VT is set, but libghostty-vt was not found (run scripts/build-ghostty.sh or set GHOSTTY_VT_LIB)"
            );
            std::process::exit(1);
        }
        println!(
            "cargo:warning=libghostty-vt not found (run scripts/build-ghostty.sh or set GHOSTTY_VT_LIB); building stub VT backend"
        );
        return;
    };

    // Copy the static archive into OUT_DIR so Apple's ld cannot prefer a sibling
    // `.dylib` in `build/ghostty/vt/lib` over the static archive.
    let out_dir = match env::var("OUT_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(e) => {
            eprintln!("acmd-vt build.rs: OUT_DIR not set: {e}");
            std::process::exit(1);
        }
    };
    let Some(file_name) = src_file.file_name() else {
        eprintln!(
            "acmd-vt build.rs: library path missing file name: {}",
            src_file.display()
        );
        std::process::exit(1);
    };
    let staged = out_dir.join(file_name);
    if let Err(e) = std::fs::copy(&src_file, &staged) {
        eprintln!(
            "acmd-vt build.rs: failed to stage {} into {}: {e}",
            src_file.display(),
            staged.display()
        );
        std::process::exit(1);
    }

    println!("cargo:rustc-cfg=has_ghostty_vt");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static={lib_name}");

    match target_os.as_str() {
        "macos" | "ios" => println!("cargo:rustc-link-lib=c++"),
        "linux" => println!("cargo:rustc-link-lib=stdc++"),
        "windows" => {
            println!("cargo:rustc-link-lib=ntdll");
            println!("cargo:rustc-link-lib=kernel32");
        }
        _ => {}
    }
}

fn find_library(target_os: &str, target_env: &str) -> Option<(PathBuf, String)> {
    let candidates: &[(&str, &str)] = if target_os == "windows" && target_env == "msvc" {
        &[
            ("ghostty-vt-static.lib", "ghostty-vt-static"),
            ("ghostty-vt.lib", "ghostty-vt"),
            ("libghostty-vt.a", "ghostty-vt"),
        ]
    } else {
        &[("libghostty-vt.a", "ghostty-vt")]
    };

    if let Some(raw) = env::var_os("GHOSTTY_VT_LIB").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(raw);
        if path.is_file() {
            return split_lib_path(&path);
        }
        if path.is_dir() {
            return find_in_dir(&path, candidates);
        }
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").ok()?);
    let default_dir = manifest_dir
        .join("../../..")
        .join("build")
        .join("ghostty")
        .join("vt")
        .join("lib");
    println!("cargo:rerun-if-changed={}", default_dir.display());
    find_in_dir(&default_dir, candidates)
}

fn find_in_dir(dir: &Path, candidates: &[(&str, &str)]) -> Option<(PathBuf, String)> {
    for &(file, link_name) in candidates {
        let path = dir.join(file);
        if path.is_file() {
            return Some((path, link_name.to_string()));
        }
    }
    None
}

fn split_lib_path(file: &Path) -> Option<(PathBuf, String)> {
    let stem = file.file_stem()?.to_str()?;
    let link_name = stem.strip_prefix("lib").unwrap_or(stem);
    Some((file.to_path_buf(), link_name.to_string()))
}
