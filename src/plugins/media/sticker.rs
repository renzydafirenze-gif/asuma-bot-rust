use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let (target_msg, mime) = match &ctx.m.quoted {
        Some(q) => (q.message.clone(), setup::media_mimetype(&q.message)),
        None => (
            (*ctx.m.message).clone(),
            setup::media_mimetype(&ctx.m.message),
        ),
    };
    if !(mime.contains("image") || mime.contains("video")) {
        return ctx
            .reply(format!(
                "❌ Command .{} hanya untuk image/video!\n\nCara penggunaan:\n1. Kirim gambar/video dengan caption .{}\n2. Atau reply gambar/video dengan .{}",
                ctx.command, ctx.command, ctx.command
            ))
            .await;
    }
    ctx.reply("🔄 Processing sticker...").await?;
    let media = match setup::download_media(ctx.client(), &target_msg).await {
        Ok(m) => m,
        Err(_) => return ctx.reply("❌ Gagal mengunduh media").await,
    };
    if let Err(e) =
        setup::send_as_sticker(ctx.client(), ctx.chat(), media, "Asuma Bot", "ditss").await
    {
        return ctx.reply(format!("❌ Gagal: {e}")).await;
    }
    Ok(())
}
