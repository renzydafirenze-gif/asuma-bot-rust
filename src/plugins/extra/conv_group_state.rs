//! State persisten batch B (konversi plugin group JS) —
//! `database/conv_group.json`.
//!
//! Modul ini murni data + logika (tanpa whatsapp-rust) supaya bisa
//! diuji unit. Semua toggle anti*/auto*/notif*, teks welcome/goodbye/
//! intro/rules, warn, absen, mute, slowmode, jadwal, autoreply,
//! anticustom, sticker-command, giveaway, statistik chat, dan sewa
//! disimpan di sini. Penegakan (enforcement) di jalur pesan masuk
//! adalah pekerjaan koordinator lewat hook di `conv_group.rs`
//! (`note_message`, `enforce_message`, `is_banned_chat`, dst).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

/// Satu peringatan member.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WarnEntry {
    pub reason: String,
    /// Unix detik.
    pub time: u64,
    #[serde(default)]
    pub by: String,
}

/// Sesi absen aktif di satu grup.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AbsenSession {
    pub keterangan: String,
    /// JID pembuat sesi.
    pub created_by: String,
    /// Unix detik.
    pub created_at: u64,
    /// JID peserta yang sudah hadir (urut masuk).
    #[serde(default)]
    pub peserta: Vec<String>,
}

/// Aturan anticustom: pola teks -> aksi.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AntiCustomRule {
    pub pattern: String,
    /// "contains" atau "regex" (regex dievaluasi sebagai contains
    /// literal di Rust — tidak ada crate regex di bot ini).
    #[serde(default = "default_contains")]
    pub kind: String,
    /// "remove" atau "kick".
    #[serde(default = "default_remove")]
    pub action: String,
    #[serde(default)]
    pub name: String,
}

fn default_contains() -> String {
    "contains".to_string()
}
fn default_remove() -> String {
    "remove".to_string()
}
fn default_max_warn() -> u32 {
    3
}
fn default_slowmode_secs() -> u64 {
    30
}

/// Satu trigger autoreply per grup.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutoReply {
    pub trigger: String,
    pub reply: String,
    #[serde(default)]
    pub created_at: u64,
}

/// Giveaway yang dibuat lewat .giveawaycreate.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Giveaway {
    pub id: String,
    pub chat: String,
    pub title: String,
    #[serde(default)]
    pub prize: String,
    pub winners: u32,
    /// Unix detik berakhir.
    pub end_at: u64,
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub ended: bool,
    #[serde(default)]
    pub winner_list: Vec<String>,
    #[serde(default)]
    pub created_by: String,
}

/// Statistik chat satu member (untuk .topchat/.tam).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatStat {
    pub count: u64,
    #[serde(default)]
    pub name: String,
    /// Unix detik pesan terakhir.
    #[serde(default)]
    pub last_at: u64,
}

/// Data sewa bot di satu grup (.checksewa). Diisi owner lewat
/// jalur lain (batch owner); di sini hanya dibaca.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SewaInfo {
    #[serde(default)]
    pub name: String,
    /// Unix detik terdaftar.
    #[serde(default)]
    pub added_at: u64,
    /// Unix detik berakhir (0 = belum diatur).
    #[serde(default)]
    pub expired_at: u64,
    #[serde(default)]
    pub lifetime: bool,
}

/// Pengingat per pengguna per chat (.notifmakan/.notiftidur).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reminder {
    pub enabled: bool,
    /// Jam "HH:MM" WIB.
    #[serde(default)]
    pub jadwal: Vec<String>,
    #[serde(default)]
    pub menu: String,
}

