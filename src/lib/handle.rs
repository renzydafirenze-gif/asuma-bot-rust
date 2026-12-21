//! Porting Asuma.js (parsing + izin) dan src/lib/handle.js (dispatch plugin).
//!
//! Perilaku parsing meniru aslinya: prefix satu karakter dari himpunan
//! regex JS, dan command tanpa prefix juga jalan. Bedanya: prefix emoji
//! dari config.prefa (🐤/🗿) kini benar-benar dikenali.

use std::sync::Arc;

use whatsapp_rust::prelude::*;

use crate::auth::sqlite;
use crate::core::logger;
use crate::core::serialize::Msg;
use crate::plugins;
use crate::state::AppState;

pub struct Ctx {
    pub state: AppState,
    pub m: Msg,
    pub command: String,
    pub used_prefix: String,
    pub args: Vec<String>,
    pub text: String,
    pub is_owner: bool,
    pub is_prem: bool,
    pub is_admin: bool,
    pub bot_admin: bool,
    pub group_name: String,
    /// JID peserta grup (untuk hidetag/broadcast), kosong bila bukan grup.
    pub participants: Vec<String>,
}

impl Ctx {
    pub async fn reply(&self, text: impl Into<String>) -> anyhow::Result<()> {
        self.m.reply(text).await
    }
    pub fn client(&self) -> &Arc<Client> {
        &self.m.client
    }
    pub fn chat(&self) -> &Jid {
        &self.m.chat
    }
}

const PREFIX_CHARS: &str = "°•π÷×¶∆£¢€¥®™+✓_=|~!?@#$%^&.©^";

pub fn parse_command(body: &str, prefa: &[String]) -> (String, String, Vec<String>) {
    let body = body.trim();
    let mut used_prefix = String::new();
    let mut rest = body;
    // Prefix emoji dari config dulu (paling panjang).
    for p in prefa {
        if p.len() > 1 && body.starts_with(p.as_str()) {
            used_prefix = p.clone();
            rest = body[p.len()..].trim_start();
            break;
        }
    }
    if used_prefix.is_empty() {
        if let Some(first) = body.chars().next() {
            if PREFIX_CHARS.contains(first) {
                used_prefix = first.to_string();
                rest = body[first.len_utf8()..].trim_start();
            }
        }
    }
    let mut parts = rest.split(' ');
    let command = parts.next().unwrap_or("").to_lowercase();
    let args: Vec<String> = parts.map(|s| s.to_string()).collect();
    (used_prefix, command, args)
}

