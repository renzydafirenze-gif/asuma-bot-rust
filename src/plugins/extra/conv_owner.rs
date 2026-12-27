//! Batch E konversi 788 plugin JS: owner/main/info/religi/islamic/
//! berita/utility (convert788/E_owner_main_info.txt, 171 plugin).
//!
//! Sengaja TIDAK dibuat: keluarga allmenu/menucat/setallmenu/
//! setmenucat (dihapus Renzy dari menu bot ini), berita/antara
//! (sudah ada di info_pack.rs dengan RSS Antara yang sama),
//! deploy Vercel (butuh token; dibalas info), eval JavaScript
//! (tidak ada di Rust; .eval/.exec = shell owner seperti `$`).
//! `addplugin` di sini tertutup dispatch lama owner::addplugins
//! yang lebih dulu cocok; disable/enable/search/template plugin
//! tetap jalan dari sini. `gacha` bentrok alias fun_pack
//! (cekgacha) — yang menang tergantung urutan wiring extra::run.
//!
//! State: database/conv_owner.json (conv_owner_state.rs).
//! Ekonomi admin menulis langsung database/users.json lewat
//! helper pub(crate) user_pack; premium menulis
//! database/premium.json (dibaca handle.rs tiap pesan) + expiry
//! di conv_owner.json yang di-prune malas tiap perintah batch ini.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use whatsapp_rust::prelude::*;
use whatsapp_rust::{
    GroupCreateOptions, GroupParticipantOptions, ProfilePictureLookup, ProfilePictureRequest,
    ProfilePictureTarget, ProfilePictureType, StatusSendOptions,
};
use whatsapp_rust::waproto::whatsapp as wa;

use super::conv_owner_state::{
    fmt_remaining, is_expired, load_ctx, now_secs, parse_amount, parse_duration, save_ctx,
    search_commands, AksesEntry, ChatEntry, ConvState, PremEntry, ScheduleEntry, SewaEntry,
    INVENTORY_NAMES,
};
use super::{fun_pack, info_pack, noapi_pack, rpg_pack, user_pack};
use crate::auth::sqlite;
use crate::lib::handle::Ctx;
use crate::lib::{scrape, setup};
use crate::plugins::owner::ban;

pub const COMMANDS: &[&str] = &[
    // main / info (publik)
    "benefitpartner", "partnerbenefits", "keuntunganpartner",
    "benefitowner", "ownerbenefits", "ownerfitur",
    "benefitpremium", "premiumbenefits", "premiumfitur", "benefitprem",
    "changelog", "fiturpremium", "howmuchenergy", "whatrolethis",
    "carifitur", "donasi", "gacha", "gamenew", "newgame", "youhugame",
    "menuhtml", "owner", "ping2", "speed2", "p2", "latency2", "sys2", "status2",
    "rules", "sc", "stats", "test",
    "totalfitur", "totalfeature", "totalcmd", "countplugin", "distribusi",
    "tqto", "thanksto", "credits", "kredit",
    "gag", "growagarden", "gaginfo", "gag2", "gagwatch",
    "infotourney", "tourney", "turnamen", "mltourney",
    "jadwalbola", "bola", "football", "soccer", "jadwalsepakbola",
    "livescore", "skorbola", "livebola", "skor",
    "murrotal", "murottal", "quraudio",
    "audioquran", "audio-quran",
    "inspect", "cekgrup", "ceksaluran", "groupinfo", "channelinfo",
    "payment", "pay", "qris", "sewabot",
    // owner: ekonomi
    "addenergi", "tambahenergi", "giveenergi", "addenergy",
    "addenergiall", "addenergianall", "bonusenergiall",
    "addexp", "tambahexp", "giveexp", "addxp",
    "addkoin", "tambahkoin", "givekoin", "addcoin", "adddcoin",
    "addlevel", "tambahlevel", "givelevel", "addlvl",
    "delenergi", "kurangenergi", "removeenergi", "hapusenergi", "delenergy",
    "delexp", "kurangexp", "removeexp", "delxp",
    "delkoin", "kurangkoin", "removekoin", "delcoin", "delmoney",
    "dellevel", "kuranglevel",
    "capenergi", "capfree", "capprem",
    "setlimitdefault", "setdefaultlimit", "limitdefault",
    "resetlimitdefault", "defaultlimitreset",
    "energitoggle", "offenergi", "onenergi", "sistemenergi", "sistemdaftar",
    // owner: prem/partner/sewa/akses/owner
    "addowner", "delowner", "listowner",
    "addpartner", "delpartner", "listpartner",
    "addprem", "delprem", "listprem", "cekprem",
    "addpremall", "addpremiumall", "setpremall",
    "delpremall", "delpremiumall", "removepremall",
    "addsewa", "delsewa", "listsewa", "sewalist", "daftarsewa", "renewsewa",
    "akses", "addakses", "delakses", "listakses",
    // owner: toggle & mode
    "aktifaudiomenu", "audiomenu", "setaudiomenu", "toggleaudiomenu",
    "anticall", "autobackup", "autobio", "autojoingc",
    "autoreactsw", "autoreaksi", "reactsw", "autoreactstory",
    "autoread", "autoreadsw", "autoreadstory", "readstory", "bacasw",
    "autosambut", "autosholat", "autosahur", "autotyping",
    "botafk", "afkbot", "afkmode",
    "botmode", "setmode", "mode",
    "cmdvn", "voicecommand", "vncmd",
    "goodbyeall", "gball", "globalgoodbye", "leaveall",
    "welcomeall", "wcall", "globalwelcome",
    "onlyadmin", "selfadmin", "publicadmin", "adminonly",
    "onlygc", "onlypc",
    "onlythisgrup", "onlythisgroup", "lockgrup", "lockgroup",
    "similarity", "setsimilarity", "sim",
    "srt", "shufflereplythumb", "shufflereply",
    // owner: broadcast & chat
    "bcgc", "bcpc", "bcpcjeda", "delaybcpc", "jedabcpc", "setjedabcpc",
    "stopbcpc", "stopbroadcastpc", "broadcastprem",
    "block", "unblock", "checkban",
    "arsip", "unarsip", "baca", "mutechat", "unmutechat",
    "pinchat", "unpinchat", "savekontak",
    "join", "leave", "hapusgrup", "buatgrup", "creategc",
    "buatsaluran", "hapussaluran",
    "colongpp", "getpp", "sprem",
    "swgc", "swgcall", "swgcv2", "swgcv2all",
    "upch", "ptvch", "ptvchanel", "ptvstory",
    // owner: database & sistem
    "backupdb", "dbbackup", "backupstore", "storebackup",
    "backupsc", "savedb", "downloaddb", "getdb",
    "resetdb", "cleardb", "wipedb",
    "hapusdata", "resetdata", "cleardata", "wipedata",
    "clearsessions", "clearsession", "delsession", "delsessions",
    "cekerror", "sampah", "clearsampah", "cleartemp", "deltemp",
    "eval", "ev", "evaluate", "exec", "run", "execute",
    "deploy", "vercel", "stop", "shutdown", "kill",
    "listjadibotaktif", "jadibotaktif", "activejadibots",
    "stopalljadibot", "stopsemuajadibot", "killalljadibots",
    "stopdandeletejadibot", "deletejadibot", "removejadibot", "hapusjadibot",
    // owner: plugin & schedule
    "addplugin", "searchplugin", "templateplugin", "tplplugin", "plugin-template",
    "disableplugin", "enableplugin",
    "schedule", "cekschedule", "cekscheduler", "schedulerstatus", "schedstatus",
    "startschedule", "startscheduler", "schedstart", "resumeschedule",
    "stopschedule", "stopscheduler", "schedstop", "pauseschedule",
    // owner: teks, nama, asset, tampilan
    "custompayment", "setpayment", "setpaytext",
    "setrules", "setbotrules", "setaturanbot", "resetrules", "resetbotrules",
    "prefix",
    "ganti-asset", "gantiasset", "setasset",
    "ganti-namabot", "setnamabot", "setnamebot", "gantibot",
    "ganti-namadev", "setnamadev", "setnamedev", "gantideveloper",
    "ganti-namaowner", "setnamaowner",
    "ganti-okkotsu.jpg", "gantiokkotsu", "setokkotsu",
    "ganti-okkotsu2.jpg", "gantiokkotsu2", "setokkotsu2",
    "ganti-okkotsu3.jpg", "gantiokkotsu3", "setokkotsu3",
    "ganti-okkotsu-v8.jpg", "gantiokkotsuv8", "setokkotsuv8",
    "ganti-okkotsu-welcome.jpg", "gantiwelcome", "setokkotsuwelcome",
    "ganti-okkotsu-goodbye.jpg", "gantigoodbye", "setokkotsugoodbye",
    "ganti-okkotsu-demote.jpg", "gantiokkotsudemote", "setokkotsudemote",
    "ganti-okkotsu-promote.jpg", "gantiokkotsupromote", "setokkotsupromote",
    "ganti-okkotsu-games.jpg", "gantigames", "setokkotsugames",
    "ganti-okkotsu-levelup.jpg", "gantiokkotsulevelup", "setokkotsulevelup",
    "ganti-okkotsu-rpg.jpg", "gantirpg", "setokkotsurpg",
    "ganti-okkotsu-rules.jpg", "gantirules", "setokkotsurules",
    "ganti-okkotsu-store.jpg", "gantistore", "setokkotsustore",
    "ganti-okkotsu-winner.jpg", "gantiokkotsuwinner", "setokkotsuwinner",
    "ganti-pp-kosong.jpg", "gantippkosong", "setppkosong",
    "ganti-okkotsu.mp3", "gantiokkotsuaudio", "setokkotsuaudio",
    "ganti-okkotsu.mp4", "gantiokkotsuvideo", "setokkotsuvideo",
    "okkotsu-large", "setokkotsularge", "gantiokkotsularge",
    "ganticode", "gantiscraper",
    "setaudioallmenu", "setmenu", "setownertype", "ownertype", "ownervariant",
    "ownerstyle", "setreply", "setwelcometype", "setgoodbyetype",
];

/// Baris menu (perintah, label, deskripsi) mengikuti bentuk Row
/// di main/menu.rs; parent yang memasang ke kategori.
pub const MENU: &[(&str, &str, &str)] = &[
    (".owner", ".owner", "Kontak owner bot"),
    (".sc", ".sc", "Link script bot"),
    (".donasi", ".donasi", "Info donasi & payment"),
    (".payment", ".payment", "Info pembayaran (alias: .pay .qris)"),
    (".rules", ".rules", "Aturan memakai bot"),
    (".stats", ".stats", "Statistik bot"),
    (".totalfitur", ".totalfitur", "Total fitur/command bot"),
    (".carifitur", ".carifitur <kata>", "Cari fitur/command"),
    (".ping2", ".ping2", "Performa & status sistem bot"),
    (".gacha", ".gacha", "Gacha hadiah acak (cooldown 5 menit)"),
    (".gamenew", ".gamenew", "Daftar game bot"),
    (".benefitpremium", ".benefitpremium", "Keuntungan premium"),
    (".benefitpartner", ".benefitpartner", "Keuntungan partner"),
    (".benefitowner", ".benefitowner", "Fitur khusus owner"),
    (".fiturpremium", ".fiturpremium", "Daftar fitur premium"),
    (".sewabot", ".sewabot", "Info sewa bot ke grup"),
    (".livescore", ".livescore", "Live score bola (Goal.com)"),
    (".jadwalbola", ".jadwalbola [liga]", "Jadwal pertandingan bola"),
    (".gag", ".gag", "Stok Grow a Garden (alias: .gag2 .gagwatch)"),
    (".infotourney", ".infotourney", "Info turnamen Mobile Legends"),
    (".audioquran", ".audioquran <surah>", "Audio murottal Al-Quran"),
    (".murrotal", ".murrotal <surah>", "Murottal per surah"),
    (".inspect", ".inspect <link>", "Info grup/saluran dari link"),
    (".howmuchenergy", ".howmuchenergy", "Cek energi & cap kamu"),
    (".whatrolethis", ".whatrolethis", "Role kamu di bot ini"),
    (".changelog", ".changelog", "Catatan perubahan bot"),
    (".tqto", ".tqto", "Kredit & terima kasih"),
    // owner
    (".addkoin", ".addkoin @user <jumlah>", "Tambah koin user (owner)"),
    (".addprem", ".addprem @user <durasi>", "Jadikan premium (owner)"),
    (".addsewa", ".addsewa <link/grup> <durasi>", "Tambah sewa grup (owner)"),
    (".listsewa", ".listsewa", "Daftar sewa grup (owner)"),
    (".bcgc", ".bcgc <teks>", "Broadcast ke semua grup (owner)"),
    (".bcpc", ".bcpc <teks>", "Broadcast ke chat pribadi terdaftar (owner)"),
    (".block", ".block @user", "Blokir nomor (owner)"),
    (".join", ".join <link grup>", "Bot masuk grup via link (owner)"),
    (".backupdb", ".backupdb", "Backup database (owner)"),
    (".schedule", ".schedule add <menit> <teks>", "Pesan terjadwal (owner)"),
    (".anticall", ".anticall on/off", "Toggle anti panggilan (owner)"),
    (".onlygc", ".onlygc on/off", "Bot hanya di grup (owner)"),
    (".searchplugin", ".searchplugin <kata>", "Cari plugin (owner)"),
];

/// Perintah khusus owner di batch ini (sisanya publik).
const OWNER_COMMANDS: &[&str] = &[
    "addenergi", "tambahenergi", "giveenergi", "addenergy",
    "addenergiall", "addenergianall", "bonusenergiall",
    "addexp", "tambahexp", "giveexp", "addxp",
    "addkoin", "tambahkoin", "givekoin", "addcoin", "adddcoin",
    "addlevel", "tambahlevel", "givelevel", "addlvl",
    "delenergi", "kurangenergi", "removeenergi", "hapusenergi", "delenergy",
    "delexp", "kurangexp", "removeexp", "delxp",
    "delkoin", "kurangkoin", "removekoin", "delcoin", "delmoney",
    "dellevel", "kuranglevel",
    "capenergi", "capfree", "capprem",
    "setlimitdefault", "setdefaultlimit", "limitdefault",
    "resetlimitdefault", "defaultlimitreset",
    "energitoggle", "offenergi", "onenergi", "sistemenergi", "sistemdaftar",
    "addowner", "delowner", "listowner",
    "addpartner", "delpartner", "listpartner",
    "addprem", "delprem", "listprem", "cekprem",
    "addpremall", "addpremiumall", "setpremall",
    "delpremall", "delpremiumall", "removepremall",
    "addsewa", "delsewa", "listsewa", "sewalist", "daftarsewa", "renewsewa",
    "akses", "addakses", "delakses", "listakses",
    "aktifaudiomenu", "audiomenu", "setaudiomenu", "toggleaudiomenu",
    "anticall", "autobackup", "autobio", "autojoingc",
    "autoreactsw", "autoreaksi", "reactsw", "autoreactstory",
    "autoread", "autoreadsw", "autoreadstory", "readstory", "bacasw",
    "autosambut", "autosholat", "autosahur", "autotyping",
    "botafk", "afkbot", "afkmode", "botmode", "setmode", "mode",
    "cmdvn", "voicecommand", "vncmd",
    "goodbyeall", "gball", "globalgoodbye", "leaveall",
    "welcomeall", "wcall", "globalwelcome",
    "onlyadmin", "selfadmin", "publicadmin", "adminonly",
    "onlygc", "onlypc", "onlythisgrup", "onlythisgroup", "lockgrup", "lockgroup",
    "similarity", "setsimilarity", "sim",
    "srt", "shufflereplythumb", "shufflereply",
    "bcgc", "bcpc", "bcpcjeda", "delaybcpc", "jedabcpc", "setjedabcpc",
    "stopbcpc", "stopbroadcastpc", "broadcastprem",
    "block", "unblock", "checkban",
    "arsip", "unarsip", "baca", "mutechat", "unmutechat",
    "pinchat", "unpinchat", "savekontak",
    "join", "leave", "hapusgrup", "buatgrup", "creategc", "buatsaluran", "hapussaluran",
    "colongpp", "getpp", "sprem",
    "swgc", "swgcall", "swgcv2", "swgcv2all",
    "upch", "ptvch", "ptvchanel", "ptvstory",
    "backupdb", "dbbackup", "backupstore", "storebackup",
    "backupsc", "savedb", "downloaddb", "getdb",
    "resetdb", "cleardb", "wipedb",
    "hapusdata", "resetdata", "cleardata", "wipedata",
    "clearsessions", "clearsession", "delsession", "delsessions",
    "cekerror", "sampah", "clearsampah", "cleartemp", "deltemp",
    "eval", "ev", "evaluate", "exec", "run", "execute",
    "deploy", "vercel", "stop", "shutdown", "kill",
    "listjadibotaktif", "jadibotaktif", "activejadibots",
    "stopalljadibot", "stopsemuajadibot", "killalljadibots",
    "stopdandeletejadibot", "deletejadibot", "removejadibot", "hapusjadibot",
    "addplugin", "searchplugin", "templateplugin", "tplplugin", "plugin-template",
    "disableplugin", "enableplugin",
    "schedule", "cekschedule", "cekscheduler", "schedulerstatus", "schedstatus",
    "startschedule", "startscheduler", "schedstart", "resumeschedule",
    "stopschedule", "stopscheduler", "schedstop", "pauseschedule",
    "custompayment", "setpayment", "setpaytext",
    "setrules", "setbotrules", "setaturanbot", "resetrules", "resetbotrules",
    "prefix",
    "ganti-asset", "gantiasset", "setasset",
    "ganti-namabot", "setnamabot", "setnamebot", "gantibot",
    "ganti-namadev", "setnamadev", "setnamedev", "gantideveloper",
    "ganti-namaowner", "setnamaowner",
    "ganti-okkotsu.jpg", "gantiokkotsu", "setokkotsu",
    "ganti-okkotsu2.jpg", "gantiokkotsu2", "setokkotsu2",
    "ganti-okkotsu3.jpg", "gantiokkotsu3", "setokkotsu3",
    "ganti-okkotsu-v8.jpg", "gantiokkotsuv8", "setokkotsuv8",
    "ganti-okkotsu-welcome.jpg", "gantiwelcome", "setokkotsuwelcome",
    "ganti-okkotsu-goodbye.jpg", "gantigoodbye", "setokkotsugoodbye",
    "ganti-okkotsu-demote.jpg", "gantiokkotsudemote", "setokkotsudemote",
    "ganti-okkotsu-promote.jpg", "gantiokkotsupromote", "setokkotsupromote",
    "ganti-okkotsu-games.jpg", "gantigames", "setokkotsugames",
    "ganti-okkotsu-levelup.jpg", "gantiokkotsulevelup", "setokkotsulevelup",
    "ganti-okkotsu-rpg.jpg", "gantirpg", "setokkotsurpg",
    "ganti-okkotsu-rules.jpg", "gantirules", "setokkotsurules",
    "ganti-okkotsu-store.jpg", "gantistore", "setokkotsustore",
    "ganti-okkotsu-winner.jpg", "gantiokkotsuwinner", "setokkotsuwinner",
    "ganti-pp-kosong.jpg", "gantippkosong", "setppkosong",
    "ganti-okkotsu.mp3", "gantiokkotsuaudio", "setokkotsuaudio",
    "ganti-okkotsu.mp4", "gantiokkotsuvideo", "setokkotsuvideo",
    "okkotsu-large", "setokkotsularge", "gantiokkotsularge",
    "ganticode", "gantiscraper",
    "setaudioallmenu", "setmenu", "setownertype", "ownertype", "ownervariant",
    "ownerstyle", "setreply", "setwelcometype", "setgoodbyetype",
];