/// Semua pengaturan satu grup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupCfg {
    // -- anti* toggles --
    pub antibot: bool,
    pub anticustom: bool,
    pub antidocument: bool,
    pub antijudol: bool,
    pub antilinkall: bool,
    pub antilinkgc: bool,
    pub antimedia: bool,
    pub antiphising: bool,
    pub antispam: bool,
    pub antisticker: bool,
    pub antiswgc: bool,
    pub antitagsw: bool,
    pub antitoxic: bool,
    /// Metode hukuman anti* bermetode: "remove" | "kick" per fitur.
    pub metode: HashMap<String, String>,
    /// Pola/domain yang diblokir antilink (.addantilink).
    pub antilink_patterns: Vec<String>,
    /// Kata toxic tambahan (.addtoxic).
    pub toxic_words: Vec<String>,
    /// Legacy: ambang warn antitoxic lama (sekarang hapus saja,
    /// tanpa hitungan/kick). Dipertahankan agar JSON lama terbaca.
    pub antitoxic_max_warn: u32,
    /// Legacy: hitungan pelanggaran toxic lama, tidak dipakai lagi.
    pub toxic_warns: HashMap<String, u32>,
    pub anticustom_rules: Vec<AntiCustomRule>,
    /// Jeda antispam (detik antar pesan dianggap spam).
    pub antispam_delay_secs: u64,

    // -- welcome/goodbye/intro/rules --
    pub welcome_on: bool,
    pub welcome_msg: Option<String>,
    pub goodbye_on: bool,
    /// True bila admin pernah mengatur goodbye eksplisit
    /// (.goodbye on/off atau .setgoodbye). Membedakan "belum
    /// pernah diatur" (ikut toggle .welcome lama di guard) dari
    /// "sengaja dimatikan".
    pub goodbye_set: bool,
    pub goodbye_msg: Option<String>,
    pub intro: Option<String>,
    pub rules: Option<String>,

    // -- warn --
    pub warnings: HashMap<String, Vec<WarnEntry>>,
    pub max_warnings: u32,

    // -- absen --
    pub absen: Option<AbsenSession>,

    // -- mute / slowmode --
    /// JID member yang di-mute bot-side (.mutemember).
    pub muted_members: Vec<String>,
    /// .mutegc: command bot hanya untuk admin/owner.
    pub mute_gc: bool,
    pub slowmode_on: bool,
    pub slowmode_secs: u64,
    /// "all" | "onlycommand".
    pub slowmode_mode: String,
    /// Terakhir member kirim pesan (slowmode/antispam): JID -> unix ms.
    pub last_msg_ms: HashMap<String, u64>,

    // -- jadwal buka/tutup --
    pub schedule_open: Option<String>,
    pub schedule_close: Option<String>,

    // -- auto* toggles --
    pub autoai: bool,
    pub autoai_mode: String,
    pub autoai_logic: String,
    pub autoai_type: String,
    pub autodl: bool,
    pub autoforward: bool,
    pub automedia: bool,
    pub autoreply_on: bool,
    pub autoreplies: Vec<AutoReply>,
    pub autosticker: bool,

    // -- notif* toggles --
    pub notif_open: bool,
    pub notif_close: bool,
    pub notif_promote: bool,
    pub notif_demote: bool,
    pub notif_gantitag: bool,
    pub notif_sholat: bool,

    // -- mode bot per grup --
    /// .botmode: md|cpanel|pushkontak|store|otp|all.
    pub bot_mode: String,
    /// .publicthisgc/.selfthisgc: Some(true)=public, Some(false)=self.
    pub public_override: Option<bool>,
    /// .banchat: grup diban dari bot (owner tetap bisa).
    pub banned: bool,
    pub game_on: bool,
    pub rpg_on: bool,

    // -- statistik & sewa --
    pub chat_stats: HashMap<String, ChatStat>,
    pub sewa: Option<SewaInfo>,
}

impl Default for GroupCfg {
    fn default() -> Self {
        Self {
            antibot: false,
            anticustom: false,
            antidocument: false,
            antijudol: false,
            antilinkall: false,
            antilinkgc: false,
            antimedia: false,
            antiphising: false,
            antispam: false,
            antisticker: false,
            antiswgc: false,
            antitagsw: false,
            antitoxic: false,
            metode: HashMap::new(),
            antilink_patterns: Vec::new(),
            toxic_words: Vec::new(),
            antitoxic_max_warn: 2,
            toxic_warns: HashMap::new(),
            anticustom_rules: Vec::new(),
            antispam_delay_secs: 2,
            welcome_on: false,
            welcome_msg: None,
            goodbye_on: false,
            goodbye_set: false,
            goodbye_msg: None,
            intro: None,
            rules: None,
            warnings: HashMap::new(),
            max_warnings: default_max_warn(),
            absen: None,
            muted_members: Vec::new(),
            mute_gc: false,
            slowmode_on: false,
            slowmode_secs: default_slowmode_secs(),
            slowmode_mode: "all".to_string(),
            last_msg_ms: HashMap::new(),
            schedule_open: None,
            schedule_close: None,
            autoai: false,
            autoai_mode: String::new(),
            autoai_logic: String::new(),
            autoai_type: String::new(),
            autodl: false,
            autoforward: false,
            automedia: false,
            autoreply_on: false,
            autoreplies: Vec::new(),
            autosticker: false,
            notif_open: false,
            notif_close: false,
            notif_promote: false,
            notif_demote: false,
            notif_gantitag: false,
            notif_sholat: false,
            bot_mode: "all".to_string(),
            public_override: None,
            banned: false,
            game_on: true,
            rpg_on: true,
            chat_stats: HashMap::new(),
            sewa: None,
        }
    }
}

