//! Batch B konversi 788 plugin JS: kategori group (96 file JS di
//! convert788/B_group.txt) -> Rust.
//!
//! Semua pengaturan persisten di `database/conv_group.json`
//! (lihat conv_group_state.rs). Toggle anti*/auto*/notif* hanya
//! menyimpan status di sini; penegakannya di jalur pesan masuk
//! dilakukan koordinator dengan memanggil hook publik modul ini:
//!
//! - `note_message(ctx)` — statistik chat (.topchat/.tam) +
//!   cap waktu slowmode/antispam. Panggil untuk tiap pesan grup
//!   SETELAH `enforce_message` (cap waktu pesan ini jangan
//!   menimpa cap pesan sebelumnya sebelum jeda dihitung).
//! - `enforce_message(ctx) -> bool` — anti* (hapus/kick/warn),
//!   mute member, mutegc, slowmode, banchat, mode public/self
//!   per grup, autoreply trigger. Return true = pesan sudah
//!   ditindak, jangan dispatch sebagai command.
//! - `is_banned_chat(db_dir, chat)` / `public_override(db_dir, chat)`
//!   / `bot_mode(db_dir, chat)` / `game_enabled` / `rpg_enabled`
//!   — cek cepat untuk gate dispatch.
//! - `sticker_command(db_dir, &msg)` — hash sticker masuk ->
//!   command shortcut (.addcmdsticker).
//! - `welcome_cfg` — teks custom welcome/goodbye untuk event
//!   grup (guard.rs) dengan placeholder {user}/{group}/dst.
//! - `jadwal_due(db_dir, "HH:MM")` — grup yang jadwal buka/tutupnya
//!   jatuh tempo menit ini (koordinator menjalankan set_announce).
//! - `reminders_due(db_dir, "HH:MM")` — pengingat makan/tidur.
//!
//! Catatan alias bentrok (JS-nya sendiri bentrok):
//! - `am` -> antimedia (automedia juga mengklaim; pakai .automedia)
//! - `as` -> antisticker (autosticker juga mengklaim; pakai .autosticker)
//! - `ar` tidak diambil: sudah dipakai fun_pack; pakai .autoreply
//! - `hidetag` tidak diambil: sudah ada di group::hidetag; .ht/.h2 di sini
//! - `groupinfo` -> groupinfo.js (cekidgc juga mengklaim sebagai alias)
//! - `leaderboard` tidak diambil: sudah dipakai user_pack; pakai .topchat

use std::time::{SystemTime, UNIX_EPOCH};

use whatsapp_rust::prelude::*;
use whatsapp_rust::send::{PinDuration, RevokeType};
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{
    GroupDescription, GroupMetadata, GroupSubject, PreviousDescription, ProfilePictureLookup,
    ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType,
};

use super::conv_group_state as st;
use crate::lib::handle::Ctx;
use crate::lib::setup;

pub const COMMANDS: &[&str] = &[
    // absen
    "absen", "hadir", "present", "mulaiabsen", "startabsen", "bukaabsen", "openabsen",
    "cekabsen", "listabsen", "daftarabsen", "lihathadir", "hapusabsen", "deleteabsen",
    "tutupabsen", "closeabsen", "resetabsen",
    // acc / antilink list / toxic list
    "acc", "accall", "joinrequest", "reqjoin",
    "addantilink", "addalink", "addblocklink", "delantilink", "delalink", "delblocklink",
    "remantilink", "listantilink", "antilinklist", "cekantilink",
    "addtoxic", "tambahtoxic", "addkata", "deltoxic", "hapustoxic", "remtoxic",
    "removetoxic", "listtoxic", "toxiclist", "katatoxic", "lihatkata",
    // sticker command
    "addcmdsticker", "addstickercmd", "setsticker", "stickeradd",
    "delstickercmd", "delcmdsticker", "removesticker", "unsticker",
    // anti*
    "antibot", "botdetect", "anticulik", "antikidnap", "antiileng", "anticulikgc",
    "anticustom", "antiaddcustom", "customanti",
    "antidocument", "antidoc", "nodocument", "nodoc",
    "antijudol", "antijudi", "nojudi", "antislot",
    "antilinkall", "alall", "antialllink",
    "antilinkgc", "algc", "antilinkgrup",
    "antimedia", "am", "nomedia",
    "antiphising", "antiphishing", "antiscamlink", "nophising",
    "antispam", "antispamgc",
    "antisticker", "as", "nosticker",
    "antiswgc", "antiswgroup", "antiswmentiongc", "antiswtaggc",
    "antitagsw", "antitag", "antistatustag",
    "antitoxic", "toxic", "antitoxik",
    // auto*
    "autoai", "aai", "autodl", "autodownload",
    "autoforward", "autofw", "autofwd",
    "automedia", "automedi",
    "autoreply", "smarttrigger", "smarttriggers",
    "autosticker", "autostiker",
    // mode / ban / game / rpg
    "banchat", "bangroup", "bangrup", "unbanchat", "unbangroup",
    "botmode", "setmode", "mode",
    "publicthisgc", "publicgc", "publicgroup", "publicthisgroup",
    "selfthisgc", "selfgc", "selfgroup", "selfthisgroup",
    "game", "togglegame", "rpg", "togglerpg",
    // info grup
    "cekadmin", "infoadmin", "adminlist2", "listadmin", "admins", "adminlist",
    "cekidgc", "groupid", "cekmember", "infomember", "statgrup",
    "cekonline", "checkonline", "online", "siapayangonline", "whosonline",
    "groupinfo", "infogroup", "gcinfo", "infogc", "gc",
    "checksewa", "ceksewa", "sisasewa",
    // buka/tutup/mute grup
    "open", "buka", "opengroup", "bukagroup",
    "close", "tutup", "closegroup", "tutupgroup",
    "mute", "bisukan", "unmute", "unbisukan",
    "mutegc", "mutegrup", "mutebot", "blockbot", "lockbot",
    "unmutegc", "unmutegrup", "unmutebot", "unblockbot", "unlockbot",
    "mutemember", "mutmember", "silentmember", "bisukanmember",
    "unmutemember", "unmutmember", "unsilentmember", "unbisukanmember",
    "listmutemember", "listmute",
    "slowmode", "slow", "setslowmode",
    "jadwalgroup", "schedulegroup", "jdwlgrup", "autoopenclose",
    "clearchat", "cc", "cleangc", "deletechat", "delchat",
    "pinchat", "pinmsg", "pinpesan",
    // link & profil grup
    "linkgc", "linkgrup", "getlink", "gclink",
    "resetlinkgc", "resetlink", "revokelink", "newlink",
    "setnamegc", "setnamegrup", "setgcname", "setnamegroup", "setnamagrup",
    "setdeskgc", "setdesc", "setdescgc", "setdeskripsi", "setdesk",
    "setppgc", "setprofilegc", "setppgroup", "setppgrup",
    "delppgc", "delprofilegc", "delppgroup", "hapusppgc",
    "getpp", "pp", "profilepic", "avatar",
    // welcome/goodbye/intro/rules
    "goodbye", "bye", "leave",
    "setwelcome", "customwelcome", "resetwelcome", "delwelcome", "clearwelcome",
    "setgoodbye", "customgoodbye", "resetgoodbye", "delgoodbye", "cleargoodbye",
    "intro", "perkenalan", "selamatdatang",
    "setintro", "setperkenalan", "introset",
    "resetintro", "introdel", "delintro", "deleteintro",
    "rulesgrup", "grouprules", "aturangrup", "grules",
    "setrulesgrup", "setgrouprules", "setaturangrup",
    "resetrulesgrup", "resetgrouprules",
    // warn
    "warn", "listwarn", "warnings", "cekwarn", "warnlist",
    "resetwarn", "clearwarn", "hapuswarn", "delwarn",
    // tag / hidetag
    "ht", "htpremium", "hidetagpremium", "htprem",
    "hidetag2", "h2", "ht2",
    "tagme", "mentionme", "tandaisaya",
    "totag", "tagall2", "mentionall",
    // poll / giveaway / statistik
    "poll", "voting", "vote", "survei",
    "giveaway", "ga", "giveawaycreate", "gacreate", "buatgiveaway",
    "giveawaylist", "galist", "listgiveaway",
    "giveawaydelete", "gadelete", "hapusgiveaway",
    "giveawayreroll", "gareroll", "ulangigiveaway",
    "topchat", "chatstat", "chatstats", "totalchat",
    "tam", "topactive", "topmember",
    // notif*
    "notifopengroup", "notifopen", "notifclosegroup", "notifclose",
    "notifpromote", "notifdemote",
    "notifgantitag", "notiflabel", "notiftag", "labeltag",
    "notifsholat", "notifsolat",
    "notifmakan", "jadwalmakan", "makanreminder",
    "notiftidur", "jadwaltidur", "tidurreminder", "sleepreminder",
    // lain-lain
    "openvo",
];

/// Baris menu kategori grup: (perintah, label, deskripsi).
pub const MENU: &[(&str, &str, &str)] = &[
    (".groupinfo", ".groupinfo", "Info lengkap grup"),
    (".listadmin", ".listadmin", "Daftar admin grup (alias: .cekadmin)"),
    (".cekmember", ".cekmember", "Statistik member grup"),
    (".cekidgc", ".cekidgc [link]", "Cek ID & info grup dari link"),
    (".linkgc", ".linkgc", "Link invite grup (admin)"),
    (".resetlinkgc", ".resetlinkgc", "Reset link invite grup (admin)"),
    (".open", ".open / .close", "Buka/tutup grup (admin)"),
    (".mute", ".mute / .unmute", "Bisukan/buka grup (admin)"),
    (".mutegc", ".mutegc / .unmutegc", "Blokir command bot untuk member (admin)"),
    (".mutemember", ".mutemember @user", "Bisukan member tertentu (admin)"),
    (".slowmode", ".slowmode on 30", "Slowmode grup (admin)"),
    (".jadwalgroup", ".jadwalgroup open 06:00", "Jadwal buka/tutup otomatis (admin)"),
    (".setnamegc", ".setnamegc <nama>", "Ganti nama grup (admin)"),
    (".setdeskgc", ".setdeskgc <teks>", "Ganti deskripsi grup (admin)"),
    (".setppgc", ".setppgc", "Ganti foto grup, reply gambar (admin)"),
    (".delppgc", ".delppgc", "Hapus foto grup (admin)"),
    (".getpp", ".getpp @user", "Foto profil target"),
    (".acc", ".acc list/approve/reject", "Kelola permintaan masuk grup (admin)"),
    (".pinchat", ".pinchat", "Pin pesan yang di-reply (admin)"),
    (".clearchat", ".clearchat", "Bersihkan chat grup di sisi bot (admin)"),
    (".ht", ".ht <teks>", "Hidetag semua member (admin)"),
    (".totag", ".totag", "Tag semua member via reply (admin)"),
    (".tagme", ".tagme", "Mention diri sendiri"),
    (".poll", ".poll tanya | opsi1, opsi2", "Buat polling grup"),
    (".giveawaycreate", ".giveawaycreate", "Buat giveaway (admin)"),
    (".mulaiabsen", ".mulaiabsen [keterangan]", "Mulai sesi absen (admin)"),
    (".absen", ".absen", "Tandai kehadiran"),
    (".cekabsen", ".cekabsen", "Daftar yang sudah absen"),
    (".hapusabsen", ".hapusabsen", "Tutup sesi absen (admin)"),
    (".warn", ".warn @user [alasan]", "Beri peringatan member (admin)"),
    (".listwarn", ".listwarn [@user]", "Daftar warning (admin)"),
    (".resetwarn", ".resetwarn @user", "Reset warning member (admin)"),
    (".intro", ".intro", "Pesan intro grup"),
    (".setintro", ".setintro <teks>", "Set intro grup (admin)"),
    (".rulesgrup", ".rulesgrup", "Aturan grup"),
    (".setrulesgrup", ".setrulesgrup <teks>", "Set aturan grup (admin)"),
    (".setwelcome", ".setwelcome <teks>", "Set pesan welcome (admin)"),
    (".setgoodbye", ".setgoodbye <teks>", "Set pesan goodbye (admin)"),
    (".goodbye", ".goodbye on/off", "Toggle goodbye (admin)"),
    (".antibot", ".antibot on/off", "Anti bot Baileys (admin)"),
    (".antilinkall", ".antilinkall on/off", "Anti semua link (admin)"),
    (".antilinkgc", ".antilinkgc on/off", "Anti link WhatsApp (admin)"),
    (".addantilink", ".addantilink <domain>", "Blokir domain tertentu (admin)"),
    (".listantilink", ".listantilink", "Daftar domain terblokir (admin)"),
    (".antitoxic", ".antitoxic on/off", "Anti kata kasar (admin)"),
    (".addtoxic", ".addtoxic <kata>", "Tambah kata toxic (admin)"),
    (".listtoxic", ".listtoxic", "Daftar kata toxic (admin)"),
    (".antispam", ".antispam on/off", "Anti spam (admin)"),
    (".antimedia", ".antimedia on/off", "Anti media (admin)"),
    (".antisticker", ".antisticker on/off", "Anti stiker (admin)"),
    (".antidocument", ".antidocument on/off", "Anti dokumen (admin)"),
    (".antijudol", ".antijudol on/off", "Anti konten judol (admin)"),
    (".antiphising", ".antiphising on/off", "Anti link phising (admin)"),
    (".antiswgc", ".antiswgc on/off", "Anti mention status grup (admin)"),
    (".antitagsw", ".antitagsw on/off", "Anti tag status (admin)"),
    (".anticustom", ".anticustom add <pola>", "Anti pola custom (admin)"),
    (".autodl", ".autodl on/off", "Auto download link sosmed (admin)"),
    (".autosticker", ".autosticker on/off", "Auto stiker dari gambar/video (admin)"),
    (".automedia", ".automedia on/off", "Auto media dari stiker (admin)"),
    (".autoreply", ".autoreply add trigger|balasan", "Auto reply trigger (admin)"),
    (".autoai", ".autoai on/off", "Auto AI grup (admin)"),
    (".autoforward", ".autoforward on/off", "Auto forward ke grup ini (admin)"),
    (".botmode", ".botmode <mode>", "Mode bot grup ini (admin)"),
    (".game", ".game on/off", "Toggle game grup (admin)"),
    (".rpg", ".rpg on/off", "Toggle RPG grup (admin)"),
    (".topchat", ".topchat", "Statistik chat member"),
    (".tam", ".tam [jumlah]", "Top member paling aktif"),
    (".checksewa", ".checksewa", "Cek sisa sewa bot"),
    (".cekonline", ".cekonline", "Member yang baru aktif"),
    (".notifsholat", ".notifsholat on/off", "Notifikasi sholat grup (admin)"),
    (".notifmakan", ".notifmakan on 07.00,12.00", "Pengingat makan"),
    (".notiftidur", ".notiftidur on 22.00", "Pengingat tidur"),
    (".addcmdsticker", ".addcmdsticker <cmd>", "Stiker jadi shortcut command (reply stiker)"),
    (".openvo", ".openvo", "Buka pesan sekali lihat (reply)"),
];

// ---------------------------------------------------------------------------
// Helper umum
// ---------------------------------------------------------------------------

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn db_dir(ctx: &Ctx) -> &str {
    &ctx.state.config.database_dir
}

fn chat_str(ctx: &Ctx) -> String {
    ctx.chat().to_string()
}

fn group_cfg(ctx: &Ctx) -> st::GroupCfg {
    st::read(db_dir(ctx)).group(&chat_str(ctx))
}

/// JID pengirim sebagai string (PN bila diketahui).
fn sender_jid(ctx: &Ctx) -> String {
    if ctx.m.sender_number.is_empty() {
        ctx.m.sender.to_string()
    } else {
        format!("{}@s.whatsapp.net", ctx.m.sender_number)
    }
}

async fn need_group(ctx: &Ctx) -> anyhow::Result<bool> {
    if ctx.m.is_group {
        return Ok(true);
    }
    ctx.reply("❌ Command ini hanya bisa digunakan di grup!").await?;
    Ok(false)
}

async fn need_admin(ctx: &Ctx) -> anyhow::Result<bool> {
    if !need_group(ctx).await? {
        return Ok(false);
    }
    if ctx.is_admin || ctx.is_owner {
        return Ok(true);
    }
    ctx.reply("❌ Hanya admin grup atau owner yang bisa menggunakan command ini!")
        .await?;
    Ok(false)
}

async fn need_owner(ctx: &Ctx) -> anyhow::Result<bool> {
    if ctx.is_owner {
        return Ok(true);
    }
    ctx.reply("❌ Hanya owner bot yang bisa menggunakan command ini!")
        .await?;
    Ok(false)
}

/// Target peserta: mention pertama, quoted sender, lalu nomor argumen.
fn target_jid(ctx: &Ctx) -> Option<String> {
    if let Some(m) = ctx.m.mentioned_jid.first() {
        return Some(m.clone());
    }
    if let Some(q) = &ctx.m.quoted {
        if !q.sender.is_empty() {
            return Some(q.sender.clone());
        }
    }
    for arg in &ctx.args {
        let digits: String = arg.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 8 {
            return Some(format!("{digits}@s.whatsapp.net"));
        }
    }
    None
}

fn jid_user(jid: &str) -> &str {
    jid.split('@').next().unwrap_or(jid)
}

/// Metadata grup segar (timeout 5 dtk, pola handle.rs). ctx.participants
/// sering kosong karena handle.rs hanya fetch untuk command tertentu,
/// jadi command grup di sini fetch sendiri.
async fn fetch_meta(ctx: &Ctx) -> Option<GroupMetadata> {
    let fetch = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        ctx.client().groups().fetch_metadata(ctx.chat()),
    )
    .await;
    match fetch {
        Ok(Ok(meta)) => Some(meta),
        _ => None,
    }
}

/// JID peserta yang bisa di-mention (PN) dari metadata.
fn participant_jids(meta: &GroupMetadata) -> Vec<String> {
    meta.participants
        .iter()
        .map(|p| {
            p.phone_number
                .as_ref()
                .map(|j| j.to_string())
                .unwrap_or_else(|| p.jid.to_string())
        })
        .collect()
}

fn fmt_date_wib(unix_secs: u64) -> String {
    use chrono::TimeZone;
    let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
    match offset.timestamp_opt(unix_secs as i64, 0) {
        chrono::LocalResult::Single(dt) => dt.format("%d/%m/%Y %H:%M").to_string(),
        _ => "-".to_string(),
    }
}

fn now_wib() -> chrono::DateTime<chrono::FixedOffset> {
    let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
    chrono::Utc::now().with_timezone(&offset)
}

/// Indeks acak sederhana dari jam sistem (pola noapi_pack).
fn pick_idx(len: usize) -> usize {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = nanos ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % len.max(1) as u64) as usize
}

/// Acak urutan (Fisher-Yates dengan pick_idx) untuk giveaway.
fn shuffled<T: Clone>(items: &[T]) -> Vec<T> {
    let mut out = items.to_vec();
    for i in (1..out.len()).rev() {
        let j = pick_idx(i + 1);
        out.swap(i, j);
    }
    out
}

// ---------------------------------------------------------------------------
// Toggle anti*/auto*/notif*/game/rpg
// ---------------------------------------------------------------------------

