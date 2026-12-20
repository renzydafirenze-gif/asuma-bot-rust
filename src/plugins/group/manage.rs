//! Perintah kelola grup: kick/promote/demote/add + toggle
//! antilink/welcome/antidelete. Pengirim harus admin (atau owner),
//! bot harus admin untuk aksi peserta.

use whatsapp_rust::prelude::*;

use crate::lib::handle::Ctx;
use crate::lib::setup;

fn parse_on_off(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "on" | "aktif" | "nyala" | "1" | "true" => Some(true),
        "off" | "mati" | "nonaktif" | "0" | "false" => Some(false),
        _ => None,
    }
}

/// Target peserta: mention pertama, lalu quoted sender, lalu argumen nomor.
fn target_jid(ctx: &Ctx) -> Option<Jid> {
    if let Some(m) = ctx.m.mentioned_jid.first() {
        if let Ok(jid) = m.parse::<Jid>() {
            return Some(jid);
        }
    }
    if let Some(q) = &ctx.m.quoted {
        if !q.sender.is_empty() {
            if let Ok(jid) = q.sender.parse::<Jid>() {
                return Some(jid);
            }
        }
    }
    let digits: String = ctx
        .args
        .first()
        .map(|a| a.chars().filter(|c| c.is_ascii_digit()).collect())
        .unwrap_or_default();
    if digits.len() >= 8 {
        return format!("{digits}@s.whatsapp.net").parse::<Jid>().ok();
    }
    None
}

async fn guard_admin(ctx: &Ctx) -> anyhow::Result<bool> {
    if !ctx.m.is_group {
        ctx.reply("❌ Command ini hanya bisa digunakan di grup!").await?;
        return Ok(false);
    }
    if !(ctx.is_admin || ctx.is_owner) {
        ctx.reply("❌ Hanya admin grup atau owner yang bisa menggunakan command ini!")
            .await?;
        return Ok(false);
    }
    Ok(true)
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let cmd = ctx.command.as_str();
    // Toggle pengaturan grup.
    if matches!(cmd, "antilink" | "welcome" | "antidelete") {
        if !guard_admin(ctx).await? {
            return Ok(());
        }
        let chat_str = ctx.chat().to_string();
        let current = ctx.state.group_settings(&chat_str);
        let (label, now) = match cmd {
            "antilink" => ("Antilink", current.antilink),
            "welcome" => ("Welcome", current.welcome),
            _ => ("Antidelete", current.antidelete),
        };
        let Some(value) = parse_on_off(&ctx.text) else {
            return ctx
                .reply(format!(
                    "⚙️ *{label}* saat ini: *{}*\nGunakan: {}{cmd} on/off",
                    if now { "ON" } else { "OFF" },
                    ctx.used_prefix
                ))
                .await;
        };
        ctx.state.set_group_setting(&chat_str, |s| match cmd {
            "antilink" => s.antilink = value,
            "welcome" => s.welcome = value,
            _ => s.antidelete = value,
        });
        let note = if cmd == "antilink" && value && !ctx.bot_admin {
            "\n⚠️ Bot belum jadi admin, pesan berlink belum bisa dihapus otomatis."
        } else {
            ""
        };
        return ctx
            .reply(format!(
                "✅ *{label}* di grup ini sekarang *{}*.{note}",
                if value { "ON" } else { "OFF" }
            ))
            .await;
    }

    // Aksi peserta: kick/promote/demote/add.
    if !guard_admin(ctx).await? {
        return Ok(());
    }
    if !ctx.bot_admin {
        return ctx
            .reply("❌ Bot harus jadi admin grup dulu untuk perintah ini!")
            .await;
    }
    let Some(target) = target_jid(ctx) else {
        return ctx
            .reply(format!(
                "📌 Contoh: {}{cmd} @user\n(atau reply pesan orangnya, atau {}{cmd} 628xxxxxxxxxx)",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    let groups = ctx.client().groups();
    let result = match cmd {
        "kick" => groups.remove_participants(ctx.chat().clone(), &[target.clone()]).await,
        "promote" => groups.promote_participants(ctx.chat().clone(), &[target.clone()]).await,
        "demote" => groups.demote_participants(ctx.chat().clone(), &[target.clone()]).await,
        "add" => groups.add_participants(ctx.chat().clone(), &[target.clone()]).await,
        _ => return Ok(()),
    };
    match result {
        Ok(responses) => {
            let ok = responses.iter().any(|r| r.is_ok());
            let verb = match cmd {
                "kick" => "dikeluarkan dari grup",
                "promote" => "dijadikan admin",
                "demote" => "diturunkan dari admin",
                _ => "ditambahkan ke grup",
            };
            if ok {
                let text = format!("✅ @{} berhasil {verb}.", target.user);
                setup::send_text_mentions(
                    ctx.client(),
                    ctx.chat(),
                    &text,
                    vec![target.to_string()],
                )
                .await
            } else {
                ctx.reply(format!(
                    "❌ Gagal: @{} tidak bisa {verb} (mungkin sudah/ belum jadi anggota, atau privasinya menolak).",
                    target.user
                ))
                .await
            }
        }
        Err(e) => ctx.reply(format!("❌ Gagal menjalankan {cmd}: {e}")).await,
    }
}

#[cfg(test)]
mod tests {
    use super::parse_on_off;

    #[test]
    fn parse_toggle() {
        assert_eq!(parse_on_off("on"), Some(true));
        assert_eq!(parse_on_off(" OFF "), Some(false));
        assert_eq!(parse_on_off("aktif"), Some(true));
        assert_eq!(parse_on_off(""), None);
        assert_eq!(parse_on_off("gas"), None);
    }
}
