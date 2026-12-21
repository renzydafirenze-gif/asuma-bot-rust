use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx
            .reply("❌ Command ini hanya bisa digunakan di grup!")
            .await;
    }
    if !(ctx.is_owner || ctx.is_admin) {
        return ctx
            .reply("❌ Hanya admin grup atau owner yang bisa menggunakan command ini!")
            .await;
    }
    let mentions: Vec<String> = ctx
        .participants
        .iter()
        .filter(|p| p.ends_with("@s.whatsapp.net"))
        .cloned()
        .collect();
    if mentions.is_empty() {
        return ctx
            .reply("❌ Tidak ada nomor telepon yang valid untuk di-mention!")
            .await;
    }
    let message = if ctx.text.trim().is_empty() {
        "📢 *PENTING!* Perhatian untuk semua anggota grup.".to_string()
    } else {
        ctx.text.clone()
    };
    // Perintah tag-all eksplisit: satu-satunya jalur mention tersembunyi.
    setup::send_text_tagall(ctx.client(), ctx.chat(), &message, mentions).await
}