/// (nama toggle di state, label tampil, catatan penegakan)
fn toggle_spec(cmd: &str) -> Option<(&'static str, &'static str)> {
    Some(match cmd {
        "antibot" | "botdetect" => ("antibot", "🤖 AntiBot"),
        "anticustom" | "antiaddcustom" | "customanti" => ("anticustom", "🛡️ AntiCustom"),
        "antidocument" | "antidoc" | "nodocument" | "nodoc" => {
            ("antidocument", "📄 AntiDocument")
        }
        "antijudol" | "antijudi" | "nojudi" | "antislot" => ("antijudol", "🎰 AntiJudol"),
        "antilinkall" | "alall" | "antialllink" => ("antilinkall", "🔗 Antilink All"),
        "antilinkgc" | "algc" | "antilinkgrup" => ("antilinkgc", "🔗 Antilink Grup WA"),
        "antimedia" | "am" | "nomedia" => ("antimedia", "🖼️ AntiMedia"),
        "antiphising" | "antiphishing" | "antiscamlink" | "nophising" => {
            ("antiphising", "🎣 AntiPhising")
        }
        "antispam" | "antispamgc" => ("antispam", "🛡️ AntiSpam"),
        "antisticker" | "as" | "nosticker" => ("antisticker", "🏷️ AntiSticker"),
        "antiswgc" | "antiswgroup" | "antiswmentiongc" | "antiswtaggc" => {
            ("antiswgc", "📢 Anti SW Grup")
        }
        "antitagsw" | "antitag" | "antistatustag" => ("antitagsw", "🏷️ AntiTagSW"),
        "antitoxic" | "toxic" | "antitoxik" => ("antitoxic", "🤬 AntiToxic"),
        "autodl" | "autodownload" => ("autodl", "⬇️ AutoDL"),
        "autoforward" | "autofw" | "autofwd" => ("autoforward", "↪️ AutoForward"),
        "automedia" | "automedi" => ("automedia", "🖼️ AutoMedia"),
        "autosticker" | "autostiker" => ("autosticker", "🏷️ AutoSticker"),
        "notifopengroup" | "notifopen" => ("notifopengroup", "🔔 Notif Grup Dibuka"),
        "notifclosegroup" | "notifclose" => ("notifclosegroup", "🔕 Notif Grup Ditutup"),
        "notifpromote" => ("notifpromote", "👑 Notif Promote Admin"),
        "notifdemote" => ("notifdemote", "⬇️ Notif Demote Admin"),
        "notifgantitag" | "notiflabel" | "notiftag" | "labeltag" => {
            ("notifgantitag", "🏷️ Notif Ganti Tag")
        }
        "notifsholat" | "notifsolat" => ("notifsholat", "🕌 Notif Sholat"),
        "game" | "togglegame" => ("game", "🎮 Game Grup"),
        "rpg" | "togglerpg" => ("rpg", "⚔️ RPG Grup"),
        _ => return None,
    })
}

/// Fitur anti* yang mendukung subcommand `metode kick/remove`.
fn supports_metode(name: &str) -> bool {
    matches!(
        name,
        "antijudol" | "antilinkall" | "antilinkgc" | "antiphising" | "anticustom"
    )
}

async fn toggle_cmd(ctx: &Ctx, name: &str, label: &str) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let args: Vec<String> = ctx.args.iter().map(|a| a.to_lowercase()).collect();
    let first = args.first().map(|s| s.as_str()).unwrap_or("");

    // Subcommand khusus per fitur.
    match name {
        "anticustom" => return anticustom_cmd(ctx).await,
        "antitoxic" if first == "warn" => {
            // Aturan Renzy: hapus saja tiap kata toxic, tanpa kick.
            return ctx
                .reply(
                    "✅ AntiToxic: setiap pesan toxic dihapus + peringatan singkat. Tanpa kick."
                        .to_string(),
                )
                .await;
        }
        "antispam" if matches!(first, "warning" | "kick" | "delete") => {
            let metode = if first == "kick" { "kick" } else { "remove" };
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat)
                    .metode
                    .insert("antispam".to_string(), metode.to_string());
            });
            return ctx
                .reply(format!(
                    "✅ AntiSpam metode hukuman: *{}*.",
                    if first == "warning" {
                        "warning (teguran + hapus)"
                    } else if first == "kick" {
                        "kick"
                    } else {
                        "delete (hapus pesan)"
                    }
                ))
                .await;
        }
        "antispam" if first.chars().all(|c| c.is_ascii_digit()) && !first.is_empty() => {
            let secs: u64 = first.parse().unwrap_or(2);
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).antispam_delay_secs = secs.clamp(1, 60);
            });
            return ctx
                .reply(format!(
                    "✅ AntiSpam: pesan lebih cepat dari *{} detik* dianggap spam.",
                    secs.clamp(1, 60)
                ))
                .await;
        }
        _ => {}
    }

    if first == "metode" || first == "method" || first == "mode" {
        if !supports_metode(name) {
            return ctx
                .reply(format!("❌ {label} tidak mendukung pengaturan metode."))
                .await;
        }
        let Some(m) = args.get(1).map(|s| s.as_str()) else {
            let cur = group_cfg(ctx).metode(name).to_string();
            return ctx
                .reply(format!(
                    "{label} metode saat ini: *{cur}*\nGunakan: `{}{} metode kick/remove`",
                    ctx.used_prefix, ctx.command
                ))
                .await;
        };
        if !matches!(m, "kick" | "remove" | "delete") {
            return ctx.reply("❌ Pilih metode: *kick* atau *remove*.").await;
        }
        let metode = if m == "kick" { "kick" } else { "remove" };
        st::update(db_dir(ctx), |d| {
            d.group_mut(&chat)
                .metode
                .insert(name.to_string(), metode.to_string());
        });
        return ctx
            .reply(format!("✅ {label} metode hukuman: *{metode}*."))
            .await;
    }

    let cfg = group_cfg(ctx);
    let current = cfg.toggle(name).unwrap_or(false);
    let Some(value) = st::parse_on_off(first) else {
        let metode_line = if supports_metode(name) {
            format!("\n> Metode: *{}*", cfg.metode(name))
        } else {
            String::new()
        };
        return ctx
            .reply(format!(
                "{label} saat ini: *{}*{metode_line}\nGunakan: `{}{} on/off`{}",
                if current { "ON ✅" } else { "OFF ❌" },
                ctx.used_prefix,
                ctx.command,
                if supports_metode(name) {
                    format!("\n> `{}{} metode kick/remove`", ctx.used_prefix, ctx.command)
                } else {
                    String::new()
                }
            ))
            .await;
    };
    st::update(db_dir(ctx), |d| {
        d.group_mut(&chat).set_toggle(name, value);
    });
    let note = if value && name.starts_with("anti") && !ctx.bot_admin {
        "\n⚠️ Bot belum jadi admin, pesan pelanggar belum bisa dihapus/dikick otomatis."
    } else {
        ""
    };
    ctx.reply(format!(
        "✅ {label} di grup ini sekarang *{}*.{note}",
        if value { "ON" } else { "OFF" }
    ))
    .await
}

/// .anticustom on/off/list/add <pola> [kick]/del <nomor>/metode
/// (versi JS memakai sesi tanya-jawab; di sini satu perintah langsung).
async fn anticustom_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let chat = chat_str(ctx);
    let sub = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    match sub.as_str() {
        "add" | "baru" | "new" | "buat" => {
            let rest = ctx.args[1..].join(" ");
            let (pattern, action) = match rest.rsplit_once('|') {
                Some((p, a)) if matches!(a.trim(), "kick" | "remove") => {
                    (p.trim().to_string(), a.trim().to_string())
                }
                _ => (rest.trim().to_string(), "remove".to_string()),
            };
            if pattern.is_empty() {
                return ctx
                    .reply(format!(
                        "❌ Masukkan pola teksnya.\n> Contoh: `{}anticustom add jual akun`\n> Dengan aksi kick: `{}anticustom add jual akun | kick`",
                        ctx.used_prefix, ctx.used_prefix
                    ))
                    .await;
            }
            let total = st::update(db_dir(ctx), |d| {
                let g = d.group_mut(&chat);
                g.anticustom = true;
                g.anticustom_rules.push(st::AntiCustomRule {
                    pattern: pattern.clone(),
                    kind: "contains".to_string(),
                    action: action.clone(),
                    name: String::new(),
                });
                g.anticustom_rules.len()
            });
            ctx.reply(format!(
                "✅ Aturan AntiCustom ditambah: pola *{pattern}* -> *{action}* (total {total} aturan, AntiCustom ON)."
            ))
            .await
        }
        "del" | "delete" | "remove" => {
            let Some(idx) = ctx
                .args
                .get(1)
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|i| *i >= 1)
            else {
                return ctx
                    .reply(format!(
                        "❌ Masukkan nomor aturan.\n> Contoh: `{}anticustom del 1` (lihat `{}anticustom list`)",
                        ctx.used_prefix, ctx.used_prefix
                    ))
                    .await;
            };
            let removed = st::update(db_dir(ctx), |d| {
                let g = d.group_mut(&chat);
                if idx <= g.anticustom_rules.len() {
                    Some(g.anticustom_rules.remove(idx - 1).pattern)
                } else {
                    None
                }
            });
            match removed {
                Some(p) => ctx.reply(format!("✅ Aturan *{p}* dihapus.")).await,
                None => ctx.reply("❌ Nomor aturan tidak ditemukan.").await,
            }
        }
        "list" => {
            let cfg = group_cfg(ctx);
            if cfg.anticustom_rules.is_empty() {
                return ctx
                    .reply(format!(
                        "📋 Belum ada aturan AntiCustom.\n> Tambah: `{}anticustom add <pola>`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let mut txt = format!(
                "🛡️ *AntiCustom* ({})\n\n",
                if cfg.anticustom { "ON ✅" } else { "OFF ❌" }
            );
            for (i, r) in cfg.anticustom_rules.iter().enumerate() {
                txt += &format!(
                    "{}. pola: `{}`\n> type: *{}* | action: *{}*\n",
                    i + 1,
                    r.pattern,
                    r.kind,
                    r.action
                );
            }
            ctx.reply(txt).await
        }
        "cancel" | "batal" => ctx
            .reply("ℹ️ Tidak ada sesi AntiCustom yang berjalan (versi Rust satu perintah langsung, tanpa sesi tanya-jawab).")
            .await,
        _ => {
            // on/off/metode/status lewat jalur toggle biasa tanpa rekursi.
            let cfg = group_cfg(ctx);
            if sub == "metode" || sub == "method" {
                let m = ctx.args.get(1).map(|s| s.to_lowercase());
                match m.as_deref() {
                    Some("kick") | Some("remove") | Some("delete") => {
                        let metode = if m.as_deref() == Some("kick") {
                            "kick"
                        } else {
                            "remove"
                        };
                        st::update(db_dir(ctx), |d| {
                            d.group_mut(&chat)
                                .metode
                                .insert("anticustom".to_string(), metode.to_string());
                        });
                        return ctx
                            .reply(format!("✅ AntiCustom metode default: *{metode}*."))
                            .await;
                    }
                    _ => {
                        return ctx
                            .reply(format!(
                                "🛡️ AntiCustom metode saat ini: *{}*\nGunakan: `{}anticustom metode kick/remove`",
                                cfg.metode("anticustom"),
                                ctx.used_prefix
                            ))
                            .await
                    }
                }
            }
            let Some(value) = st::parse_on_off(&sub) else {
                return ctx
                    .reply(format!(
                        "🛡️ *AntiCustom* saat ini: *{}* ({} aturan)\n\n*Penggunaan:*\n> `{}anticustom on/off`\n> `{}anticustom add <pola>` atau `add <pola> | kick`\n> `{}anticustom list`\n> `{}anticustom del <nomor>`\n> `{}anticustom metode kick/remove`",
                        if cfg.anticustom { "ON ✅" } else { "OFF ❌" },
                        cfg.anticustom_rules.len(),
                        ctx.used_prefix, ctx.used_prefix, ctx.used_prefix,
                        ctx.used_prefix, ctx.used_prefix
                    ))
                    .await;
            };
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).anticustom = value;
            });
            ctx.reply(format!(
                "✅ 🛡️ AntiCustom di grup ini sekarang *{}*.",
                if value { "ON" } else { "OFF" }
            ))
            .await
        }
    }
}

// ---------------------------------------------------------------------------
// Daftar antilink / toxic
// ---------------------------------------------------------------------------

