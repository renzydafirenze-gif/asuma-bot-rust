//! Lima fitur order Renzy 2026-12-21: `.wastalk`, `.menfess`,
//! `.anime`, `.crypto`, `.hotnews`. Semua scrape/API publik tanpa
//! key (AniList GraphQL, CoinGecko, RSS media Indonesia).
//!
//! `.wastalk` hanya lookup profil SEKALI (terdaftar/tidak, foto
//! profil publik, about, profil bisnis) — tidak ada tracking
//! online/last-seen. `.menfess` anonim di grup dengan rate limit
//! + log privat owner-only. `.anime` menimpa alias lama `.anime`
//! (gaya gambar, tetap ada sebagai `.toanime`); `.menfess`
//! menimpa alias confess lama (tetap ada sebagai `.confess`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use whatsapp_rust::prelude::*;
use whatsapp_rust::{ProfilePictureLookup, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType};

use crate::lib::handle::Ctx;
use crate::lib::scrape;
use crate::lib::setup;

pub const COMMANDS: &[&str] = &[
    "wastalk", "cekwa", "waprofile",
    "menfess", "menfes", "menfesslog",
    "anime", "animesearch", "infoanime",
    "crypto", "kripto", "coin",
    "saham", "stock", "ihsg",
    "hotnews", "beritahot", "trendingnews",
];

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    let _ = ctx.m.react("⏳").await;
    match cmd {
        "wastalk" | "cekwa" | "waprofile" => wastalk(ctx).await?,
        "menfess" | "menfes" => menfess(ctx).await?,
        "menfesslog" => menfess_log(ctx).await?,
        "anime" | "animesearch" | "infoanime" => anime(ctx).await?,
        "crypto" | "kripto" | "coin" => crypto(ctx).await?,
        "saham" | "stock" | "ihsg" => saham(ctx).await?,
        "hotnews" | "beritahot" | "trendingnews" => hotnews(ctx).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn wib_string(unix: i64) -> String {
    let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
    chrono::DateTime::from_timestamp(unix, 0)
        .map(|dt| dt.with_timezone(&offset).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_else(|| "-".into())
}

/// Normalisasi nomor Indonesia/internasional ke digit internasional.
pub fn normalize_number(raw: &str) -> Option<String> {
    let mut digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(rest) = digits.strip_prefix('0') {
        digits = format!("62{rest}");
    }
    if (10..=15).contains(&digits.len()) {
        Some(digits)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// .wastalk — lookup profil WhatsApp sekali jalan
// ---------------------------------------------------------------------------

/// Target .wastalk: JID untuk lookup + nomor PN bila diketahui.
/// Mention/reply di grup LID datang sebagai JID `@lid` — itu BUKAN
/// nomor telepon, jadi jangan pernah digitnya diperlakukan nomor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WastalkTarget {
    pub jid: Jid,
    pub number: Option<String>,
}

fn target_from_jid(raw: &str, lid_pn: &[(String, String)]) -> Option<WastalkTarget> {
    let jid = raw.trim().parse::<Jid>().ok()?;
    if jid.server.is_pn_family() {
        let number = jid.user.to_string();
        let jid = format!("{number}@s.whatsapp.net").parse::<Jid>().ok()?;
        return Some(WastalkTarget {
            jid,
            number: Some(number),
        });
    }
    if jid.server.is_lid_family() {
        // Resolve LID -> nomor lewat pemetaan peserta grup.
        if let Some((_, pn)) = lid_pn.iter().find(|(lid, _)| lid == &jid.user.to_string()) {
            if let Ok(pn_jid) = format!("{pn}@s.whatsapp.net").parse::<Jid>() {
                return Some(WastalkTarget {
                    jid: pn_jid,
                    number: Some(pn.clone()),
                });
            }
        }
        // Nomor tidak diketahui: lookup langsung pakai JID LID
        // (is_on_whatsapp/get_user_info/foto mendukung LID).
        let lid_jid = format!("{}@lid", jid.user).parse::<Jid>().ok()?;
        return Some(WastalkTarget {
            jid: lid_jid,
            number: None,
        });
    }
    None
}

/// Urutan target: 1) mention, 2) pengirim pesan yang di-reply,
/// 3) nomor yang diketik. Teks mention ("@628…"/"@<lid>") tidak
/// boleh menang atas mentioned_jid — dulu itu bug-nya: teks selalu
/// non-kosong saat mention, jadi cabang mention/reply tidak pernah
/// jalan dan digit LID diperlakukan sebagai nomor telepon.
pub fn resolve_wastalk_target(
    mentioned: &[String],
    quoted_sender: Option<&str>,
    text: &str,
    lid_pn: &[(String, String)],
) -> Option<WastalkTarget> {
    for m in mentioned {
        if let Some(t) = target_from_jid(m, lid_pn) {
            return Some(t);
        }
    }
    if let Some(sender) = quoted_sender {
        if let Some(t) = target_from_jid(sender, lid_pn) {
            return Some(t);
        }
    }
    let number = normalize_number(text.trim())?;
    let jid = format!("{number}@s.whatsapp.net").parse::<Jid>().ok()?;
    Some(WastalkTarget {
        jid,
        number: Some(number),
    })
}

async fn wastalk(ctx: &Ctx) -> anyhow::Result<()> {
    let p = &ctx.used_prefix;
    let Some(target) = resolve_wastalk_target(
        &ctx.m.mentioned_jid,
        ctx.m.quoted.as_ref().map(|q| q.sender.as_str()),
        &ctx.text,
        &ctx.lid_pn,
    ) else {
        return ctx
            .reply(format!(
                "🔎 *WASTALK*\n\nCara pakai: `{p}wastalk <nomor>`\nContoh: `{p}wastalk 081234567890`\nBisa juga tag/mention atau reply pesan orangnya.\n\n_Hanya profil publik sekali cek, tanpa tracking online._"
            ))
            .await;
    };
    let mut jid = target.jid;
    let mut number = target.number;
    let client = ctx.client();

    let registered = match tokio::time::timeout(
        Duration::from_secs(15),
        client.contacts().is_on_whatsapp(std::slice::from_ref(&jid)),
    )
    .await
    {
        Ok(Ok(results)) => results.into_iter().next().map(|r| {
            (
                r.is_registered,
                r.is_business,
                r.pn_jid,
                r.username.map(|u| u.to_string()),
            )
        }),
        Ok(Err(e)) => {
            return ctx.reply(format!("❌ Gagal cek nomor: {e}")).await;
        }
        Err(_) => return ctx.reply("❌ Timeout cek nomor, coba lagi.").await,
    };
    let Some((is_registered, mut is_business, pn_jid, mut username)) = registered else {
        return ctx.reply("❌ WhatsApp tidak memberi hasil untuk nomor itu.").await;
    };
    // Target LID: server kadang membuka PN-nya di hasil usync.
    if number.is_none() {
        if let Some(pn) = pn_jid {
            number = Some(pn.user.to_string());
            jid = pn;
        }
    }
    let number_line = match &number {
        Some(n) => format!("📱 Nomor: +{n}"),
        None => "📱 Nomor: _(disembunyikan — akun LID)_".to_string(),
    };
    if !is_registered {
        return ctx
            .reply(format!(
                "🔎 *WASTALK*\n\n{number_line}\n❌ *Tidak terdaftar* di WhatsApp."
            ))
            .await;
    }

    // About/status + info bisnis dasar (usync).
    let mut about: Option<String> = None;
    let mut verified_name: Option<String> = None;
    if let Ok(Ok(map)) = tokio::time::timeout(
        Duration::from_secs(15),
        client.contacts().get_user_info(std::slice::from_ref(&jid)),
    )
    .await
    {
        if let Some(info) = map.values().next() {
            about = info.status.clone().filter(|s| !s.trim().is_empty());
            is_business = is_business || info.is_business;
            if username.is_none() {
                username = info.username.as_ref().map(|u| u.to_string());
            }
            if number.is_none() {
                if let Some(pn) = &info.pn_jid {
                    number = Some(pn.user.to_string());
                }
            }
            verified_name = info
                .verified_name
                .as_ref()
                .and_then(|v| v.name.clone())
                .filter(|s| !s.trim().is_empty());
        }
    }

    // Profil bisnis lengkap bila akun bisnis.
    let mut business_lines = String::new();
    if is_business {
        if let Ok(Ok(Some(bp))) = tokio::time::timeout(
            Duration::from_secs(15),
            client.get_business_profile(&jid),
        )
        .await
        {
            if !bp.description.trim().is_empty() {
                business_lines += &format!("\n📝 Deskripsi: {}", bp.description.trim());
            }
            let cats: Vec<String> = bp
                .categories
                .iter()
                .map(|c| c.name.clone())
                .collect();
            if !cats.is_empty() {
                business_lines += &format!("\n🏷️ Kategori: {}", cats.join(", "));
            }
            if let Some(email) = &bp.email {
                business_lines += &format!("\n📧 Email: {email}");
            }
            if !bp.website.is_empty() {
                business_lines += &format!("\n🌐 Website: {}", bp.website.join(", "));
            }
            if let Some(addr) = &bp.address {
                if !addr.trim().is_empty() {
                    business_lines += &format!("\n📍 Alamat: {}", addr.trim());
                }
            }
        }
    }

    let number_line = match &number {
        Some(n) => format!("📱 Nomor: +{n}"),
        None => "📱 Nomor: _(disembunyikan — akun LID)_".to_string(),
    };
    let mut text = format!(
        "🔎 *WASTALK*\n\n{number_line}\n✅ Terdaftar di WhatsApp\n🏢 Akun bisnis: {}",
        if is_business { "Ya" } else { "Tidak" }
    );
    if let Some(u) = &username {
        text += &format!("\n👤 Username: @{u}");
    }
    if let Some(name) = verified_name {
        text += &format!("\n✔️ Nama terverifikasi: {name}");
    }
    match &about {
        Some(a) => text += &format!("\n💬 About: {a}"),
        None => text += "\n💬 About: _(kosong / diprivat)_",
    }
    text += &business_lines;

    // Foto profil publik (full), kirim sebagai gambar + caption.
    let pic = tokio::time::timeout(
        Duration::from_secs(15),
        client.pictures().lookup(ProfilePictureRequest::new(
            ProfilePictureTarget::Contact(&jid),
            ProfilePictureType::Full,
        )),
    )
    .await;
    if let Ok(Ok(ProfilePictureLookup::Found(picture))) = pic {
        if let Ok(bytes) = scrape::download_bytes(&picture.url, 8 * 1024 * 1024).await {
            if setup::send_image(client, ctx.chat(), bytes, Some(&text)).await.is_ok() {
                return Ok(());
            }
        }
        text += "\n🖼️ Foto profil: ada (gagal diunduh)";
        return ctx.reply(text).await;
    }
    text += "\n🖼️ Foto profil: _(tidak ada / diprivat)_";
    ctx.reply(text).await
}

// ---------------------------------------------------------------------------
// .menfess — pesan anonim ke grup (rate limit + log privat owner)
// ---------------------------------------------------------------------------

const MENFESS_MAX_LEN: usize = 500;
const MENFESS_LIMIT_PER_HOUR: usize = 3;
const MENFESS_LOG_CAP: usize = 500;
static MENFESS_LOCK: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenfessEntry {
    pub sender: String,
    pub target: String,
    pub time_unix: i64,
    pub message: String,
}

fn menfess_path(database_dir: &str) -> PathBuf {
    Path::new(database_dir).join("menfess_log.json")
}

pub fn load_menfess_log(path: &Path) -> Vec<MenfessEntry> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_menfess_log(path: &Path, entries: &[MenfessEntry]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(entries) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// Tolak link & nomor HP di menfess (anti spam/scam).
pub fn menfess_blocked_reason(message: &str) -> Option<&'static str> {
    let lower = message.to_lowercase();
    if lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("www.")
        || lower.contains("chat.whatsapp.com")
        || lower.contains("wa.me/")
        || lower.contains("t.me/")
        || lower.contains("bit.ly")
    {
        return Some("link tidak boleh di menfess");
    }
    // Rangkaian digit >= 9 (dengan spasi/strip di antaranya) = nomor HP.
    let mut run = 0usize;
    for c in message.chars() {
        if c.is_ascii_digit() {
            run += 1;
            if run >= 9 {
                return Some("nomor HP tidak boleh di menfess");
            }
        } else if c == ' ' || c == '-' || c == '.' {
            // pemisah tidak memutus rangkaian
        } else {
            run = 0;
        }
    }
    None
}

/// Sisa kuota menfess pengirim dalam 1 jam terakhir.
pub fn menfess_remaining(entries: &[MenfessEntry], sender: &str, now: i64) -> usize {
    let used = entries
        .iter()
        .filter(|e| e.sender == sender && now - e.time_unix < 3600)
        .count();
    MENFESS_LIMIT_PER_HOUR.saturating_sub(used)
}

/// Parse target grup dari teks privat: link invite / JID grup.
/// Return (target_raw, pesan) bila token pertama terlihat target.
pub fn parse_menfess_private(text: &str) -> Option<(String, String)> {
    let mut parts = text.trim().splitn(2, char::is_whitespace);
    let first = parts.next()?.trim();
    let rest = parts.next().unwrap_or("").trim().to_string();
    let is_link = first.contains("chat.whatsapp.com/");
    let is_jid = first.ends_with("@g.us");
    if (is_link || is_jid) && !rest.is_empty() {
        Some((first.to_string(), rest))
    } else {
        None
    }
}

async fn menfess(ctx: &Ctx) -> anyhow::Result<()> {
    let p = &ctx.used_prefix;
    let sender = if !ctx.m.sender_number.is_empty() {
        ctx.m.sender_number.clone()
    } else {
        ctx.m.sender.to_string()
    };

    // Tentukan target + pesan.
    let (target_jid, target_label, message): (Jid, String, String) = if ctx.m.is_group {
        let msg = ctx.text.trim().to_string();
        if msg.is_empty() {
            return ctx
                .reply(format!(
                    "💌 *MENFESS ANONIM*\n\nDi grup: `{p}menfess <pesan>` — bot posting ulang tanpa nama pengirim.\nDi chat pribadi: `{p}menfess <link grup> <pesan>`\n\nBatas {MENFESS_LIMIT_PER_HOUR}x/jam, maks {MENFESS_MAX_LEN} karakter, tanpa link/nomor HP."
                ))
                .await;
        }
        (ctx.chat().clone(), ctx.chat().to_string(), msg)
    } else {
        let Some((target_raw, msg)) = parse_menfess_private(&ctx.text) else {
            return ctx
                .reply(format!(
                    "💌 *MENFESS ANONIM*\n\nDari chat pribadi: `{p}menfess <link grup atau JID grup> <pesan>`\nContoh: `{p}menfess https://chat.whatsapp.com/xxxx Hai semua!`\nBot harus sudah jadi anggota grup tujuan.\n\nBatas {MENFESS_LIMIT_PER_HOUR}x/jam, maks {MENFESS_MAX_LEN} karakter, tanpa link/nomor HP di pesan."
                ))
                .await;
        };
        // Resolve target.
        let resolved: Option<Jid> = if target_raw.ends_with("@g.us") {
            target_raw.parse::<Jid>().ok()
        } else {
            let code: String = target_raw
                .split("chat.whatsapp.com/")
                .nth(1)
                .unwrap_or("")
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            match ctx.client().groups().get_invite_info(&code).await {
                Ok(meta) => Some(meta.id.clone()),
                Err(_) => None,
            }
        };
        let Some(jid) = resolved else {
            return ctx.reply("❌ Link/JID grup tidak valid atau grup tidak ditemukan.").await;
        };
        // Bot harus anggota grup tujuan.
        let member = tokio::time::timeout(
            Duration::from_secs(15),
            ctx.client().groups().fetch_metadata(&jid),
        )
        .await;
        match member {
            Ok(Ok(_)) => {}
            _ => {
                return ctx
                    .reply("❌ Bot bukan anggota grup itu (atau grup tidak bisa diakses). Masukkan bot dulu ke grupnya.")
                    .await;
            }
        }
        let label = jid.to_string();
        (jid, label, msg)
    };

    if message.chars().count() < 3 {
        return ctx.reply("❌ Pesan menfess kependekan, minimal 3 karakter.").await;
    }
    if message.chars().count() > MENFESS_MAX_LEN {
        return ctx
            .reply(format!("❌ Pesan menfess kepanjangan, maks {MENFESS_MAX_LEN} karakter."))
            .await;
    }
    if let Some(reason) = menfess_blocked_reason(&message) {
        return ctx.reply(format!("❌ Ditolak: {reason}.")).await;
    }

    // Rate limit + log (atomik di bawah lock).
    let db_dir = ctx.state.config.database_dir.clone();
    {
        let _guard = MENFESS_LOCK.lock().await;
        let path = menfess_path(&db_dir);
        let mut entries = load_menfess_log(&path);
        if !ctx.is_owner && menfess_remaining(&entries, &sender, now_unix()) == 0 {
            return ctx
                .reply(format!(
                    "⏳ Kuota menfess habis ({MENFESS_LIMIT_PER_HOUR}x/jam). Coba lagi nanti."
                ))
                .await;
        }
        entries.push(MenfessEntry {
            sender: sender.clone(),
            target: target_label.clone(),
            time_unix: now_unix(),
            message: message.clone(),
        });
        if entries.len() > MENFESS_LOG_CAP {
            let drop = entries.len() - MENFESS_LOG_CAP;
            entries.drain(..drop);
        }
        save_menfess_log(&path, &entries);
    }

    let post = format!("💌 *MENFESS ANONIM*\n\n{message}\n\n_— dari seseorang 🤫_");
    setup::send_text(ctx.client(), &target_jid, &post).await?;
    if !ctx.m.is_group {
        ctx.reply("✅ Menfess terkirim anonim ke grup tujuan.").await?;
    }
    Ok(())
}

async fn menfess_log(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.is_owner {
        return ctx.reply("❌ Khusus owner.").await;
    }
    let entries = load_menfess_log(&menfess_path(&ctx.state.config.database_dir));
    if entries.is_empty() {
        return ctx.reply("💌 Log menfess kosong.").await;
    }
    let mut text = format!("💌 *LOG MENFESS* ({} entri, 10 terakhir)\n", entries.len());
    for e in entries.iter().rev().take(10) {
        text += &format!(
            "\n• {} WIB\n  Dari: {}\n  Ke: {}\n  Pesan: {}",
            wib_string(e.time_unix),
            e.sender,
            e.target,
            e.message.chars().take(120).collect::<String>()
        );
    }
    ctx.reply(text).await
}

// ---------------------------------------------------------------------------
// .anime — AniList GraphQL publik (tanpa key)
// ---------------------------------------------------------------------------

async fn anilist(query: &str, variables: Value) -> anyhow::Result<Value> {
    let resp = scrape::http_client(20)?
        .post("https://graphql.anilist.co")
        .header("User-Agent", UA)
        .header("Accept", "application/json")
        .json(&json!({ "query": query, "variables": variables }))
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("gagal menghubungi AniList ({e})"))?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("AniList menjawab {status} (mungkin memblokir IP server)"))?;
    if let Some(errs) = body.get("errors").and_then(|e| e.as_array()) {
        if let Some(msg) = errs.first().and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
            anyhow::bail!("AniList: {msg}");
        }
    }
    Ok(body["data"].clone())
}

