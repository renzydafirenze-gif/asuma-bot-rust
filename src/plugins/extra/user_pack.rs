//! User/RPG basics hasil porting plugins/user + rpg (wa-bot-rust-src):
//! daftar, profile, koin, exp, level, daily, leaderboard, transfer.
//! Data persisten JSON di database/users.json (pola group_settings).

use std::collections::HashMap;
use std::path::PathBuf;
use tokio::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::lib::handle::Ctx;

pub const COMMANDS: &[&str] = &[
    "daftar", "register", "unreg", "profile", "profil", "koin", "exp", "level", "daily",
    "leaderboard", "lb", "transfer",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub name: String,
    #[serde(default)]
    pub age: u32,
    #[serde(default)]
    pub koin: i64,
    #[serde(default)]
    pub exp: i64,
    #[serde(default)]
    pub last_daily: u64,
    #[serde(default)]
    pub registered_at: u64,
    /// False setelah .unreg: record dipertahankan (tombstone) agar
    /// bonus daftar/daily tidak bisa di-mint ulang dengan daftar lagi.
    #[serde(default = "default_true")]
    pub registered: bool,
    // --- RPG (rpg_pack.rs); semua default agar record lama termuat ---
    #[serde(default)]
    pub bank: i64,
    #[serde(default)]
    pub last_interest: u64,
    #[serde(default = "default_health")]
    pub health: i64,
    #[serde(default = "default_health")]
    pub energi: i64,
    #[serde(default)]
    pub last_regen: u64,
    #[serde(default)]
    pub inventory: HashMap<String, i64>,
    #[serde(default)]
    pub cooldowns: HashMap<String, u64>,
    #[serde(default = "default_level_reward")]
    pub rewarded_level: i64,
}

fn default_health() -> i64 {
    100
}

fn default_level_reward() -> i64 {
    1
}

fn default_true() -> bool {
    true
}

impl User {
    pub fn level(&self) -> i64 {
        level_from_exp(self.exp)
    }
}

