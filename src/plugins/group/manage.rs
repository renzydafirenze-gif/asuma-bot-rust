//! Perintah kelola grup: kick/promote/demote/add + toggle
//! antilink/welcome/antidelete/adminonly. Pengirim harus admin
//! (atau owner), bot harus admin untuk aksi peserta.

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

/// Normalisasi nomor ke format internasional digit saja:
/// `0812-3456-7890` / `+62 812 3456 7890` / `81234567890`
/// semua jadi `6281234567890`. Nomor luar negeri yang sudah
/// pakai kode negara dibiarkan apa adanya.
pub fn normalize_number(raw: &str) -> Option<String> {
    let mut digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(rest) = digits.strip_prefix('0') {
        digits = format!("62{rest}");
    } else if digits.starts_with('8') && (9..=13).contains(&digits.len()) {
        // Nomor lokal Indonesia tanpa 0/kode negara.
        digits = format!("62{digits}");
    }
    if (10..=15).contains(&digits.len()) {
        Some(digits)
    } else {
        None
    }
}

/// Ambil semua nomor dari teks argumen. Banyak nomor utuh dalam
/// satu perintah (`.add 0812.. 0813..`, koma juga boleh) dipecah
/// per nomor; satu nomor yang ditulis pakai spasi/strip
/// (`.add +62 812-3456-7890`) digabung jadi satu.
pub fn parse_numbers(text: &str) -> Vec<String> {
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|t| t.chars().any(|c| c.is_ascii_digit()))
        .collect();
    let digit_len = |t: &str| t.chars().filter(|c| c.is_ascii_digit()).count();
    let mut out: Vec<String> = Vec::new();
    if !tokens.is_empty() && tokens.iter().all(|t| digit_len(t) >= 9) {
        for t in tokens {
            if let Some(n) = normalize_number(t) {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    } else if let Some(n) = normalize_number(text) {
        out.push(n);
    }
    out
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
    let number = parse_numbers(&ctx.text).into_iter().next()?;
    format!("{number}@s.whatsapp.net").parse::<Jid>().ok()
}

/// Semua target `.add`: semua mention (LID dibiarkan apa adanya),
/// nomor-nomor di argumen, atau quoted sender bila keduanya kosong.
fn add_targets(ctx: &Ctx) -> Vec<Jid> {
    let mut out: Vec<Jid> = Vec::new();
    let push = |jid: Jid, out: &mut Vec<Jid>| {
        if !out.iter().any(|j| j.user == jid.user && j.server == jid.server) {
            out.push(jid);
        }
    };
    for m in &ctx.m.mentioned_jid {
        if let Ok(jid) = m.parse::<Jid>() {
            push(jid, &mut out);
        }
    }
    for n in parse_numbers(&ctx.text) {
        if let Ok(jid) = format!("{n}@s.whatsapp.net").parse::<Jid>() {
            push(jid, &mut out);
        }
    }
    if out.is_empty() {
        if let Some(q) = &ctx.m.quoted {
            if let Ok(jid) = q.sender.parse::<Jid>() {
                push(jid, &mut out);
            }
        }
    }
    out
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

/// `.add` — tambah satu/banyak anggota sekaligus, laporan per nomor.
/// Nomor lokal 08.. dinormalisasi, yang sudah anggota / tidak
/// terdaftar WhatsApp dilaporkan jelas, dan yang privasinya
/// menolak add langsung dikirimi link undangan grup via DM.
async fn add_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let targets = add_targets(ctx);
    if targets.is_empty() {
        return ctx
            .reply(format!(
                "📌 Contoh: {p}add 081234567890\nBisa banyak sekaligus: {p}add 0812.. 0813.. 62814..\nAtau mention / reply orangnya.",
                p = ctx.used_prefix
            ))
            .await;
    }
    const MAX_ADD: usize = 20;
    let (targets, overflow) = if targets.len() > MAX_ADD {
        (targets[..MAX_ADD].to_vec(), targets.len() - MAX_ADD)
    } else {
        (targets, 0)
    };
    let client = ctx.client();
    let groups = client.groups();
    let mut lines: Vec<String> = Vec::new();
    let mut mentions: Vec<String> = Vec::new();

    // Anggota saat ini (metadata segar; fallback ctx.participants).
    let mut member_ids: std::collections::HashSet<String> = ctx
        .participants
        .iter()
        .filter_map(|p| p.split('@').next().map(str::to_string))
        .collect();
    if let Ok(Ok(meta)) = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        groups.fetch_metadata(ctx.chat()),
    )
    .await
    {
        for p in &meta.participants {
            member_ids.insert(p.jid.user.to_string());
            if let Some(pn) = &p.phone_number {
                member_ids.insert(pn.user.to_string());
            }
        }
    }

    // Cek terdaftar WhatsApp untuk target nomor (PN); LID dilewati.
    // Bila ceknya gagal, lanjut add saja — server yang memutuskan.
    let pn_targets: Vec<Jid> = targets
        .iter()
        .filter(|j| j.server == Server::Pn)
        .cloned()
        .collect();
    let mut unregistered: std::collections::HashSet<String> = Default::default();
    if !pn_targets.is_empty() {
        if let Ok(Ok(results)) = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            client.contacts().is_on_whatsapp(&pn_targets),
        )
        .await
        {
            for r in results {
                if !r.is_registered {
                    unregistered.insert(r.jid.user.to_string());
                }
            }
        }
    }

    let mut to_add: Vec<Jid> = Vec::new();
    for t in &targets {
        if member_ids.contains(&t.user.to_string()) {
            lines.push(format!("ℹ️ @{} sudah jadi anggota grup ini.", t.user));
            mentions.push(t.to_string());
        } else if unregistered.contains(&t.user.to_string()) {
            lines.push(format!("❌ +{} tidak terdaftar di WhatsApp.", t.user));
        } else {
            to_add.push(t.clone());
        }
    }

    if !to_add.is_empty() {
        match groups.add_participants(ctx.chat().clone(), &to_add).await {
            Ok(responses) => {
                let mut invite_link: Option<Option<String>> = None;
                for t in &to_add {
                    let resp = responses.iter().find(|r| {
                        r.jid.user == t.user
                            || r.phone_number
                                .as_ref()
                                .is_some_and(|pn| pn.user == t.user)
                    });
                    match resp {
                        Some(r) if r.is_ok() => {
                            lines.push(format!("✅ @{} berhasil ditambahkan ke grup.", t.user));
                            mentions.push(t.to_string());
                        }
                        Some(r) => {
                            let code = r.error.clone().unwrap_or_default();
                            if code == "403" || r.add_request.is_some() {
                                // Privasi menolak add langsung: kirim
                                // link undangan grup ke DM target.
                                if invite_link.is_none() {
                                    invite_link = Some(
                                        groups
                                            .get_invite_link(ctx.chat().clone(), false)
                                            .await
                                            .ok(),
                                    );
                                }
                                let group_name = if ctx.group_name.is_empty() {
                                    "grup ini".to_string()
                                } else {
                                    format!("grup *{}*", ctx.group_name)
                                };
                                let sent = match &invite_link {
                                    Some(Some(link)) => setup::send_text(
                                        client,
                                        t,
                                        &format!(
                                            "👋 Halo! Kamu diundang bergabung ke {group_name}.\nKlik link ini untuk masuk:\n{link}"
                                        ),
                                    )
                                    .await
                                    .is_ok(),
                                    _ => false,
                                };
                                if sent {
                                    lines.push(format!(
                                        "📩 +{} privasinya menolak ditambah langsung, link undangan sudah dikirim via DM.",
                                        t.user
                                    ));
                                } else if let Some(Some(link)) = &invite_link {
                                    lines.push(format!(
                                        "📩 +{} privasinya menolak ditambah langsung dan DM gagal terkirim. Kirimkan link ini manual:\n{link}",
                                        t.user
                                    ));
                                } else {
                                    lines.push(format!(
                                        "❌ +{} privasinya menolak ditambah langsung, dan link undangan gagal diambil.",
                                        t.user
                                    ));
                                }
                            } else if code == "409" {
                                lines.push(format!("ℹ️ @{} sudah jadi anggota grup ini.", t.user));
                                mentions.push(t.to_string());
                            } else if code == "404" {
                                lines.push(format!("❌ +{} tidak terdaftar di WhatsApp.", t.user));
                            } else {
                                lines.push(format!(
                                    "❌ +{} gagal ditambahkan (kode {code}).",
                                    t.user
                                ));
                            }
                        }
                        None => {
                            lines.push(format!(
                                "⚠️ +{} tidak ada respons dari WhatsApp, cek daftar anggota.",
                                t.user
                            ));
                        }
                    }
                }
            }
            Err(e) => {
                return ctx.reply(format!("❌ Gagal menjalankan add: {e}")).await;
            }
        }
    }
    if overflow > 0 {
        lines.push(format!(
            "⚠️ {overflow} nomor sisanya tidak diproses (maks {MAX_ADD} per perintah)."
        ));
    }
    let text = lines.join("\n");
    setup::send_text_mentions(client, ctx.chat(), &text, mentions).await
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let cmd = ctx.command.as_str();
    // Toggle pengaturan grup.
    if matches!(
        cmd,
        "antilink" | "welcome" | "antidelete" | "welcomeimg" | "adminonly" | "onlyadmin"
            | "adminsaja"
    ) {
        if !guard_admin(ctx).await? {
            return Ok(());
        }
        let chat_str = ctx.chat().to_string();
        let current = ctx.state.group_settings(&chat_str);
        let (label, now) = match cmd {
            "antilink" => ("Antilink", current.antilink),
            "welcome" => ("Welcome", current.welcome),
            "welcomeimg" => ("Welcome gambar PP grup", current.welcome_img),
            "adminonly" | "onlyadmin" | "adminsaja" => {
                ("Admin Only (hanya admin bisa pakai bot)", current.admin_only)
            }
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
            "welcomeimg" => s.welcome_img = value,
            "adminonly" | "onlyadmin" | "adminsaja" => s.admin_only = value,
            _ => s.antidelete = value,
        });
        let note = if matches!(cmd, "adminonly" | "onlyadmin" | "adminsaja") && value {
            "\nℹ️ Perintah member non-admin di grup ini sekarang diabaikan diam-diam. Admin + owner tetap bisa."
        } else if cmd == "welcomeimg" && value && !current.welcome {
            "\nℹ️ Aktifkan juga .welcome on agar sambutannya terkirim."
        } else if cmd == "antilink" && value && !ctx.bot_admin {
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
    if cmd == "add" {
        return add_cmd(ctx).await;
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
    use super::{normalize_number, parse_numbers, parse_on_off};

    #[test]
    fn normalize_local_formats() {
        assert_eq!(normalize_number("081234567890").as_deref(), Some("6281234567890"));
        assert_eq!(normalize_number("+62 812-3456-7890").as_deref(), Some("6281234567890"));
        assert_eq!(normalize_number("6281234567890").as_deref(), Some("6281234567890"));
        assert_eq!(normalize_number("81234567890").as_deref(), Some("6281234567890"));
        assert_eq!(normalize_number("+1 415 555 0132").as_deref(), Some("14155550132"));
        assert_eq!(normalize_number("12345"), None);
        assert_eq!(normalize_number("halo"), None);
    }

    #[test]
    fn parse_multi_numbers() {
        assert_eq!(
            parse_numbers("081234567890 081398765432"),
            vec!["6281234567890", "6281398765432"]
        );
        assert_eq!(
            parse_numbers("081234567890, +6281398765432; 6281455566677"),
            vec!["6281234567890", "6281398765432", "6281455566677"]
        );
        // Satu nomor ditulis pakai spasi/strip = satu nomor.
        assert_eq!(parse_numbers("+62 812-3456-7890"), vec!["6281234567890"]);
        assert_eq!(parse_numbers("0812 3456 7890"), vec!["6281234567890"]);
        // Duplikat dibuang, teks kosong tidak menghasilkan apa-apa.
        assert_eq!(parse_numbers("081234567890 6281234567890"), vec!["6281234567890"]);
        assert!(parse_numbers("").is_empty());
        assert!(parse_numbers("@user").is_empty());
    }

    #[test]
    fn parse_toggle() {
        assert_eq!(parse_on_off("on"), Some(true));
        assert_eq!(parse_on_off(" OFF "), Some(false));
        assert_eq!(parse_on_off("aktif"), Some(true));
        assert_eq!(parse_on_off(""), None);
        assert_eq!(parse_on_off("gas"), None);
    }
}