/// Bendera stop broadcast berjalan (.stopbcpc).
static BC_STOP: AtomicBool = AtomicBool::new(false);
/// Generasi scheduler: naik tiap .stopschedule, task lama batal.
static SCHED_GEN: AtomicU64 = AtomicU64::new(0);
/// Generasi autobackup.
static AUTOBACKUP_GEN: AtomicU64 = AtomicU64::new(0);

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    register_chat_and_prune(ctx);
    if OWNER_COMMANDS.contains(&cmd) && !ctx.is_owner {
        ctx.reply("❌ Perintah ini khusus owner!").await?;
        return Ok(true);
    }
    match dispatch(ctx).await {
        Ok(()) => Ok(true),
        Err(e) => {
            let mut st = load_ctx(ctx);
            st.error_count += 1;
            st.last_error = format!("{} .{cmd}: {e}", now_secs());
            save_ctx(ctx, &st);
            Err(e)
        }
    }
}

/// Catat chat ini ke registry (untuk .bcpc) dan prune premium/
/// akses yang kedaluwarsa (premium.json ikut disinkronkan).
fn register_chat_and_prune(ctx: &Ctx) {
    let mut st = load_ctx(ctx);
    let chat = ctx.chat().to_string();
    let entry = st.chats.entry(chat).or_insert_with(ChatEntry::default);
    entry.is_group = ctx.m.is_group;
    if ctx.m.is_group && !ctx.group_name.is_empty() {
        entry.name = ctx.group_name.clone();
    }
    entry.last_seen = now_secs();
    if st.chats.len() > 5000 {
        if let Some(old) = st
            .chats
            .iter()
            .min_by_key(|(_, e)| e.last_seen)
            .map(|(k, _)| k.clone())
        {
            st.chats.remove(&old);
        }
    }
    let now = now_secs();
    let expired: Vec<String> = st
        .premium
        .iter()
        .filter(|(_, p)| is_expired(p.expiry, now))
        .map(|(n, _)| n.clone())
        .collect();
    if !expired.is_empty() {
        for n in &expired {
            st.premium.remove(n);
        }
        let mut list = sqlite::premium_numbers(&ctx.state.config.database_dir);
        list.retain(|n| !expired.contains(n));
        write_number_list(&ctx.state.config.database_dir, "premium.json", &list);
    }
    st.akses.retain(|a| !is_expired(a.expiry, now));
    save_ctx(ctx, &st);
}

fn write_number_list(database_dir: &str, file: &str, list: &[String]) {
    let path = Path::new(database_dir).join(file);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(path, s);
    }
}

// ---------------------------------------------------------------------------
// Helper umum
// ---------------------------------------------------------------------------

fn bot_display_name(ctx: &Ctx, st: &ConvState) -> String {
    if st.bot_name.is_empty() {
        ctx.state.config.name.clone()
    } else {
        st.bot_name.clone()
    }
}

/// Target nomor: mention pertama, lalu quoted sender, lalu argumen
/// nomor pertama yang masuk akal. Dinormalisasi digit (0 -> 62).
fn target_number(ctx: &Ctx) -> Option<String> {
    if let Some(m) = ctx.m.mentioned_jid.first() {
        let n = ban::normalize_number(m.split('@').next().unwrap_or(""));
        if n.len() >= 8 {
            return Some(n);
        }
    }
    if let Some(q) = &ctx.m.quoted {
        let n = ban::normalize_number(q.sender.split('@').next().unwrap_or(""));
        if n.len() >= 8 {
            return Some(n);
        }
    }
    for a in &ctx.args {
        let digits: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
        // Argumen jumlah murni pendek bukan nomor.
        if digits.len() >= 10 && a.chars().any(|c| c == '+' || c == '@') || digits.len() >= 11 {
            return Some(ban::normalize_number(&digits));
        }
        if digits.len() >= 10 && digits.starts_with("62") {
            return Some(ban::normalize_number(&digits));
        }
    }
    None
}

fn target_jid(ctx: &Ctx) -> Option<Jid> {
    if let Some(m) = ctx.m.mentioned_jid.first() {
        if let Ok(j) = m.parse::<Jid>() {
            return Some(j);
        }
    }
    if let Some(q) = &ctx.m.quoted {
        if let Ok(j) = q.sender.parse::<Jid>() {
            return Some(j);
        }
    }
    target_number(ctx).and_then(|n| format!("{n}@s.whatsapp.net").parse::<Jid>().ok())
}

/// Jumlah pertama di argumen yang bukan nomor target.
fn amount_arg(ctx: &Ctx, target: Option<&str>) -> Option<i64> {
    for a in &ctx.args {
        if let Some(v) = parse_amount(a) {
            let digits: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
            if Some(digits.as_str()) == target || Some(ban::normalize_number(&digits).as_str()) == target {
                continue;
            }
            return Some(v);
        }
    }
    None
}

fn parse_on_off(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "on" | "aktif" | "nyala" | "1" | "true" | "enable" => Some(true),
        "off" | "mati" | "nonaktif" | "0" | "false" | "disable" => Some(false),
        _ => None,
    }
}

/// Toggle generik tersimpan di conv_owner.json. `note` menjelaskan
/// batas penegakannya dengan jujur.
async fn toggle_cmd(ctx: &Ctx, key: &str, label: &str, note: &str) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let current = st.toggles.get(key).copied().unwrap_or(false);
    match parse_on_off(&ctx.text) {
        Some(v) => {
            st.toggles.insert(key.to_string(), v);
            save_ctx(ctx, &st);
            ctx.reply(format!(
                "⚙️ *{label}* sekarang *{}*.\n{note}",
                if v { "ON" } else { "OFF" }
            ))
            .await
        }
        None => {
            ctx.reply(format!(
                "⚙️ *{label}* saat ini: *{}*\nGunakan: {}{} on/off\n{note}",
                if current { "ON" } else { "OFF" },
                ctx.used_prefix,
                ctx.command
            ))
            .await
        }
    }
}

const NOTE_HOOK: &str =
    "_Catatan: setting tersimpan di database/conv_owner.json; penegakannya butuh hook di handle.rs (belum terpasang)._";

/// Nomor peserta grup ini (fetch metadata sendiri; ctx.participants
/// hanya diisi handle.rs untuk perintah grup tertentu).
async fn group_participant_numbers(ctx: &Ctx) -> anyhow::Result<Vec<String>> {
    let meta = tokio::time::timeout(
        Duration::from_secs(10),
        ctx.client().groups().fetch_metadata(ctx.chat()),
    )
    .await
    .map_err(|_| anyhow::anyhow!("timeout ambil metadata grup"))??;
    let mut out = Vec::new();
    for p in &meta.participants {
        let n = p
            .phone_number
            .as_ref()
            .map(|j| j.user.to_string())
            .unwrap_or_else(|| p.jid.user.to_string());
        if n.len() >= 8 {
            out.push(n);
        }
    }
    Ok(out)
}

fn fmt_num(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

fn rand_u64() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = nanos ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

async fn get_text(url: &str) -> anyhow::Result<String> {
    let client = scrape::http_client(20)?;
    let resp = client
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36",
        )
        .header("Accept-Language", "id-ID,id;q=0.9,en;q=0.7")
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("HTTP {}", resp.status().as_u16());
    }
    Ok(resp.text().await?)
}

async fn get_json(url: &str) -> anyhow::Result<serde_json::Value> {
    let text = get_text(url).await?;
    Ok(serde_json::from_str(&text)?)
}

fn all_command_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    v.extend_from_slice(COMMANDS);
    v.extend_from_slice(fun_pack::COMMANDS);
    v.extend_from_slice(info_pack::COMMANDS);
    v.extend_from_slice(user_pack::COMMANDS);
    v.extend_from_slice(noapi_pack::COMMANDS);
    v.extend_from_slice(rpg_pack::COMMANDS);
    v.extend_from_slice(&[
        "menu", "help", "ping", "info", "botinfo", "status", "botstatus",
        "hidetag", "tagall", "kick", "promote", "demote", "add", "antilink",
        "welcome", "antidelete", "sticker", "s", "toimg", "tomp4", "cfotolive", "iqc",
        "toaudio", "readvo", "brat", "tt", "tiktok", "play", "ytmp3",
        "ytmp4", "igdl", "get", "ssweb", "scrape", "headers", "cuaca",
        "sholat", "wiki", "translate", "afk", "remind", "family100",
        "public", "self", "restart", "setpref", "bc", "broadcast",
        "plugin", "listplugin", "getp", "delp", "addp", "getcase",
        "addcase", "delcase", "listcase", "jadibot", "stopjadibot",
        "listjadibot", "backup", "ban", "unban", "listban",
    ]);
    v.sort_unstable();
    v.dedup();
    v
}

