pub mod addplugins;
pub mod backup;
pub mod ban;
pub mod case_manager;
pub mod eval;
pub mod jadibot;
pub mod mode;
pub mod owner;
pub mod plugin;

use std::path::{Path, PathBuf};

/// Folder plugin Rust (pengganti src/plugins di JS).
pub fn plugin_dir() -> PathBuf {
    PathBuf::from("src/plugins")
}

pub fn list_plugin_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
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
    let mut out = Vec::new();
    walk(&plugin_dir(), &mut out);
    out
}

pub fn relative_plugin_path(path: &Path) -> String {
    path.strip_prefix(plugin_dir())
        .unwrap_or(path)
        .display()
        .to_string()
}