async fn antilink_list_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    match ctx.command.as_str() {
        "addantilink" | "addalink" | "addblocklink" => {
            let pattern = ctx.text.trim();
            if pattern.is_empty() {
                return ctx
                    .reply(format!(
                        "❌ Masukkan domain/pola linknya.\n> Contoh: `{}addantilink judol.com`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let added = st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).add_antilink_pattern(pattern)
            });
            if added {
                ctx.reply(format!(
                    "✅ Domain *{}* ditambah ke daftar antilink grup ini.",
                    st::normalize_pattern(pattern)
                ))
                .await
            } else {
                ctx.reply("⚠️ Domain itu sudah ada di daftar antilink.").await
            }
        }
        "delantilink" | "delalink" | "delblocklink" | "remantilink" => {
            let pattern = ctx.text.trim();
            if pattern.is_empty() {
                return ctx
                    .reply(format!(
                        "❌ Masukkan domain yang mau dihapus.\n> Contoh: `{}delantilink judol.com`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let removed = st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).del_antilink_pattern(pattern)
            });
            if removed {
                ctx.reply(format!(
                    "✅ Domain *{}* dihapus dari daftar antilink.",
                    st::normalize_pattern(pattern)
                ))
                .await
            } else {
                ctx.reply("❌ Domain itu tidak ada di daftar antilink.").await
            }
        }
        _ => {
            let cfg = group_cfg(ctx);
            if cfg.antilink_patterns.is_empty() {
                return ctx
                    .reply(format!(
                        "📋 Daftar antilink grup ini kosong.\n> Tambah: `{}addantilink <domain>`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let mut txt = "🔗 *Daftar Antilink Grup*\n\n".to_string();
            for (i, p) in cfg.antilink_patterns.iter().enumerate() {
                txt += &format!("{}. `{p}`\n", i + 1);
            }
            txt += &format!(
                "\n_AntilinkAll: {} | AntilinkGC: {}_",
                if cfg.antilinkall { "ON" } else { "OFF" },
                if cfg.antilinkgc { "ON" } else { "OFF" }
            );
            ctx.reply(txt).await
        }
    }
}

async fn toxic_list_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    match ctx.command.as_str() {
        "addtoxic" | "tambahtoxic" | "addkata" => {
            let word = ctx.text.trim();
            if word.is_empty() {
                return ctx
                    .reply(format!(
                        "❌ Masukkan kata toxicnya.\n> Contoh: `{}addtoxic kata_kasar`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let added = st::update(db_dir(ctx), |d| d.group_mut(&chat).add_toxic_word(word));
            if added {
                ctx.reply(format!("✅ Kata *{}* ditambah ke daftar toxic.", word.to_lowercase()))
                    .await
            } else {
                ctx.reply("⚠️ Kata itu sudah ada di daftar toxic.").await
            }
        }
        "deltoxic" | "hapustoxic" | "remtoxic" | "removetoxic" => {
            let word = ctx.text.trim();
            if word.is_empty() {
                return ctx
                    .reply(format!(
                        "❌ Masukkan kata yang mau dihapus.\n> Contoh: `{}deltoxic kata_kasar`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let removed = st::update(db_dir(ctx), |d| d.group_mut(&chat).del_toxic_word(word));
            if removed {
                ctx.reply(format!("✅ Kata *{}* dihapus dari daftar toxic.", word.to_lowercase()))
                    .await
            } else {
                ctx.reply("❌ Kata itu tidak ada di daftar toxic.").await
            }
        }
        _ => {
            let cfg = group_cfg(ctx);
            if cfg.toxic_words.is_empty() {
                return ctx
                    .reply(format!(
                        "📋 Daftar kata toxic custom grup ini kosong (daftar bawaan tetap aktif bila AntiToxic ON).\n> Tambah: `{}addtoxic <kata>`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let mut txt = format!(
                "🤬 *Daftar Kata Toxic Custom* (AntiToxic: {})\n\n",
                if cfg.antitoxic { "ON ✅" } else { "OFF ❌" }
            );
            for (i, w) in cfg.toxic_words.iter().enumerate() {
                txt += &format!("{}. `{w}`\n", i + 1);
            }
            ctx.reply(txt).await
        }
    }
}

// ---------------------------------------------------------------------------
// autoai / autoreply
// ---------------------------------------------------------------------------

/// .autoai on/off [--okkotsumode=..] [--logic=..] [--type=text|voice]
/// [--mode=onlychat|assistant] — toggle + opsi disimpan; balasan AI
/// otomatisnya penegakan koordinator (butuh provider AI).
async fn autoai_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let first = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let Some(value) = st::parse_on_off(&first) else {
        let cfg = group_cfg(ctx);
        return ctx
            .reply(format!(
                "🤖 *AutoAI* saat ini: *{}*{}\n\n*Penggunaan:*\n> `{}autoai on` / `{}autoai off`\n> Opsi: `--type=text|voice` `--mode=onlychat|assistant` `--logic=<instruksi>`",
                if cfg.autoai { "ON ✅" } else { "OFF ❌" },
                if cfg.autoai_type.is_empty() {
                    String::new()
                } else {
                    format!("\n> Type: *{}* | Mode: *{}*", cfg.autoai_type, cfg.autoai_mode)
                },
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    let mut mode = String::new();
    let mut logic = String::new();
    let mut typ = String::new();
    for arg in &ctx.args[1..] {
        if let Some(v) = arg.strip_prefix("--type=") {
            typ = v.to_lowercase();
        } else if let Some(v) = arg.strip_prefix("--mode=") {
            mode = v.to_lowercase();
        } else if let Some(v) = arg.strip_prefix("--logic=") {
            logic = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--okkotsumode=") {
            if mode.is_empty() {
                mode = v.to_lowercase();
            }
        }
    }
    st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        g.autoai = value;
        if !mode.is_empty() {
            g.autoai_mode = mode;
        }
        if !logic.is_empty() {
            g.autoai_logic = logic;
        }
        if !typ.is_empty() {
            g.autoai_type = typ;
        }
    });
    ctx.reply(format!(
        "✅ 🤖 AutoAI di grup ini sekarang *{}*.",
        if value { "ON" } else { "OFF" }
    ))
    .await
}

/// .autoreply on/off/add trigger|balasan/del trigger/list/reset
async fn autoreply_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let action = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    match action.as_str() {
        "on" | "off" => {
            let value = action == "on";
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).autoreply_on = value;
            });
            ctx.reply(format!(
                "✅ 💬 AutoReply di grup ini sekarang *{}*.",
                if value { "ON" } else { "OFF" }
            ))
            .await
        }
        "add" => {
            let rest = ctx.args[1..].join(" ");
            let Some((trigger, reply)) = rest.split_once('|') else {
                return ctx
                    .reply(format!(
                        "❌ *FORMAT SALAH*\n\nGunakan format: *trigger|reply*\n> `{}autoreply add halo|Hai {{name}}! 👋`\n\n*Placeholder:* {{name}} {{tag}} {{sender}} {{botname}} {{time}} {{date}}",
                        ctx.used_prefix
                    ))
                    .await;
            };
            let trigger = trigger.trim().to_lowercase();
            let reply = reply.trim().to_string();
            if trigger.is_empty() || reply.is_empty() {
                return ctx.reply("❌ Trigger dan balasan tidak boleh kosong.").await;
            }
            let total = st::update(db_dir(ctx), |d| {
                let g = d.group_mut(&chat);
                g.autoreply_on = true;
                if let Some(existing) =
                    g.autoreplies.iter_mut().find(|r| r.trigger == trigger)
                {
                    existing.reply = reply.clone();
                } else {
                    g.autoreplies.push(st::AutoReply {
                        trigger: trigger.clone(),
                        reply: reply.clone(),
                        created_at: now_secs(),
                    });
                }
                g.autoreplies.len()
            });
            ctx.reply(format!(
                "✅ *AUTOREPLY DITAMBAHKAN*\n\n• Trigger: *{trigger}*\n• Reply: {}\n\nTotal: *{total}* replies di grup ini (AutoReply ON)",
                if reply.chars().count() > 50 {
                    format!("{}...", reply.chars().take(50).collect::<String>())
                } else {
                    reply
                }
            ))
            .await
        }
        "del" | "rm" | "remove" => {
            let trigger = ctx.args[1..].join(" ").trim().to_lowercase();
            if trigger.is_empty() {
                return ctx
                    .reply(format!(
                        "❌ Masukkan trigger yang mau dihapus!\n> `{}autoreply del halo`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let removed = st::update(db_dir(ctx), |d| {
                let g = d.group_mut(&chat);
                let before = g.autoreplies.len();
                g.autoreplies.retain(|r| r.trigger != trigger);
                g.autoreplies.len() != before
            });
            if removed {
                ctx.reply(format!("✅ AutoReply trigger *{trigger}* dihapus.")).await
            } else {
                ctx.reply("❌ Trigger itu tidak ditemukan.").await
            }
        }
        "list" => {
            let cfg = group_cfg(ctx);
            if cfg.autoreplies.is_empty() {
                return ctx
                    .reply(format!(
                        "📋 Belum ada autoreply di grup ini.\n> Tambah: `{}autoreply add halo|Hai!`",
                        ctx.used_prefix
                    ))
                    .await;
            }
            let mut txt = format!(
                "💬 *AutoReply* ({}) — {} trigger\n\n",
                if cfg.autoreply_on { "ON ✅" } else { "OFF ❌" },
                cfg.autoreplies.len()
            );
            for (i, r) in cfg.autoreplies.iter().enumerate() {
                txt += &format!("{}. *{}* -> {}\n", i + 1, r.trigger, r.reply);
            }
            ctx.reply(txt).await
        }
        "reset" | "clear" => {
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).autoreplies.clear();
            });
            ctx.reply("✅ Semua autoreply grup ini dihapus.").await
        }
        "private" | "global" => ctx
            .reply("ℹ️ AutoReply private/global belum didukung di versi Rust; yang tersedia per grup (.autoreply add/list).")
            .await,
        _ => {
            let cfg = group_cfg(ctx);
            ctx.reply(format!(
                "💬 *AutoReply* saat ini: *{}* ({} trigger)\n\n*Penggunaan:*\n> `{}autoreply on/off`\n> `{}autoreply add trigger|balasan`\n> `{}autoreply del <trigger>`\n> `{}autoreply list` / `reset`",
                if cfg.autoreply_on { "ON ✅" } else { "OFF ❌" },
                cfg.autoreplies.len(),
                ctx.used_prefix, ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
            ))
            .await
        }
    }
}

// ---------------------------------------------------------------------------
// anticulik / banchat / botmode / public-self per grup
// ---------------------------------------------------------------------------

async fn anticulik_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_owner(ctx).await? {
        return Ok(());
    }
    let first = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let Some(value) = st::parse_on_off(&first) else {
        let on = st::read(db_dir(ctx)).anticulik;
        return ctx
            .reply(format!(
                "🛡️ *Anti Culik*\n\nBot akan otomatis keluar dari grup jika ditambah oleh orang yang tidak dikenal tanpa izin.\n\n*STATUS:*\n> Mode: *{}*\n\n*PENGGUNAAN:*\n> *{}anticulik on* — Aktifkan\n> *{}anticulik off* — Nonaktifkan",
                if on { "Aktif ✅" } else { "Nonaktif ❌" },
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    st::update(db_dir(ctx), |d| d.anticulik = value);
    ctx.reply(format!(
        "🛡️ *Anti Culik {}*\n\n> {}",
        if value { "Aktif" } else { "Nonaktif" },
        if value {
            "Bot akan keluar otomatis jika ditambah tanpa izin (penegakan di event grup)."
        } else {
            "Bot bisa ditambah ke grup seperti biasa."
        }
    ))
    .await
}

async fn banchat_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_owner(ctx).await? {
        return Ok(());
    }
    if !need_group(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let ban = !matches!(
        ctx.command.as_str(),
        "unbanchat" | "unbangroup"
    ) && st::parse_on_off(&ctx.text.to_lowercase()).unwrap_or(true);
    st::update(db_dir(ctx), |d| {
        d.group_mut(&chat).banned = ban;
    });
    ctx.reply(if ban {
        "🚫 Grup ini di-*ban* dari penggunaan bot. Hanya owner yang bisa akses command di sini.\n> Buka lagi: `.unbanchat`"
    } else {
        "✅ Ban grup ini dibuka. Bot bisa dipakai lagi di sini."
    })
    .await
}

const BOT_MODES: &[(&str, &str, &str)] = &[
    ("md", "Multi-Device", "Mode default dengan semua fitur standar"),
    ("all", "All Features", "Semua fitur dari semua mode bisa diakses"),
    ("cpanel", "CPanel Pterodactyl", "Mode khusus untuk panel server"),
    ("pushkontak", "Push Kontak", "Mode khusus untuk push kontak ke member"),
    ("store", "Store/Toko", "Mode khusus untuk toko manual"),
    ("otp", "OTP Service", "Mode layanan OTP otomatis"),
];

async fn botmode_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let mode = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if mode.is_empty() {
        let current = group_cfg(ctx).bot_mode;
        let mut txt = format!(
            "🔧 *BOT MODE*\n\n> Mode saat ini: *{}*\n\n—–·「 📋 *PILIHAN* 」\n",
            current.to_uppercase()
        );
        for (key, _name, desc) in BOT_MODES {
            txt += &format!(
                "   ✧ `{}botmode {key}`{}\n   ✧ └ {desc}\n",
                ctx.used_prefix,
                if *key == current { " ⬅️" } else { "" }
            );
        }
        txt += "╰───────────────\n\n> _Pengaturan per-grup_";
        return ctx.reply(txt).await;
    }
    let Some((_, name, _)) = BOT_MODES.iter().find(|(k, _, _)| *k == mode) else {
        return ctx
            .reply("❌ Mode tidak valid. Pilihan: `md, all, cpanel, pushkontak, store, otp`")
            .await;
    };
    st::update(db_dir(ctx), |d| {
        d.group_mut(&chat).bot_mode = mode.clone();
    });
    ctx.reply(format!(
        "✅ Mode bot grup ini diubah ke *{}* ({name}).",
        mode.to_uppercase()
    ))
    .await
}

async fn public_self_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_owner(ctx).await? {
        return Ok(());
    }
    if !need_group(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let public = matches!(
        ctx.command.as_str(),
        "publicthisgc" | "publicgc" | "publicgroup" | "publicthisgroup"
    );
    // Argumen "off/reset" menghapus override (kembali ikut mode global).
    let arg = ctx.text.trim().to_lowercase();
    if matches!(arg.as_str(), "off" | "reset" | "global") {
        st::update(db_dir(ctx), |d| {
            d.group_mut(&chat).public_override = None;
        });
        return ctx
            .reply("✅ Mode grup ini kembali mengikuti mode global bot.")
            .await;
    }
    st::update(db_dir(ctx), |d| {
        d.group_mut(&chat).public_override = Some(public);
    });
    ctx.reply(if public {
        "🌐 Mode *public* aktif hanya di grup ini. Semua member bisa pakai bot di sini."
    } else {
        "🔒 Mode *self* aktif hanya di grup ini. Hanya owner yang bisa pakai bot di sini."
    })
    .await
}

// ---------------------------------------------------------------------------
// slowmode / jadwalgroup / mutegc / mutemember
// ---------------------------------------------------------------------------

async fn slowmode_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let args: Vec<String> = ctx.args.iter().map(|a| a.to_lowercase()).collect();
    let sub = args.first().map(|s| s.as_str()).unwrap_or("");
    const PRESETS: &[(&str, u64)] = &[
        ("santai", 10),
        ("normal", 30),
        ("ketat", 60),
        ("superketat", 120),
        ("max", 300),
    ];
    if sub.is_empty() || sub == "status" {
        let cfg = group_cfg(ctx);
        let mut txt = format!(
            "🐢 *SLOWMODE*\n\nStatus: {}\nMode: *{}*\n\n*Penggunaan:*\n> `{}slowmode on 30` — semua pesan + command\n> `{}slowmode onlycommand 30` — command only\n> `{}slowmode off` — nonaktifkan\n\n*Preset:*\n",
            if cfg.slowmode_on {
                format!("✅ ON ({}s)", cfg.slowmode_secs)
            } else {
                "❌ OFF".to_string()
            },
            cfg.slowmode_mode,
            ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
        );
        for (name, sec) in PRESETS {
            txt += &format!("> `{}slowmode {name}` — {sec}s\n", ctx.used_prefix);
        }
        txt += "\n_Admin & owner tidak terpengaruh_";
        return ctx.reply(txt).await;
    }
    if sub == "off" {
        st::update(db_dir(ctx), |d| {
            d.group_mut(&chat).slowmode_on = false;
        });
        return ctx.reply("✅ Slowmode *dinonaktifkan*.").await;
    }
    let (mode, delay) = if sub == "onlycommand" || sub == "oc" {
        ("onlycommand", args.get(1).and_then(|s| s.parse::<u64>().ok()))
    } else if sub == "on" || sub == "set" {
        ("all", args.get(1).and_then(|s| s.parse::<u64>().ok()))
    } else if let Some((_, sec)) = PRESETS.iter().find(|(n, _)| *n == sub) {
        let mode = if matches!(args.get(1).map(|s| s.as_str()), Some("onlycommand" | "oc")) {
            "onlycommand"
        } else {
            "all"
        };
        (mode, Some(*sec))
    } else if let Ok(sec) = sub.parse::<u64>() {
        ("all", Some(sec))
    } else {
        return ctx
            .reply(format!(
                "❌ Gunakan `{}slowmode on 30` atau `{}slowmode onlycommand 30`",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    let delay = delay.unwrap_or(30).clamp(1, 3600);
    st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        g.slowmode_on = true;
        g.slowmode_secs = delay;
        g.slowmode_mode = mode.to_string();
    });
    ctx.reply(format!(
        "✅ Slowmode *ON*: member hanya bisa kirim pesan tiap *{delay} detik* (mode *{mode}*)."
    ))
    .await
}

async fn jadwalgroup_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let action = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if action.is_empty() {
        let cfg = group_cfg(ctx);
        return ctx
            .reply(format!(
                "⏰ *JADWAL GROUP*\n\n「 📋 *STATUS* 」\n🔓 OPEN: *{}*\n🔒 CLOSE: *{}*\n\n*Cara Penggunaan:*\n> `{}jadwalgroup open 06:00`\n> `{}jadwalgroup close 22:00`\n> `{}jadwalgroup hapus open`\n> `{}jadwalgroup hapus close`",
                cfg.schedule_open.as_deref().unwrap_or("Tidak aktif"),
                cfg.schedule_close.as_deref().unwrap_or("Tidak aktif"),
                ctx.used_prefix, ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    }
    if matches!(action.as_str(), "hapus" | "delete" | "remove") {
        let kind = ctx.args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
        if kind != "open" && kind != "close" {
            return ctx
                .reply(format!(
                    "⚠️ Gunakan `{}jadwalgroup hapus open` atau `{}jadwalgroup hapus close`",
                    ctx.used_prefix, ctx.used_prefix
                ))
                .await;
        }
        st::update(db_dir(ctx), |d| {
            let g = d.group_mut(&chat);
            if kind == "open" {
                g.schedule_open = None;
            } else {
                g.schedule_close = None;
            }
        });
        return ctx
            .reply(format!(
                "✅ Jadwal *{} grup* otomatis telah dihapus.",
                if kind == "open" { "buka" } else { "tutup" }
            ))
            .await;
    }
    if action != "open" && action != "close" {
        return ctx
            .reply(format!(
                "⚠️ Action harus `open` atau `close`!\n> Contoh: `{}jadwalgroup open 06:00`",
                ctx.used_prefix
            ))
            .await;
    }
    // Jam bisa "06:00", "06.00", atau terpisah "06 : 00".
    let raw_time = ctx.args[1..].join("").replace(' ', "");
    let Some(time) = st::parse_hhmm(&raw_time) else {
        return ctx
            .reply(format!(
                "⚠️ Format jam salah. Gunakan HH:MM, contoh `{}jadwalgroup {action} 06:00`",
                ctx.used_prefix
            ))
            .await;
    };
    st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        if action == "open" {
            g.schedule_open = Some(time.clone());
        } else {
            g.schedule_close = Some(time.clone());
        }
    });
    ctx.reply(format!(
        "✅ Jadwal *{} grup* otomatis diatur jam *{time} WIB*.",
        if action == "open" { "buka" } else { "tutup" }
    ))
    .await
}

async fn mutegc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let mute = matches!(
        ctx.command.as_str(),
        "mutegc" | "mutegrup" | "mutebot" | "blockbot" | "lockbot"
    );
    st::update(db_dir(ctx), |d| {
        d.group_mut(&chat).mute_gc = mute;
    });
    ctx.reply(if mute {
        "🔇 Bot di-*mute* di grup ini. Hanya admin/owner yang bisa pakai command.\n> Buka lagi: `.unmutegc`"
    } else {
        "🔊 Mute bot di grup ini dibuka. Semua member bisa pakai command lagi."
    })
    .await
}

async fn mutemember_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let cmd = ctx.command.as_str();
    if matches!(cmd, "listmutemember" | "listmute") {
        let cfg = group_cfg(ctx);
        if cfg.muted_members.is_empty() {
            return ctx.reply("📋 Tidak ada member yang di-mute di grup ini.").await;
        }
        let mut txt = "🔇 *Member Ter-Mute*\n\n".to_string();
        for (i, jid) in cfg.muted_members.iter().enumerate() {
            txt += &format!("{}. @{}\n", i + 1, jid_user(jid));
        }
        return setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, cfg.muted_members)
            .await;
    }
    let Some(target) = target_jid(ctx) else {
        return ctx
            .reply(format!(
                "📌 Contoh: `{}{cmd} @user`\n(atau reply pesan orangnya, atau `{}{cmd} 628xxxxxxxxxx`)",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    if matches!(cmd, "mutemember" | "mutmember" | "silentmember" | "bisukanmember") {
        let added = st::update(db_dir(ctx), |d| d.group_mut(&chat).mute_member(&target));
        let txt = if added {
            format!(
                "🔇 @{} berhasil di-*mute*. Pesannya akan dihapus bot.\n> Buka: `{}unmutemember @{}`",
                jid_user(&target),
                ctx.used_prefix,
                jid_user(&target)
            )
        } else {
            format!("⚠️ @{} sudah dalam keadaan mute.", jid_user(&target))
        };
        setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![target]).await
    } else {
        let removed = st::update(db_dir(ctx), |d| d.group_mut(&chat).unmute_member(&target));
        let txt = if removed {
            format!("🔊 @{} berhasil di-*unmute*.", jid_user(&target))
        } else {
            format!("⚠️ @{} tidak sedang di-mute.", jid_user(&target))
        };
        setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![target]).await
    }
}

// ---------------------------------------------------------------------------
// Aksi grup nyata (whatsapp-rust Groups API)
// ---------------------------------------------------------------------------

/// .open/.close/.mute/.unmute — mode announce (hanya admin bisa chat).
async fn announce_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    if !ctx.bot_admin {
        // bot_admin hanya terisi bila handle.rs fetch metadata;
        // coba pastikan sendiri sebelum menolak.
        let meta = fetch_meta(ctx).await;
        let bot_is_admin = meta
            .as_ref()
            .map(|m| bot_is_admin(ctx, m))
            .unwrap_or(false);
        if !bot_is_admin {
            return ctx
                .reply("❌ Bot harus jadi admin grup dulu untuk perintah ini!")
                .await;
        }
    }
    let announce = matches!(
        ctx.command.as_str(),
        "close" | "tutup" | "closegroup" | "tutupgroup" | "mute" | "bisukan"
    );
    match ctx
        .client()
        .groups()
        .set_announce(ctx.chat().clone(), announce)
        .await
    {
        Ok(()) => {
            ctx.reply(if announce {
                "🔒 Grup *ditutup*. Sekarang hanya admin yang bisa mengirim pesan."
            } else {
                "🔓 Grup *dibuka*. Semua member bisa mengirim pesan lagi."
            })
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal mengubah pengaturan grup: {e}")).await,
    }
}

/// Apakah bot admin menurut metadata (pola handle.rs).
fn bot_is_admin(ctx: &Ctx, meta: &GroupMetadata) -> bool {
    if ctx.bot_admin {
        return true;
    }
    let own_pn = ctx.client().pn().map(|j| j.user.to_string());
    let own_lid = ctx.client().lid().map(|j| j.user.to_string());
    meta.participants.iter().any(|p| {
        if !p.is_admin() {
            return false;
        }
        let p_number = p
            .phone_number
            .as_ref()
            .map(|j| j.user.to_string())
            .unwrap_or_else(|| p.jid.user.to_string());
        Some(&p_number) == own_pn.as_ref()
            || Some(&p.jid.user.to_string()) == own_lid.as_ref()
            || (ctx.m.from_me && p.jid.user == ctx.m.sender.user)
    })
}

async fn linkgc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let reset = matches!(
        ctx.command.as_str(),
        "resetlinkgc" | "resetlink" | "revokelink" | "newlink"
    );
    match ctx
        .client()
        .groups()
        .get_invite_link(ctx.chat().clone(), reset)
        .await
    {
        Ok(link) => {
            let url = if link.starts_with("http") {
                link
            } else {
                format!("https://chat.whatsapp.com/{link}")
            };
            ctx.reply(format!(
                "🔗 *Link Invite Grup*{}\n\n{url}",
                if reset { " (baru, link lama hangus)" } else { "" }
            ))
            .await
        }
        Err(e) => ctx
            .reply(format!(
                "❌ Gagal mengambil link grup: {e}\n> Pastikan bot admin grup."
            ))
            .await,
    }
}

async fn setnamegc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let name = ctx.text.trim();
    if name.is_empty() {
        return ctx
            .reply(format!(
                "❌ Masukkan nama grup barunya.\n> Contoh: `{}setnamegc Grup Keren`",
                ctx.used_prefix
            ))
            .await;
    }
    let subject = match GroupSubject::new(name.to_string()) {
        Ok(s) => s,
        Err(_) => return ctx.reply("❌ Nama grup kepanjangan (maks 100 karakter).").await,
    };
    match ctx
        .client()
        .groups()
        .set_subject(ctx.chat().clone(), subject)
        .await
    {
        Ok(()) => ctx.reply(format!("✅ Nama grup diubah menjadi *{name}*.")).await,
        Err(e) => ctx.reply(format!("❌ Gagal mengubah nama grup: {e}")).await,
    }
}

async fn setdeskgc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let desc = ctx.text.trim();
    if desc.is_empty() {
        return ctx
            .reply(format!(
                "❌ Masukkan deskripsi grup barunya.\n> Contoh: `{}setdeskgc Selamat datang di grup kami`",
                ctx.used_prefix
            ))
            .await;
    }
    let description = match GroupDescription::new(desc.to_string()) {
        Ok(d) => Some(d),
        Err(_) => return ctx.reply("❌ Deskripsi kepanjangan.").await,
    };
    match ctx
        .client()
        .groups()
        .set_description(
            ctx.chat().clone(),
            description,
            PreviousDescription::Resolve,
        )
        .await
    {
        Ok(()) => ctx.reply("✅ Deskripsi grup berhasil diubah.").await,
        Err(e) => ctx.reply(format!("❌ Gagal mengubah deskripsi grup: {e}")).await,
    }
}