pub fn level_from_exp(exp: i64) -> i64 {
    // Level naik tiap 100 exp, melambat: level = sqrt(exp/100)+1.
    if exp <= 0 {
        return 1;
    }
    ((exp as f64 / 100.0).sqrt() as i64) + 1
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn users_path(ctx: &Ctx) -> PathBuf {
    PathBuf::from(&ctx.state.config.database_dir).join("users.json")
}

pub(crate) static LOCK: Mutex<()> = Mutex::const_new(());

pub(crate) fn load(ctx: &Ctx) -> HashMap<String, User> {
    std::fs::read_to_string(users_path(ctx))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub(crate) fn save(ctx: &Ctx, users: &HashMap<String, User>) {
    let path = users_path(ctx);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(users) {
        let _ = std::fs::write(path, s);
    }
}

pub(crate) fn key(ctx: &Ctx) -> String {
    if ctx.m.sender_number.is_empty() {
        ctx.m.sender.user.to_string()
    } else {
        ctx.m.sender_number.clone()
    }
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    let _guard = LOCK.lock().await;
    let mut users = load(ctx);
    let me = key(ctx);
    match cmd {
        "daftar" | "register" => {
            if users.get(&me).map(|u| u.registered).unwrap_or(false) {
                ctx.reply("✅ Kamu sudah terdaftar! Ketik .profile untuk lihat profilmu.")
                    .await?;
                return Ok(true);
            }
            // Format: .daftar Nama.Umur  (umur opsional)
            let raw = ctx.text.trim();
            let (name, age) = match raw.rsplit_once('.') {
                Some((n, a)) if a.trim().parse::<u32>().is_ok() => {
                    (n.trim().to_string(), a.trim().parse().unwrap_or(0))
                }
                _ if !raw.is_empty() => (raw.to_string(), 0),
                _ => (ctx.m.push_name.clone(), 0),
            };
            // Cap + sanitasi: nama tampil di leaderboard lintas grup.
            let name: String = name
                .chars()
                .filter(|c| !c.is_control() && *c != '@')
                .take(64)
                .collect::<String>()
                .trim()
                .to_string();
            let name = if name.is_empty() { "Pengguna".into() } else { name };
            // Daftar ulang setelah unreg: aktifkan record lama, koin/
            // exp/last_daily dipertahankan, tanpa bonus baru.
            if let Some(u) = users.get_mut(&me) {
                u.registered = true;
                u.name = name.clone();
                if age > 0 {
                    u.age = age;
                }
                save(ctx, &users);
                ctx.reply(format!(
                    "🎉 *Akun diaktifkan lagi!*\n\n👤 Nama: {name}\n🪙 Koin: {} (bonus daftar hanya sekali)",
                    users[&me].koin
                ))
                .await?;
                return Ok(true);
            }
            users.insert(
                me.clone(),
                User {
                    name: name.clone(),
                    age,
                    koin: 100,
                    exp: 0,
                    last_daily: 0,
                    registered_at: now_secs(),
                    registered: true,
                    bank: 0,
                    last_interest: 0,
                    health: 100,
                    energi: 100,
                    last_regen: now_secs(),
                    inventory: HashMap::new(),
                    cooldowns: HashMap::new(),
                    rewarded_level: 1,
                },
            );
            save(ctx, &users);
            ctx.reply(format!(
                "🎉 *Pendaftaran berhasil!*\n\n👤 Nama: {name}\n🎂 Umur: {}\n🪙 Bonus: 100 koin\n\nKetik .daily untuk klaim hadiah harian!",
                if age > 0 { age.to_string() } else { "-".into() }
            ))
            .await?;
        }
        "unreg" => {
            match users.get_mut(&me) {
                Some(u) if u.registered => {
                    u.registered = false;
                    save(ctx, &users);
                    ctx.reply("🗑️ Akunmu dinonaktifkan. Ketik .daftar untuk mengaktifkan lagi (koin & daily tetap tercatat).")
                        .await?;
                }
                _ => {
                    ctx.reply("❌ Kamu belum terdaftar.").await?;
                }
            }
        }
        "profile" | "profil" | "koin" | "exp" | "level" => {
            match users.get(&me).filter(|u| u.registered) {
                Some(u) => {
                    ctx.reply(format!(
                        "👤 *Profil*\n\nNama: {}\nUmur: {}\n🪙 Koin: {}\n🏦 Bank: {}\n✨ Exp: {}\n⭐ Level: {}\n❤️ HP: {}\n⚡ Energi: {}",
                        u.name,
                        if u.age > 0 { u.age.to_string() } else { "-".into() },
                        u.koin,
                        u.bank,
                        u.exp,
                        u.level(),
                        u.health,
                        u.energi
                    ))
                    .await?;
                }
                None => {
                    ctx.reply("❌ Kamu belum terdaftar. Ketik .daftar <nama>.<umur>")
                        .await?;
                }
            }
        }
        "daily" => {
            let now = now_secs();
            match users.get_mut(&me).filter(|u| u.registered) {
                Some(u) => {
                    if now.saturating_sub(u.last_daily) < 86_400 && u.last_daily > 0 {
                        let sisa = 86_400 - (now - u.last_daily);
                        ctx.reply(format!(
                            "⏳ Daily sudah diklaim. Coba lagi dalam {} jam {} menit.",
                            sisa / 3600,
                            (sisa % 3600) / 60
                        ))
                        .await?;
                    } else {
                        u.last_daily = now;
                        u.koin = u.koin.saturating_add(250);
                        let naik = super::rpg_pack::grant_exp(u, 50);
                        let (koin, exp) = (u.koin, u.exp);
                        save(ctx, &users);
                        ctx.reply(format!(
                            "🎁 *Daily diklaim!* +250 koin, +50 exp{naik}\n🪙 Koin: {koin}\n✨ Exp: {exp}"
                        ))
                        .await?;
                    }
                }
                None => {
                    ctx.reply("❌ Kamu belum terdaftar. Ketik .daftar <nama>.<umur>")
                        .await?;
                }
            }
        }
        "leaderboard" | "lb" => {
            let mut list: Vec<(&String, &User)> =
                users.iter().filter(|(_, u)| u.registered).collect();
            list.sort_by_key(|(_, u)| std::cmp::Reverse(u.exp));
            if list.is_empty() {
                ctx.reply("🏆 Belum ada pengguna terdaftar.").await?;
            } else {
                let mut text = "🏆 *Leaderboard*\n".to_string();
                for (i, (_, u)) in list.iter().take(10).enumerate() {
                    text += &format!(
                        "\n{}. {} — Level {} ({} exp, {} koin)",
                        i + 1,
                        u.name,
                        u.level(),
                        u.exp,
                        u.koin
                    );
                }
                ctx.reply(text).await?;
            }
        }
        "transfer" => {
            // .transfer @user <jumlah>
            let amount: i64 = ctx
                .args
                .iter()
                .filter_map(|a| a.parse::<i64>().ok())
                .next()
                .unwrap_or(0);
            let target = ctx
                .m
                .mentioned_jid
                .first()
                .map(|j| j.split('@').next().unwrap_or("").to_string())
                .unwrap_or_default();
            if amount <= 0 || target.is_empty() {
                ctx.reply("❌ Format: .transfer @user <jumlah koin>").await?;
            } else if !users.get(&me).map(|u| u.registered).unwrap_or(false)
                || !users.get(&target).map(|u| u.registered).unwrap_or(false)
            {
                ctx.reply("❌ Kamu dan penerima harus sama-sama terdaftar (.daftar).")
                    .await?;
            } else if users[&me].koin < amount {
                ctx.reply("❌ Koinmu tidak cukup.").await?;
            } else {
                users.get_mut(&me).unwrap().koin -= amount;
                users.get_mut(&target).unwrap().koin += amount;
                save(ctx, &users);
                ctx.reply(format!("✅ Transfer {amount} koin berhasil!"))
                    .await?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_naik_dari_exp() {
        assert_eq!(level_from_exp(0), 1);
        assert_eq!(level_from_exp(100), 2);
        assert_eq!(level_from_exp(400), 3);
        assert_eq!(level_from_exp(10_000), 11);
    }
}