impl GroupCfg {
    /// Baca toggle anti*/auto*/notif* berdasarkan nama command.
    pub fn toggle(&self, name: &str) -> Option<bool> {
        Some(match name {
            "antibot" => self.antibot,
            "anticustom" => self.anticustom,
            "antidocument" => self.antidocument,
            "antijudol" => self.antijudol,
            "antilinkall" => self.antilinkall,
            "antilinkgc" => self.antilinkgc,
            "antimedia" => self.antimedia,
            "antiphising" => self.antiphising,
            "antispam" => self.antispam,
            "antisticker" => self.antisticker,
            "antiswgc" => self.antiswgc,
            "antitagsw" => self.antitagsw,
            "antitoxic" => self.antitoxic,
            "autoai" => self.autoai,
            "autodl" => self.autodl,
            "autoforward" => self.autoforward,
            "automedia" => self.automedia,
            "autoreply" => self.autoreply_on,
            "autosticker" => self.autosticker,
            "notifopengroup" => self.notif_open,
            "notifclosegroup" => self.notif_close,
            "notifpromote" => self.notif_promote,
            "notifdemote" => self.notif_demote,
            "notifgantitag" => self.notif_gantitag,
            "notifsholat" => self.notif_sholat,
            "game" => self.game_on,
            "rpg" => self.rpg_on,
            _ => return None,
        })
    }

    /// Set toggle berdasarkan nama command. False bila nama tak dikenal.
    pub fn set_toggle(&mut self, name: &str, value: bool) -> bool {
        match name {
            "antibot" => self.antibot = value,
            "anticustom" => self.anticustom = value,
            "antidocument" => self.antidocument = value,
            "antijudol" => self.antijudol = value,
            "antilinkall" => self.antilinkall = value,
            "antilinkgc" => self.antilinkgc = value,
            "antimedia" => self.antimedia = value,
            "antiphising" => self.antiphising = value,
            "antispam" => self.antispam = value,
            "antisticker" => self.antisticker = value,
            "antiswgc" => self.antiswgc = value,
            "antitagsw" => self.antitagsw = value,
            "antitoxic" => self.antitoxic = value,
            "autoai" => self.autoai = value,
            "autodl" => self.autodl = value,
            "autoforward" => self.autoforward = value,
            "automedia" => self.automedia = value,
            "autoreply" => self.autoreply_on = value,
            "autosticker" => self.autosticker = value,
            "notifopengroup" => self.notif_open = value,
            "notifclosegroup" => self.notif_close = value,
            "notifpromote" => self.notif_promote = value,
            "notifdemote" => self.notif_demote = value,
            "notifgantitag" => self.notif_gantitag = value,
            "notifsholat" => self.notif_sholat = value,
            "game" => self.game_on = value,
            "rpg" => self.rpg_on = value,
            _ => return false,
        }
        true
    }

    pub fn metode(&self, feature: &str) -> &str {
        self.metode
            .get(feature)
            .map(|s| s.as_str())
            .unwrap_or("remove")
    }

    /// Tambah pola antilink (normalisasi lowercase, tanpa duplikat).
    /// Return true bila benar-benar ditambahkan.
    pub fn add_antilink_pattern(&mut self, pattern: &str) -> bool {
        let p = normalize_pattern(pattern);
        if p.is_empty() || self.antilink_patterns.contains(&p) {
            return false;
        }
        self.antilink_patterns.push(p);
        true
    }