pub fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_countdown(secs: i64) -> String {
    if secs <= 0 {
        return "segera".into();
    }
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{d} hari {h} jam")
    } else if h > 0 {
        format!("{h} jam {m} menit")
    } else {
        format!("{m} menit")
    }
}

pub fn format_anime(m: &Value) -> String {
    let romaji = m["title"]["romaji"].as_str().unwrap_or("-");
    let english = m["title"]["english"].as_str().unwrap_or("");
    let mut text = format!("🎌 *{romaji}*");
    if !english.is_empty() && english != romaji {
        text += &format!("\n_{english}_");
    }
    text += "\n";
    if let Some(score) = m["averageScore"].as_i64() {
        text += &format!("\n⭐ Skor: {score}/100");
    }
    let status = match m["status"].as_str().unwrap_or("") {
        "RELEASING" => "Sedang tayang",
        "FINISHED" => "Tamat",
        "NOT_YET_RELEASED" => "Belum rilis",
        "CANCELLED" => "Dibatalkan",
        "HIATUS" => "Hiatus",
        other => other,
    };
    if !status.is_empty() {
        text += &format!("\n📺 Status: {status}");
    }
    if let Some(eps) = m["episodes"].as_i64() {
        text += &format!("\n🎞️ Episode: {eps}");
    }
    if let Some(genres) = m["genres"].as_array() {
        let list: Vec<&str> = genres.iter().filter_map(|g| g.as_str()).collect();
        if !list.is_empty() {
            text += &format!("\n🏷️ Genre: {}", list.join(", "));
        }
    }
    if let Some(next) = m.get("nextAiringEpisode").filter(|n| !n.is_null()) {
        if let (Some(ep), Some(secs)) = (
            next["episode"].as_i64(),
            next["timeUntilAiring"].as_i64(),
        ) {
            text += &format!("\n⏰ Episode {ep} tayang dalam {}", format_countdown(secs));
        }
    }
    if let Some(desc) = m["description"].as_str() {
        let clean = strip_html(desc);
        if !clean.is_empty() {
            let short: String = clean.chars().take(400).collect();
            text += &format!("\n\n📖 {short}{}", if clean.chars().count() > 400 { "…" } else { "" });
        }
    }
    if let Some(url) = m["siteUrl"].as_str() {
        text += &format!("\n\n🔗 {url}");
    }
    text
}