async fn dispatch(ctx: &Ctx) -> anyhow::Result<()> {
    let cmd = ctx.command.as_str();
    match cmd {
        // ---- publik / info ----
        "owner" => owner_info(ctx).await,
        "sc" => {
            ctx.reply(
                "💻 *SCRIPT BOT*\n\nBot ini ditulis ulang ke Rust (ringan, tanpa API key).\nRepo: https://github.com/renzydafirenze-gif/asuma-bot-rust\n\n_Port dari script Asuma (asuma-labs/asuma, MIT)._",
            )
            .await
        }
        "donasi" | "payment" | "pay" | "qris" => payment_info(ctx).await,
        "rules" => rules_info(ctx).await,
        "tqto" | "thanksto" | "credits" | "kredit" => {
            ctx.reply(
                "🙏 *THANKS TO*\n\n• Renzy — owner & pengembang\n• asuma-labs — script Asuma asli (MIT)\n• whatsapp-rust — library WhatsApp Rust\n• Semua pengguna yang memakai bot ini",
            )
            .await
        }
        "changelog" => {
            ctx.reply(format!(
                "📝 *CHANGELOG*\n\nVersi bot: {}\n• Porting script Asuma ke Rust (ringan, RAM kecil)\n• Semua fitur scrape/lokal, tanpa API key\n• Paket konversi plugin: fun, info, user/RPG, owner/main/info",
                ctx.state.config.version
            ))
            .await
        }
        "test" => {
            ctx.reply(format!(
                "✅ Bot aktif! Uptime: {} detik.",
                ctx.state.uptime_secs()
            ))
            .await
        }
        "ping2" | "speed2" | "p2" | "latency2" | "sys2" | "status2" => ping2(ctx).await,
        "stats" => stats(ctx).await,
        "totalfitur" | "totalfeature" | "totalcmd" | "countplugin" | "distribusi" => {
            totalfitur(ctx).await
        }
        "carifitur" | "searchplugin" => carifitur(ctx).await,
        "gacha" => gacha(ctx).await,
        "gamenew" | "newgame" | "youhugame" => {
            ctx.reply(
                "🎮 *MENU GAME*\n\n• .family100 — tebak jawaban Family 100\n• .suit batu/gunting/kertas — suit lawan bot\n• .tebakangka <1-10> — tebak angka\n• .gacha — gacha hadiah\n• .adventure .mining .mancing .berburu .dungeon — RPG\n• .toko .inventory .bank — ekonomi RPG",
            )
            .await
        }
        "menuhtml" => menuhtml(ctx).await,
        "benefitowner" | "ownerbenefits" | "ownerfitur" => {
            ctx.reply(
                "👑 *FITUR OWNER*\n\n• Ekonomi: .addkoin .addexp .addlevel .addenergi (+del*, varian all)\n• Premium/partner/sewa: .addprem .addpartner .addsewa .listsewa\n• Broadcast: .bcgc .bcpc .broadcastprem\n• Grup: .join .leave .buatgrup .block .unblock\n• Sistem: .backupdb .backupsc .resetdb .cekerror .schedule\n• Toggle: .anticall .autoread .onlygc .onlypc .botmode\n• Shell: $ <perintah> / .eval <perintah>",
            )
            .await
        }
        "benefitpremium" | "premiumbenefits" | "premiumfitur" | "benefitprem" | "fiturpremium" => {
            ctx.reply(
                "💎 *BENEFIT PREMIUM*\n\n• Cap energi lebih besar\n• Akses fitur premium & prioritas\n• Broadcast khusus premium dari owner\n• Tanpa batasan user biasa di fitur tertentu\n\nMau premium? Ketik .owner untuk hubungi owner, atau .payment untuk info pembayaran.",
            )
            .await
        }
        "benefitpartner" | "partnerbenefits" | "keuntunganpartner" => {
            ctx.reply(
                "🤝 *BENEFIT PARTNER*\n\n• Nama tercantum sebagai partner bot\n• Akses setara premium\n• Prioritas request fitur & bantuan\n• Info update lebih dulu\n\nHubungi owner (.owner) untuk jadi partner.",
            )
            .await
        }
        "howmuchenergy" => howmuchenergy(ctx).await,
        "whatrolethis" => whatrolethis(ctx).await,
        "sewabot" => sewabot(ctx).await,
        "gag" | "growagarden" | "gaginfo" | "gag2" => gag(ctx, false).await,
        "gagwatch" => gag(ctx, true).await,
        "livescore" | "skorbola" | "livebola" | "skor" => bola(ctx, false).await,
        "jadwalbola" | "bola" | "football" | "soccer" | "jadwalsepakbola" => bola(ctx, true).await,
        "infotourney" | "tourney" | "turnamen" | "mltourney" => infotourney(ctx).await,
        "audioquran" | "audio-quran" => audioquran(ctx).await,
        "murrotal" | "murottal" | "quraudio" => murrotal(ctx).await,
        "inspect" | "cekgrup" | "ceksaluran" | "groupinfo" | "channelinfo" => inspect(ctx).await,
        // ---- owner: ekonomi ----
        "addkoin" | "tambahkoin" | "givekoin" | "addcoin" | "adddcoin" => {
            economy(ctx, "koin", 1).await
        }
        "delkoin" | "kurangkoin" | "removekoin" | "delcoin" | "delmoney" => {
            economy(ctx, "koin", -1).await
        }
        "addexp" | "tambahexp" | "giveexp" | "addxp" => economy(ctx, "exp", 1).await,
        "delexp" | "kurangexp" | "removeexp" | "delxp" => economy(ctx, "exp", -1).await,
        "addenergi" | "tambahenergi" | "giveenergi" | "addenergy" => {
            economy(ctx, "energi", 1).await
        }
        "delenergi" | "kurangenergi" | "removeenergi" | "hapusenergi" | "delenergy" => {
            economy(ctx, "energi", -1).await
        }
        "addlevel" | "tambahlevel" | "givelevel" | "addlvl" => economy(ctx, "level", 1).await,
        "dellevel" | "kuranglevel" => economy(ctx, "level", -1).await,
        "addenergiall" | "addenergianall" | "bonusenergiall" => addenergi_all(ctx).await,
        "capenergi" | "capfree" | "capprem" => cap_cmd(ctx).await,
        "setlimitdefault" | "setdefaultlimit" | "limitdefault" => limit_default(ctx, false).await,
        "resetlimitdefault" | "defaultlimitreset" => limit_default(ctx, true).await,
        "energitoggle" | "offenergi" | "onenergi" => {
            let v = if cmd == "offenergi" {
                Some(false)
            } else if cmd == "onenergi" {
                Some(true)
            } else {
                parse_on_off(&ctx.text)
            };
            match v {
                Some(v) => {
                    let mut st = load_ctx(ctx);
                    st.toggles.insert("sistemenergi".into(), v);
                    save_ctx(ctx, &st);
                    ctx.reply(format!(
                        "⚡ Sistem energi *{}*.\n{NOTE_HOOK}",
                        if v { "ON" } else { "OFF" }
                    ))
                    .await
                }
                None => toggle_cmd(ctx, "sistemenergi", "Sistem Energi", NOTE_HOOK).await,
            }
        }
        "sistemenergi" => toggle_cmd(ctx, "sistemenergi", "Sistem Energi", NOTE_HOOK).await,
        "sistemdaftar" => toggle_cmd(ctx, "sistemdaftar", "Sistem Daftar", NOTE_HOOK).await,
        // ---- owner: prem/partner/sewa/akses/owner ----
        "addowner" | "delowner" | "listowner" => owner_list_cmd(ctx).await,
        "addpartner" | "delpartner" | "listpartner" => partner_cmd(ctx).await,
        "addprem" | "delprem" | "listprem" | "cekprem" => prem_cmd(ctx).await,
        "addpremall" | "addpremiumall" | "setpremall" => prem_all(ctx, true).await,
        "delpremall" | "delpremiumall" | "removepremall" => prem_all(ctx, false).await,
        "addsewa" | "delsewa" | "listsewa" | "sewalist" | "daftarsewa" | "renewsewa" => {
            sewa_cmd(ctx).await
        }
        "akses" | "addakses" | "delakses" | "listakses" => akses_cmd(ctx).await,
        // ---- owner: toggle & mode ----
        "anticall" => toggle_cmd(ctx, "anticall", "Anticall", NOTE_HOOK).await,
        "autotyping" => toggle_cmd(ctx, "autotyping", "Auto Typing", NOTE_HOOK).await,
        "autoread" => toggle_cmd(ctx, "autoread", "Auto Read", NOTE_HOOK).await,
        "autosambut" => toggle_cmd(ctx, "autosambut", "Auto Sambut", NOTE_HOOK).await,
        "autosholat" => toggle_cmd(ctx, "autosholat", "Auto Sholat", NOTE_HOOK).await,
        "autosahur" => toggle_cmd(ctx, "autosahur", "Auto Sahur", NOTE_HOOK).await,
        "autojoingc" => toggle_cmd(ctx, "autojoingc", "Auto Join Grup", NOTE_HOOK).await,
        "cmdvn" | "voicecommand" | "vncmd" => {
            toggle_cmd(ctx, "cmdvn", "Command Voice Note", NOTE_HOOK).await
        }
        "aktifaudiomenu" | "audiomenu" | "setaudiomenu" | "toggleaudiomenu" => {
            toggle_cmd(ctx, "aktifaudiomenu", "Audio Menu", NOTE_HOOK).await
        }
        "welcomeall" | "wcall" | "globalwelcome" => {
            toggle_cmd(ctx, "welcomeall", "Welcome Semua Grup", NOTE_HOOK).await
        }
        "goodbyeall" | "gball" | "globalgoodbye" | "leaveall" => {
            toggle_cmd(ctx, "goodbyeall", "Goodbye Semua Grup", NOTE_HOOK).await
        }
        "onlygc" => toggle_cmd(ctx, "onlygc", "Only Grup", NOTE_HOOK).await,
        "onlypc" => toggle_cmd(ctx, "onlypc", "Only Private Chat", NOTE_HOOK).await,
        "onlyadmin" | "selfadmin" | "publicadmin" | "adminonly" => {
            toggle_cmd(ctx, "onlyadmin", "Only Admin", NOTE_HOOK).await
        }
        "onlythisgrup" | "onlythisgroup" | "lockgrup" | "lockgroup" => only_this_grup(ctx).await,
        "botafk" | "afkbot" | "afkmode" => toggle_cmd(ctx, "botafk", "Bot AFK", NOTE_HOOK).await,
        "srt" | "shufflereplythumb" | "shufflereply" => {
            toggle_cmd(ctx, "srt", "Shuffle Reply Thumb", NOTE_HOOK).await
        }
        "autoreadsw" | "autoreadstory" | "readstory" | "bacasw" => {
            toggle_cmd(
                ctx,
                "autoreadsw",
                "Auto Read Status",
                "_Catatan: perilaku saat ini diatur config redsw; toggle ini tersimpan untuk hook berikutnya._",
            )
            .await
        }
        "autoreactsw" | "autoreaksi" | "reactsw" | "autoreactstory" => {
            toggle_cmd(
                ctx,
                "autoreactsw",
                "Auto React Status",
                "_Catatan: perilaku saat ini diatur config redswrc; toggle ini tersimpan untuk hook berikutnya._",
            )
            .await
        }
        "autobio" => autobio(ctx).await,
        "botmode" | "setmode" | "mode" => botmode(ctx).await,
        "similarity" | "setsimilarity" | "sim" => similarity(ctx).await,
        // ---- owner: broadcast & chat ----
        "bcgc" => broadcast(ctx, "gc").await,
        "bcpc" => broadcast(ctx, "pc").await,
        "broadcastprem" => broadcast(ctx, "prem").await,
        "bcpcjeda" | "delaybcpc" | "jedabcpc" | "setjedabcpc" => bcpc_jeda(ctx).await,
        "stopbcpc" | "stopbroadcastpc" => {
            BC_STOP.store(true, Ordering::Relaxed);
            ctx.reply("🛑 Broadcast yang sedang berjalan diminta berhenti.").await
        }
        "block" | "unblock" => block_cmd(ctx).await,
        "checkban" => checkban(ctx).await,
        "arsip" | "unarsip" | "baca" | "mutechat" | "unmutechat" | "pinchat" | "unpinchat" => {
            chat_action(ctx).await
        }
        "savekontak" => savekontak(ctx).await,
        "join" | "leave" | "hapusgrup" | "buatgrup" | "creategc" => group_cmd(ctx).await,
        "buatsaluran" | "hapussaluran" => channel_cmd(ctx).await,
        "colongpp" | "getpp" => getpp(ctx).await,
        "sprem" => sprem(ctx).await,
        "swgc" | "swgcv2" => swgc(ctx, false).await,
        "swgcall" | "swgcv2all" => swgc(ctx, true).await,
        "upch" | "ptvch" | "ptvchanel" | "ptvstory" => upch(ctx).await,
        // ---- owner: database & sistem ----
        "backupdb" | "dbbackup" | "backupstore" | "storebackup" | "savedb" | "downloaddb"
        | "getdb" => backup_zip(ctx, false).await,
        "backupsc" => backup_zip(ctx, true).await,
        "autobackup" => autobackup(ctx).await,
        "resetdb" | "cleardb" | "wipedb" | "hapusdata" | "resetdata" | "cleardata"
        | "wipedata" => reset_db(ctx).await,
        "clearsessions" | "clearsession" | "delsession" | "delsessions" => {
            clear_sessions(ctx).await
        }
        "cekerror" => cekerror(ctx).await,
        "sampah" | "clearsampah" | "cleartemp" | "deltemp" => sampah(ctx).await,
        "eval" | "ev" | "evaluate" | "exec" | "run" | "execute" => eval_exec(ctx).await,
        "deploy" | "vercel" => {
            ctx.reply(
                "🚀 Deploy ke Vercel butuh token Vercel dan tidak diporting (tanpa API key/token di bot ini). Deploy manual dari repo: https://github.com/renzydafirenze-gif/asuma-bot-rust",
            )
            .await
        }
        "stop" | "shutdown" | "kill" => {
            ctx.reply(
                "🛑 Bot tidak dimatikan dari perintah ini (sengaja, agar tidak mati tak sengaja). Pakai .restart untuk mulai ulang, atau matikan prosesnya dari server/panel.",
            )
            .await
        }
        "listjadibotaktif" | "jadibotaktif" | "activejadibots" => list_jadibot(ctx).await,
        "stopalljadibot" | "stopsemuajadibot" | "killalljadibots" => stop_all_jadibot(ctx).await,
        "stopdandeletejadibot" | "deletejadibot" | "removejadibot" | "hapusjadibot" => {
            stop_delete_jadibot(ctx).await
        }
        // ---- owner: plugin & schedule ----
        "addplugin" => {
            ctx.reply(
                "🧩 .addplugin ditangani handler plugin lama (reply kode plugin lalu .addp <nama>). Lihat .listplugin / .templateplugin.",
            )
            .await
        }
        "templateplugin" | "tplplugin" | "plugin-template" => template_plugin(ctx).await,
        "disableplugin" | "enableplugin" => disable_plugin(ctx).await,
        "schedule" => schedule_cmd(ctx).await,
        "cekschedule" | "cekscheduler" | "schedulerstatus" | "schedstatus" => {
            cek_schedule(ctx).await
        }
        "startschedule" | "startscheduler" | "schedstart" | "resumeschedule" => {
            start_schedule(ctx).await
        }
        "stopschedule" | "stopscheduler" | "schedstop" | "pauseschedule" => {
            SCHED_GEN.fetch_add(1, Ordering::Relaxed);
            ctx.reply("⏸️ Semua scheduler dihentikan (daftar tetap tersimpan, .startschedule untuk jalan lagi).")
                .await
        }
        // ---- owner: teks, nama, asset, tampilan ----
        "custompayment" | "setpayment" | "setpaytext" => custom_payment(ctx).await,
        "setrules" | "setbotrules" | "setaturanbot" => set_rules(ctx, false).await,
        "resetrules" | "resetbotrules" => set_rules(ctx, true).await,
        "prefix" => prefix_cmd(ctx).await,
        "ganti-namabot" | "setnamabot" | "setnamebot" | "gantibot" => {
            set_display_name(ctx, "bot").await
        }
        "ganti-namadev" | "setnamadev" | "setnamedev" | "gantideveloper" => {
            set_display_name(ctx, "dev").await
        }
        "ganti-namaowner" | "setnamaowner" => set_display_name(ctx, "owner").await,
        "ganti-asset" | "gantiasset" | "setasset" => ganti_asset_list(ctx).await,
        "okkotsu-large" | "setokkotsularge" | "gantiokkotsularge" => {
            ganti_asset(ctx, &["okkotsu.jpg", "okkotsu-v7.jpg", "okkotsu-v8.jpg", "okkotsu-v9.jpg", "okkotsu-v10.jpg", "okkotsu-v11.jpg"])
                .await
        }
        "ganticode" | "gantiscraper" => ganti_code(ctx).await,
        "setaudioallmenu" | "setmenu" | "setownertype" | "ownertype" | "ownervariant"
        | "ownerstyle" | "setreply" | "setwelcometype" | "setgoodbyetype" => {
            display_setting(ctx).await
        }
        _ if cmd.starts_with("ganti") || cmd.starts_with("setokkotsu") || cmd.starts_with("setpp") => {
            let file = asset_file_for(cmd);
            ganti_asset(ctx, &[file]).await
        }
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Publik / info
// ---------------------------------------------------------------------------

async fn owner_info(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    let name = if st.owner_name.is_empty() {
        "Owner".to_string()
    } else {
        st.owner_name.clone()
    };
    let mut numbers = ctx.state.config.owner.clone();
    for n in sqlite::owner_numbers(&ctx.state.config.database_dir) {
        if !numbers.contains(&n) {
            numbers.push(n);
        }
    }
    if numbers.is_empty() {
        return ctx
            .reply("👑 Nomor owner belum diatur di config bot.")
            .await;
    }
    // Nomor owner ditampilkan lagi (order Renzy 2026-12-27),
    // relay .lapor tetap jadi jalur utama laporan.
    let links: Vec<String> = numbers
        .iter()
        .map(|n| format!("📱 wa.me/{n}"))
        .collect();
    let text = format!(
        "👑 *OWNER {}*\n\nNama: {name}\n{}\n\n📩 Atau hubungi owner lewat bot:\n`{}lapor <pesan kamu>`\n\nBuat premium, sewa bot, atau laporan bug. Balasan owner dikirim bot ke chat ini.",
        bot_display_name(ctx, &st),
        links.join("\n"),
        ctx.used_prefix
    );
    ctx.reply(text).await
}

fn payment_text(ctx: &Ctx, st: &ConvState) -> String {
    if !st.payment_text.is_empty() {
        return st
            .payment_text
            .replace("{bot}", &bot_display_name(ctx, st))
            .replace("{owner}", &st.owner_name);
    }
    "💳 *PAYMENT*\n\nInfo pembayaran belum diatur owner.\nHubungi owner lewat .owner untuk premium/sewa bot.".to_string()
}

async fn payment_info(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    let mut text = payment_text(ctx, &st);
    if ctx.command == "donasi" {
        text = format!("❤️ *DONASI*\n\nTerima kasih sudah mendukung bot ini!\n\n{text}");
    }
    ctx.reply(text).await
}

async fn rules_info(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    if !st.rules_text.is_empty() {
        return ctx.reply(st.rules_text.clone()).await;
    }
    ctx.reply(
        "📜 *RULES BOT*\n\n1. Jangan spam perintah.\n2. Jangan pakai bot untuk hal ilegal.\n3. Owner berhak mem-ban pengguna yang melanggar.\n4. Fitur premium/sewa sesuai masa aktifnya.\n\nDengan memakai bot ini kamu setuju aturan di atas.",
    )
    .await
}

async fn ping2(ctx: &Ctx) -> anyhow::Result<()> {
    let up = ctx.state.uptime_secs();
    let mem = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .map(|l| l.trim().trim_start_matches("VmRSS:").trim().to_string())
        })
        .unwrap_or_else(|| "-".into());
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    ctx.reply(format!(
        "🏓 *PING2 / STATUS SISTEM*\n\n⏱️ Uptime: {}j {}m {}d\n🧠 RAM proses: {mem}\n🖥️ CPU tersedia: {cpus}\n📦 Versi: {}\n🌐 Mode: {}",
        up / 3600,
        (up % 3600) / 60,
        up % 60,
        ctx.state.config.version,
        if ctx.state.is_public() { "public" } else { "self" }
    ))
    .await
}

async fn stats(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    let users = {
        let _g = user_pack::LOCK.lock().await;
        user_pack::load(ctx).values().filter(|u| u.registered).count()
    };
    let groups = ctx
        .client()
        .groups()
        .list_participating()
        .await
        .map(|g| g.len())
        .unwrap_or(0);
    ctx.reply(format!(
        "📊 *STATISTIK BOT*\n\n👥 User terdaftar: {users}\n👨‍👩‍👧 Grup diikuti: {groups}\n💎 Premium aktif: {}\n🤝 Partner: {}\n🏠 Sewa grup: {}\n🧩 Total command: {}\n⏱️ Uptime: {} detik",
        st.premium.len(),
        st.partner.len(),
        st.sewa.len(),
        all_command_names().len(),
        ctx.state.uptime_secs()
    ))
    .await
}

async fn totalfitur(ctx: &Ctx) -> anyhow::Result<()> {
    let names = all_command_names();
    ctx.reply(format!(
        "🧩 *TOTAL FITUR*\n\nTotal command terdaftar: *{}*\n• Batch owner/main/info: {}\n• Fun/primbon: {}\n• Info/religi: {}\n• User: {}\n• Tanpa API: {}\n• RPG: {}\n\nCari fitur: {}carifitur <kata>",
        names.len(),
        COMMANDS.len(),
        fun_pack::COMMANDS.len(),
        info_pack::COMMANDS.len(),
        user_pack::COMMANDS.len(),
        noapi_pack::COMMANDS.len(),
        rpg_pack::COMMANDS.len(),
        ctx.used_prefix
    ))
    .await
}

async fn carifitur(ctx: &Ctx) -> anyhow::Result<()> {
    let q = ctx.text.trim();
    if q.is_empty() {
        return ctx
            .reply(format!(
                "🔎 *CARI FITUR*\n\nContoh: {}carifitur koin",
                ctx.used_prefix
            ))
            .await;
    }
    let mut pool: Vec<&str> = all_command_names();
    pool.extend_from_slice(INVENTORY_NAMES);
    pool.sort_unstable();
    pool.dedup();
    let hits = search_commands(q, &pool);
    if hits.is_empty() {
        return ctx
            .reply(format!("🔎 Tidak ada fitur yang cocok dengan \"{q}\"."))
            .await;
    }
    let shown: Vec<String> = hits
        .iter()
        .take(40)
        .map(|n| format!("• {}{n}", ctx.used_prefix))
        .collect();
    ctx.reply(format!(
        "🔎 *HASIL CARI \"{q}\"* ({} cocok)\n\n{}",
        hits.len(),
        shown.join("\n")
    ))
    .await
}

async fn gacha(ctx: &Ctx) -> anyhow::Result<()> {
    let me = user_pack::key(ctx);
    let now = now_secs();
    {
        let st = load_ctx(ctx);
        if let Some(last) = st.gacha_last.get(&me) {
            if now.saturating_sub(*last) < 300 {
                let sisa = 300 - (now - *last);
                return ctx
                    .reply(format!(
                        "⏳ Gacha cooldown. Coba lagi dalam {} menit {} detik.",
                        sisa / 60,
                        sisa % 60
                    ))
                    .await;
            }
        }
    }
    let roll = rand_u64() % 100;
    let (label, koin, exp, energi): (&str, i64, i64, i64) = match roll {
        0..=4 => ("🌟 LEGENDARY", 5000, 500, 50),
        5..=19 => ("💎 EPIC", 1500, 200, 30),
        20..=49 => ("🔷 RARE", 500, 100, 15),
        _ => ("⚪ COMMON", 100, 25, 5),
    };
    let mut st = load_ctx(ctx);
    st.gacha_last.insert(me.clone(), now);
    save_ctx(ctx, &st);
    let applied = {
        let _g = user_pack::LOCK.lock().await;
        let mut users = user_pack::load(ctx);
        if let Some(u) = users.get_mut(&me).filter(|u| u.registered) {
            u.koin = u.koin.saturating_add(koin);
            u.energi = u.energi.saturating_add(energi);
            let naik = rpg_pack::grant_exp(u, exp);
            user_pack::save(ctx, &users);
            format!("\n🪙 +{koin} koin, ✨ +{exp} exp, ⚡ +{energi} energi{naik}")
        } else {
            "\n_Kamu belum terdaftar (.daftar) jadi hadiah tidak masuk akun._".to_string()
        }
    };
    ctx.reply(format!("🎰 *GACHA*\n\nKamu dapat: *{label}*{applied}"))
        .await
}

async fn menuhtml(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    let mut rows = String::new();
    for (cmd, label, desc) in MENU {
        rows += &format!("<tr><td>{cmd}</td><td>{label}</td><td>{desc}</td></tr>\n");
    }
    let html = format!(
        "<!DOCTYPE html><html lang=\"id\"><head><meta charset=\"utf-8\"><title>{} — Menu</title></head><body><h1>{}</h1><table border=\"1\" cellspacing=\"0\" cellpadding=\"6\"><tr><th>Command</th><th>Label</th><th>Deskripsi</th></tr>{rows}</table></body></html>",
        bot_display_name(ctx, &st),
        bot_display_name(ctx, &st)
    );
    setup::send_document(
        ctx.client(),
        ctx.chat(),
        html.into_bytes(),
        "menu.html",
        "text/html",
        Some("🌐 Menu bot versi HTML"),
    )
    .await
}