async fn setppgc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    // Gambar dari quoted, atau dari pesan ini sendiri (caption command).
    let source = match &ctx.m.quoted {
        Some(q) => q.message.clone(),
        None => (*ctx.m.message).clone(),
    };
    let bytes = match setup::download_media(ctx.client(), &source).await {
        Ok(b) => b,
        Err(_) => {
            return ctx
                .reply(format!(
                    "❌ Reply gambar dengan `{}setppgc`, atau kirim gambar dengan caption `{}setppgc`.",
                    ctx.used_prefix, ctx.used_prefix
                ))
                .await
        }
    };
    // WhatsApp memakai JPEG 640x640; resize + encode ulang.
    let jpeg = match to_jpeg_square(&bytes, 640) {
        Ok(j) => j,
        Err(e) => return ctx.reply(format!("❌ Gambar tidak bisa diproses: {e}")).await,
    };
    match ctx
        .client()
        .groups()
        .set_profile_picture(ctx.chat().clone(), jpeg)
        .await
    {
        Ok(_) => ctx.reply("✅ Foto profil grup berhasil diubah.").await,
        Err(e) => ctx.reply(format!("❌ Gagal mengubah foto grup: {e}")).await,
    }
}

fn to_jpeg_square(bytes: &[u8], size: u32) -> anyhow::Result<Vec<u8>> {
    let img = image::load_from_memory(bytes)?;
    let thumb = img.thumbnail(size, size);
    let mut buf = std::io::Cursor::new(Vec::new());
    thumb
        .to_rgb8()
        .write_to(&mut buf, image::ImageFormat::Jpeg)?;
    Ok(buf.into_inner())
}

async fn delppgc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    match ctx
        .client()
        .groups()
        .remove_profile_picture(ctx.chat().clone())
        .await
    {
        Ok(_) => ctx.reply("✅ Foto profil grup berhasil dihapus.").await,
        Err(e) => ctx.reply(format!("❌ Gagal menghapus foto grup: {e}")).await,
    }
}

/// .getpp @user / reply / nomor — foto profil target.
async fn getpp_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let target = target_jid(ctx).unwrap_or_else(|| sender_jid(ctx));
    let Ok(jid) = target.parse::<Jid>() else {
        return ctx.reply("❌ Target tidak valid.").await;
    };
    let is_group_target = target.ends_with("@g.us");
    let request = ProfilePictureRequest::new(
        if is_group_target {
            ProfilePictureTarget::Group(&jid)
        } else {
            ProfilePictureTarget::Contact(&jid)
        },
        ProfilePictureType::Full,
    );
    match ctx.client().pictures().lookup(request).await {
        Ok(ProfilePictureLookup::Found(pic)) => {
            // Unduh lalu kirim sebagai gambar; fallback kirim URL.
            let downloaded = async {
                let resp = ctx.state.http.get(&pic.url).send().await.ok()?;
                let bytes = resp.bytes().await.ok()?;
                Some(bytes.to_vec())
            }
            .await;
            match downloaded {
                Some(bytes) => {
                    setup::send_image(
                        ctx.client(),
                        ctx.chat(),
                        bytes,
                        Some(&format!("🖼️ Foto profil @{}", jid_user(&target))),
                    )
                    .await
                }
                None => {
                    ctx.reply(format!(
                        "🖼️ Foto profil @{}:\n{}",
                        jid_user(&target),
                        pic.url
                    ))
                    .await
                }
            }
        }
        Ok(ProfilePictureLookup::NotFound) => {
            ctx.reply(format!(
                "❌ @{} tidak memasang foto profil.",
                jid_user(&target)
            ))
            .await
        }
        Ok(ProfilePictureLookup::NotAuthorized) => ctx
            .reply(format!(
                "❌ Foto profil @{} disembunyikan oleh pengaturan privasinya.",
                jid_user(&target)
            ))
            .await,
        Ok(_) => ctx.reply("❌ Foto profil tidak tersedia.").await,
        Err(e) => ctx.reply(format!("❌ Gagal mengambil foto profil: {e}")).await,
    }
}

/// .acc list / approve all|1|2 / reject all|1|2
async fn acc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let sub = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if !matches!(sub.as_str(), "list" | "approve" | "reject") {
        return ctx
            .reply(format!(
                "📥 *Permintaan Masuk Grup*\n\n> `{}acc list`\n> `{}acc approve all`\n> `{}acc reject all`\n> `{}acc approve 1|2|3`",
                ctx.used_prefix, ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    }
    let requests = match ctx
        .client()
        .groups()
        .get_membership_requests(ctx.chat().clone())
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return ctx
                .reply(format!("❌ Gagal mengambil permintaan masuk: {e}"))
                .await
        }
    };
    if requests.is_empty() {
        return ctx
            .reply("📭 Tidak ada permintaan masuk grup yang menunggu.")
            .await;
    }
    if sub == "list" {
        let mut txt = format!("📥 *Permintaan Masuk Grup* ({})\n\n", requests.len());
        let mut mentions = Vec::new();
        for (i, r) in requests.iter().enumerate() {
            let jid = r.jid.to_string();
            txt += &format!("{}. @{}\n", i + 1, jid_user(&jid));
            mentions.push(jid);
        }
        txt += &format!(
            "\n> `{}acc approve all` atau `{}acc reject all`",
            ctx.used_prefix, ctx.used_prefix
        );
        return setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, mentions).await;
    }
    // approve/reject: "all" atau daftar nomor "1|2|3".
    let selector = ctx.args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
    let targets: Vec<Jid> = if selector == "all" || selector.is_empty() {
        requests.iter().map(|r| r.jid.clone()).collect()
    } else {
        selector
            .split('|')
            .filter_map(|n| n.trim().parse::<usize>().ok())
            .filter(|i| *i >= 1 && *i <= requests.len())
            .map(|i| requests[i - 1].jid.clone())
            .collect()
    };
    if targets.is_empty() {
        return ctx
            .reply(format!(
                "❌ Nomor tidak valid. Lihat dulu `{}acc list`.",
                ctx.used_prefix
            ))
            .await;
    }
    let groups = ctx.client().groups();
    let result = if sub == "approve" {
        groups
            .approve_membership_requests(ctx.chat().clone(), &targets)
            .await
    } else {
        groups
            .reject_membership_requests(ctx.chat().clone(), &targets)
            .await
    };
    match result {
        Ok(responses) => {
            let ok = responses.iter().filter(|r| r.is_ok()).count();
            ctx.reply(format!(
                "✅ {} dari {} permintaan berhasil {}.",
                ok.max(if responses.is_empty() { targets.len() } else { 0 }),
                targets.len(),
                if sub == "approve" { "diterima" } else { "ditolak" }
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal memproses permintaan: {e}")).await,
    }
}

/// .pinchat (reply pesan) — pin 7 hari.
async fn pinchat_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let Some(q) = &ctx.m.quoted else {
        return ctx
            .reply(format!(
                "📌 Reply pesan yang mau di-pin dengan `{}pinchat`.",
                ctx.used_prefix
            ))
            .await;
    };
    let mut key = wa::MessageKey::default();
    key.remote_jid = Some(chat_str(ctx));
    key.from_me = Some(false);
    key.id = Some(q.id.clone());
    if !q.sender.is_empty() {
        key.participant = Some(q.sender.clone());
    }
    match ctx
        .client()
        .pin_message_raw(ctx.chat().clone(), key, PinDuration::Days7)
        .await
    {
        Ok(_) => ctx.reply("📌 Pesan berhasil di-pin (7 hari).").await,
        Err(e) => ctx.reply(format!("❌ Gagal pin pesan: {e}")).await,
    }
}

/// .clearchat — bersihkan chat grup di sisi bot (app-state clear).
async fn clearchat_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let _ = ctx.m.react("🗑️").await;
    match ctx
        .client()
        .chat_actions()
        .clear_chat_with_options(
            ctx.chat(),
            whatsapp_rust::ClearChatOptions::default(),
            None,
        )
        .await
    {
        Ok(()) => {
            let txt = format!(
                "✅ *CHAT DIBERSIHKAN*\n\n> Chat grup di wa bot telah dibersihkan oleh @{}",
                ctx.m.sender_number
            );
            setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![sender_jid(ctx)])
                .await
        }
        Err(e) => ctx
            .reply(format!(
                "❌ Chat belum bisa dibersihkan dari sisi bot: {e}"
            ))
            .await,
    }
}

// ---------------------------------------------------------------------------
// Info grup
// ---------------------------------------------------------------------------

fn meta_or_reply<'a>(
    meta: &'a Option<GroupMetadata>,
) -> Option<&'a GroupMetadata> {
    meta.as_ref()
}

async fn groupinfo_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let meta = fetch_meta(ctx).await;
    let Some(meta) = meta_or_reply(&meta) else {
        return ctx
            .reply("❌ Gagal mengambil info grup. Coba lagi sebentar lagi.")
            .await;
    };
    let admins = meta.participants.iter().filter(|p| p.is_admin()).count();
    let total = meta
        .participant_count
        .map(|c| c as usize)
        .unwrap_or(meta.participants.len());
    let creator = meta
        .creator_pn
        .as_ref()
        .or(meta.creator.as_ref())
        .map(|j| format!("@{}", j.user))
        .unwrap_or_else(|| "-".to_string());
    let created = meta
        .creation_time
        .map(|t| fmt_date_wib(t))
        .unwrap_or_else(|| "-".to_string());
    let desc = meta
        .description
        .clone()
        .unwrap_or_else(|| "Tidak ada deskripsi".to_string());
    let mut txt = format!(
        "👥 *INFO GRUP*\n\n> 📛 Nama: *{}*\n> 🆔 ID: `{}`\n> 👑 Pembuat: {creator}\n> 📅 Dibuat: {created} WIB\n> 👥 Member: *{total}* (admin {admins})\n> 🔒 Mode: {}\n> ✏️ Info grup: {}\n> 📝 Deskripsi:\n{desc}",
        meta.subject.clone().unwrap_or_else(|| "-".to_string()),
        meta.id,
        if meta.is_announcement {
            "hanya admin yang bisa chat"
        } else {
            "semua member bisa chat"
        },
        if meta.is_locked {
            "hanya admin yang bisa ubah"
        } else {
            "semua member bisa ubah"
        },
    );
    if meta.membership_approval {
        txt += "\n> 📥 Persetujuan admin untuk member baru: *ON*";
    }
    ctx.reply(txt).await
}

async fn listadmin_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let meta = fetch_meta(ctx).await;
    let Some(meta) = meta_or_reply(&meta) else {
        return ctx.reply("❌ Gagal mengambil daftar admin grup.").await;
    };
    let mut txt = format!(
        "👑 *Daftar Admin Grup*\n> {}\n\n",
        meta.subject.clone().unwrap_or_default()
    );
    let mut mentions = Vec::new();
    let mut n = 0;
    for p in &meta.participants {
        if !p.is_admin() {
            continue;
        }
        n += 1;
        let jid = p
            .phone_number
            .as_ref()
            .map(|j| j.to_string())
            .unwrap_or_else(|| p.jid.to_string());
        txt += &format!(
            "{n}. @{} {}\n",
            jid_user(&jid),
            if p.is_super_admin() {
                "(owner grup 👑)"
            } else {
                "(admin)"
            }
        );
        mentions.push(jid);
    }
    if n == 0 {
        return ctx.reply("📋 Tidak ada admin terdeteksi di grup ini.").await;
    }
    txt += &format!("\nTotal admin: *{n}* dari {} member", meta.participants.len());
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, mentions).await
}

async fn cekmember_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let meta = fetch_meta(ctx).await;
    let Some(meta) = meta_or_reply(&meta) else {
        return ctx.reply("❌ Gagal mengambil data member grup.").await;
    };
    let total = meta
        .participant_count
        .map(|c| c as usize)
        .unwrap_or(meta.participants.len());
    let admins = meta.participants.iter().filter(|p| p.is_admin()).count();
    let super_admins = meta
        .participants
        .iter()
        .filter(|p| p.is_super_admin())
        .count();
    ctx.reply(format!(
        "👥 *STATISTIK MEMBER*\n> {}\n\n> 👥 Total member: *{total}*\n> 👑 Owner grup: *{super_admins}*\n> 🛡️ Admin: *{admins}*\n> 🙋 Member biasa: *{}*",
        meta.subject.clone().unwrap_or_default(),
        total.saturating_sub(admins)
    ))
    .await
}

/// .cekidgc [link grup] — tanpa link: grup ini; dengan link: info
/// grup dari kode invite tanpa join.
async fn cekidgc_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let arg = ctx.text.trim();
    if arg.is_empty() {
        if !ctx.m.is_group {
            return ctx
                .reply(format!(
                    "❌ Masukkan link grupnya, atau pakai di dalam grup.\n> Contoh: `{}cekidgc https://chat.whatsapp.com/xxxx`",
                    ctx.used_prefix
                ))
                .await;
        }
        return groupinfo_cmd(ctx).await;
    }
    match ctx.client().groups().get_invite_info(arg).await {
        Ok(meta) => {
            let total = meta
                .participant_count
                .map(|c| c as usize)
                .unwrap_or(meta.participants.len());
            ctx.reply(format!(
                "👥 *INFO GRUP DARI LINK*\n\n> 📛 Nama: *{}*\n> 🆔 ID: `{}`\n> 👥 Member: *{total}*\n> 📝 Deskripsi:\n{}",
                meta.subject.clone().unwrap_or_else(|| "-".to_string()),
                meta.id,
                meta.description
                    .clone()
                    .unwrap_or_else(|| "Tidak ada deskripsi".to_string())
            ))
            .await
        }
        Err(e) => ctx
            .reply(format!(
                "❌ Link grup tidak valid atau sudah hangus: {e}"
            ))
            .await,
    }
}

/// .cekonline — whatsapp-rust tidak mengekspos presence member grup
/// ke plugin; pendekatan jujur: member yang aktif chat belakangan
/// ini dari statistik note_message.
async fn cekonline_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let cfg = group_cfg(ctx);
    let now = now_secs();
    let mut recent: Vec<(&String, &st::ChatStat)> = cfg
        .chat_stats
        .iter()
        .filter(|(_, s)| s.last_at > 0 && now.saturating_sub(s.last_at) <= 3600)
        .collect();
    recent.sort_by(|a, b| b.1.last_at.cmp(&a.1.last_at));
    if recent.is_empty() {
        return ctx
            .reply("🔍 *CEK ONLINE*\n\n> Belum ada member yang tercatat aktif chat 1 jam terakhir.\n> _WhatsApp tidak memberi status online member ke bot; ini dari aktivitas chat terakhir yang tercatat._")
            .await;
    }
    let mut txt = format!(
        "🔍 *MEMBER BARU AKTIF* (1 jam terakhir: {})\n\n",
        recent.len()
    );
    let mut mentions = Vec::new();
    for (jid, stat) in recent.iter().take(30) {
        let mins = now.saturating_sub(stat.last_at) / 60;
        txt += &format!(
            "🟢 @{} — {} lalu\n",
            jid_user(jid),
            if mins == 0 {
                "baru saja".to_string()
            } else {
                format!("{mins} menit")
            }
        );
        mentions.push((*jid).clone());
    }
    txt += "\n_Berdasarkan aktivitas chat terakhir, bukan status online WhatsApp._";
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, mentions).await
}

// ---------------------------------------------------------------------------
// Welcome / goodbye / intro / rules
// ---------------------------------------------------------------------------

pub const DEFAULT_INTRO: &str = "halo kak @user 🖐\n\nKenalan dulu yukk\n- Nama : \n- Umur : \n- Asal : \n- Hobi : \n- Status : \n\nSemoga betah yahh, di grup @group\n\n> Untuk Owner:\nganti intro bawaan dengan .setintro <text>";

pub const DEFAULT_RULES: &str = "📜 *ATURAN GRUP*\n\nSelamat datang di grup ini! Supaya suasana tetap nyaman dan kondusif untuk semua anggota, harap patuhi aturan-aturan berikut ini ya.\n\n🔹 *ETIKA BERKOMUNIKASI*\n\n- Gunakan *bahasa yang sopan* dan saling menghargai satu sama lain. Tidak ada toleransi untuk kata-kata kasar atau ujaran kebencian.\n- Dilarang melakukan *spam* pesan berulang-ulang, termasuk spam sticker, gambar, dan voice note secara berlebihan.\n- Dilarang menyebarkan *konten SARA, pornografi, dan kekerasan* dalam bentuk apapun.\n- Jangan *menghina, membully, atau mempermalukan* anggota grup lainnya.\n\n🔹 *KONTEN DAN LINK*\n\n- Dilarang *promosi* produk, jasa, atau akun media sosial tanpa izin admin grup.\n- Dilarang *menyebarkan link* apapun tanpa persetujuan admin, termasuk link grup WhatsApp lain.\n- Dilarang menyebarkan *berita hoax* atau informasi yang belum terverifikasi kebenarannya.\n- Dilarang mengirim *dokumen atau file mencurigakan* yang berpotensi mengandung virus.\n\n🔹 *PENGGUNAAN BOT*\n\n- Gunakan command bot *secukupnya*, jangan spam command berulang-ulang.\n- *Patuhi instruksi admin* grup kapan saja. Keputusan admin adalah final.\n- Jika ada masalah, sampaikan dengan baik-baik ke admin, bukan di grup.\n\n🔹 *KONSEKUENSI*\n\n- Pelanggaran ringan mendapat *peringatan (warning)* dari admin\n- Pelanggaran berat atau berulang akan di-*kick* dari grup\n- Admin berhak mengeluarkan member kapan saja tanpa pemberitahuan\n\n_Dengan bergabung di grup ini, kamu dianggap sudah menyetujui semua aturan di atas._";

/// Render placeholder welcome/goodbye/intro: {user} {number} {group}
/// {desc} {count} {owner} {date} {time} {day} {bot} {prefix} dan
/// varian @user/@group/@count/@date/@time/@desc/@botname (intro JS).
pub fn render_placeholders(
    template: &str,
    user_number: &str,
    group_name: &str,
    desc: &str,
    count: usize,
    bot_name: &str,
    prefix: &str,
) -> String {
    use chrono::Datelike;
    let now = now_wib();
    let day = match now.weekday() {
        chrono::Weekday::Mon => "Senin",
        chrono::Weekday::Tue => "Selasa",
        chrono::Weekday::Wed => "Rabu",
        chrono::Weekday::Thu => "Kamis",
        chrono::Weekday::Fri => "Jumat",
        chrono::Weekday::Sat => "Sabtu",
        chrono::Weekday::Sun => "Minggu",
    };
    let date = now.format("%d/%m/%Y").to_string();
    let time = now.format("%H:%M").to_string();
    template
        .replace("{user}", &format!("@{user_number}"))
        .replace("{number}", user_number)
        .replace("{group}", group_name)
        .replace("{desc}", desc)
        .replace("{count}", &count.to_string())
        .replace("{owner}", "-")
        .replace("{date}", &date)
        .replace("{time}", &time)
        .replace("{day}", day)
        .replace("{bot}", bot_name)
        .replace("{prefix}", prefix)
        .replace("@user", &format!("@{user_number}"))
        .replace("@group", group_name)
        .replace("@count", &count.to_string())
        .replace("@date", &date)
        .replace("@time", &time)
        .replace("@desc", desc)
        .replace("@botname", bot_name)
}

