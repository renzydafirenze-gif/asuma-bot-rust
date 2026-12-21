//! Penjaga grup: antilink, antidelete, welcome/goodbye.
//! Dipanggil dari lib/handle.rs (pesan masuk) dan main.rs (event grup).

use std::sync::Arc;

use whatsapp_rust::prelude::*;
use whatsapp_rust::send::RevokeType;
use whatsapp_rust::{
    ProfilePictureLookup, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType,
};
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::core::serialize::Msg;
use crate::lib::{scrape, setup};
use crate::plugins::extra::conv_group;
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

/// Teks bawaan welcome/goodbye (tanpa template custom).
fn default_text(joined: bool, names: &[String]) -> String {
    if joined {
        format!(
            "👋 Selamat datang {} di grup!\nSemoga betah, jangan lupa baca deskripsi grup ya.",
            names.join(", ")
        )
    } else {
        format!("👋 {} telah meninggalkan grup. Sampai jumpa!", names.join(", "))
    }
}

/// Apakah event ini perlu disambut? Join mengikuti toggle
/// .welcome; leave mengikuti pengaturan goodbye eksplisit bila
/// pernah diatur admin, selain itu ikut .welcome (perilaku lama).
fn should_greet(joined: bool, welcome_on: bool, cfg: &conv_group::WelcomeCfg) -> bool {
    if joined {
        welcome_on
    } else if cfg.goodbye_set {
        cfg.goodbye_on
    } else {
        welcome_on
    }
}

/// Bangun (teks, mentions) per pesan sambutan. Template custom
/// dirender per member (placeholder {user} satu orang); tanpa
/// template, atau member yang masuk/keluar banyak (>3), satu
/// pesan ringkas menyebut semua nama agar tidak spam.
fn greet_messages(
    joined: bool,
    template: Option<&str>,
    members: &[(String, String)], // (jid, nomor)
    group_name: &str,
    desc: &str,
    count: usize,
    bot_name: &str,
) -> Vec<(String, Vec<String>)> {
    let names: Vec<String> = members.iter().map(|(_, n)| format!("@{n}")).collect();
    match template {
        Some(tpl) if members.len() <= 3 => members
            .iter()
            .map(|(jid, number)| {
                let text = conv_group::render_placeholders(
                    tpl, number, group_name, desc, count, bot_name, ".",
                );
                (text, vec![jid.clone()])
            })
            .collect(),
        _ => vec![(
            default_text(joined, &names),
            members.iter().map(|(jid, _)| jid.clone()).collect(),
        )],
    }
}

/// Foto profil grup (ukuran penuh), None bila grup tidak punya
/// PP / lookup gagal / unduh gagal — pemanggil fallback teks.
async fn group_picture(client: &Arc<Client>, group_jid: &Jid) -> Option<Vec<u8>> {
    let lookup = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        client.pictures().lookup(ProfilePictureRequest::new(
            ProfilePictureTarget::Group(group_jid),
            ProfilePictureType::Full,
        )),
    )
    .await
    .ok()?
    .ok()?;
    let ProfilePictureLookup::Found(pic) = lookup else {
        return None;
    };
    scrape::download_bytes(&pic.url, 8 * 1024 * 1024).await.ok()
}

