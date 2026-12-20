//! State persisten batch E (owner/main/info/religi/berita/utility):
//! `database/conv_owner.json`.
//!
//! Yang disimpan di sini: daftar premium + expiry (daftar nomornya
//! sendiri tetap ditulis ke `database/premium.json` yang dibaca
//! handle.rs tiap pesan, jadi addprem benar-benar berlaku), partner,
//! sewa grup + expiry, grant akses, toggle auto*/only*/sistem*,
//! cap energi, limit default, teks payment/rules, override nama
//! tampilan (bot/dev/owner), threshold similarity, jeda bcpc,
//! daftar schedule, registry chat yang pernah terlihat (untuk bcpc),
//! cooldown gacha, watchlist gag, plugin yang di-disable, dan error
//! terakhir untuk .cekerror.
//!
//! Catatan jujur: sebagian toggle (anticall, autotyping, autoread,
//! onlygc/onlypc/onlyadmin/onlythisgrup, botafk, cmdvn, autosholat,
//! autosahur, autojoingc, autosambut, welcomeall/goodbyeall,
//! aktifaudiomenu, srt, similarity, sistemenergi, sistemdaftar,
//! akses, botmode selain public/self) baru tersimpan di sini;
//! penegakannya butuh hook di handle.rs yang di luar lingkup batch
//! ini. Perintahnya membalas catatan itu apa adanya.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::lib::handle::Ctx;