async fn setwelcome_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let text = ctx.text.trim();
    if text.is_empty() {
        // Simpel: tampilkan yang sekarang + contoh 1 baris.
        let cfg = group_cfg(ctx);
        let now = cfg
            .welcome_msg
            .as_deref()
            .unwrap_or("👋 Selamat datang {user} di grup! (bawaan)");
        return ctx
            .reply(format!(
                "👋 *Welcome sekarang:*\n{now}\n\nGanti: `{}setwelcome Halo {{user}}, selamat datang di {{group}}!`\nPlaceholder: {{user}} {{group}} {{count}} {{desc}} {{date}} {{time}}",
                ctx.used_prefix
            ))
            .await;
    }
    let chat = chat_str(ctx);
    st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        g.welcome_msg = Some(text.to_string());
        g.welcome_on = true;
    });
    // Sinkronkan toggle welcome lama (guard.rs) agar event grup jalan.
    ctx.state.set_group_setting(&chat, |s| s.welcome = true);
    ctx.reply(format!(
        "✅ Welcome disimpan & aktif:\n{text}\nReset: {}resetwelcome",
        ctx.used_prefix
    ))
    .await
}

async fn setgoodbye_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let text = ctx.text.trim();
    if text.is_empty() {
        let cfg = group_cfg(ctx);
        let now = cfg
            .goodbye_msg
            .as_deref()
            .unwrap_or("👋 {user} telah meninggalkan grup. Sampai jumpa! (bawaan)");
        return ctx
            .reply(format!(
                "👋 *Goodbye sekarang:*\n{now}\n\nGanti: `{}setgoodbye Sampai jumpa {{user}}!`\nPlaceholder: {{user}} {{group}} {{count}} {{desc}} {{date}} {{time}}",
                ctx.used_prefix
            ))
            .await;
    }
    let chat = chat_str(ctx);
    st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        g.goodbye_msg = Some(text.to_string());
        g.goodbye_on = true;
        g.goodbye_set = true;
    });
    ctx.reply(format!(
        "✅ Goodbye disimpan & aktif:\n{text}\nReset: {}resetgoodbye",
        ctx.used_prefix
    ))
    .await
}

/// .goodbye on/off (toggle; .welcome on/off sudah ada di manage.rs).
async fn goodbye_toggle_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let first = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let Some(value) = st::parse_on_off(&first) else {
        let cfg = group_cfg(ctx);
        return ctx
            .reply(format!(
                "👋 *Goodbye* saat ini: *{}*\nGunakan: `{}goodbye on/off`\n> Set pesan custom: `{}setgoodbye <teks>`",
                if cfg.goodbye_on { "ON ✅" } else { "OFF ❌" },
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        g.goodbye_on = value;
        g.goodbye_set = true;
    });
    ctx.reply(format!(
        "✅ 👋 Goodbye di grup ini sekarang *{}*.",
        if value { "ON" } else { "OFF" }
    ))
    .await
}

async fn reset_text_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let label = match ctx.command.as_str() {
        "resetwelcome" | "delwelcome" | "clearwelcome" => {
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).welcome_msg = None;
            });
            "Welcome"
        }
        "resetgoodbye" | "delgoodbye" | "cleargoodbye" => {
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).goodbye_msg = None;
            });
            "Goodbye"
        }
        "resetintro" | "introdel" | "delintro" | "deleteintro" => {
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).intro = None;
            });
            "Intro"
        }
        _ => {
            st::update(db_dir(ctx), |d| {
                d.group_mut(&chat).rules = None;
            });
            "Rules grup"
        }
    };
    ctx.reply(format!("✅ {label} berhasil di-reset ke default."))
        .await
}

async fn intro_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let cfg = group_cfg(ctx);
    let template = cfg.intro.as_deref().unwrap_or(DEFAULT_INTRO);
    let meta = fetch_meta(ctx).await;
    let (group_name, desc, count) = match &meta {
        Some(m) => (
            m.subject.clone().unwrap_or_else(|| "Grup".to_string()),
            m.description
                .clone()
                .unwrap_or_else(|| "Tidak ada deskripsi".to_string()),
            m.participants.len(),
        ),
        None => (
            if ctx.group_name.is_empty() {
                "Grup".to_string()
            } else {
                ctx.group_name.clone()
            },
            "Tidak ada deskripsi".to_string(),
            ctx.participants.len(),
        ),
    };
    let text = render_placeholders(
        template,
        &ctx.m.sender_number,
        &group_name,
        &desc,
        count,
        &ctx.state.config.name,
        &ctx.used_prefix,
    );
    setup::send_text_mentions(ctx.client(), ctx.chat(), &text, vec![sender_jid(ctx)]).await
}

async fn setintro_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let text = ctx.text.trim();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "📝 *SET INTRO*\n\n> Masukkan pesan intro!\n\n*Placeholder yang tersedia:*\n> @user - Nama pengguna\n> @group - Nama grup\n> @count - Jumlah member\n> @date - Tanggal hari ini\n> @time - Waktu sekarang\n> @desc - Deskripsi grup\n> @botname - Nama bot\n\n*Contoh:*\n> `{}setintro Selamat datang @user di grup @group! 👋`",
                ctx.used_prefix
            ))
            .await;
    }
    let chat = chat_str(ctx);
    st::update(db_dir(ctx), |d| {
        d.group_mut(&chat).intro = Some(text.to_string());
    });
    ctx.reply(format!(
        "✅ *INTRO DISAVE!*\nPesan intro grup berhasil diubah.\nKetik *{}intro* untuk melihat hasilnya.",
        ctx.used_prefix
    ))
    .await
}

async fn rules_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let cfg = group_cfg(ctx);
    let text = cfg.rules.as_deref().unwrap_or(DEFAULT_RULES);
    ctx.reply(text.to_string()).await
}

async fn setrules_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let text = ctx.text.trim();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "📝 *SET RULES GRUP*\n\n> Masukkan teks aturan grupnya.\n> Contoh: `{}setrulesgrup 1. Dilarang spam 2. Saling menghargai`\n> Lihat rules: `{}rulesgrup` | Reset: `{}resetrulesgrup`",
                ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    }
    let chat = chat_str(ctx);
    st::update(db_dir(ctx), |d| {
        d.group_mut(&chat).rules = Some(text.to_string());
    });
    ctx.reply(format!(
        "✅ Rules grup berhasil diubah.\nKetik *{}rulesgrup* untuk melihat hasilnya.",
        ctx.used_prefix
    ))
    .await
}

// ---------------------------------------------------------------------------
// Absen
// ---------------------------------------------------------------------------

async fn mulaiabsen_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let keterangan = {
        let t = ctx.text.trim();
        if t.is_empty() {
            "Absen Harian".to_string()
        } else {
            t.to_string()
        }
    };
    let created = st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        if g.absen.is_some() {
            return false;
        }
        g.absen = Some(st::AbsenSession {
            keterangan: keterangan.clone(),
            created_by: sender_jid(ctx),
            created_at: now_secs(),
            peserta: Vec::new(),
        });
        true
    });
    if !created {
        return ctx
            .reply(format!(
                "❌ *MASIH ADA ABSEN*\n\n> Masih ada sesi absen di grup ini!\n\n> Ketik *{}hapusabsen* untuk menghapus\n> atau *{}cekabsen* untuk melihat daftar",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    }
    let txt = format!(
        "📋 *ABSEN UDAH JALAN NIHH*\n\n「 📋 *INFO* 」\n📝 {keterangan}\n👑 Dibuat oleh: @{}\n👥 Peserta: 0\n\nUntuk kamu yang mau ikutan absen, silahkan ketik *{}absen*\nUntuk admin yang mau cek absen, silahkan ketik *{}cekabsen*\nUntuk admin yang mau hapus absen, silahkan ketik *{}hapusabsen*",
        ctx.m.sender_number, ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
    );
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![sender_jid(ctx)]).await
}

fn absen_list_text(ctx: &Ctx, session: &st::AbsenSession, header: &str) -> String {
    let date = now_wib().format("%d %B %Y").to_string();
    let list = if session.peserta.is_empty() {
        "   ✧ _Belum ada yang absen_".to_string()
    } else {
        session
            .peserta
            .iter()
            .enumerate()
            .map(|(i, jid)| format!("   ✧ {}. @{}", i + 1, jid_user(jid)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "{header}\nTUJUAN ABSEN: {}\n—–·「 📋 INFO LAIN 」\n   ✧ 📅 {date}\n   ✧ 👥 Total: {}\n├┈┈⬡「 📝 *DAFTAR HADIR* 」\n{list}\n\n\n> _Ketik *{}absen* untuk hadir_\n> _Ketik *{}cekabsen* untuk melihat daftar_",
        session.keterangan,
        session.peserta.len(),
        ctx.used_prefix,
        ctx.used_prefix
    )
}

async fn absen_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let me = sender_jid(ctx);
    enum AbsenResult {
        NoSession,
        Already,
        Joined(st::AbsenSession),
    }
    let result = st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        let Some(session) = &mut g.absen else {
            return AbsenResult::NoSession;
        };
        if session.peserta.contains(&me) {
            return AbsenResult::Already;
        }
        session.peserta.push(me.clone());
        AbsenResult::Joined(session.clone())
    });
    match result {
        AbsenResult::NoSession => ctx
            .reply(format!(
                "❌ *TIDAK ADA ABSEN*\n\n> Belum ada sesi absen di grup ini!\n\n> Admin dapat memulai dengan\n> *{}mulaiabsen [keterangan]*",
                ctx.used_prefix
            ))
            .await,
        AbsenResult::Already => ctx.reply("❌ Kamu sudah absen!").await,
        AbsenResult::Joined(session) => {
            let txt = absen_list_text(
                ctx,
                &session,
                &format!("✅ *MANTAP, @{} HADIRR*", ctx.m.sender_number),
            );
            setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, session.peserta).await
        }
    }
}

async fn cekabsen_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let cfg = group_cfg(ctx);
    let Some(session) = cfg.absen else {
        return ctx
            .reply(format!(
                "❌ *TIDAK ADA ABSEN*\n\n> Belum ada sesi absen di grup ini!\n\n> Admin dapat memulai dengan\n> *{}mulaiabsen [keterangan]*",
                ctx.used_prefix
            ))
            .await;
    };
    let mut mentions = session.peserta.clone();
    mentions.push(session.created_by.clone());
    let txt = format!(
        "{}\n   ✧ ⏰ Dimulai: {} WIB\n   ✧ 👑 Dibuat: @{}",
        absen_list_text(ctx, &session, "📋 *DAFTAR YANG UDAH ABSEN*"),
        fmt_date_wib(session.created_at),
        jid_user(&session.created_by)
    );
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, mentions).await
}

async fn hapusabsen_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let chat = chat_str(ctx);
    let removed = st::update(db_dir(ctx), |d| d.group_mut(&chat).absen.take());
    match removed {
        Some(session) => ctx
            .reply(format!(
                "✅ Sesi absen *{}* ditutup. Total hadir: *{}* peserta.",
                session.keterangan,
                session.peserta.len()
            ))
            .await,
        None => ctx
            .reply("❌ Tidak ada sesi absen yang berjalan di grup ini.")
            .await,
    }
}

// ---------------------------------------------------------------------------
// Warn
// ---------------------------------------------------------------------------

async fn warn_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let Some(target) = target_jid(ctx) else {
        return ctx
            .reply(format!(
                "⚠️ *CARA PAKAI*\n\n> Reply pesan user + `{}warn [alasan]`\n> Atau: `{}warn @user [alasan]`",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    // Alasan: teks tanpa mention "@628..." di awal.
    let reason = ctx
        .text
        .split_whitespace()
        .filter(|w| !w.starts_with('@'))
        .collect::<Vec<_>>()
        .join(" ");
    let reason = if reason.is_empty() {
        "Tidak ada alasan".to_string()
    } else {
        reason
    };
    let chat = chat_str(ctx);
    let (count, max) = st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        let count = g.add_warn(&target, &reason, &sender_jid(ctx), now_secs());
        (count, g.max_warnings)
    });
    let txt = format!(
        "⚠️ @{} mendapat peringatan *{count}/{max}*.\n> Alasan: {reason}{}",
        jid_user(&target),
        if count as u32 >= max {
            "\n🚫 Sudah mencapai batas maksimum warning!"
        } else {
            ""
        }
    );
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![target]).await
}

async fn listwarn_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let cfg = group_cfg(ctx);
    let max = cfg.max_warnings;
    if let Some(target) = target_jid(ctx) {
        let warnings = cfg.warnings.get(&target);
        match warnings {
            None => {
                let txt = format!("✅ @{} tidak memiliki warning.", jid_user(&target));
                setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![target]).await
            }
            Some(list) => {
                let mut txt = format!(
                    "⚠️ *WARNING @{}*\n\n> Total: *{}/{max}*\n\n",
                    jid_user(&target),
                    list.len()
                );
                for (i, w) in list.iter().enumerate() {
                    txt += &format!(
                        "*{}.* {}\n   └ _{}_\n",
                        i + 1,
                        w.reason,
                        fmt_date_wib(w.time)
                    );
                }
                setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![target]).await
            }
        }
    } else {
        let mut users: Vec<(&String, &Vec<st::WarnEntry>)> = cfg
            .warnings
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .collect();
        if users.is_empty() {
            return ctx
                .reply("✅ Tidak ada member dengan warning di grup ini.")
                .await;
        }
        users.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
        let mut txt = "⚠️ *DAFTAR WARNING*\n\n".to_string();
        let mut mentions = Vec::new();
        for (i, (user, list)) in users.iter().enumerate() {
            txt += &format!(
                "*{}.* @{} - *{}/{max}* warning\n",
                i + 1,
                jid_user(user),
                list.len()
            );
            mentions.push((*user).clone());
        }
        setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, mentions).await
    }
}

async fn resetwarn_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let Some(target) = target_jid(ctx) else {
        return ctx
            .reply(format!(
                "⚠️ *CARA PAKAI*\n\n> Reply pesan user + `{}resetwarn`\n> Atau: `{}resetwarn @user`",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    let chat = chat_str(ctx);
    let prev = st::update(db_dir(ctx), |d| d.group_mut(&chat).reset_warn(&target));
    let txt = if prev == 0 {
        format!("✅ @{} tidak memiliki warning.", jid_user(&target))
    } else {
        format!(
            "✅ Warning @{} berhasil di-reset (sebelumnya {prev} warning).",
            jid_user(&target)
        )
    };
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![target]).await
}

// ---------------------------------------------------------------------------
// Tag / hidetag
// ---------------------------------------------------------------------------

async fn tagme_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let txt = format!("🏷️ @{}", ctx.m.sender_number);
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![sender_jid(ctx)]).await
}

/// .ht/.htpremium/.hidetag2/.totag — mention semua member.
/// Teks dari argumen, atau teks pesan yang di-reply (.totag).
async fn hidetag_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_admin(ctx).await? {
        return Ok(());
    }
    let meta = fetch_meta(ctx).await;
    let mentions: Vec<String> = match &meta {
        Some(m) => participant_jids(m),
        None => ctx
            .participants
            .iter()
            .filter(|p| p.ends_with("@s.whatsapp.net"))
            .cloned()
            .collect(),
    };
    if mentions.is_empty() {
        return ctx
            .reply("❌ Tidak ada nomor telepon yang valid untuk di-mention!")
            .await;
    }
    let text = if !ctx.text.trim().is_empty() {
        ctx.text.clone()
    } else if let Some(q) = &ctx.m.quoted {
        if q.text.trim().is_empty() {
            "📢 *PENTING!* Perhatian untuk semua anggota grup.".to_string()
        } else {
            q.text.clone()
        }
    } else {
        "📢 *PENTING!* Perhatian untuk semua anggota grup.".to_string()
    };
    // Perintah tag-all eksplisit (.ht/.totag/dll): mention tersembunyi.
    setup::send_text_tagall(ctx.client(), ctx.chat(), &text, mentions).await
}

// ---------------------------------------------------------------------------
// Poll / giveaway / statistik / sewa
// ---------------------------------------------------------------------------

async fn poll_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let text = ctx.text.trim();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "⚠️ *VALIDASI GAGAL*\n\n> Format tidak valid!\n\n*Format:*\n> `{}poll pertanyaan | opsi1, opsi2`\n\n*Contoh:*\n> `{}poll Makan siang apa? | Nasi Goreng, Mie Ayam`\n\n*Opsi tambahan:*\n> `{}poll multi | pertanyaan | opsi1, opsi2, opsi3, dst`\n> (untuk pilihan ganda)",
                ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    }
    let mut parts: Vec<&str> = text.split('|').map(|p| p.trim()).collect();
    let mut multi = false;
    if parts.first().map(|p| p.to_lowercase()) == Some("multi".to_string()) {
        multi = true;
        parts.remove(0);
    }
    if parts.len() < 2 {
        return ctx
            .reply(format!(
                "⚠️ Format: `{}poll pertanyaan | opsi1, opsi2, ...`",
                ctx.used_prefix
            ))
            .await;
    }
    let question = parts[0];
    let options: Vec<String> = parts[1]
        .split(',')
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
        .collect();
    if options.len() < 2 {
        return ctx.reply("⚠️ Minimal 2 opsi pilihan!").await;
    }
    if options.len() > 12 {
        return ctx.reply("⚠️ Maksimal 12 opsi pilihan!").await;
    }
    if question.chars().count() > 255 {
        return ctx
            .reply("⚠️ Pertanyaan terlalu panjang!\n> Maksimal 255 karakter.")
            .await;
    }
    let selectable = if multi { options.len() as u32 } else { 1 };
    match ctx
        .client()
        .polls()
        .create(ctx.chat().clone(), question, &options, selectable)
        .await
    {
        Ok(_) => Ok(()),
        Err(e) => ctx.reply(format!("❌ Gagal membuat polling: {e}")).await,
    }
}

fn giveaway_id() -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut id = "GA-".to_string();
    for _ in 0..6 {
        id.push(CHARS[pick_idx(CHARS.len())] as char);
    }
    id
}