async fn howmuchenergy(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    let me = user_pack::key(ctx);
    let energi = {
        let _g = user_pack::LOCK.lock().await;
        user_pack::load(ctx).get(&me).map(|u| u.energi)
    };
    let cap = if ctx.is_prem { st.cap_prem } else { st.cap_free };
    match energi {
        Some(e) => {
            ctx.reply(format!(
                "⚡ *ENERGI KAMU*\n\nEnergi: {e}\nCap {}: {cap}\nSistem energi: {}",
                if ctx.is_prem { "premium" } else { "free" },
                if st.toggles.get("sistemenergi").copied().unwrap_or(true) {
                    "ON"
                } else {
                    "OFF"
                }
            ))
            .await
        }
        None => {
            ctx.reply("❌ Kamu belum terdaftar. Ketik .daftar <nama>.<umur>")
                .await
        }
    }
}

async fn whatrolethis(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    let number = if ctx.m.sender_number.is_empty() {
        ctx.m.sender.user.to_string()
    } else {
        ctx.m.sender_number.clone()
    };
    let role = if ctx.is_owner {
        "👑 Owner"
    } else if st.partner.contains(&number) {
        "🤝 Partner"
    } else if ctx.is_prem {
        "💎 Premium"
    } else {
        "👤 User biasa"
    };
    let mut text = format!("🎭 *ROLE KAMU*\n\nNomor: {number}\nRole: {role}");
    if let Some(p) = st.premium.get(&number) {
        text += &format!("\n💎 Premium sisa: {}", fmt_remaining(p.expiry, now_secs()));
    }
    ctx.reply(text).await
}

// ---------------------------------------------------------------------------
// Scrape publik tanpa API key
// ---------------------------------------------------------------------------

/// Format stok Grow a Garden dari JSON tracker publik keyless
/// (growagardenstock.vercel.app, API dokumentasi publiknya).
/// Parser generik: cari array berisi objek {name, quantity/value}
/// di bawah key yang mengandung "stock".
fn format_gag_stock(v: &serde_json::Value) -> String {
    fn walk(v: &serde_json::Value, key: &str, out: &mut Vec<(String, Vec<String>)>) {
        match v {
            serde_json::Value::Object(map) => {
                for (k, val) in map {
                    walk(val, k, out);
                }
            }
            serde_json::Value::Array(arr) => {
                let items: Vec<String> = arr
                    .iter()
                    .filter_map(|it| {
                        let name = it.get("name")?.as_str()?;
                        let qty = it
                            .get("quantity")
                            .or_else(|| it.get("value"))
                            .or_else(|| it.get("stock"))
                            .map(|q| match q {
                                serde_json::Value::String(s) => s.clone(),
                                other => other.to_string(),
                            })
                            .unwrap_or_default();
                        Some(if qty.is_empty() {
                            format!("- {name}")
                        } else {
                            format!("- {name}: {qty}")
                        })
                    })
                    .collect();
                if !items.is_empty() && key.to_lowercase().contains("stock") {
                    out.push((key.to_string(), items));
                } else {
                    for it in arr {
                        walk(it, key, out);
                    }
                }
            }
            _ => {}
        }
    }
    let mut sections = Vec::new();
    walk(v, "", &mut sections);
    let mut text = String::new();
    for (key, items) in sections.iter().take(8) {
        text += &format!("\n*{}*\n{}\n", key, items.join("\n"));
    }
    text
}

async fn gag(ctx: &Ctx, watch: bool) -> anyhow::Result<()> {
    let _ = ctx.m.react("⏳").await;
    if watch && !ctx.text.trim().is_empty() {
        let item = ctx.text.trim().to_lowercase();
        let mut st = load_ctx(ctx);
        if let Some(pos) = st.gag_watch.iter().position(|w| *w == item) {
            st.gag_watch.remove(pos);
            save_ctx(ctx, &st);
            return ctx
                .reply(format!("👀 \"{item}\" dihapus dari watchlist Grow a Garden."))
                .await;
        }
        st.gag_watch.push(item.clone());
        save_ctx(ctx, &st);
        return ctx
            .reply(format!(
                "👀 \"{item}\" ditambah ke watchlist. Ketik .gagwatch untuk cek stoknya sekarang."
            ))
            .await;
    }
    let json = match get_json("https://growagardenstock.vercel.app/api/stock/all").await {
        Ok(j) => j,
        Err(e) => {
            return ctx
                .reply(format!("❌ Gagal mengambil stok Grow a Garden: {e}"))
                .await
        }
    };
    let body = format_gag_stock(&json);
    if body.trim().is_empty() {
        return ctx
            .reply("⚠️ Stok Grow a Garden kosong/tidak terbaca saat ini.")
            .await;
    }
    let mut text = format!("🌱 *GROW A GARDEN STOCK* 🌱\n{body}");
    if watch {
        let st = load_ctx(ctx);
        if st.gag_watch.is_empty() {
            text += "\n_Watchlist kosong. Tambah: .gagwatch <nama item>_";
        } else {
            let lower = body.to_lowercase();
            text += "\n👀 *Watchlist:*";
            for w in &st.gag_watch {
                text += &format!(
                    "\n- {w}: {}",
                    if lower.contains(w) { "✅ ada di stok" } else { "❌ belum ada" }
                );
            }
        }
    }
    ctx.reply(text).await
}

/// Livescore/jadwalbola: scrape __NEXT_DATA__ goal.com/id/livescore
/// (sama seperti plugin JS; jadwalbola versi JS memakai API key
/// neoxr, di sini diganti sumber scrape yang sama).
async fn bola(ctx: &Ctx, jadwal: bool) -> anyhow::Result<()> {
    let _ = ctx.m.react("⏳").await;
    let html = match get_text("https://www.goal.com/id/livescore").await {
        Ok(h) => h,
        Err(e) => return ctx.reply(format!("❌ Gagal mengambil data bola: {e}")).await,
    };
    let Some(start) = html.find("__NEXT_DATA__") else {
        return ctx.reply("❌ Data skor tidak ditemukan di Goal.com.").await;
    };
    let rest = &html[start..];
    let Some(json_start) = rest.find('>') else {
        return ctx.reply("❌ Data skor tidak terbaca.").await;
    };
    let Some(json_end) = rest.find("</script>") else {
        return ctx.reply("❌ Data skor tidak terbaca.").await;
    };
    let json: serde_json::Value = match serde_json::from_str(&rest[json_start + 1..json_end]) {
        Ok(j) => j,
        Err(_) => return ctx.reply("❌ Data skor tidak terbaca.").await,
    };
    let groups = json
        .pointer("/props/pageProps/content/liveScores")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let filter = ctx.text.trim().to_lowercase();
    let mut text = if jadwal {
        "⚽ *JADWAL BOLA HARI INI* ⚽\n".to_string()
    } else {
        "⚽ *LIVE SCORE BOLA* ⚽\n".to_string()
    };
    let mut shown = 0;
    for g in &groups {
        if shown >= 12 {
            break;
        }
        let comp = g
            .pointer("/competition/name")
            .and_then(|v| v.as_str())
            .unwrap_or("-");
        if !filter.is_empty() && !comp.to_lowercase().contains(&filter) {
            continue;
        }
        let matches = g
            .get("matches")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if matches.is_empty() {
            continue;
        }
        text += &format!("\n🏆 *{}*\n", comp.to_uppercase());
        for m in matches.iter().take(8) {
            let a = m.pointer("/teamA/name").and_then(|v| v.as_str()).unwrap_or("?");
            let b = m.pointer("/teamB/name").and_then(|v| v.as_str()).unwrap_or("?");
            let score = |side: &str| -> String {
                match m.pointer(&format!("/score/{side}")) {
                    Some(serde_json::Value::Object(o)) => o
                        .get("current")
                        .or_else(|| o.get("normalTime"))
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "-".into()),
                    Some(v) => v.to_string(),
                    None => "-".into(),
                }
            };
            let status = m.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let status_id = match status {
                "FIXTURE" => "Belum mulai",
                "LIVE" => "Berlangsung",
                "FINISHED" => "Selesai",
                "HALF_TIME" => "Turun minum",
                "POSTPONED" => "Ditunda",
                "CANCELLED" => "Dibatalkan",
                other => other,
            };
            text += &format!(
                "▪️ {a} *[ {} - {} ]* {b}\n   └ _{status_id}_\n",
                score("teamA"),
                score("teamB")
            );
        }
        shown += 1;
    }
    if shown == 0 {
        return ctx
            .reply("⚽ Tidak ada pertandingan yang cocok saat ini.")
            .await;
    }
    text += "\n_Sumber: Goal.com_";
    ctx.reply(text).await
}

async fn infotourney(ctx: &Ctx) -> anyhow::Result<()> {
    let _ = ctx.m.react("⏳").await;
    let html = match get_text("https://infotourney.com/tournament/mobile-legends").await {
        Ok(h) => h,
        Err(e) => return ctx.reply(format!("❌ Gagal mengambil info turnamen: {e}")).await,
    };
    // Pola item: <h2 itemprop="name"><a href="...">Judul</a>
    let mut items: Vec<(String, String)> = Vec::new();
    let mut rest = html.as_str();
    while items.len() < 8 {
        let Some(pos) = rest.find("itemprop=\"name\"") else { break };
        rest = &rest[pos..];
        let Some(href_pos) = rest.find("href=\"") else { break };
        let after = &rest[href_pos + 6..];
        let Some(href_end) = after.find('"') else { break };
        let href = &after[..href_end];
        let Some(tag_end) = after.find('>') else { break };
        let title_start = &after[tag_end + 1..];
        let Some(title_end) = title_start.find('<') else { break };
        let title = title_start[..title_end].trim();
        if !title.is_empty() {
            let link = if href.starts_with("http") {
                href.to_string()
            } else {
                format!("https://infotourney.com{href}")
            };
            items.push((title.to_string(), link));
        }
        rest = title_start;
    }
    if items.is_empty() {
        return ctx
            .reply("⚠️ Info turnamen tidak terbaca saat ini (struktur situs berubah?).")
            .await;
    }
    let mut text = "🏆 *TURNAMEN MOBILE LEGENDS* 🏆\n".to_string();
    for (i, (title, link)) in items.iter().enumerate() {
        text += &format!("\n{}. *{title}*\n{link}\n", i + 1);
    }
    text += "\n_Sumber: infotourney.com_";
    ctx.reply(text).await
}

/// .audioquran <surah 1-114> [nama qari] — mp3quran.net API publik
/// tanpa key (sama seperti plugin JS).
async fn audioquran(ctx: &Ctx) -> anyhow::Result<()> {
    let surah: u32 = ctx
        .args
        .iter()
        .find_map(|a| a.parse::<u32>().ok())
        .unwrap_or(0);
    if surah == 0 || surah > 114 {
        return ctx
            .reply(format!(
                "🎧 *AUDIO QURAN*\n\nContoh:\n> {0}audioquran 1\n> {0}audioquran 36 sudais\n> {0}audioquran 18 afasy",
                ctx.used_prefix
            ))
            .await;
    }
    let _ = ctx.m.react("⏳").await;
    let keyword = ctx
        .args
        .iter()
        .filter(|a| a.parse::<u32>().is_err())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let json = match get_json("https://www.mp3quran.net/api/v3/reciters?language=eng").await {
        Ok(j) => j,
        Err(e) => return ctx.reply(format!("❌ Gagal mengambil daftar qari: {e}")).await,
    };
    let reciters = json
        .get("reciters")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let pick = reciters
        .iter()
        .find(|r| {
            let name = r.get("name").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            if keyword.is_empty() {
                name.contains("sudais") || name.contains("afasy") || name.contains("alafasy")
            } else {
                name.contains(&keyword)
            }
        })
        .or_else(|| reciters.first());
    let Some(reciter) = pick else {
        return ctx.reply("❌ Daftar qari kosong.").await;
    };
    let qari = reciter.get("name").and_then(|v| v.as_str()).unwrap_or("-");
    let server = reciter
        .pointer("/moshaf/0/server")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if server.is_empty() {
        return ctx.reply("❌ Server audio qari tidak ditemukan.").await;
    }
    let url = format!(
        "{}{:03}.mp3",
        if server.ends_with('/') {
            server.to_string()
        } else {
            format!("{server}/")
        },
        surah
    );
    match scrape::download_bytes(&url, 24 * 1024 * 1024).await {
        Ok(bytes) => {
            ctx.reply(format!("🎧 Surah {surah} — {qari}")).await?;
            setup::send_audio(ctx.client(), ctx.chat(), bytes, false).await
        }
        Err(e) => ctx.reply(format!("❌ Gagal mengunduh audio: {e}")).await,
    }
}

/// .murrotal <nama surah> — scrape islamipedia.id/murottal
/// (data-title/data-audio per .surah-item, sama seperti JS).
async fn murrotal(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_lowercase();
    if query.is_empty() {
        return ctx
            .reply(format!(
                "🎧 *MURROTTAL*\n\nContoh: {}murrotal al fatihah",
                ctx.used_prefix
            ))
            .await;
    }
    let _ = ctx.m.react("⏳").await;
    let html = match get_text("https://islamipedia.id/murottal/").await {
        Ok(h) => h,
        Err(e) => return ctx.reply(format!("❌ Gagal mengambil murottal: {e}")).await,
    };
    let norm = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect()
    };
    let q = norm(&query);
    let mut rest = html.as_str();
    let mut found: Option<(String, String)> = None;
    while let Some(pos) = rest.find("data-title=\"") {
        rest = &rest[pos + 12..];
        let Some(end) = rest.find('"') else { break };
        let title = rest[..end].to_string();
        let after = &rest[end..];
        let Some(apos) = after.find("data-audio=\"") else { break };
        // data-audio harus masih di elemen yang sama (jarak wajar).
        if apos > 600 {
            rest = after;
            continue;
        }
        let aafter = &after[apos + 12..];
        let Some(aend) = aafter.find('"') else { break };
        let audio = aafter[..aend].to_string();
        if norm(&title).contains(&q) && !audio.is_empty() {
            found = Some((title, audio));
            break;
        }
        rest = aafter;
    }
    let Some((title, audio)) = found else {
        return ctx
            .reply(format!("❌ Surah \"{query}\" tidak ditemukan. Coba .audioquran <nomor surah>."))
            .await;
    };
    match scrape::download_bytes(&audio, 24 * 1024 * 1024).await {
        Ok(bytes) => {
            ctx.reply(format!("🎧 Murottal {title}")).await?;
            setup::send_audio(ctx.client(), ctx.chat(), bytes, false).await
        }
        Err(e) => ctx.reply(format!("❌ Gagal mengunduh audio: {e}")).await,
    }
}