pub static LOCK: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PremEntry {
    /// Epoch detik kedaluwarsa; 0 = permanen.
    #[serde(default)]
    pub expiry: u64,
    #[serde(default)]
    pub added_at: u64,
    #[serde(default)]
    pub by: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SewaEntry {
    /// Nama grup bila diketahui.
    #[serde(default)]
    pub name: String,
    /// Epoch detik kedaluwarsa; 0 = permanen.
    #[serde(default)]
    pub expiry: u64,
    #[serde(default)]
    pub added_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AksesEntry {
    pub cmd: String,
    pub number: String,
    /// Epoch detik kedaluwarsa; 0 = permanen.
    #[serde(default)]
    pub expiry: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ScheduleEntry {
    pub id: u64,
    /// Chat tujuan (JID string).
    pub chat: String,
    pub text: String,
    /// Epoch detik waktu kirim.
    pub at: u64,
    #[serde(default)]
    pub done: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ChatEntry {
    #[serde(default)]
    pub is_group: bool,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub last_seen: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ConvState {
    pub premium: BTreeMap<String, PremEntry>,
    pub partner: Vec<String>,
    pub sewa: BTreeMap<String, SewaEntry>,
    pub akses: Vec<AksesEntry>,
    /// Toggle boolean generik: anticall, autoread, autotyping,
    /// autobio, autoreactsw, autoreadsw, autosambut, autosholat,
    /// autosahur, autojoingc, onlygc, onlypc, onlyadmin,
    /// onlythisgrup, botafk, cmdvn, aktifaudiomenu, welcomeall,
    /// goodbyeall, srt, similarity, sistemenergi, sistemdaftar,
    /// energitoggle, autobackup, sewabot.
    pub toggles: BTreeMap<String, bool>,
    /// Setting teks generik: botmode, setmenu, setreply,
    /// setwelcometype, setgoodbyetype, setownertype,
    /// setaudioallmenu, onlythisgrup_jid, prefix_note, bio_text.
    pub settings: BTreeMap<String, String>,
    /// Cap energi user biasa / premium (0 = tanpa cap khusus).
    pub cap_free: i64,
    pub cap_prem: i64,
    pub cap_energi: i64,
    /// Default untuk user baru (user_pack belum membacanya).
    pub limit_default_energi: i64,
    pub limit_default_koin: i64,
    pub payment_text: String,
    pub rules_text: String,
    /// Override nama tampilan saja (config.toml tidak diubah).
    pub bot_name: String,
    pub dev_name: String,
    pub owner_name: String,
    pub similarity_threshold: f64,
    pub bcpc_delay_secs: u64,
    pub schedules: Vec<ScheduleEntry>,
    pub next_schedule_id: u64,
    /// Registry chat yang pernah memakai perintah batch ini.
    pub chats: BTreeMap<String, ChatEntry>,
    pub gacha_last: BTreeMap<String, u64>,
    pub gag_watch: Vec<String>,
    pub disabled_plugins: Vec<String>,
    pub last_error: String,
    pub error_count: u64,
}

impl Default for ConvState {
    fn default() -> Self {
        Self {
            premium: BTreeMap::new(),
            partner: Vec::new(),
            sewa: BTreeMap::new(),
            akses: Vec::new(),
            toggles: BTreeMap::new(),
            settings: BTreeMap::new(),
            cap_free: 100,
            cap_prem: 500,
            cap_energi: 100,
            limit_default_energi: 100,
            limit_default_koin: 100,
            payment_text: String::new(),
            rules_text: String::new(),
            bot_name: String::new(),
            dev_name: String::new(),
            owner_name: String::new(),
            similarity_threshold: 0.7,
            bcpc_delay_secs: 3,
            schedules: Vec::new(),
            next_schedule_id: 1,
            chats: BTreeMap::new(),
            gacha_last: BTreeMap::new(),
            gag_watch: Vec::new(),
            disabled_plugins: Vec::new(),
            last_error: String::new(),
            error_count: 0,
        }
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn state_path(database_dir: &str) -> PathBuf {
    PathBuf::from(database_dir).join("conv_owner.json")
}

pub fn load(database_dir: &str) -> ConvState {
    std::fs::read_to_string(state_path(database_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(database_dir: &str, state: &ConvState) {
    let path = state_path(database_dir);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(state) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub fn load_ctx(ctx: &Ctx) -> ConvState {
    load(&ctx.state.config.database_dir)
}

pub fn save_ctx(ctx: &Ctx, state: &ConvState) {
    save(&ctx.state.config.database_dir, state);
}

/// True bila expiry (epoch detik, 0 = permanen) sudah lewat.
pub fn is_expired(expiry: u64, now: u64) -> bool {
    expiry != 0 && expiry <= now
}

/// Parse durasi: `30d`, `7h` (hari), `12j`/`12jam`, `30m`/`30menit`,
/// `45s`/`45detik`, `2w`/`2minggu`, `1y`/`1tahun`, angka polos =
/// hari, `permanent`/`permanen`/`selamanya`/`0` = permanen.
/// Return Some(detik) dengan 0 = permanen, None = tidak dikenal.
pub fn parse_duration(raw: &str) -> Option<u64> {
    let s = raw.trim().to_lowercase();
    if matches!(s.as_str(), "permanent" | "permanen" | "selamanya" | "forever" | "0") {
        return Some(0);
    }
    let (num, mult): (&str, u64) = if let Some(n) = s.strip_suffix("menit") {
        (n, 60)
    } else if let Some(n) = s.strip_suffix("detik") {
        (n, 1)
    } else if let Some(n) = s.strip_suffix("minggu") {
        (n, 7 * 86_400)
    } else if let Some(n) = s.strip_suffix("tahun") {
        (n, 365 * 86_400)
    } else if let Some(n) = s.strip_suffix("hari") {
        (n, 86_400)
    } else if let Some(n) = s.strip_suffix("jam") {
        (n, 3_600)
    } else if let Some(n) = s.strip_suffix('d') {
        (n, 86_400)
    } else if let Some(n) = s.strip_suffix('h') {
        // Di plugin JS Indonesia `7h` = 7 hari.
        (n, 86_400)
    } else if let Some(n) = s.strip_suffix('j') {
        (n, 3_600)
    } else if let Some(n) = s.strip_suffix('w') {
        (n, 7 * 86_400)
    } else if let Some(n) = s.strip_suffix('y') {
        (n, 365 * 86_400)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 60)
    } else if let Some(n) = s.strip_suffix('s') {
        (n, 1)
    } else {
        (s.as_str(), 86_400)
    };
    let n: u64 = num.trim().parse().ok()?;
    if n == 0 {
        return Some(0);
    }
    Some(n.saturating_mul(mult))
}

/// Sisa waktu manusiawi dari expiry; "permanen" bila 0.
pub fn fmt_remaining(expiry: u64, now: u64) -> String {
    if expiry == 0 {
        return "permanen".to_string();
    }
    if expiry <= now {
        return "kedaluwarsa".to_string();
    }
    let left = expiry - now;
    let (d, h, m) = (left / 86_400, (left % 86_400) / 3_600, (left % 3_600) / 60);
    if d > 0 {
        format!("{d} hari {h} jam")
    } else if h > 0 {
        format!("{h} jam {m} menit")
    } else if m > 0 {
        format!("{m} menit")
    } else {
        format!("{left} detik")
    }
}

/// Parse jumlah dengan sufiks: `1000`, `10k`, `5jt`/`5juta`,
/// `2m`/`2M` (juta, gaya Indonesia), `1b`/`1M` besar tidak dipakai,
/// `1t`/`1triliun`. Titik/koma pemisah ribuan dibuang.
pub fn parse_amount(raw: &str) -> Option<i64> {
    let s = raw.trim().to_lowercase().replace(['.', ','], "");
    let (num, mult): (&str, i64) = if let Some(n) = s.strip_suffix("triliun") {
        (n, 1_000_000_000_000)
    } else if let Some(n) = s.strip_suffix("juta") {
        (n, 1_000_000)
    } else if let Some(n) = s.strip_suffix("jt") {
        (n, 1_000_000)
    } else if let Some(n) = s.strip_suffix('t') {
        (n, 1_000_000_000_000)
    } else if let Some(n) = s.strip_suffix('b') {
        (n, 1_000_000_000)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 1_000_000)
    } else if let Some(n) = s.strip_suffix('k') {
        (n, 1_000)
    } else {
        (s.as_str(), 1)
    };
    let n: i64 = num.trim().parse().ok()?;
    Some(n.saturating_mul(mult))
}

/// Cari perintah yang namanya mengandung query (case-insensitive),
/// yang persis/awalan didahulukan. Untuk .carifitur/.searchplugin.
pub fn search_commands<'a>(query: &str, list: &[&'a str]) -> Vec<&'a str> {
    let q = query.trim().to_lowercase().trim_start_matches('.').to_string();
    if q.is_empty() {
        return Vec::new();
    }
    let mut exact = Vec::new();
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for name in list {
        let n = name.to_lowercase();
        if n == q {
            exact.push(*name);
        } else if n.starts_with(&q) {
            prefix.push(*name);
        } else if n.contains(&q) {
            contains.push(*name);
        }
    }
    exact.extend(prefix);
    exact.extend(contains);
    exact
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip() {
        let mut st = ConvState::default();
        st.premium.insert(
            "6281234567890".into(),
            PremEntry { expiry: 1_900_000_000, added_at: 1_800_000_000, by: "owner".into() },
        );
        st.partner.push("628999".into());
        st.sewa.insert(
            "120363@g.us".into(),
            SewaEntry { name: "Grup Tes".into(), expiry: 0, added_at: 1 },
        );
        st.toggles.insert("anticall".into(), true);
        st.payment_text = "DANA 08xx".into();
        st.schedules.push(ScheduleEntry {
            id: 1,
            chat: "6281@s.whatsapp.net".into(),
            text: "halo".into(),
            at: 1_900_000_000,
            done: false,
        });
        let json = serde_json::to_string(&st).unwrap();
        let back: ConvState = serde_json::from_str(&json).unwrap();
        assert_eq!(st, back);
        // File lama/kosong tetap termuat sebagai default.
        let empty: ConvState = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.cap_free, 100);
        assert_eq!(empty.bcpc_delay_secs, 3);
    }

    #[test]
    fn expiry_logic() {
        assert!(!is_expired(0, 1_000)); // permanen
        assert!(!is_expired(2_000, 1_000));
        assert!(is_expired(1_000, 1_000));
        assert!(is_expired(500, 1_000));
        assert_eq!(fmt_remaining(0, 1_000), "permanen");
        assert_eq!(fmt_remaining(500, 1_000), "kedaluwarsa");
        assert_eq!(fmt_remaining(1_000 + 2 * 86_400 + 3 * 3_600, 1_000), "2 hari 3 jam");
    }

    #[test]
    fn duration_parse() {
        assert_eq!(parse_duration("30d"), Some(30 * 86_400));
        assert_eq!(parse_duration("7h"), Some(7 * 86_400)); // hari, gaya JS ID
        assert_eq!(parse_duration("12jam"), Some(12 * 3_600));
        assert_eq!(parse_duration("30menit"), Some(30 * 60));
        assert_eq!(parse_duration("2minggu"), Some(14 * 86_400));
        assert_eq!(parse_duration("permanent"), Some(0));
        assert_eq!(parse_duration("5"), Some(5 * 86_400));
        assert_eq!(parse_duration("abc"), None);
    }

    #[test]
    fn amount_parse() {
        assert_eq!(parse_amount("1000"), Some(1000));
        assert_eq!(parse_amount("10k"), Some(10_000));
        assert_eq!(parse_amount("5jt"), Some(5_000_000));
        assert_eq!(parse_amount("1.500.000"), Some(1_500_000));
        assert_eq!(parse_amount("xyz"), None);
    }

    #[test]
    fn carifitur_search() {
        let list = ["addkoin", "delkoin", "koin", "addprem", "menu", "menucat"];
        assert_eq!(search_commands("koin", &list), vec!["koin", "addkoin", "delkoin"]);
        assert_eq!(search_commands(".add", &list), vec!["addkoin", "addprem"]);
        assert_eq!(search_commands("menu", &list), vec!["menu", "menucat"]);
        assert!(search_commands("zzz", &list).is_empty());
        assert!(search_commands("", &list).is_empty());
    }
}

/// Nama perintah + alias inventaris batch E (convert788/
/// E_owner_main_info.txt), untuk .carifitur/.searchplugin/
/// .totalfitur. Keluarga allmenu/menucat sengaja dibuang:
/// Renzy menghapusnya dari menu bot ini.
pub const INVENTORY_NAMES: &[&str] = &[
    "$", "=>", ">", "activejadibots", "addcoin", "adddcoin", "addenergi", "addenergiall",
    "addenergianall", "addenergy", "addexp", "addkoin", "addlevel", "addlvl", "addowner", "addpartner",
    "addplugin", "addprem", "addpremall", "addpremiumall", "addsewa", "addxp", "adminonly", "afkbot",
    "afkmode", "akses", "aktifaudiomenu", "anticall", "arsip", "audiomenu", "audioquran", "autobackup",
    "autobio", "autojoingc", "autoreactstory", "autoreactsw", "autoread", "autoreadstory", "autoreadsw", "autoreaksi",
    "autosahur", "autosambut", "autosholat", "autotyping", "baca", "bacasw", "backupdb", "backupsc",
    "backupstore", "bcgc", "bcpc", "bcpcjeda", "benefitowner", "benefitpartner", "benefitprem", "benefitpremium",
    "block", "bonusenergiall", "botafk", "botmode", "broadcastprem", "buatgrup", "buatsaluran", "capenergi",
    "capfree", "capprem", "carifitur", "cekerror", "cekgrup", "ceksaluran", "cekschedule", "cekscheduler",
    "changelog", "channelinfo", "checkban", "cleardata", "cleardb", "clearsampah", "clearsession", "clearsessions",
    "cleartemp", "cmdvn", "colongpp", "countplugin", "credits", "custompayment", "daftarsewa", "dbbackup",
    "defaultlimitreset", "delaybcpc", "delcoin", "delenergi", "delenergy", "deletejadibot", "delexp", "delkoin",
    "dellevel", "delmoney", "delpartner", "delpremall", "delpremiumall", "delsession", "delsessions", "delsewa",
    "deltemp", "delxp", "deploy", "disableplugin", "distribusi", "donasi", "downloaddb", "enableplugin",
    "energitoggle", "ev", "eval", "evaluate", "exec", "execute", "fiturpremium", "gacha",
    "gag", "gag2", "gagwatch", "gamenew", "ganti-asset", "ganti-namabot", "ganti-namadev", "ganti-namaowner",
    "ganti-okkotsu-demote.jpg", "ganti-okkotsu-games.jpg", "ganti-okkotsu-goodbye.jpg", "ganti-okkotsu-levelup.jpg", "ganti-okkotsu-promote.jpg", "ganti-okkotsu-rpg.jpg", "ganti-okkotsu-rules.jpg", "ganti-okkotsu-store.jpg",
    "ganti-okkotsu-v8.jpg", "ganti-okkotsu-welcome.jpg", "ganti-okkotsu-winner.jpg", "ganti-okkotsu.jpg", "ganti-okkotsu.mp3", "ganti-okkotsu.mp4", "ganti-okkotsu2.jpg", "ganti-okkotsu3.jpg",
    "ganti-pp-kosong.jpg", "gantiasset", "gantibot", "ganticode", "gantideveloper", "gantigames", "gantigoodbye", "gantiokkotsu",
    "gantiokkotsu2", "gantiokkotsu3", "gantiokkotsuaudio", "gantiokkotsudemote", "gantiokkotsularge", "gantiokkotsulevelup", "gantiokkotsupromote", "gantiokkotsuv8",
    "gantiokkotsuvideo", "gantiokkotsuwinner", "gantippkosong", "gantirpg", "gantirules", "gantiscraper", "gantistore", "gantiwelcome",
    "gball", "getdb", "giveenergi", "giveexp", "givekoin", "givelevel", "globalgoodbye", "globalwelcome",
    "goodbyeall", "groupinfo", "hapusdata", "hapusenergi", "hapusgrup", "hapusjadibot", "hapussaluran", "howmuchenergy",
    "infotourney", "inspect", "jadibotaktif", "jadwalbola", "jedabcpc", "join", "keuntunganpartner", "kill",
    "killalljadibots", "kredit", "kurangenergi", "kurangexp", "kurangkoin", "latency2", "leave", "leaveall",
    "limitdefault", "listjadibotaktif", "listpartner", "listsewa", "livebola", "livescore", "lockgroup", "lockgrup",
    "menuhtml", "mode", "murrotal", "mutechat", "newgame", "offenergi", "okkotsu-large", "onenergi",
    "onlyadmin", "onlygc", "onlypc", "onlythisgroup", "onlythisgrup", "owner", "ownerbenefits", "ownerfitur",
    "ownerstyle", "ownertype", "ownervariant", "p2", "partnerbenefits", "pauseschedule", "pay", "payment",
    "pinchat", "ping2", "plugin-template", "prefix", "premiumbenefits", "premiumfitur", "ptvch", "ptvchanel",
    "ptvstory", "publicadmin", "qris", "reactsw", "readstory", "removeenergi", "removeexp", "removejadibot",
    "removekoin", "removepremall", "renewsewa", "resetbotrules", "resetdata", "resetdb", "resetlimitdefault", "resetrules",
    "resumeschedule", "rules", "run", "sampah", "savedb", "savekontak", "sc", "schedstart",
    "schedstatus", "schedstop", "schedule", "schedulerstatus", "searchplugin", "selfadmin", "setasset", "setaturanbot",
    "setaudioallmenu", "setaudiomenu", "setbotrules", "setdefaultlimit", "setgoodbyetype", "setjedabcpc", "setlimitdefault", "setmenu",
    "setmode", "setnamabot", "setnamadev", "setnamebot", "setnamedev", "setokkotsu", "setokkotsu2", "setokkotsu3",
    "setokkotsuaudio", "setokkotsudemote", "setokkotsugames", "setokkotsugoodbye", "setokkotsularge", "setokkotsulevelup", "setokkotsupromote", "setokkotsurpg",
    "setokkotsurules", "setokkotsustore", "setokkotsuv8", "setokkotsuvideo", "setokkotsuwelcome", "setokkotsuwinner", "setownertype", "setpayment",
    "setpaytext", "setppkosong", "setpremall", "setreply", "setrules", "setsimilarity", "setwelcometype", "sewabot",
    "sewalist", "shufflereply", "shufflereplythumb", "shutdown", "sim", "similarity", "sistemdaftar", "sistemenergi",
    "skor", "skorbola", "speed2", "sprem", "srt", "startschedule", "startscheduler", "stats",
    "status2", "stop", "stopalljadibot", "stopbcpc", "stopbroadcastpc", "stopdandeletejadibot", "stopschedule", "stopscheduler",
    "stopsemuajadibot", "storebackup", "swgc", "swgcall", "swgcv2", "swgcv2all", "sys2", "tambahenergi",
    "tambahexp", "tambahkoin", "tambahlevel", "templateplugin", "test", "thanksto", "toggleaudiomenu", "totalcmd",
    "totalfeature", "totalfitur", "tplplugin", "tqto", "unblock", "upch", "vercel", "vncmd",
    "voicecommand", "wcall", "welcomeall", "whatrolethis", "wipedata", "wipedb", "youhugame",
];