/// .giveawaycreate <judul> | <durasi> | <pemenang> [| hadiah]
/// .giveaway join <id> / .giveawaylist / .giveawaydelete <id> /
/// .giveawayreroll <id> / .giveaway end <id>
/// (JS memakai sesi tanya-jawab + tombol + cron; di sini satu
/// perintah langsung, pemenang diundi saat end/reroll atau saat
/// ada yang menjalankan .giveaway end setelah waktunya habis.)
async fn giveaway_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let cmd = ctx.command.as_str();
    let sub = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    if matches!(cmd, "giveawaycreate" | "gacreate" | "buatgiveaway") {
        if !need_admin(ctx).await? {
            return Ok(());
        }
        let parts: Vec<&str> = ctx.text.split('|').map(|p| p.trim()).collect();
        if parts.len() < 3 {
            return ctx
                .reply(format!(
                    "🎁 *GIVEAWAY CREATOR*\n\nFormat:\n`{}giveawaycreate nama | durasi | jumlah pemenang`\n\nContoh: `{}giveawaycreate Premium Account | 5m | 1`\nDurasi: 30s, 5m, 1h, 1d\nHadiah opsional: tambah `| nama hadiah` di akhir",
                    ctx.used_prefix, ctx.used_prefix
                ))
                .await;
        }
        let title = parts[0].to_string();
        let Some(duration) = st::parse_duration_secs(parts[1]) else {
            return ctx
                .reply("⚠️ Durasi tidak valid. Contoh: 30s, 5m, 1h, 1d.")
                .await;
        };
        let Ok(winners) = parts[2].parse::<u32>() else {
            return ctx.reply("⚠️ Jumlah pemenang harus angka.").await;
        };
        if winners < 1 {
            return ctx.reply("⚠️ Jumlah pemenang minimal 1.").await;
        }
        let prize = parts.get(3).map(|s| s.to_string()).unwrap_or_default();
        let id = giveaway_id();
        let end_at = now_secs() + duration;
        st::update(db_dir(ctx), |d| {
            d.giveaways.insert(
                id.clone(),
                st::Giveaway {
                    id: id.clone(),
                    chat: chat_str(ctx),
                    title: title.clone(),
                    prize: prize.clone(),
                    winners,
                    end_at,
                    participants: Vec::new(),
                    ended: false,
                    winner_list: Vec::new(),
                    created_by: sender_jid(ctx),
                },
            );
        });
        return ctx
            .reply(format!(
                "🎁 *GIVEAWAY DIMULAI!*\n\n   ✧ 🎁 {title}{}\n   ✧ 🆔 `{id}`\n   ✧ 👥 {winners} pemenang\n   ✧ ⏰ Berakhir: {} WIB\n\nIkutan: ketik `{}giveaway join {id}`",
                if prize.is_empty() {
                    String::new()
                } else {
                    format!("\n   ✧ 🏆 Hadiah: {prize}")
                },
                fmt_date_wib(end_at),
                ctx.used_prefix
            ))
            .await;
    }

    if matches!(cmd, "giveawaylist" | "galist" | "listgiveaway") {
        if !need_admin(ctx).await? {
            return Ok(());
        }
        let data = st::read(db_dir(ctx));
        if data.giveaways.is_empty() {
            return ctx.reply("📋 Tidak ada giveaway.").await;
        }
        let mut txt = "📋 *DAFTAR GIVEAWAY*\n\n".to_string();
        let active: Vec<&st::Giveaway> =
            data.giveaways.values().filter(|g| !g.ended).collect();
        let ended: Vec<&st::Giveaway> =
            data.giveaways.values().filter(|g| g.ended).collect();
        if !active.is_empty() {
            txt += "🟢 *Aktif:*\n";
            for g in &active {
                txt += &format!(
                    "   ✧ 🆔 `{}` — {} ({} peserta, berakhir {} WIB)\n",
                    g.id,
                    g.title,
                    g.participants.len(),
                    fmt_date_wib(g.end_at)
                );
            }
            txt += "\n";
        }
        if !ended.is_empty() {
            txt += "🔴 *Berakhir:*\n";
            for g in ended.iter().rev().take(5) {
                txt += &format!(
                    "   ✧ 🆔 `{}` — {} ({} pemenang)\n",
                    g.id,
                    g.title,
                    g.winner_list.len()
                );
            }
        }
        return ctx.reply(txt).await;
    }

    if matches!(cmd, "giveawaydelete" | "gadelete" | "hapusgiveaway") {
        if !need_admin(ctx).await? {
            return Ok(());
        }
        let Some(id) = ctx.args.first() else {
            return ctx
                .reply(format!("⚠️ Format: `{}{cmd} GA-XXXXXX`", ctx.used_prefix))
                .await;
        };
        let id = id.to_uppercase();
        let chat = chat_str(ctx);
        let removed = st::update(db_dir(ctx), |d| {
            if d.giveaways.get(&id).is_some_and(|g| g.chat == chat) {
                d.giveaways.remove(&id).is_some()
            } else {
                false
            }
        });
        return if removed {
            ctx.reply(format!("✅ Giveaway `{id}` berhasil dihapus!")).await
        } else {
            ctx.reply("⚠️ Giveaway tidak ditemukan!").await
        };
    }

    if matches!(cmd, "giveawayreroll" | "gareroll" | "ulangigiveaway")
        || sub == "end"
        || sub == "finish"
    {
        if !need_admin(ctx).await? {
            return Ok(());
        }
        let id_arg = if sub == "end" || sub == "finish" {
            ctx.args.get(1)
        } else {
            ctx.args.first()
        };
        let Some(id) = id_arg else {
            return ctx
                .reply(format!("⚠️ Format: `{}{cmd} GA-XXXXXX`", ctx.used_prefix))
                .await;
        };
        let id = id.to_uppercase();
        enum Roll {
            NotFound,
            NotEnded,
            NoParticipants,
            Done(st::Giveaway),
        }
        let reroll = matches!(cmd, "giveawayreroll" | "gareroll" | "ulangigiveaway");
        let chat = chat_str(ctx);
        let result = st::update(db_dir(ctx), |d| {
            let Some(g) = d.giveaways.get_mut(&id) else {
                return Roll::NotFound;
            };
            if g.chat != chat {
                return Roll::NotFound;
            }
            if reroll && !g.ended {
                return Roll::NotEnded;
            }
            if g.participants.is_empty() {
                return Roll::NoParticipants;
            }
            let count = (g.winners as usize).min(g.participants.len());
            g.winner_list = shuffled(&g.participants).into_iter().take(count).collect();
            g.ended = true;
            Roll::Done(g.clone())
        });
        return match result {
            Roll::NotFound => ctx.reply("⚠️ Giveaway tidak ditemukan!").await,
            Roll::NotEnded => ctx
                .reply("⚠️ Giveaway belum berakhir! Akhiri dulu dengan `.giveaway end <id>`.")
                .await,
            Roll::NoParticipants => ctx.reply("⚠️ Tidak ada peserta!").await,
            Roll::Done(g) => {
                let mut txt = format!(
                    "🎉 *PEMENANG GIVEAWAY*\n\n   ✧ 🎁 {}\n   ✧ 🆔 `{}`\n\n",
                    g.title, g.id
                );
                for (i, w) in g.winner_list.iter().enumerate() {
                    txt += &format!("{}. @{} 🏆\n", i + 1, jid_user(w));
                }
                txt += "\nSelamat kepada para pemenang! 🎊";
                setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, g.winner_list).await
            }
        };
    }

    // .giveaway join <id> / .giveaway (info)
    if sub == "join" {
        let Some(id) = ctx.args.get(1) else {
            return ctx
                .reply(format!(
                    "⚠️ Format: `{}giveaway join GA-XXXXXX`",
                    ctx.used_prefix
                ))
                .await;
        };
        let id = id.to_uppercase();
        let me = sender_jid(ctx);
        enum Join {
            NotFound,
            Ended,
            Already,
            Joined(usize),
        }
        let chat = chat_str(ctx);
        let result = st::update(db_dir(ctx), |d| {
            let Some(g) = d.giveaways.get_mut(&id) else {
                return Join::NotFound;
            };
            if g.chat != chat {
                return Join::NotFound;
            }
            if g.ended {
                return Join::Ended;
            }
            if g.participants.contains(&me) {
                return Join::Already;
            }
            g.participants.push(me.clone());
            Join::Joined(g.participants.len())
        });
        return match result {
            Join::NotFound => ctx.reply("⚠️ Giveaway tidak ditemukan!").await,
            Join::Ended => ctx.reply("⚠️ Giveaway sudah berakhir!").await,
            Join::Already => ctx.reply("⚠️ Kamu sudah join!").await,
            Join::Joined(n) => {
                let _ = ctx.m.react("✅").await;
                let txt = format!(
                    "✅ @{} berhasil join giveaway! ({n} peserta)",
                    ctx.m.sender_number
                );
                setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, vec![me]).await
            }
        };
    }

    ctx.reply(format!(
        "🎁 *GIVEAWAY*\n\n> `{}giveawaycreate nama | durasi | pemenang` (admin)\n> `{}giveaway join GA-XXXXXX`\n> `{}giveawaylist` (admin)\n> `{}giveaway end GA-XXXXXX` (admin)\n> `{}giveawayreroll GA-XXXXXX` (admin)\n> `{}giveawaydelete GA-XXXXXX` (admin)",
        ctx.used_prefix, ctx.used_prefix, ctx.used_prefix,
        ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
    ))
    .await
}

async fn topchat_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let cfg = group_cfg(ctx);
    let limit = if matches!(ctx.command.as_str(), "tam" | "topactive" | "topmember") {
        ctx.args
            .first()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(10)
            .clamp(1, 50)
    } else {
        usize::MAX
    };
    let rows = cfg.top_chat(limit);
    if rows.is_empty() {
        return ctx
            .reply("📊 *CHAT STATISTICS*\n\n> Belum ada data chat di grup ini.\n> Data akan tercatat otomatis setelah member aktif chat.")
            .await;
    }
    let mut txt = "📊 *TOTAL CHAT*\nBerikut ini adalah jumlah pesan yang dikirim oleh member di grup ini:\n\n".to_string();
    let mut mentions = Vec::new();
    let mut total = 0u64;
    for (i, (jid, stat)) in rows.iter().enumerate() {
        let medal = match i {
            0 => "🥇",
            1 => "🥈",
            2 => "🥉",
            _ => "▸",
        };
        txt += &format!("{medal} @{} — *{}* pesan\n", jid_user(jid), stat.count);
        mentions.push((*jid).clone());
        total += stat.count;
    }
    txt += &format!("\n*Total Pesan: {total}*");
    setup::send_text_mentions(ctx.client(), ctx.chat(), &txt, mentions).await
}

async fn checksewa_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let data = st::read(db_dir(ctx));
    if !data.sewa_enabled {
        return ctx
            .reply("ℹ️ Sistem sewa tidak aktif\n\nBot ini bisa digunakan di semua grup.")
            .await;
    }
    let cfg = data.group(&chat_str(ctx));
    let Some(sewa) = cfg.sewa else {
        return ctx
            .reply("❌ Grup ini tidak terdaftar dalam sistem sewa\n\nHubungi owner bot untuk info sewa.")
            .await;
    };
    let name = if sewa.name.is_empty() {
        ctx.group_name.clone()
    } else {
        sewa.name.clone()
    };
    let added = if sewa.added_at > 0 {
        fmt_date_wib(sewa.added_at)
    } else {
        "-".to_string()
    };
    if sewa.lifetime {
        let _ = ctx.m.react("♾️").await;
        return ctx
            .reply(format!(
                "♾️ *STATUS SEWA*\n\nGrup: *{name}*\nStatus: *Permanent* ♾️\nTerdaftar sejak: *{added}*\n\nBot akan aktif selamanya di grup ini."
            ))
            .await;
    }
    let (countdown, expired) = st::sewa_countdown(sewa.expired_at, now_secs());
    if expired {
        return ctx
            .reply(format!(
                "❌ *SEWA EXPIRED*\n\nGrup: *{name}*\nBerakhir: *{} WIB*\n\nHubungi owner bot untuk perpanjang sewa.",
                fmt_date_wib(sewa.expired_at)
            ))
            .await;
    }
    let almost = sewa.expired_at.saturating_sub(now_secs()) <= 3 * 86400;
    let _ = ctx.m.react(if almost { "⚠️" } else { "⏱️" }).await;
    ctx.reply(format!(
        "⏱️ *STATUS SEWA*\n\nGrup: *{name}*\nSisa waktu: *{countdown}*\nBerakhir: *{} WIB*\nTerdaftar sejak: *{added}*{}",
        fmt_date_wib(sewa.expired_at),
        if almost {
            "\n\n⚠️ Sewa hampir habis, segera perpanjang ke owner bot."
        } else {
            ""
        }
    ))
    .await
}

// ---------------------------------------------------------------------------
// Pengingat makan/tidur
// ---------------------------------------------------------------------------

async fn reminder_cmd(ctx: &Ctx, kind: &str) -> anyhow::Result<()> {
    let (label, emoji) = if kind == "makan" {
        ("PENGINGAT MAKAN", "🍽️")
    } else {
        ("PENGINGAT TIDUR", "😴")
    };
    let key = format!("{}|{}", chat_str(ctx), sender_jid(ctx));
    let sub = ctx
        .args
        .first()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let existing = {
        let data = st::read(db_dir(ctx));
        if kind == "makan" {
            data.notif_makan.get(&key).cloned()
        } else {
            data.notif_tidur.get(&key).cloned()
        }
    };
    if !matches!(sub.as_str(), "on" | "off" | "edit") {
        let status = match &existing {
            Some(r) if r.enabled => "✅ Aktif",
            Some(_) => "❌ Nonaktif",
            None => "⚪ Belum diatur",
        };
        let mut txt = format!("{emoji} *{label}*\n\n📌 *Status:* {status}\n");
        if let Some(r) = &existing {
            txt += &format!(
                "⏰ *Jadwal:* {}\n",
                r.jadwal
                    .iter()
                    .map(|j| format!("*{j}* WIB"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if !r.menu.is_empty() {
                txt += &format!("🍴 *Menu:* _{}_\n", r.menu);
            }
        }
        txt += &format!(
            "\n*📋 Cara Pakai:*\n> `{}notif{kind} on 07.00,12.00,19.00`\n> `{}notif{kind} edit 08.00,13.00`\n> `{}notif{kind} off`\n\n> 💡 _Jam bisa pakai titik atau titik dua (07.00 / 07:00)_",
            ctx.used_prefix, ctx.used_prefix, ctx.used_prefix
        );
        return ctx.reply(txt).await;
    }
    if sub == "off" {
        if existing.is_none() {
            return ctx
                .reply(format!("❌ *Belum ada {label}* yang aktif di chat ini"))
                .await;
        }
        st::update(db_dir(ctx), |d| {
            let map = if kind == "makan" {
                &mut d.notif_makan
            } else {
                &mut d.notif_tidur
            };
            if let Some(r) = map.get_mut(&key) {
                r.enabled = false;
            }
        });
        return ctx
            .reply(format!(
                "✅ *{label} dinonaktifkan* 🔕\n\n> Ketik `{}notif{kind} on` untuk mengaktifkan kembali",
                ctx.used_prefix
            ))
            .await;
    }
    // on / edit
    if sub == "on" && ctx.args.len() == 1 {
        match &existing {
            Some(r) if r.enabled => {
                return ctx
                    .reply(format!(
                        "⚠️ *{label} sudah aktif!*\n\n⏰ Jadwal: {} WIB\n\n> Gunakan `{}notif{kind} edit` untuk mengubah jadwal",
                        r.jadwal.join(", "),
                        ctx.used_prefix
                    ))
                    .await
            }
            Some(r) => {
                let jadwal = r.jadwal.clone();
                st::update(db_dir(ctx), |d| {
                    let map = if kind == "makan" {
                        &mut d.notif_makan
                    } else {
                        &mut d.notif_tidur
                    };
                    if let Some(rem) = map.get_mut(&key) {
                        rem.enabled = true;
                    }
                });
                return ctx
                    .reply(format!(
                        "✅ *{label} diaktifkan kembali!* 🔔\n\n⏰ Jadwal: {} WIB",
                        jadwal.join(", ")
                    ))
                    .await;
            }
            None => {}
        }
    }
    let Some(time_input) = ctx.args.get(1) else {
        return ctx
            .reply(format!(
                "❌ *Masukkan jadwal!*\n\n> Contoh: `{}notif{kind} on 07.00,12.00,19.00`",
                ctx.used_prefix
            ))
            .await;
    };
    let jadwal = st::parse_jadwal_list(time_input);
    if jadwal.is_empty() {
        return ctx
            .reply(format!(
                "❌ Format jam tidak valid.\n> Contoh: `{}notif{kind} on 07.00,12.00,19.00`",
                ctx.used_prefix
            ))
            .await;
    }
    let menu = ctx.args[2..].join(" ");
    st::update(db_dir(ctx), |d| {
        let map = if kind == "makan" {
            &mut d.notif_makan
        } else {
            &mut d.notif_tidur
        };
        map.insert(
            key.clone(),
            st::Reminder {
                enabled: true,
                jadwal: jadwal.clone(),
                menu: menu.clone(),
            },
        );
    });
    ctx.reply(format!(
        "✅ *{label} diatur!* 🔔\n\n⏰ Jadwal: {} WIB{}",
        jadwal.join(", "),
        if menu.is_empty() {
            String::new()
        } else {
            format!("\n🍴 Menu: _{menu}_")
        }
    ))
    .await
}

// ---------------------------------------------------------------------------
// Sticker command / openvo
// ---------------------------------------------------------------------------

/// Hash fileSha256 sticker (hex) dari sebuah pesan, bila sticker.
pub fn sticker_hash(msg: &wa::Message) -> Option<String> {
    let base = msg.get_base_message();
    let sticker = base.sticker_message.as_option()?;
    let sha = sticker.file_sha256.as_ref()?;
    Some(sha.iter().map(|b| format!("{b:02x}")).collect())
}

async fn addcmdsticker_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(command_name) = ctx.args.first() else {
        let data = st::read(db_dir(ctx));
        let mut txt = format!(
            "🖼️ *STICKER TO COMMAND*\n\n> Reply sticker + ketik command yang ingin dijadikan shortcut.\n\n*Contoh:*\n> Reply sticker, lalu ketik:\n> `{}addcmdsticker menu`\n",
            ctx.used_prefix
        );
        if !data.sticker_cmds.is_empty() {
            txt += "\n—–·「 📋 *AKTIF* 」\n";
            for cmd in data.sticker_cmds.values().take(10) {
                txt += &format!("   ✧ 🖼️ → `{cmd}`\n");
            }
            if data.sticker_cmds.len() > 10 {
                txt += &format!("   ✧ ... dan {} lainnya\n", data.sticker_cmds.len() - 10);
            }
        }
        return ctx.reply(txt).await;
    };
    if !ctx.is_owner && !(ctx.m.is_group && ctx.is_admin) {
        return ctx
            .reply("❌ Hanya admin grup atau owner yang bisa mengubah sticker command!")
            .await;
    }
    let Some(q) = &ctx.m.quoted else {
        return ctx.reply("⚠️ *Reply sticker* yang ingin dijadikan command!").await;
    };
    let Some(hash) = sticker_hash(&q.message) else {
        return ctx.reply("⚠️ Pesan yang di-reply bukan *sticker*!").await;
    };
    let clean = command_name.to_lowercase().trim_start_matches('.').to_string();
    st::update(db_dir(ctx), |d| {
        d.sticker_cmds.insert(hash, clean.clone());
    });
    let _ = ctx.m.react("✅").await;
    ctx.reply(format!(
        "✅ *STICKER COMMAND DITAMBAHKAN*\n\n> 🖼️ Sticker → `.{clean}`\n\n_Kirim sticker tersebut untuk menjalankan command!_"
    ))
    .await
}

async fn delstickercmd_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.is_owner && !(ctx.m.is_group && ctx.is_admin) {
        return ctx
            .reply("❌ Hanya admin grup atau owner yang bisa mengubah sticker command!")
            .await;
    }
    // Hapus via reply sticker, atau via nama command.
    if let Some(q) = &ctx.m.quoted {
        if let Some(hash) = sticker_hash(&q.message) {
            let removed = st::update(db_dir(ctx), |d| d.sticker_cmds.remove(&hash));
            return match removed {
                Some(cmd) => {
                    ctx.reply(format!("✅ Sticker command `.{cmd}` berhasil dihapus."))
                        .await
                }
                None => ctx.reply("❌ Sticker itu bukan shortcut command.").await,
            };
        }
    }
    let Some(command_name) = ctx.args.first() else {
        return ctx
            .reply(format!(
                "⚠️ Reply sticker-nya, atau `{}delstickercmd <command>`.",
                ctx.used_prefix
            ))
            .await;
    };
    let clean = command_name.to_lowercase().trim_start_matches('.').to_string();
    let removed = st::update(db_dir(ctx), |d| {
        let before = d.sticker_cmds.len();
        d.sticker_cmds.retain(|_, c| c != &clean);
        d.sticker_cmds.len() != before
    });
    if removed {
        ctx.reply(format!("✅ Sticker command `.{clean}` berhasil dihapus."))
            .await
    } else {
        ctx.reply(format!("❌ Sticker command `.{clean}` tidak ditemukan."))
            .await
    }
}

/// .openvo — buka pesan sekali lihat yang di-reply (jalur sama
/// dengan .rvo: cache pesan asli di state).
async fn openvo_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(q) = &ctx.m.quoted else {
        return ctx
            .reply(format!(
                "❌ *GAGAL*\n\n> Balas pesan 1x lihat dengan perintah ini!\n> Gunakan: `{}openvo` (reply pesan 1x lihat)",
                ctx.used_prefix
            ))
            .await;
    };
    let chat = chat_str(ctx);
    let cached = ctx.state.peek_cached_message(&chat, &q.id);
    let source = match &cached {
        Some(c) => c.message.clone(),
        None => q.message.clone(),
    };
    if !source.is_view_once() && cached.is_none() {
        return ctx
            .reply("❌ Pesan yang di-reply bukan pesan sekali lihat (atau sudah tidak ter-cache).")
            .await;
    }
    let mime = setup::media_mimetype(&source);
    let bytes = match setup::download_media(ctx.client(), &source).await {
        Ok(b) => b,
        Err(e) => {
            return ctx
                .reply(format!("❌ Gagal membuka pesan sekali lihat: {e}"))
                .await
        }
    };
    let caption = {
        let cap = source.get_base_message().get_caption().unwrap_or("").trim();
        if cap.is_empty() {
            None
        } else {
            Some(cap.to_string())
        }
    };
    if mime.starts_with("image/") {
        setup::send_image(ctx.client(), ctx.chat(), bytes, caption.as_deref()).await
    } else if mime.starts_with("video/") {
        setup::send_video(ctx.client(), ctx.chat(), bytes, caption.as_deref(), false).await
    } else if mime.starts_with("audio/") {
        setup::send_audio(ctx.client(), ctx.chat(), bytes, true).await
    } else {
        setup::send_document(
            ctx.client(),
            ctx.chat(),
            bytes,
            "viewonce",
            if mime.is_empty() {
                "application/octet-stream"
            } else {
                &mime
            },
            caption.as_deref(),
        )
        .await
    }
}

