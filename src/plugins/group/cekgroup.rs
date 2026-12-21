//! `.cekgroup` (alias `.infogrup`, `.groupinfo`) — info lengkap grup.
//!
//! Di dalam grup: grup ini. Dari DM (atau grup lain): argumen link
//! invite `chat.whatsapp.com/<kode>`, JID grup `...@g.us`, atau ID
//! grup mentah. Link invite di-resolve via `get_invite_info`; bila
//! bot ternyata anggota grup itu, metadata penuh diambil ulang via
//! `fetch_metadata` biar daftar peserta/admin lengkap.
//!
//! Yang ditampilkan: nama, deskripsi, tanggal dibuat (WIB),
//! pembuat/owner grup + apakah dia masih di grup atau sudah out
//! (dicocokkan lintas PN/LID ke daftar peserta), jumlah member,
//! daftar admin, bot admin atau bukan, pengaturan announce/
//! restrict (locked)/ephemeral/persetujuan member, dan ID grup.
//!
//! Kejujuran data: metadata dari link invite bisa parsial (daftar
//! peserta tidak lengkap). Kalau pembuat tidak ketemu di daftar
//! parsial, statusnya dilaporkan "tidak bisa dipastikan", bukan
//! asal bilang sudah out. Sama untuk status admin bot.

use std::collections::HashSet;
use std::time::Duration;

use whatsapp_rust::prelude::*;
use whatsapp_rust::{GroupMetadata, GroupParticipant};

use crate::lib::handle::Ctx;
use crate::lib::setup;

/// Maksimal admin yang didaftar satu-satu (sisanya "+N lagi").
const ADMIN_LIST_CAP: usize = 25;
/// Maksimal panjang deskripsi yang ditampilkan.
const DESC_CAP: usize = 1000;

// ---------- target perintah ----------

#[derive(Debug, PartialEq)]
pub enum Target {
    /// Tanpa argumen: grup tempat perintah dikirim.
    Current,
    /// Kode invite dari link chat.whatsapp.com / kode mentah.
    Invite(String),
    /// JID grup eksplisit.
    GroupJid(String),
    /// Argumen tidak dikenali.
    Invalid,
}

/// Parse argumen `.cekgroup [link|jid|id]`.
pub fn parse_target(text: &str) -> Target {
    let arg = text.trim().split_whitespace().next().unwrap_or("");
    if arg.is_empty() {
        return Target::Current;
    }
    if let Some(rest) = arg.split("chat.whatsapp.com/").nth(1) {
        let code: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        return if code.len() >= 8 {
            Target::Invite(code)
        } else {
            Target::Invalid
        };
    }
    if let Some(id) = arg.strip_suffix("@g.us") {
        return if is_group_id(id) {
            Target::GroupJid(arg.to_string())
        } else {
            Target::Invalid
        };
    }
    if is_group_id(arg) {
        return Target::GroupJid(format!("{arg}@g.us"));
    }
    // Kode invite mentah (tanpa link): alfanumerik panjang.
    if (16..=30).contains(&arg.len()) && arg.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Target::Invite(arg.to_string());
    }
    Target::Invalid
}

/// ID grup WA: angka panjang, grup lama format `<nomor>-<timestamp>`.
fn is_group_id(id: &str) -> bool {
    id.len() >= 10
        && id
            .chars()
            .all(|c| c.is_ascii_digit() || c == '-')
        && id.chars().any(|c| c.is_ascii_digit())
}

// ---------- logika status pembuat & bot (murni, mudah dites) ----------

/// Ringkasan peserta untuk pencocokan identitas lintas PN/LID.
#[derive(Debug, Clone)]
pub struct ParticipantInfo {
    /// Semua identitas dikenal: user JID, nomor PN, user LID.
    pub ids: Vec<String>,
    /// JID untuk mention/tampilan (PN bila ada, selain itu JID asli).
    pub display_jid: String,
    pub username: Option<String>,
    pub is_admin: bool,
    pub is_super_admin: bool,
}

