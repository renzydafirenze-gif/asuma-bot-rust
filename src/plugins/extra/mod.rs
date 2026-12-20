//! Paket plugin tambahan hasil porting wa-bot-rust-src (agent Renzy):
//! fun/cek/primbon, religi/tools/info, user/RPG basics.

pub mod fun_pack;
pub mod info_pack;
pub mod user_pack;

use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if fun_pack::run(ctx).await? {
        return Ok(true);
    }
    if info_pack::run(ctx).await? {
        return Ok(true);
    }
    user_pack::run(ctx).await
}