async fn anime(ctx: &Ctx) -> anyhow::Result<()> {
    let p = &ctx.used_prefix;
    let arg = ctx.text.trim();
    if arg.is_empty() {
        return ctx
            .reply(format!(
                "🎌 *ANIME SEARCH* (AniList)\n\n`{p}anime <judul>` — info anime\n`{p}anime trending` — anime trending\n`{p}anime jadwal` — yang sedang tayang + episode berikutnya"
            ))
            .await;
    }
    let lower = arg.to_lowercase();
    if lower == "trending" || lower == "jadwal" || lower == "airing" {
        let sort = if lower == "trending" { "TRENDING_DESC" } else { "POPULARITY_DESC" };
        let query = format!(
            "query {{ Page(perPage: 10) {{ media(type: ANIME, sort: {sort}, status: RELEASING) {{ title {{ romaji }} averageScore nextAiringEpisode {{ episode timeUntilAiring }} }} }} }}"
        );
        let data = match anilist(&query, json!({})).await {
            Ok(d) => d,
            Err(e) => return ctx.reply(format!("❌ {e}")).await,
        };
        let mut text = if lower == "trending" {
            "🔥 *ANIME TRENDING* (AniList)\n".to_string()
        } else {
            "📅 *ANIME SEDANG TAYANG* (AniList)\n".to_string()
        };
        if let Some(list) = data["Page"]["media"].as_array() {
            for (i, m) in list.iter().enumerate() {
                let title = m["title"]["romaji"].as_str().unwrap_or("-");
                let score = m["averageScore"].as_i64().map(|s| format!(" ⭐{s}")).unwrap_or_default();
                let next = m
                    .get("nextAiringEpisode")
                    .filter(|n| !n.is_null())
                    .and_then(|n| {
                        Some(format!(
                            " — ep {} dalam {}",
                            n["episode"].as_i64()?,
                            format_countdown(n["timeUntilAiring"].as_i64()?)
                        ))
                    })
                    .unwrap_or_default();
                text += &format!("\n{}. {title}{score}{next}", i + 1);
            }
        }
        return ctx.reply(text).await;
    }

    let query = "query($s:String){Media(search:$s,type:ANIME,sort:SEARCH_MATCH){title{romaji english} averageScore episodes status genres siteUrl coverImage{large} description(asHtml:false) nextAiringEpisode{episode timeUntilAiring}}}";
    let data = match anilist(query, json!({ "s": arg })).await {
        Ok(d) => d,
        Err(e) => return ctx.reply(format!("❌ {e}")).await,
    };
    let media = &data["Media"];
    if media.is_null() {
        return ctx.reply(format!("❌ Anime \"{arg}\" tidak ditemukan di AniList.")).await;
    }
    let text = format_anime(media);
    if let Some(cover) = media["coverImage"]["large"].as_str() {
        if let Ok(bytes) = scrape::download_bytes(cover, 8 * 1024 * 1024).await {
            if setup::send_image(ctx.client(), ctx.chat(), bytes, Some(&text)).await.is_ok() {
                return Ok(());
            }
        }
    }
    ctx.reply(text).await
}

