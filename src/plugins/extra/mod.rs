//! Paket plugin tambahan hasil porting wa-bot-rust-src (agent Renzy):
//! fun/cek/primbon, religi/tools/info, user/RPG basics.
//!
//! Batch konversi 788 plugin JS (2026-12-20, order Renzy "convert
//! yg 700 plugin itu kerust, yang belum ada, tanpa apikey pakai
//! scrape atau lokal aja"): conv_fun, conv_group(+state), conv_rpg,
//! conv_tools, conv_owner(+state), conv_ai. Pack lama didahulukan
//! agar perilaku perintah existing tidak berubah (mis. .bucin tetap
//! cek persen fun_pack, .gacha tetap alias cekgacha).

pub mod conv_ai;
pub mod doc_pack;
pub mod exif_pack;
pub mod five_pack;
pub mod conv_fun;
pub mod conv_group;
pub mod conv_group_state;
pub mod conv_owner;
pub mod conv_owner_state;
pub mod conv_rpg;
pub mod conv_tools;
pub mod fun_pack;
pub mod rpg_pack;
pub mod info_pack;
pub mod mc_pack;
pub mod user_pack;
pub mod noapi_pack;
pub mod osint_pack;
pub mod owner_relay;
pub mod resi_hp_pack;
pub mod soc_vs;
pub mod sound_pack;
pub mod werewolf;

use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if fun_pack::run(ctx).await? {
        return Ok(true);
    }
    if info_pack::run(ctx).await? {
        return Ok(true);
    }
    if user_pack::run(ctx).await? {
        return Ok(true);
    }
    if noapi_pack::run(ctx).await? {
        return Ok(true);
    }
    if sound_pack::run(ctx).await? {
        return Ok(true);
    }
    // OSINT publik sebelum conv_*: .ipinfo di sini lebih lengkap
    // (reverse DNS) daripada alias ipwho di conv_tools.
    if osint_pack::run(ctx).await? {
        return Ok(true);
    }
    // Relay chat owner (.lapor/.balas) sebelum conv_*.
    if owner_relay::run(ctx).await? {
        return Ok(true);
    }
    // .cekexif metadata media lokal.
    if exif_pack::run(ctx).await? {
        return Ok(true);
    }
    // .cekdoc isi/metadata dokumen lokal (PDF/DOCX/ZIP/APK/dll).
    if doc_pack::run(ctx).await? {
        return Ok(true);
    }
    // .wastalk/.menfess/.anime/.crypto/.hotnews (sebelum conv_*:
    // menimpa alias .anime gaya gambar & .menfess confess lama).
    if five_pack::run(ctx).await? {
        return Ok(true);
    }
    // .vs/.vssoc perbandingan SoC.
    if soc_vs::run(ctx).await? {
        return Ok(true);
    }
    // .mcs status server Minecraft (mcsrvstat.us).
    if mc_pack::run(ctx).await? {
        return Ok(true);
    }
    // .cekresi/.hp (+.spekhp lebih lengkap dari conv_tools lama).
    if resi_hp_pack::run(ctx).await? {
        return Ok(true);
    }
    if rpg_pack::run(ctx).await? {
        return Ok(true);
    }
    if conv_fun::run(ctx).await? {
        return Ok(true);
    }
    if conv_group::run(ctx).await? {
        return Ok(true);
    }
    if conv_rpg::run(ctx).await? {
        return Ok(true);
    }
    if conv_tools::run(ctx).await? {
        return Ok(true);
    }
    if conv_owner::run(ctx).await? {
        return Ok(true);
    }
    if werewolf::run(ctx).await? {
        return Ok(true);
    }
    conv_ai::run(ctx).await
}
