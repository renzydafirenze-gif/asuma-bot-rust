//! .toimg: reply stiker/gambar -> gambar (stiker animasi -> video).
//! .tovid/.tovideo/.tomp4: reply stiker (statis/animasi), gambar, GIF,
//! atau video -> video mp4.

use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let to_video = matches!(ctx.command.as_str(), "tovid" | "tovideo" | "tomp4");
    let Some(q) = &ctx.m.quoted else {
        return ctx
            .reply(if to_video {
                "Reply stiker/gambar/GIF-nya dengan .tovid!"
            } else {
                "Reply stikernya!"
            })
            .await;
    };
    let accepted = if to_video {
        matches!(
            q.mtype.as_str(),
            "stickerMessage" | "imageMessage" | "videoMessage" | "documentMessage"
        )
    } else {
        matches!(q.mtype.as_str(), "stickerMessage" | "imageMessage")
    };
    if !accepted {
        return ctx
            .reply(if to_video {
                "Reply stiker, gambar, GIF, atau video!"
            } else {
                "Reply stiker atau gambar!"
            })
            .await;
    }

    let result = async {
        let media = download_quoted(ctx, q).await?;
        if to_video || (q.mtype == "stickerMessage" && q.is_animated) {
            // JS: upload uguu + ezgif webp->mp4. Rust: decode frame
            // WebP animasi di Rust + encode ffmpeg lokal (lihat
            // core::media::to_mp4; ffmpeg tidak bisa ANIM/ANMF).
            let mp4 = crate::core::media::to_mp4(media).await?;
            let caption = if q.mtype == "stickerMessage" {
                "✅ Sticker → Video"
            } else {
                "✅ → Video"
            };
            setup::send_video(ctx.client(), ctx.chat(), mp4, Some(caption), false).await?;
        } else {
            // Sticker/gambar statis -> PNG agar tampil sebagai gambar.
            let img = image::load_from_memory(&media)
                .map_err(|e| anyhow::anyhow!("gambar tidak bisa dibaca: {e}"))?;
            let mut png = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png, image::ImageFormat::Png)?;
            setup::send_image(
                ctx.client(),
                ctx.chat(),
                png.into_inner(),
                Some("✅ Sticker → Gambar"),
            )
            .await?;
        }
        anyhow::Ok(())
    }
    .await;
    if let Err(e) = result {
        eprintln!("[{}] gagal convert: {e:#}", ctx.command);
        let mut msg = format!("❌ Gagal convert: {e}");
        msg.truncate(300);
        return ctx.reply(msg).await;
    }
    Ok(())
}

/// Unduh media quoted; bila salinan quoted tidak membawa kunci unduhan
/// (kadang dilucuti WhatsApp), coba pesan asli dari cache bot.
async fn download_quoted(
    ctx: &Ctx,
    q: &crate::core::serialize::Quoted,
) -> anyhow::Result<Vec<u8>> {
    match setup::download_media(ctx.client(), &q.message).await {
        Ok(bytes) if !bytes.is_empty() => Ok(bytes),
        first => {
            if !q.id.is_empty() {
                if let Some(cached) = ctx
                    .state
                    .peek_cached_message(&ctx.m.chat.to_string(), &q.id)
                {
                    if let Ok(bytes) =
                        setup::download_media(ctx.client(), &cached.message).await
                    {
                        if !bytes.is_empty() {
                            return Ok(bytes);
                        }
                    }
                }
            }
            match first {
                Ok(_) => anyhow::bail!("media hasil unduhan kosong"),
                Err(e) => Err(anyhow::anyhow!("gagal mengunduh media: {e}")),
            }
        }
    }
}