// ---------------------------------------------------------------------------
// .crypto — CoinGecko publik (cache 60 detik, jujur soal rate limit)
// ---------------------------------------------------------------------------

static CRYPTO_CACHE: StdMutex<Option<HashMap<String, (Instant, Value)>>> = StdMutex::new(None);

async fn coingecko(path: &str) -> anyhow::Result<Value> {
    {
        let cache = CRYPTO_CACHE.lock().unwrap();
        if let Some(map) = cache.as_ref() {
            if let Some((at, value)) = map.get(path) {
                if at.elapsed() < Duration::from_secs(60) {
                    return Ok(value.clone());
                }
            }
        }
    }
    let url = format!("https://api.coingecko.com/api/v3{path}");
    let resp = scrape::http_client(20)?
        .get(&url)
        .header("User-Agent", UA)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("gagal menghubungi CoinGecko ({e})"))?;
    let status = resp.status();
    if status.as_u16() == 429 {
        anyhow::bail!("CoinGecko rate limit (429), tunggu semenit lalu coba lagi");
    }
    if !status.is_success() {
        anyhow::bail!("CoinGecko menjawab {status}");
    }
    let body: Value = resp.json().await.map_err(|_| anyhow::anyhow!("respons CoinGecko tidak valid"))?;
    let mut cache = CRYPTO_CACHE.lock().unwrap();
    cache
        .get_or_insert_with(HashMap::new)
        .insert(path.to_string(), (Instant::now(), body.clone()));
    Ok(body)
}

pub fn format_usd(v: f64) -> String {
    if v >= 1.0 {
        format!("${}", thousands(v, 2))
    } else if v >= 0.01 {
        format!("${v:.4}")
    } else {
        format!("${v:.8}")
    }
}

pub fn thousands(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i.to_string(), Some(f.to_string())),
        None => (s, None),
    };
    let neg = int.starts_with('-');
    let digits: Vec<char> = int.trim_start_matches('-').chars().collect();
    let mut out = String::new();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(*c);
    }
    let mut result = if neg { format!("-{out}") } else { out };
    if let Some(f) = frac {
        result += &format!(",{f}");
    }
    result
}