impl ParticipantInfo {
    fn matches(&self, wanted: &HashSet<String>) -> bool {
        self.ids.iter().any(|id| wanted.contains(id))
    }
}

#[derive(Debug, PartialEq)]
pub enum CreatorStatus {
    /// Pembuat masih di grup (admin/superadmin atau member biasa).
    StillIn { is_admin: bool, is_super_admin: bool },
    /// Pembuat sudah tidak ada di daftar peserta yang lengkap.
    Out,
    /// Tidak bisa dipastikan (daftar peserta parsial / creator kosong).
    Unknown,
}

/// Status pembuat grup: cocokkan identitas creator (PN+LID) ke
/// daftar peserta. Ketemu = masih di grup. Tidak ketemu hanya
/// berarti "sudah out" bila daftar peserta lengkap; dari link
/// invite daftarnya bisa parsial, jadi statusnya Unknown.
pub fn creator_status(
    creator_ids: &HashSet<String>,
    participants: &[ParticipantInfo],
    list_complete: bool,
) -> CreatorStatus {
    if creator_ids.is_empty() {
        return CreatorStatus::Unknown;
    }
    if let Some(p) = participants.iter().find(|p| p.matches(creator_ids)) {
        return CreatorStatus::StillIn {
            is_admin: p.is_admin,
            is_super_admin: p.is_super_admin,
        };
    }
    if list_complete {
        CreatorStatus::Out
    } else {
        CreatorStatus::Unknown
    }
}

#[derive(Debug, PartialEq)]
pub enum BotStatus {
    Admin,
    Member,
    /// Bot tidak ada di daftar peserta yang lengkap.
    NotMember,
    /// Daftar parsial dan bot tidak ketemu: tidak bisa dipastikan.
    Unknown,
}

pub fn bot_status(
    bot_ids: &HashSet<String>,
    participants: &[ParticipantInfo],
    list_complete: bool,
) -> BotStatus {
    if let Some(p) = participants.iter().find(|p| p.matches(bot_ids)) {
        return if p.is_admin {
            BotStatus::Admin
        } else {
            BotStatus::Member
        };
    }
    if list_complete {
        BotStatus::NotMember
    } else {
        BotStatus::Unknown
    }
}

/// Daftar peserta dianggap lengkap bila metadata diambil penuh
/// (bot anggota) dan jumlah peserta tidak kalah dari hitungan
/// server, atau hitungan server sama dengan daftar yang diterima.
pub fn list_is_complete(meta: &GroupMetadata, full_fetch: bool) -> bool {
    match meta.participant_count {
        Some(count) => (count as usize) <= meta.participants.len(),
        None => full_fetch,
    }
}

fn participant_info(p: &GroupParticipant) -> ParticipantInfo {
    let mut ids = vec![p.jid.user.to_string()];
    if let Some(pn) = &p.phone_number {
        ids.push(pn.user.to_string());
    }
    if let Some(lid) = &p.lid {
        ids.push(lid.user.to_string());
    }
    ParticipantInfo {
        ids,
        display_jid: p
            .phone_number
            .as_ref()
            .map(|j| j.to_string())
            .unwrap_or_else(|| p.jid.to_string()),
        username: p.username.as_ref().map(|u| u.to_string()),
        is_admin: p.is_admin(),
        is_super_admin: p.is_super_admin(),
    }
}

// ---------- format ----------

const BULAN: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// "21 Desember 2026, 12.48 WIB" dari unix seconds.
pub fn fmt_wib(unix_secs: u64) -> Option<String> {
    use chrono::{Datelike, TimeZone, Timelike};
    let offset = chrono::FixedOffset::east_opt(7 * 3600)?;
    let dt = offset.timestamp_opt(unix_secs as i64, 0).single()?;
    Some(format!(
        "{} {} {}, {:02}.{:02} WIB",
        dt.day(),
        BULAN[(dt.month0()) as usize],
        dt.year(),
        dt.hour(),
        dt.minute()
    ))
}

