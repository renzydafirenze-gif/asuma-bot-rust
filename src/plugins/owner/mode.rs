use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "public" => {
            ctx.state.set_public(true);
            ctx.reply("✅ Bot mode set to *PUBLIC*").await
        }
        "self" => {
            ctx.state.set_public(false);
            ctx.reply("✅ Bot mode set to *SELF*").await
        }
        _ => Ok(()),
    }
}
