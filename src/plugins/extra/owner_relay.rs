//! Relay chat owner lewat bot (order Renzy 2026-12-26): user
//! melapor/chat owner pakai .lapor, bot meneruskan ke DM owner;
//! owner membalas pakai .balas <id> <pesan>, bot meneruskan ke
//! user. Nomor pribadi owner tidak pernah ditampilkan ke user.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use whatsapp_rust::prelude::*;

use crate::auth::sqlite;
use crate::lib::handle::Ctx;
use crate::lib::setup;

pub const COMMANDS: &[&str] = &[
    "lapor", "chatowner", "bugreport", "laporbug", "balas", "replyowner",
];

/// Jeda minimum antar laporan dari user yang sama (detik).
const COOLDOWN_SECS: i64 = 60;
/// Panjang maksimum pesan laporan.
const MAX_LEN: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Ticket {
    /// JID tujuan balasan (chat asal laporan).
    chat_jid: String,
    sender_number: String,
    name: String,
    ts: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RelayState {
    next_id: u64,
    tickets: BTreeMap<u64, Ticket>,
    /// sender_number -> ts laporan terakhir (cooldown).
    last_report: BTreeMap<String, i64>,
}

fn state_path(database_dir: &str) -> PathBuf {
    PathBuf::from(database_dir).join("owner_relay.json")
}

fn load(database_dir: &str) -> RelayState {
    std::fs::read_to_string(state_path(database_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(database_dir: &str, st: &RelayState) {
    if let Ok(json) = serde_json::to_string(st) {
        let _ = std::fs::write(state_path(database_dir), json);
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Nomor-nomor owner (config + database), tanpa duplikat.
fn owner_numbers(ctx: &Ctx) -> Vec<String> {
    let mut numbers = ctx.state.config.owner.clone();
    for n in sqlite::owner_numbers(&ctx.state.config.database_dir) {
        if !numbers.contains(&n) {
            numbers.push(n);
        }
    }
    numbers
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if !COMMANDS.contains(&ctx.command.as_str()) {
        return Ok(false);
    }
    match ctx.command.as_str() {
        "balas" | "replyowner" => balas(ctx).await?,
        _ => lapor(ctx).await?,
    }
    Ok(true)
}

async fn lapor(ctx: &Ctx) -> anyhow::Result<()> {
    let p = &ctx.used_prefix;
    let text = ctx.text.trim();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "📩 *CHAT OWNER LEWAT BOT*\n\nKirim laporan bug / pertanyaan ke owner tanpa chat langsung:\n`{p}lapor <pesan kamu>`\n\nContoh: `{p}lapor kak fitur .play error`\nBalasan owner akan dikirim bot ke chat ini."
            ))
            .await;
    }
    if text.chars().count() > MAX_LEN {
        return ctx
            .reply(format!(
                "❌ Pesan terlalu panjang (maks {MAX_LEN} karakter)."
            ))
            .await;
    }
    if ctx.is_owner {
        return ctx
            .reply("👑 Kamu owner-nya sendiri, nggak perlu lapor ke diri sendiri.")
            .await;
    }
    let owners = owner_numbers(ctx);
    if owners.is_empty() {
        return ctx
            .reply("❌ Nomor owner belum diatur di config bot.")
            .await;
    }

    let db = ctx.state.config.database_dir.clone();
    let mut st = load(&db);
    let now = now_secs();
    let sender_key = if ctx.m.sender_number.is_empty() {
        ctx.m.sender.user.to_string()
    } else {
        ctx.m.sender_number.clone()
    };
    if let Some(&last) = st.last_report.get(&sender_key) {
        let wait = COOLDOWN_SECS - (now - last);
        if wait > 0 {
            return ctx
                .reply(format!(
                    "⏳ Tunggu {wait} detik lagi sebelum kirim laporan berikutnya."
                ))
                .await;
        }
    }

    st.next_id += 1;
    let id = st.next_id;
    let name = if ctx.m.push_name.trim().is_empty() {
        "Tanpa nama".to_string()
    } else {
        ctx.m.push_name.trim().to_string()
    };
    st.tickets.insert(
        id,
        Ticket {
            chat_jid: ctx.chat().to_string(),
            sender_number: ctx.m.sender_number.clone(),
            name: name.clone(),
            ts: now,
        },
    );
    st.last_report.insert(sender_key, now);
    save(&db, &st);

    let from = if ctx.m.sender_number.is_empty() {
        format!("{name} (nomor tersembunyi/LID)")
    } else {
        format!("{name} (+{})", ctx.m.sender_number)
    };
    let where_ = if ctx.m.is_group {
        if ctx.group_name.trim().is_empty() {
            "grup".to_string()
        } else {
            format!("grup {}", ctx.group_name.trim())
        }
    } else {
        "chat pribadi bot".to_string()
    };
    let forward = format!(
        "📩 *LAPORAN #{id}*\nDari: {from}\nVia: {where_}\n\n{text}\n\n↩️ Balas: `.balas {id} <pesan>`"
    );
    let mut sent = 0usize;
    for n in &owners {
        if let Ok(jid) = format!("{n}@s.whatsapp.net").parse::<Jid>() {
            if setup::send_text(ctx.client(), &jid, &forward).await.is_ok() {
                sent += 1;
            }
        }
    }
    if sent == 0 {
        return ctx
            .reply("❌ Gagal meneruskan laporan ke owner, coba lagi nanti.")
            .await;
    }
    ctx.reply(format!(
        "✅ Laporan #{id} terkirim ke owner lewat bot. Balasannya nanti dikirim ke chat ini."
    ))
    .await
}

async fn balas(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.is_owner {
        return ctx.reply("❌ Perintah ini khusus owner.").await;
    }
    let p = &ctx.used_prefix;
    let mut parts = ctx.text.trim().splitn(2, char::is_whitespace);
    let id: Option<u64> = parts.next().and_then(|s| s.parse().ok());
    let msg = parts.next().map(str::trim).unwrap_or("");
    let (Some(id), false) = (id, msg.is_empty()) else {
        return ctx
            .reply(format!("Format: `{p}balas <id laporan> <pesan>`"))
            .await;
    };
    let db = ctx.state.config.database_dir.clone();
    let st = load(&db);
    let Some(ticket) = st.tickets.get(&id) else {
        return ctx
            .reply(format!("❌ Laporan #{id} tidak ditemukan."))
            .await;
    };
    let Ok(jid) = ticket.chat_jid.parse::<Jid>() else {
        return ctx
            .reply(format!("❌ Tujuan laporan #{id} tidak valid."))
            .await;
    };
    let mention = if ticket.sender_number.is_empty() {
        String::new()
    } else {
        format!("@{} ", ticket.sender_number)
    };
    let text = format!("📩 *BALASAN OWNER* (laporan #{id})\n\n{mention}{msg}");
    match setup::send_text(ctx.client(), &jid, &text).await {
        Ok(()) => {
            ctx.reply(format!(
                "✅ Balasan laporan #{id} terkirim ke {}.",
                ticket.name
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal kirim balasan: {e}")).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_roundtrip() {
        let dir = std::env::temp_dir().join("asuma-relay-test");
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.to_string_lossy().to_string();
        let mut st = RelayState::default();
        st.next_id = 7;
        st.tickets.insert(
            7,
            Ticket {
                chat_jid: "628123@s.whatsapp.net".into(),
                sender_number: "628123".into(),
                name: "Tes".into(),
                ts: 1,
            },
        );
        save(&db, &st);
        let back = load(&db);
        assert_eq!(back.next_id, 7);
        assert_eq!(back.tickets[&7].name, "Tes");
    }
}
