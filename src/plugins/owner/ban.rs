//! Fitur banned user (owner only): `.ban`, `.unban`, `.listban`.
//!
//! Daftar ban persisten di `database/banned.json` (map nomor -> entri).
//! Nomor dinormalisasi ke digit polos; mention/quote yang berupa LID
//! disimpan apa adanya dan dicocokkan juga saat cek (sender_number PN
//! atau sender.user LID), jadi ban tetap kena walau nomor asli
//! pengirim tidak terlihat. Pengguna terbanned diabaikan diam-diam
//! di handle.rs sebelum dispatch perintah. Owner dan nomor bot
//! sendiri tidak bisa di-ban.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::auth::sqlite;
use crate::lib::handle::Ctx;
use crate::lib::setup;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct BanEntry {
    #[serde(default)]
    pub reason: String,
    /// Nomor owner yang melakukan ban.
    #[serde(default)]
    pub by: String,
    /// Waktu ban (epoch detik).
    #[serde(default)]
    pub at: u64,
}

pub type BanMap = BTreeMap<String, BanEntry>;

static LOCK: Mutex<()> = Mutex::const_new(());

/// Normalisasi nomor ke digit polos. Awalan 0 (format lokal ID)
/// diganti 62; digit LID dibiarkan apa adanya.
pub fn normalize_number(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(rest) = digits.strip_prefix('0') {
        if rest.len() >= 8 {
            return format!("62{rest}");
        }
    }
    digits
}

fn banned_path(database_dir: &str) -> PathBuf {
    Path::new(database_dir).join("banned.json")
}

/// Muat daftar ban. Toleran terhadap format array lama
/// (`["628...", ...]`) selain format map saat ini.
pub fn load_bans(path: &Path) -> BanMap {
    let Ok(text) = std::fs::read_to_string(path) else {
        return BanMap::new();
    };
    if let Ok(map) = serde_json::from_str::<BanMap>(&text) {
        return map
            .into_iter()
            .map(|(k, v)| (normalize_number(&k), v))
            .filter(|(k, _)| !k.is_empty())
            .collect();
    }
    if let Ok(list) = serde_json::from_str::<Vec<String>>(&text) {
        return list
            .into_iter()
            .map(|n| (normalize_number(&n), BanEntry::default()))
            .filter(|(k, _)| !k.is_empty())
            .collect();
    }
    BanMap::new()
}

/// Simpan daftar ban (tulis temp lalu rename agar pembaca
/// per-pesan tidak pernah melihat file setengah tertulis).
pub fn save_bans(path: &Path, bans: &BanMap) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(bans).unwrap_or_else(|_| "{}".into());
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

/// Apakah salah satu identitas pengirim (nomor PN dan/atau user LID)
/// ada di daftar ban?
pub fn is_banned_in(bans: &BanMap, identifiers: &[&str]) -> bool {
    identifiers
        .iter()
        .map(|id| normalize_number(id))
        .any(|id| !id.is_empty() && bans.contains_key(&id))
}

/// Cek ban untuk satu pesan; dipanggil handle.rs tiap pesan masuk.
/// File kecil dan dibaca ulang seperti owner.json/premium.json,
/// jadi ban/unban langsung berlaku tanpa restart.
pub fn is_banned(database_dir: &str, sender_number: &str, sender_user: &str) -> bool {
    let bans = load_bans(&banned_path(database_dir));
    if bans.is_empty() {
        return false;
    }
    is_banned_in(&bans, &[sender_number, sender_user])
}

#[derive(Debug, PartialEq)]
pub enum BanOutcome {
    Banned,
    AlreadyBanned,
    /// Target adalah owner / nomor bot sendiri.
    Protected,
    Invalid,
}

/// Tambahkan target ke daftar ban. `protected` berisi nomor owner +
/// nomor bot (sudah ternormalisasi atau belum, dinormalisasi di sini).
pub fn ban_number(
    bans: &mut BanMap,
    target_raw: &str,
    reason: &str,
    by: &str,
    at: u64,
    protected: &[String],
) -> BanOutcome {
    let target = normalize_number(target_raw);
    if target.len() < 8 {
        return BanOutcome::Invalid;
    }
    if protected.iter().any(|p| normalize_number(p) == target) {
        return BanOutcome::Protected;
    }
    if bans.contains_key(&target) {
        return BanOutcome::AlreadyBanned;
    }
    bans.insert(
        target,
        BanEntry {
            reason: reason.trim().to_string(),
            by: normalize_number(by),
            at,
        },
    );
    BanOutcome::Banned
}

/// Hapus target dari daftar ban. True bila memang ada yang terhapus.
pub fn unban_number(bans: &mut BanMap, target_raw: &str) -> bool {
    bans.remove(&normalize_number(target_raw)).is_some()
}