    pub fn del_antilink_pattern(&mut self, pattern: &str) -> bool {
        let p = normalize_pattern(pattern);
        let before = self.antilink_patterns.len();
        self.antilink_patterns.retain(|x| x != &p);
        self.antilink_patterns.len() != before
    }

    pub fn add_toxic_word(&mut self, word: &str) -> bool {
        let w = word.trim().to_lowercase();
        if w.is_empty() || self.toxic_words.contains(&w) {
            return false;
        }
        self.toxic_words.push(w);
        true
    }

    pub fn del_toxic_word(&mut self, word: &str) -> bool {
        let w = word.trim().to_lowercase();
        let before = self.toxic_words.len();
        self.toxic_words.retain(|x| x != &w);
        self.toxic_words.len() != before
    }

    /// Tambah warn; return jumlah warn sekarang.
    pub fn add_warn(&mut self, jid: &str, reason: &str, by: &str, now: u64) -> usize {
        let list = self.warnings.entry(jid.to_string()).or_default();
        list.push(WarnEntry {
            reason: reason.to_string(),
            time: now,
            by: by.to_string(),
        });
        list.len()
    }

    /// Reset warn satu member; return jumlah sebelum direset.
    pub fn reset_warn(&mut self, jid: &str) -> usize {
        self.warnings.remove(jid).map(|v| v.len()).unwrap_or(0)
    }

    pub fn mute_member(&mut self, jid: &str) -> bool {
        if self.muted_members.iter().any(|m| m == jid) {
            return false;
        }
        self.muted_members.push(jid.to_string());
        true
    }

    pub fn unmute_member(&mut self, jid: &str) -> bool {
        let before = self.muted_members.len();
        self.muted_members.retain(|m| m != jid);
        self.muted_members.len() != before
    }

    pub fn is_muted(&self, jid: &str) -> bool {
        self.muted_members.iter().any(|m| m == jid)
    }

    /// Catat satu pesan untuk statistik chat.
    pub fn note_chat(&mut self, jid: &str, name: &str, now: u64) {
        let stat = self.chat_stats.entry(jid.to_string()).or_default();
        stat.count += 1;
        if !name.is_empty() {
            stat.name = name.to_string();
        }
        stat.last_at = now;
    }

    /// Leaderboard chat: (jid, stat) urut count menurun.
    pub fn top_chat(&self, limit: usize) -> Vec<(&String, &ChatStat)> {
        let mut rows: Vec<(&String, &ChatStat)> = self.chat_stats.iter().collect();
        rows.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(b.0)));
        rows.truncate(limit);
        rows
    }
}

/// Normalisasi pola antilink: buang skema/www, lowercase.
pub fn normalize_pattern(raw: &str) -> String {
    let mut p = raw.trim().to_lowercase();
    for prefix in ["https://", "http://", "www."] {
        if let Some(rest) = p.strip_prefix(prefix) {
            p = rest.to_string();
        }
    }
    p.trim_end_matches('/').to_string()
}

/// Seluruh data conv_group.json.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvGroupData {
    pub groups: HashMap<String, GroupCfg>,
    /// .anticulik (global, owner): bot keluar bila ditambah tanpa izin.
    pub anticulik: bool,
    /// Sistem sewa aktif global (.checksewa).
    pub sewa_enabled: bool,
    /// Sticker-command global: hash fileSha256 (hex) -> command.
    pub sticker_cmds: HashMap<String, String>,
    /// Giveaway per id.
    pub giveaways: HashMap<String, Giveaway>,
    /// Pengingat makan: "chat|sender" -> Reminder.
    pub notif_makan: HashMap<String, Reminder>,
    /// Pengingat tidur: "chat|sender" -> Reminder.
    pub notif_tidur: HashMap<String, Reminder>,
}

impl ConvGroupData {
    pub fn group(&self, chat: &str) -> GroupCfg {
        self.groups.get(chat).cloned().unwrap_or_default()
    }

    pub fn group_mut(&mut self, chat: &str) -> &mut GroupCfg {
        self.groups.entry(chat.to_string()).or_default()
    }
}

fn data_path(database_dir: &str) -> PathBuf {
    Path::new(database_dir).join("conv_group.json")
}