async fn crypto(ctx: &Ctx) -> anyhow::Result<()> {
    let p = &ctx.used_prefix;
    let arg = ctx.text.trim().to_lowercase();
    if arg.is_empty() {
        return ctx
            .reply(format!(
                "🪙 *CRYPTO* (CoinGecko)\n\n`{p}crypto <simbol>` — contoh: `{p}crypto btc`\n`{p}crypto top` — 10 koin terbesar"
            ))
            .await;
    }
    if arg == "top" || arg == "top10" {
        let data = match coingecko(
            "/coins/markets?vs_currency=usd&order=market_cap_desc&per_page=10&page=1&price_change_percentage=24h",
        )
        .await
        {
            Ok(d) => d,
            Err(e) => return ctx.reply(format!("❌ {e}")).await,
        };
        let mut text = "🪙 *TOP 10 CRYPTO* (CoinGecko)\n".to_string();
        if let Some(list) = data.as_array() {
            for c in list {
                let rank = c["market_cap_rank"].as_i64().unwrap_or(0);
                let name = c["name"].as_str().unwrap_or("-");
                let sym = c["symbol"].as_str().unwrap_or("").to_uppercase();
                let price = c["current_price"].as_f64().unwrap_or(0.0);
                let change = c["price_change_percentage_24h"].as_f64().unwrap_or(0.0);
                let arrow = if change >= 0.0 { "🟢" } else { "🔴" };
                text += &format!(
                    "\n{rank}. *{name}* ({sym}) — {} {arrow} {:+.2}%",
                    format_usd(price),
                    change
                );
            }
        }
        text += &format!("\n\n_{} WIB_", wib_string(now_unix()));
        return ctx.reply(text).await;
    }

    // Cari id koin dari simbol/nama.
    let search = match coingecko(&format!("/search?query={}", url_encode(&arg))).await {
        Ok(d) => d,
        Err(e) => return ctx.reply(format!("❌ {e}")).await,
    };
    let coins = search["coins"].as_array().cloned().unwrap_or_default();
    let picked = coins
        .iter()
        .find(|c| c["symbol"].as_str().map(|s| s.to_lowercase()) == Some(arg.clone()))
        .or_else(|| coins.first());
    let Some(coin) = picked else {
        return ctx.reply(format!("❌ Koin \"{arg}\" tidak ditemukan di CoinGecko.")).await;
    };
    let id = coin["id"].as_str().unwrap_or_default().to_string();
    let name = coin["name"].as_str().unwrap_or("-").to_string();
    let sym = coin["symbol"].as_str().unwrap_or("").to_uppercase();
    let rank = coin["market_cap_rank"].as_i64();

    let data = match coingecko(&format!(
        "/simple/price?ids={id}&vs_currencies=usd,idr&include_24hr_change=true&include_market_cap=true"
    ))
    .await
    {
        Ok(d) => d,
        Err(e) => return ctx.reply(format!("❌ {e}")).await,
    };
    let d = &data[&id];
    if d.is_null() {
        return ctx.reply("❌ Data harga tidak tersedia.").await;
    }
    let usd = d["usd"].as_f64().unwrap_or(0.0);
    let idr = d["idr"].as_f64().unwrap_or(0.0);
    let change = d["usd_24h_change"].as_f64().unwrap_or(0.0);
    let mcap = d["usd_market_cap"].as_f64().unwrap_or(0.0);
    let arrow = if change >= 0.0 { "🟢📈" } else { "🔴📉" };
    let mut text = format!("🪙 *{name}* ({sym})");
    if let Some(r) = rank {
        text += &format!(" — peringkat #{r}");
    }
    text += &format!(
        "\n\n💵 Harga: {}\n🇮🇩 Rupiah: Rp{}\n{arrow} 24 jam: {:+.2}%\n🏦 Market cap: ${}\n\n_{} WIB · CoinGecko_",
        format_usd(usd),
        thousands(idr, 0),
        change,
        thousands(mcap, 0),
        wib_string(now_unix())
    );
    ctx.reply(text).await
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// .hotnews — headline RSS media Indonesia, dedupe, urut terbaru
// ---------------------------------------------------------------------------

const HOTNEWS_SOURCES: &[(&str, &str)] = &[
    ("Antara", "https://www.antaranews.com/rss/terkini.xml"),
    ("CNN Indonesia", "https://www.cnnindonesia.com/nasional/rss"),
    ("CNBC Indonesia", "https://www.cnbcindonesia.com/rss"),
    ("Sindo News", "https://international.sindonews.com/rss"),
];

#[derive(Debug, Clone)]
pub struct NewsItem {
    pub source: String,
    pub title: String,
    pub link: String,
    pub pub_unix: i64,
}

fn xml_tag(block: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let Some(start) = block.find(&open) else { return String::new() };
    let Some(gt) = block[start..].find('>') else { return String::new() };
    let content_start = start + gt + 1;
    let Some(end) = block[content_start..].find(&close) else { return String::new() };
    let raw = &block[content_start..content_start + end];
    let raw = raw.trim_start_matches("<![CDATA[").trim_end_matches("]]>");
    strip_html(raw)
}

/// Parse pubDate RSS (RFC 2822) ke unix; 0 bila gagal.
pub fn parse_pub_date(s: &str) -> i64 {
    chrono::DateTime::parse_from_rfc2822(s.trim())
        .map(|dt| dt.timestamp())
        .unwrap_or(0)
}

pub fn parse_news_rss(xml: &str, source: &str, limit: usize) -> Vec<NewsItem> {
    let mut items = Vec::new();
    let mut pos = 0;
    while let Some(rel) = xml[pos..].find("<item") {
        let start = pos + rel;
        let end = xml[start..].find("</item>").map(|e| start + e).unwrap_or(xml.len());
        let block = &xml[start..end];
        let title = xml_tag(block, "title");
        let link = xml_tag(block, "link");
        if !title.is_empty() && link.starts_with("http") {
            items.push(NewsItem {
                source: source.to_string(),
                title,
                link,
                pub_unix: parse_pub_date(&xml_tag(block, "pubDate")),
            });
        }
        if items.len() >= limit {
            break;
        }
        pos = end.max(start + 1);
    }
    items
}

/// Dedupe judul mirip (normalisasi huruf/angka), urut terbaru.
pub fn dedupe_news(mut items: Vec<NewsItem>, limit: usize) -> Vec<NewsItem> {
    items.sort_by(|a, b| b.pub_unix.cmp(&a.pub_unix));
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for item in items {
        let key: String = item
            .title
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(item);
        if out.len() >= limit {
            break;
        }
    }
    out
}

async fn hotnews(ctx: &Ctx) -> anyhow::Result<()> {
    let client = scrape::http_client(15)?;
    let mut all: Vec<NewsItem> = Vec::new();
    let mut failed: Vec<&str> = Vec::new();
    for (name, url) in HOTNEWS_SOURCES {
        let fetched = async {
            let resp = client
                .get(*url)
                .header("User-Agent", UA)
                .send()
                .await
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            resp.text().await.ok()
        }
        .await;
        match fetched {
            Some(xml) => all.extend(parse_news_rss(&xml, name, 8)),
            None => failed.push(name),
        }
    }
    if all.is_empty() {
        return ctx
            .reply("❌ Semua sumber berita gagal diambil, coba lagi nanti.")
            .await;
    }
    let items = dedupe_news(all, 10);
    let mut text = format!("🔥 *HOT NEWS* — {} WIB\n", wib_string(now_unix()));
    for (i, item) in items.iter().enumerate() {
        let when = if item.pub_unix > 0 {
            format!(" · {} WIB", wib_string(item.pub_unix))
        } else {
            String::new()
        };
        text += &format!(
            "\n{}. *{}*\n   {}{}\n   {}",
            i + 1,
            item.title,
            item.source,
            when,
            item.link
        );
    }
    if !failed.is_empty() {
        text += &format!("\n\n_Sumber gagal diambil: {}_", failed.join(", "));
    }
    ctx.reply(text).await
}


// ---------------------------------------------------------------------------
// .saham — harga saham IDX via Yahoo Finance chart API (tanpa key)
// ---------------------------------------------------------------------------

async fn yahoo_chart(symbol: &str) -> anyhow::Result<Value> {
    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{}?range=1mo&interval=1d",
        url_encode(symbol)
    );
    let resp = scrape::http_client(20)?
        .get(&url)
        .header("User-Agent", UA)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("gagal menghubungi Yahoo Finance ({e})"))?;
    let status = resp.status();
    if status.as_u16() == 429 {
        anyhow::bail!("Yahoo Finance rate limit (429), tunggu sebentar lalu coba lagi");
    }
    if !status.is_success() {
        anyhow::bail!("Yahoo Finance menjawab {status}");
    }
    let body: Value = resp.json().await.map_err(|_| anyhow::anyhow!("respons Yahoo tidak valid"))?;
    let result = &body["chart"]["result"][0];
    if result.is_null() {
        anyhow::bail!("simbol tidak ditemukan");
    }
    Ok(result.clone())
}