/// Resolusi target + alasan, konsisten dengan kick/promote:
/// mention pertama, lalu quoted sender, lalu argumen nomor.
/// Sisa argumen setelah token target menjadi alasan.
pub fn resolve_target(
    mentioned_jid: &[String],
    quoted_sender: Option<&str>,
    args: &[String],
) -> Option<(String, String)> {
    // Token argumen pertama yang merupakan target (@mention/nomor)
    // dibuang dari alasan; argumen lain dipertahankan.
    let reason_from = |skip_first: bool| -> String {
        let start = if skip_first && !args.is_empty() { 1 } else { 0 };
        args[start..].join(" ").trim().to_string()
    };
    let first_arg_is_target = args
        .first()
        .map(|a| {
            let d = normalize_number(a);
            a.starts_with('@') || d.len() >= 8
        })
        .unwrap_or(false);

    if let Some(m) = mentioned_jid.first() {
        let digits = normalize_number(m.split('@').next().unwrap_or(m));
        if digits.len() >= 8 {
            return Some((digits, reason_from(first_arg_is_target)));
        }
    }
    if let Some(q) = quoted_sender {
        let digits = normalize_number(q.split('@').next().unwrap_or(q));
        if digits.len() >= 8 {
            return Some((digits, reason_from(first_arg_is_target)));
        }
    }
    let digits = normalize_number(args.first().map(|s| s.as_str()).unwrap_or(""));
    if digits.len() >= 8 {
        return Some((digits, reason_from(true)));
    }
    None
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Nomor yang tidak boleh di-ban: semua owner (config + owner.json),
/// nomor pairing, identitas bot (PN + LID), dan pengirim perintah
/// ini sendiri (owner yang sedang menjalankan .ban).
fn protected_numbers(ctx: &Ctx) -> Vec<String> {
    let mut out: Vec<String> = ctx.state.config.owner.clone();
    out.extend(sqlite::owner_numbers(&ctx.state.config.database_dir));
    if !ctx.state.config.pairing_number.is_empty() {
        out.push(ctx.state.config.pairing_number.clone());
    }
    if let Some(pn) = ctx.client().pn() {
        out.push(pn.user.to_string());
    }
    if let Some(lid) = ctx.client().lid() {
        out.push(lid.user.to_string());
    }
    out.push(ctx.m.sender_number.clone());
    out.push(ctx.m.sender.user.to_string());
    out.retain(|n| !normalize_number(n).is_empty());
    out
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let cmd = ctx.command.as_str();
    let path = banned_path(&ctx.state.config.database_dir);

    if matches!(cmd, "listban" | "banlist") {
        let bans = load_bans(&path);
        if bans.is_empty() {
            return ctx.reply("✅ Tidak ada pengguna yang di-ban.").await;
        }
        let mut text = format!("🚫 *Daftar Banned* ({})\n", bans.len());
        for (number, entry) in &bans {
            text += &format!("\n• @{number}");
            if !entry.reason.is_empty() {
                text += &format!(" — {}", entry.reason);
            }
        }
        let mentions: Vec<String> = bans
            .keys()
            .map(|n| format!("{n}@s.whatsapp.net"))
            .collect();
        return setup::send_text_mentions(ctx.client(), ctx.chat(), &text, mentions).await;
    }

    let quoted_sender = ctx.m.quoted.as_ref().map(|q| q.sender.as_str());
    let Some((target, reason)) = resolve_target(&ctx.m.mentioned_jid, quoted_sender, &ctx.args)
    else {
        return ctx
            .reply(format!(
                "📌 Contoh: {p}{cmd} @user [alasan]\n(atau reply pesan orangnya, atau {p}{cmd} 628xxxxxxxxxx [alasan])",
                p = ctx.used_prefix
            ))
            .await;
    };

    let _guard = LOCK.lock().await;
    let mut bans = load_bans(&path);
    match cmd {
        "ban" => {
            let protected = protected_numbers(ctx);
            match ban_number(
                &mut bans,
                &target,
                &reason,
                &ctx.m.sender_number,
                now_secs(),
                &protected,
            ) {
                BanOutcome::Banned => {
                    save_bans(&path, &bans)?;
                    let mut text = format!("🚫 @{target} berhasil di-ban.");
                    if !reason.is_empty() {
                        text += &format!("\n📝 Alasan: {reason}");
                    }
                    text += "\nSemua perintah dari nomor itu akan diabaikan.";
                    setup::send_text_mentions(
                        ctx.client(),
                        ctx.chat(),
                        &text,
                        vec![format!("{target}@s.whatsapp.net")],
                    )
                    .await
                }
                BanOutcome::AlreadyBanned => {
                    ctx.reply(format!("ℹ️ @{target} sudah ada di daftar ban."))
                        .await
                }
                BanOutcome::Protected => {
                    ctx.reply("❌ Owner dan nomor bot sendiri tidak bisa di-ban!")
                        .await
                }
                BanOutcome::Invalid => ctx.reply("❌ Nomor target tidak valid.").await,
            }
        }
        "unban" => {
            if unban_number(&mut bans, &target) {
                save_bans(&path, &bans)?;
                setup::send_text_mentions(
                    ctx.client(),
                    ctx.chat(),
                    &format!("✅ @{target} berhasil di-unban."),
                    vec![format!("{target}@s.whatsapp.net")],
                )
                .await
            } else {
                ctx.reply(format!("ℹ️ @{target} tidak ada di daftar ban."))
                    .await
            }
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("asuma-ban-test-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("banned.json")
    }

    #[test]
    fn normalize_local_and_jid() {
        assert_eq!(normalize_number("0812-3456-7890"), "6281234567890");
        assert_eq!(normalize_number("+62 812 3456 7890"), "6281234567890");
        assert_eq!(normalize_number("6281234567890@s.whatsapp.net"), "6281234567890");
        assert_eq!(normalize_number(""), "");
    }

    #[test]
    fn ban_unban_list_persistence() {
        let path = temp_path("persist");
        let _ = std::fs::remove_file(&path);
        let mut bans = load_bans(&path);
        assert!(bans.is_empty());

        let protected = vec!["6281111111111".to_string()];
        assert_eq!(
            ban_number(&mut bans, "0812-3456-7890", "spam", "6281111111111", 42, &protected),
            BanOutcome::Banned
        );
        // Ban kedua kali nomor yang sama (format lain) -> sudah terban.
        assert_eq!(
            ban_number(&mut bans, "6281234567890", "lagi", "6281111111111", 43, &protected),
            BanOutcome::AlreadyBanned
        );
        save_bans(&path, &bans).unwrap();

        // Muat ulang dari disk: entri + alasan bertahan.
        let loaded = load_bans(&path);
        assert_eq!(loaded.len(), 1);
        let entry = loaded.get("6281234567890").unwrap();
        assert_eq!(entry.reason, "spam");
        assert_eq!(entry.by, "6281111111111");
        assert_eq!(entry.at, 42);

        // Unban format lokal, lalu unban lagi -> false.
        let mut bans = loaded;
        assert!(unban_number(&mut bans, "081234567890"));
        assert!(!unban_number(&mut bans, "6281234567890"));
        save_bans(&path, &bans).unwrap();
        assert!(load_bans(&path).is_empty());
    }

    #[test]
    fn load_tolerates_array_format() {
        let path = temp_path("array");
        std::fs::write(&path, r#"["6281234567890", "0813-9999-8888"]"#).unwrap();
        let bans = load_bans(&path);
        assert!(bans.contains_key("6281234567890"));
        assert!(bans.contains_key("6281399998888"));
    }

    #[test]
    fn owner_and_self_protection() {
        let mut bans = BanMap::new();
        // Owner di config + nomor bot sendiri.
        let protected = vec![
            "6281111111111".to_string(),
            "6283197254159".to_string(),
        ];
        assert_eq!(
            ban_number(&mut bans, "081111111111", "", "x", 1, &protected),
            BanOutcome::Protected
        );
        assert_eq!(
            ban_number(&mut bans, "6283197254159", "", "x", 1, &protected),
            BanOutcome::Protected
        );
        assert!(bans.is_empty());
        // Nomor terlalu pendek ditolak.
        assert_eq!(
            ban_number(&mut bans, "12345", "", "x", 1, &protected),
            BanOutcome::Invalid
        );
    }

    #[test]
    fn banned_check_matches_pn_or_lid() {
        let mut bans = BanMap::new();
        ban_number(&mut bans, "6281234567890", "spam", "owner", 1, &[]);
        ban_number(&mut bans, "123456789012345", "", "owner", 1, &[]); // LID
        assert!(is_banned_in(&bans, &["6281234567890", "999"]));
        assert!(is_banned_in(&bans, &["", "123456789012345"]));
        assert!(!is_banned_in(&bans, &["6289999999999", "888"]));
        assert!(!is_banned_in(&bans, &["", ""]));
    }

    #[test]
    fn resolve_target_mention_quote_number() {
        let args = vec!["@6281234567890".into(), "spam".into(), "terus".into()];
        let (target, reason) = resolve_target(
            &["6281234567890@s.whatsapp.net".into()],
            None,
            &args,
        )
        .unwrap();
        assert_eq!(target, "6281234567890");
        assert_eq!(reason, "spam terus");

        // Reply pesan orangnya, argumen murni alasan.
        let args = vec!["berisik".into()];
        let (target, reason) =
            resolve_target(&[], Some("6281399998888@s.whatsapp.net"), &args).unwrap();
        assert_eq!(target, "6281399998888");
        assert_eq!(reason, "berisik");

        // Nomor lokal langsung.
        let args = vec!["0812-3456-7890".into(), "alasan".into()];
        let (target, reason) = resolve_target(&[], None, &args).unwrap();
        assert_eq!(target, "6281234567890");
        assert_eq!(reason, "alasan");

        // Tanpa target valid.
        assert!(resolve_target(&[], None, &["halo".into()]).is_none());
        assert!(resolve_target(&[], None, &[]).is_none());
    }
}