/// .inspect <link grup/saluran> / reply pesan / di grup tanpa argumen.
async fn inspect(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim().to_string();
    if let Some(pos) = text.find("chat.whatsapp.com/") {
        let code: String = text[pos + 18..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        return match ctx.client().groups().get_invite_info(&code).await {
            Ok(meta) => {
                ctx.reply(format!(
                    "👥 *INFO GRUP*\n\nNama: {}\nID: {}\nPeserta: {}\nDeskripsi: {}\nPembuat: {}",
                    meta.subject.clone().unwrap_or_else(|| "-".into()),
                    meta.id,
                    meta.participant_count
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| meta.participants.len().to_string()),
                    meta.description.clone().unwrap_or_else(|| "-".into()),
                    meta.creator
                        .as_ref()
                        .map(|j| j.to_string())
                        .unwrap_or_else(|| "-".into())
                ))
                .await
            }
            Err(e) => ctx.reply(format!("❌ Gagal inspect grup: {e}")).await,
        };
    }
    if let Some(pos) = text.find("whatsapp.com/channel/") {
        let code: String = text[pos + 21..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        return match ctx.client().newsletter().get_metadata_by_invite(&code).await {
            Ok(meta) => {
                ctx.reply(format!(
                    "📢 *INFO SALURAN*\n\nNama: {}\nID: {}\nPengikut: {}\nDeskripsi: {}",
                    meta.name,
                    meta.jid,
                    fmt_num(meta.subscriber_count as i64),
                    meta.description.clone().unwrap_or_else(|| "-".into())
                ))
                .await
            }
            Err(e) => ctx.reply(format!("❌ Gagal inspect saluran: {e}")).await,
        };
    }
    if let Some(q) = &ctx.m.quoted {
        return ctx
            .reply(format!(
                "🔍 *INSPECT PESAN*\n\nID: {}\nPengirim: {}\nTipe: {}\nTeks: {}\nChat: {}\nGrup: {}",
                q.id,
                q.sender,
                q.mtype,
                if q.text.is_empty() { "-" } else { &q.text },
                ctx.chat(),
                if ctx.m.is_group { "ya" } else { "tidak" }
            ))
            .await;
    }
    if ctx.m.is_group {
        return match ctx.client().groups().fetch_metadata(ctx.chat()).await {
            Ok(meta) => {
                let admins = meta
                    .participants
                    .iter()
                    .filter(|p| p.participant_type.is_admin())
                    .count();
                ctx.reply(format!(
                    "👥 *INFO GRUP INI*\n\nNama: {}\nID: {}\nPeserta: {}\nAdmin: {admins}\nDeskripsi: {}",
                    meta.subject.clone().unwrap_or_else(|| "-".into()),
                    meta.id,
                    meta.participants.len(),
                    meta.description.clone().unwrap_or_else(|| "-".into())
                ))
                .await
            }
            Err(e) => ctx.reply(format!("❌ Gagal ambil info grup: {e}")).await,
        };
    }
    ctx.reply(format!(
        "🔍 *INSPECT*\n\nContoh:\n> {0}inspect https://chat.whatsapp.com/xxxx\n> {0}inspect https://whatsapp.com/channel/xxxx\natau reply pesan lalu {0}inspect",
        ctx.used_prefix
    ))
    .await
}

async fn sewabot(ctx: &Ctx) -> anyhow::Result<()> {
    let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
    if matches!(sub.as_str(), "on" | "off" | "status" | "leave") {
        if !ctx.is_owner {
            return ctx.reply("❌ Sub-perintah sewabot khusus owner!").await;
        }
        let mut st = load_ctx(ctx);
        match sub.as_str() {
            "on" | "off" => {
                st.toggles.insert("sewabot".into(), sub == "on");
                save_ctx(ctx, &st);
                return ctx
                    .reply(format!(
                        "🏠 Sistem sewa bot *{}*.\n{NOTE_HOOK}",
                        if sub == "on" { "ON" } else { "OFF" }
                    ))
                    .await;
            }
            "leave" => {
                if !ctx.m.is_group {
                    return ctx.reply("❌ Perintah ini di dalam grup.").await;
                }
                let jid = ctx.chat().clone();
                return match ctx.client().groups().leave(jid).await {
                    Ok(()) => Ok(()),
                    Err(e) => ctx.reply(format!("❌ Gagal keluar grup: {e}")).await,
                };
            }
            _ => {
                return ctx
                    .reply(format!(
                        "🏠 *STATUS SEWA*\n\nSistem sewa: {}\nGrup terdaftar: {}",
                        if st.toggles.get("sewabot").copied().unwrap_or(false) {
                            "ON"
                        } else {
                            "OFF"
                        },
                        st.sewa.len()
                    ))
                    .await
            }
        }
    }
    let st = load_ctx(ctx);
    ctx.reply(format!(
        "🏠 *SEWA BOT*\n\nMau bot ini masuk grup kamu? Sewa lewat owner (.owner).\n\nBenefit:\n• Bot aktif di grup kamu selama masa sewa\n• Fitur premium untuk grup\n• Bantuan setting dari owner\n\nGrup yang sedang sewa: {}\nInfo pembayaran: .payment",
        st.sewa.len()
    ))
    .await
}

// ---------------------------------------------------------------------------
// Owner: ekonomi (users.json langsung)
// ---------------------------------------------------------------------------

fn exp_for_level(level: i64) -> i64 {
    if level <= 1 {
        0
    } else {
        (level - 1).saturating_mul(level - 1).saturating_mul(100)
    }
}

async fn economy(ctx: &Ctx, field: &str, sign: i64) -> anyhow::Result<()> {
    let Some(target) = target_number(ctx) else {
        return ctx
            .reply(format!(
                "❌ Format: {}{} @user <jumlah>",
                ctx.used_prefix, ctx.command
            ))
            .await;
    };
    let Some(amount) = amount_arg(ctx, Some(&target)) else {
        return ctx
            .reply(format!(
                "❌ Jumlahnya mana? Contoh: {}{} @user 1000",
                ctx.used_prefix, ctx.command
            ))
            .await;
    };
    let amount = amount.abs().saturating_mul(sign);
    // Cap ala plugin JS: koin maks 9 triliun, exp maks 9 miliar.
    let st = load_ctx(ctx);
    let _g = user_pack::LOCK.lock().await;
    let mut users = user_pack::load(ctx);
    let Some(u) = users.get_mut(&target) else {
        return ctx
            .reply(format!(
                "❌ User {target} belum terdaftar di bot (.daftar dulu)."
            ))
            .await;
    };
    let (label, now_val) = match field {
        "koin" => {
            u.koin = u.koin.saturating_add(amount).clamp(0, 9_000_000_000_000);
            ("🪙 Koin", u.koin)
        }
        "exp" => {
            u.exp = u.exp.saturating_add(amount).clamp(0, 9_000_000_000);
            if u.level() > u.rewarded_level {
                u.rewarded_level = u.level();
            }
            ("✨ Exp", u.exp)
        }
        "energi" => {
            let cap = if st.cap_energi > 0 { st.cap_energi } else { i64::MAX };
            u.energi = u.energi.saturating_add(amount).clamp(0, cap.max(0));
            ("⚡ Energi", u.energi)
        }
        _ => {
            // level: geser exp ke ambang level tujuan.
            let target_level = (u.level() + amount).max(1);
            u.exp = exp_for_level(target_level);
            u.rewarded_level = target_level;
            ("⭐ Level", target_level)
        }
    };
    let name = u.name.clone();
    user_pack::save(ctx, &users);
    ctx.reply(format!(
        "✅ {label} *{name}* ({target}) {} {} → sekarang *{}*",
        if sign > 0 { "ditambah" } else { "dikurang" },
        fmt_num(amount.abs()),
        fmt_num(now_val)
    ))
    .await
}

async fn addenergi_all(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx.reply("❌ Perintah ini hanya di grup.").await;
    }
    let Some(amount) = amount_arg(ctx, None) else {
        return ctx
            .reply(format!(
                "❌ Contoh: {}addenergiall 50",
                ctx.used_prefix
            ))
            .await;
    };
    let members = group_participant_numbers(ctx).await?;
    let st = load_ctx(ctx);
    let cap = if st.cap_energi > 0 { st.cap_energi } else { i64::MAX };
    let _g = user_pack::LOCK.lock().await;
    let mut users = user_pack::load(ctx);
    let mut hit = 0;
    for n in &members {
        if let Some(u) = users.get_mut(n).filter(|u| u.registered) {
            u.energi = u.energi.saturating_add(amount).clamp(0, cap.max(0));
            hit += 1;
        }
    }
    user_pack::save(ctx, &users);
    ctx.reply(format!(
        "⚡ +{} energi ke {hit} member terdaftar di grup ini (dari {} peserta).",
        fmt_num(amount),
        members.len()
    ))
    .await
}

async fn cap_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let (label, cur) = match ctx.command.as_str() {
        "capfree" => ("Cap Energi Free", st.cap_free),
        "capprem" => ("Cap Energi Premium", st.cap_prem),
        _ => ("Cap Energi", st.cap_energi),
    };
    match amount_arg(ctx, None) {
        Some(v) if v >= 0 => {
            match ctx.command.as_str() {
                "capfree" => st.cap_free = v,
                "capprem" => st.cap_prem = v,
                _ => st.cap_energi = v,
            }
            save_ctx(ctx, &st);
            ctx.reply(format!("⚙️ {label} diatur ke *{}*.", fmt_num(v)))
                .await
        }
        _ => {
            ctx.reply(format!(
                "⚙️ *{label}* saat ini: *{}*\nAtur: {}{} <angka>",
                fmt_num(cur),
                ctx.used_prefix,
                ctx.command
            ))
            .await
        }
    }
}

async fn limit_default(ctx: &Ctx, reset: bool) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    if reset {
        st.limit_default_energi = 100;
        st.limit_default_koin = 100;
        save_ctx(ctx, &st);
        return ctx
            .reply("⚙️ Limit default user baru direset: energi 100, koin 100.")
            .await;
    }
    // .setlimitdefault <energi> [koin]
    let nums: Vec<i64> = ctx.args.iter().filter_map(|a| parse_amount(a)).collect();
    if nums.is_empty() {
        return ctx
            .reply(format!(
                "⚙️ *LIMIT DEFAULT USER BARU*\n\nEnergi: {}\nKoin: {}\nAtur: {}setlimitdefault <energi> [koin]\n_Catatan: user_pack .daftar belum membaca setting ini._",
                st.limit_default_energi, st.limit_default_koin, ctx.used_prefix
            ))
            .await;
    }
    st.limit_default_energi = nums[0].max(0);
    if let Some(k) = nums.get(1) {
        st.limit_default_koin = (*k).max(0);
    }
    save_ctx(ctx, &st);
    ctx.reply(format!(
        "⚙️ Limit default diatur: energi {}, koin {}.\n_Catatan: user_pack .daftar belum membaca setting ini._",
        st.limit_default_energi, st.limit_default_koin
    ))
    .await
}

// ---------------------------------------------------------------------------
// Owner: owner/premium/partner/sewa/akses
// ---------------------------------------------------------------------------

async fn owner_list_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let dir = ctx.state.config.database_dir.clone();
    let mut list = sqlite::owner_numbers(&dir);
    match ctx.command.as_str() {
        "listowner" => {
            let mut text = "👑 *DAFTAR OWNER*\n\nConfig:".to_string();
            for n in &ctx.state.config.owner {
                text += &format!("\n• {n}");
            }
            text += "\ndatabase/owner.json:";
            if list.is_empty() {
                text += "\n• (kosong)";
            }
            for n in &list {
                text += &format!("\n• {n}");
            }
            ctx.reply(text).await
        }
        "addowner" => {
            let Some(target) = target_number(ctx) else {
                return ctx.reply("❌ Format: .addowner @user / <nomor>").await;
            };
            if !list.contains(&target) {
                list.push(target.clone());
                write_number_list(&dir, "owner.json", &list);
            }
            ctx.reply(format!(
                "👑 {target} sekarang owner (database/owner.json, berlaku langsung)."
            ))
            .await
        }
        _ => {
            let Some(target) = target_number(ctx) else {
                return ctx.reply("❌ Format: .delowner @user / <nomor>").await;
            };
            list.retain(|n| n != &target);
            write_number_list(&dir, "owner.json", &list);
            ctx.reply(format!(
                "👑 {target} dihapus dari owner.json (owner di config.toml tidak berubah)."
            ))
            .await
        }
    }
}

async fn partner_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    match ctx.command.as_str() {
        "listpartner" => {
            if st.partner.is_empty() {
                return ctx.reply("🤝 Belum ada partner.").await;
            }
            let mut text = "🤝 *DAFTAR PARTNER*\n".to_string();
            for (i, n) in st.partner.iter().enumerate() {
                text += &format!("\n{}. {n}", i + 1);
            }
            ctx.reply(text).await
        }
        "addpartner" => {
            let Some(target) = target_number(ctx) else {
                return ctx.reply("❌ Format: .addpartner @user / <nomor>").await;
            };
            if !st.partner.contains(&target) {
                st.partner.push(target.clone());
                save_ctx(ctx, &st);
            }
            ctx.reply(format!("🤝 {target} sekarang partner bot.")).await
        }
        _ => {
            let Some(target) = target_number(ctx) else {
                return ctx.reply("❌ Format: .delpartner @user / <nomor>").await;
            };
            st.partner.retain(|n| n != &target);
            save_ctx(ctx, &st);
            ctx.reply(format!("🤝 {target} dihapus dari partner.")).await
        }
    }
}

fn duration_arg(ctx: &Ctx) -> Option<u64> {
    ctx.args.iter().find_map(|a| {
        // Lewati argumen nomor/mention.
        let digits: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 10 {
            return None;
        }
        parse_duration(a)
    })
}

async fn prem_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let dir = ctx.state.config.database_dir.clone();
    let mut st = load_ctx(ctx);
    let now = now_secs();
    match ctx.command.as_str() {
        "listprem" => {
            let list = sqlite::premium_numbers(&dir);
            if list.is_empty() {
                return ctx.reply("💎 Belum ada user premium.").await;
            }
            let mut text = "💎 *DAFTAR PREMIUM*\n".to_string();
            for (i, n) in list.iter().enumerate() {
                let sisa = st
                    .premium
                    .get(n)
                    .map(|p| fmt_remaining(p.expiry, now))
                    .unwrap_or_else(|| "permanen".into());
                text += &format!("\n{}. {n} — {sisa}", i + 1);
            }
            ctx.reply(text).await
        }
        "cekprem" => {
            let target = target_number(ctx).unwrap_or_else(|| {
                if ctx.m.sender_number.is_empty() {
                    ctx.m.sender.user.to_string()
                } else {
                    ctx.m.sender_number.clone()
                }
            });
            let list = sqlite::premium_numbers(&dir);
            if list.contains(&target) {
                let sisa = st
                    .premium
                    .get(&target)
                    .map(|p| fmt_remaining(p.expiry, now))
                    .unwrap_or_else(|| "permanen".into());
                ctx.reply(format!("💎 {target} premium, sisa: {sisa}.")).await
            } else {
                ctx.reply(format!("👤 {target} bukan premium.")).await
            }
        }
        "addprem" => {
            let Some(target) = target_number(ctx) else {
                return ctx
                    .reply("❌ Format: .addprem @user <durasi> (30d, 7h, permanent)")
                    .await;
            };
            let dur = duration_arg(ctx).unwrap_or(30 * 86_400);
            let expiry = if dur == 0 { 0 } else { now + dur };
            st.premium.insert(
                target.clone(),
                PremEntry {
                    expiry,
                    added_at: now,
                    by: ctx.m.sender_number.clone(),
                },
            );
            save_ctx(ctx, &st);
            let mut list = sqlite::premium_numbers(&dir);
            if !list.contains(&target) {
                list.push(target.clone());
                write_number_list(&dir, "premium.json", &list);
            }
            ctx.reply(format!(
                "💎 {target} sekarang premium ({}) — berlaku langsung.",
                fmt_remaining(expiry, now)
            ))
            .await
        }
        _ => {
            let Some(target) = target_number(ctx) else {
                return ctx.reply("❌ Format: .delprem @user / <nomor>").await;
            };
            st.premium.remove(&target);
            save_ctx(ctx, &st);
            let mut list = sqlite::premium_numbers(&dir);
            list.retain(|n| n != &target);
            write_number_list(&dir, "premium.json", &list);
            ctx.reply(format!("💎 Premium {target} dicabut.")).await
        }
    }
}

async fn prem_all(ctx: &Ctx, add: bool) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx.reply("❌ Perintah ini hanya di grup.").await;
    }
    let members = group_participant_numbers(ctx).await?;
    let dir = ctx.state.config.database_dir.clone();
    let mut st = load_ctx(ctx);
    let now = now_secs();
    let mut list = sqlite::premium_numbers(&dir);
    if add {
        let dur = duration_arg(ctx).unwrap_or(30 * 86_400);
        let expiry = if dur == 0 { 0 } else { now + dur };
        for n in &members {
            st.premium.insert(
                n.clone(),
                PremEntry {
                    expiry,
                    added_at: now,
                    by: ctx.m.sender_number.clone(),
                },
            );
            if !list.contains(n) {
                list.push(n.clone());
            }
        }
        save_ctx(ctx, &st);
        write_number_list(&dir, "premium.json", &list);
        ctx.reply(format!(
            "💎 {} member grup dijadikan premium ({}).",
            members.len(),
            fmt_remaining(expiry, now)
        ))
        .await
    } else {
        for n in &members {
            st.premium.remove(n);
        }
        list.retain(|n| !members.contains(n));
        save_ctx(ctx, &st);
        write_number_list(&dir, "premium.json", &list);
        ctx.reply(format!(
            "💎 Premium {} member grup dicabut.",
            members.len()
        ))
        .await
    }
}

/// Kunci sewa dari argumen: link grup (kode invite), JID grup,
/// atau grup saat ini bila tanpa argumen.
async fn sewa_key(ctx: &Ctx) -> Option<(String, String)> {
    let text = ctx.text.trim();
    if let Some(pos) = text.find("chat.whatsapp.com/") {
        let code: String = text[pos + 18..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if let Ok(meta) = ctx.client().groups().get_invite_info(&code).await {
            return Some((
                meta.id.to_string(),
                meta.subject.clone().unwrap_or_default(),
            ));
        }
        return Some((format!("invite:{code}"), String::new()));
    }
    for a in &ctx.args {
        if a.ends_with("@g.us") {
            return Some((a.clone(), String::new()));
        }
    }
    if ctx.m.is_group {
        return Some((ctx.chat().to_string(), ctx.group_name.clone()));
    }
    None
}

async fn sewa_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let now = now_secs();
    match ctx.command.as_str() {
        "listsewa" | "sewalist" | "daftarsewa" => {
            if st.sewa.is_empty() {
                return ctx.reply("🏠 Belum ada grup sewa terdaftar.").await;
            }
            let mut text = "🏠 *DAFTAR SEWA GRUP*\n".to_string();
            for (i, (jid, e)) in st.sewa.iter().enumerate() {
                text += &format!(
                    "\n{}. {} ({})\n   Sisa: {}",
                    i + 1,
                    if e.name.is_empty() { jid.as_str() } else { &e.name },
                    jid,
                    fmt_remaining(e.expiry, now)
                );
            }
            ctx.reply(text).await
        }
        "addsewa" => {
            let Some((key, name)) = sewa_key(ctx).await else {
                return ctx
                    .reply("❌ Format: .addsewa <link grup/JID grup> <durasi> atau jalankan di grupnya.")
                    .await;
            };
            let dur = duration_arg(ctx).unwrap_or(30 * 86_400);
            let expiry = if dur == 0 { 0 } else { now + dur };
            st.sewa.insert(
                key.clone(),
                SewaEntry {
                    name,
                    expiry,
                    added_at: now,
                },
            );
            save_ctx(ctx, &st);
            ctx.reply(format!(
                "🏠 Sewa grup {key} terdaftar ({}) .",
                fmt_remaining(expiry, now)
            ))
            .await
        }
        "renewsewa" => {
            let Some((key, _)) = sewa_key(ctx).await else {
                return ctx.reply("❌ Format: .renewsewa <link/JID> <durasi>").await;
            };
            let dur = duration_arg(ctx).unwrap_or(30 * 86_400);
            match st.sewa.get_mut(&key) {
                Some(e) => {
                    e.expiry = if dur == 0 {
                        0
                    } else if e.expiry == 0 {
                        0
                    } else {
                        e.expiry.max(now) + dur
                    };
                    let sisa = fmt_remaining(e.expiry, now);
                    save_ctx(ctx, &st);
                    ctx.reply(format!("🏠 Sewa {key} diperpanjang, sisa: {sisa}."))
                        .await
                }
                None => {
                    ctx.reply("❌ Grup itu belum terdaftar sewa. Pakai .addsewa dulu.")
                        .await
                }
            }
        }
        _ => {
            let Some((key, _)) = sewa_key(ctx).await else {
                return ctx.reply("❌ Format: .delsewa <link/JID> atau di grupnya.").await;
            };
            if st.sewa.remove(&key).is_some() {
                save_ctx(ctx, &st);
                ctx.reply(format!("🏠 Sewa grup {key} dihapus.")).await
            } else {
                ctx.reply("❌ Grup itu tidak ada di daftar sewa.").await
            }
        }
    }
}

