//! Porting `config.js` — nilai pribadi TIDAK di-hardcode.
//! Urutan baca: config.toml (bila ada) lalu environment menimpa.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    /// config.prefa di JS. Catatan: parsing Asuma memakai regex hardcoded;
    /// di Rust prefix ini benar-benar dipakai (lihat lib/handle.rs).
    pub prefa: Vec<String>,
    /// Nomor owner (digit polos, format internasional). Wajib diisi di
    /// config.toml / env OWNER_NUMBERS (pisah koma).
    pub owner: Vec<String>,
    pub thumbnail: String,
    pub name: String,
    pub version: String,
    /// Auto-read status/story.
    pub redsw: bool,
    /// Auto-react status setelah dibaca.
    pub redswrc: bool,
    /// Base URL API Asuma (config.fetchApi).
    pub api_base: String,
    /// API key untuk endpoint maker (brat). Kosong = tidak dikirim.
    pub api_key: String,
    /// Nomor pairing bot utama (opsional; kosong = QR).
    pub pairing_number: String,
    /// Folder sesi WhatsApp (SQLite whatsapp-rust).
    pub session_dir: String,
    /// Folder database owner/premium (database/ di JS).
    pub database_dir: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            prefa: vec!["!".into(), ".".into(), ",".into(), "🐤".into(), "🗿".into()],
            owner: Vec::new(),
            thumbnail: String::new(),
            name: "Asuma Bot".into(),
            version: "1.0".into(),
            redsw: true,
            redswrc: true,
            api_base: "https://apii.asuma.my.id".into(),
            api_key: String::new(),
            pairing_number: String::new(),
            session_dir: "./session".into(),
            database_dir: "./database".into(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = std::fs::read_to_string("config.toml")
            .ok()
            .and_then(|s| toml::from_str::<Config>(&s).ok())
            .unwrap_or_default();
        if let Ok(v) = std::env::var("OWNER_NUMBERS") {
            cfg.owner = v
                .split(',')
                .map(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>())
                .filter(|s| !s.is_empty())
                .collect();
        }
        if let Ok(v) = std::env::var("PAIRING_NUMBER") {
            cfg.pairing_number = v.chars().filter(|c| c.is_ascii_digit()).collect();
        }
        if let Ok(v) = std::env::var("ASUMA_API_KEY") {
            cfg.api_key = v;
        }
        if let Ok(v) = std::env::var("ASUMA_API_BASE") {
            cfg.api_base = v;
        }
        cfg
    }

    pub fn is_owner_number(&self, digits: &str) -> bool {
        self.owner.iter().any(|o| o == digits)
    }
}
