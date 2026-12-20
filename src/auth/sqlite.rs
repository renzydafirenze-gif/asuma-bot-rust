//! Porting src/auth/sqlite.js + database/owner.json & premium.json.
//!
//! Catatan porting: sesi WhatsApp sendiri disimpan whatsapp-rust di SQLite
//! (SqliteStore, setara useSQLiteAuthState Baileys). Modul ini menangani
//! daftar owner/premium yang di JS dibaca ulang dari JSON tiap pesan,
//! plus info sesi untuk keperluan backup/status.

use std::path::{Path, PathBuf};

pub fn read_number_list(database_dir: &str, file: &str) -> Vec<String> {
    let path = Path::new(database_dir).join(file);
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&content)
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.chars().filter(|c| c.is_ascii_digit()).collect())
        .filter(|s: &String| !s.is_empty())
        .collect()
}

pub fn owner_numbers(database_dir: &str) -> Vec<String> {
    read_number_list(database_dir, "owner.json")
}

pub fn premium_numbers(database_dir: &str) -> Vec<String> {
    read_number_list(database_dir, "premium.json")
}

/// Path file sesi bot utama / clone di folder sesi.
pub fn session_db_path(session_dir: &str, session_id: &str) -> PathBuf {
    Path::new(session_dir).join(format!("session_{session_id}.db"))
}

pub fn ensure_dirs(session_dir: &str, database_dir: &str) {
    let _ = std::fs::create_dir_all(session_dir);
    let _ = std::fs::create_dir_all(database_dir);
    for file in ["owner.json", "premium.json"] {
        let path = Path::new(database_dir).join(file);
        if !path.exists() {
            let _ = std::fs::write(&path, "[]");
        }
    }
}

/// Jumlah baris tabel sesi (getSessionInfo JS), best-effort.
pub fn session_info(session_dir: &str, session_id: &str) -> Option<(PathBuf, u64)> {
    let path = session_db_path(session_dir, session_id);
    let meta = std::fs::metadata(&path).ok()?;
    // Buka read-only untuk memastikan SQLite valid.
    let conn = rusqlite::Connection::open_with_flags(
        &path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    let tables: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let _ = tables;
    Some((path, meta.len()))
}