/// Umur grup dari tanggal dibuat, mis. "3 tahun 2 bulan".
pub fn fmt_age(created_unix: u64, now_unix: u64) -> Option<String> {
    let secs = now_unix.checked_sub(created_unix)?;
    let days = secs / 86_400;
    if days < 1 {
        return Some("hari ini".to_string());
    }
    if days < 30 {
        return Some(format!("{days} hari"));
    }
    if days < 365 {
        return Some(format!("{} bulan", days / 30));
    }
    let years = days / 365;
    let months = (days % 365) / 30;
    if months == 0 {
        Some(format!("{years} tahun"))
    } else {
        Some(format!("{years} tahun {months} bulan"))
    }
}

/// Durasi pesan sementara (ephemeral) yang manusiawi.
pub fn fmt_ephemeral(expiration_secs: Option<u32>) -> String {
    match expiration_secs {
        None | Some(0) => "Off / tidak terdeteksi".to_string(),
        Some(86_400) => "ON — 24 jam".to_string(),
        Some(604_800) => "ON — 7 hari".to_string(),
        Some(7_776_000) => "ON — 90 hari".to_string(),
        Some(s) if s % 86_400 == 0 => format!("ON — {} hari", s / 86_400),
        Some(s) if s % 3_600 == 0 => format!("ON — {} jam", s / 3_600),
        Some(s) => format!("ON — {s} detik"),
    }
}

fn truncate(text: &str, cap: usize) -> String {
    if text.chars().count() <= cap {
        return text.to_string();
    }
    let cut: String = text.chars().take(cap).collect();
    format!("{cut}…")
}

// ---------- perintah ----------

async fn fetch_full(ctx: &Ctx, jid: &Jid) -> Option<GroupMetadata> {
    match tokio::time::timeout(
        Duration::from_secs(10),
        ctx.client().groups().fetch_metadata(jid),
    )
    .await
    {
        Ok(Ok(meta)) => Some(meta),
        _ => None,
    }
}