async fn akses_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let now = now_secs();
    match ctx.command.as_str() {
        "listakses" | "akses" if ctx.args.is_empty() => {
            if st.akses.is_empty() {
                return ctx
                    .reply(format!(
                        "🔑 Belum ada grant akses.\nTambah: {}addakses <cmd> <durasi> @user",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let mut text = "🔑 *GRANT AKSES*\n".to_string();
            for a in &st.akses {
                text += &format!(
                    "\n• .{} → {} ({})",
                    a.cmd,
                    a.number,
                    fmt_remaining(a.expiry, now)
                );
            }
            text += &format!("\n{NOTE_HOOK}");
            ctx.reply(text).await
        }
        "addakses" | "akses" => {
            let Some(cmd_name) = ctx.args.first().map(|s| s.trim_start_matches('.').to_lowercase())
            else {
                return ctx
                    .reply("❌ Format: .addakses <cmd> <durasi> @user")
                    .await;
            };
            let Some(target) = target_number(ctx) else {
                return ctx.reply("❌ Target usernya mana? .addakses <cmd> <durasi> @user").await;
            };
            let dur = duration_arg(ctx).unwrap_or(0);
            let expiry = if dur == 0 { 0 } else { now + dur };
            st.akses
                .retain(|a| !(a.cmd == cmd_name && a.number == target));
            st.akses.push(AksesEntry {
                cmd: cmd_name.clone(),
                number: target.clone(),
                expiry,
            });
            save_ctx(ctx, &st);
            ctx.reply(format!(
                "🔑 Akses .{cmd_name} diberikan ke {target} ({}).\n{NOTE_HOOK}",
                fmt_remaining(expiry, now)
            ))
            .await
        }
        _ => {
            let cmd_name = ctx
                .args
                .first()
                .map(|s| s.trim_start_matches('.').to_lowercase())
                .unwrap_or_default();
            let target = target_number(ctx).unwrap_or_default();
            let before = st.akses.len();
            st.akses
                .retain(|a| !(a.cmd == cmd_name && (target.is_empty() || a.number == target)));
            save_ctx(ctx, &st);
            ctx.reply(format!(
                "🔑 {} grant akses .{cmd_name} dicabut.",
                before - st.akses.len()
            ))
            .await
        }
    }
}

// ---------------------------------------------------------------------------
// Owner: mode/toggle khusus
// ---------------------------------------------------------------------------

async fn only_this_grup(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    match parse_on_off(&ctx.text) {
        Some(true) => {
            if !ctx.m.is_group {
                return ctx.reply("❌ Jalankan .onlythisgrup on di dalam grup tujuan.").await;
            }
            st.toggles.insert("onlythisgrup".into(), true);
            st.settings
                .insert("onlythisgrup_jid".into(), ctx.chat().to_string());
            save_ctx(ctx, &st);
            ctx.reply(format!(
                "🔒 Bot dikunci ke grup ini saja ({}).\n{NOTE_HOOK}",
                ctx.chat()
            ))
            .await
        }
        Some(false) => {
            st.toggles.insert("onlythisgrup".into(), false);
            st.settings.remove("onlythisgrup_jid");
            save_ctx(ctx, &st);
            ctx.reply("🔓 Kunci grup dilepas.").await
        }
        None => {
            let cur = st.toggles.get("onlythisgrup").copied().unwrap_or(false);
            let jid = st.settings.get("onlythisgrup_jid").cloned().unwrap_or_default();
            ctx.reply(format!(
                "🔒 Only This Grup: *{}* {}\nGunakan: {}onlythisgrup on/off (di grup tujuan)\n{NOTE_HOOK}",
                if cur { "ON" } else { "OFF" },
                if jid.is_empty() { String::new() } else { format!("({jid})") },
                ctx.used_prefix
            ))
            .await
        }
    }
}

async fn autobio(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim().to_string();
    if let Some(v) = parse_on_off(&text) {
        let mut st = load_ctx(ctx);
        st.toggles.insert("autobio".into(), v);
        save_ctx(ctx, &st);
        return ctx
            .reply(format!(
                "⚙️ *Auto Bio* sekarang *{}*.\n{NOTE_HOOK}",
                if v { "ON" } else { "OFF" }
            ))
            .await;
    }
    if text.is_empty() {
        let st = load_ctx(ctx);
        let cur = st.toggles.get("autobio").copied().unwrap_or(false);
        return ctx
            .reply(format!(
                "⚙️ *Auto Bio*: *{}*\n• {}autobio on/off\n• {}autobio <teks> — langsung ganti bio/status teks bot",
                if cur { "ON" } else { "OFF" },
                ctx.used_prefix,
                ctx.used_prefix
            ))
            .await;
    }
    match ctx.client().profile().set_status_text(&text).await {
        Ok(()) => {
            let mut st = load_ctx(ctx);
            st.settings.insert("bio_text".into(), text.clone());
            save_ctx(ctx, &st);
            ctx.reply(format!("✅ Bio bot diganti: {text}")).await
        }
        Err(e) => ctx.reply(format!("❌ Gagal ganti bio: {e}")).await,
    }
}

async fn botmode(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let mode = ctx.text.trim().to_lowercase();
    if mode.is_empty() {
        let cur = st
            .settings
            .get("botmode")
            .cloned()
            .unwrap_or_else(|| "all".into());
        return ctx
            .reply(format!(
                "⚙️ *BOT MODE*: {cur}\nMode: all, md, cpanel, store, pushkontak, public, self\nContoh: {}botmode store\n_Mode public/self langsung berlaku; mode lain tersimpan (hook menyusul)._",
                ctx.used_prefix
            ))
            .await;
    }
    if !matches!(
        mode.as_str(),
        "all" | "md" | "cpanel" | "store" | "pushkontak" | "public" | "self"
    ) {
        return ctx
            .reply("❌ Mode tidak dikenal. Pilihan: all, md, cpanel, store, pushkontak, public, self")
            .await;
    }
    st.settings.insert("botmode".into(), mode.clone());
    save_ctx(ctx, &st);
    match mode.as_str() {
        "public" => ctx.state.set_public(true),
        "self" => ctx.state.set_public(false),
        _ => {}
    }
    ctx.reply(format!(
        "⚙️ Bot mode diatur ke *{mode}*{}",
        match mode.as_str() {
            "public" | "self" => " (langsung berlaku).",
            _ => " (tersimpan; penegakan mode ini butuh hook handle.rs).",
        }
    ))
    .await
}

async fn similarity(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let arg = ctx.text.trim().to_lowercase();
    if let Some(v) = parse_on_off(&arg) {
        st.toggles.insert("similarity".into(), v);
        save_ctx(ctx, &st);
        return ctx
            .reply(format!(
                "⚙️ *Similarity* (saran typo command) *{}*, threshold {}.\n{NOTE_HOOK}",
                if v { "ON" } else { "OFF" },
                st.similarity_threshold
            ))
            .await;
    }
    if let Ok(f) = arg.parse::<f64>() {
        if (0.0..=1.0).contains(&f) {
            st.similarity_threshold = f;
            save_ctx(ctx, &st);
            return ctx
                .reply(format!("⚙️ Threshold similarity diatur ke {f}."))
                .await;
        }
    }
    let cur = st.toggles.get("similarity").copied().unwrap_or(false);
    ctx.reply(format!(
        "⚙️ *Similarity*: *{}*, threshold {}\n• {}similarity on/off\n• {}similarity 0.8 — atur threshold\n{NOTE_HOOK}",
        if cur { "ON" } else { "OFF" },
        st.similarity_threshold,
        ctx.used_prefix,
        ctx.used_prefix
    ))
    .await
}

// ---------------------------------------------------------------------------
// Owner: broadcast & chat
// ---------------------------------------------------------------------------

async fn broadcast(ctx: &Ctx, kind: &str) -> anyhow::Result<()> {
    let text = ctx.text.trim().to_string();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "❌ Teks broadcast-nya mana? Contoh: {}{} Halo semua!",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    let st = load_ctx(ctx);
    let (targets, delay_secs, label): (Vec<Jid>, u64, &str) = match kind {
        "gc" => {
            let groups = ctx.client().groups().list_participating().await?;
            (
                groups.iter().map(|g| g.id.clone()).collect(),
                1,
                "grup",
            )
        }
        "prem" => (
            sqlite::premium_numbers(&ctx.state.config.database_dir)
                .iter()
                .filter_map(|n| format!("{n}@s.whatsapp.net").parse::<Jid>().ok())
                .collect(),
            st.bcpc_delay_secs.max(1),
            "user premium",
        ),
        _ => (
            st.chats
                .iter()
                .filter(|(_, e)| !e.is_group)
                .filter_map(|(jid, _)| jid.parse::<Jid>().ok())
                .collect(),
            st.bcpc_delay_secs.max(1),
            "chat pribadi terdaftar",
        ),
    };
    if targets.is_empty() {
        return ctx
            .reply(format!(
                "⚠️ Tidak ada target {label}.{}",
                if kind == "pc" {
                    " Registry chat pribadi terisi dari chat yang pernah memakai perintah batch ini (bot tidak punya daftar kontak)."
                } else {
                    ""
                }
            ))
            .await;
    }
    BC_STOP.store(false, Ordering::Relaxed);
    ctx.reply(format!(
        "📢 Broadcast ke {} {label} dimulai (jeda {delay_secs} detik/pesan, .stopbcpc untuk berhenti)...",
        targets.len()
    ))
    .await?;
    let client = ctx.client().clone();
    let reply_chat = ctx.chat().clone();
    tokio::spawn(async move {
        let mut ok = 0usize;
        let mut fail = 0usize;
        for jid in &targets {
            if BC_STOP.load(Ordering::Relaxed) {
                break;
            }
            let msg = format!("📢 *BROADCAST DARI OWNER*\n\n{text}");
            match setup::send_text(&client, jid, &msg).await {
                Ok(()) => ok += 1,
                Err(_) => fail += 1,
            }
            tokio::time::sleep(Duration::from_secs(delay_secs)).await;
        }
        let stopped = BC_STOP.load(Ordering::Relaxed);
        let _ = setup::send_text(
            &client,
            &reply_chat,
            &format!(
                "✅ Broadcast {}selesai: terkirim {ok}, gagal {fail} dari {} target.",
                if stopped { "dihentikan, " } else { "" },
                targets.len()
            ),
        )
        .await;
    });
    Ok(())
}

async fn bcpc_jeda(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    match ctx.args.first().and_then(|a| a.parse::<u64>().ok()) {
        Some(v) if (1..=60).contains(&v) => {
            st.bcpc_delay_secs = v;
            save_ctx(ctx, &st);
            ctx.reply(format!("⏱️ Jeda broadcast private diatur ke {v} detik."))
                .await
        }
        _ => {
            ctx.reply(format!(
                "⏱️ Jeda bcpc saat ini: {} detik\nAtur: {}bcpcjeda <1-60>",
                st.bcpc_delay_secs, ctx.used_prefix
            ))
            .await
        }
    }
}

async fn block_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(jid) = target_jid(ctx) else {
        return ctx
            .reply(format!(
                "❌ Format: {}{} @user / <nomor>",
                ctx.used_prefix, ctx.command
            ))
            .await;
    };
    let result = if ctx.command == "block" {
        ctx.client().blocking().block(&jid).await
    } else {
        ctx.client().blocking().unblock(&jid).await
    };
    match result {
        Ok(()) => {
            ctx.reply(format!(
                "{} {jid} {}",
                if ctx.command == "block" { "🚫" } else { "✅" },
                if ctx.command == "block" {
                    "diblokir."
                } else {
                    "blokirnya dibuka."
                }
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal: {e}")).await,
    }
}

async fn checkban(ctx: &Ctx) -> anyhow::Result<()> {
    let target = target_number(ctx).unwrap_or_else(|| {
        if ctx.m.sender_number.is_empty() {
            ctx.m.sender.user.to_string()
        } else {
            ctx.m.sender_number.clone()
        }
    });
    let banned = ban::is_banned(&ctx.state.config.database_dir, &target, &target);
    ctx.reply(format!(
        "{} {target} {}",
        if banned { "🚫" } else { "✅" },
        if banned {
            "sedang ter-ban dari bot."
        } else {
            "tidak ter-ban."
        }
    ))
    .await
}

async fn chat_action(ctx: &Ctx) -> anyhow::Result<()> {
    let chat = ctx.chat().clone();
    let actions = ctx.client().chat_actions();
    let (result, done) = match ctx.command.as_str() {
        "arsip" => (actions.archive_chat(&chat, None).await, "Chat diarsipkan."),
        "unarsip" => (
            actions.unarchive_chat(&chat, None).await,
            "Arsip chat dibuka.",
        ),
        "baca" => (
            actions.mark_chat_as_read(&chat, true, None).await,
            "Chat ditandai sudah dibaca.",
        ),
        "mutechat" => (actions.mute_chat(&chat).await, "Chat di-mute."),
        "unmutechat" => (actions.unmute_chat(&chat).await, "Mute chat dibuka."),
        "pinchat" => (actions.pin_chat(&chat).await, "Chat di-pin."),
        _ => (actions.unpin_chat(&chat).await, "Pin chat dilepas."),
    };
    match result {
        Ok(()) => ctx.reply(format!("✅ {done}")).await,
        Err(e) => ctx.reply(format!("❌ Gagal: {e}")).await,
    }
}

async fn savekontak(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(number) = target_number(ctx) else {
        return ctx
            .reply("❌ Format: .savekontak @user <nama> / .savekontak <nomor> <nama>")
            .await;
    };
    let name: String = ctx
        .args
        .iter()
        .filter(|a| {
            let d: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
            d.len() < 10 && !a.starts_with('@')
        })
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let name = if name.trim().is_empty() {
        number.clone()
    } else {
        name.trim().to_string()
    };
    let jid: Jid = format!("{number}@s.whatsapp.net")
        .parse()
        .map_err(|_| anyhow::anyhow!("nomor tidak valid"))?;
    match ctx
        .client()
        .chat_actions()
        .save_contact(&jid, Some(name.clone()), Some(name.clone()), true)
        .await
    {
        Ok(()) => ctx.reply(format!("✅ Kontak {name} ({number}) disimpan.")).await,
        Err(e) => ctx.reply(format!("❌ Gagal simpan kontak: {e}")).await,
    }
}

async fn group_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "join" => {
            let text = ctx.text.trim();
            let code: String = if let Some(pos) = text.find("chat.whatsapp.com/") {
                text[pos + 18..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect()
            } else {
                text.chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect()
            };
            if code.len() < 10 {
                return ctx
                    .reply("❌ Format: .join https://chat.whatsapp.com/xxxx")
                    .await;
            }
            match ctx.client().groups().join_with_invite_code(&code).await {
                Ok(_) => ctx.reply("✅ Bot berhasil masuk grup.").await,
                Err(e) => ctx.reply(format!("❌ Gagal masuk grup: {e}")).await,
            }
        }
        "leave" | "hapusgrup" => {
            let jid: Jid = ctx
                .args
                .iter()
                .find(|a| a.ends_with("@g.us"))
                .and_then(|a| a.parse::<Jid>().ok())
                .unwrap_or_else(|| ctx.chat().clone());
            if !jid.to_string().ends_with("@g.us") {
                return ctx
                    .reply("❌ Jalankan di grup, atau .leave <jid grup>.")
                    .await;
            }
            match ctx.client().groups().leave(jid.clone()).await {
                Ok(()) => {
                    if jid == *ctx.chat() {
                        Ok(())
                    } else {
                        ctx.reply(format!("✅ Bot keluar dari grup {jid}.")).await
                    }
                }
                Err(e) => ctx.reply(format!("❌ Gagal keluar grup: {e}")).await,
            }
        }
        _ => {
            // buatgrup <nama> [@user ...]
            let name: String = ctx
                .args
                .iter()
                .filter(|a| !a.starts_with('@'))
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            if name.trim().is_empty() {
                return ctx.reply("❌ Format: .creategc <nama grup> [@user]").await;
            }
            let mut opts = GroupCreateOptions::new(name.trim().to_string());
            // Pembuat perintah otomatis ikut masuk grup.
            if !ctx.m.sender_number.is_empty() {
                if let Ok(j) = format!("{}@s.whatsapp.net", ctx.m.sender_number).parse::<Jid>() {
                    opts.participants.push(GroupParticipantOptions::new(j));
                }
            }
            for m in &ctx.m.mentioned_jid {
                if let Ok(j) = m.parse::<Jid>() {
                    if !opts.participants.iter().any(|p| p.jid == j) {
                        opts.participants.push(GroupParticipantOptions::new(j));
                    }
                }
            }
            match ctx.client().groups().create_group(opts).await {
                Ok(result) => {
                    let gid = result.metadata.id.clone();
                    let link = ctx
                        .client()
                        .groups()
                        .get_invite_link(gid.clone(), false)
                        .await
                        .map(|l| format!("\nLink: {l}"))
                        .unwrap_or_default();
                    ctx.reply(format!(
                        "✅ Grup *{}* dibuat.\nID: {}{}",
                        name.trim(),
                        gid,
                        link
                    ))
                    .await
                }
                Err(e) => ctx.reply(format!("❌ Gagal buat grup: {e}")).await,
            }
        }
    }
}

async fn channel_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.command == "buatsaluran" {
        let name = ctx.text.trim();
        if name.is_empty() {
            return ctx.reply("❌ Format: .buatsaluran <nama saluran>").await;
        }
        return match ctx.client().newsletter().create(name, None).await {
            Ok(meta) => {
                ctx.reply(format!(
                    "📢 Saluran *{}* dibuat.\nID: {}",
                    meta.name, meta.jid
                ))
                .await
            }
            Err(e) => ctx.reply(format!("❌ Gagal buat saluran: {e}")).await,
        };
    }
    // hapussaluran <jid saluran> confirm
    let jid: Option<Jid> = ctx
        .args
        .iter()
        .find(|a| a.ends_with("@newsletter"))
        .and_then(|a| a.parse::<Jid>().ok());
    let Some(jid) = jid else {
        return ctx
            .reply("❌ Format: .hapussaluran <id>@newsletter confirm")
            .await;
    };
    if !ctx.args.iter().any(|a| a.eq_ignore_ascii_case("confirm")) {
        return ctx
            .reply(format!(
                "⚠️ Hapus saluran {jid} itu permanen. Ulangi dengan kata confirm:\n.hapussaluran {jid} confirm"
            ))
            .await;
    }
    match ctx.client().newsletter().delete(&jid).await {
        Ok(()) => ctx.reply(format!("🗑️ Saluran {jid} dihapus.")).await,
        Err(e) => ctx.reply(format!("❌ Gagal hapus saluran: {e}")).await,
    }
}

async fn getpp(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(jid) = target_jid(ctx) else {
        return ctx.reply("❌ Format: .colongpp @user / <nomor>").await;
    };
    let target = if jid.to_string().ends_with("@g.us") {
        ProfilePictureTarget::Group(&jid)
    } else {
        ProfilePictureTarget::Contact(&jid)
    };
    let lookup = ctx
        .client()
        .pictures()
        .lookup(ProfilePictureRequest::new(target, ProfilePictureType::Full))
        .await;
    match lookup {
        Ok(ProfilePictureLookup::Found(pic)) => {
            match scrape::download_bytes(&pic.url, 8 * 1024 * 1024).await {
                Ok(bytes) => {
                    setup::send_image(
                        ctx.client(),
                        ctx.chat(),
                        bytes,
                        Some(&format!("🖼️ Foto profil {jid}")),
                    )
                    .await
                }
                Err(e) => ctx.reply(format!("❌ Gagal unduh foto profil: {e}")).await,
            }
        }
        Ok(_) => ctx.reply("⚠️ Foto profil tidak ada / tidak bisa dilihat.").await,
        Err(e) => ctx.reply(format!("❌ Gagal ambil foto profil: {e}")).await,
    }
}

async fn sprem(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(q) = &ctx.m.quoted else {
        return ctx.reply("❌ Reply stiker yang mau dikirim ulang.").await;
    };
    match setup::download_media(ctx.client(), &q.message).await {
        Ok(bytes) => {
            setup::send_as_sticker(ctx.client(), ctx.chat(), bytes, "Asuma", "Premium").await
        }
        Err(e) => ctx.reply(format!("❌ Gagal ambil stiker: {e}")).await,
    }
}

/// Status grup (swgc): kirim status dengan penerima JID grup.
/// Belum teruji live; API status whatsapp-rust menerima daftar
/// penerima, dan grup adalah penerima yang dipakai Baileys untuk
/// group status.
async fn swgc(ctx: &Ctx, all: bool) -> anyhow::Result<()> {
    let text = ctx.text.trim().to_string();
    let quoted_media = ctx.m.quoted.as_ref().map(|q| q.message.clone());
    if text.is_empty() && quoted_media.is_none() {
        return ctx
            .reply(format!(
                "❌ Format: {}{} <teks> atau reply media",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    let recipients: Vec<Jid> = if all {
        ctx.client()
            .groups()
            .list_participating()
            .await?
            .iter()
            .map(|g| g.id.clone())
            .collect()
    } else if ctx.m.is_group {
        vec![ctx.chat().clone()]
    } else {
        return ctx.reply("❌ .swgc dijalankan di grup, atau pakai .swgcall.").await;
    };
    if recipients.is_empty() {
        return ctx.reply("⚠️ Bot belum ikut grup mana pun.").await;
    }
    let status = ctx.client().status();
    let result = if let Some(msg) = quoted_media {
        match setup::download_media(ctx.client(), &msg).await {
            Ok(bytes) => {
                let upload = ctx
                    .client()
                    .upload(
                        bytes,
                        whatsapp_rust::wacore::download::MediaType::Image,
                        whatsapp_rust::upload::UploadOptions::default(),
                    )
                    .await;
                match upload {
                    Ok(up) => {
                        status
                            .send_image(
                                up,
                                Vec::new(),
                                if text.is_empty() { None } else { Some(&text) },
                                &recipients,
                                StatusSendOptions::default(),
                            )
                            .await
                            .map(|_| ())
                            .map_err(|e| anyhow::anyhow!("{e}"))
                    }
                    Err(e) => Err(anyhow::anyhow!("{e}")),
                }
            }
            Err(e) => Err(e),
        }
    } else {
        status
            .send_text(
                &text,
                0xFF1E6E4F,
                wa::message::extended_text_message::FontType::SYSTEM,
                &recipients,
                StatusSendOptions::default(),
            )
            .await
            .map(|_| ())
            .map_err(|e| anyhow::anyhow!("{e}"))
    };
    match result {
        Ok(()) => {
            ctx.reply(format!(
                "✅ Status grup terkirim ke {} grup.",
                recipients.len()
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal kirim status grup: {e}")).await,
    }
}

async fn upch(ctx: &Ctx) -> anyhow::Result<()> {
    // .upch <id>@newsletter <teks> / reply media
    let jid: Option<Jid> = ctx
        .args
        .iter()
        .find(|a| a.ends_with("@newsletter"))
        .and_then(|a| a.parse::<Jid>().ok());
    let Some(jid) = jid else {
        return ctx
            .reply("❌ Format: .upch <id>@newsletter <teks> (atau reply media)")
            .await;
    };
    let text: String = ctx
        .args
        .iter()
        .filter(|a| !a.ends_with("@newsletter"))
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(q) = &ctx.m.quoted {
        let mime = setup::media_mimetype(&q.message);
        match setup::download_media(ctx.client(), &q.message).await {
            Ok(bytes) => {
                let caption = if text.is_empty() { None } else { Some(text.as_str()) };
                if mime.starts_with("video/") {
                    setup::send_video(ctx.client(), &jid, bytes, caption, false).await?;
                } else if mime.starts_with("audio/") {
                    setup::send_audio(ctx.client(), &jid, bytes, false).await?;
                } else {
                    setup::send_image(ctx.client(), &jid, bytes, caption).await?;
                }
                return ctx.reply(format!("✅ Terkirim ke saluran {jid}.")).await;
            }
            Err(e) => return ctx.reply(format!("❌ Gagal ambil media: {e}")).await,
        }
    }
    if text.trim().is_empty() {
        return ctx.reply("❌ Teksnya mana? .upch <id>@newsletter <teks>").await;
    }
    setup::send_text(ctx.client(), &jid, &text).await?;
    ctx.reply(format!("✅ Terkirim ke saluran {jid}.")).await
}

// ---------------------------------------------------------------------------
// Owner: database & sistem
// ---------------------------------------------------------------------------

async fn zip_paths(paths: &[String], out_name: &str) -> anyhow::Result<Vec<u8>> {
    let tmp = std::env::temp_dir().join(out_name);
    let _ = std::fs::remove_file(&tmp);
    let mut cmd = tokio::process::Command::new("zip");
    cmd.args(["-r", "-q", tmp.to_string_lossy().as_ref()]);
    for p in paths {
        cmd.arg(p);
    }
    cmd.args(["-x", "target/*", "*/target/*", "session/*", "jadibot/*"]);
    let status = cmd.status().await?;
    if !status.success() {
        anyhow::bail!("zip gagal (exit {:?})", status.code());
    }
    let bytes = std::fs::read(&tmp)?;
    let _ = std::fs::remove_file(&tmp);
    if bytes.len() > 64 * 1024 * 1024 {
        anyhow::bail!("file backup terlalu besar ({:.1} MB)", bytes.len() as f64 / 1048576.0);
    }
    Ok(bytes)
}

async fn backup_zip(ctx: &Ctx, script: bool) -> anyhow::Result<()> {
    let date = chrono::Local::now().format("%Y-%m-%d-%H%M").to_string();
    let (paths, name, label) = if script {
        (
            vec![
                "src".to_string(),
                "Cargo.toml".to_string(),
                "Dockerfile".to_string(),
                "README.md".to_string(),
            ],
            format!("BackupSC_{date}.zip"),
            "script",
        )
    } else {
        (
            vec![ctx.state.config.database_dir.clone()],
            format!("BackupDB_{date}.zip"),
            "database",
        )
    };
    let paths: Vec<String> = paths
        .into_iter()
        .filter(|p| Path::new(p).exists())
        .collect();
    if paths.is_empty() {
        return ctx.reply("⚠️ Tidak ada file yang bisa di-backup.").await;
    }
    ctx.reply(format!("📦 Membuat backup {label}...")).await?;
    match zip_paths(&paths, &name).await {
        Ok(bytes) => {
            setup::send_document(
                ctx.client(),
                ctx.chat(),
                bytes,
                &name,
                "application/zip",
                Some(&format!("📦 Backup {label}")),
            )
            .await?;
            ctx.reply("✅ Backup selesai.").await
        }
        Err(e) => ctx.reply(format!("❌ Backup gagal: {e}")).await,
    }
}

async fn autobackup(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    match parse_on_off(&ctx.text) {
        Some(true) => {
            st.toggles.insert("autobackup".into(), true);
            save_ctx(ctx, &st);
            let gen = AUTOBACKUP_GEN.fetch_add(1, Ordering::Relaxed) + 1;
            let client = ctx.client().clone();
            let chat = ctx.chat().clone();
            let db_dir = ctx.state.config.database_dir.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
                    if AUTOBACKUP_GEN.load(Ordering::Relaxed) != gen {
                        break;
                    }
                    let st = super::conv_owner_state::load(&db_dir);
                    if !st.toggles.get("autobackup").copied().unwrap_or(false) {
                        break;
                    }
                    let name = format!(
                        "AutoBackupDB_{}.zip",
                        chrono::Local::now().format("%Y-%m-%d")
                    );
                    if let Ok(bytes) = zip_paths(&[db_dir.clone()], &name).await {
                        let _ = setup::send_document(
                            &client,
                            &chat,
                            bytes,
                            &name,
                            "application/zip",
                            Some("📦 Auto backup database harian"),
                        )
                        .await;
                    }
                }
            });
            ctx.reply(
                "📦 *Auto Backup* ON: database dikirim ke chat ini tiap 24 jam (selama bot tidak restart; setelah restart ketik .autobackup on lagi).",
            )
            .await
        }
        Some(false) => {
            st.toggles.insert("autobackup".into(), false);
            save_ctx(ctx, &st);
            AUTOBACKUP_GEN.fetch_add(1, Ordering::Relaxed);
            ctx.reply("📦 *Auto Backup* OFF.").await
        }
        None => {
            let cur = st.toggles.get("autobackup").copied().unwrap_or(false);
            ctx.reply(format!(
                "📦 *Auto Backup*: *{}*\nGunakan: {}autobackup on/off",
                if cur { "ON" } else { "OFF" },
                ctx.used_prefix
            ))
            .await
        }
    }
}

async fn reset_db(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.args.iter().any(|a| a.eq_ignore_ascii_case("confirm")) {
        return ctx
            .reply(format!(
                "⚠️ *{}* menghapus data user (users.json), premium, partner, sewa, dan setting batch ini. Owner.json TIDAK dihapus (biar tidak terkunci). Backup dulu dengan .backupdb.\n\nYakin? Ulangi: {}{} confirm",
                ctx.command.to_uppercase(),
                ctx.used_prefix,
                ctx.command
            ))
            .await;
    }
    let dir = ctx.state.config.database_dir.clone();
    {
        let _g = user_pack::LOCK.lock().await;
        user_pack::save(ctx, &std::collections::HashMap::new());
    }
    write_number_list(&dir, "premium.json", &[]);
    save_ctx(ctx, &ConvState::default());
    ctx.reply("🗑️ Database direset: user, premium, partner, sewa, dan setting batch ini bersih. Owner tetap.")
        .await
}

async fn clear_sessions(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.args.iter().any(|a| a.eq_ignore_ascii_case("confirm")) {
        return ctx
            .reply(
                "⚠️ *CLEARSESSIONS* menghapus file sesi WhatsApp. Bot akan LOGOUT dan harus pairing ulang setelah restart.\n\nYakin? Ulangi: .clearsessions confirm",
            )
            .await;
    }
    let dir = PathBuf::from(&ctx.state.config.session_dir);
    let mut removed = 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            let ok = if p.is_dir() {
                std::fs::remove_dir_all(&p).is_ok()
            } else {
                std::fs::remove_file(&p).is_ok()
            };
            if ok {
                removed += 1;
            }
        }
    }
    ctx.reply(format!(
        "🗑️ {removed} file sesi dihapus dari {}. Restart bot lalu pairing ulang.",
        dir.display()
    ))
    .await
}

async fn cekerror(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    ctx.reply(format!(
        "🐞 *CEK ERROR*\n\nError tercatat (batch ini): {}\nTerakhir: {}\nUptime: {} detik\nMode: {}",
        st.error_count,
        if st.last_error.is_empty() {
            "-".to_string()
        } else {
            st.last_error.clone()
        },
        ctx.state.uptime_secs(),
        if ctx.state.is_public() { "public" } else { "self" }
    ))
    .await
}

async fn sampah(ctx: &Ctx) -> anyhow::Result<()> {
    let mut removed = 0u64;
    let mut bytes = 0u64;
    for dir in ["temp", "tmp"] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() {
                    bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&p).is_ok() {
                        removed += 1;
                    }
                }
            }
        }
    }
    // File backup zip sisa di temp sistem.
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if (name.starts_with("Backup") || name.starts_with("AutoBackup"))
                && name.ends_with(".zip")
                && std::fs::remove_file(e.path()).is_ok()
            {
                removed += 1;
            }
        }
    }
    ctx.reply(format!(
        "🧹 Sampah dibersihkan: {removed} file ({:.1} KB).",
        bytes as f64 / 1024.0
    ))
    .await
}

