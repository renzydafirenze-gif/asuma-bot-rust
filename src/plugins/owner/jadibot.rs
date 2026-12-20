use crate::clone::manager;
use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "jadibot" => {
            let Some(number) = ctx.args.first() else {
                return ctx
                    .reply("❌ Masukkan nomor!\nContoh: .jadibot <nomor>")
                    .await;
            };
            manager::jadibot(ctx, number).await
        }
        "stopjadibot" => {
            let Some(number) = ctx.args.first() else {
                return ctx
                    .reply("❌ Masukkan nomor!\nContoh: .stopjadibot <nomor>")
                    .await;
            };
            manager::stopjadibot(ctx, number).await
        }
        "listjadibot" => manager::listjadibot(ctx).await,
        _ => Ok(()),
    }
}
