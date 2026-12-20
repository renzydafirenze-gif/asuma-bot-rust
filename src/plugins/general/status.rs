use crate::core::message;
use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let (_, os_release) = message::os_type_release();
    let teks = format!(
        "📊 *BOT STATUS*\n\n\
         💻 *CPU*: {}\n\
         📂 *RAM*: {:.2} MB / {:.2} GB\n\
         ⏳ *Uptime*: {}\n\
         🤖 *Mode*: {}\n\
         📱 *Platform*: linux {os_release}",
        message::cpu_model(),
        message::rss_mb(),
        message::total_ram_gb(),
        message::runtime_short(ctx.state.uptime_secs()),
        if ctx.state.is_public() { "Public" } else { "Self" },
    );
    ctx.reply(teks).await
}