/// Nama tampilan pembuat: username peserta/metadata, atau nama
/// terverifikasi (akun bisnis) via get_user_info. Best effort.
async fn creator_name(
    ctx: &Ctx,
    meta: &GroupMetadata,
    participants: &[ParticipantInfo],
    creator_ids: &HashSet<String>,
) -> Option<String> {
    if let Some(name) = participants
        .iter()
        .find(|p| p.matches(creator_ids))
        .and_then(|p| p.username.clone())
        .filter(|s| !s.trim().is_empty())
    {
        return Some(name);
    }
    if let Some(name) = meta
        .creator_username
        .clone()
        .filter(|s| !s.trim().is_empty())
    {
        return Some(name);
    }
    let pn = meta.creator_pn.as_ref().or(meta.creator.as_ref())?;
    if let Ok(Ok(map)) = tokio::time::timeout(
        Duration::from_secs(5),
        ctx.client().contacts().get_user_info(std::slice::from_ref(pn)),
    )
    .await
    {
        if let Some(info) = map.values().next() {
            if let Some(name) = info
                .verified_name
                .as_ref()
                .and_then(|v| v.name.clone())
                .filter(|s| !s.trim().is_empty())
            {
                return Some(name);
            }
        }
    }
    None
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let p = &ctx.used_prefix;
    // (metadata, diambil penuh?, sumber label)
    let (meta, full_fetch, source): (GroupMetadata, bool, &str) = match parse_target(&ctx.text) {
        Target::Current => {
            if !ctx.m.is_group {
                return ctx
                    .reply(format!(
                        "👥 *CEK GROUP*\n\nDi dalam grup: `{p}cekgroup`\nDari chat pribadi: `{p}cekgroup <link grup>` atau `{p}cekgroup <id grup>@g.us`"
                    ))
                    .await;
            }
            match fetch_full(ctx, ctx.chat()).await {
                Some(meta) => (meta, true, "grup ini"),
                None => {
                    return ctx
                        .reply("❌ Gagal mengambil info grup. Coba lagi sebentar lagi.")
                        .await
                }
            }
        }
        Target::GroupJid(jid_str) => {
            let Ok(jid) = jid_str.parse::<Jid>() else {
                return ctx.reply("❌ JID grup tidak valid.").await;
            };
            match fetch_full(ctx, &jid).await {
                Some(meta) => (meta, true, "JID grup"),
                None => {
                    return ctx
                        .reply(
                            "❌ Gagal mengambil info grup itu. Bot kemungkinan bukan \
                             anggotanya — dari luar grup pakai link invite: \
                             `.cekgroup https://chat.whatsapp.com/xxxx`",
                        )
                        .await
                }
            }
        }
        Target::Invite(code) => {
            let invite_meta = match tokio::time::timeout(
                Duration::from_secs(10),
                ctx.client().groups().get_invite_info(&code),
            )
            .await
            {
                Ok(Ok(meta)) => meta,
                Ok(Err(e)) => {
                    return ctx
                        .reply(format!("❌ Link grup tidak valid atau sudah hangus: {e}"))
                        .await
                }
                Err(_) => return ctx.reply("❌ Timeout cek link grup, coba lagi.").await,
            };
            // Bot anggota grup itu? Ambil metadata penuh biar lengkap.
            match fetch_full(ctx, &invite_meta.id.clone()).await {
                Some(meta) => (meta, true, "link invite (bot anggota, data penuh)"),
                None => (invite_meta, false, "link invite (data bisa parsial)"),
            }
        }
        Target::Invalid => {
            return ctx
                .reply(format!(
                    "❌ Argumen tidak dikenali. Pakai: `{p}cekgroup`, \
                     `{p}cekgroup https://chat.whatsapp.com/xxxx`, atau \
                     `{p}cekgroup <id grup>@g.us`"
                ))
                .await;
        }
    };

    let participants: Vec<ParticipantInfo> =
        meta.participants.iter().map(participant_info).collect();
    let complete = list_is_complete(&meta, full_fetch);

    // Identitas pembuat (PN + LID).
    let mut creator_ids: HashSet<String> = HashSet::new();
    if let Some(c) = &meta.creator {
        creator_ids.insert(c.user.to_string());
    }
    if let Some(c) = &meta.creator_pn {
        creator_ids.insert(c.user.to_string());
    }
    let creator_display_jid = meta
        .creator_pn
        .as_ref()
        .or(meta.creator.as_ref())
        .map(|j| j.to_string());
    let status = creator_status(&creator_ids, &participants, complete);
    let name = creator_name(ctx, &meta, &participants, &creator_ids).await;

    // Identitas bot (PN + LID).
    let mut bot_ids: HashSet<String> = HashSet::new();
    if let Some(pn) = ctx.client().pn() {
        bot_ids.insert(pn.user.to_string());
    }
    if let Some(lid) = ctx.client().lid() {
        bot_ids.insert(lid.user.to_string());
    }
    if ctx.m.from_me {
        bot_ids.insert(ctx.m.sender.user.to_string());
        if !ctx.m.sender_number.is_empty() {
            bot_ids.insert(ctx.m.sender_number.clone());
        }
    }
    let bot = bot_status(&bot_ids, &participants, complete);

    let total = meta
        .participant_count
        .map(|c| c as usize)
        .unwrap_or(participants.len());
    let admins: Vec<&ParticipantInfo> =
        participants.iter().filter(|x| x.is_admin).collect();

    let mut mentions: Vec<String> = Vec::new();
    let mut text = String::from("👥 *CEK GROUP*\n");
    text += &format!(
        "\n> 📛 Nama: *{}*",
        meta.subject
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "-".to_string())
    );
    text += &format!("\n> 🆔 ID grup: `{}`", meta.id);
    text += &format!("\n> 🔎 Sumber data: {source}");

    // Pembuat / owner.
    match &creator_display_jid {
        Some(jid) => {
            let user = jid.split('@').next().unwrap_or(jid);
            mentions.push(jid.clone());
            text += &format!("\n> 👑 Pembuat grup: @{user}");
            if let Some(name) = &name {
                text += &format!(" ({name})");
            }
            if let Some(cc) = &meta.creator_country_code {
                text += &format!(" [{cc}]");
            }
        }
        None => text += "\n> 👑 Pembuat grup: _tidak diketahui dari metadata_",
    }
    text += &match &status {
        CreatorStatus::StillIn {
            is_super_admin: true,
            ..
        } => "\n> 🚪 Status pembuat: ✅ *Masih di grup* (superadmin/owner)".to_string(),
        CreatorStatus::StillIn { is_admin: true, .. } => {
            "\n> 🚪 Status pembuat: ✅ *Masih di grup* (admin)".to_string()
        }
        CreatorStatus::StillIn { .. } => {
            "\n> 🚪 Status pembuat: ✅ *Masih di grup* (member biasa)".to_string()
        }
        CreatorStatus::Out => {
            "\n> 🚪 Status pembuat: ❌ *Sudah out* (tidak ada di daftar peserta)".to_string()
        }
        CreatorStatus::Unknown => {
            if creator_ids.is_empty() {
                "\n> 🚪 Status pembuat: ❓ tidak bisa dipastikan (metadata tanpa creator)"
                    .to_string()
            } else {
                "\n> 🚪 Status pembuat: ❓ tidak bisa dipastikan (daftar peserta dari \
                 link invite tidak lengkap; pembuat tidak ketemu di daftar parsial)"
                    .to_string()
            }
        }
    };
    // Superadmin sekarang (bisa beda dari pembuat bila pembuat out).
    let super_admins: Vec<&ParticipantInfo> =
        participants.iter().filter(|x| x.is_super_admin).collect();
    if !super_admins.is_empty()
        && !matches!(
            status,
            CreatorStatus::StillIn {
                is_super_admin: true,
                ..
            }
        )
    {
        let list: Vec<String> = super_admins
            .iter()
            .map(|x| {
                mentions.push(x.display_jid.clone());
                format!("@{}", x.display_jid.split('@').next().unwrap_or(""))
            })
            .collect();
        text += &format!("\n> 👑 Superadmin sekarang: {}", list.join(", "));
    }

    // Tanggal dibuat.
    match meta.creation_time.and_then(fmt_wib) {
        Some(created) => {
            text += &format!("\n> 📅 Dibuat: {created}");
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if let Some(age) = meta.creation_time.and_then(|t| fmt_age(t, now)) {
                text += &format!(" (umur grup ±{age})");
            }
        }
        None => text += "\n> 📅 Dibuat: _tidak diketahui_",
    }

    text += &format!(
        "\n> 👥 Member: *{total}* (admin {})",
        admins.len()
    );
    if !complete && total > participants.len() {
        text += &format!(
            "\n> ⚠️ Daftar peserta parsial: {} dari {total} yang terlihat",
            participants.len()
        );
    }
    text += &format!(
        "\n> 🤖 Bot: {}",
        match bot {
            BotStatus::Admin => "✅ admin grup",
            BotStatus::Member => "member biasa (bukan admin)",
            BotStatus::NotMember => "bukan anggota grup",
            BotStatus::Unknown => "tidak bisa dipastikan dari data link invite",
        }
    );

    // Pengaturan grup.
    text += &format!(
        "\n> 💬 Chat (announce): {}",
        if meta.is_announcement {
            "hanya admin yang bisa chat"
        } else {
            "semua member bisa chat"
        }
    );
    text += &format!(
        "\n> ✏️ Ubah info grup (restrict): {}",
        if meta.is_locked {
            "hanya admin"
        } else {
            "semua member"
        }
    );
    text += &format!(
        "\n> ⏳ Pesan sementara: {}",
        fmt_ephemeral(meta.ephemeral.as_ref().and_then(|e| e.expiration))
    );
    text += &format!(
        "\n> 📥 Persetujuan member baru: {}",
        if meta.membership_approval {
            "ON (admin harus menyetujui)"
        } else {
            "OFF"
        }
    );
    if meta.is_parent_group {
        text += "\n> 🏘️ Jenis: grup komunitas (parent)";
    } else if let Some(parent) = &meta.parent_group_jid {
        text += &format!("\n> 🏘️ Jenis: subgrup komunitas (`{parent}`)");
    }

    // Daftar admin.
    if admins.is_empty() {
        text += "\n\n👑 *Admin:* _tidak terdeteksi dari data yang diterima_";
    } else {
        text += &format!("\n\n👑 *Admin ({})*\n", admins.len());
        for (i, admin) in admins.iter().take(ADMIN_LIST_CAP).enumerate() {
            let user = admin.display_jid.split('@').next().unwrap_or("");
            mentions.push(admin.display_jid.clone());
            text += &format!(
                "{}. @{}{}\n",
                i + 1,
                user,
                if admin.is_super_admin {
                    " 👑 (owner)"
                } else {
                    ""
                }
            );
        }
        if admins.len() > ADMIN_LIST_CAP {
            text += &format!("… +{} admin lagi\n", admins.len() - ADMIN_LIST_CAP);
        }
    }

    // Deskripsi.
    let desc = meta
        .description
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Tidak ada deskripsi".to_string());
    text += &format!("\n📝 *Deskripsi:*\n{}", truncate(desc.trim(), DESC_CAP));

    setup::send_text_mentions(ctx.client(), ctx.chat(), &text, mentions).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn participant(ids: &[&str], is_admin: bool, is_super: bool) -> ParticipantInfo {
        ParticipantInfo {
            ids: ids.iter().map(|s| s.to_string()).collect(),
            display_jid: format!("{}@s.whatsapp.net", ids[0]),
            username: None,
            is_admin,
            is_super_admin: is_super,
        }
    }

    fn id_set(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn creator_masih_di_grup_via_pn_dan_lid() {
        let participants = vec![
            // Pembuat tampil sebagai LID jid, PN-nya dikenal.
            participant(&["111lid", "628111"], true, true),
            participant(&["628222"], true, false),
            participant(&["628333"], false, false),
        ];
        // Creator dari metadata: PN saja.
        assert_eq!(
            creator_status(&id_set(&["628111"]), &participants, true),
            CreatorStatus::StillIn {
                is_admin: true,
                is_super_admin: true
            }
        );
        // Creator dari metadata: LID saja.
        assert_eq!(
            creator_status(&id_set(&["111lid"]), &participants, true),
            CreatorStatus::StillIn {
                is_admin: true,
                is_super_admin: true
            }
        );
        // Pembuat masih ada tapi sudah jadi member biasa.
        let demoted = vec![participant(&["628111", "111lid"], false, false)];
        assert_eq!(
            creator_status(&id_set(&["628111", "111lid"]), &demoted, true),
            CreatorStatus::StillIn {
                is_admin: false,
                is_super_admin: false
            }
        );
    }

    #[test]
    fn creator_sudah_out_daftar_lengkap() {
        let participants = vec![
            participant(&["628222"], true, true), // superadmin baru
            participant(&["628333"], false, false),
        ];
        assert_eq!(
            creator_status(&id_set(&["628111", "111lid"]), &participants, true),
            CreatorStatus::Out
        );
    }

    #[test]
    fn creator_tidak_pasti_daftar_parsial() {
        // Dari link invite: peserta parsial, pembuat tidak ketemu
        // -> Unknown, bukan Out. Ketemu -> tetap StillIn.
        let partial = vec![participant(&["628222"], true, false)];
        assert_eq!(
            creator_status(&id_set(&["628111"]), &partial, false),
            CreatorStatus::Unknown
        );
        let partial_found = vec![participant(&["111lid", "628111"], true, true)];
        assert_eq!(
            creator_status(&id_set(&["628111"]), &partial_found, false),
            CreatorStatus::StillIn {
                is_admin: true,
                is_super_admin: true
            }
        );
        // Creator kosong dari metadata.
        assert_eq!(
            creator_status(&id_set(&[]), &partial, true),
            CreatorStatus::Unknown
        );
    }

    #[test]
    fn status_bot_admin_member_out_unknown() {
        let participants = vec![
            participant(&["999lid", "628999"], true, false), // bot admin (LID jid)
            participant(&["628222"], false, false),
        ];
        assert_eq!(
            bot_status(&id_set(&["628999", "999lid"]), &participants, true),
            BotStatus::Admin
        );
        let member = vec![participant(&["628999"], false, false)];
        assert_eq!(
            bot_status(&id_set(&["628999"]), &member, true),
            BotStatus::Member
        );
        assert_eq!(
            bot_status(&id_set(&["628999"]), &member, false),
            BotStatus::Member
        );
        let others = vec![participant(&["628222"], true, false)];
        assert_eq!(
            bot_status(&id_set(&["628999"]), &others, true),
            BotStatus::NotMember
        );
        assert_eq!(
            bot_status(&id_set(&["628999"]), &others, false),
            BotStatus::Unknown
        );
    }

    #[test]
    fn parse_target_cekgroup() {
        assert_eq!(parse_target(""), Target::Current);
        assert_eq!(parse_target("   "), Target::Current);
        assert_eq!(
            parse_target("https://chat.whatsapp.com/AbCdEfGhIjKlMnOpQrStUv"),
            Target::Invite("AbCdEfGhIjKlMnOpQrStUv".to_string())
        );
        assert_eq!(
            parse_target("chat.whatsapp.com/AbCdEfGhIjKlMnOpQrStUv?x=1"),
            Target::Invite("AbCdEfGhIjKlMnOpQrStUv".to_string())
        );
        assert_eq!(
            parse_target("120363012345678901@g.us"),
            Target::GroupJid("120363012345678901@g.us".to_string())
        );
        assert_eq!(
            parse_target("120363012345678901"),
            Target::GroupJid("120363012345678901@g.us".to_string())
        );
        assert_eq!(
            parse_target("628123456789-1600000000@g.us"),
            Target::GroupJid("628123456789-1600000000@g.us".to_string())
        );
        assert_eq!(
            parse_target("AbCdEfGhIjKlMnOpQrStUv"),
            Target::Invite("AbCdEfGhIjKlMnOpQrStUv".to_string())
        );
        assert_eq!(parse_target("halo"), Target::Invalid);
        assert_eq!(parse_target("12345@g.us"), Target::Invalid);
        assert_eq!(
            parse_target("https://chat.whatsapp.com/abc"),
            Target::Invalid
        );
    }

    #[test]
    fn format_wib_umur_ephemeral() {
        // 2026-12-21 05:48:00 UTC = 12:48 WIB.
        assert_eq!(
            fmt_wib(1_797_832_080).as_deref(),
            Some("21 Desember 2026, 12.48 WIB")
        );
        assert_eq!(fmt_age(1_000_000, 1_000_000 + 3_600).as_deref(), Some("hari ini"));
        assert_eq!(
            fmt_age(0, 400 * 86_400).as_deref(),
            Some("1 tahun 1 bulan")
        );
        assert_eq!(fmt_age(100, 50), None);
        assert_eq!(fmt_ephemeral(None), "Off / tidak terdeteksi");
        assert_eq!(fmt_ephemeral(Some(0)), "Off / tidak terdeteksi");
        assert_eq!(fmt_ephemeral(Some(86_400)), "ON — 24 jam");
        assert_eq!(fmt_ephemeral(Some(604_800)), "ON — 7 hari");
        assert_eq!(fmt_ephemeral(Some(7_776_000)), "ON — 90 hari");
    }
}
