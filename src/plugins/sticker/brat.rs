use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.text.trim().is_empty() {
        return ctx
            .reply(format!(
                "⚠️ Contoh penggunaan:\n.{} DitssGanteng",
                ctx.command
            ))
            .await;
    }
    if ctx.text.chars().count() > 250 {
        return ctx.reply("⚠️ Karakter terbatas, maksimal 250!").await;
    }
    let cfg = &ctx.state.config;
    let mut params = vec![("text", ctx.text.clone())];
    if !cfg.api_key.is_empty() {
        params.push(("apikey", cfg.api_key.clone()));
    }
    let resp = ctx
        .state
        .http
        .post(format!("{}/v2/maker/brat", cfg.api_base))
        .query(&params)
        .send()
        .await;
    let bytes = match resp {
        Ok(r) if r.status().is_success() => match r.bytes().await {
            Ok(b) => b.to_vec(),
            Err(_) => return ctx.reply("❌ Gagal membuat stiker. Coba lagi nanti.").await,
        },
        _ => return ctx.reply("❌ Gagal membuat stiker. Coba lagi nanti.").await,
    };
    let author = format!("asuma multi device - {}", ctx.m.push_name);
    if setup::send_as_sticker(ctx.client(), ctx.chat(), bytes, &ctx.text, &author)
        .await
        .is_err()
    {
        return ctx.reply("❌ Gagal membuat stiker. Coba lagi nanti.").await;
    }
    Ok(())
}