/// Penutupan sesi sebelumnya, buat hitung perubahan harian.
/// JANGAN pakai meta.chartPreviousClose: untuk range=1mo itu harga
/// sebelum awal jendela chart (~sebulan lalu), bukan kemarin, jadi
/// persen "hari ini" jadi persen sebulan. Ambil close kedua terakhir
/// dari candle harian; chartPreviousClose cuma fallback kalau candle
/// kurang dari dua.
fn saham_prev_close(r: &Value, price: f64) -> f64 {
    let closes: Vec<f64> = r["indicators"]["quote"][0]["close"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| c.as_f64()).collect())
        .unwrap_or_default();
    if closes.len() >= 2 {
        return closes[closes.len() - 2];
    }
    r["meta"]["previousClose"]
        .as_f64()
        .or_else(|| r["meta"]["chartPreviousClose"].as_f64())
        .unwrap_or(price)
}

pub fn format_saham(symbol: &str, r: &Value) -> String {
    let meta = &r["meta"];
    let name = meta["longName"].as_str().or_else(|| meta["shortName"].as_str()).unwrap_or(symbol);
    let price = meta["regularMarketPrice"].as_f64().unwrap_or(0.0);
    let prev = saham_prev_close(r, price);
    let change = price - prev;
    let pct = if prev != 0.0 { change / prev * 100.0 } else { 0.0 };
    let arrow = if change >= 0.0 { "🟢📈" } else { "🔴📉" };
    let mut text = format!("📊 *{name}* ({symbol})\n\n💵 Harga: Rp{}", thousands(price, 0));
    text += &format!("\n{arrow} Hari ini: {:+} ({:+.2}%)", change as i64, pct);
    if let (Some(hi), Some(lo)) = (meta["regularMarketDayHigh"].as_f64(), meta["regularMarketDayLow"].as_f64()) {
        text += &format!("\n🔺 Tertinggi: Rp{} · 🔻 Terendah: Rp{}", thousands(hi, 0), thousands(lo, 0));
    }
    if let Some(vol) = meta["regularMarketVolume"].as_f64() {
        if vol > 0.0 {
            text += &format!("\n📦 Volume: {} lembar", thousands(vol, 0));
        }
    }
    if let (Some(hi52), Some(lo52)) = (meta["fiftyTwoWeekHigh"].as_f64(), meta["fiftyTwoWeekLow"].as_f64()) {
        text += &format!("\n🗓️ 52 minggu: Rp{} – Rp{}", thousands(lo52, 0), thousands(hi52, 0));
    }
    // Riwayat 5 hari terakhir dari indikator.
    let closes = r["indicators"]["quote"][0]["close"].as_array();
    let stamps = r["timestamp"].as_array();
    if let (Some(closes), Some(stamps)) = (closes, stamps) {
        let mut lines = Vec::new();
        for (t, c) in stamps.iter().zip(closes.iter()) {
            if let (Some(t), Some(c)) = (t.as_i64(), c.as_f64()) {
                let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
                if let Some(dt) = chrono::DateTime::from_timestamp(t, 0) {
                    lines.push(format!("{} Rp{}", dt.with_timezone(&offset).format("%d/%m"), thousands(c, 0)));
                }
            }
        }
        if !lines.is_empty() {
            // Cuma 5 hari terakhir; candle 1 bulan ada ~22 baris.
            let last5 = &lines[lines.len().saturating_sub(5)..];
            text += &format!("\n\n🕐 Terakhir: {}", last5.join(" · "));
        }
    }
    if let Some(t) = meta["regularMarketTime"].as_i64() {
        text += &format!("\n\n_{} WIB · Yahoo Finance (delay ±15 menit)_", wib_string(t));
    }
    text
}


/// Render chart garis harga 1 bulan jadi PNG (800x450), gaya gelap.
pub fn render_saham_chart(symbol: &str, r: &Value) -> Option<Vec<u8>> {
    use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
    use image::{ImageBuffer, Rgba};

    let closes: Vec<f64> = r["indicators"]["quote"][0]["close"]
        .as_array()?
        .iter()
        .filter_map(|c| c.as_f64())
        .collect();
    if closes.len() < 2 {
        return None;
    }
    let stamps: Vec<i64> = r["timestamp"]
        .as_array()
        .map(|a| a.iter().filter_map(|t| t.as_i64()).collect())
        .unwrap_or_default();

    let (w, h) = (800u32, 450u32);
    let bg = Rgba([13u8, 17, 23, 255]);
    let grid = Rgba([48u8, 54, 61, 255]);
    let up = closes[closes.len() - 1] >= closes[0];
    let line_col = if up { Rgba([46u8, 204, 113, 255]) } else { Rgba([231u8, 76, 60, 255]) };
    let fill_col = if up { Rgba([46u8, 204, 113, 60]) } else { Rgba([231u8, 76, 60, 60]) };
    let white = Rgba([240u8, 246, 252, 255]);
    let gray = Rgba([139u8, 148, 158, 255]);

    let mut img = ImageBuffer::from_pixel(w, h, bg);
    let (pad_l, pad_r, pad_t, pad_b) = (90f32, 30f32, 70f32, 50f32);
    let cw = w as f32 - pad_l - pad_r;
    let ch = h as f32 - pad_t - pad_b;
    let min = closes.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = closes.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let span = if (max - min).abs() < f64::EPSILON { 1.0 } else { max - min };
    let (lo, hi) = (min - span * 0.08, max + span * 0.08);
    let x_of = |i: usize| pad_l + cw * i as f32 / (closes.len() - 1) as f32;
    let y_of = |v: f64| pad_t + ch * (1.0 - ((v - lo) / (hi - lo)) as f32);

    // Grid horizontal 4 garis.
    for g in 0..=4 {
        let y = pad_t + ch * g as f32 / 4.0;
        for x in pad_l as u32..(w as f32 - pad_r) as u32 {
            img.put_pixel(x, y as u32, grid);
        }
    }
    // Area fill di bawah garis.
    for i in 0..closes.len() - 1 {
        let (x0, x1) = (x_of(i), x_of(i + 1));
        let (y0, y1) = (y_of(closes[i]), y_of(closes[i + 1]));
        let steps = ((x1 - x0).abs() as u32).max(1);
        for st in 0..=steps {
            let t = st as f32 / steps as f32;
            let x = (x0 + (x1 - x0) * t) as u32;
            let y = y0 + (y1 - y0) * t;
            for yy in y as u32..(pad_t + ch) as u32 {
                if x < w && yy < h {
                    let p = img.get_pixel_mut(x, yy);
                    let a = fill_col[3] as f32 / 255.0;
                    for c in 0..3 {
                        p[c] = (fill_col[c] as f32 * a + p[c] as f32 * (1.0 - a)) as u8;
                    }
                }
            }
        }
    }
    // Garis harga (tebal 3px).
    for i in 0..closes.len() - 1 {
        let (x0, y0) = (x_of(i), y_of(closes[i]));
        let (x1, y1) = (x_of(i + 1), y_of(closes[i + 1]));
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) as u32).max(1) * 2;
        for st in 0..=steps {
            let t = st as f32 / steps as f32;
            let x = x0 + (x1 - x0) * t;
            let y = y0 + (y1 - y0) * t;
            for dx in -1i32..=1 {
                for dy in -1i32..=1 {
                    let (px, py) = (x as i32 + dx, y as i32 + dy);
                    if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                        img.put_pixel(px as u32, py as u32, line_col);
                    }
                }
            }
        }
    }
    // Titik terakhir.
    let (lx, ly) = (x_of(closes.len() - 1), y_of(closes[closes.len() - 1]));
    for dx in -5i32..=5 {
        for dy in -5i32..=5 {
            if dx * dx + dy * dy <= 25 {
                let (px, py) = (lx as i32 + dx, ly as i32 + dy);
                if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                    img.put_pixel(px as u32, py as u32, white);
                }
            }
        }
    }

    // Teks: judul, harga, label sumbu.
    let font = ["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"]
        .iter()
        .find_map(|path| std::fs::read(path).ok().and_then(|b| FontVec::try_from_vec(b).ok()));
    if let Some(font) = font {
        let draw = |img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, text: &str, x: f32, y: f32, size: f32, col: Rgba<u8>| {
            let scale = PxScale::from(size);
            let scaled = font.as_scaled(scale);
            let mut cx = x;
            for c in text.chars() {
                let gid = font.glyph_id(c);
                if let Some(outline) = scaled.outline_glyph(gid.with_scale_and_position(scale, ab_glyph::point(cx, y))) {
                    let bounds = outline.px_bounds();
                    outline.draw(|gx, gy, cov| {
                        let px = bounds.min.x as i32 + gx as i32;
                        let py = bounds.min.y as i32 + gy as i32;
                        if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h && cov > 0.05 {
                            let p = img.get_pixel_mut(px as u32, py as u32);
                            for ch_i in 0..3 {
                                p[ch_i] = (col[ch_i] as f32 * cov + p[ch_i] as f32 * (1.0 - cov)) as u8;
                            }
                        }
                    });
                }
                cx += scaled.h_advance(gid);
            }
        };
        let meta = &r["meta"];
        let name = meta["longName"].as_str().or_else(|| meta["shortName"].as_str()).unwrap_or(symbol);
        let price = meta["regularMarketPrice"].as_f64().unwrap_or(closes[closes.len() - 1]);
        let prev = saham_prev_close(r, price);
        let pct = if prev != 0.0 { (price - prev) / prev * 100.0 } else { 0.0 };
        draw(&mut img, &format!("{symbol}  Rp{}", thousands(price, 0)), pad_l, 38.0, 30.0, white);
        draw(&mut img, &format!("{name}  {:+.2}% hari ini  |  1 bulan", pct), pad_l, 62.0, 17.0, gray);
        for g in 0..=4 {
            let v = hi - (hi - lo) * g as f64 / 4.0;
            let y = pad_t + ch * g as f32 / 4.0;
            draw(&mut img, &thousands(v, 0), 8.0, y + 5.0, 15.0, gray);
        }
        if stamps.len() >= 2 {
            let fmt = |t: i64| {
                let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
                chrono::DateTime::from_timestamp(t, 0)
                    .map(|dt| dt.with_timezone(&offset).format("%d %b").to_string())
                    .unwrap_or_default()
            };
            draw(&mut img, &fmt(stamps[0]), pad_l, h as f32 - 18.0, 15.0, gray);
            draw(&mut img, &fmt(stamps[stamps.len() - 1]), w as f32 - pad_r - 70.0, h as f32 - 18.0, 15.0, gray);
        }
    }

    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