pub async fn handle_message(state: AppState, ctx: MessageContext) {
    let m = Msg::from_context(ctx);
    let chat_str = m.chat.to_string();

    // Status/story: redsw + redswrc (index.js).
    if chat_str == "status@broadcast" {
        handle_status(&state, &m).await;
        return;
    }
    // Cache pesan masuk SEBELUM filter mode: .rvo/antidelete butuh
    // pesan asli (termasuk view-once) walau mode self aktif.
    plugins::group::guard::cache_incoming(&state, &m);
    // Catatan: ID pesan WA Web diawali "3EB0" — jangan difilter,
    // itu pesan pengguna asli dari WhatsApp Web.
    // Mode self: hanya fromMe yang diproses (filter index.js).
    if !state.is_public() && !m.from_me {
        return;
    }
    // Antidelete: pesan revoke (body kosong) ditangani sebelum filter body.
    if plugins::group::guard::handle_revoke(&state, &m).await {
        return;
    }
    if m.body.is_empty() {
        return;
    }

    let (used_prefix, command, args) = parse_command(&m.body, &state.config.prefa);
    if command.is_empty() {
        return;
    }
    let text = args.join(" ");

    // Owner/premium dibaca ulang tiap pesan (Asuma.js).
    let db_dir = state.config.database_dir.clone();
    let owner_file = sqlite::owner_numbers(&db_dir);
    let premium_file = sqlite::premium_numbers(&db_dir);
    // Clone jadibot tidak pernah owner: from_me di clone adalah akun
    // pengguna yang pairing, bukan owner bot utama.
    let is_owner = !state.is_clone
        && (m.from_me
            || state.config.is_owner_number(&m.sender_number)
            || owner_file.iter().any(|n| n == &m.sender_number));
    let is_prem = is_owner
        || premium_file.iter().any(|n| n == &m.sender_number);

    // Banned user: semua perintah diabaikan diam-diam, sebelum
    // metadata grup/hook/dispatch. Owner tidak pernah kena ban
    // (perlindungan ganda selain penolakan di .ban).
    if !is_owner
        && plugins::owner::ban::is_banned(
            &db_dir,
            &m.sender_number,
            &m.sender.user.to_string(),
        )
    {
        return;
    }

    // Metadata grup: nama, peserta, admin.
    let mut group_name = String::new();
    let mut participants: Vec<String> = Vec::new();
    let mut is_admin = false;
    let mut bot_admin = false;
    // Metadata grup hanya diambil bila perintah butuh info admin/peserta;
    // fetch bisa menggantung di sebagian grup dan memblokir balasan.
    let needs_meta = matches!(
        command.as_str(),
        "kick" | "promote" | "demote" | "add" | "antilink" | "welcome" | "antidelete"
            | "kudeta" | "antikudeta" | "cekgroup" | "infogrup" | "groupinfo"
            | "hidetag" | "tagall" | "siapa" | "top" | "top5" | "toplist" | "tod" | "spin"
            | "putarbotol" | "todgame" | "sulap" | "magic" | "magictrick"
            | "werewolf" | "ww" | "wwstart" | "wwend"
    ) || plugins::extra::conv_group::COMMANDS.contains(&command.as_str())
        || plugins::group::guard::contains_group_link(&m.body);
    if m.is_group && needs_meta {
        let meta_fetch = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            m.client.groups().fetch_metadata(&m.chat),
        )
        .await;
        if let Ok(Ok(meta)) = meta_fetch {
            group_name = meta.subject.clone().unwrap_or_default();
            for p in &meta.participants {
                if let Some(pn) = &p.phone_number {
                    participants.push(pn.to_string());
                } else if p.jid.server == Server::Pn {
                    participants.push(p.jid.to_string());
                }
                let p_number = p
                    .phone_number
                    .as_ref()
                    .map(|j| j.user.to_string())
                    .unwrap_or_else(|| p.jid.user.to_string());
                if p.participant_type.is_admin() && p_number == m.sender_number {
                    is_admin = true;
                }
            }
            // bot_admin: peserta admin yang JID/nomornya = identitas bot.
            let own_pn = m.client.pn().map(|j| j.user.to_string());
            let own_lid = m.client.lid().map(|j| j.user.to_string());
            bot_admin = meta.participants.iter().any(|p| {
                if !p.participant_type.is_admin() {
                    return false;
                }
                let p_number = p
                    .phone_number
                    .as_ref()
                    .map(|j| j.user.to_string())
                    .unwrap_or_else(|| p.jid.user.to_string());
                Some(&p_number) == own_pn.as_ref()
                    || Some(&p.jid.user.to_string()) == own_lid.as_ref()
                    || (m.from_me && p.jid.user == m.sender.user)
            });
        }
    }

    // Antilink: tindak pesan berlink grup dari non-admin, jangan dispatch.
    if plugins::group::guard::check_antilink(&state, &m, is_admin, is_owner, bot_admin).await {
        return;
    }
    // AFK: bersihkan status pengirim / beri tahu yang me-mention.
    plugins::tools::fun::afk_hook(&state, &m, command == "afk").await;
    // Family 100: jawaban benar dikonsumsi, bukan perintah.
    if plugins::tools::fun::family100_hook(&state, &m).await {
        return;
    }
    // Kuis conv_fun (tebak*/asahotak/dll): jawaban tanpa prefix
    // dikonsumsi sebagai jawaban kuis yang sedang berjalan.
    if used_prefix.is_empty()
        && plugins::extra::conv_fun::answer_hook(&state, &m).await
    {
        return;
    }

    logger::log_box(
        if m.is_group { "PESAN GRUP" } else { "PESAN PRIVAT" },
        &[
            format!("Dari    : {} ({})", m.push_name, m.sender),
            format!("Chat    : {}", if m.is_group { &group_name } else { &chat_str }),
            format!("Command : {used_prefix}{command}"),
            format!("Args    : {text}"),
        ],
    );

    let ctx = Ctx {
        state: state.clone(),
        m,
        command: command.clone(),
        used_prefix,
        args,
        text,
        is_owner,
        is_prem,
        is_admin,
        bot_admin,
        group_name,
        participants,
    };

    // Eval/shell owner (cabang default Asuma.js): >, =>, $
    let raw = ctx.m.body.trim().to_string();
    if ctx.is_owner && (raw.starts_with('>') || raw.starts_with('$')) {
        if let Err(e) = plugins::owner::eval::run(&ctx, &raw).await {
            eprintln!("eval error: {e}");
        }
        return;
    }

    // Penegakan grup batch konversi (anti*/mute/slowmode/banchat/
    // autoreply): pesan yang ditindak tidak di-dispatch. Statistik
    // dicatat setelah penegakan.
    if plugins::extra::conv_group::enforce_message(&ctx).await {
        return;
    }
    plugins::extra::conv_group::note_message(&ctx);

    match plugins::dispatch(&ctx).await {
        Ok(true) => {}
        Ok(false) => {}
        Err(e) => {
            eprintln!("Error saat menjalankan command {command}: {e}");
            let _ = ctx.reply("❌ Error saat menjalankan command!").await;
        }
    }
}

async fn handle_status(state: &AppState, m: &Msg) {
    if !state.config.redsw {
        return;
    }
    // whatsapp-rust: react ke status lewat konteks pesan status itu sendiri.
    if state.config.redswrc {
        let _ = m.react("🫪").await;
    }
    println!("melihat sw dari: {} {}", m.push_name, m.sender);
}

#[cfg(test)]
mod tests {
    use super::parse_command;

    #[test]
    fn parse_prefix_dot() {
        let prefa = vec![".".to_string(), "🐤".to_string()];
        let (p, c, a) = parse_command(".ping halo dunia", &prefa);
        assert_eq!(p, ".");
        assert_eq!(c, "ping");
        assert_eq!(a, vec!["halo", "dunia"]);
    }

    #[test]
    fn parse_no_prefix() {
        let (p, c, _) = parse_command("menu", &[]);
        assert_eq!(p, "");
        assert_eq!(c, "menu");
    }

    #[test]
    fn parse_emoji_prefix() {
        let prefa = vec!["🐤".to_string()];
        let (p, c, _) = parse_command("🐤ping", &prefa);
        assert_eq!(p, "🐤");
        assert_eq!(c, "ping");
    }
}