// ---------------------------------------------------------------------------
// Hook penegakan untuk koordinator (jalur pesan masuk)
// ---------------------------------------------------------------------------

/// Kata toxic bawaan (subset umum; daftar custom per grup dari
/// .addtoxic ditambahkan di atasnya).
const DEFAULT_TOXIC: &[&str] = &[
    "anjing", "anjg", "bangsat", "kontol", "memek", "ngentot", "jancok",
    "jancuk", "dancok", "bajingan", "tolol", "goblok", "blok", "idiot",
    "bego", "kampret", "keparat", "sialan", "brengsek", "perek", "lonte",
    "asu", "cok", "cuk", "tai", "babi", "monyet", "pepek", "pler",
    "pantek", "kimak", "bangsad", "bgst", "kntl", "mmk",
];

/// Normalisasi satu token untuk pencocokan toxic: huruf kecil,
/// leetspeak umum (4nj1ng, k0ntol, b4ngs@t), dan huruf berulang
/// diringkas (anjiiing -> anjing). Pemisah di dalam kata
/// (a.n.j.i.n.g) dibuang oleh pemanggil lewat tokenisasi longgar.
fn normalize_toxic_token(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        let c = match c.to_ascii_lowercase() {
            '0' => 'o',
            '1' | '!' => 'i',
            '3' => 'e',
            '4' | '@' => 'a',
            '5' | '$' => 's',
            '7' => 't',
            other => other,
        };
        if c.is_alphanumeric() && out.chars().last() != Some(c) {
            out.push(c);
        }
    }
    out
}

/// Token-token ternormalisasi dari teks. Selain token utuh,
/// rangkaian token 1 huruf berurutan digabung (a n j i n g /
/// a.n.j.i.n.g) supaya selipan pemisah tidak lolos.
fn toxic_tokens(text: &str) -> Vec<String> {
    let raw: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric() && !"@$!".contains(c))
        // Simbol leet hanya berarti di tengah kata; di ujung itu
        // tanda baca biasa ("BANGSAT!" bukan "bangsati").
        .map(|t| t.trim_matches(|c| "@$!".contains(c)))
        .filter(|t| !t.is_empty())
        .map(normalize_toxic_token)
        .filter(|t| !t.is_empty())
        .collect();
    let mut out = raw.clone();
    let mut run = String::new();
    for tok in &raw {
        if tok.chars().count() == 1 {
            run.push_str(tok);
        } else {
            if run.chars().count() >= 3 {
                out.push(normalize_toxic_token(&run));
            }
            run.clear();
        }
    }
    if run.chars().count() >= 3 {
        out.push(normalize_toxic_token(&run));
    }
    out
}

/// True bila teks mengandung kata toxic bawaan atau custom.
/// Pencocokan per token utuh (bukan substring) supaya kata sah
/// yang mengandung potongan toxic (mis. "tahu", "masuk") aman.
/// Kata custom multi-kata dicocokkan sebagai rangkaian token.
pub fn toxic_hit(text: &str, custom: &[String]) -> bool {
    let tokens = toxic_tokens(text);
    if tokens.is_empty() {
        return false;
    }
    let hit_word = |word: &str| {
        let wt = toxic_tokens(word);
        !wt.is_empty()
            && wt.len() <= tokens.len()
            && tokens.windows(wt.len()).any(|w| w == wt.as_slice())
    };
    DEFAULT_TOXIC.iter().any(|w| hit_word(w))
        || custom.iter().any(|w| hit_word(w))
}

/// Teks peringatan antitoxic. Aturan Renzy: hapus saja tiap
/// kata toxic + peringatan singkat, tanpa hitungan dan tanpa
/// kick — berapa kali pun pelanggarannya.
fn toxic_warn_text(who: &str, deleted: bool) -> String {
    if deleted {
        format!("⚠️ @{who} berkata kasar, pesanmu dihapus.")
    } else {
        format!(
            "⚠️ @{who} berkata kasar.\n(Bot belum admin, pesan belum bisa dihapus.)"
        )
    }
}

/// True bila grup punya penegakan anti* aktif sehingga jalur pesan
/// masuk wajib mengambil metadata grup (bot_admin/is_admin).
/// Tanpa ini pesan toxic biasa (bukan command) tidak pernah
/// terhapus karena bot_admin selalu false.
pub fn enforcement_needs_meta(database_dir: &str, chat: &str) -> bool {
    let cfg = st::read(database_dir).group(chat);
    cfg.antitoxic
        || cfg.antilinkall
        || cfg.antilinkgc
        || !cfg.antilink_patterns.is_empty()
        || cfg.antijudol
        || cfg.antiphising
        || cfg.anticustom
        || cfg.antispam
        || cfg.antibot
        || cfg.antimedia
        || cfg.antidocument
        || cfg.antisticker
        || cfg.antiswgc
        || cfg.antitagsw
        || cfg.slowmode_on
        || cfg.mute_gc
        || cfg.banned
        || !cfg.muted_members.is_empty()
}

const JUDOL_KEYWORDS: &[&str] = &[
    "slot gacor", "gacor", "maxwin", "scatter", "rtp slot", "judi online",
    "judol", "togel", "casino", "poker online", "situs slot", "link slot",
    "daftar slot", "bonus new member", "depo", "withdraw", "zeus", "pragmatic",
    "pg soft", "habanero", "joker123", "sbobet", "betting", "taruhan bola",
];

const PHISING_KEYWORDS: &[&str] = &[
    "klaim hadiah", "menang undian", "hadiah gratis", "pulsa gratis",
    "kuota gratis", "verifikasi akun", "akun anda akan diblokir",
    "klik link berikut", "bit.ly", "tinyurl", "s.id", "cutt.ly",
    "free fire gratis", "diamond gratis", "dana kaget", "ovo gratis",
    "gopay gratis", "saldo gratis", "login untuk klaim",
];

const LINK_TLDS: &[&str] = &[
    ".com", ".net", ".org", ".io", ".id", ".co", ".xyz", ".site", ".online",
    ".info", ".me", ".gg", ".link", ".top", ".vip", ".live", ".club",
    ".store", ".shop", ".fun", ".click", ".buzz", ".pro", ".asia", ".ly", ".gl", ".be", ".to", ".cc", ".tv",
];

/// Deteksi link umum (antilinkall): protokol, www., domain+TLD,
/// shortlink.
pub fn contains_any_link(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.contains("http://") || lower.contains("https://") || lower.contains("www.") {
        return true;
    }
    for token in lower.split_whitespace() {
        let token = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '/');
        if token.contains('.') && LINK_TLDS.iter().any(|tld| {
            token.contains(&format!("{tld}/")) || token.ends_with(tld)
        }) {
            // Hindari false positive angka desimal "1.5" dsb:
            // harus ada huruf sebelum titik.
            let before_dot = token.split('.').next().unwrap_or("");
            if before_dot.chars().any(|c| c.is_alphabetic()) && before_dot.len() >= 2 {
                return true;
            }
        }
    }
    false
}

/// Deteksi link WhatsApp (antilinkgc): grup, saluran, wa.me.
pub fn contains_wa_link(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("chat.whatsapp.com/")
        || lower.contains("whatsapp.com/channel/")
        || lower.contains("wa.me/")
        || lower.contains("api.whatsapp.com/")
}

fn contains_keyword(text_lower: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|k| text_lower.contains(k))
}

/// Catat pesan grup: statistik chat + cap waktu slowmode/antispam.
/// Koordinator memanggil ini untuk tiap pesan grup masuk.
pub fn note_message(ctx: &Ctx) {
    if !ctx.m.is_group || ctx.m.from_me {
        return;
    }
    let chat = chat_str(ctx);
    let me = sender_jid(ctx);
    let name = ctx.m.push_name.clone();
    let now = now_secs();
    let ms = now_ms();
    st::update(db_dir(ctx), |d| {
        let g = d.group_mut(&chat);
        g.note_chat(&me, &name, now);
        // Cap waktu hanya disimpan bila slowmode/antispam aktif,
        // agar file tidak membengkak di grup biasa.
        if g.slowmode_on || g.antispam {
            g.last_msg_ms.insert(me, ms);
        }
    });
}

/// Gate cepat untuk dispatch koordinator.
pub fn is_banned_chat(database_dir: &str, chat: &str) -> bool {
    st::read(database_dir).group(chat).banned
}

pub fn public_override(database_dir: &str, chat: &str) -> Option<bool> {
    st::read(database_dir).group(chat).public_override
}

pub fn bot_mode(database_dir: &str, chat: &str) -> String {
    st::read(database_dir).group(chat).bot_mode
}

pub fn game_enabled(database_dir: &str, chat: &str) -> bool {
    st::read(database_dir).group(chat).game_on
}

pub fn rpg_enabled(database_dir: &str, chat: &str) -> bool {
    st::read(database_dir).group(chat).rpg_on
}

pub fn anticulik_enabled(database_dir: &str) -> bool {
    st::read(database_dir).anticulik
}

/// Command shortcut dari sticker masuk (.addcmdsticker).
pub fn sticker_command(database_dir: &str, msg: &wa::Message) -> Option<String> {
    let hash = sticker_hash(msg)?;
    st::read(database_dir).sticker_cmds.get(&hash).cloned()
}

/// Konfigurasi welcome/goodbye satu grup untuk guard.rs
/// (event member masuk/keluar).
pub struct WelcomeCfg {
    /// Template custom welcome (None = teks bawaan guard).
    pub welcome_msg: Option<String>,
    /// Template custom goodbye (None = teks bawaan guard).
    pub goodbye_msg: Option<String>,
    pub goodbye_on: bool,
    /// Admin pernah mengatur goodbye eksplisit; bila false,
    /// goodbye mengikuti toggle .welcome lama.
    pub goodbye_set: bool,
}

pub fn welcome_cfg(database_dir: &str, chat: &str) -> WelcomeCfg {
    let cfg = st::read(database_dir).group(chat);
    WelcomeCfg {
        welcome_msg: if cfg.welcome_on { cfg.welcome_msg } else { None },
        goodbye_msg: cfg.goodbye_msg,
        goodbye_on: cfg.goodbye_on,
        goodbye_set: cfg.goodbye_set,
    }
}

/// Grup yang jadwal buka/tutupnya jatuh tempo pada "HH:MM" WIB:
/// (chat JID, announce) — announce=true berarti tutup grup.
pub fn jadwal_due(database_dir: &str, hhmm: &str) -> Vec<(String, bool)> {
    let data = st::read(database_dir);
    let mut out = Vec::new();
    for (chat, cfg) in &data.groups {
        if cfg.schedule_open.as_deref() == Some(hhmm) {
            out.push((chat.clone(), false));
        }
        if cfg.schedule_close.as_deref() == Some(hhmm) {
            out.push((chat.clone(), true));
        }
    }
    out
}

/// Pengingat yang jatuh tempo pada "HH:MM" WIB:
/// (chat, sender JID, jenis "makan"/"tidur", menu).
pub fn reminders_due(
    database_dir: &str,
    hhmm: &str,
) -> Vec<(String, String, &'static str, String)> {
    let data = st::read(database_dir);
    let mut out = Vec::new();
    for (key, rem) in &data.notif_makan {
        if rem.enabled && rem.jadwal.iter().any(|j| j == hhmm) {
            if let Some((chat, sender)) = key.split_once('|') {
                out.push((chat.to_string(), sender.to_string(), "makan", rem.menu.clone()));
            }
        }
    }
    for (key, rem) in &data.notif_tidur {
        if rem.enabled && rem.jadwal.iter().any(|j| j == hhmm) {
            if let Some((chat, sender)) = key.split_once('|') {
                out.push((chat.to_string(), sender.to_string(), "tidur", rem.menu.clone()));
            }
        }
    }
    out
}

/// Bentuk JID alternatif pengirim (PN bila pengirim LID dan
/// pemetaannya diketahui dari metadata, atau sebaliknya).
/// Di grup ber-addressing LID, revoke/kick dengan bentuk yang
/// salah bisa ditolak server diam-diam.
fn sender_jid_alt(ctx: &Ctx) -> Option<Jid> {
    let user = ctx.m.sender.user.to_string();
    if ctx.m.sender.server.is_lid_family() {
        let pn = ctx
            .lid_pn
            .iter()
            .find(|(lid, _)| lid == &user)
            .map(|(_, pn)| pn.clone())
            .or_else(|| {
                (!ctx.m.sender_number.is_empty()).then(|| ctx.m.sender_number.clone())
            })?;
        format!("{pn}@s.whatsapp.net").parse::<Jid>().ok()
    } else {
        let lid = ctx
            .lid_pn
            .iter()
            .find(|(_, pn)| pn == &user)
            .map(|(lid, _)| lid.clone())?;
        format!("{lid}@lid").parse::<Jid>().ok()
    }
}

/// Hapus pesan pelanggar (admin revoke) bila bot admin.
/// Return true bila revoke terkirim. Error dicatat ke log —
/// sebelumnya ditelan sehingga kegagalan tidak terlihat sama
/// sekali dari luar.
async fn delete_message(ctx: &Ctx) -> bool {
    if !ctx.bot_admin {
        eprintln!(
            "[enforce] delete dilewati: bot bukan admin chat={} sender={}",
            chat_str(ctx),
            ctx.m.sender
        );
        return false;
    }
    let mut candidates = vec![ctx.m.sender.clone()];
    if let Some(alt) = sender_jid_alt(ctx) {
        candidates.push(alt);
    }
    for original_sender in candidates {
        match ctx
            .client()
            .revoke_message_raw(
                ctx.chat().clone(),
                ctx.m.id.clone(),
                RevokeType::Admin {
                    original_sender: original_sender.clone(),
                },
            )
            .await
        {
            Ok(_) => return true,
            Err(e) => eprintln!(
                "[enforce] revoke gagal chat={} id={} original_sender={original_sender}: {e}",
                chat_str(ctx),
                ctx.m.id
            ),
        }
    }
    false
}

/// Kick pengirim bila bot admin. Return true bila WhatsApp
/// menerima pengeluaran peserta. Error dicatat ke log.
async fn kick_sender(ctx: &Ctx) -> bool {
    if !ctx.bot_admin {
        eprintln!(
            "[enforce] kick dilewati: bot bukan admin chat={} sender={}",
            chat_str(ctx),
            ctx.m.sender
        );
        return false;
    }
    let mut candidates = vec![ctx.m.sender.clone()];
    if let Some(alt) = sender_jid_alt(ctx) {
        candidates.push(alt);
    }
    for target in candidates {
        match ctx
            .client()
            .groups()
            .remove_participants(ctx.chat().clone(), &[target.clone()])
            .await
        {
            Ok(responses) => {
                if responses.iter().any(|r| r.is_ok()) {
                    return true;
                }
                eprintln!(
                    "[enforce] kick ditolak chat={} target={target} responses={responses:?}",
                    chat_str(ctx)
                );
            }
            Err(e) => eprintln!(
                "[enforce] kick gagal chat={} target={target}: {e}",
                chat_str(ctx)
            ),
        }
    }
    false
}

/// Kirim peringatan mention ke pelanggar. Bila kiriman mention
/// gagal (mis. mention JID @lid ditolak server), ulangi sebagai
/// teks polos supaya peringatan tetap terlihat; error dicatat.
async fn send_warn(ctx: &Ctx, text: &str) {
    if let Err(e) = setup::send_text_mentions(
        ctx.client(),
        ctx.chat(),
        text,
        vec![sender_jid(ctx)],
    )
    .await
    {
        eprintln!(
            "[enforce] kirim peringatan mention gagal chat={} sender={}: {e}; coba teks polos",
            chat_str(ctx),
            ctx.m.sender
        );
        if let Err(e2) = setup::send_text(ctx.client(), ctx.chat(), text).await {
            eprintln!(
                "[enforce] kirim peringatan polos juga gagal chat={}: {e2}",
                chat_str(ctx)
            );
        }
    }
}

/// Tindak pelanggaran anti*: hapus pesan (+ kick bila metode kick),
/// lalu kirim peringatan mention.
async fn punish(ctx: &Ctx, metode: &str, warn_text: String) {
    delete_message(ctx).await;
    if metode == "kick" {
        kick_sender(ctx).await;
    }
    send_warn(ctx, &warn_text).await;
}

