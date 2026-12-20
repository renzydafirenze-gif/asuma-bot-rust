//! Penjaga grup: antilink, antidelete, welcome/goodbye.
//! Dipanggil dari lib/handle.rs (pesan masuk) dan main.rs (event grup).

use std::sync::Arc;

use whatsapp_rust::prelude::*;
use whatsapp_rust::send::RevokeType;
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::core::serialize::Msg;
use crate::lib::setup;
use crate::state::{AppState, CachedMessage};

/// Deteksi link undangan grup WhatsApp di teks.
pub fn contains_group_link(text: &str) -> bool {
    let lower = text.to_lowercase();
    // chat.whatsapp.com/<kode> — kode undangan minimal beberapa karakter.
    if let Some(pos) = lower.find("chat.whatsapp.com/") {
        let rest = &lower[pos + "chat.whatsapp.com/".len()..];
        return rest.chars().take(4).filter(|c| c.is_ascii_alphanumeric()).count() >= 4;
    }
    false
}

/// Cache pesan untuk antidelete (semua chat; repost hanya bila fitur aktif).
pub fn cache_incoming(state: &AppState, m: &Msg) {
    // from_me ikut di-cache: .rvo butuh pesan asli view-once yang
    // dikirim akun bot sendiri dari HP (antidelete tetap melewati
    // pesan sendiri di handle_revoke).
    if m.id.is_empty() {
        return;
    }
    state.cache_message(
        &m.chat.to_string(),
        CachedMessage {
            id: m.id.clone(),
            from_me: m.from_me,
            sender_number: m.sender_number.clone(),
            push_name: m.push_name.clone(),
            text: m.body.clone(),
            message: (*m.message).clone(),
        },
    );
}

/// Bila pesan ini adalah revoke (hapus untuk semua orang) dan antidelete
/// aktif di chat itu, posting ulang isi pesan aslinya. Return true bila
/// pesan revoke sudah ditangani (jangan diproses sebagai perintah).
pub async fn handle_revoke(state: &AppState, m: &Msg) -> bool {
    let base = m.message.get_base_message();
    let Some(proto) = base.protocol_message.as_option() else {
        return false;
    };
    if proto.r#type != Some(wa::message::protocol_message::Type::REVOKE) {
        return false;
    }
    let Some(deleted_id) = proto.key.as_option().and_then(|k| k.id.clone()) else {
        return true;
    };
    let chat_str = m.chat.to_string();
    let cached = state.take_cached_message(&chat_str, &deleted_id);
    if !state.group_settings(&chat_str).antidelete {
        return true;
    }
    let Some(cached) = cached else {
        return true;
    };
    if cached.from_me {
        return true;
    }
    let who = if cached.push_name.is_empty() {
        cached.sender_number.clone()
    } else {
        cached.push_name.clone()
    };
    let mention = format!("{}@s.whatsapp.net", cached.sender_number);
    let header = format!(
        "🗑️ *Antidelete*\nPesan dari *{who}* (@{}) dihapus:",
        cached.sender_number
    );
    // Media best-effort: unduh dari proto ter-cache lalu kirim ulang.
    let mime = setup::media_mimetype(&cached.message);
    if mime.starts_with("image/") || mime.starts_with("video/") {
        if let Ok(bytes) = setup::download_media(&m.client, &cached.message).await {
            let caption = if cached.text.is_empty() {
                header.clone()
            } else {
                format!("{header}\n{}", cached.text)
            };
            let sent = if mime.starts_with("image/") {
                setup::send_image(&m.client, &m.chat, bytes, Some(&caption)).await
            } else {
                setup::send_video(&m.client, &m.chat, bytes, Some(&caption), false).await
            };
            if sent.is_ok() {
                return true;
            }
        }
    }
    let body = if cached.text.is_empty() {
        format!("{header}\n_(pesan media, tidak bisa diposting ulang)_")
    } else {
        format!("{header}\n{}", cached.text)
    };
    let mentions = if cached.sender_number.is_empty() {
        Vec::new()
    } else {
        vec![mention]
    };
    let _ = setup::send_text_mentions(&m.client, &m.chat, &body, mentions).await;
    true
}

/// Antilink: hapus pesan berisi link grup dari non-admin + peringatan.
/// Return true bila pesan ditindak (jangan diproses sebagai perintah).
pub async fn check_antilink(
    state: &AppState,
    m: &Msg,
    is_admin: bool,
    is_owner: bool,
    bot_admin: bool,
) -> bool {
    if !m.is_group || m.from_me || is_admin || is_owner {
        return false;
    }
    if !state.group_settings(&m.chat.to_string()).antilink {
        return false;
    }
    if !contains_group_link(&m.body) {
        return false;
    }
    if bot_admin {
        let _ = m
            .client
            .revoke_message_raw(
                m.chat.clone(),
                m.id.clone(),
                RevokeType::Admin {
                    original_sender: m.sender.clone(),
                },
            )
            .await;
    }
    let warn = format!(
        "⚠️ @{} dilarang mengirim link grup di sini!{}",
        m.sender_number,
        if bot_admin {
            " Pesanmu sudah dihapus."
        } else {
            " (Bot bukan admin, pesan tidak bisa dihapus.)"
        }
    );
    let mentions = if m.sender_number.is_empty() {
        Vec::new()
    } else {
        vec![format!("{}@s.whatsapp.net", m.sender_number)]
    };
    let _ = setup::send_text_mentions(&m.client, &m.chat, &warn, mentions).await;
    true
}

/// Welcome/goodbye dari event GroupUpdate whatsapp-rust.
pub async fn handle_group_event(state: AppState, event: Arc<Event>, client: Arc<Client>) {
    let Event::GroupUpdate(update) = &*event else {
        return;
    };
    let chat_str = update.group_jid.to_string();
    if !state.group_settings(&chat_str).welcome {
        return;
    }
    let (participants, joined) = match &*update.action {
        GroupNotificationAction::Add { participants, .. } => (participants, true),
        GroupNotificationAction::Remove { participants, .. } => (participants, false),
        _ => return,
    };
    if participants.is_empty() {
        return;
    }
    let mut mentions = Vec::new();
    let mut names = Vec::new();
    for p in participants {
        let jid = p.phone_number.clone().unwrap_or_else(|| p.jid.clone());
        mentions.push(jid.to_string());
        names.push(format!("@{}", jid.user));
    }
    let text = if joined {
        format!(
            "👋 Selamat datang {} di grup!\nSemoga betah, jangan lupa baca deskripsi grup ya.",
            names.join(", ")
        )
    } else {
        format!("👋 {} telah meninggalkan grup. Sampai jumpa!", names.join(", "))
    };
    let _ = setup::send_text_mentions(&client, &update.group_jid, &text, mentions).await;
}

#[cfg(test)]
mod tests {
    use super::contains_group_link;

    #[test]
    fn deteksi_link_grup() {
        assert!(contains_group_link(
            "join grupku https://chat.whatsapp.com/AbCdEfGh1234 ya"
        ));
        assert!(contains_group_link("CHAT.WHATSAPP.COM/XYZ12345"));
        assert!(!contains_group_link("lihat https://example.com/chat.whatsapp.com"));
        assert!(!contains_group_link("chat.whatsapp.com/"));
        assert!(!contains_group_link("halo semua"));
    }
}
