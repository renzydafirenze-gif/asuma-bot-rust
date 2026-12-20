use crate::core::message;
use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let (os_type, os_release) = message::os_type_release();
    let teks = format!(
        "🌟 *ASUMA MD - BOT INFO* 🌟\n\n\
         📅 *OS*: {os_type} {os_release}\n\
         💻 *CPU*: {}\n\
         📂 *RAM Used*: {:.2} MB\n\
         ⏳ *Uptime*: {}\n\
         📡 *Platform*: linux\n\
         💾 *Total RAM*: {:.2} GB\n\
         🚀 *Rust Version*: {}\n\
         🤖 *Bun Version*: No\n\n\
         *Asuma MD v1.0 • Rust Powered*",
        message::cpu_model(),
        message::rss_mb(),
        message::runtime_en(ctx.state.uptime_secs()),
        message::total_ram_gb(),
        env!("CARGO_PKG_VERSION"),
    );
    ctx.reply(teks).await
}
