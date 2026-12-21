//! `.del` (alias `.delete`, `.hapuspesan`): admin/owner me-reply
//! pesan dengan `.del`, bot menghapus pesan yang di-reply itu
//! untuk semua orang (admin revoke), sekalian menghapus pesan
//! perintah `.del`-nya sendiri bila bisa. Bot harus admin grup.

use whatsapp_rust::prelude::*;
use whatsapp_rust::send::RevokeType;

use crate::core::serialize::Quoted;
use crate::lib::handle::Ctx;

/// Target hapus dari pesan yang di-reply: (id pesan, JID pengirim
/// aslinya). None bila tidak ada reply, id kosong, atau pengirim
/// quote kosong/tidak bisa di-parse.
fn extract_target(quoted: Option<&Quoted>) -> Option<(String, Jid)> {
    let q = quoted?;
    if q.id.trim().is_empty() || q.sender.trim().is_empty() {
        return None;
    }
    let sender = q.sender.trim().parse::<Jid>().ok()?;
    Some((q.id.clone(), sender))
}

/// Bentuk JID alternatif (PN bila JID-nya LID dan pemetaannya
/// diketahui dari metadata grup, atau sebaliknya). Di grup
/// ber-addressing LID, revoke dengan bentuk yang salah bisa
/// ditolak server diam-diam (pola yang sama dengan fix antitoxic).
fn alt_jid(jid: &Jid, lid_pn: &[(String, String)]) -> Option<Jid> {
    let user = jid.user.to_string();
    if jid.server.is_lid_family() {
        let pn = lid_pn
            .iter()
            .find(|(lid, _)| lid == &user)
            .map(|(_, pn)| pn.clone())?;
        format!("{pn}@s.whatsapp.net").parse::<Jid>().ok()
    } else {
        let lid = lid_pn
            .iter()
            .find(|(_, pn)| pn == &user)
            .map(|(lid, _)| lid.clone())?;
        format!("{lid}@lid").parse::<Jid>().ok()
    }
}

/// Admin revoke satu pesan; coba JID pengirim apa adanya lalu
/// bentuk alternatifnya bila ditolak. Return error terakhir bila
/// semua kandidat gagal.
async fn revoke(ctx: &Ctx, msg_id: &str, original_sender: &Jid) -> Result<(), String> {
    let mut candidates = vec![original_sender.clone()];
    if let Some(alt) = alt_jid(original_sender, &ctx.lid_pn) {
        if alt != *original_sender {
            candidates.push(alt);
        }
    }
    let mut last_err = String::new();
    for sender in candidates {
        match ctx
            .client()
            .revoke_message_raw(
                ctx.chat().clone(),
                msg_id.to_string(),
                RevokeType::Admin {
                    original_sender: sender.clone(),
                },
            )
            .await
        {
            Ok(_) => return Ok(()),
            Err(e) => {
                eprintln!(
                    "[del] revoke gagal chat={} id={msg_id} original_sender={sender}: {e}",
                    ctx.chat()
                );
                last_err = e.to_string();
            }
        }
    }
    Err(last_err)
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx
            .reply("❌ Command ini hanya bisa digunakan di grup!")
            .await;
    }
    if !(ctx.is_admin || ctx.is_owner) {
        return ctx
            .reply("❌ Hanya admin grup atau owner yang bisa menghapus pesan orang!")
            .await;
    }
    let Some((target_id, target_sender)) = extract_target(ctx.m.quoted.as_ref()) else {
        return ctx
            .reply(format!(
                "📌 Reply pesan yang mau dihapus, lalu ketik *{p}del*",
                p = ctx.used_prefix
            ))
            .await;
    };
    if !ctx.bot_admin {
        return ctx
            .reply("❌ Bot harus jadi admin grup dulu untuk menghapus pesan orang!")
            .await;
    }

    if let Err(e) = revoke(ctx, &target_id, &target_sender).await {
        return ctx
            .reply(format!(
                "❌ Gagal menghapus pesan itu: {e}\n(Mungkin pesan sudah terlalu lama atau sudah terhapus.)"
            ))
            .await;
    }

    // Bersihkan sekalian pesan perintah .del-nya sendiri; gagal
    // di sini tidak apa-apa, target utamanya sudah terhapus.
    // Tidak ada balasan sukses biar grup bersih.
    if let Err(e) = revoke(ctx, &ctx.m.id.clone(), &ctx.m.sender.clone()).await {
        eprintln!("[del] hapus pesan perintah gagal chat={}: {e}", ctx.chat());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::waproto::whatsapp as wa;

    fn quoted(id: &str, sender: &str) -> Quoted {
        Quoted {
            mtype: "conversation".to_string(),
            id: id.to_string(),
            sender: sender.to_string(),
            text: "halo".to_string(),
            message: wa::Message::default(),
            is_animated: false,
        }
    }

    #[test]
    fn extract_target_dari_reply() {
        let q = quoted("ABC123", "6281234567890@s.whatsapp.net");
        let (id, sender) = extract_target(Some(&q)).unwrap();
        assert_eq!(id, "ABC123");
        assert_eq!(sender.user.to_string(), "6281234567890");

        // Pengirim LID tetap diterima apa adanya.
        let q = quoted("XYZ", "12345678901234@lid");
        let (_, sender) = extract_target(Some(&q)).unwrap();
        assert!(sender.server.is_lid_family());
    }

    #[test]
    fn extract_target_tanpa_reply_atau_kosong() {
        assert!(extract_target(None).is_none());
        assert!(extract_target(Some(&quoted("", "6281234567890@s.whatsapp.net"))).is_none());
        assert!(extract_target(Some(&quoted("ABC", ""))).is_none());
        assert!(extract_target(Some(&quoted("ABC", "  "))).is_none());
    }

    #[test]
    fn alt_jid_pn_lid() {
        let map = vec![("111222333".to_string(), "6281234567890".to_string())];
        let lid: Jid = "111222333@lid".parse().unwrap();
        let alt = alt_jid(&lid, &map).unwrap();
        assert_eq!(alt.to_string(), "6281234567890@s.whatsapp.net");

        let pn: Jid = "6281234567890@s.whatsapp.net".parse().unwrap();
        let alt = alt_jid(&pn, &map).unwrap();
        assert_eq!(alt.to_string(), "111222333@lid");

        // Tidak ada pemetaan -> tidak ada alternatif.
        let asing: Jid = "999888777@lid".parse().unwrap();
        assert!(alt_jid(&asing, &map).is_none());
    }
}