/// .eval/.exec = shell owner (sama seperti `$`, timeout + cap
/// output). Eval JavaScript versi JS tidak ada di Rust.
async fn eval_exec(ctx: &Ctx) -> anyhow::Result<()> {
    let mut cmd_text = ctx.text.trim().to_string();
    if cmd_text.is_empty() {
        if let Some(q) = &ctx.m.quoted {
            cmd_text = q.text.trim().to_string();
        }
    }
    if cmd_text.is_empty() {
        return ctx
            .reply(format!(
                "💻 *EVAL/EXEC (shell owner)*\n\nContoh: {}eval ls -la\natau reply pesan berisi perintah lalu {}exec\n_Catatan: eval JavaScript tidak tersedia di versi Rust; ini shell seperti $._",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    }
    let fut = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd_text)
        .output();
    match tokio::time::timeout(Duration::from_secs(30), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            let body = if !stdout.trim().is_empty() {
                format!("📤 stdout:\n{}", truncate(&stdout, 4000))
            } else if !stderr.trim().is_empty() {
                format!("⚠️ stderr:\n{}", truncate(&stderr, 4000))
            } else {
                "✅ Command executed (no output)".to_string()
            };
            ctx.reply(body).await
        }
        Ok(Err(e)) => ctx.reply(format!("❌ Error: {e}")).await,
        Err(_) => ctx.reply("⏱️ Command timeout (30 detik).").await,
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}... (truncated)", s.chars().take(max).collect::<String>())
    } else {
        s.to_string()
    }
}

async fn list_jadibot(ctx: &Ctx) -> anyhow::Result<()> {
    let list: Vec<String> = ctx.state.clones.lock().unwrap().keys().cloned().collect();
    if list.is_empty() {
        return ctx.reply("🤖 Tidak ada jadibot aktif.").await;
    }
    let mut text = format!("🤖 *JADIBOT AKTIF* ({})\n", list.len());
    for n in &list {
        text += &format!("\n• {n}");
    }
    ctx.reply(text).await
}

async fn stop_all_jadibot(ctx: &Ctx) -> anyhow::Result<()> {
    let handles: Vec<_> = {
        let mut map = ctx.state.clones.lock().unwrap();
        map.drain().collect()
    };
    let n = handles.len();
    for (_, h) in handles {
        h.abort();
    }
    ctx.reply(format!("🛑 {n} jadibot dihentikan.")).await
}

async fn stop_delete_jadibot(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(number) = target_number(ctx) else {
        return ctx
            .reply("❌ Format: .stopdandeletejadibot <nomor> confirm")
            .await;
    };
    if !ctx.args.iter().any(|a| a.eq_ignore_ascii_case("confirm")) {
        return ctx
            .reply(format!(
                "⚠️ Ini menghentikan jadibot {number} DAN menghapus file sesinya permanen.\nUlangi: .stopdandeletejadibot {number} confirm"
            ))
            .await;
    }
    let handle = ctx.state.clones.lock().unwrap().remove(&number);
    if let Some(h) = handle {
        h.abort();
    }
    let mut removed = 0;
    for dir in [ctx.state.config.session_dir.clone(), "jadibot".to_string()] {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().contains(&number) {
                    let p = e.path();
                    let ok = if p.is_dir() {
                        std::fs::remove_dir_all(&p).is_ok()
                    } else {
                        std::fs::remove_file(&p).is_ok()
                    };
                    if ok {
                        removed += 1;
                    }
                }
            }
        }
    }
    ctx.reply(format!(
        "🗑️ Jadibot {number} dihentikan, {removed} file sesi dihapus."
    ))
    .await
}

// ---------------------------------------------------------------------------
// Owner: plugin & schedule
// ---------------------------------------------------------------------------

async fn template_plugin(ctx: &Ctx) -> anyhow::Result<()> {
    let name = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "contoh".into());
    let tpl = format!(
        "//! Plugin {name} (template batch konversi).\n\nuse crate::lib::handle::Ctx;\n\npub const COMMANDS: &[&str] = &[\"{name}\"];\n\npub const MENU: &[(&str, &str, &str)] = &[\n    (\".{name}\", \".{name}\", \"Deskripsi {name}\"),\n];\n\npub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {{\n    if !COMMANDS.contains(&ctx.command.as_str()) {{\n        return Ok(false);\n    }}\n    ctx.reply(\"Halo dari plugin {name}!\").await?;\n    Ok(true)\n}}\n"
    );
    setup::send_document(
        ctx.client(),
        ctx.chat(),
        tpl.into_bytes(),
        &format!("{name}.rs"),
        "text/plain",
        Some("🧩 Template plugin Rust"),
    )
    .await
}

