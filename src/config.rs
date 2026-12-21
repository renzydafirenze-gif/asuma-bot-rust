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
        cfg
    }

    pub fn is_owner_number(&self, digits: &str) -> bool {
        // Pengirim LID sender_number-nya kosong; entri owner kosong
        // (mis. dari config.toml) tidak boleh cocok dengannya, kalau
        // tidak semua pengirim LID jadi owner dan bebas penegakan.
        !digits.is_empty() && self.owner.iter().any(|o| o == digits)
    }
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn owner_kosong_tidak_cocok_pengirim_lid() {
        let mut cfg = Config::default();
        cfg.owner = vec![String::new(), "628123".to_string()];
        assert!(!cfg.is_owner_number(""));
        assert!(cfg.is_owner_number("628123"));
        assert!(!cfg.is_owner_number("628124"));
    }
}