async fn saham(ctx: &Ctx) -> anyhow::Result<()> {

    let p = &ctx.used_prefix;
    let arg = ctx.text.trim().to_uppercase();
    if arg.is_empty() || arg == "IHSG" {
        // Tanpa argumen / .ihsg: indeks IHSG.
        return match yahoo_chart("^JKSE").await {
            Ok(r) => {
                let text = format_saham("IHSG", &r);
                if let Some(png) = render_saham_chart("IHSG", &r) {
                    if setup::send_image(ctx.client(), ctx.chat(), png, Some(&text)).await.is_ok() {
                        return Ok(());
                    }
                }
                ctx.reply(text).await
            }
            Err(e) => ctx.reply(format!("❌ {e}")).await,
        };
    }
    if arg == "TOP" {
        let mut text = "📊 *SAHAM BLUE CHIP IDX*\n".to_string();
        for sym in ["BBCA", "BBRI", "BMRI", "TLKM", "ASII", "UNVR", "ICBP", "GOTO"] {
            match yahoo_chart(&format!("{sym}.JK")).await {
                Ok(r) => {
                    let meta = &r["meta"];
                    let price = meta["regularMarketPrice"].as_f64().unwrap_or(0.0);
                    let prev = saham_prev_close(&r, price);
                    let pct = if prev != 0.0 { (price - prev) / prev * 100.0 } else { 0.0 };
                    let arrow = if pct >= 0.0 { "🟢" } else { "🔴" };
                    text += &format!("\n*{sym}* Rp{} {arrow} {:+.2}%", thousands(price, 0), pct);
                }
                Err(_) => text += &format!("\n*{sym}* gagal diambil"),
            }
        }
        text += &format!("\n\n_{} WIB · Yahoo Finance_", wib_string(now_unix()));
        return ctx.reply(text).await;
    }
    // Simbol polos 4 huruf = saham IDX; yang sudah ada titik/indeks dipakai apa adanya.
    let symbol = if arg.contains('.') || arg.starts_with('^') {
        arg.clone()
    } else if arg.chars().all(|c| c.is_ascii_alphanumeric()) && arg.len() <= 6 {
        format!("{arg}.JK")
    } else {
        return ctx.reply(format!("📊 *SAHAM*\n\n`{p}saham <kode>` — contoh: `{p}saham BBCA`\n`{p}saham top` — blue chip IDX\n`{p}ihsg` — indeks IHSG")).await;
    };
    match yahoo_chart(&symbol).await {
        Ok(r) => {
            let text = format_saham(&arg, &r);
            if let Some(png) = render_saham_chart(&arg, &r) {
                if setup::send_image(ctx.client(), ctx.chat(), png, Some(&text)).await.is_ok() {
                    return Ok(());
                }
            }
            ctx.reply(text).await
        }
        Err(e) => ctx.reply(format!("❌ Saham {arg}: {e}. Kode IDX contohnya BBCA, BBRI, TLKM.")).await,
    }
}

#[cfg(test)]

mod tests {
    use super::*;

    #[test]
    fn nomor_dinormalisasi() {
        assert_eq!(normalize_number("0812-3456-7890").as_deref(), Some("6281234567890"));
        assert_eq!(normalize_number("+62 812 3456 7890").as_deref(), Some("6281234567890"));
        assert_eq!(normalize_number("12345"), None);
    }

