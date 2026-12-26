//! .listgrup — daftar semua grup yang diikuti bot (owner-only).
//!
//! Sumber: `groups().list_participating()` (overview: nama + jumlah
//! peserta). Status admin bot tidak ada di overview, jadi metadata
//! tiap grup diambil terpisah (paralel, timeout per grup); yang
//! gagal ditandai ❓, bukan ditebak.

use std::time::Duration;

use whatsapp_rust::prelude::*;
use whatsapp_rust::GroupMetadata;

use crate::lib::handle::Ctx;

/// Satu baris daftar grup, siap diformat/dites tanpa jaringan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRow {
    pub name: String,
    pub id: String,
    pub members: Option<u32>,
    /// Some(true) bot admin, Some(false) bukan, None tidak diketahui.
    pub bot_admin: Option<bool>,
    /// Link invite grup (hanya bisa diambil bila bot admin).
    pub invite: Option<String>,
}

/// Urut jumlah member terbanyak; yang tidak diketahui paling bawah.
/// Seri diurut nama A-Z biar output stabil.
pub fn sort_rows(rows: &mut [GroupRow]) {
    rows.sort_by(|a, b| {
        b.members
            .cmp(&a.members)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn fmt_row(index: usize, row: &GroupRow) -> String {
    let members = match row.members {
        Some(n) => format!("{n} member"),
        None => "member tidak diketahui".to_string(),
    };
    let admin = match row.bot_admin {
        Some(true) => "👑 bot admin",
        Some(false) => "👤 bot member",
        None => "❓ admin tidak diketahui",
    };
    let link = match &row.invite {
        Some(url) => format!("\n   🔗 {url}"),
        None if row.bot_admin == Some(true) => {
            "\n   🔗 link gagal diambil".to_string()
        }
        None => "\n   🔒 link tidak tersedia (bot bukan admin)".to_string(),
    };
    format!(
        "{}. *{}*\n   👥 {members} • {admin}\n   🆔 `{}`{link}",
        index + 1,
        row.name,
        row.id
    )
}

/// Susun pesan-pesan daftar grup. Dipecah per `max_chars` agar grup
/// yang banyak tidak jadi satu pesan raksasa; ringkasan total grup +
/// total member ada di pesan pertama.
pub fn format_messages(rows: &[GroupRow], max_chars: usize) -> Vec<String> {
    if rows.is_empty() {
        return vec!["👥 Bot belum ikut grup mana pun.".to_string()];
    }
    let total_members: u64 = rows.iter().filter_map(|r| r.members).map(u64::from).sum();
    let unknown = rows.iter().filter(|r| r.members.is_none()).count();
    let admin_count = rows.iter().filter(|r| r.bot_admin == Some(true)).count();
    let mut header = format!(
        "👥 *DAFTAR GRUP BOT*\n\n📊 Total grup: *{}*\n👤 Total member: *{total_members}*",
        rows.len()
    );
    if unknown > 0 {
        header += &format!(" (+{unknown} grup tidak diketahui jumlahnya)");
    }
    header += &format!("\n👑 Bot jadi admin di *{admin_count}* grup\n");

    let mut messages: Vec<String> = Vec::new();
    let mut current = header;
    for (i, row) in rows.iter().enumerate() {
        let line = format!("\n{}", fmt_row(i, row));
        if current.len() + line.len() > max_chars && current.contains("\n1.") {
            messages.push(std::mem::take(&mut current));
            current = "👥 *DAFTAR GRUP BOT (lanjutan)*\n".to_string();
        }
        current += &line;
    }
    messages.push(current);
    messages
}

/// Bot admin di grup ini? Cocokkan peserta admin dengan identitas
/// bot (PN maupun LID), pola yang sama dengan handle.rs.
fn bot_is_admin(meta: &GroupMetadata, own_pn: Option<&str>, own_lid: Option<&str>) -> bool {
    meta.participants.iter().any(|p| {
        if !p.participant_type.is_admin() {
            return false;
        }
        let p_number = p
            .phone_number
            .as_ref()
            .map(|j| j.user.to_string())
            .unwrap_or_else(|| p.jid.user.to_string());
        Some(p_number.as_str()) == own_pn
            || Some(p.jid.user.as_ref()) == own_lid
            || p.lid.as_ref().map(|j| j.user.as_ref()) == own_lid
    })
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let overviews = match ctx.client().groups().list_participating().await {
        Ok(groups) => groups,
        Err(e) => {
            return ctx
                .reply(format!("❌ Gagal mengambil daftar grup: {e}"))
                .await;
        }
    };
    if overviews.is_empty() {
        return ctx.reply("👥 Bot belum ikut grup mana pun.").await;
    }
    ctx.reply(format!(
        "⏳ Mengambil info {} grup...",
        overviews.len()
    ))
    .await?;

    // Metadata per grup untuk status admin bot (+ cadangan jumlah
    // member), paralel per batch agar tidak membanjiri server.
    let own_pn = ctx.client().pn().map(|j| j.user.to_string());
    let own_lid = ctx.client().lid().map(|j| j.user.to_string());
    let mut rows: Vec<GroupRow> = Vec::with_capacity(overviews.len());
    for batch in overviews.chunks(10) {
        let mut set = tokio::task::JoinSet::new();
        for group in batch {
            let client = ctx.client().clone();
            let id = group.id.clone();
            let name = group
                .subject
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "(tanpa nama)".to_string());
            let members = group.participant_count;
            let own_pn = own_pn.clone();
            let own_lid = own_lid.clone();
            set.spawn(async move {
                let meta = tokio::time::timeout(
                    Duration::from_secs(5),
                    client.groups().fetch_metadata(&id),
                )
                .await;
                let (bot_admin, members) = match meta {
                    Ok(Ok(meta)) => (
                        Some(bot_is_admin(&meta, own_pn.as_deref(), own_lid.as_deref())),
                        members.or_else(|| {
                            u32::try_from(meta.participants.len()).ok()
                        }),
                    ),
                    _ => (None, members),
                };
                // Link invite hanya bisa diambil bila bot admin.
                let invite = if bot_admin == Some(true) {
                    tokio::time::timeout(
                        Duration::from_secs(5),
                        client.groups().get_invite_link(id.clone(), false),
                    )
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .map(|link| {
                        if link.starts_with("http") {
                            link
                        } else {
                            format!("https://chat.whatsapp.com/{link}")
                        }
                    })
                } else {
                    None
                };
                GroupRow {
                    name,
                    id: id.to_string(),
                    members,
                    bot_admin,
                    invite,
                }
            });
        }
        while let Some(joined) = set.join_next().await {
            if let Ok(row) = joined {
                rows.push(row);
            }
        }
    }

    sort_rows(&mut rows);
    for message in format_messages(&rows, 3500) {
        ctx.reply(message).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, members: Option<u32>, bot_admin: Option<bool>) -> GroupRow {
        GroupRow {
            name: name.to_string(),
            id: format!("{}@g.us", name.len()),
            members,
            bot_admin,
            invite: None,
        }
    }

    #[test]
    fn urut_member_terbanyak() {
        let mut rows = vec![
            row("Kecil", Some(5), Some(false)),
            row("Besar", Some(500), Some(true)),
            row("Misterius", None, None),
            row("Sedang", Some(50), Some(true)),
            row("Alpha", Some(50), Some(false)),
        ];
        sort_rows(&mut rows);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Besar", "Alpha", "Sedang", "Kecil", "Misterius"]);
    }

    #[test]
    fn format_ringkasan_dan_baris() {
        let mut a = row("Grup A", Some(120), Some(true));
        a.invite = Some("https://chat.whatsapp.com/ABC123".to_string());
        let rows = vec![
            a,
            row("Grup B", Some(30), Some(false)),
            row("Grup C", None, None),
        ];
        let messages = format_messages(&rows, 3500);
        assert_eq!(messages.len(), 1);
        let text = &messages[0];
        assert!(text.contains("Total grup: *3*"), "{text}");
        assert!(text.contains("Total member: *150*"), "{text}");
        assert!(text.contains("1 grup tidak diketahui"), "{text}");
        assert!(text.contains("admin di *1* grup"), "{text}");
        assert!(text.contains("1. *Grup A*"), "{text}");
        assert!(text.contains("👑 bot admin"), "{text}");
        assert!(text.contains("👤 bot member"), "{text}");
        assert!(text.contains("❓ admin tidak diketahui"), "{text}");
        assert!(text.contains("@g.us"), "{text}");
        assert!(text.contains("🔗 https://chat.whatsapp.com/ABC123"), "{text}");
        assert!(text.contains("🔒 link tidak tersedia"), "{text}");
    }

    #[test]
    fn format_dipecah_kalau_banyak() {
        let rows: Vec<GroupRow> = (0..60)
            .map(|i| GroupRow {
                name: format!("Grup Nomor {i} Dengan Nama Cukup Panjang"),
                id: format!("120363{i:012}@g.us"),
                members: Some(1000 - i),
                bot_admin: Some(i % 2 == 0),
                invite: None,
            })
            .collect();
        let messages = format_messages(&rows, 1000);
        assert!(messages.len() > 1, "harus terpecah: {}", messages.len());
        assert!(messages[0].contains("Total grup: *60*"));
        assert!(messages[1].contains("lanjutan"));
        // Semua grup tetap muncul tepat sekali.
        let joined = messages.join("\n");
        for i in 0..60 {
            assert_eq!(
                joined.matches(&format!("Grup Nomor {i} ")).count(),
                1,
                "grup {i}"
            );
        }
    }

    #[test]
    fn format_kosong() {
        assert_eq!(
            format_messages(&[], 3500),
            ["👥 Bot belum ikut grup mana pun."]
        );
    }
}