pub fn load(database_dir: &str) -> ConvGroupData {
    std::fs::read_to_string(data_path(database_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(database_dir: &str, data: &ConvGroupData) {
    let _ = std::fs::create_dir_all(database_dir);
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let path = data_path(database_dir);
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Cache in-memory per database_dir agar hook pesan masuk tidak
/// membaca file tiap pesan. Kunci: path file data.
fn cache() -> &'static Mutex<HashMap<String, ConvGroupData>> {
    static CACHE: OnceLock<Mutex<HashMap<String, ConvGroupData>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Baca data (dari cache; muat dari disk pada akses pertama).
pub fn read(database_dir: &str) -> ConvGroupData {
    let key = data_path(database_dir).to_string_lossy().to_string();
    let mut map = cache().lock().unwrap();
    map.entry(key)
        .or_insert_with(|| load(database_dir))
        .clone()
}

/// Ubah data lalu simpan ke disk (tmp+rename). Return hasil closure.
pub fn update<R>(database_dir: &str, f: impl FnOnce(&mut ConvGroupData) -> R) -> R {
    let key = data_path(database_dir).to_string_lossy().to_string();
    let (result, snapshot) = {
        let mut map = cache().lock().unwrap();
        let data = map.entry(key).or_insert_with(|| load(database_dir));
        let result = f(data);
        (result, data.clone())
    };
    save(database_dir, &snapshot);
    result
}

/// Parse argumen on/off ala plugin JS.
pub fn parse_on_off(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "on" | "aktif" | "nyala" | "1" | "true" | "enable" | "enabled" => Some(true),
        "off" | "mati" | "nonaktif" | "0" | "false" | "disable" | "disabled" => Some(false),
        _ => None,
    }
}

/// Parse jam "HH:MM"/"HH.MM" -> "HH:MM" ternormalisasi.
pub fn parse_hhmm(raw: &str) -> Option<String> {
    let cleaned = raw.trim().replace('.', ":");
    let (h, m) = cleaned.split_once(':')?;
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some(format!("{h:02}:{m:02}"))
}

/// Parse daftar jam pisah koma (.notifmakan on 07.00,12.00).
pub fn parse_jadwal_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .filter_map(parse_hhmm)
        .collect()
}

/// Parse durasi giveaway "30s|5m|1h|1d" -> detik.
pub fn parse_duration_secs(raw: &str) -> Option<u64> {
    let raw = raw.trim().to_lowercase();
    let (num, mult) = if let Some(n) = raw.strip_suffix('s') {
        (n, 1u64)
    } else if let Some(n) = raw.strip_suffix('m') {
        (n, 60)
    } else if let Some(n) = raw.strip_suffix('h') {
        (n, 3600)
    } else if let Some(n) = raw.strip_suffix('d') {
        (n, 86400)
    } else {
        return None;
    };
    let num: u64 = num.trim().parse().ok()?;
    if num == 0 {
        return None;
    }
    Some(num * mult)
}

/// Teks sisa sewa ala checksewa.js.
pub fn sewa_countdown(expired_at: u64, now: u64) -> (String, bool) {
    if expired_at <= now {
        return ("EXPIRED".to_string(), true);
    }
    let diff = expired_at - now;
    let days = diff / 86400;
    let hours = (diff % 86400) / 3600;
    let minutes = (diff % 3600) / 60;
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days} hari"));
    }
    if hours > 0 {
        parts.push(format!("{hours} jam"));
    }
    if minutes > 0 && days == 0 {
        parts.push(format!("{minutes} menit"));
    }
    if parts.is_empty() {
        parts.push("kurang dari 1 menit".to_string());
    }
    (parts.join(" "), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> String {
        let dir = std::env::temp_dir().join(format!(
            "asuma-conv-group-test-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.to_string_lossy().to_string()
    }

    #[test]
    fn roundtrip_json() {
        let dir = temp_db("roundtrip");
        let mut data = ConvGroupData::default();
        data.anticulik = true;
        let g = data.group_mut("123@g.us");
        g.antibot = true;
        g.welcome_msg = Some("Halo {user}".into());
        g.add_warn("6281@s.whatsapp.net", "spam", "6282@s.whatsapp.net", 100);
        g.absen = Some(AbsenSession {
            keterangan: "Kelas".into(),
            created_by: "6282@s.whatsapp.net".into(),
            created_at: 90,
            peserta: vec!["6281@s.whatsapp.net".into()],
        });
        data.sticker_cmds
            .insert("abcd".into(), "menu".into());
        save(&dir, &data);
        let back = load(&dir);
        assert!(back.anticulik);
        let g = back.group("123@g.us");
        assert!(g.antibot);
        assert_eq!(g.welcome_msg.as_deref(), Some("Halo {user}"));
        assert_eq!(g.warnings["6281@s.whatsapp.net"].len(), 1);
        assert_eq!(g.absen.unwrap().peserta.len(), 1);
        assert_eq!(back.sticker_cmds["abcd"], "menu");
        // Grup tak dikenal -> default.
        assert!(!back.group("lain@g.us").antibot);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn toggle_semua_nama() {
        let mut g = GroupCfg::default();
        for name in [
            "antibot", "anticustom", "antidocument", "antijudol", "antilinkall",
            "antilinkgc", "antimedia", "antiphising", "antispam", "antisticker",
            "antiswgc", "antitagsw", "antitoxic", "autoai", "autodl",
            "autoforward", "automedia", "autoreply", "autosticker",
            "notifopengroup", "notifclosegroup", "notifpromote", "notifdemote",
            "notifgantitag", "notifsholat",
        ] {
            assert_eq!(g.toggle(name), Some(false), "{name} default off");
            assert!(g.set_toggle(name, true), "{name}");
            assert_eq!(g.toggle(name), Some(true), "{name} on");
        }
        // game/rpg default ON.
        assert_eq!(g.toggle("game"), Some(true));
        assert!(g.set_toggle("rpg", false));
        assert_eq!(g.toggle("rpg"), Some(false));
        assert_eq!(g.toggle("tidakada"), None);
        assert!(!g.set_toggle("tidakada", true));
    }

    #[test]
    fn pola_dan_toxic() {
        let mut g = GroupCfg::default();
        assert!(g.add_antilink_pattern("https://www.Example.COM/"));
        assert!(!g.add_antilink_pattern("example.com")); // duplikat
        assert!(g.del_antilink_pattern("EXAMPLE.com"));
        assert!(!g.del_antilink_pattern("example.com"));
        assert!(g.add_toxic_word("  Kasar "));
        assert!(!g.add_toxic_word("kasar"));
        assert!(g.del_toxic_word("KASAR"));
    }

    #[test]
    fn warn_mute_absen_stats() {
        let mut g = GroupCfg::default();
        assert_eq!(g.add_warn("a@s.whatsapp.net", "x", "b", 1), 1);
        assert_eq!(g.add_warn("a@s.whatsapp.net", "y", "b", 2), 2);
        assert_eq!(g.reset_warn("a@s.whatsapp.net"), 2);
        assert_eq!(g.reset_warn("a@s.whatsapp.net"), 0);
        assert!(g.mute_member("a@s.whatsapp.net"));
        assert!(!g.mute_member("a@s.whatsapp.net"));
        assert!(g.is_muted("a@s.whatsapp.net"));
        assert!(g.unmute_member("a@s.whatsapp.net"));
        g.note_chat("a@s.whatsapp.net", "A", 10);
        g.note_chat("a@s.whatsapp.net", "A", 11);
        g.note_chat("b@s.whatsapp.net", "B", 12);
        let top = g.top_chat(10);
        assert_eq!(top[0].0, "a@s.whatsapp.net");
        assert_eq!(top[0].1.count, 2);
    }

    #[test]
    fn parse_helpers() {
        assert_eq!(parse_on_off(" ON "), Some(true));
        assert_eq!(parse_on_off("off"), Some(false));
        assert_eq!(parse_on_off("gas"), None);
        assert_eq!(parse_hhmm("7.05").as_deref(), Some("07:05"));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_jadwal_list("07.00,12:00,xx"), vec!["07:00", "12:00"]);
        assert_eq!(parse_duration_secs("5m"), Some(300));
        assert_eq!(parse_duration_secs("1d"), Some(86400));
        assert_eq!(parse_duration_secs("0m"), None);
        assert_eq!(parse_duration_secs("5x"), None);
        let (txt, expired) = sewa_countdown(1000 + 2 * 86400 + 3600, 1000);
        assert!(!expired);
        assert_eq!(txt, "2 hari 1 jam");
        assert!(sewa_countdown(500, 1000).1);
    }
}