async fn disable_plugin(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let Some(name) = ctx.args.first().map(|s| s.trim_start_matches('.').to_lowercase()) else {
        let list = if st.disabled_plugins.is_empty() {
            "(tidak ada)".to_string()
        } else {
            st.disabled_plugins.join(", ")
        };
        return ctx
            .reply(format!(
                "🧩 Plugin nonaktif: {list}\n• {}disableplugin <cmd>\n• {}enableplugin <cmd>\n{NOTE_HOOK}",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    if ctx.command == "disableplugin" {
        if !st.disabled_plugins.contains(&name) {
            st.disabled_plugins.push(name.clone());
        }
        save_ctx(ctx, &st);
        ctx.reply(format!("🧩 Plugin .{name} dinonaktifkan.\n{NOTE_HOOK}"))
            .await
    } else {
        st.disabled_plugins.retain(|n| n != &name);
        save_ctx(ctx, &st);
        ctx.reply(format!("🧩 Plugin .{name} diaktifkan lagi.")).await
    }
}

fn arm_schedule(ctx: &Ctx, entry: &ScheduleEntry) {
    let gen = SCHED_GEN.load(Ordering::Relaxed);
    let client = ctx.client().clone();
    let db_dir = ctx.state.config.database_dir.clone();
    let entry = entry.clone();
    tokio::spawn(async move {
        let now = now_secs();
        if entry.at > now {
            tokio::time::sleep(Duration::from_secs(entry.at - now)).await;
        }
        if SCHED_GEN.load(Ordering::Relaxed) != gen {
            return;
        }
        if let Ok(jid) = entry.chat.parse::<Jid>() {
            let _ = setup::send_text(
                &client,
                &jid,
                &format!("⏰ *PESAN TERJADWAL*\n\n{}", entry.text),
            )
            .await;
        }
        let mut st = super::conv_owner_state::load(&db_dir);
        for s in st.schedules.iter_mut() {
            if s.id == entry.id {
                s.done = true;
            }
        }
        super::conv_owner_state::save(&db_dir, &st);
    });
}

async fn schedule_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
    match sub.as_str() {
        "add" => {
            // .schedule add <menit|HH:MM> <teks>
            let Some(when) = ctx.args.get(1) else {
                return ctx
                    .reply("❌ Format: .schedule add <menit|HH:MM> <teks>")
                    .await;
            };
            let text: String = ctx.args.iter().skip(2).cloned().collect::<Vec<_>>().join(" ");
            if text.trim().is_empty() {
                return ctx.reply("❌ Teks schedule-nya mana?").await;
            }
            let now = now_secs();
            let at = if let Some((h, m)) = when.split_once(':') {
                let (Ok(h), Ok(m)) = (h.parse::<u64>(), m.parse::<u64>()) else {
                    return ctx.reply("❌ Format jam HH:MM, contoh 06:30").await;
                };
                // Hari ini jam tersebut (WIB = UTC+7), besok bila lewat.
                let day_start = now - (now % 86_400);
                let mut t = day_start + h * 3600 + m * 60 - 7 * 3600;
                if t <= now {
                    t += 86_400;
                }
                t
            } else if let Ok(minutes) = when.parse::<u64>() {
                now + minutes * 60
            } else {
                return ctx
                    .reply("❌ Waktu: angka menit atau HH:MM. Contoh: .schedule add 30 Halo")
                    .await;
            };
            let entry = ScheduleEntry {
                id: st.next_schedule_id,
                chat: ctx.chat().to_string(),
                text: text.trim().to_string(),
                at,
                done: false,
            };
            st.next_schedule_id += 1;
            st.schedules.push(entry.clone());
            save_ctx(ctx, &st);
            arm_schedule(ctx, &entry);
            ctx.reply(format!(
                "⏰ Schedule #{} dibuat, kirim dalam {} (ke chat ini).\n_Catatan: setelah bot restart, .startschedule untuk mengaktifkan lagi yang belum terkirim._",
                entry.id,
                fmt_remaining(at, now)
            ))
            .await
        }
        "list" | "" => cek_schedule(ctx).await,
        "del" | "delete" | "hapus" => {
            let Some(id) = ctx.args.get(1).and_then(|a| a.parse::<u64>().ok()) else {
                return ctx.reply("❌ Format: .schedule del <id>").await;
            };
            let before = st.schedules.len();
            st.schedules.retain(|s| s.id != id);
            save_ctx(ctx, &st);
            ctx.reply(format!(
                "🗑️ {} schedule dihapus.",
                before - st.schedules.len()
            ))
            .await
        }
        "status" => cek_schedule(ctx).await,
        _ => {
            ctx.reply(format!(
                "⏰ *SCHEDULE*\n\n• {0}schedule add <menit|HH:MM> <teks>\n• {0}schedule list\n• {0}schedule del <id>\n• {0}cekschedule / {0}startschedule / {0}stopschedule",
                ctx.used_prefix
            ))
            .await
        }
    }
}

async fn cek_schedule(ctx: &Ctx) -> anyhow::Result<()> {
    let st = load_ctx(ctx);
    let now = now_secs();
    let pending: Vec<&ScheduleEntry> = st.schedules.iter().filter(|s| !s.done).collect();
    if pending.is_empty() {
        return ctx
            .reply(format!(
                "⏰ Tidak ada schedule pending.\nBuat: {}schedule add <menit> <teks>",
                ctx.used_prefix
            ))
            .await;
    }
    let mut text = "⏰ *SCHEDULE PENDING*\n".to_string();
    for s in pending {
        text += &format!(
            "\n#{} → {} ({} lagi)\n   {}",
            s.id,
            s.chat,
            fmt_remaining(s.at, now),
            truncate(&s.text, 80)
        );
    }
    ctx.reply(text).await
}

async fn start_schedule(ctx: &Ctx) -> anyhow::Result<()> {
    SCHED_GEN.fetch_add(1, Ordering::Relaxed);
    let st = load_ctx(ctx);
    let now = now_secs();
    let mut armed = 0;
    for s in st.schedules.iter().filter(|s| !s.done && s.at > now) {
        arm_schedule(ctx, s);
        armed += 1;
    }
    ctx.reply(format!(
        "▶️ {armed} schedule diaktifkan lagi."
    ))
    .await
}

// ---------------------------------------------------------------------------
// Owner: teks, nama, asset, tampilan
// ---------------------------------------------------------------------------

async fn custom_payment(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let text = ctx.text.trim().to_string();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "💳 *CUSTOM PAYMENT*\n\nTeks saat ini:\n{}\n\nAtur: {}custompayment <teks>\nPlaceholder: {{bot}} {{owner}}",
                payment_text(ctx, &st),
                ctx.used_prefix
            ))
            .await;
    }
    if text.eq_ignore_ascii_case("reset") {
        st.payment_text.clear();
        save_ctx(ctx, &st);
        return ctx.reply("💳 Teks payment direset ke default.").await;
    }
    st.payment_text = text;
    save_ctx(ctx, &st);
    ctx.reply(format!(
        "💳 Teks payment diatur. Pratinjau:\n\n{}",
        payment_text(ctx, &st)
    ))
    .await
}

async fn set_rules(ctx: &Ctx, reset: bool) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    if reset {
        st.rules_text.clear();
        save_ctx(ctx, &st);
        return ctx.reply("📜 Rules direset ke default.").await;
    }
    let text = ctx.text.trim().to_string();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "❌ Format: {}setrules <teks rules>",
                ctx.used_prefix
            ))
            .await;
    }
    st.rules_text = text;
    save_ctx(ctx, &st);
    ctx.reply("📜 Rules bot diatur. Cek dengan .rules").await
}

async fn prefix_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let arg = ctx.text.trim();
    if arg.is_empty() {
        return ctx
            .reply(format!(
                "⚙️ *PREFIX BOT*\n\nAktif: {}\nGanti: {}prefix <prefix baru> (tersimpan ke config.toml, restart agar berlaku; sama seperti .setpref)",
                ctx.state.config.prefa.join(" "),
                ctx.used_prefix
            ))
            .await;
    }
    let new_prefix = arg.split(' ').next().unwrap_or(".").to_string();
    if new_prefix.chars().count() > 3 {
        return ctx.reply("❌ Prefix maks 3 karakter.").await;
    }
    let result = (|| -> anyhow::Result<()> {
        let content = std::fs::read_to_string("config.toml").unwrap_or_default();
        let line = format!("prefa = [\"{new_prefix}\"]");
        let new_content = if content.lines().any(|l| l.trim_start().starts_with("prefa")) {
            content
                .lines()
                .map(|l| {
                    if l.trim_start().starts_with("prefa") {
                        line.as_str()
                    } else {
                        l
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            format!("{line}\n{content}")
        };
        std::fs::write("config.toml", new_content)?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            let mut st = load_ctx(ctx);
            st.settings.insert("prefix_note".into(), new_prefix.clone());
            save_ctx(ctx, &st);
            ctx.reply(format!(
                "✅ Prefix diubah ke {new_prefix} di config.toml. Restart bot agar berlaku."
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal mengubah prefix: {e}")).await,
    }
}

async fn set_display_name(ctx: &Ctx, which: &str) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let name = ctx.text.trim().to_string();
    let (label, cur) = match which {
        "dev" => ("Nama Developer", st.dev_name.clone()),
        "owner" => ("Nama Owner", st.owner_name.clone()),
        _ => ("Nama Bot", bot_display_name(ctx, &st)),
    };
    if name.is_empty() {
        return ctx
            .reply(format!(
                "🏷️ *{label}* saat ini: {cur}\nGanti: {}{} <nama baru>\n_Catatan: override tampilan di conv_owner.json; config.toml tidak diubah._",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    match which {
        "dev" => st.dev_name = name.clone(),
        "owner" => st.owner_name = name.clone(),
        _ => st.bot_name = name.clone(),
    }
    save_ctx(ctx, &st);
    ctx.reply(format!(
        "🏷️ {label} diganti jadi *{name}* (tampilan; config.toml tidak diubah)."
    ))
    .await
}

fn asset_file_for(cmd: &str) -> &'static str {
    match cmd {
        "ganti-okkotsu.jpg" | "gantiokkotsu" | "setokkotsu" => "okkotsu.jpg",
        "ganti-okkotsu2.jpg" | "gantiokkotsu2" | "setokkotsu2" => "okkotsu2.jpg",
        "ganti-okkotsu3.jpg" | "gantiokkotsu3" | "setokkotsu3" => "okkotsu3.jpg",
        "ganti-okkotsu-v8.jpg" | "gantiokkotsuv8" | "setokkotsuv8" => "okkotsu-v8.jpg",
        "ganti-okkotsu-welcome.jpg" | "gantiwelcome" | "setokkotsuwelcome" => {
            "okkotsu-welcome.jpg"
        }
        "ganti-okkotsu-goodbye.jpg" | "gantigoodbye" | "setokkotsugoodbye" => {
            "okkotsu-goodbye.jpg"
        }
        "ganti-okkotsu-demote.jpg" | "gantiokkotsudemote" | "setokkotsudemote" => {
            "okkotsu-demote.jpg"
        }
        "ganti-okkotsu-promote.jpg" | "gantiokkotsupromote" | "setokkotsupromote" => {
            "okkotsu-promote.jpg"
        }
        "ganti-okkotsu-games.jpg" | "gantigames" | "setokkotsugames" => "okkotsu-games.jpg",
        "ganti-okkotsu-levelup.jpg" | "gantiokkotsulevelup" | "setokkotsulevelup" => {
            "okkotsu-levelup.jpg"
        }
        "ganti-okkotsu-rpg.jpg" | "gantirpg" | "setokkotsurpg" => "okkotsu-rpg.jpg",
        "ganti-okkotsu-rules.jpg" | "gantirules" | "setokkotsurules" => "okkotsu-rules.jpg",
        "ganti-okkotsu-store.jpg" | "gantistore" | "setokkotsustore" => "okkotsu-store.jpg",
        "ganti-okkotsu-winner.jpg" | "gantiokkotsuwinner" | "setokkotsuwinner" => {
            "okkotsu-winner.jpg"
        }
        "ganti-pp-kosong.jpg" | "gantippkosong" | "setppkosong" => "pp-kosong.jpg",
        "ganti-okkotsu.mp3" | "gantiokkotsuaudio" | "setokkotsuaudio" => "okkotsu.mp3",
        "ganti-okkotsu.mp4" | "gantiokkotsuvideo" | "setokkotsuvideo" => "okkotsu.mp4",
        _ => "okkotsu.jpg",
    }
}

const ASSET_FILES: &[&str] = &[
    "okkotsu.jpg", "okkotsu2.jpg", "okkotsu3.jpg", "okkotsu-v8.jpg",
    "okkotsu-welcome.jpg", "okkotsu-goodbye.jpg", "okkotsu-demote.jpg",
    "okkotsu-promote.jpg", "okkotsu-games.jpg", "okkotsu-levelup.jpg",
    "okkotsu-rpg.jpg", "okkotsu-rules.jpg", "okkotsu-store.jpg",
    "okkotsu-winner.jpg", "pp-kosong.jpg", "okkotsu.mp3", "okkotsu.mp4",
];

async fn ganti_asset_list(ctx: &Ctx) -> anyhow::Result<()> {
    let dir = PathBuf::from(&ctx.state.config.database_dir).join("assets");
    let mut text = "🖼️ *GANTI ASSET*\n\nReply gambar/media lalu perintahnya, contoh .gantiokkotsu\nAsset tersimpan di database/assets/:\n".to_string();
    for f in ASSET_FILES {
        let exists = dir.join(f).exists();
        text += &format!("\n{} {f}", if exists { "✅" } else { "▫️" });
    }
    text += "\n\nPerintah: .gantiokkotsu .gantiwelcome .gantigoodbye .gantigames .gantirpg .gantirules .gantistore .okkotsu-large dll.";
    ctx.reply(text).await
}

async fn ganti_asset(ctx: &Ctx, files: &[&str]) -> anyhow::Result<()> {
    let Some(q) = &ctx.m.quoted else {
        return ctx
            .reply(format!(
                "❌ Reply gambar/media yang mau dijadikan asset {}, lalu ketik {}{}",
                files.join(", "),
                ctx.used_prefix,
                ctx.command
            ))
            .await;
    };
    let bytes = match setup::download_media(ctx.client(), &q.message).await {
        Ok(b) => b,
        Err(e) => return ctx.reply(format!("❌ Gagal ambil media: {e}")).await,
    };
    let dir = PathBuf::from(&ctx.state.config.database_dir).join("assets");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return ctx.reply(format!("❌ Gagal buat folder asset: {e}")).await;
    }
    for f in files {
        if let Err(e) = std::fs::write(dir.join(f), &bytes) {
            return ctx.reply(format!("❌ Gagal simpan {f}: {e}")).await;
        }
    }
    ctx.reply(format!(
        "✅ Asset {} diganti ({} KB) di database/assets/.",
        files.join(", "),
        bytes.len() / 1024
    ))
    .await
}

/// .ganticode/.gantiscraper versi JS menimpa file kode. Di Rust
/// tidak ada hot-reload; file yang di-reply disimpan sebagai
/// cadangan di database/assets/ dan TIDAK diterapkan.
async fn ganti_code(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(q) = &ctx.m.quoted else {
        return ctx
            .reply(format!(
                "❌ Reply file kode lalu {}{} <nama>\n_Catatan: di versi Rust kode tidak bisa diganti saat jalan; file hanya disimpan sebagai cadangan._",
                ctx.used_prefix, ctx.command
            ))
            .await;
    };
    let bytes = match setup::download_media(ctx.client(), &q.message).await {
        Ok(b) => b,
        Err(e) => return ctx.reply(format!("❌ Gagal ambil file: {e}")).await,
    };
    let name: String = ctx
        .args
        .first()
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                .collect()
        })
        .filter(|s: &String| !s.is_empty())
        .unwrap_or_else(|| "code-backup.txt".into());
    let dir = PathBuf::from(&ctx.state.config.database_dir).join("assets");
    let _ = std::fs::create_dir_all(&dir);
    match std::fs::write(dir.join(&name), &bytes) {
        Ok(()) => {
            ctx.reply(format!(
                "💾 File disimpan sebagai database/assets/{name} ({} KB).\n_Tidak diterapkan: bot Rust tidak hot-reload kode; ubah source lalu deploy ulang._",
                bytes.len() / 1024
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal simpan file: {e}")).await,
    }
}

async fn display_setting(ctx: &Ctx) -> anyhow::Result<()> {
    let mut st = load_ctx(ctx);
    let key = match ctx.command.as_str() {
        "setownertype" | "ownertype" | "ownervariant" | "ownerstyle" => "setownertype",
        other => other,
    };
    let label = match key {
        "setmenu" => "Tipe Menu",
        "setreply" => "Tipe Reply",
        "setwelcometype" => "Tipe Welcome",
        "setgoodbyetype" => "Tipe Goodbye",
        "setownertype" => "Tipe Tampilan Owner",
        "setaudioallmenu" => "Audio Menu",
        _ => "Setting Tampilan",
    };
    let arg = ctx.text.trim().to_string();
    if arg.is_empty() {
        let cur = st.settings.get(key).cloned().unwrap_or_else(|| "-".into());
        return ctx
            .reply(format!(
                "🎨 *{label}* saat ini: {cur}\nAtur: {}{} <nilai, mis. v1-v11>\n{NOTE_HOOK}",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    st.settings.insert(key.to_string(), arg.clone());
    save_ctx(ctx, &st);
    ctx.reply(format!(
        "🎨 {label} diatur ke *{arg}*.\n{NOTE_HOOK}"
    ))
    .await
}