    #[test]
    fn wastalk_target_mention_reply_nomor() {
        let map = vec![("123456789012345".to_string(), "6281234567890".to_string())];
        // Mention PN menang atas teks "@628…" dan nomor ketik.
        let t = resolve_wastalk_target(
            &["628999888777@s.whatsapp.net".into()],
            None,
            "@628999888777",
            &map,
        )
        .unwrap();
        assert_eq!(t.number.as_deref(), Some("628999888777"));
        assert_eq!(t.jid.to_string(), "628999888777@s.whatsapp.net");
        // Mention LID terpetakan ke nomor peserta grup.
        let t = resolve_wastalk_target(
            &["123456789012345@lid".into()],
            None,
            "@123456789012345",
            &map,
        )
        .unwrap();
        assert_eq!(t.number.as_deref(), Some("6281234567890"));
        assert_eq!(t.jid.to_string(), "6281234567890@s.whatsapp.net");
        // Mention LID tanpa pemetaan: lookup via JID LID, bukan
        // digit LID diperlakukan nomor telepon.
        let t = resolve_wastalk_target(&["999888777666555@lid".into()], None, "", &map).unwrap();
        assert_eq!(t.number, None);
        assert_eq!(t.jid.to_string(), "999888777666555@lid");
        // Reply: pengirim pesan yang di-quote (LID terpetakan / PN).
        let t = resolve_wastalk_target(&[], Some("123456789012345@lid"), "", &map).unwrap();
        assert_eq!(t.number.as_deref(), Some("6281234567890"));
        let t =
            resolve_wastalk_target(&[], Some("628111222333@s.whatsapp.net"), "", &map).unwrap();
        assert_eq!(t.number.as_deref(), Some("628111222333"));
        // Mention tidak valid dilewati, jatuh ke reply.
        let t = resolve_wastalk_target(
            &["12345@g.us".into()],
            Some("628111222333@s.whatsapp.net"),
            "",
            &map,
        )
        .unwrap();
        assert_eq!(t.number.as_deref(), Some("628111222333"));
        // Fallback nomor ketik format lokal.
        let t = resolve_wastalk_target(&[], None, "0812-3456-7890", &map).unwrap();
        assert_eq!(t.number.as_deref(), Some("6281234567890"));
        // Kosong semua -> tidak ada target.
        assert!(resolve_wastalk_target(&[], Some(""), "", &map).is_none());
        assert!(resolve_wastalk_target(&[], None, "halo", &map).is_none());
    }

    #[test]
    fn menfess_blokir_link_dan_nomor() {
        assert!(menfess_blocked_reason("cek https://situs-jahat.example").is_some());
        assert!(menfess_blocked_reason("hubungi 0812 3456 7890 ya").is_some());
        assert!(menfess_blocked_reason("wa.me/628123").is_some());
        assert!(menfess_blocked_reason("hai, aku suka senyum kamu").is_none());
        assert!(menfess_blocked_reason("kelas 12 juara 1 tahun 2026").is_none());
    }

    #[test]
    fn menfess_rate_limit_dan_parse() {
        let now = 1_000_000;
        let entries: Vec<MenfessEntry> = (0..3)
            .map(|i| MenfessEntry {
                sender: "6281".into(),
                target: "g".into(),
                time_unix: now - i * 60,
                message: "x".into(),
            })
            .collect();
        assert_eq!(menfess_remaining(&entries, "6281", now), 0);
        assert_eq!(menfess_remaining(&entries, "6282", now), 3);
        assert_eq!(menfess_remaining(&entries, "6281", now + 7200), 3);
        let (t, m) = parse_menfess_private("https://chat.whatsapp.com/AbC123 hai semua").unwrap();
        assert!(t.contains("chat.whatsapp.com"));
        assert_eq!(m, "hai semua");
        assert!(parse_menfess_private("hai semua apa kabar").is_none());
    }

    #[test]
    fn anime_format_dan_countdown() {
        let m = json!({
            "title": {"romaji": "Sousou no Frieren", "english": "Frieren"},
            "averageScore": 91, "episodes": 28, "status": "RELEASING",
            "genres": ["Adventure", "Drama"],
            "description": "<p>Elf mage &amp; party.</p>",
            "siteUrl": "https://anilist.co/anime/154587",
            "nextAiringEpisode": {"episode": 29, "timeUntilAiring": 90061}
        });
        let text = format_anime(&m);
        assert!(text.contains("Sousou no Frieren"));
        assert!(text.contains("91/100"));
        assert!(text.contains("Sedang tayang"));
        assert!(text.contains("Episode 29 tayang dalam 1 hari 1 jam"));
        assert!(text.contains("Elf mage & party."));
        assert_eq!(format_countdown(3661), "1 jam 1 menit");
    }

    #[test]
    fn crypto_format_angka() {
        assert_eq!(format_usd(45591.5), "$45.591,50");
        assert_eq!(format_usd(0.5), "$0.5000");
        assert_eq!(thousands(840099875.0, 0), "840.099.875");
        assert_eq!(thousands(-1234.5, 2), "-1.234,50");
    }

    #[test]
    fn saham_format() {
        let r = json!({
            "meta": {"longName": "PT Bank Central Asia Tbk", "regularMarketPrice": 5950.0,
                     "chartPreviousClose": 5975.0, "regularMarketDayHigh": 6050.0,
                     "regularMarketDayLow": 5950.0, "regularMarketVolume": 97035900.0,
                     "fiftyTwoWeekHigh": 8175.0, "fiftyTwoWeekLow": 4740.0,
                     "regularMarketTime": 1798017295},
            "timestamp": [1797991200],
            "indicators": {"quote": [{"close": [5950.0]}]}
        });
        let text = format_saham("BBCA", &r);
        assert!(text.contains("Bank Central Asia"));
        assert!(text.contains("Rp5.950"));
        assert!(text.contains("-25"));
        assert!(text.contains("97.035.900"));
    }

    #[test]
    fn saham_persen_harian_bukan_sebulan() {
        // chartPreviousClose (5600) = harga sebelum jendela 1 bulan.
        // Perubahan harian harus dari close kemarin (5900): +50, bukan +350.
        let r = json!({
            "meta": {"longName": "PT Bank Central Asia Tbk", "regularMarketPrice": 5950.0,
                     "chartPreviousClose": 5600.0, "regularMarketTime": 1798017295},
            "timestamp": [1797840000, 1797926400, 1798012800],
            "indicators": {"quote": [{"close": [5600.0, 5900.0, 5950.0]}]}
        });
        let text = format_saham("BBCA", &r);
        assert!(text.contains("+50"), "harus +50 dari close kemarin: {text}");
        assert!(!text.contains("+350"), "tidak boleh +350 dari sebulan lalu: {text}");
    }

    #[test]
    fn saham_chart_png() {
        let closes: Vec<f64> = (0..23).map(|i| 5600.0 + i as f64 * 15.0).collect();
        let stamps: Vec<i64> = (0..23).map(|i| 1797000000 + i * 86400).collect();
        let r = json!({
            "meta": {"longName": "PT Bank Central Asia Tbk", "regularMarketPrice": 5950.0,
                     "chartPreviousClose": 5975.0},
            "timestamp": stamps,
            "indicators": {"quote": [{"close": closes}]}
        });
        let png = render_saham_chart("BBCA", &r).expect("chart harus jadi");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 5000);
    }

    #[test]
    fn hotnews_parse_dedupe_urut() {
        let xml = r#"<rss><channel>
        <item><title><![CDATA[Berita Satu]]></title><link>https://a.example/1</link><pubDate>Mon, 21 Dec 2026 10:00:00 +0700</pubDate></item>
        <item><title>Berita Dua</title><link>https://a.example/2</link><pubDate>Mon, 21 Dec 2026 11:00:00 +0700</pubDate></item>
        </channel></rss>"#;
        let mut items = parse_news_rss(xml, "Antara", 8);
        assert_eq!(items.len(), 2);
        assert!(items[0].pub_unix > 0);
        // Duplikat judul dari sumber lain.
        items.push(NewsItem {
            source: "CNN".into(),
            title: "berita dua!".into(),
            link: "https://b.example/2".into(),
            pub_unix: items[1].pub_unix + 60,
        });
        let out = dedupe_news(items, 10);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].title.to_lowercase().trim_end_matches('!'), "berita dua");
    }
}