/// Welcome/goodbye dari event GroupUpdate whatsapp-rust.
/// Teks custom .setwelcome/.setgoodbye dipakai bila ada; gambar
/// foto profil grup jadi gambar sambutan (caption = teks) bila
/// .welcomeimg ON (default) dan grup punya PP, selain itu teks.
pub async fn handle_group_event(state: AppState, event: Arc<Event>, client: Arc<Client>) {
    let Event::GroupUpdate(update) = &*event else {
        return;
    };
    let chat_str = update.group_jid.to_string();
    let settings = state.group_settings(&chat_str);
    let cfg = conv_group::welcome_cfg(&state.config.database_dir, &chat_str);
    let (participants, joined) = match &*update.action {
        GroupNotificationAction::Add { participants, .. } => (participants, true),
        GroupNotificationAction::Remove { participants, .. } => (participants, false),
        _ => return,
    };
    if participants.is_empty() || !should_greet(joined, settings.welcome, &cfg) {
        return;
    }
    let members: Vec<(String, String)> = participants
        .iter()
        .map(|p| {
            let jid = p.phone_number.clone().unwrap_or_else(|| p.jid.clone());
            (jid.to_string(), jid.user.to_string())
        })
        .collect();
    // Metadata untuk placeholder {group}/{desc}/{count} (best effort).
    let meta = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        client.groups().fetch_metadata(&update.group_jid),
    )
    .await
    .ok()
    .and_then(|r| r.ok());
    let (group_name, desc, count) = match &meta {
        Some(m) => (
            m.subject.clone().unwrap_or_default(),
            m.description.clone().unwrap_or_default(),
            m.participant_count
                .map(|c| c as usize)
                .unwrap_or_else(|| m.participants.len()),
        ),
        None => (String::new(), String::new(), members.len()),
    };
    let template = if joined {
        cfg.welcome_msg.as_deref()
    } else {
        cfg.goodbye_msg.as_deref()
    };
    let messages = greet_messages(
        joined,
        template,
        &members,
        &group_name,
        &desc,
        count,
        &state.config.name,
    );
    // Satu kali ambil PP grup untuk semua pesan event ini.
    let picture = if settings.welcome_img {
        group_picture(&client, &update.group_jid).await
    } else {
        None
    };
    for (text, mentions) in messages {
        let sent = match &picture {
            Some(bytes) => {
                setup::send_image_mentions(
                    &client,
                    &update.group_jid,
                    bytes.clone(),
                    &text,
                    mentions.clone(),
                )
                .await
            }
            None => Err(anyhow::anyhow!("tanpa gambar")),
        };
        if sent.is_err() {
            // Fallback teks (PP tidak ada/gagal, atau kirim gambar gagal).
            let _ =
                setup::send_text_mentions(&client, &update.group_jid, &text, mentions).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{contains_group_link, greet_messages, should_greet};
    use crate::plugins::extra::conv_group::WelcomeCfg;

    fn cfg(goodbye_on: bool, goodbye_set: bool) -> WelcomeCfg {
        WelcomeCfg {
            welcome_msg: None,
            goodbye_msg: None,
            goodbye_on,
            goodbye_set,
        }
    }

    #[test]
    fn greet_join_ikut_welcome_leave_ikut_goodbye_eksplisit() {
        // Join: hanya toggle .welcome.
        assert!(should_greet(true, true, &cfg(false, false)));
        assert!(!should_greet(true, false, &cfg(true, true)));
        // Leave belum pernah diatur: ikut .welcome (perilaku lama).
        assert!(should_greet(false, true, &cfg(false, false)));
        assert!(!should_greet(false, false, &cfg(false, false)));
        // Leave diatur eksplisit: keputusan goodbye yang menang.
        assert!(!should_greet(false, true, &cfg(false, true)));
        assert!(should_greet(false, false, &cfg(true, true)));
    }

    #[test]
    fn greet_template_custom_per_member() {
        let members = vec![
            ("628111@s.whatsapp.net".to_string(), "628111".to_string()),
            ("628222@s.whatsapp.net".to_string(), "628222".to_string()),
        ];
        let out = greet_messages(
            true,
            Some("Halo {user}, selamat datang di {group}! Member ke-{count}"),
            &members,
            "Grup Tes",
            "deskripsi",
            42,
            "Asuma",
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, "Halo @628111, selamat datang di Grup Tes! Member ke-42");
        assert_eq!(out[0].1, vec!["628111@s.whatsapp.net".to_string()]);
        assert_eq!(out[1].1, vec!["628222@s.whatsapp.net".to_string()]);
    }

    #[test]
    fn greet_tanpa_template_atau_banyak_member_satu_pesan() {
        let members: Vec<(String, String)> = (0..5)
            .map(|i| {
                (
                    format!("62800{i}@s.whatsapp.net"),
                    format!("62800{i}"),
                )
            })
            .collect();
        // Banyak member + template: ringkas satu pesan bawaan.
        let out = greet_messages(true, Some("Halo {user}"), &members, "G", "", 5, "Asuma");
        assert_eq!(out.len(), 1);
        assert!(out[0].0.contains("@628000"));
        assert_eq!(out[0].1.len(), 5);
        // Tanpa template goodbye.
        let out = greet_messages(false, None, &members[..1], "G", "", 4, "Asuma");
        assert_eq!(out.len(), 1);
        assert!(out[0].0.contains("telah meninggalkan grup"));
    }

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