/// Penegakan anti*/mute/slowmode/banchat/mutegc/autoreply untuk
/// pesan grup masuk. Return true bila pesan sudah ditindak dan
/// tidak boleh diproses sebagai command. Admin/owner/fromMe bebas.
///
/// ctx.is_admin/bot_admin terisi karena handle.rs mengambil
/// metadata grup bila `enforcement_needs_meta` true untuk grup ini.
pub async fn enforce_message(ctx: &Ctx) -> bool {
    if !ctx.m.is_group {
        return false;
    }
    let cfg = group_cfg(ctx);
    // Diagnostik antitoxic: catat setiap pesan toxic di grup yang
    // antitoxic-nya ON beserta alasan bebas/tindak, supaya tes
    // live berikutnya terbaca di docker logs (sebelumnya semua
    // jalur senyap dan tidak bisa dilacak).
    let toxic = cfg.antitoxic && toxic_hit(&ctx.m.body, &cfg.toxic_words);
    if toxic {
        eprintln!(
            "[antitoxic] chat={} sender={} sender_number={} from_me={} is_owner={} is_admin={} bot_admin={} banned={} public_override={:?} body={:?}",
            chat_str(ctx),
            ctx.m.sender,
            ctx.m.sender_number,
            ctx.m.from_me,
            ctx.is_owner,
            ctx.is_admin,
            ctx.bot_admin,
            cfg.banned,
            cfg.public_override,
            ctx.m.body,
        );
    }
    if ctx.m.from_me || ctx.is_owner {
        return false;
    }
    let me = sender_jid(ctx);

    // .banchat: grup diban, hanya owner (sudah lolos di atas).
    if cfg.banned {
        return true;
    }
    // .selfthisgc: mode self per grup.
    if cfg.public_override == Some(false) {
        return true;
    }
    if ctx.is_admin {
        return false;
    }
    // .mutegc: command member diblokir. Command dikenali dari
    // prefix (handle.rs mem-parse kata pertama apa pun sebagai
    // command, jadi ctx.command saja tidak cukup).
    if cfg.mute_gc && !ctx.used_prefix.is_empty() {
        return true;
    }
    // .mutemember: pesan member ter-mute dihapus.
    if cfg.is_muted(&me) {
        delete_message(ctx).await;
        return true;
    }

    let body = ctx.m.body.clone();
    let lower = body.to_lowercase();
    let mtype = ctx.m.mtype.as_str();
    let is_media = matches!(
        mtype,
        "imageMessage" | "videoMessage" | "audioMessage" | "documentMessage"
    );

    // Slowmode: jeda antar pesan member.
    if cfg.slowmode_on {
        if let Some(last) = cfg.last_msg_ms.get(&me) {
            let elapsed = now_ms().saturating_sub(*last);
            if elapsed < cfg.slowmode_secs * 1000 {
                if cfg.slowmode_mode == "onlycommand" {
                    if !ctx.used_prefix.is_empty() {
                        return true;
                    }
                } else {
                    delete_message(ctx).await;
                    return true;
                }
            }
        }
    }
    // Antispam: pesan terlalu cepat beruntun.
    if cfg.antispam {
        if let Some(last) = cfg.last_msg_ms.get(&me) {
            let elapsed = now_ms().saturating_sub(*last);
            if elapsed < cfg.antispam_delay_secs * 1000 {
                let metode = cfg.metode("antispam").to_string();
                punish(
                    ctx,
                    &metode,
                    format!(
                        "⚠️ @{} jangan spam! Pesanmu dihapus.",
                        ctx.m.sender_number
                    ),
                )
                .await;
                return true;
            }
        }
    }

    // AntiBot: ID pesan Baileys khas (3EB0 + hex panjang / BAE5).
    if cfg.antibot {
        let id = &ctx.m.id;
        let looks_bot = (id.starts_with("3EB0") && id.len() >= 20)
            || id.starts_with("BAE5")
            || (id.len() >= 30 && id.chars().all(|c| c.is_ascii_hexdigit()));
        if looks_bot {
            punish(
                ctx,
                "kick",
                format!(
                    "🤖 *AntiBot* — @{} terdeteksi sebagai bot dan di-kick.",
                    ctx.m.sender_number
                ),
            )
            .await;
            return true;
        }
    }
    if cfg.antimedia && is_media {
        punish(
            ctx,
            "remove",
            format!(
                "⚠️ *AntiMedia* — Media dari @{} dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    if cfg.antidocument && mtype == "documentMessage" {
        punish(
            ctx,
            "remove",
            format!(
                "📄 *AntiDocument* — Dokumen dari @{} dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    if cfg.antisticker && mtype == "stickerMessage" {
        punish(
            ctx,
            "remove",
            format!(
                "🏷️ *AntiSticker* — Stiker dari @{} dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    if cfg.antiswgc || cfg.antitagsw {
        // Mention status/grup SW: pesan dengan contextInfo
        // groupMention/statusMention — whatsapp-rust tidak
        // mengeksposnya di Msg; deteksi kasar dari body kosong +
        // mtype extendedText dengan mention ke status@broadcast.
        let mentions_status = ctx
            .m
            .mentioned_jid
            .iter()
            .any(|j| j.contains("status@broadcast"));
        if mentions_status {
            punish(
                ctx,
                "remove",
                format!(
                    "📢 *AntiTagSW* — Tag status dari @{} dihapus.",
                    ctx.m.sender_number
                ),
            )
            .await;
            return true;
        }
    }
    if cfg.antilinkgc && contains_wa_link(&body) {
        let metode = cfg.metode("antilinkgc").to_string();
        punish(
            ctx,
            &metode,
            format!(
                "🔗 @{} dilarang mengirim link WhatsApp di sini! Pesanmu dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    if cfg.antilinkall && contains_any_link(&body) {
        let metode = cfg.metode("antilinkall").to_string();
        punish(
            ctx,
            &metode,
            format!(
                "🔗 @{} dilarang mengirim link di sini! Pesanmu dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    // Pola antilink custom (.addantilink) — aktif bila salah satu
    // antilink menyala atau daftar polanya tidak kosong.
    if (cfg.antilinkall || cfg.antilinkgc || !cfg.antilink_patterns.is_empty())
        && cfg
            .antilink_patterns
            .iter()
            .any(|p| !p.is_empty() && lower.contains(p.as_str()))
    {
        punish(
            ctx,
            "remove",
            format!(
                "🔗 @{} link itu dilarang di grup ini! Pesanmu dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    if cfg.antijudol && contains_keyword(&lower, JUDOL_KEYWORDS) {
        let metode = cfg.metode("antijudol").to_string();
        punish(
            ctx,
            &metode,
            format!(
                "🎰 @{} dilarang promosi judi online di sini! Pesanmu dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    if cfg.antiphising && contains_keyword(&lower, PHISING_KEYWORDS) {
        let metode = cfg.metode("antiphising").to_string();
        punish(
            ctx,
            &metode,
            format!(
                "🎣 @{} terdeteksi link/konten phising! Pesanmu dihapus.",
                ctx.m.sender_number
            ),
        )
        .await;
        return true;
    }
    if cfg.antitoxic && toxic_hit(&body, &cfg.toxic_words) {
        // Admin/owner/fromMe sudah bebas di atas. Aturan Renzy:
        // hapus saja tiap kata toxic + peringatan singkat,
        // tanpa hitungan pelanggaran dan tanpa kick.
        let who = if ctx.m.sender_number.is_empty() {
            ctx.m.sender.user.to_string()
        } else {
            ctx.m.sender_number.clone()
        };
        let deleted = delete_message(ctx).await;
        let text = toxic_warn_text(&who, deleted);
        eprintln!(
            "[antitoxic] aksi chat={} sender={} deleted={deleted} bot_admin={}",
            chat_str(ctx),
            ctx.m.sender,
            ctx.bot_admin
        );
        // Mention hanya pelanggar; send_warn menyaring daftar ke
        // @nomor yang tertulis di teks (anti tag-all) dan jatuh
        // ke teks polos bila kiriman mention gagal.
        send_warn(ctx, &text).await;
        return true;
    }
    if cfg.anticustom {
        for rule in &cfg.anticustom_rules {
            if !rule.pattern.is_empty() && lower.contains(&rule.pattern.to_lowercase()) {
                punish(
                    ctx,
                    &rule.action,
                    format!(
                        "🛡️ @{} pesanmu melanggar aturan grup (pola terlarang) dan dihapus.",
                        ctx.m.sender_number
                    ),
                )
                .await;
                return true;
            }
        }
    }

    // AutoReply trigger (bukan command berprefix): balas lalu konsumsi.
    if cfg.autoreply_on && ctx.used_prefix.is_empty() {
        if let Some(found) = cfg
            .autoreplies
            .iter()
            .find(|r| lower.trim() == r.trigger)
        {
            let now = now_wib();
            let text = found
                .reply
                .replace("{name}", &ctx.m.push_name)
                .replace("{tag}", &format!("@{}", ctx.m.sender_number))
                .replace("{sender}", &ctx.m.sender_number)
                .replace("{botname}", &ctx.state.config.name)
                .replace("{time}", &now.format("%H:%M").to_string())
                .replace("{date}", &now.format("%d/%m/%Y").to_string());
            let _ = setup::send_text_mentions(
                ctx.client(),
                ctx.chat(),
                &text,
                vec![sender_jid(ctx)],
            )
            .await;
            return true;
        }
    }

    false
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }

    // Toggle generik anti*/auto*/notif*/game/rpg.
    if let Some((name, label)) = toggle_spec(cmd) {
        toggle_cmd(ctx, name, label).await?;
        return Ok(true);
    }

    match cmd {
        "autoai" | "aai" => autoai_cmd(ctx).await?,
        "autoreply" | "smarttrigger" | "smarttriggers" => autoreply_cmd(ctx).await?,
        "anticulik" | "antikidnap" | "antiileng" | "anticulikgc" => {
            anticulik_cmd(ctx).await?
        }
        "addantilink" | "addalink" | "addblocklink" | "delantilink" | "delalink"
        | "delblocklink" | "remantilink" | "listantilink" | "antilinklist"
        | "cekantilink" => antilink_list_cmd(ctx).await?,
        "addtoxic" | "tambahtoxic" | "addkata" | "deltoxic" | "hapustoxic"
        | "remtoxic" | "removetoxic" | "listtoxic" | "toxiclist" | "katatoxic"
        | "lihatkata" => toxic_list_cmd(ctx).await?,
        "addcmdsticker" | "addstickercmd" | "setsticker" | "stickeradd" => {
            addcmdsticker_cmd(ctx).await?
        }
        "delstickercmd" | "delcmdsticker" | "removesticker" | "unsticker" => {
            delstickercmd_cmd(ctx).await?
        }
        "banchat" | "bangroup" | "bangrup" | "unbanchat" | "unbangroup" => {
            banchat_cmd(ctx).await?
        }
        "botmode" | "setmode" | "mode" => botmode_cmd(ctx).await?,
        "publicthisgc" | "publicgc" | "publicgroup" | "publicthisgroup" | "selfthisgc"
        | "selfgc" | "selfgroup" | "selfthisgroup" => public_self_cmd(ctx).await?,
        "slowmode" | "slow" | "setslowmode" => slowmode_cmd(ctx).await?,
        "jadwalgroup" | "schedulegroup" | "jdwlgrup" | "autoopenclose" => {
            jadwalgroup_cmd(ctx).await?
        }
        "mutegc" | "mutegrup" | "mutebot" | "blockbot" | "lockbot" | "unmutegc"
        | "unmutegrup" | "unmutebot" | "unblockbot" | "unlockbot" => {
            mutegc_cmd(ctx).await?
        }
        "mutemember" | "mutmember" | "silentmember" | "bisukanmember" | "unmutemember"
        | "unmutmember" | "unsilentmember" | "unbisukanmember" | "listmutemember"
        | "listmute" => mutemember_cmd(ctx).await?,
        "open" | "buka" | "opengroup" | "bukagroup" | "close" | "tutup"
        | "closegroup" | "tutupgroup" | "mute" | "bisukan" | "unmute" | "unbisukan" => {
            announce_cmd(ctx).await?
        }
        "linkgc" | "linkgrup" | "getlink" | "gclink" | "resetlinkgc" | "resetlink"
        | "revokelink" | "newlink" => linkgc_cmd(ctx).await?,
        "setnamegc" | "setnamegrup" | "setgcname" | "setnamegroup" | "setnamagrup" => {
            setnamegc_cmd(ctx).await?
        }
        "setdeskgc" | "setdesc" | "setdescgc" | "setdeskripsi" | "setdesk" => {
            setdeskgc_cmd(ctx).await?
        }
        "setppgc" | "setprofilegc" | "setppgroup" | "setppgrup" => {
            setppgc_cmd(ctx).await?
        }
        "delppgc" | "delprofilegc" | "delppgroup" | "hapusppgc" => {
            delppgc_cmd(ctx).await?
        }
        "getpp" | "pp" | "profilepic" | "avatar" => getpp_cmd(ctx).await?,
        "acc" | "accall" | "joinrequest" | "reqjoin" => acc_cmd(ctx).await?,
        "pinchat" | "pinmsg" | "pinpesan" => pinchat_cmd(ctx).await?,
        "clearchat" | "cc" | "cleangc" | "deletechat" | "delchat" => {
            clearchat_cmd(ctx).await?
        }
        "groupinfo" | "infogroup" | "gcinfo" | "infogc" | "gc" => {
            groupinfo_cmd(ctx).await?
        }
        "cekadmin" | "infoadmin" | "adminlist2" | "listadmin" | "admins"
        | "adminlist" => listadmin_cmd(ctx).await?,
        "cekmember" | "infomember" | "statgrup" => cekmember_cmd(ctx).await?,
        "cekidgc" | "groupid" => cekidgc_cmd(ctx).await?,
        "cekonline" | "checkonline" | "online" | "siapayangonline" | "whosonline" => {
            cekonline_cmd(ctx).await?
        }
        "checksewa" | "ceksewa" | "sisasewa" => checksewa_cmd(ctx).await?,
        "setwelcome" | "customwelcome" => setwelcome_cmd(ctx).await?,
        "setgoodbye" | "customgoodbye" => setgoodbye_cmd(ctx).await?,
        "goodbye" | "bye" | "leave" => goodbye_toggle_cmd(ctx).await?,
        "resetwelcome" | "delwelcome" | "clearwelcome" | "resetgoodbye"
        | "delgoodbye" | "cleargoodbye" | "resetintro" | "introdel" | "delintro"
        | "deleteintro" | "resetrulesgrup" | "resetgrouprules" => {
            reset_text_cmd(ctx).await?
        }
        "intro" | "perkenalan" | "selamatdatang" => intro_cmd(ctx).await?,
        "setintro" | "setperkenalan" | "introset" => setintro_cmd(ctx).await?,
        "rulesgrup" | "grouprules" | "aturangrup" | "grules" => rules_cmd(ctx).await?,
        "setrulesgrup" | "setgrouprules" | "setaturangrup" => setrules_cmd(ctx).await?,
        "mulaiabsen" | "startabsen" | "bukaabsen" | "openabsen" => {
            mulaiabsen_cmd(ctx).await?
        }
        "absen" | "hadir" | "present" => absen_cmd(ctx).await?,
        "cekabsen" | "listabsen" | "daftarabsen" | "lihathadir" => {
            cekabsen_cmd(ctx).await?
        }
        "hapusabsen" | "deleteabsen" | "tutupabsen" | "closeabsen" | "resetabsen" => {
            hapusabsen_cmd(ctx).await?
        }
        "warn" => warn_cmd(ctx).await?,
        "listwarn" | "warnings" | "cekwarn" | "warnlist" => listwarn_cmd(ctx).await?,
        "resetwarn" | "clearwarn" | "hapuswarn" | "delwarn" => {
            resetwarn_cmd(ctx).await?
        }
        "tagme" | "mentionme" | "tandaisaya" => tagme_cmd(ctx).await?,
        "ht" | "htpremium" | "hidetagpremium" | "htprem" | "hidetag2" | "h2"
        | "ht2" | "totag" | "tagall2" | "mentionall" => hidetag_cmd(ctx).await?,
        "poll" | "voting" | "vote" | "survei" => poll_cmd(ctx).await?,
        "giveaway" | "ga" | "giveawaycreate" | "gacreate" | "buatgiveaway"
        | "giveawaylist" | "galist" | "listgiveaway" | "giveawaydelete"
        | "gadelete" | "hapusgiveaway" | "giveawayreroll" | "gareroll"
        | "ulangigiveaway" => giveaway_cmd(ctx).await?,
        "topchat" | "chatstat" | "chatstats" | "totalchat" | "tam"
        | "topactive" | "topmember" => topchat_cmd(ctx).await?,
        "notifmakan" | "jadwalmakan" | "makanreminder" => {
            reminder_cmd(ctx, "makan").await?
        }
        "notiftidur" | "jadwaltidur" | "tidurreminder" | "sleepreminder" => {
            reminder_cmd(ctx, "tidur").await?
        }
        "openvo" => openvo_cmd(ctx).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_tidak_duplikat() {
        let mut sorted = COMMANDS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), COMMANDS.len(), "COMMANDS ada duplikat");
    }

    #[test]
    fn deteksi_link() {
        assert!(contains_any_link("cek https://example.com/x"));
        assert!(contains_any_link("www.judol.com daftar"));
        assert!(contains_any_link("join di situsku.xyz ya"));
        assert!(contains_any_link("bit.ly/abc123"));
        assert!(!contains_any_link("halo semua apa kabar"));
        assert!(!contains_any_link("harga 1.5 juta"));
        assert!(contains_wa_link("https://chat.whatsapp.com/AbCdEfGh"));
        assert!(contains_wa_link("wa.me/6281234567890"));
        assert!(!contains_wa_link("https://example.com"));
    }

    #[test]
    fn toxic_matching() {
        // Kata bawaan, kapital, tanda baca.
        // Bukti live NL.NET 2026-12-21: kata-kata ini harus kena.
        assert!(toxic_hit("kontol", &[]));
        assert!(toxic_hit("AH MEMEK", &[]));
        assert!(toxic_hit("memek", &[]));
        assert!(toxic_hit("anjing lu", &[]));
        assert!(toxic_hit("dasar BANGSAT!", &[]));
        assert!(toxic_hit("goblok banget", &[]));
        // Leetspeak + huruf berulang + pemisah.
        assert!(toxic_hit("4nj1ng", &[]));
        assert!(toxic_hit("k0ntol", &[]));
        assert!(toxic_hit("anjiiing", &[]));
        assert!(toxic_hit("a.n.j.i.n.g", &[]));
        assert!(toxic_hit("b4ngs@t", &[]));
        // Custom, termasuk multi-kata.
        assert!(toxic_hit("kata rahasia dong", &["rahasia".to_string()]));
        assert!(toxic_hit(
            "jual akun murah",
            &["jual akun".to_string()]
        ));
        assert!(!toxic_hit("jual beli akun", &["jual akun".to_string()]));
        // Kata sah yang mengandung potongan toxic tidak kena.
        assert!(!toxic_hit("aku mau tahu kabarmu", &[]));
        assert!(!toxic_hit("masuk grup ya", &[]));
        assert!(!toxic_hit("halo semua apa kabar", &[]));
        assert!(!toxic_hit("", &[]));
    }

    #[test]
    fn toxic_warn_text_tanpa_kick() {
        let deleted = toxic_warn_text("628123", true);
        assert_eq!(deleted, "⚠️ @628123 berkata kasar, pesanmu dihapus.");
        let kept = toxic_warn_text("628123", false);
        assert!(kept.contains("belum bisa dihapus"));
        for text in [&deleted, &kept] {
            assert!(!text.to_lowercase().contains("kick"));
            assert!(!text.contains("Peringatan"));
            assert!(!text.contains("/2"));
        }
    }

    #[test]
    fn placeholder_render() {
        let out = render_placeholders(
            "Halo {user} di {group} ({count} member) @user",
            "628123",
            "Grup Keren",
            "desc",
            42,
            "Asuma",
            ".",
        );
        assert_eq!(out, "Halo @628123 di Grup Keren (42 member) @628123");
    }

    #[test]
    fn toggle_spec_lengkap() {
        for cmd in [
            "antibot", "anticustom", "antidocument", "antijudol", "antilinkall",
            "antilinkgc", "antimedia", "antiphising", "antispam", "antisticker",
            "antiswgc", "antitagsw", "antitoxic", "autodl", "autoforward",
            "automedia", "autosticker", "notifopengroup", "notifclosegroup",
            "notifpromote", "notifdemote", "notifgantitag", "notifsholat",
            "game", "rpg",
        ] {
            assert!(toggle_spec(cmd).is_some(), "{cmd}");
            assert!(COMMANDS.contains(&cmd), "{cmd} di COMMANDS");
        }
    }
}
