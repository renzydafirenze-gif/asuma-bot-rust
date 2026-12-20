use std::time::Instant;

use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let start = Instant::now();
    ctx.reply("🏓 Testing speed...").await?;
    let elapsed = start.elapsed().as_millis();
    ctx.reply(format!("Pong! Speed: {elapsed}ms")).await
}
