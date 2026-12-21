pub mod addplugins;
pub mod backup;
pub mod ban;
pub mod case_manager;
pub mod eval;
pub mod jadibot;
pub mod listgrup;
pub mod mode;
pub mod owner;
pub mod plugin;

use std::path::{Path, PathBuf};

/// Manifest plugin yang di-embed build.rs ke binary:
/// (path relatif dari src/plugins, isi sumber).
/// Container runtime tidak punya folder src/, jadi daftar/isi plugin
/// dibaca dari sini, bukan dari disk.
mod embedded {
    include!(concat!(env!("OUT_DIR"), "/plugin_manifest.rs"));
}

/// Semua plugin terkompilasi: (path relatif, isi sumber), terurut path.
pub fn embedded_plugins() -> &'static [(&'static str, &'static str)] {
    embedded::EMBEDDED_PLUGINS
}

/// Cari plugin embedded berdasarkan path relatif, nama file, atau stem.
/// Contoh query: "main/menu.rs", "menu.rs", "menu".
pub fn find_embedded_plugin(query: &str) -> Option<(&'static str, &'static str)> {
    let query = query.trim().trim_start_matches("./");
    embedded_plugins().iter().copied().find(|(path, _)| {
        *path == query
            || path.rsplit('/').next() == Some(query)
            || path
                .rsplit('/')
                .next()
                .and_then(|name| name.strip_suffix(".rs"))
                == Some(query)
    })
}

/// Folder plugin Rust di disk (hanya ada saat development; di container
/// runtime folder ini tidak ada karena binary berdiri sendiri).
pub fn plugin_dir() -> PathBuf {
    PathBuf::from("src/plugins")
}

pub fn relative_plugin_path(path: &Path) -> String {
    path.strip_prefix(plugin_dir())
        .unwrap_or(path)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_plugin_embedded_tidak_kosong() {
        let plugins = embedded_plugins();
        assert!(
            plugins.len() >= 50,
            "manifest plugin cuma {} file",
            plugins.len()
        );
        // Terurut berdasarkan path.
        let mut sorted: Vec<&str> = plugins.iter().map(|(p, _)| *p).collect();
        sorted.sort_unstable();
        assert_eq!(
            plugins.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
            sorted
        );
        // Semua isi sumber ikut ter-embed, bukan cuma namanya.
        assert!(plugins.iter().all(|(_, content)| !content.is_empty()));
    }

    #[test]
    fn manifest_memuat_menu_rs() {
        let (path, content) = find_embedded_plugin("main/menu.rs").expect("main/menu.rs ada");
        assert_eq!(path, "main/menu.rs");
        assert!(content.contains("plugin list"), "isi menu.rs ter-embed");
        // Query nama file dan stem juga ketemu.
        assert_eq!(find_embedded_plugin("menu.rs").unwrap().0, "main/menu.rs");
        assert_eq!(find_embedded_plugin("menu").unwrap().0, "main/menu.rs");
        assert!(find_embedded_plugin("tidak-ada-plugin-ini").is_none());
    }
}
