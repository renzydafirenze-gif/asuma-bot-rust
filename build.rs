//! Build script Asuma:
//! 1. Bake versi rustc saat build ke ASUMA_RUSTC_VERSION (dipakai .ping).
//! 2. Embed semua sumber plugin (src/plugins/**/*.rs) ke binary lewat
//!    manifest yang digenerate di OUT_DIR. Container runtime hanya berisi
//!    binary (tanpa folder src/), jadi .plugin list/.listplugin/.getp
//!    membaca dari manifest ini, bukan dari disk.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    bake_rustc_version();
    embed_plugin_sources();
}

fn bake_rustc_version() {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let version = std::process::Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            text.split_whitespace().nth(1).map(|v| v.to_string())
        })
        .unwrap_or_default();
    println!("cargo:rustc-env=ASUMA_RUSTC_VERSION={version}");
}

/// Kumpulkan semua file .rs di bawah src/plugins (rekursif, terurut),
/// lalu tulis manifest `EMBEDDED_PLUGINS: &[(&str, &str)]` berisi
/// (path relatif, isi file via include_str!) ke OUT_DIR/plugin_manifest.rs.
fn embed_plugin_sources() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let plugin_root = manifest_dir.join("src/plugins");
    println!("cargo:rerun-if-changed=src/plugins");

    let mut files: Vec<PathBuf> = Vec::new();
    walk(&plugin_root, &mut files);
    files.sort();

    let mut out = String::from(
        "/// (path relatif dari src/plugins, isi sumber) — digenerate build.rs.\n\
         pub static EMBEDDED_PLUGINS: &[(&str, &str)] = &[\n",
    );
    for file in &files {
        // rerun bila file ini berubah; direktori juga dipantau di walk()
        // agar file plugin baru ikut terdeteksi.
        println!("cargo:rerun-if-changed={}", file.display());
        let rel = file
            .strip_prefix(&plugin_root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        out.push_str(&format!(
            "    ({rel:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/src/plugins/\", {rel:?}))),\n"
        ));
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out_dir.join("plugin_manifest.rs"), out).expect("tulis plugin_manifest.rs");
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    // Pantau mtime tiap direktori: menambah/menghapus file mengubahnya.
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
            out.push(path);
        }
    }
}
