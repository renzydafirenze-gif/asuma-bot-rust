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
    /// Pemetaan (user LID, user PN) peserta grup dari metadata,
    /// untuk me-resolve mention/reply LID ke nomor (mis. .wastalk).
    pub lid_pn: Vec<(String, String)>,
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

/// Gate mode admin-only per grup (`.adminonly on`): perintah dari
/// member non-admin di grup itu diabaikan diam-diam. Admin grup
/// dan owner selalu lolos; DM tidak terpengaruh.
pub fn adminonly_blocks(is_group: bool, admin_only: bool, is_admin: bool, is_owner: bool) -> bool {
    is_group && admin_only && !is_admin && !is_owner
}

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
    let mut lid_pn: Vec<(String, String)> = Vec::new();
    let mut is_admin = false;
    let mut bot_admin = false;
    // Metadata grup hanya diambil bila perintah butuh info admin/peserta;
    // fetch bisa menggantung di sebagian grup dan memblokir balasan.
    let needs_meta = matches!(
        command.as_str(),
        "kick" | "promote" | "demote" | "add" | "antilink" | "welcome" | "antidelete" | "welcomeimg"
            | "adminonly" | "onlyadmin" | "adminsaja"
            | "kudeta" | "antikudeta" | "cekgroup" | "infogrup" | "groupinfo"
            | "outgroup" | "leftgroup" | "leavegroup" | "keluargrup"
            | "del" | "delete" | "hapuspesan"
            | "hidetag" | "tagall" | "siapa" | "top" | "top5" | "toplist" | "tod" | "spin"
            | "putarbotol" | "todgame" | "sulap" | "magic" | "magictrick"
            | "werewolf" | "ww" | "wwstart" | "wwend"
            | "wastalk" | "cekwa" | "waprofile"
    ) || plugins::extra::conv_group::COMMANDS.contains(&command.as_str())
        || plugins::group::guard::contains_group_link(&m.body)
        // Penegakan anti* (antitoxic dll) bekerja pada pesan biasa,
        // bukan command: tanpa metadata bot_admin/is_admin selalu
        // false dan pesan pelanggar tidak pernah terhapus.
        || (m.is_group
            && plugins::extra::conv_group::enforcement_needs_meta(&db_dir, &chat_str))
        // Mode admin-only: status admin pengirim harus diketahui
        // untuk perintah apa pun di grup itu (owner selalu lolos,
        // tidak perlu metadata hanya untuk gate ini).
        || (m.is_group && !is_owner && state.group_settings(&chat_str).admin_only);
    if m.is_group && needs_meta {
        let meta_fetch = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            m.client.groups().fetch_metadata(&m.chat),
        )
        .await;
        // Kegagalan fetch membuat is_admin/bot_admin false; catat
        // supaya penegakan anti* yang gagal bisa dilacak di log.
        match &meta_fetch {
            Err(_) => eprintln!(
                "[meta] fetch_metadata timeout chat={chat_str} command={command}"
            ),
            Ok(Err(e)) => eprintln!(
                "[meta] fetch_metadata gagal chat={chat_str} command={command}: {e}"
            ),
            Ok(Ok(_)) => {}
        }
        if let Ok(Ok(meta)) = meta_fetch {
            group_name = meta.subject.clone().unwrap_or_default();
            if !group_name.is_empty() {
                state.group_names.lock().unwrap().insert(chat_str.clone(), group_name.clone());
            }
            for p in &meta.participants {
                if let Some(pn) = &p.phone_number {
                    participants.push(pn.to_string());
                } else if p.jid.server == Server::Pn {
                    participants.push(p.jid.to_string());
                }
                // Pemetaan LID -> PN peserta (mention/reply di grup
                // LID datang sebagai JID @lid, nomornya dari sini).
                let pn_user = p
                    .phone_number
                    .as_ref()
                    .map(|j| j.user.to_string())
                    .or_else(|| {
                        (p.jid.server == Server::Pn).then(|| p.jid.user.to_string())
                    });
                let lid_user = p
                    .lid
                    .as_ref()
                    .map(|j| j.user.to_string())
                    .or_else(|| {
                        p.jid
                            .server
                            .is_lid_family()
                            .then(|| p.jid.user.to_string())
                    });
                if let (Some(lid), Some(pn)) = (lid_user, pn_user) {
                    lid_pn.push((lid, pn));
                }
                let p_number = p
                    .phone_number
                    .as_ref()
                    .map(|j| j.user.to_string())
                    .unwrap_or_else(|| p.jid.user.to_string());
                // Admin bebas penegakan anti*: cocokkan nomor PN
                // maupun LID pengirim (grup LID sender_number kosong).
                if p.participant_type.is_admin()
                    && ((!m.sender_number.is_empty() && p_number == m.sender_number)
                        || (p.jid.server == m.sender.server && p.jid.user == m.sender.user)
                        || p.lid.as_ref().map(|j| &j.user) == Some(&m.sender.user))
                {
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
                    || p.lid.as_ref().map(|j| j.user.to_string()).as_ref()
                        == own_lid.as_ref()
                    || (m.from_me && p.jid.user == m.sender.user)
            });
        }
    }

    // Antilink: tindak pesan berlink grup dari non-admin, jangan dispatch.
    if plugins::group::guard::check_antilink(&state, &m, is_admin, is_owner, bot_admin).await {
        return;
    }
    // Mode admin-only per grup: perintah member non-admin
    // diabaikan diam-diam (tanpa balasan). Hook interaktif
    // (AFK/kuis) ikut dilewati; penegakan anti* di bawah tetap
    // jalan agar antitoxic/antilink tidak ikut mati.
    let adminonly_blocked = adminonly_blocks(
        m.is_group,
        m.is_group && state.group_settings(&chat_str).admin_only,
        is_admin,
        is_owner,
    );
    if !adminonly_blocked {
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
    }

    // Nama grup buat log: metadata command ini, else cache,
    // else ID grup; sekalian fetch di latar biar pesan
    // berikutnya namanya ketahuan.
    if m.is_group && group_name.is_empty() {
        let cached = state.group_names.lock().unwrap().get(&chat_str).cloned();
        match cached {
            Some(name) if !name.is_empty() => group_name = name,
            Some(_) => {}
            None => {
                state.group_names.lock().unwrap().insert(chat_str.clone(), String::new());
                let st = state.clone();
                let client = m.client.clone();
                let chat = m.chat.clone();
                let key = chat_str.clone();
                tokio::spawn(async move {
                    if let Ok(Ok(meta)) = tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        client.groups().fetch_metadata(&chat),
                    ).await {
                        if let Some(subject) = meta.subject.filter(|s| !s.is_empty()) {
                            st.group_names.lock().unwrap().insert(key, subject);
                        }
                    }
                });
            }
        }
        if group_name.is_empty() {
            group_name = chat_str.clone();
        }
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
        lid_pn,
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

    // Admin-only: non-admin berhenti di sini, diam-diam.
    if adminonly_blocked {
        return;
    }

    // OSINT pack khusus premium (order Renzy 2026-12-26).
    // .menuosint tetap boleh dilihat semua orang buat upsell.
    if !ctx.is_prem
        && command != "menuosint"
        && plugins::extra::osint_pack::COMMANDS.contains(&command.as_str())
    {
        let _ = ctx
            .reply(
                "🔒 *Fitur Premium*\n\nPaket OSINT (.username, .cekip, .whois, stalker, dll) khusus user premium.\n💎 Premium juga dapat limit 1000/hari (user biasa 50).\n\nHubungi owner buat upgrade premium.",
            )
            .await;
        return;
    }

    // Limit harian: perintah berprefix memotong 1 limit (owner
    // bebas, premium kuota lebih besar, reset jam 00.00 WIB).
    // .limit/.setlimit tidak memotong. Chat biasa tanpa prefix
    // tidak dihitung.
    let limit_user = crate::lib::limit::user_id(&ctx);
    let limit_applies = !ctx.is_owner
        && !ctx.used_prefix.is_empty()
        && !matches!(command.as_str(), "limit" | "ceklimit" | "setlimit");
    if limit_applies
        && crate::lib::limit::remaining(std::path::Path::new(&db_dir), &limit_user, ctx.is_prem) == 0
    {
        let quota = crate::lib::limit::quota(std::path::Path::new(&db_dir), ctx.is_prem);
        let _ = ctx
            .reply(format!(
                "🚫 Limit harian kamu habis ({quota}/{quota}). Reset jam 00.00 WIB.{}",
                if ctx.is_prem {
                    ""
                } else {
                    "\n💎 User premium dapat limit jauh lebih banyak."
                }
            ))
            .await;
        return;
    }

    match plugins::dispatch(&ctx).await {
        Ok(true) => {
            if limit_applies {
                let _ = crate::lib::limit::consume(std::path::Path::new(&db_dir), &limit_user, ctx.is_prem);
            }
        }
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
    use super::{adminonly_blocks, parse_command};

    #[test]
    fn adminonly_gate() {
        // Grup + ON + member biasa: diblokir diam-diam.
        assert!(adminonly_blocks(true, true, false, false));
        // Admin grup dan owner selalu lolos.
        assert!(!adminonly_blocks(true, true, true, false));
        assert!(!adminonly_blocks(true, true, false, true));
        assert!(!adminonly_blocks(true, true, true, true));
        // Mode OFF: semua lolos.
        assert!(!adminonly_blocks(true, false, false, false));
        // DM tidak terpengaruh walau flag terbaca ON.
        assert!(!adminonly_blocks(false, true, false, false));
    }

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
