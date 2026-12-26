//! Limit harian perintah: user biasa 50/hari, premium 500/hari,
//! owner tanpa batas. Pemakaian disimpan per tanggal WIB di
//! database/limit_usage.json dan otomatis reset saat tanggal
//! berganti (jam 00.00 WIB). Kuota bisa diubah owner lewat
//! .setlimit <biasa> <premium> (database/limit_config.json).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::lib::handle::Ctx;

pub const DEFAULT_FREE: u32 = 50;
pub const DEFAULT_PREMIUM: u32 = 1000;

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct LimitConfig {
    pub free: u32,
    pub premium: u32,
}

impl Default for LimitConfig {
    fn default() -> Self {
        Self {
            free: DEFAULT_FREE,
            premium: DEFAULT_PREMIUM,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Usage {
    date: String,
    users: HashMap<String, u32>,
}

fn config_path(db_dir: &Path) -> PathBuf {
    db_dir.join("limit_config.json")
}

fn usage_path(db_dir: &Path) -> PathBuf {
    db_dir.join("limit_usage.json")
}

pub fn config(db_dir: &Path) -> LimitConfig {
    std::fs::read_to_string(config_path(db_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(db_dir: &Path, cfg: LimitConfig) -> anyhow::Result<()> {
    std::fs::create_dir_all(db_dir)?;
    std::fs::write(config_path(db_dir), serde_json::to_string_pretty(&cfg)?)?;
    Ok(())
}

/// Tanggal hari ini zona WIB (UTC+7), format YYYY-MM-DD.
pub fn today_wib() -> String {
    let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
    chrono::Utc::now()
        .with_timezone(&offset)
        .format("%Y-%m-%d")
        .to_string()
}

fn load_usage(db_dir: &Path, today: &str) -> Usage {
    let usage: Usage = std::fs::read_to_string(usage_path(db_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if usage.date == today {
        usage
    } else {
        // Tanggal berganti = lewat jam 00.00 WIB: reset semua.
        Usage {
            date: today.to_string(),
            users: HashMap::new(),
        }
    }
}

fn save_usage(db_dir: &Path, usage: &Usage) {
    let _ = std::fs::create_dir_all(db_dir);
    if let Ok(s) = serde_json::to_string(usage) {
        let _ = std::fs::write(usage_path(db_dir), s);
    }
}

pub fn quota(db_dir: &Path, is_prem: bool) -> u32 {
    let cfg = config(db_dir);
    if is_prem {
        cfg.premium
    } else {
        cfg.free
    }
}

/// Sisa limit hari ini (tanpa mengurangi).
pub fn remaining(db_dir: &Path, user: &str, is_prem: bool) -> u32 {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    remaining_locked(db_dir, user, is_prem, &today_wib())
}

fn remaining_locked(db_dir: &Path, user: &str, is_prem: bool, today: &str) -> u32 {
    let usage = load_usage(db_dir, today);
    let used = usage.users.get(user).copied().unwrap_or(0);
    quota(db_dir, is_prem).saturating_sub(used)
}

/// Kurangi 1 limit. Err(()) bila sudah habis.
pub fn consume(db_dir: &Path, user: &str, is_prem: bool) -> Result<u32, ()> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    consume_locked(db_dir, user, is_prem, &today_wib())
}

fn consume_locked(db_dir: &Path, user: &str, is_prem: bool, today: &str) -> Result<u32, ()> {
    let mut usage = load_usage(db_dir, today);
    let used = usage.users.get(user).copied().unwrap_or(0);
    let quota = quota(db_dir, is_prem);
    if used >= quota {
        save_usage(db_dir, &usage);
        return Err(());
    }
    usage.users.insert(user.to_string(), used + 1);
    save_usage(db_dir, &usage);
    Ok(quota - used - 1)
}

/// ID pemakai limit: nomor HP bila ada, selain itu ID LID.
pub fn user_id(ctx: &Ctx) -> String {
    if ctx.m.sender_number.is_empty() {
        ctx.m.sender.user.to_string()
    } else {
        ctx.m.sender_number.clone()
    }
}

/// Label limit untuk menu: "∞" owner, selain itu "sisa/kuota".
pub fn menu_label(ctx: &Ctx) -> String {
    if ctx.is_owner {
        return "∞".to_string();
    }
    let db_dir = Path::new(&ctx.state.config.database_dir);
    format!(
        "{}/{}",
        remaining(db_dir, &user_id(ctx), ctx.is_prem),
        quota(db_dir, ctx.is_prem)
    )
}

/// Perintah .limit / .ceklimit (cek sisa, tidak memotong limit)
/// dan .setlimit <biasa> <premium> khusus owner.
pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let db_dir = ctx.state.config.database_dir.clone();
    if ctx.command == "setlimit" {
        if !ctx.is_owner {
            ctx.reply("❌ Owner only!").await?;
            return Ok(());
        }
        let free = ctx.args.first().and_then(|a| a.parse::<u32>().ok());
        let premium = ctx.args.get(1).and_then(|a| a.parse::<u32>().ok());
        match (free, premium) {
            (Some(free), Some(premium)) => {
                save_config(Path::new(&db_dir), LimitConfig { free, premium })?;
                ctx.reply(format!(
                    "⚙️ Limit harian diatur: user biasa *{free}*/hari, premium *{premium}*/hari. Reset tiap jam 00.00 WIB."
                ))
                .await?;
            }
            _ => {
                let cfg = config(Path::new(&db_dir));
                ctx.reply(format!(
                    "⚙️ *LIMIT HARIAN*\n\nUser biasa: {}/hari\nPremium: {}/hari\nOwner: ∞\nReset: jam 00.00 WIB\n\nAtur: {}setlimit <biasa> <premium>",
                    cfg.free, cfg.premium, ctx.used_prefix
                ))
                .await?;
            }
        }
        return Ok(());
    }
    if ctx.is_owner {
        ctx.reply("♾️ Limit kamu *tanpa batas* (owner).").await?;
        return Ok(());
    }
    let quota = quota(Path::new(&db_dir), ctx.is_prem);
    let left = remaining(Path::new(&db_dir), &user_id(ctx), ctx.is_prem);
    let role = if ctx.is_prem { "Premium" } else { "User biasa" };
    ctx.reply(format!(
        "📊 *LIMIT HARIAN*\n\nStatus: {role}\nTerpakai: {}/{quota}\nSisa: *{left}*\nReset: jam 00.00 WIB{}",
        quota - left,
        if ctx.is_prem {
            ""
        } else {
            "\n\n💎 User premium dapat limit jauh lebih banyak."
        }
    ))
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "asuma-limit-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn limit_habis_dan_reset_tanggal() {
        let dir = tmp();
        save_config(&dir, LimitConfig { free: 2, premium: 5 }).unwrap();
        assert_eq!(consume_locked(&dir, "6281", false, "2026-12-26"), Ok(1));
        assert_eq!(consume_locked(&dir, "6281", false, "2026-12-26"), Ok(0));
        assert_eq!(consume_locked(&dir, "6281", false, "2026-12-26"), Err(()));
        // User lain tidak ikut habis.
        assert_eq!(remaining_locked(&dir, "6282", false, "2026-12-26"), 2);
        // Tanggal berganti (lewat 00.00 WIB): reset penuh.
        assert_eq!(remaining_locked(&dir, "6281", false, "2026-12-27"), 2);
        assert_eq!(consume_locked(&dir, "6281", false, "2026-12-27"), Ok(1));
    }

    #[test]
    fn premium_lebih_banyak() {
        let dir = tmp();
        assert_eq!(quota(&dir, false), DEFAULT_FREE);
        assert_eq!(quota(&dir, true), DEFAULT_PREMIUM);
        assert!(DEFAULT_PREMIUM > DEFAULT_FREE);
    }
}
