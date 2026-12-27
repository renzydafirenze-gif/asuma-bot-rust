pub mod downloader;
pub mod extra;
pub mod general;
pub mod group;
pub mod main;
pub mod media;
pub mod owner;
pub mod sticker;
pub mod tools;

use crate::lib::handle::Ctx;

/// Dispatch plugin (src/lib/handle.js): plugin pertama yang cocok dijalankan.
/// Return Ok(true) bila ada plugin yang menangani.
pub async fn dispatch(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    match cmd {
        // main
        "menu" | "help" => main::menu::run(ctx).await?,
        "limit" | "ceklimit" | "setlimit" => crate::lib::limit::run(ctx).await?,
        // general (status: info.js & status.js sama-sama mengklaim;
        // di Rust `status` diarahkan ke status.js, `info/botinfo` ke info.js)
        "ping" | "pong" | "speed" | "latency" => general::ping::run(ctx).await?,
        "info" | "botinfo" => general::info::run(ctx).await?,
        "status" | "botstatus" => general::status::run(ctx).await?,
        // group
        "hidetag" | "tagall" => {
            if !ctx.m.is_group {
                ctx.reply("❌ Group only!").await?;
            } else {
                group::hidetag::run(ctx).await?;
            }
        }
        "kick" | "promote" | "demote" | "add" | "antilink" | "welcome" | "antidelete" | "welcomeimg" => {
            group::manage::run(ctx).await?
        }
        // .adminonly per grup (hanya admin bisa pakai bot di grup
        // itu). Di DM, .onlyadmin/.adminonly tetap toggle global
        // lama di conv_owner; .adminsaja khusus grup.
        "adminonly" | "onlyadmin" | "adminsaja" => {
            if ctx.m.is_group || cmd == "adminsaja" {
                group::manage::run(ctx).await?
            } else {
                return extra::run(ctx).await;
            }
        }
        "kudeta" | "antikudeta" => group::kudeta::run(ctx).await?,
        // .cekgroup menimpa alias groupinfo lama di conv_group/
        // conv_owner (dispatch ini jalan sebelum extra).
        "cekgroup" | "infogrup" | "groupinfo" => group::cekgroup::run(ctx).await?,
        "outgroup" | "leftgroup" | "leavegroup" | "keluargrup" => {
            group::outgroup::run(ctx).await?
        }
        // .del: admin reply pesan -> bot hapus pesan itu untuk
        // semua orang (dispatch sebelum extra, tidak ada tabrakan
        // dengan sub-perintah "del" di schedule/plugin).
        "del" | "delete" | "hapuspesan" => group::del::run(ctx).await?,
        // media
        "sticker" | "s" => media::sticker::run(ctx).await?,
        "toimg" | "toimage" | "stickertoimg" | "tovid" | "tovideo" | "tomp4" => {
            media::toimg::run(ctx).await?
        }
        "cfotolive" | "fotolive" | "livephoto" => media::fotolive::run(ctx).await?,
        "iqc" => media::extra::iqc(ctx).await?,
        "toaudio" | "tomp3" => media::extra::toaudio(ctx).await?,
        "readvo" | "rvo" | "viewonce" => media::extra::readvo(ctx).await?,
        // sticker
        "brat" | "bratt" => sticker::brat::run(ctx).await?,
        // downloader
        "tt" | "tiktok" | "tiktokvideo" | "ttmp4" | "ttdl" | "ttmp3" => {
            downloader::tiktok::run(ctx).await?
        }
        "play" | "ytmp3" | "ytmp4" => downloader::youtube::run(ctx).await?,
        "igdl" | "ig" | "instagram" | "instagramdl" => downloader::instagram::run(ctx).await?,
        // tools
        "get" | "fetch" | "curl" => tools::get::run(ctx).await?,
        "ssweb" | "screenshot" => tools::web::ssweb(ctx).await?,
        "scrape" => tools::web::scrape_page(ctx).await?,
        "headers" => tools::web::headers(ctx).await?,
        "cuaca" => tools::info::cuaca(ctx).await?,
        "sholat" | "jadwalsholat" => tools::info::sholat(ctx).await?,
        "wiki" | "wikipedia" => tools::info::wiki(ctx).await?,
        "translate" | "tr" => tools::info::translate(ctx).await?,
        "afk" => tools::fun::afk(ctx).await?,
        "remind" | "ingatkan" => tools::fun::remind(ctx).await?,
        "family100" => tools::fun::family100(ctx).await?,
        // owner
        "public" | "self" => owner_only(ctx, owner::mode::run(ctx)).await?,
        "restart" | "setpref" | "bc" | "broadcast" => {
            owner_only(ctx, owner::owner::run(ctx)).await?
        }
        "listgrup" | "listgroup" | "cekgrupbot" | "grupbot" => {
            owner_only(ctx, owner::listgrup::run(ctx)).await?
        }
        "plugin" => owner_only(ctx, owner::plugin::run(ctx)).await?,
        "listplugin" | "listp" | "listplugins" | "getp" | "gp" | "getplugin" | "getplugins"
        | "delp" | "dp" | "delplugin" | "delplugins" | "addp" | "addplugin" | "addplugins"
        | "saveplugin" | "saveplugins" | "svp" | "sp" => {
            owner_only(ctx, owner::addplugins::run(ctx)).await?
        }
        "getcase" | "addcase" | "delcase" | "listcase" | "case2plugin" | "cjs2esm"
        | "esm2cjs" => owner_only(ctx, owner::case_manager::run(ctx)).await?,
        "jadibot" | "stopjadibot" | "listjadibot" => {
            owner::jadibot::run(ctx).await?
        }
        "backup" => owner::backup::run(ctx).await?,
        "ban" | "unban" | "listban" | "banlist" => {
            owner_only(ctx, owner::ban::run(ctx)).await?
        }
        _ => return extra::run(ctx).await,
    }
    Ok(true)
}

async fn owner_only(
    ctx: &Ctx,
    fut: impl std::future::Future<Output = anyhow::Result<()>>,
) -> anyhow::Result<()> {
    if !ctx.is_owner {
        ctx.reply("❌ Owner only!").await?;
        return Ok(());
    }
    fut.await
}
