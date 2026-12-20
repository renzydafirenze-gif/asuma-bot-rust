use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(q) = &ctx.m.quoted else {
        return ctx.reply("Reply stikernya!").await;
    };
    if q.mtype != "stickerMessage" {
        return ctx.reply("Reply stiker!").await;
    }
    let result = async {
        let media = setup::download_media(ctx.client(), &q.message).await?;
        if q.is_animated {
            // JS: upload uguu + ezgif webp->mp4. Rust: ffmpeg lokal.
            let mp4 = crate::core::media::webp_to_mp4(media).await?;
            setup::send_video(ctx.client(), ctx.chat(), mp4, Some("✅ Sticker animasi"), false)
                .await?;
        } else {
            // Sticker statis WebP -> PNG agar tampil sebagai gambar.
            let img = image::load_from_memory(&media)?;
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
    if result.is_err() {
        return ctx.reply("Gagal mengconvert sticker").await;
    }
    Ok(())
}
