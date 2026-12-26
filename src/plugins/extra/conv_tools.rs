//! Batch D konversi 788 plugin JS: tools/search/download/sticker/
//! random/anime (daftar convert788/D_tools_search_dl.txt, 136 entri).
//!
//! Tanpa API key: yt-dlp subprocess, scrape halaman publik, render
//! lokal (image/ab_glyph/ffmpeg), dan endpoint publik keyless
//! (AniList GraphQL, trace.moe, waifu.pics, ipwho.is, lrclib,
//! iTunes Search, PDDikti, is.gd, catbox.moe anonim, paste.rs,
//! guerrillamail, twemoji/Noto emoji CDN, Google translate_tts).
//! URL pengguna selalu divalidasi anti-SSRF
//! (scrape::validate_public_url / http_client), media maks 64 MB.
//!
//! Sengaja TIDAK diimplementasikan (alasan di laporan batch):
//! terabox & shopeedl (login/sign), ephoto (form token ephoto360),
//! cekxl (telco), nikparser (doxing NIK), sendngl/spamngl (spam
//! anonim), imgtoprompt (AI vision), musikapaini/searchthatsong
//! (Shazam), pap (foto orang), setpp/setname/setbio/delpp (profil
//! bot, di luar cakupan batch ini), loli (nama dari random/anime.js
//! tidak dibuat), autoanimewinbu mode auto-upload (hanya list/cek
//! rilis terbaru), transkrip audio lokal (tidak ada STT offline;
//! URL video memakai subtitle yt-dlp), ptv (whatsapp-rust 0.9 tidak
//! punya helper kirim PTV; video dipotong persegi), sa (stiker
//! bersuara tidak didukung setup; stiker + audio dikirim terpisah).

use std::collections::HashMap;
use std::io::Cursor;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::lib::handle::Ctx;
use crate::lib::{scrape, setup};

const MAX_MEDIA: usize = 64 * 1024 * 1024;
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                  (KHTML, like Gecko) Chrome/120.0 Safari/537.36";

pub const MENU: &str = "\
📥 *Downloader*: .aio .facebookdl .dailymotiondl .douyindl .likeedl .snackvideodl .threaddl .rednotedl .capcutdl .cocofundl .instagramdl .tiktokdl .tiktokdl2 .videy .alightmotion .mediafiredl .pixeldraindl .sfiledl .githubdl .pindl .spotifydl
🔎 *Search*: .yts .ttsearch .tiktokfoto .playvid .playcall .playch .vcplay .ptvsearch .playtiktok .playrich .spotify .splay .spotplay .soundcloud .playsoundcloud .google .bingimage .gsmarena .spekhp .bandingkan-hp .chords .resep .film .movieku .filmget .animeapaini .topanime .autoanimewinbu .pixiv .mangatoon .melolo .mcpedl .android1 .android1-get .nerdfont .dafont .pddikti .pinvid .carigrup
🛠️ *Tools*: .converter .kalender .invoicemaker .pastebin .getpaste .shortlink .tourl .qrgen .ipwho .phisingataubukan .caribug .hd .hd2 .hd3 .hdvid .wink .carbon .nulis .qwa .qc .q .emojitoimage .emojitoanimasi .tempmail .transkrip .videotranscribe .tovn .ptv .reminder .cekidch .izen .canlyrics .ttselon
🎨 *Sticker*: .attp .ttp .bratlocal .bratgreen .bratextra .bratvid .bratvid2 .emojimix .smeme .smemevid .swm .sa .linesticker .stickerly .stickerpack .pinpack
🎲 *Random*: .waifu .neko .meme .lahelu .ppcouple .quotesimage .barandom
🎚️ *AudioFX*: .audiofx .bass .nightcore .slow .reverse .deep .echo .robot .tupai (reply audio/video)";

pub const COMMANDS: &[&str] = &[
    // download (yt-dlp generik + direct-file + scrape)
    "aio", "facebookdl", "fbdown", "fb", "facebook", "fbdl", "dailymotiondl",
    "douyindl", "likeedl", "lkdl", "likee", "lk", "snackvideodl", "svdl",
    "snackvideo", "sv", "threaddl", "rednotedl", "capcutdl", "ccdl", "capcut",
    "cc", "cocofundl", "cfdl", "cocofun", "cf", "instagramdl", "tiktokdl",
    "tiktokdl2", "ttdown2", "videy", "vdl", "videydownload", "videydl",
    "alightmotion", "mediafiredl", "pixeldraindl", "sfiledl", "sfile",
    "sfiledownload", "githubdl", "gitdl", "gitclone", "repodownload", "pindl",
    "spotifydl", "spdl", "spotdl",
    // search
    "yts", "ytsearch", "youtubesearch", "ttsearch", "tiktoksearch",
    "searchtiktok", "tiktokfoto", "ttfoto", "ttphotosearch",
    "searchtiktokfoto", "playvid", "playvideo", "playmp4", "playcall",
    "telepon", "vcplay", "vc", "voicechat", "playvc", "playch", "pch",
    "playsaluran", "ptvsearch", "ptvs", "playtiktok", "ttplay", "tiktokplay",
    "playrich", "richplay", "playhtml", "spotify", "spotifysearch", "spsearch",
    "splay", "spotifyplay", "musiccard", "spotplay", "sp", "soundcloud",
    "scsearch", "scs", "playsoundcloud", "playsc", "google", "gsearch",
    "bingimage", "imagesearch", "carigambar", "bingimg", "gsmarena", "gsm",
    "phonespec", "spekhp", "spek", "spesifikasi", "bandingkan-hp",
    "bandingkanhp", "comparehp", "advance-comparation", "bandingkan-device",
    "compare", "chords", "chord", "kunci", "kuncigitar", "resep", "resepmasak",
    "resepmasakan", "caramasak", "film", "movie", "nonton", "lk21", "movieku",
    "carifilm", "carimovie", "filmget", "getfilm", "filmdetail", "filminfo",
    "animeapaini", "whatanime", "animesearch", "sauceanime", "searchanime",
    "topanime", "autoanimewinbu", "aaw", "autoanime", "pixiv", "pixivsearch",
    "caripixiv", "mangatoon", "mtoon", "mangatoonsearch", "searchmangatoon",
    "melolo", "melolodrama", "dramamelolo", "mcpedl", "mcpe", "mcpesearch",
    "searchmcpe", "android1", "an1", "android1-get", "an1get", "an1dl",
    "nerdfont", "nerdfont-ambil", "dafont-ambil", "fontambil", "dafont",
    "daffont", "carifont", "pddikti", "dikti", "carimahasiswa", "pinvid",
    "pinvideo", "pinterestv", "pinv", "carigrup", "searchgrup", "findgrup",
    "grupwa",
    // tools
    "converter", "convert", "konversi", "kalender", "calendar", "kaljawa",
    "pasaran", "invoicemaker", "invoice", "faktur", "nota", "pastebin",
    "paste", "pb", "getpaste", "getpb", "shortlink", "tinyurl", "shorturl",
    "pendekin", "tourl", "upload", "catbox", "qrgen", "makeqr", "buatqr",
    "ipwho", "iplookup", "ipinfo", "phisingataubukan", "caribug", "debug",
    "findbug", "remini", "hd", "enhance", "upscale", "hd2", "hd3", "hdvid",
    "hdvideo", "enhancevid", "hdv", "wink", "winkenhance", "winkhd", "wenhance",
    "carbon", "nulis", "tulis", "write", "qwa", "quotewa", "fakeqwa", "qc",
    "quotecard", "quotly", "bubblechat", "qcsticker", "qcs", "quotlysticker",
    "q", "quoted", "inspect", "emojitoimage", "emojitoanimasi", "tempmail",
    "tmpmail", "trashmail", "transkrip", "stt", "speechtotext", "transcribe",
    "videotranscribe", "tovn", "tovoicenote", "toptt", "audiotovn", "ptv",
    "pvideo", "circlevideo", "reminder", "alarm", "timer", "cekidch", "idch",
    "channelid", "infoch", "channelinfo", "izen", "skiplink", "canlyrics",
    "canlirik", "applelirik", "lirikplayer", "ttselon",
    // sticker
    "attp", "attp2", "attp3", "ttp", "texttopicture", "bratlocal", "bratgojo",
    "bratvermeil", "bratgreen", "brat2", "bratextra", "bratanime", "bratbahlil",
    "brathd", "bratpatrick", "bratsquidward", "bratwhite", "bratchika",
    "bratkobato", "bratmenhera", "bratnezuko", "bratqiqi", "bratruromiya",
    "bratumaru", "bratvid", "bratgif", "bratvideo", "bratvid2", "bratv2",
    "emojimix", "mixemoji", "emix", "smeme", "memesticker", "memes",
    "smemevid", "smemevideo", "memevid", "swm", "wm", "stickerwm",
    "stickermark", "colong", "sa", "stickeraudio", "stikeraudio", "saudio",
    "linesticker", "linepack", "line", "stickerly", "stikerly",
    "stickerlysearch", "stickerpack", "stickersearch", "searchsticker",
    "pinpack", "ppack", "pinsticker", "pinsearchpack",
    // random
    "waifu", "neko", "shinobu", "megumin", "bully", "cuddle", "cry", "hug",
    "awoo", "kiss", "lick", "pat", "smug", "bonk", "yeet", "blush", "smile",
    "wave", "highfive", "handhold", "nom", "bite", "glomp", "slap", "kill",
    "happy", "poke", "dance", "cringe", "meme", "memeindonesia", "lahelu",
    "randommeme", "ppcouple", "cp", "ppcp", "quotesimage", "quoteimg",
    "quotes-image", "qimg", "barandom", "bluearchive", "ba",
    // audiofx (nama efek = perintah, seperti JS)
    "audiofx", "bass", "blown", "deep", "earrape", "echo", "fast", "fat",
    "nightcore", "reverse", "robot", "slow", "smooth", "tupai", "superfast",
    "superslow", "tremolo", "vibrato", "phone", "cave", "radio", "demon",
    "underwater", "concert", "8bit", "helium",
];

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    let _ = ctx.m.react("⏳").await;
    if let Err(e) = dispatch(ctx, cmd).await {
        let _ = ctx.m.react("❌").await;
        ctx.reply(format!("❌ {e}")).await?;
    }
    Ok(true)
}

async fn dispatch(ctx: &Ctx, cmd: &str) -> anyhow::Result<()> {
    match cmd {
        // --- downloader yt-dlp generik ---
        "aio" => dl_ytdlp(ctx, "📥 *All-in-One Downloader*", None).await,
        "facebookdl" | "fbdown" | "fb" | "facebook" | "fbdl" => {
            dl_ytdlp(ctx, "📘 *Facebook*", Some("facebook.")).await
        }
        "dailymotiondl" => dl_ytdlp(ctx, "🎬 *Dailymotion*", Some("dailymotion.")).await,
        "douyindl" => dl_ytdlp(ctx, "🎵 *Douyin*", Some("douyin.")).await,
        "likeedl" | "lkdl" | "likee" | "lk" => dl_ytdlp(ctx, "💃 *Likee*", Some("likee.")).await,
        "snackvideodl" | "svdl" | "snackvideo" | "sv" => {
            dl_ytdlp(ctx, "🍿 *SnackVideo*", Some("snackvideo.")).await
        }
        "threaddl" => dl_ytdlp(ctx, "🧵 *Threads*", Some("threads.")).await,
        "rednotedl" => dl_ytdlp(ctx, "📕 *RedNote/Xiaohongshu*", Some("xiaohongshu.")).await,
        "capcutdl" | "ccdl" | "capcut" | "cc" => dl_ytdlp(ctx, "✂️ *CapCut*", Some("capcut.")).await,
        "cocofundl" | "cfdl" | "cocofun" | "cf" => {
            dl_ytdlp(ctx, "🥥 *CocoFun*", Some("cocofun.")).await
        }
        "instagramdl" => dl_ytdlp(ctx, "📸 *Instagram*", Some("instagram.")).await,
        "tiktokdl" | "tiktokdl2" | "ttdown2" => dl_tiktok(ctx).await,
        "videy" | "vdl" | "videydownload" | "videydl" => dl_videy(ctx).await,
        "alightmotion" => dl_alight(ctx).await,
        "mediafiredl" => dl_mediafire(ctx).await,
        "pixeldraindl" => dl_pixeldrain(ctx).await,
        "sfiledl" | "sfile" | "sfiledownload" => dl_sfile(ctx).await,
        "githubdl" | "gitdl" | "gitclone" | "repodownload" => dl_github(ctx).await,
        "pindl" => dl_pinterest(ctx).await,
        "spotifydl" | "spdl" | "spotdl" => dl_spotify(ctx).await,
        // --- search ---
        "yts" | "ytsearch" | "youtubesearch" => search_yts(ctx).await,
        "ttsearch" | "tiktoksearch" | "searchtiktok" => search_tiktok(ctx, false).await,
        "tiktokfoto" | "ttfoto" | "ttphotosearch" | "searchtiktokfoto" => {
            search_tiktok(ctx, true).await
        }
        "playvid" | "playvideo" | "playmp4" => play_search(ctx, DlMode::Video, "🎬").await,
        "playcall" | "telepon" | "vcplay" | "vc" | "voicechat" | "playvc" | "playch"
        | "pch" | "playsaluran" | "playrich" | "richplay" | "playhtml" => {
            play_search(ctx, DlMode::Audio, "🎵").await
        }
        "ptvsearch" | "ptvs" | "playtiktok" | "ttplay" | "tiktokplay" => {
            search_tiktok(ctx, false).await
        }
        "spotify" | "spotifysearch" | "spsearch" => search_spotify(ctx).await,
        "splay" | "spotifyplay" | "musiccard" | "spotplay" | "sp" => play_spotify(ctx).await,
        "soundcloud" | "scsearch" | "scs" => search_soundcloud(ctx).await,
        "playsoundcloud" | "playsc" => play_soundcloud(ctx).await,
        "google" | "gsearch" => search_google(ctx).await,
        "bingimage" | "imagesearch" | "carigambar" | "bingimg" => search_bing_image(ctx).await,
        "gsmarena" | "gsm" | "phonespec" => search_gsmarena(ctx).await,
        "spekhp" | "spek" | "spesifikasi" => search_spekhp(ctx).await,
        "bandingkan-hp" | "bandingkanhp" | "comparehp" | "advance-comparation"
        | "bandingkan-device" | "compare" => compare_hp(ctx).await,
        "chords" | "chord" | "kunci" | "kuncigitar" => search_chords(ctx).await,
        "resep" | "resepmasak" | "resepmasakan" | "caramasak" => search_resep(ctx).await,
        "film" | "movie" | "nonton" | "lk21" | "movieku" | "carifilm" | "carimovie" => {
            search_film(ctx).await
        }
        "filmget" | "getfilm" | "filmdetail" | "filminfo" => film_detail(ctx).await,
        "animeapaini" | "whatanime" | "animesearch" | "sauceanime" | "searchanime" => {
            anime_apaini(ctx).await
        }
        "topanime" => top_anime(ctx).await,
        "autoanimewinbu" | "aaw" | "autoanime" => winbu_latest(ctx).await,
        "pixiv" | "pixivsearch" | "caripixiv" => {
            search_site(ctx, "pixiv.net/artworks", "🎨 *PIXIV SEARCH*").await
        }
        "mangatoon" | "mtoon" | "mangatoonsearch" | "searchmangatoon" => {
            search_site(ctx, "mangatoon.mobi", "📚 *MANGATOON SEARCH*").await
        }
        "melolo" | "melolodrama" | "dramamelolo" => {
            search_site(ctx, "melolo", "🎭 *MELOLO DRAMA*").await
        }
        "mcpedl" | "mcpe" | "mcpesearch" | "searchmcpe" => search_mcpedl(ctx).await,
        "android1" | "an1" => search_android1(ctx).await,
        "android1-get" | "an1get" | "an1dl" => dl_android1(ctx).await,
        "nerdfont" => search_nerdfont(ctx).await,
        "dafont" | "daffont" | "carifont" => search_dafont(ctx).await,
        "nerdfont-ambil" | "dafont-ambil" | "fontambil" => dl_dafont(ctx).await,
        "pddikti" | "dikti" | "carimahasiswa" => search_pddikti(ctx).await,
        "pinvid" | "pinvideo" | "pinterestv" | "pinv" => search_pinvid(ctx).await,
        "carigrup" | "searchgrup" | "findgrup" | "grupwa" => search_carigrup(ctx).await,
        // --- tools ---
        "converter" | "convert" | "konversi" => converter(ctx).await,
        "kalender" | "calendar" | "kaljawa" | "pasaran" => kalender(ctx).await,
        "invoicemaker" | "invoice" | "faktur" | "nota" => invoice(ctx).await,
        "pastebin" | "paste" | "pb" => paste_create(ctx).await,
        "getpaste" | "getpb" => paste_get(ctx).await,
        "shortlink" | "tinyurl" | "shorturl" | "pendekin" => shortlink(ctx).await,
        "tourl" | "upload" | "catbox" => tourl(ctx).await,
        "qrgen" | "makeqr" | "buatqr" => qrgen(ctx).await,
        "ipwho" | "iplookup" | "ipinfo" => ipwho(ctx).await,
        "phisingataubukan" => phising_check(ctx).await,
        "caribug" | "debug" | "findbug" => caribug(ctx).await,
        "remini" | "hd" | "enhance" | "upscale" | "hd2" | "hd3" => hd_image(ctx).await,
        "hdvid" | "hdvideo" | "enhancevid" | "hdv" | "wink" | "winkenhance"
        | "winkhd" | "wenhance" => hd_video(ctx).await,
        "carbon" => carbon(ctx).await,
        "nulis" | "tulis" | "write" => nulis(ctx).await,
        "qwa" | "quotewa" | "fakeqwa" => quote_card(ctx, false).await,
        "qc" | "quotecard" | "quotly" | "bubblechat" => quote_card(ctx, false).await,
        "qcsticker" | "qcs" | "quotlysticker" => quote_card(ctx, true).await,
        "q" | "quoted" | "inspect" => inspect_quoted(ctx).await,
        "emojitoimage" => emoji_image(ctx, false).await,
        "emojitoanimasi" => emoji_image(ctx, true).await,
        "tempmail" | "tmpmail" | "trashmail" => tempmail(ctx).await,
        "transkrip" | "stt" | "speechtotext" | "transcribe" | "videotranscribe" => {
            transkrip(ctx).await
        }
        "tovn" | "tovoicenote" | "toptt" | "audiotovn" => tovn(ctx).await,
        "ptv" | "pvideo" | "circlevideo" => ptv(ctx).await,
        "reminder" | "alarm" | "timer" => reminder(ctx).await,
        "cekidch" | "idch" | "channelid" | "infoch" | "channelinfo" => cekidch(ctx).await,
        "izen" | "skiplink" => izen(ctx).await,
        "canlyrics" | "canlirik" | "applelirik" | "lirikplayer" => canlyrics(ctx).await,
        "ttselon" => ttselon(ctx).await,
        // --- sticker ---
        "attp" | "attp2" | "attp3" => attp(ctx).await,
        "ttp" | "texttopicture" => ttp(ctx).await,
        "bratlocal" | "bratgojo" | "bratvermeil" => brat_color(ctx, [255, 255, 255], [0, 0, 0]).await,
        "bratgreen" | "brat2" => brat_color(ctx, [138, 206, 0], [0, 0, 0]).await,
        "bratextra" | "bratanime" | "bratbahlil" | "brathd" | "bratpatrick"
        | "bratsquidward" | "bratwhite" | "bratchika" | "bratkobato" | "bratmenhera"
        | "bratnezuko" | "bratqiqi" | "bratruromiya" | "bratumaru" => {
            brat_color(ctx, [245, 240, 255], [30, 20, 60]).await
        }
        "bratvid" | "bratgif" | "bratvideo" | "bratvid2" | "bratv2" => brat_vid(ctx).await,
        "emojimix" | "mixemoji" | "emix" => emojimix(ctx).await,
        "smeme" | "memesticker" | "memes" => smeme(ctx).await,
        "smemevid" | "smemevideo" | "memevid" => smemevid(ctx).await,
        "swm" | "wm" | "stickerwm" | "stickermark" | "colong" => swm(ctx).await,
        "sa" | "stickeraudio" | "stikeraudio" | "saudio" => sticker_audio(ctx).await,
        "linesticker" | "linepack" | "line" => search_linesticker(ctx).await,
        "stickerly" | "stikerly" | "stickerlysearch" => {
            search_site(ctx, "sticker.ly", "🎨 *STICKER.LY SEARCH*").await
        }
        "stickerpack" | "stickersearch" | "searchsticker" => search_stickerpack(ctx).await,
        "pinpack" | "ppack" | "pinsticker" | "pinsearchpack" => pinpack(ctx).await,
        // --- random ---
        "meme" | "memeindonesia" | "lahelu" | "randommeme" => random_meme(ctx).await,
        "ppcouple" | "cp" | "ppcp" => ppcouple(ctx).await,
        "quotesimage" | "quoteimg" | "quotes-image" | "qimg" => quotes_image(ctx).await,
        "barandom" | "bluearchive" | "ba" => ba_random(ctx).await,
        // --- audiofx ---
        "audiofx" => audiofx(ctx, None).await,
        _ if audio_effect(cmd).is_some() => audiofx(ctx, Some(cmd)).await,
        // sisa COMMANDS = tipe anime waifu.pics
        _ => random_anime(ctx, cmd).await,
    }
}

// ---------------------------------------------------------------------------
// Helper umum
// ---------------------------------------------------------------------------

fn need_text<'a>(ctx: &'a Ctx, contoh: &str) -> anyhow::Result<&'a str> {
    let t = ctx.text.trim();
    if t.is_empty() {
        anyhow::bail!("Masukkan inputnya dulu.\n\nContoh: `{}{}`", ctx.used_prefix, contoh);
    }
    Ok(t)
}

fn need_url(ctx: &Ctx, contoh: &str) -> anyhow::Result<String> {
    let t = need_text(ctx, contoh)?;
    let raw = t.split_whitespace().next().unwrap_or(t);
    let url = scrape::validate_public_url(raw).map_err(|e| anyhow::anyhow!("{e}: {raw}"))?;
    Ok(url.to_string())
}

static RNG_STATE: AtomicU64 = AtomicU64::new(0);

fn rand_idx(len: usize) -> usize {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ RNG_STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut x = seed | 1;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % len.max(1) as u64) as usize
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find(';').filter(|&e| e <= 12) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let ent = &tail[1..end];
        let decoded: Option<String> = match ent {
            "amp" => Some("&".into()),
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "quot" => Some("\"".into()),
            "apos" | "#39" => Some("'".into()),
            "nbsp" => Some(" ".into()),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32).map(|c| c.to_string())
            }
            _ if ent.starts_with('#') => {
                ent[1..].parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string())
            }
            _ => None,
        };
        match decoded {
            Some(d) => out.push_str(&d),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// HTML -> teks polos: buang script/style/tag, rapikan spasi per baris.
pub fn html_to_text(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["script", "style", "noscript"] {
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(start) = lower.find(&format!("<{tag}")) else { break };
            let Some(end_rel) = lower[start..].find(&format!("</{tag}>")) else { break };
            let end = start + end_rel + tag.len() + 3;
            s.replace_range(start..end.min(s.len()), " ");
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push('\n');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let text = decode_entities(&out);
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let a = s.find(start)? + start.len();
    let b = s[a..].find(end)? + a;
    Some(&s[a..b])
}

fn og_meta(html: &str, prop: &str) -> Option<String> {
    for pat in [
        format!("property=\"og:{prop}\" content=\""),
        format!("content=\""),
    ] {
        if pat.starts_with("property") {
            if let Some(v) = between(html, &pat, "\"") {
                return Some(decode_entities(v));
            }
        }
    }
    // Urutan atribut terbalik: content="..." property="og:x"
    let marker = format!("property=\"og:{prop}\"");
    let pos = html.find(&marker)?;
    let before = &html[..pos];
    let cpos = before.rfind("content=\"")? + "content=\"".len();
    let end = before[cpos..].find('"')? + cpos;
    Some(decode_entities(&before[cpos..end]))
}

/// Semua URL http(s) yang muncul di HTML/JSON mentah.
fn find_urls(text: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find("http") {
        let tail = &rest[pos..];
        if tail.starts_with("http://") || tail.starts_with("https://") {
            let end = tail
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | '\\'))
                .unwrap_or(tail.len());
            let url = decode_entities(&tail[..end]).trim_end_matches(['.', ',']).to_string();
            if !urls.contains(&url) {
                urls.push(url);
            }
            rest = &tail[end..];
        } else {
            rest = &tail[4..];
        }
    }
    urls
}

/// Pasangan (judul, URL) dari tag <a href="...">judul</a>.
pub fn parse_links(html: &str, base: &str, must_contain: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("href=\"") {
        let tail = &rest[pos + 6..];
        let Some(end) = tail.find('"') else { break };
        let href = decode_entities(&tail[..end]);
        let after = &tail[end..];
        let title = match (after.find('>'), after.find("</a>")) {
            (Some(gt), Some(close)) if close > gt => {
                html_to_text(&after[gt + 1..close]).replace('\n', " ")
            }
            _ => String::new(),
        };
        rest = &tail[end..];
        if href.is_empty() || href.starts_with('#') || href.starts_with("javascript:") {
            continue;
        }
        let abs = if href.starts_with("http") {
            href
        } else if let Some(stripped) = href.strip_prefix("//") {
            format!("https://{stripped}")
        } else if href.starts_with('/') {
            format!("{}{}", base.trim_end_matches('/'), href)
        } else {
            continue;
        };
        if !must_contain.is_empty() && !abs.contains(must_contain) {
            continue;
        }
        if title.chars().count() < 3 {
            continue;
        }
        if !out.iter().any(|(_, u)| u == &abs) {
            out.push((title.trim().to_string(), abs));
        }
        if out.len() >= 30 {
            break;
        }
    }
    out
}

async fn fetch_bytes_capped(url: &str, cap: usize, timeout: u64) -> anyhow::Result<Vec<u8>> {
    let parsed = scrape::validate_public_url(url).map_err(|e| anyhow::anyhow!(e))?;
    scrape::ensure_public_dns(&parsed).await?;
    let client = scrape::http_client(timeout)?;
    let mut resp = client
        .get(parsed)
        .header("User-Agent", UA)
        .header("Accept-Language", "id-ID,id;q=0.9,en;q=0.8")
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("gagal menghubungi server: {e}"))?;
    if !resp.status().is_success() {
        anyhow::bail!("server menjawab HTTP {}", resp.status().as_u16());
    }
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if buf.len() + chunk.len() > cap {
            anyhow::bail!("respons melebihi batas {} MB", cap / 1048576);
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

async fn fetch_html(url: &str) -> anyhow::Result<String> {
    let bytes = fetch_bytes_capped(url, 4 * 1024 * 1024, 30).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

async fn fetch_json(url: &str) -> anyhow::Result<Value> {
    let bytes = fetch_bytes_capped(url, 4 * 1024 * 1024, 30).await?;
    serde_json::from_slice(&bytes).map_err(|e| anyhow::anyhow!("respons bukan JSON valid: {e}"))
}

async fn send_image_url(ctx: &Ctx, url: &str, caption: &str) -> anyhow::Result<()> {
    let bytes = scrape::download_bytes(url, MAX_MEDIA).await?;
    setup::send_image(ctx.client(), ctx.chat(), bytes, Some(caption)).await
}

async fn send_video_url(ctx: &Ctx, url: &str, caption: &str) -> anyhow::Result<()> {
    let bytes = scrape::download_bytes(url, MAX_MEDIA).await?;
    setup::send_video(ctx.client(), ctx.chat(), bytes, Some(caption), false).await
}

/// Media dari pesan yang direply, atau pesan itu sendiri (caption perintah).
async fn quoted_media(ctx: &Ctx) -> anyhow::Result<(Vec<u8>, String)> {
    let (msg, mime) = match &ctx.m.quoted {
        Some(q) => (q.message.clone(), setup::media_mimetype(&q.message)),
        None => ((*ctx.m.message).clone(), setup::media_mimetype(&ctx.m.message)),
    };
    if mime.is_empty() {
        anyhow::bail!("Reply/kirim media (gambar/video/audio/stiker) dengan perintah ini.");
    }
    let bytes = setup::download_media(ctx.client(), &msg)
        .await
        .map_err(|e| anyhow::anyhow!("gagal mengunduh media: {e}"))?;
    if bytes.len() > MAX_MEDIA {
        anyhow::bail!("media melebihi 64 MB");
    }
    Ok((bytes, mime))
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    format!("{cut}…")
}

// ---------------------------------------------------------------------------
// yt-dlp + ffmpeg subprocess (pola sama dengan downloader/youtube.rs)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum DlMode {
    Video,
    Audio,
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("asuma-{tag}-{}-{nanos}", std::process::id()))
}

/// Unduh target (URL publik tervalidasi atau pencarian internal
/// ytsearch/scsearch) via yt-dlp. Hasil: (bytes, ekstensi, judul).
async fn ytdlp_dl(target: &str, mode: DlMode) -> anyhow::Result<(Vec<u8>, String, String)> {
    if target.starts_with("http") {
        scrape::validate_public_url(target).map_err(|e| anyhow::anyhow!(e))?;
    }
    let dir = temp_dir("ytdlp");
    let result = ytdlp_dl_inner(target, mode, &dir).await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result
}

async fn ytdlp_dl_inner(
    target: &str,
    mode: DlMode,
    dir: &std::path::Path,
) -> anyhow::Result<(Vec<u8>, String, String)> {
    tokio::fs::create_dir_all(dir).await?;
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "--concurrent-fragments", "8",
        "--buffer-size", "64K",
        "--http-chunk-size", "10M",
        "--socket-timeout", "20",
        "--restrict-filenames",
        "--max-filesize=64M",
        "--write-info-json",
        "-o",
    ])
    .arg(dir.join("media.%(ext)s"));
    match mode {
        DlMode::Audio => {
            // Tanpa -x mp3: send_audio -> Opus, hindari encode dobel.
            cmd.args(["-f", "ba[acodec^=opus]/ba/b"]);
        }
        DlMode::Video => {
            cmd.args([
                "-f",
                "bv*[height<=720][ext=mp4]+ba[ext=m4a]/b[height<=720][ext=mp4]/b[height<=720]/b",
                "--merge-output-format",
                "mp4",
            ]);
        }
    }
    cmd.arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = tokio::time::timeout(Duration::from_secs(240), cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp timeout setelah 240 detik"))?
        .map_err(|e| anyhow::anyhow!("yt-dlp tidak tersedia di server: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("gagal")
            .trim()
            .trim_start_matches("ERROR:")
            .trim();
        anyhow::bail!("gagal mengunduh: {}", truncate_chars(last, 300));
    }
    let mut title = String::new();
    let mut media: Option<std::path::PathBuf> = None;
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if name.ends_with(".info.json") {
            if let Ok(raw) = tokio::fs::read_to_string(&path).await {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    title = v["title"].as_str().unwrap_or_default().to_string();
                }
            }
        } else if path.is_file() {
            media = Some(path);
        }
    }
    let path = media.ok_or_else(|| {
        anyhow::anyhow!("yt-dlp tidak menghasilkan file (mungkin melebihi batas 64 MB)")
    })?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "bin".into());
    let bytes = tokio::fs::read(&path).await?;
    if bytes.len() > MAX_MEDIA {
        anyhow::bail!("file hasil unduhan melebihi 64 MB");
    }
    Ok((bytes, ext, title))
}

async fn send_ytdlp(ctx: &Ctx, target: &str, mode: DlMode, label: &str) -> anyhow::Result<()> {
    let (bytes, _ext, title) = ytdlp_dl(target, mode).await?;
    let caption = if title.is_empty() {
        label.to_string()
    } else {
        format!("{label}\n\n> {}", truncate_chars(&title, 200))
    };
    match mode {
        DlMode::Video => {
            setup::send_video(ctx.client(), ctx.chat(), bytes, Some(&caption), false).await
        }
        DlMode::Audio => {
            ctx.reply(caption).await?;
            setup::send_audio(ctx.client(), ctx.chat(), bytes, false).await
        }
    }
}

/// Daftar hasil pencarian yt-dlp (--flat-playlist -J).
/// prefix: "ytsearch" / "scsearch". Hasil: (judul, url, durasi detik).
async fn ytdlp_list(
    prefix: &str,
    query: &str,
    n: usize,
) -> anyhow::Result<Vec<(String, String, Option<f64>)>> {
    let target = format!("{prefix}{n}:{}", truncate_chars(query, 120));
    let mut cmd = Command::new("yt-dlp");
    cmd.args(["--flat-playlist", "--dump-single-json", "--no-warnings"])
        .arg(&target)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = tokio::time::timeout(Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp timeout"))?
        .map_err(|e| anyhow::anyhow!("yt-dlp tidak tersedia di server: {e}"))?;
    if !output.status.success() {
        anyhow::bail!("pencarian gagal, coba kata kunci lain");
    }
    let v: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| anyhow::anyhow!("hasil pencarian tidak bisa dibaca"))?;
    let mut out = Vec::new();
    if let Some(entries) = v["entries"].as_array() {
        for e in entries {
            let title = e["title"].as_str().unwrap_or("(tanpa judul)").to_string();
            let url = e["url"]
                .as_str()
                .map(|u| u.to_string())
                .or_else(|| {
                    e["id"]
                        .as_str()
                        .map(|id| format!("https://www.youtube.com/watch?v={id}"))
                })
                .unwrap_or_default();
            out.push((title, url, e["duration"].as_f64()));
        }
    }
    Ok(out)
}

/// Subtitle (manual/otomatis id/en) video via yt-dlp -> teks polos.
async fn ytdlp_subs(url: &str) -> anyhow::Result<String> {
    scrape::validate_public_url(url).map_err(|e| anyhow::anyhow!(e))?;
    let dir = temp_dir("subs");
    let result = async {
        tokio::fs::create_dir_all(&dir).await?;
        let mut cmd = Command::new("yt-dlp");
        cmd.args([
            "--no-playlist",
            "--no-warnings",
            "--skip-download",
            "--write-subs",
            "--write-auto-subs",
            "--sub-langs",
            "id,en",
            "--sub-format",
            "vtt",
            "-o",
        ])
        .arg(dir.join("sub"))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        let output = tokio::time::timeout(Duration::from_secs(120), cmd.output())
            .await
            .map_err(|_| anyhow::anyhow!("yt-dlp timeout"))?
            .map_err(|e| anyhow::anyhow!("yt-dlp tidak tersedia di server: {e}"))?;
        if !output.status.success() {
            anyhow::bail!("gagal mengambil subtitle video ini");
        }
        let mut best: Option<(bool, std::path::PathBuf)> = None;
        let mut entries = tokio::fs::read_dir(&dir).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            if name.ends_with(".vtt") {
                let is_id = name.contains(".id.");
                if best.as_ref().map(|(b, _)| is_id && !b).unwrap_or(true) {
                    best = Some((is_id, path));
                }
            }
        }
        let (_, path) = best.ok_or_else(|| {
            anyhow::anyhow!("video ini tidak punya subtitle (manual/otomatis id/en)")
        })?;
        let raw = tokio::fs::read_to_string(&path).await?;
        Ok::<String, anyhow::Error>(parse_vtt(&raw))
    }
    .await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result
}

/// VTT/SRT -> teks: buang timestamp/tag, dedupe baris berurutan.
pub fn parse_vtt(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty()
            || l == "WEBVTT"
            || l.contains("-->")
            || l.starts_with("Kind:")
            || l.starts_with("Language:")
            || l.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let text = html_to_text(l).replace('\n', " ");
        let text = text.trim().to_string();
        if !text.is_empty() && lines.last() != Some(&text) {
            lines.push(text);
        }
    }
    lines.join(" ")
}

/// ffmpeg pipe stdin -> stdout dengan timeout.
async fn ffmpeg_pipe(input: &[u8], args: &[&str]) -> anyhow::Result<Vec<u8>> {
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i", "pipe:0"])
        .args(args)
        .arg("pipe:1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("ffmpeg tidak tersedia: {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin");
    let owned = input.to_vec();
    let writer = tokio::spawn(async move {
        let _ = stdin.write_all(&owned).await;
        let _ = stdin.shutdown().await;
    });
    let output = tokio::time::timeout(Duration::from_secs(180), child.wait_with_output())
        .await
        .map_err(|_| anyhow::anyhow!("ffmpeg timeout setelah 180 detik"))??;
    let _ = writer.await;
    if !output.status.success() || output.stdout.is_empty() {
        let err = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "ffmpeg gagal: {}",
            truncate_chars(err.trim().lines().last().unwrap_or(""), 200)
        );
    }
    if output.stdout.len() > MAX_MEDIA {
        anyhow::bail!("hasil konversi melebihi 64 MB");
    }
    Ok(output.stdout)
}

// ---------------------------------------------------------------------------
// Render teks lokal (pola brat.rs: ab_glyph + image, supersample 2x)
// ---------------------------------------------------------------------------

const FONT_BOLD: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
];
const FONT_REG: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
];
const FONT_MONO: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
];

fn load_font(bold: bool, mono: bool) -> anyhow::Result<FontVec> {
    let paths: &[&str] = if mono {
        FONT_MONO
    } else if bold {
        FONT_BOLD
    } else {
        FONT_REG
    };
    for path in paths.iter().chain(FONT_REG).chain(FONT_BOLD) {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = FontVec::try_from_vec(bytes) {
                return Ok(font);
            }
        }
    }
    anyhow::bail!("font sistem tidak ditemukan (install fonts-dejavu-core)")
}

fn text_width(font: &FontVec, scale: PxScale, text: &str) -> f32 {
    let scaled = font.as_scaled(scale);
    text.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum()
}

fn wrap_lines(font: &FontVec, scale: PxScale, text: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        if paragraph.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            // Kata lebih lebar dari kanvas dipecah per karakter.
            let mut chunks = vec![word.to_string()];
            if text_width(font, scale, word) > max_width {
                chunks.clear();
                let mut chunk = String::new();
                for c in word.chars() {
                    if text_width(font, scale, &format!("{chunk}{c}")) > max_width
                        && !chunk.is_empty()
                    {
                        chunks.push(chunk);
                        chunk = String::new();
                    }
                    chunk.push(c);
                }
                if !chunk.is_empty() {
                    chunks.push(chunk);
                }
            }
            for chunk in chunks {
                let candidate = if line.is_empty() {
                    chunk.clone()
                } else {
                    format!("{line} {chunk}")
                };
                if text_width(font, scale, &candidate) <= max_width || line.is_empty() {
                    line = candidate;
                } else {
                    lines.push(line);
                    line = chunk;
                }
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn draw_line(
    img: &mut image::RgbaImage,
    font: &FontVec,
    scale: PxScale,
    text: &str,
    x0: f32,
    y_baseline: f32,
    fg: [u8; 3],
) {
    let scaled = font.as_scaled(scale);
    let mut caret = x0;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for c in text.chars() {
        let gid = font.glyph_id(c);
        if let Some(p) = prev {
            caret += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(caret, y_baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                    let pixel = img.get_pixel_mut(px as u32, py as u32);
                    for i in 0..3 {
                        pixel[i] = (fg[i] as f32 * coverage
                            + pixel[i] as f32 * (1.0 - coverage))
                            as u8;
                    }
                    pixel[3] = 255;
                }
            });
        }
        caret += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

struct CardStyle {
    bg: [u8; 3],
    fg: [u8; 3],
    width: u32,
    height: u32,
    center: bool,
    bold: bool,
    mono: bool,
    max_font: f32,
}

/// Kartu teks PNG: ukuran font terbesar yang muat.
fn render_card(text: &str, style: &CardStyle) -> anyhow::Result<Vec<u8>> {
    let font = load_font(style.bold, style.mono)?;
    let ss = 2.0f32;
    let margin = 42.0 * ss;
    let avail_w = style.width as f32 * ss - margin * 2.0;
    let avail_h = style.height as f32 * ss - margin * 2.0;
    let leading = 1.15f32;
    let mut chosen: Option<(f32, Vec<String>)> = None;
    let mut size = style.max_font;
    while size >= 14.0 {
        let scale = PxScale::from(size * ss);
        let lines = if style.mono {
            // Kode: pertahankan baris apa adanya, potong yang kepanjangan.
            text.lines()
                .map(|l| {
                    let mut l = l.to_string();
                    while text_width(&font, scale, &l) > avail_w && l.chars().count() > 1 {
                        l.pop();
                    }
                    l
                })
                .collect()
        } else {
            wrap_lines(&font, scale, text, avail_w)
        };
        if lines.len() as f32 * size * ss * leading <= avail_h {
            chosen = Some((size, lines));
            break;
        }
        size -= 2.0;
    }
    let (size, mut lines) = chosen.unwrap_or_else(|| {
        let scale = PxScale::from(14.0 * ss);
        (14.0, wrap_lines(&font, scale, text, avail_w))
    });
    let max_lines = (avail_h / (size * ss * leading)).floor().max(1.0) as usize;
    lines.truncate(max_lines);

    let mut img = image::RgbaImage::from_pixel(
        (style.width as f32 * ss) as u32,
        (style.height as f32 * ss) as u32,
        image::Rgba([style.bg[0], style.bg[1], style.bg[2], 255]),
    );
    let scale = PxScale::from(size * ss);
    let ascent = font.as_scaled(scale).ascent();
    let block_h = lines.len() as f32 * size * ss * leading;
    let mut y = if style.center {
        (style.height as f32 * ss - block_h) / 2.0
    } else {
        margin
    };
    for line in &lines {
        let x = if style.center {
            (style.width as f32 * ss - text_width(&font, scale, line)) / 2.0
        } else {
            margin
        };
        draw_line(&mut img, &font, scale, line, x, y + ascent, style.fg);
        y += size * ss * leading;
    }
    let img = image::imageops::resize(
        &img,
        style.width,
        style.height,
        image::imageops::FilterType::Lanczos3,
    );
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Frame PNG -> WebP animasi (stiker) via ffmpeg image2pipe tidak
/// mendukung banyak frame dari satu pipe; tulis ke folder temp.
async fn frames_to_webp(frames: &[Vec<u8>], fps: u32) -> anyhow::Result<Vec<u8>> {
    let dir = temp_dir("frames");
    let result = async {
        tokio::fs::create_dir_all(&dir).await?;
        for (i, frame) in frames.iter().enumerate() {
            tokio::fs::write(dir.join(format!("f{i:03}.png")), frame).await?;
        }
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-hide_banner", "-loglevel", "error", "-framerate"])
            .arg(fps.to_string())
            .arg("-i")
            .arg(dir.join("f%03d.png"))
            .args([
                "-vf", "scale=512:512", "-c:v", "libwebp", "-loop", "0",
                "-lossless", "0", "-q:v", "80", "-f", "webp", "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output = tokio::time::timeout(Duration::from_secs(60), cmd.output())
            .await
            .map_err(|_| anyhow::anyhow!("ffmpeg timeout"))?
            .map_err(|e| anyhow::anyhow!("ffmpeg tidak tersedia: {e}"))?;
        if !output.status.success() || output.stdout.is_empty() {
            anyhow::bail!("gagal membuat stiker animasi");
        }
        Ok::<Vec<u8>, anyhow::Error>(output.stdout)
    }
    .await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result
}

// ---------------------------------------------------------------------------
// Downloader
// ---------------------------------------------------------------------------

async fn dl_ytdlp(ctx: &Ctx, label: &str, host_hint: Option<&str>) -> anyhow::Result<()> {
    let url = need_url(ctx, &format!("{} https://…", ctx.command))?;
    if let Some(hint) = host_hint {
        if !url.to_lowercase().contains(hint) {
            anyhow::bail!("Link ini bukan link {label}. Contoh: `{0}{1} https://…`", ctx.used_prefix, ctx.command);
        }
    }
    ctx.reply("⏳ Mengunduh, tunggu sebentar...").await?;
    send_ytdlp(ctx, &url, DlMode::Video, label).await
}

async fn dl_tiktok(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "tiktokdl https://vt.tiktok.com/…")?;
    ctx.reply("⏳ Mengunduh TikTok...").await?;
    // Utama tikwm (tanpa watermark, helper scrape.rs); cadangan yt-dlp.
    match scrape::fetch_tiktok(&url).await {
        Ok(data) => {
            if let Some(images) = (!data.images.is_empty()).then_some(&data.images) {
                for img in images.iter().take(10) {
                    let _ = send_image_url(ctx, img, "🎵 *TikTok*").await;
                }
                return Ok(());
            }
            if let Some(play) = data.play_hd.or(data.play) {
                let caption = format!(
                    "🎵 *TikTok*\n\n> {}",
                    truncate_chars(data.title.as_deref().unwrap_or(""), 200)
                );
                if send_video_url(ctx, &play, &caption).await.is_ok() {
                    return Ok(());
                }
            }
            send_ytdlp(ctx, &url, DlMode::Video, "🎵 *TikTok*").await
        }
        Err(_) => send_ytdlp(ctx, &url, DlMode::Video, "🎵 *TikTok*").await,
    }
}

async fn dl_videy(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "videy https://videy.co/v/?id=…")?;
    ctx.reply("⏳ Mengunduh videy...").await?;
    if let Ok(html) = fetch_html(&url).await {
        if let Some(mp4) = find_urls(&html).into_iter().find(|u| u.contains(".mp4")) {
            if send_video_url(ctx, &mp4, "🎬 *Videy*").await.is_ok() {
                return Ok(());
            }
        }
    }
    send_ytdlp(ctx, &url, DlMode::Video, "🎬 *Videy*").await
}

async fn dl_alight(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "alightmotion https://alight.link/…")?;
    ctx.reply("⏳ Mengambil preset Alight Motion...").await?;
    let html = fetch_html(&url).await?;
    let title = og_meta(&html, "title").unwrap_or_else(|| "Preset Alight Motion".into());
    // File preset (.xml/.zip) yang ter-embed di halaman, bila ada.
    let file = find_urls(&html).into_iter().find(|u| {
        let l = u.to_lowercase();
        (l.contains(".xml") || l.contains(".zip")) && !l.contains("alight.link")
    });
    match file {
        Some(f) => {
            let bytes = scrape::download_bytes(&f, MAX_MEDIA).await?;
            let name = f.rsplit('/').next().unwrap_or("preset.xml").split('?').next().unwrap_or("preset.xml");
            setup::send_document(
                ctx.client(),
                ctx.chat(),
                bytes,
                name,
                "application/octet-stream",
                Some(&format!("🎞️ *Alight Motion*\n\n> {title}")),
            )
            .await
        }
        None => {
            ctx.reply(format!(
                "🎞️ *Alight Motion*\n\n> {title}\n\nPreset ini hanya bisa dibuka langsung di aplikasi Alight Motion:\n{url}"
            ))
            .await
        }
    }
}

async fn dl_mediafire(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "mediafiredl https://www.mediafire.com/file/…")?;
    if !url.to_lowercase().contains("mediafire.") {
        anyhow::bail!("Link ini bukan link MediaFire.");
    }
    ctx.reply("⏳ Mengambil file MediaFire...").await?;
    let html = fetch_html(&url).await?;
    let direct = between(&html, "id=\"downloadButton\"", "href=\"")
        .and_then(|rest| rest.split('"').next().map(|s| decode_entities(s)))
        .filter(|u| u.starts_with("http"))
        .or_else(|| {
            find_urls(&html)
                .into_iter()
                .find(|u| u.contains("download") && u.contains("mediafire.com"))
        })
        .ok_or_else(|| anyhow::anyhow!("link unduhan MediaFire tidak ditemukan (file mungkin dihapus/dipassword)"))?;
    let bytes = scrape::download_bytes(&direct, MAX_MEDIA).await?;
    let name = direct
        .rsplit('/')
        .next()
        .unwrap_or("file")
        .split('?')
        .next()
        .unwrap_or("file")
        .to_string();
    setup::send_document(
        ctx.client(),
        ctx.chat(),
        bytes,
        &url_decode(&name),
        "application/octet-stream",
        Some("📁 *MediaFire*"),
    )
    .await
}

/// ID file Pixeldrain dari URL /u/<id> atau /file/<id>.
pub fn pixeldrain_id(url: &str) -> Option<String> {
    for marker in ["/u/", "/file/"] {
        if let Some(pos) = url.find(marker) {
            let id: String = url[pos + marker.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if id.len() >= 4 {
                return Some(id);
            }
        }
    }
    None
}

async fn dl_pixeldrain(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "pixeldraindl https://pixeldrain.com/u/xxxx")?;
    let id = pixeldrain_id(&url).ok_or_else(|| anyhow::anyhow!("link Pixeldrain tidak valid"))?;
    ctx.reply("⏳ Mengunduh dari Pixeldrain...").await?;
    let info = fetch_json(&format!("https://pixeldrain.com/api/file/{id}/info")).await?;
    let name = info["name"].as_str().unwrap_or("file").to_string();
    let size = info["size"].as_u64().unwrap_or(0);
    if size as usize > MAX_MEDIA {
        anyhow::bail!("file {:.1} MB melebihi batas 64 MB", size as f64 / 1048576.0);
    }
    let bytes =
        scrape::download_bytes(&format!("https://pixeldrain.com/api/file/{id}?download"), MAX_MEDIA)
            .await?;
    setup::send_document(
        ctx.client(),
        ctx.chat(),
        bytes,
        &name,
        "application/octet-stream",
        Some("💧 *Pixeldrain*"),
    )
    .await
}

async fn dl_sfile(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "sfiledl https://sfile.mobi/…")?;
    if !url.to_lowercase().contains("sfile.") {
        anyhow::bail!("Link ini bukan link Sfile.");
    }
    ctx.reply("⏳ Mengambil file Sfile...").await?;
    let html = fetch_html(&url).await?;
    // Halaman sfile: tombol download mengarah ke /download/... atau
    // file langsung; sebagian butuh key/captcha yang tidak bisa dilewati.
    let direct = find_urls(&html).into_iter().find(|u| {
        let l = u.to_lowercase();
        l.contains("sfile.") && (l.contains("/download") || l.ends_with(".zip") || l.ends_with(".apk"))
    });
    match direct {
        Some(d) => {
            let bytes = scrape::download_bytes(&d, MAX_MEDIA).await?;
            let name = d.rsplit('/').next().unwrap_or("file").split('?').next().unwrap_or("file");
            setup::send_document(
                ctx.client(),
                ctx.chat(),
                bytes,
                &url_decode(name),
                "application/octet-stream",
                Some("📁 *Sfile*"),
            )
            .await
        }
        None => anyhow::bail!(
            "link unduhan Sfile tidak ditemukan di halaman (mungkin butuh captcha/key). Buka manual: {url}"
        ),
    }
}

/// owner/repo[/branch] dari URL GitHub atau teks "owner/repo".
pub fn parse_github_repo(text: &str) -> Option<(String, String, Option<String>)> {
    let t = text.trim().trim_end_matches('/');
    let path = t
        .strip_prefix("https://github.com/")
        .or_else(|| t.strip_prefix("http://github.com/"))
        .or_else(|| t.strip_prefix("github.com/"))
        .unwrap_or(t);
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    let owner = parts[0];
    let repo = parts[1].trim_end_matches(".git");
    if !valid(owner) || !valid(repo) {
        return None;
    }
    let branch = if parts.len() >= 4 && parts[2] == "tree" {
        Some(parts[3..].join("/"))
    } else {
        None
    };
    Some((owner.to_string(), repo.to_string(), branch))
}

async fn dl_github(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "githubdl https://github.com/owner/repo")?;
    let (owner, repo, branch) =
        parse_github_repo(text).ok_or_else(|| anyhow::anyhow!("format repo tidak valid"))?;
    ctx.reply("⏳ Mengunduh repo GitHub...").await?;
    let branch = match branch {
        Some(b) => b,
        None => {
            // API publik GitHub tanpa key (rate limit IP).
            let info = fetch_json(&format!("https://api.github.com/repos/{owner}/{repo}")).await?;
            info["default_branch"].as_str().unwrap_or("main").to_string()
        }
    };
    let zip_url = format!(
        "https://codeload.github.com/{owner}/{repo}/zip/refs/heads/{}",
        url_encode(&branch)
    );
    let bytes = scrape::download_bytes(&zip_url, MAX_MEDIA).await?;
    setup::send_document(
        ctx.client(),
        ctx.chat(),
        bytes,
        &format!("{repo}-{branch}.zip"),
        "application/zip",
        Some(&format!("🐙 *GitHub*\n\n> {owner}/{repo} ({branch})")),
    )
    .await
}

async fn dl_pinterest(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "pindl https://pin.it/…")?;
    ctx.reply("⏳ Mengunduh Pinterest...").await?;
    let html = fetch_html(&url).await?;
    if let Some(video) = og_meta(&html, "video").or_else(|| og_meta(&html, "video:secure_url")) {
        return send_video_url(ctx, &video, "📌 *Pinterest*").await;
    }
    if let Some(mp4) = find_urls(&html).into_iter().find(|u| u.contains(".mp4")) {
        return send_video_url(ctx, &mp4, "📌 *Pinterest*").await;
    }
    // Gambar originals dari pinimg bila ada, selain itu og:image.
    let image = find_urls(&html)
        .into_iter()
        .find(|u| u.contains("i.pinimg.com/originals/"))
        .or_else(|| og_meta(&html, "image"))
        .ok_or_else(|| anyhow::anyhow!("media Pinterest tidak ditemukan di halaman pin"))?;
    send_image_url(ctx, &image, "📌 *Pinterest*").await
}

/// Judul+artis track Spotify dari oEmbed publik (tanpa key).
async fn spotify_oembed_title(url: &str) -> anyhow::Result<String> {
    let v = fetch_json(&format!(
        "https://open.spotify.com/oembed?url={}",
        url_encode(url)
    ))
    .await?;
    let title = v["title"].as_str().unwrap_or_default();
    if title.is_empty() {
        anyhow::bail!("track Spotify tidak ditemukan");
    }
    Ok(title.to_string())
}

async fn dl_spotify(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "spotifydl https://open.spotify.com/track/…")?;
    if !url.to_lowercase().contains("spotify.com/track") {
        anyhow::bail!("Kirim link track Spotify (open.spotify.com/track/…).");
    }
    ctx.reply("⏳ Mengambil lagu...").await?;
    // Audio Spotify ber-DRM; yang diunduh hasil pencarian YouTube
    // untuk judul track yang sama (metadata via oEmbed publik).
    let title = spotify_oembed_title(&url).await?;
    send_ytdlp(ctx, &format!("ytsearch1:{title}"), DlMode::Audio, "🎧 *Spotify*").await
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

fn fmt_duration(secs: Option<f64>) -> String {
    match secs {
        Some(s) if s > 0.0 => {
            let s = s as u64;
            if s >= 3600 {
                format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
            } else {
                format!("{}:{:02}", s / 60, s % 60)
            }
        }
        _ => "-".into(),
    }
}

async fn search_yts(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "yts judul video")?.to_string();
    let results = ytdlp_list("ytsearch", &q, 10).await?;
    if results.is_empty() {
        anyhow::bail!("tidak ada hasil untuk *{q}*");
    }
    let mut out = format!("🔎 *YOUTUBE SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url, dur)) in results.iter().enumerate() {
        out.push_str(&format!(
            "\n{}. *{}* ({})\n{}",
            i + 1,
            truncate_chars(title, 80),
            fmt_duration(*dur),
            url
        ));
    }
    ctx.reply(out).await
}

async fn play_search(ctx: &Ctx, mode: DlMode, emoji: &str) -> anyhow::Result<()> {
    let q = need_text(ctx, &format!("{} judul", ctx.command))?.to_string();
    ctx.reply("⏳ Mencari & mengunduh...").await?;
    let target = if q.starts_with("http") {
        scrape::validate_public_url(&q).map_err(|e| anyhow::anyhow!(e))?.to_string()
    } else {
        format!("ytsearch1:{q}")
    };
    send_ytdlp(ctx, &target, mode, &format!("{emoji} *{}*", q)).await
}

/// Pencarian TikTok via tikwm (endpoint web keyless yang sama dengan
/// downloader tiktok di scrape.rs). Hasil mentah data.videos.
async fn tikwm_search(query: &str) -> anyhow::Result<Vec<Value>> {
    let client = scrape::http_client(30)?;
    let resp = client
        .post("https://www.tikwm.com/api/feed/search")
        .header("User-Agent", UA)
        .form(&[
            ("keywords", query),
            ("count", "12"),
            ("cursor", "0"),
            ("web", "1"),
            ("hd", "1"),
        ])
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("tikwm tidak terjangkau: {e}"))?;
    let v: Value = resp
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("respons tikwm tidak valid"))?;
    if v["code"].as_i64() != Some(0) {
        anyhow::bail!("pencarian TikTok gagal: {}", v["msg"].as_str().unwrap_or("error"));
    }
    Ok(v["data"]["videos"].as_array().cloned().unwrap_or_default())
}

async fn search_tiktok(ctx: &Ctx, foto: bool) -> anyhow::Result<()> {
    let q = need_text(ctx, &format!("{} kata kunci", ctx.command))?.to_string();
    ctx.reply("⏳ Mencari di TikTok...").await?;
    let videos = tikwm_search(&q).await?;
    if videos.is_empty() {
        anyhow::bail!("tidak ditemukan hasil TikTok untuk *{q}*");
    }
    if foto {
        // Album foto: kumpulkan images dari hasil slideshow.
        let mut sent = 0;
        for v in &videos {
            if let Some(images) = v["images"].as_array() {
                for img in images.iter().filter_map(|i| i.as_str()).take(5 - sent) {
                    if send_image_url(ctx, img, &format!("📸 *TikTok Foto*\n\n> {q}")).await.is_ok() {
                        sent += 1;
                    }
                }
            }
            if sent >= 5 {
                break;
            }
        }
        if sent > 0 {
            return Ok(());
        }
        // Tidak ada slideshow: kirim cover hasil teratas.
        let cover = videos[0]["cover"].as_str().unwrap_or_default();
        if !cover.is_empty() {
            return send_image_url(ctx, cover, &format!("📸 *TikTok*\n\n> {q}")).await;
        }
        anyhow::bail!("tidak ada foto untuk *{q}*");
    }
    let first = &videos[0];
    let play = first["hdplay"].as_str().or_else(|| first["play"].as_str()).unwrap_or_default();
    let mut caption = format!(
        "🎵 *TIKTOK SEARCH*\n\n> {}\n> @{}",
        truncate_chars(first["title"].as_str().unwrap_or(""), 150),
        first["author"]["unique_id"].as_str().unwrap_or("-")
    );
    for v in videos.iter().skip(1).take(4) {
        caption.push_str(&format!(
            "\n\n• {} (@{})",
            truncate_chars(v["title"].as_str().unwrap_or(""), 60),
            v["author"]["unique_id"].as_str().unwrap_or("-")
        ));
    }
    if play.is_empty() {
        anyhow::bail!("video hasil pencarian tidak punya link putar");
    }
    send_video_url(ctx, play, &caption).await
}

async fn search_spotify(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "spotify judul lagu")?.to_string();
    // iTunes Search API publik tanpa key untuk metadata lagu.
    let v = fetch_json(&format!(
        "https://itunes.apple.com/search?term={}&media=music&entity=song&limit=8&country=ID",
        url_encode(&q)
    ))
    .await?;
    let results = v["results"].as_array().cloned().unwrap_or_default();
    if results.is_empty() {
        anyhow::bail!("lagu tidak ditemukan untuk *{q}*");
    }
    let mut out = format!("🎧 *SPOTIFY SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, r) in results.iter().enumerate() {
        out.push_str(&format!(
            "\n{}. *{}* — {}\n> Album: {} ({})",
            i + 1,
            r["trackName"].as_str().unwrap_or("-"),
            r["artistName"].as_str().unwrap_or("-"),
            r["collectionName"].as_str().unwrap_or("-"),
            fmt_duration(r["trackTimeMillis"].as_f64().map(|ms| ms / 1000.0))
        ));
    }
    out.push_str(&format!("\n\n▶️ Putar: `{}splay {q}`", ctx.used_prefix));
    // Cover hasil pertama bila ada.
    if let Some(art) = results[0]["artworkUrl100"].as_str() {
        let big = art.replace("100x100", "600x600");
        if send_image_url(ctx, &big, &out).await.is_ok() {
            return Ok(());
        }
    }
    ctx.reply(out).await
}

async fn play_spotify(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "splay judul lagu / link spotify")?.to_string();
    ctx.reply("⏳ Mencari & mengunduh lagu...").await?;
    let query = if q.contains("spotify.com/track") {
        spotify_oembed_title(&q).await?
    } else {
        q.clone()
    };
    send_ytdlp(ctx, &format!("ytsearch1:{query}"), DlMode::Audio, "🎧 *Spotify Play*").await
}

async fn search_soundcloud(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "soundcloud judul")?.to_string();
    let results = ytdlp_list("scsearch", &q, 10).await?;
    if results.is_empty() {
        anyhow::bail!("tidak ada hasil SoundCloud untuk *{q}*");
    }
    let mut out = format!("☁️ *SOUNDCLOUD SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url, dur)) in results.iter().enumerate() {
        out.push_str(&format!(
            "\n{}. *{}* ({})\n{}",
            i + 1,
            truncate_chars(title, 80),
            fmt_duration(*dur),
            url
        ));
    }
    out.push_str(&format!("\n\n▶️ Putar: `{}playsoundcloud {q}`", ctx.used_prefix));
    ctx.reply(out).await
}

async fn play_soundcloud(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "playsoundcloud judul")?.to_string();
    ctx.reply("⏳ Mengunduh dari SoundCloud...").await?;
    let target = if q.starts_with("http") {
        scrape::validate_public_url(&q).map_err(|e| anyhow::anyhow!(e))?.to_string()
    } else {
        format!("scsearch1:{q}")
    };
    send_ytdlp(ctx, &target, DlMode::Audio, "☁️ *SoundCloud*").await
}

/// Hasil pencarian web DuckDuckGo HTML (scrape, tanpa key).
/// Hasil: (judul, url, cuplikan).
pub fn parse_ddg(html: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("result__a") {
        let tail = &rest[pos..];
        let Some(href_start) = tail.find("href=\"").map(|p| p + 6) else { break };
        let Some(href_end) = tail[href_start..].find('"').map(|p| p + href_start) else { break };
        let href = decode_entities(&tail[href_start..href_end]);
        let url = if let Some(uddg) = href.split("uddg=").nth(1) {
            url_decode(uddg.split('&').next().unwrap_or(uddg))
        } else {
            href
        };
        let title = match (tail[href_end..].find('>'), tail[href_end..].find("</a>")) {
            (Some(gt), Some(close)) if close > gt => {
                html_to_text(&tail[href_end + gt + 1..href_end + close]).replace('\n', " ")
            }
            _ => String::new(),
        };
        let snippet = between(tail, "result__snippet", "</a>")
            .and_then(|s| s.split_once('>').map(|(_, b)| html_to_text(b).replace('\n', " ")))
            .unwrap_or_default();
        rest = &tail[href_end..];
        if url.starts_with("http") && title.chars().count() >= 3 {
            out.push((title.trim().to_string(), url, snippet.trim().to_string()));
        }
        if out.len() >= 10 {
            break;
        }
    }
    out
}

async fn ddg_search(query: &str) -> anyhow::Result<Vec<(String, String, String)>> {
    let html = fetch_html(&format!(
        "https://html.duckduckgo.com/html/?q={}",
        url_encode(query)
    ))
    .await?;
    let results = parse_ddg(&html);
    if results.is_empty() {
        anyhow::bail!("mesin pencari tidak mengembalikan hasil (mungkin diblokir sementara)");
    }
    Ok(results)
}

async fn search_google(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "google kata kunci")?.to_string();
    // Google memblokir scrape; hasil dari DuckDuckGo HTML.
    let results = ddg_search(&q).await?;
    let mut out = format!("🔎 *SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url, snippet)) in results.iter().take(8).enumerate() {
        out.push_str(&format!(
            "\n{}. *{}*\n{}\n{}",
            i + 1,
            truncate_chars(title, 90),
            truncate_chars(snippet, 160),
            url
        ));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_site(ctx: &Ctx, site: &str, label: &str) -> anyhow::Result<()> {
    let q = need_text(ctx, &format!("{} kata kunci", ctx.command))?.to_string();
    let query = if site.contains('.') {
        format!("site:{site} {q}")
    } else {
        format!("{site} {q}")
    };
    let results = ddg_search(&query).await?;
    let mut out = format!("{label}\n\n> Pencarian: *{q}*\n");
    for (i, (title, url, _)) in results.iter().take(8).enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 90), url));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_bing_image(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "bingimage kata kunci")?.to_string();
    ctx.reply("⏳ Mencari gambar...").await?;
    let html = fetch_html(&format!(
        "https://www.bing.com/images/search?q={}&form=HDRSC2",
        url_encode(&q)
    ))
    .await?;
    // URL gambar asli ada di atribut murl (ter-escape &quot;).
    let mut images: Vec<String> = Vec::new();
    let mut rest = html.as_str();
    while let Some(pos) = rest.find("murl&quot;:&quot;") {
        let tail = &rest[pos + 17..];
        let Some(end) = tail.find("&quot;") else { break };
        let url = decode_entities(&tail[..end]);
        if url.starts_with("http") && !images.contains(&url) {
            images.push(url);
        }
        rest = &tail[end..];
        if images.len() >= 10 {
            break;
        }
    }
    if images.is_empty() {
        anyhow::bail!("Bing tidak mengembalikan gambar untuk *{q}* (mungkin diblokir)");
    }
    let pick = &images[rand_idx(images.len())];
    send_image_url(ctx, pick, &format!("🖼️ *BING IMAGE*\n\n> {q}")).await
}

/// Spesifikasi GSMArena hasil pertama: (nama, [(label, nilai)], url).
async fn gsmarena_spec(query: &str) -> anyhow::Result<(String, Vec<(String, String)>, String)> {
    let html = fetch_html(&format!(
        "https://www.gsmarena.com/results.php3?sQuickSearch=yes&sName={}",
        url_encode(query)
    ))
    .await?;
    let links = parse_links(&html, "https://www.gsmarena.com", "gsmarena.com/")
        .into_iter()
        .filter(|(_, u)| u.ends_with(".php") && !u.contains("results.php"))
        .collect::<Vec<_>>();
    let (name, url) = links
        .first()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("HP tidak ditemukan di GSMArena untuk *{query}*"))?;
    let detail = fetch_html(&url).await?;
    Ok((name, parse_gsmarena_specs(&detail), url))
}

/// Baris tabel spesifikasi GSMArena: <td class="ttl">..</td><td class="nfo">..</td>
pub fn parse_gsmarena_specs(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("class=\"ttl\"") {
        let tail = &rest[pos..];
        let Some(label) = between(tail, ">", "</td>").map(|s| html_to_text(s).replace('\n', " "))
        else {
            break;
        };
        let after = &tail[tail.find("</td>").map(|p| p + 5).unwrap_or(tail.len())..];
        let value = between(after, "class=\"nfo\">", "</td>")
            .map(|s| html_to_text(s).replace('\n', " "))
            .unwrap_or_default();
        rest = after;
        let (label, value) = (label.trim().to_string(), value.trim().to_string());
        if !label.is_empty() && !value.is_empty() && label != value {
            out.push((label, value));
        }
        if out.len() >= 40 {
            break;
        }
    }
    out
}

async fn search_gsmarena(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "gsmarena nama hp")?.to_string();
    let (name, specs, url) = gsmarena_spec(&q).await?;
    let mut out = format!("📱 *{name}*\n");
    for (label, value) in specs.iter().take(25) {
        out.push_str(&format!("\n> *{label}:* {}", truncate_chars(value, 120)));
    }
    out.push_str(&format!("\n\n🔗 {url}"));
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_spekhp(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "spekhp nama hp")?.to_string();
    // Carisinyal (sumber JS asli); gagal -> GSMArena.
    let html = fetch_html(&format!("https://carisinyal.com/?s={}", url_encode(&q))).await;
    if let Ok(html) = html {
        let links = parse_links(&html, "https://carisinyal.com", "carisinyal.com/")
            .into_iter()
            .filter(|(_, u)| !u.contains("?s=") && !u.ends_with("carisinyal.com/"))
            .collect::<Vec<_>>();
        if let Some((title, url)) = links.first() {
            let detail = fetch_html(url).await.unwrap_or_default();
            let text = html_to_text(&detail);
            let spec_lines: Vec<&str> = text
                .lines()
                .filter(|l| {
                    l.contains(':')
                        && l.chars().count() < 160
                        && [
                            "Layar", "Chipset", "RAM", "Memori", "Kamera", "Baterai", "OS",
                            "Berat", "Dimensi", "Jaringan", "SIM", "Charging",
                        ]
                        .iter()
                        .any(|k| l.starts_with(k))
                })
                .take(20)
                .collect();
            if !spec_lines.is_empty() {
                return ctx
                    .reply(format!(
                        "📱 *{}*\n\n{}\n\n🔗 {url}",
                        truncate_chars(title, 80),
                        spec_lines
                            .iter()
                            .map(|l| format!("> {l}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ))
                    .await;
            }
        }
    }
    search_gsmarena(ctx).await
}

async fn compare_hp(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "bandingkan-hp hp1 vs hp2")?.to_string();
    let vs_split = q.split_once(" vs ").or_else(|| q.split_once(" VS "));
    let (a, b) = if let Some((a, b)) = vs_split {
        (a.trim().to_string(), b.trim().to_string())
    } else if let Some((a, b)) = q.split_once('|') {
        (a.trim().to_string(), b.trim().to_string())
    } else {
        anyhow::bail!(
            "Format: `{}bandingkan-hp <hp1> vs <hp2>`\nContoh: `{}bandingkan-hp redmi note 13 vs galaxy a55`",
            ctx.used_prefix,
            ctx.used_prefix
        );
    };
    ctx.reply("⏳ Membandingkan spesifikasi...").await?;
    let (name_a, specs_a, _) = gsmarena_spec(&a).await?;
    let (name_b, specs_b, _) = gsmarena_spec(&b).await?;
    let get = |specs: &[(String, String)], keys: &[&str]| -> String {
        specs
            .iter()
            .find(|(l, _)| keys.iter().any(|k| l.eq_ignore_ascii_case(k)))
            .map(|(_, v)| truncate_chars(v, 90))
            .unwrap_or_else(|| "-".into())
    };
    let rows: &[(&str, &[&str])] = &[
        ("Layar", &["Size", "Type"]),
        ("Chipset", &["Chipset"]),
        ("RAM/Storage", &["Internal"]),
        ("Kamera", &["Single", "Dual", "Triple", "Quad"]),
        ("Baterai", &["Type"]),
        ("OS", &["OS"]),
        ("Berat", &["Weight"]),
    ];
    let mut out = format!("⚖️ *PERBANDINGAN HP*\n\n📱 *{name_a}*\n🆚\n📱 *{name_b}*\n");
    for (label, keys) in rows {
        // Baris baterai memakai label "Type" kedua; ambil kemunculan terakhir.
        let (va, vb) = if *label == "Baterai" {
            let last = |specs: &[(String, String)]| {
                specs
                    .iter()
                    .rev()
                    .find(|(l, v)| l.eq_ignore_ascii_case("Type") && v.contains("mAh"))
                    .map(|(_, v)| truncate_chars(v, 90))
                    .unwrap_or_else(|| "-".into())
            };
            (last(&specs_a), last(&specs_b))
        } else {
            (get(&specs_a, keys), get(&specs_b, keys))
        };
        out.push_str(&format!("\n*{label}*\n> A: {va}\n> B: {vb}"));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_chords(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "chords judul lagu")?.to_string();
    let html = fetch_html(&format!("https://www.chordtela.com/?s={}", url_encode(&q))).await?;
    let links = parse_links(&html, "https://www.chordtela.com", "chordtela.com/")
        .into_iter()
        .filter(|(_, u)| !u.contains("?s=") && !u.contains("/category/") && !u.contains("/tag/"))
        .collect::<Vec<_>>();
    let Some((title, url)) = links.first() else {
        anyhow::bail!("chord tidak ditemukan untuk *{q}*");
    };
    let detail = fetch_html(url).await.unwrap_or_default();
    // Isi chord biasanya di <pre> atau div entry-content.
    let body = between(&detail, "<pre", "</pre>")
        .and_then(|s| s.split_once('>').map(|(_, b)| b.to_string()))
        .map(|s| html_to_text(&s))
        .filter(|s| s.chars().count() > 50)
        .unwrap_or_default();
    if body.is_empty() {
        return ctx
            .reply(format!(
                "🎸 *CHORD*\n\n> {}\n\n🔗 {url}",
                truncate_chars(title, 100)
            ))
            .await;
    }
    ctx.reply(truncate_chars(
        &format!("🎸 *{}*\n\n{}\n\n🔗 {url}", truncate_chars(title, 100), body),
        4000,
    ))
    .await
}

async fn search_resep(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "resep nama masakan")?.to_string();
    let html = fetch_html(&format!(
        "https://cookpad.com/id/cari/{}",
        url_encode(&q)
    ))
    .await?;
    let links = parse_links(&html, "https://cookpad.com", "/id/resep/");
    if links.is_empty() {
        anyhow::bail!("resep tidak ditemukan untuk *{q}* di Cookpad");
    }
    let mut out = format!("🍳 *RESEP: {q}*\n");
    for (i, (title, url)) in links.iter().take(8).enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 80), url));
    }
    // Bahan resep pertama dari JSON-LD bila tersedia.
    if let Ok(detail) = fetch_html(&links[0].1).await {
        if let Some(pos) = detail.find("\"recipeIngredient\"") {
            let tail = &detail[pos..];
            if let Some(arr) = between(tail, "[", "]") {
                let items: Vec<String> = arr
                    .split('"')
                    .filter(|s| s.chars().count() > 2 && !s.contains('\\'))
                    .take(20)
                    .map(|s| decode_entities(s))
                    .collect();
                if !items.is_empty() {
                    out.push_str(&format!(
                        "\n\n🧂 *Bahan (resep pertama):*\n{}",
                        items.iter().map(|i| format!("> • {i}")).collect::<Vec<_>>().join("\n")
                    ));
                }
            }
        }
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

/// Saran judul IMDb (endpoint publik keyless v3.sg.media-imdb.com).
async fn imdb_suggest(query: &str) -> anyhow::Result<Vec<Value>> {
    let first = query.chars().next().unwrap_or('a').to_lowercase().to_string();
    let v = fetch_json(&format!(
        "https://v3.sg.media-imdb.com/suggestion/{}/{}.json",
        first,
        url_encode(&query.to_lowercase())
    ))
    .await?;
    Ok(v["d"].as_array().cloned().unwrap_or_default())
}

async fn search_film(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "film judul film")?.to_string();
    let results = imdb_suggest(&q).await?;
    let films: Vec<&Value> = results
        .iter()
        .filter(|r| matches!(r["qid"].as_str(), Some("movie") | Some("tvSeries") | Some("tvMiniSeries")))
        .collect();
    if films.is_empty() {
        anyhow::bail!("film tidak ditemukan untuk *{q}*");
    }
    let mut out = format!("🎬 *FILM SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, r) in films.iter().take(8).enumerate() {
        out.push_str(&format!(
            "\n{}. *{}* ({})\n> {} • https://www.imdb.com/title/{}/",
            i + 1,
            r["l"].as_str().unwrap_or("-"),
            r["y"].as_u64().map(|y| y.to_string()).unwrap_or_else(|| "-".into()),
            r["s"].as_str().unwrap_or("-"),
            r["id"].as_str().unwrap_or("")
        ));
    }
    if let Some(poster) = films[0]["i"]["imageUrl"].as_str() {
        if send_image_url(ctx, poster, &out).await.is_ok() {
            return Ok(());
        }
    }
    ctx.reply(out).await
}

async fn film_detail(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "filmget judul / link imdb")?.to_string();
    // ID IMDb ttXXXXXXX dari link, atau cari judulnya dulu.
    let id = find_urls(&q)
        .into_iter()
        .find_map(|u| {
            u.split("/title/").nth(1).map(|rest| {
                rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>()
            })
        })
        .filter(|id| id.starts_with("tt"));
    let (title, year, cast, poster) = match id {
        Some(id) => {
            let html = fetch_html(&format!("https://www.imdb.com/title/{id}/")).await?;
            (
                og_meta(&html, "title").unwrap_or(id),
                String::new(),
                og_meta(&html, "description").unwrap_or_default(),
                og_meta(&html, "image"),
            )
        }
        None => {
            let results = imdb_suggest(&q).await?;
            let r = results.first().ok_or_else(|| anyhow::anyhow!("film tidak ditemukan"))?;
            (
                r["l"].as_str().unwrap_or("-").to_string(),
                r["y"].as_u64().map(|y| format!(" ({y})")).unwrap_or_default(),
                r["s"].as_str().unwrap_or("-").to_string(),
                r["i"]["imageUrl"].as_str().map(|s| s.to_string()),
            )
        }
    };
    let out = format!("🎬 *{title}{year}*\n\n> {}", truncate_chars(&cast, 600));
    match poster {
        Some(p) if send_image_url(ctx, &p, &out).await.is_ok() => Ok(()),
        _ => ctx.reply(out).await,
    }
}

/// AniList GraphQL publik tanpa key.
async fn anilist(query: &str, variables: Value) -> anyhow::Result<Value> {
    let client = scrape::http_client(30)?;
    let resp = client
        .post("https://graphql.anilist.co")
        .header("User-Agent", UA)
        .json(&json!({"query": query, "variables": variables}))
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("AniList tidak terjangkau: {e}"))?;
    if !resp.status().is_success() {
        anyhow::bail!("AniList menjawab HTTP {}", resp.status().as_u16());
    }
    resp.json().await.map_err(|_| anyhow::anyhow!("respons AniList tidak valid"))
}

async fn top_anime(ctx: &Ctx) -> anyhow::Result<()> {
    let v = anilist(
        "query { Page(perPage: 10) { media(type: ANIME, sort: SCORE_DESC) \
         { title { romaji english } averageScore episodes seasonYear } } }",
        json!({}),
    )
    .await?;
    let media = v["data"]["Page"]["media"].as_array().cloned().unwrap_or_default();
    if media.is_empty() {
        anyhow::bail!("data top anime kosong");
    }
    let mut out = "🏆 *TOP ANIME (AniList)*\n".to_string();
    for (i, m) in media.iter().enumerate() {
        let title = m["title"]["english"]
            .as_str()
            .or_else(|| m["title"]["romaji"].as_str())
            .unwrap_or("-");
        out.push_str(&format!(
            "\n{}. *{}* ({})\n> ⭐ {}% • {} episode",
            i + 1,
            title,
            m["seasonYear"].as_u64().map(|y| y.to_string()).unwrap_or_else(|| "-".into()),
            m["averageScore"].as_u64().unwrap_or(0),
            m["episodes"].as_u64().map(|e| e.to_string()).unwrap_or_else(|| "?".into())
        ));
    }
    ctx.reply(out).await
}

async fn anime_apaini(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if !mime.starts_with("image/") {
        anyhow::bail!("Reply/kirim gambar screenshot anime dengan perintah ini.");
    }
    ctx.reply("⏳ Mengidentifikasi anime...").await?;
    // trace.moe publik tanpa key (rate limit IP).
    let client = scrape::http_client(60)?;
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name("scene.jpg")
        .mime_str(&mime)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let form = reqwest::multipart::Form::new().part("image", part);
    let resp = client
        .post("https://api.trace.moe/search?anilistInfo")
        .header("User-Agent", UA)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("trace.moe tidak terjangkau: {e}"))?;
    if !resp.status().is_success() {
        anyhow::bail!("trace.moe menjawab HTTP {} (mungkin kena rate limit)", resp.status().as_u16());
    }
    let v: Value = resp.json().await.map_err(|_| anyhow::anyhow!("respons trace.moe tidak valid"))?;
    let r = v["result"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow::anyhow!("anime tidak teridentifikasi dari gambar ini"))?;
    let title = r["anilist"]["title"]["english"]
        .as_str()
        .or_else(|| r["anilist"]["title"]["romaji"].as_str())
        .unwrap_or("-");
    let similarity = r["similarity"].as_f64().unwrap_or(0.0) * 100.0;
    let episode = r["episode"].as_u64().map(|e| e.to_string()).unwrap_or_else(|| "?".into());
    let at = fmt_duration(r["at"].as_f64());
    let out = format!(
        "🔍 *ANIME APA INI?*\n\n> *{title}*\n> Episode: {episode} • Menit: {at}\n> Kemiripan: {similarity:.1}%"
    );
    if let Some(img) = r["image"].as_str() {
        if send_image_url(ctx, img, &out).await.is_ok() {
            return Ok(());
        }
    }
    ctx.reply(out).await
}

async fn winbu_latest(ctx: &Ctx) -> anyhow::Result<()> {
    // Versi JS = auto-upload berkala ke grup; di sini hanya cek/list
    // rilis terbaru winbu.net (tanpa cron/state grup).
    let html = fetch_html("https://winbu.net/").await?;
    let links = parse_links(&html, "https://winbu.net", "winbu.net/")
        .into_iter()
        .filter(|(t, u)| t.chars().count() > 12 && u.matches('/').count() >= 4)
        .take(10)
        .collect::<Vec<_>>();
    if links.is_empty() {
        anyhow::bail!("tidak bisa membaca daftar rilis winbu.net");
    }
    let mut out = "📺 *ANIME ONGOING TERBARU (winbu.net)*\n".to_string();
    for (i, (title, url)) in links.iter().enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 90), url));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_mcpedl(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "mcpedl kata kunci")?.to_string();
    let html = fetch_html(&format!("https://mcpedl.com/?s={}", url_encode(&q))).await?;
    let links = parse_links(&html, "https://mcpedl.com", "mcpedl.com/")
        .into_iter()
        .filter(|(_, u)| {
            !u.contains("?s=") && !u.contains("/category/") && !u.contains("/tag/")
                && u.trim_end_matches('/').matches('/').count() >= 3
        })
        .take(8)
        .collect::<Vec<_>>();
    if links.is_empty() {
        anyhow::bail!("tidak ditemukan hasil MCPEDL untuk *{q}*");
    }
    let mut out = format!("⛏️ *MCPEDL SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url)) in links.iter().enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 90), url));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_android1(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "android1 nama aplikasi")?.to_string();
    let html = fetch_html(&format!("https://an1.com/?s={}", url_encode(&q))).await?;
    let links = parse_links(&html, "https://an1.com", "an1.com/")
        .into_iter()
        .filter(|(_, u)| u.ends_with(".html"))
        .take(8)
        .collect::<Vec<_>>();
    if links.is_empty() {
        anyhow::bail!("tidak ditemukan aplikasi untuk *{q}* di an1.com");
    }
    let mut out = format!("🤖 *ANDROID1 SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url)) in links.iter().enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 90), url));
    }
    out.push_str(&format!("\n\n⬇️ Download: `{}android1-get <link>`", ctx.used_prefix));
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn dl_android1(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "android1-get https://an1.com/…")?;
    ctx.reply("⏳ Mengambil APK dari an1.com...").await?;
    let html = fetch_html(&url).await?;
    let direct = find_urls(&html).into_iter().find(|u| {
        let l = u.to_lowercase();
        l.ends_with(".apk") || (l.contains("an1.com") && l.contains("/download"))
    });
    match direct {
        Some(d) => {
            let bytes = scrape::download_bytes(&d, MAX_MEDIA).await?;
            let name = d.rsplit('/').next().unwrap_or("app.apk").split('?').next().unwrap_or("app.apk");
            setup::send_document(
                ctx.client(),
                ctx.chat(),
                bytes,
                &url_decode(name),
                "application/vnd.android.package-archive",
                Some("🤖 *Android1*"),
            )
            .await
        }
        None => anyhow::bail!("link APK tidak ditemukan di halaman (mungkin butuh klik manual): {url}"),
    }
}

const NERD_FONTS: &[&str] = &[
    "0xProto", "3270", "Agave", "AnonymousPro", "Arimo", "AurulentSansMono",
    "BigBlueTerminal", "BitstreamVeraSansMono", "CascadiaCode", "CascadiaMono",
    "CodeNewRoman", "ComicShannsMono", "CommitMono", "Cousine", "D2Coding",
    "DaddyTimeMono", "DejaVuSansMono", "DroidSansMono", "EnvyCodeR",
    "FantasqueSansMono", "FiraCode", "FiraMono", "GeistMono", "Go-Mono",
    "Gohu", "Hack", "Hasklig", "HeavyData", "Hermit", "iA-Writer", "IBMPlexMono",
    "Inconsolata", "InconsolataGo", "InconsolataLGC", "IntelOneMono",
    "Iosevka", "IosevkaTerm", "JetBrainsMono", "Lekton", "LiberationMono",
    "Lilex", "MPlus", "Meslo", "Monaspace", "Monofur", "Monoid", "Mononoki",
    "NerdFontsSymbolsOnly", "Noto", "OpenDyslexic", "Overpass", "ProFont",
    "ProggyClean", "RobotoMono", "ShareTechMono", "SourceCodePro", "SpaceMono",
    "Terminus", "Tinos", "Ubuntu", "UbuntuMono", "UbuntuSans", "VictorMono",
    "ZedMono",
];

async fn search_nerdfont(ctx: &Ctx) -> anyhow::Result<()> {
    let q = ctx.text.trim().to_lowercase();
    let matches: Vec<&&str> = NERD_FONTS
        .iter()
        .filter(|f| q.is_empty() || f.to_lowercase().contains(&q.replace(' ', "")))
        .collect();
    if matches.is_empty() {
        anyhow::bail!("Nerd Font tidak ditemukan untuk *{q}*. Coba: `{}nerdfont` (daftar semua)", ctx.used_prefix);
    }
    let mut out = "🔤 *NERD FONTS*\n".to_string();
    for f in matches.iter().take(20) {
        out.push_str(&format!(
            "\n> *{f}*\n> https://github.com/ryanoasis/nerd-fonts/releases/latest/download/{f}.zip"
        ));
    }
    if matches.len() > 20 {
        out.push_str(&format!("\n\n…dan {} lainnya. Persempit: `{}nerdfont <nama>`", matches.len() - 20, ctx.used_prefix));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_dafont(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "dafont nama font")?.to_string();
    let html = fetch_html(&format!(
        "https://www.dafont.com/search.php?q={}",
        url_encode(&q)
    ))
    .await?;
    let links = parse_links(&html, "https://www.dafont.com", ".font")
        .into_iter()
        .take(10)
        .collect::<Vec<_>>();
    if links.is_empty() {
        anyhow::bail!("font tidak ditemukan untuk *{q}* di DaFont");
    }
    let mut out = format!("🔤 *DAFONT SEARCH*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url)) in links.iter().enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 60), url));
    }
    out.push_str(&format!("\n\n⬇️ Download: `{}nerdfont-ambil <nama font>`", ctx.used_prefix));
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn dl_dafont(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "nerdfont-ambil nama font")?.to_string();
    let slug: String = q
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let slug = slug.trim_matches('_');
    ctx.reply("⏳ Mengunduh font dari DaFont...").await?;
    let bytes = scrape::download_bytes(
        &format!("https://dl.dafont.com/dl/?f={slug}"),
        MAX_MEDIA,
    )
    .await
    .map_err(|_| anyhow::anyhow!("font *{q}* tidak ditemukan di DaFont (nama harus persis)"))?;
    setup::send_document(
        ctx.client(),
        ctx.chat(),
        bytes,
        &format!("{slug}.zip"),
        "application/zip",
        Some(&format!("🔤 *DaFont*\n\n> {q}")),
    )
    .await
}

async fn search_pddikti(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "pddikti nama mahasiswa")?.to_string();
    // Endpoint publik PDDikti Kemdiktisaintek tanpa key.
    let v = fetch_json(&format!(
        "https://api-pddikti.kemdiktisaintek.go.id/pencarian/mhs/{}",
        url_encode(&q)
    ))
    .await?;
    let data = v["data"].as_array().cloned().unwrap_or_default();
    if data.is_empty() {
        anyhow::bail!("mahasiswa tidak ditemukan untuk *{q}* di PDDikti");
    }
    let mut out = format!("🎓 *PDDIKTI*\n\n> Pencarian: *{q}*\n");
    for (i, m) in data.iter().take(8).enumerate() {
        out.push_str(&format!("\n{}.", i + 1));
        if let Some(obj) = m.as_object() {
            for key in ["nama", "nim", "nama_pt", "nama_prodi", "jenjang"] {
                if let Some(val) = obj.get(key).and_then(|v| v.as_str()) {
                    out.push_str(&format!(" {val} •"));
                }
            }
        }
        out.push('\n');
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_pinvid(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "pinvid kata kunci")?.to_string();
    ctx.reply("⏳ Mencari video Pinterest...").await?;
    let html = fetch_html(&format!(
        "https://id.pinterest.com/search/pins/?q={}",
        url_encode(&q)
    ))
    .await?;
    let mp4 = find_urls(&html.replace("\\u002F", "/"))
        .into_iter()
        .find(|u| u.contains(".mp4") && u.contains("pinimg"));
    match mp4 {
        Some(v) => send_video_url(ctx, &v, &format!("📌 *Pinterest Video*\n\n> {q}")).await,
        None => anyhow::bail!("tidak ada video Pinterest untuk *{q}*, coba kata kunci lain"),
    }
}

async fn search_carigrup(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "carigrup kata kunci")?.to_string();
    let results = ddg_search(&format!("chat.whatsapp.com {q}")).await?;
    let mut invites: Vec<String> = Vec::new();
    for (_, url, snippet) in &results {
        for u in find_urls(&format!("{url} {snippet}")) {
            if u.contains("chat.whatsapp.com/") && !invites.contains(&u) {
                invites.push(u);
            }
        }
    }
    let mut out = format!("👥 *CARI GRUP WHATSAPP*\n\n> Pencarian: *{q}*\n");
    if invites.is_empty() {
        for (i, (title, url, _)) in results.iter().take(8).enumerate() {
            out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 90), url));
        }
    } else {
        for (i, inv) in invites.iter().take(10).enumerate() {
            out.push_str(&format!("\n{}. {inv}", i + 1));
        }
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

// ---------------------------------------------------------------------------
// Tools lokal
// ---------------------------------------------------------------------------

/// Konversi satuan: "<angka> <satuan> ke/to <satuan>".
/// Satuan: panjang, massa, suhu, data, waktu. None bila tidak cocok.
pub fn convert_unit(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase().replace(',', ".");
    let parts: Vec<&str> = t.split_whitespace().collect();
    if parts.len() != 4 || !matches!(parts[2], "ke" | "to" | "->") {
        return None;
    }
    let value: f64 = parts[0].parse().ok()?;
    let (from, to) = (parts[1], parts[3]);
    // (faktor ke satuan dasar) per kategori.
    let table: &[(&str, &str, f64)] = &[
        ("mm", "panjang", 0.001), ("cm", "panjang", 0.01), ("m", "panjang", 1.0),
        ("km", "panjang", 1000.0), ("inci", "panjang", 0.0254), ("inch", "panjang", 0.0254),
        ("kaki", "panjang", 0.3048), ("feet", "panjang", 0.3048), ("ft", "panjang", 0.3048),
        ("yard", "panjang", 0.9144), ("mil", "panjang", 1609.344), ("mile", "panjang", 1609.344),
        ("mg", "massa", 0.001), ("g", "massa", 1.0), ("gram", "massa", 1.0),
        ("kg", "massa", 1000.0), ("ons", "massa", 100.0), ("kuintal", "massa", 100_000.0),
        ("ton", "massa", 1_000_000.0), ("pon", "massa", 453.592), ("lb", "massa", 453.592),
        ("byte", "data", 1.0), ("kb", "data", 1024.0), ("mb", "data", 1024.0 * 1024.0),
        ("gb", "data", 1024.0 * 1024.0 * 1024.0), ("tb", "data", 1024.0_f64.powi(4)),
        ("detik", "waktu", 1.0), ("menit", "waktu", 60.0), ("jam", "waktu", 3600.0),
        ("hari", "waktu", 86400.0), ("minggu", "waktu", 604800.0),
    ];
    let fmt = |v: f64| {
        if v == v.trunc() && v.abs() < 1e15 {
            format!("{}", v as i64)
        } else {
            format!("{v:.6}").trim_end_matches('0').trim_end_matches('.').to_string()
        }
    };
    // Suhu khusus (offset).
    let temp = |unit: &str| matches!(unit, "c" | "celcius" | "celsius" | "f" | "fahrenheit" | "k" | "kelvin");
    if temp(from) && temp(to) {
        let celsius = match from {
            "f" | "fahrenheit" => (value - 32.0) * 5.0 / 9.0,
            "k" | "kelvin" => value - 273.15,
            _ => value,
        };
        let result = match to {
            "f" | "fahrenheit" => celsius * 9.0 / 5.0 + 32.0,
            "k" | "kelvin" => celsius + 273.15,
            _ => celsius,
        };
        return Some(format!("🔄 {} {} = *{} {}*", fmt(value), from, fmt(result), to));
    }
    let f = table.iter().find(|(u, _, _)| *u == from)?;
    let t2 = table.iter().find(|(u, _, _)| *u == to)?;
    if f.1 != t2.1 {
        return Some(format!("❌ Satuan {from} ({}) tidak bisa dikonversi ke {to} ({}).", f.1, t2.1));
    }
    Some(format!("🔄 {} {} = *{} {}*", fmt(value), from, fmt(value * f.2 / t2.2), to))
}

async fn converter(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim();
    // Mode satuan: ".converter 10 km ke mil"
    if let Some(result) = convert_unit(text) {
        return ctx.reply(result).await;
    }
    // Mode file (JS asli): reply media + format tujuan.
    let format = text.to_lowercase();
    const FORMATS: &[&str] = &["mp3", "mp4", "png", "jpg", "jpeg", "webp", "gif", "ogg", "wav", "opus"];
    if !FORMATS.contains(&format.as_str()) {
        anyhow::bail!(
            "🔄 *CONVERTER*\n\n> Reply file + format tujuan: {}\n> Contoh: `{}converter mp3`\n\n> Satuan juga bisa: `{}converter 10 km ke mil`",
            FORMATS.join(", "),
            ctx.used_prefix,
            ctx.used_prefix
        );
    }
    let (bytes, _mime) = quoted_media(ctx).await?;
    ctx.reply(format!("⏳ Mengonversi ke {format}...")).await?;
    let (args, mime): (Vec<&str>, &str) = match format.as_str() {
        "mp3" => (vec!["-vn", "-c:a", "libmp3lame", "-b:a", "128k", "-f", "mp3"], "audio/mpeg"),
        "ogg" | "opus" => (vec!["-vn", "-c:a", "libopus", "-b:a", "64k", "-f", "ogg"], "audio/ogg"),
        "wav" => (vec!["-vn", "-c:a", "pcm_s16le", "-f", "wav"], "audio/wav"),
        "mp4" => (
            vec!["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "frag_keyframe+empty_moov", "-f", "mp4"],
            "video/mp4",
        ),
        "gif" => (vec!["-vf", "fps=12,scale=480:-1:flags=lanczos", "-f", "gif"], "image/gif"),
        "png" => (vec!["-frames:v", "1", "-f", "image2pipe", "-c:v", "png"], "image/png"),
        "jpg" | "jpeg" => (vec!["-frames:v", "1", "-f", "image2pipe", "-c:v", "mjpeg"], "image/jpeg"),
        "webp" => (vec!["-frames:v", "1", "-f", "image2pipe", "-c:v", "libwebp"], "image/webp"),
        _ => unreachable!(),
    };
    let out = ffmpeg_pipe(&bytes, &args).await?;
    setup::send_document(
        ctx.client(),
        ctx.chat(),
        out,
        &format!("converted.{format}"),
        mime,
        Some(&format!("🔄 *Converter* → {format}")),
    )
    .await
}

// --- Kalender: Masehi + Hijriah (aritmetik) + pasaran Jawa ---

const MONTHS_ID: &[&str] = &[
    "Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus",
    "September", "Oktober", "November", "Desember",
];
const DAYS_ID: &[&str] = &["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];
const PASARAN: &[&str] = &["Legi", "Pahing", "Pon", "Wage", "Kliwon"];

/// Hari sejak epoch Unix -> (tahun, bulan, hari) sipil (algoritma Hinnant).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn days_in_month(y: i64, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (days_from_civil(ny, nm, 1) - days_from_civil(y, m, 1)) as u32
}

/// 0=Minggu..6=Sabtu (epoch 1970-01-01 = Kamis).
fn weekday(days: i64) -> usize {
    ((days % 7 + 7 + 4) % 7) as usize
}

/// Pasaran Jawa; patokan 17 Agustus 1945 = Jumat Legi.
pub fn pasaran(y: i64, m: u32, d: u32) -> &'static str {
    let diff = days_from_civil(y, m, d) - days_from_civil(1945, 8, 17);
    PASARAN[((diff % 5) + 5) as usize % 5]
}

/// Hijriah aritmetik (kalender Islam sipil) dari tanggal Masehi.
pub fn hijri(y: i64, m: u32, d: u32) -> (i64, u32, u32) {
    let jdn = days_from_civil(y, m, d) + 2_440_588; // Julian Day Number
    let l = jdn - 1_948_440 + 10_632;
    let n = (l - 1) / 10_631;
    let l = l - 10_631 * n + 354;
    let j = ((10_900 - l) / 5316) * ((50 * l) / 17_719)
        + (l / 5670) * ((43 * l) / 15_238);
    let l = l
        - ((30 - j) / 15) * ((17_719 * j) / 50)
        - (j / 16) * ((15_238 * j) / 43)
        + 29;
    let month = ((24 * l) / 709) as u32;
    let day = (l - (709 * month as i64) / 24) as u32;
    (30 * n + j - 30, month, day)
}

const HIJRI_MONTHS: &[&str] = &[
    "Muharram", "Safar", "Rabiulawal", "Rabiulakhir", "Jumadilawal",
    "Jumadilakhir", "Rajab", "Syakban", "Ramadan", "Syawal", "Zulkaidah",
    "Zulhijah",
];

pub fn calendar_text(year: i64, month: u32, today: Option<u32>) -> String {
    let first = days_from_civil(year, month, 1);
    let start_col = weekday(first);
    let dim = days_in_month(year, month);
    let mut out = format!("📅 *KALENDER {} {}*\n\n```\nMIN SEN SEL RAB KAM JUM SAB\n", MONTHS_ID[(month - 1) as usize], year);
    let mut col = 0usize;
    for _ in 0..start_col {
        out.push_str("    ");
        col += 1;
    }
    for d in 1..=dim {
        if Some(d) == today {
            out.push_str(&format!("[{d:>2}]"));
        } else {
            out.push_str(&format!(" {d:>2} "));
        }
        col += 1;
        if col == 7 {
            out.push('\n');
            col = 0;
        }
    }
    out.push_str("\n```");
    let (hy, hm, hd) = hijri(year, month, today.unwrap_or(1));
    out.push_str(&format!(
        "\n> Hijriah: {hd} {} {hy} H",
        HIJRI_MONTHS.get((hm - 1) as usize).unwrap_or(&"")
    ));
    if let Some(d) = today {
        let wd = weekday(days_from_civil(year, month, d));
        out.push_str(&format!(
            "\n> Hari ini: {} {} (weton {} {})",
            DAYS_ID[wd],
            pasaran(year, month, d),
            DAYS_ID[wd],
            pasaran(year, month, d)
        ));
    }
    out
}

async fn kalender(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim().to_lowercase();
    // .kalender weton dd-mm-yyyy
    if let Some(rest) = text.strip_prefix("weton") {
        let date = rest.trim();
        let parts: Vec<&str> = date.split('-').collect();
        if parts.len() == 3 {
            if let (Ok(d), Ok(m), Ok(y)) = (
                parts[0].parse::<u32>(),
                parts[1].parse::<u32>(),
                parts[2].parse::<i64>(),
            ) {
                if (1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m) {
                    let wd = weekday(days_from_civil(y, m, d));
                    let (hy, hm, hd) = hijri(y, m, d);
                    return ctx
                        .reply(format!(
                            "📅 *WETON*\n\n> {d} {} {y}\n> Hari: {}\n> Pasaran: {}\n> Weton: *{} {}*\n> Hijriah: {hd} {} {hy} H",
                            MONTHS_ID[(m - 1) as usize],
                            DAYS_ID[wd],
                            pasaran(y, m, d),
                            DAYS_ID[wd],
                            pasaran(y, m, d),
                            HIJRI_MONTHS.get((hm - 1) as usize).unwrap_or(&"")
                        ))
                        .await;
                }
            }
        }
        anyhow::bail!("Format: `{}kalender weton dd-mm-yyyy`", ctx.used_prefix);
    }
    // Hari ini WIB (UTC+7).
    let now_days = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + 7 * 3600)
        .div_euclid(86400);
    let (cy, cm, cd) = civil_from_days(now_days);
    let (mut year, mut month) = (cy, cm);
    let mut today = Some(cd);
    if !text.is_empty() {
        let mut nums: Vec<i64> = Vec::new();
        for tok in text.split_whitespace() {
            if let Some(pos) = MONTHS_ID.iter().position(|m| m.to_lowercase() == tok) {
                month = pos as u32 + 1;
                today = None;
            } else if let Ok(n) = tok.parse::<i64>() {
                nums.push(n);
            }
        }
        for n in nums {
            if (1..=12).contains(&n) && text.split_whitespace().count() == 1 {
                month = n as u32;
                today = None;
            } else if n > 31 {
                year = n;
                today = None;
            }
        }
        if year == cy && month == cm {
            today = Some(cd);
        }
    }
    ctx.reply(calendar_text(year, month, today)).await
}

async fn invoice(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(
        ctx,
        "invoicemaker Toko|INV-001|20-12-2026|Lunas|Kopi:2:15000;Roti:1:10000",
    )?
    .to_string();
    let parts: Vec<&str> = text.split('|').map(|p| p.trim()).collect();
    if parts.len() < 5 {
        anyhow::bail!(
            "🧾 *INVOICE MAKER*\n\nFormat: `{}invoicemaker <toko>|<no invoice>|<tanggal>|<status>|<item:qty:harga;item2:qty:harga>`\nContoh: `{}invoicemaker Warung Kopi|INV-001|20-12-2026|Lunas|Kopi:2:15000;Roti:1:10000`",
            ctx.used_prefix,
            ctx.used_prefix
        );
    }
    let (toko, no, tanggal, status, items_raw) =
        (parts[0], parts[1], parts[2], parts[3], parts[4]);
    let mut total: i64 = 0;
    let mut lines = String::new();
    for item in items_raw.split(';').filter(|s| !s.trim().is_empty()) {
        let f: Vec<&str> = item.split(':').map(|p| p.trim()).collect();
        let (name, qty, price) = match f.len() {
            3 => (f[0], f[1].parse::<i64>().unwrap_or(1), f[2].parse::<i64>().unwrap_or(0)),
            2 => (f[0], 1, f[1].parse::<i64>().unwrap_or(0)),
            _ => (item.trim(), 1, 0),
        };
        let subtotal = qty * price;
        total += subtotal;
        lines.push_str(&format!(
            "\n> • {name} x{qty} @ Rp{} = Rp{}",
            format_rupiah(price),
            format_rupiah(subtotal)
        ));
    }
    if let Some(given) = parts.get(5).and_then(|p| p.parse::<i64>().ok()) {
        total = given;
    }
    ctx.reply(format!(
        "🧾 *INVOICE*\n\n> Toko: *{toko}*\n> No: {no}\n> Tanggal: {tanggal}\n> Status: *{status}*\n\n📦 *Item:*{lines}\n\n💰 *TOTAL: Rp{}*",
        format_rupiah(total)
    ))
    .await
}

pub fn format_rupiah(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

async fn paste_create(ctx: &Ctx) -> anyhow::Result<()> {
    let text = if !ctx.text.trim().is_empty() {
        ctx.text.trim().to_string()
    } else if let Some(q) = &ctx.m.quoted {
        q.text.clone()
    } else {
        String::new()
    };
    if text.is_empty() {
        anyhow::bail!("📋 Kirim teksnya: `{}pastebin <teks>` atau reply teks.", ctx.used_prefix);
    }
    if text.chars().count() > 100_000 {
        anyhow::bail!("teks kepanjangan (maks 100.000 karakter)");
    }
    // paste.rs: PUT tanpa key (JS asli memakai dev key Pastebin
    // tertanam — tidak dipakai).
    let client = scrape::http_client(30)?;
    let resp = client
        .put("https://paste.rs/")
        .header("User-Agent", UA)
        .body(text)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("paste.rs tidak terjangkau: {e}"))?;
    if !resp.status().is_success() {
        anyhow::bail!("paste.rs menjawab HTTP {}", resp.status().as_u16());
    }
    let url = resp.text().await.unwrap_or_default();
    ctx.reply(format!("📋 *PASTE*\n\n> {}", url.trim())).await
}

async fn paste_get(ctx: &Ctx) -> anyhow::Result<()> {
    let raw = need_text(ctx, "getpaste https://pastebin.com/xxxx")?.to_string();
    let url = if raw.contains("pastebin.com/") && !raw.contains("/raw/") {
        let id = raw.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        format!("https://pastebin.com/raw/{id}")
    } else {
        scrape::validate_public_url(&raw).map_err(|e| anyhow::anyhow!(e))?.to_string()
    };
    let bytes = fetch_bytes_capped(&url, 512 * 1024, 30).await?;
    let text = String::from_utf8_lossy(&bytes);
    ctx.reply(format!("📋 *ISI PASTE*\n\n{}", truncate_chars(&text, 3800))).await
}

async fn shortlink(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "shortlink https://…")?;
    // is.gd keyless, cadangan tinyurl keyless.
    let mut short: Option<String> = None;
    for endpoint in [
        format!("https://is.gd/create.php?format=simple&url={}", url_encode(&url)),
        format!("https://tinyurl.com/api-create.php?url={}", url_encode(&url)),
    ] {
        if let Ok(bytes) = fetch_bytes_capped(&endpoint, 4096, 20).await {
            let text = String::from_utf8_lossy(&bytes).trim().to_string();
            if text.starts_with("http") {
                short = Some(text);
                break;
            }
        }
    }
    match short {
        Some(s) => ctx.reply(format!("🔗 *SHORTLINK*\n\n> {s}\n> Asli: {url}")).await,
        None => anyhow::bail!("layanan shortlink sedang tidak merespons, coba lagi nanti"),
    }
}

async fn tourl(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if bytes.len() > 200 * 1024 * 1024 {
        anyhow::bail!("file melebihi batas catbox 200 MB");
    }
    ctx.reply("⏳ Mengunggah ke catbox.moe (publik)...").await?;
    let ext = mime.rsplit('/').next().unwrap_or("bin").split(';').next().unwrap_or("bin");
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(format!("file.{ext}"))
        .mime_str(&mime)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let form = reqwest::multipart::Form::new()
        .text("reqtype", "fileupload")
        .part("fileToUpload", part);
    let client = scrape::http_client(120)?;
    let resp = client
        .post("https://catbox.moe/user/api.php")
        .header("User-Agent", UA)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("catbox tidak terjangkau: {e}"))?;
    let text = resp.text().await.unwrap_or_default();
    let url = text.trim();
    if !url.starts_with("http") {
        anyhow::bail!("upload gagal: {}", truncate_chars(url, 200));
    }
    ctx.reply(format!("🔗 *TOURL*\n\n> {url}\n\n_File bersifat publik di catbox.moe._")).await
}

async fn qrgen(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "qrgen https://example.com")?.to_string();
    if text.chars().count() > 1000 {
        anyhow::bail!("teks kepanjangan, maks 1000 karakter");
    }
    let png = super::noapi_pack::qr_png(&text)?;
    setup::send_image(ctx.client(), ctx.chat(), png, Some(&format!("🔳 QR: {text}"))).await
}

async fn ipwho(ctx: &Ctx) -> anyhow::Result<()> {
    let ip = need_text(ctx, "ipwho 8.8.8.8")?.split_whitespace().next().unwrap_or("").to_string();
    if ip.parse::<std::net::IpAddr>().is_err() {
        anyhow::bail!("format IP tidak valid. Contoh: `{}ipwho 8.8.8.8`", ctx.used_prefix);
    }
    // ipwho.is publik tanpa key (sama seperti JS asli).
    let v = fetch_json(&format!("https://ipwho.is/{ip}")).await?;
    if v["success"].as_bool() != Some(true) {
        anyhow::bail!("IP tidak ditemukan: {}", v["message"].as_str().unwrap_or("-"));
    }
    let g = |path: &[&str]| -> String {
        let mut cur = &v;
        for p in path {
            cur = &cur[p];
        }
        match cur {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => "-".into(),
        }
    };
    ctx.reply(format!(
        "🌐 *IP LOOKUP*\n\n> IP: {}\n> Negara: {} ({})\n> Wilayah: {}\n> Kota: {}\n> ISP: {}\n> Organisasi: {}\n> Zona waktu: {}\n> Koordinat: {}, {}\n> VPN/Proxy: {}",
        g(&["ip"]),
        g(&["country"]),
        g(&["country_code"]),
        g(&["region"]),
        g(&["city"]),
        g(&["connection", "isp"]),
        g(&["connection", "org"]),
        g(&["timezone", "id"]),
        g(&["latitude"]),
        g(&["longitude"]),
        g(&["security", "proxy"]),
    ))
    .await
}

/// Heuristik lokal deteksi URL phising: (skor 0-100, alasan).
pub fn phising_score(raw: &str) -> (u32, Vec<String>) {
    let mut score = 0u32;
    let mut reasons: Vec<String> = Vec::new();
    let lower = raw.trim().to_lowercase();
    let host = lower
        .split("://")
        .nth(1)
        .unwrap_or(&lower)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split('@')
        .last()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_string();
    if lower.starts_with("http://") {
        score += 15;
        reasons.push("tidak memakai HTTPS".into());
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        score += 30;
        reasons.push("host berupa alamat IP mentah".into());
    }
    if lower.contains('@') && lower.split("://").nth(1).map(|r| r.contains('@')).unwrap_or(false) {
        score += 25;
        reasons.push("mengandung '@' (trik menyembunyikan host asli)".into());
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() > 4 {
        score += 15;
        reasons.push(format!("subdomain sangat banyak ({})", labels.len() - 2));
    }
    if host.contains("xn--") {
        score += 25;
        reasons.push("domain punycode (xn--) — rawan homograph".into());
    }
    const BRANDS: &[&str] = &[
        "whatsapp", "instagram", "facebook", "google", "dana", "ovo", "gopay",
        "shopee", "tokopedia", "bca", "bri", "mandiri", "bni", "paypal",
        "netflix", "telegram", "tiktok", "apple", "microsoft", "binance",
    ];
    const OFFICIAL: &[&str] = &[
        "whatsapp.com", "whatsapp.net", "instagram.com", "facebook.com",
        "google.com", "dana.id", "ovo.id", "gopay.co.id", "shopee.co.id",
        "tokopedia.com", "bca.co.id", "bri.co.id", "bankmandiri.co.id",
        "bni.co.id", "paypal.com", "netflix.com", "telegram.org", "tiktok.com",
        "apple.com", "microsoft.com", "binance.com",
    ];
    let registrable = if labels.len() >= 2 {
        labels[labels.len() - 2..].join(".")
    } else {
        host.clone()
    };
    for brand in BRANDS {
        if host.contains(brand) && !OFFICIAL.iter().any(|o| registrable == *o || host.ends_with(o)) {
            score += 35;
            reasons.push(format!("menyebut brand '{brand}' tapi domainnya bukan domain resmi"));
            break;
        }
    }
    const SUS_TLD: &[&str] = &[
        "xyz", "top", "click", "link", "online", "site", "fun", "icu", "buzz",
        "rest", "quest", "sbs", "cfd", "bond", "skin",
    ];
    if let Some(tld) = labels.last() {
        if SUS_TLD.contains(tld) {
            score += 10;
            reasons.push(format!("TLD .{tld} sering dipakai phising"));
        }
    }
    const BAIT: &[&str] = &[
        "login", "verifikasi", "verify", "hadiah", "gratis", "free", "claim",
        "klaim", "bonus", "giveaway", "password", "otp", "update-akun",
        "secure", "account", "wallet", "airdrop",
    ];
    let bait_hits: Vec<&&str> = BAIT.iter().filter(|b| lower.contains(**b)).collect();
    if !bait_hits.is_empty() {
        score += (bait_hits.len() as u32 * 8).min(24);
        reasons.push(format!(
            "kata umpan: {}",
            bait_hits.iter().map(|b| **b).collect::<Vec<_>>().join(", ")
        ));
    }
    if host.matches('-').count() >= 3 {
        score += 10;
        reasons.push("banyak tanda hubung di domain".into());
    }
    if lower.chars().count() > 120 {
        score += 5;
        reasons.push("URL sangat panjang".into());
    }
    (score.min(100), reasons)
}

async fn phising_check(ctx: &Ctx) -> anyhow::Result<()> {
    let raw = need_text(ctx, "phisingataubukan https://…")?.to_string();
    let (score, reasons) = phising_score(&raw);
    let verdict = if score >= 50 {
        "🚨 *SANGAT MENCURIGAKAN — kemungkinan besar phising!*"
    } else if score >= 25 {
        "⚠️ *Mencurigakan — hati-hati, jangan masukkan data/OTP.*"
    } else {
        "✅ *Tidak terdeteksi tanda phising* (heuristik lokal, bukan jaminan aman)."
    };
    let mut out = format!("🎣 *PHISING ATAU BUKAN*\n\n> {raw}\n> Skor risiko: *{score}/100*\n\n{verdict}");
    if !reasons.is_empty() {
        out.push_str("\n\n🔍 *Tanda yang ditemukan:*");
        for r in &reasons {
            out.push_str(&format!("\n> • {r}"));
        }
    }
    ctx.reply(out).await
}

async fn caribug(ctx: &Ctx) -> anyhow::Result<()> {
    let code = if !ctx.text.trim().is_empty() {
        ctx.text.clone()
    } else if let Some(q) = &ctx.m.quoted {
        q.text.clone()
    } else {
        String::new()
    };
    if code.trim().is_empty() {
        anyhow::bail!("🐛 Kirim kodenya: `{}caribug <kode>` atau reply kode.", ctx.used_prefix);
    }
    // Analisis statis heuristik lokal (bukan AI).
    let mut findings: Vec<String> = Vec::new();
    let checks: &[(&str, &str)] = &[
        ("TODO", "ada TODO/FIXME yang belum dikerjakan"),
        ("FIXME", "ada TODO/FIXME yang belum dikerjakan"),
        ("console.log", "console.log tertinggal (debug)"),
        ("debugger", "statement debugger tertinggal"),
        ("== null", "perbandingan == null longgar, pertimbangkan === null"),
        ("!= null", "perbandingan != null longgar"),
        (".unwrap()", "unwrap() bisa panic bila None/Err"),
        ("eval(", "eval() berbahaya (injeksi kode)"),
        ("innerHTML", "innerHTML rawan XSS bila dari input pengguna"),
        ("while (true)", "loop tak berujung — pastikan ada break"),
        ("while(true)", "loop tak berujung — pastikan ada break"),
        ("setInterval", "setInterval tanpa clearInterval bisa bocor"),
        ("password", "kata 'password' di kode — jangan hardcode kredensial"),
        ("api_key", "api_key di kode — jangan hardcode kredensial"),
        ("apikey", "apikey di kode — jangan hardcode kredensial"),
        ("catch {}", "catch kosong menelan error diam-diam"),
        ("catch{}", "catch kosong menelan error diam-diam"),
        ("== undefined", "perbandingan == undefined longgar"),
        ("parseInt(", "parseInt tanpa radix bisa salah basis"),
        ("Math.random", "Math.random tidak aman untuk token/OTP"),
    ];
    for (needle, msg) in checks {
        if code.contains(needle) && !findings.iter().any(|f| f == msg) {
            findings.push(msg.to_string());
        }
    }
    // Kurung tidak seimbang.
    for (open, close, name) in [('(', ')', "kurung biasa"), ('{', '}', "kurung kurawal"), ('[', ']', "kurung siku")] {
        let diff = code.matches(open).count() as i64 - code.matches(close).count() as i64;
        if diff != 0 {
            findings.push(format!("{name} tidak seimbang (selisih {diff})"));
        }
    }
    let lines = code.lines().count();
    let mut out = format!("🐛 *CARI BUG* (heuristik lokal)\n\n> {lines} baris diperiksa");
    if findings.is_empty() {
        out.push_str("\n\n✅ Tidak ditemukan pola bug umum. Tetap uji manual ya.");
    } else {
        out.push_str(&format!("\n\n⚠️ *{} temuan:*", findings.len()));
        for f in &findings {
            out.push_str(&format!("\n> • {f}"));
        }
    }
    ctx.reply(out).await
}

// ---------------------------------------------------------------------------
// Tools media/render
// ---------------------------------------------------------------------------

async fn hd_image(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if !mime.starts_with("image/") {
        anyhow::bail!("Reply/kirim gambar dengan perintah ini.");
    }
    ctx.reply("⏳ Meningkatkan kualitas gambar...").await?;
    // Upscale 2x lanczos + unsharp lokal (bukan AI super-resolution).
    let img = image::load_from_memory(&bytes)
        .map_err(|_| anyhow::anyhow!("gambar tidak bisa dibaca"))?;
    let (w, h) = (img.width(), img.height());
    let scale = if w.max(h) >= 2048 { 1 } else { 2 };
    let up = img.resize(w * scale, h * scale, image::imageops::FilterType::Lanczos3);
    let sharp = image::imageops::unsharpen(&up.to_rgb8(), 1.2, 2);
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(sharp)
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| anyhow::anyhow!("gagal encode gambar: {e}"))?;
    setup::send_image(
        ctx.client(),
        ctx.chat(),
        out.into_inner(),
        Some(&format!("✨ *HD* ({}x{} → {}x{}, upscale lokal)", w, h, w * scale, h * scale)),
    )
    .await
}

async fn hd_video(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if !mime.starts_with("video/") {
        anyhow::bail!("Reply/kirim video dengan perintah ini.");
    }
    ctx.reply("⏳ Meningkatkan kualitas video (ffmpeg)...").await?;
    let out = ffmpeg_pipe(
        &bytes,
        &[
            "-vf",
            "scale='min(1280,iw*2)':-2:flags=lanczos,unsharp=5:5:1.0:5:5:0.0",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20",
            "-c:a", "aac", "-movflags", "frag_keyframe+empty_moov", "-f", "mp4",
        ],
    )
    .await?;
    setup::send_video(ctx.client(), ctx.chat(), out, Some("✨ *HD Video* (upscale ffmpeg)"), false).await
}

async fn carbon(ctx: &Ctx) -> anyhow::Result<()> {
    let code = if !ctx.text.trim().is_empty() {
        ctx.text.clone()
    } else if let Some(q) = &ctx.m.quoted {
        q.text.clone()
    } else {
        String::new()
    };
    if code.trim().is_empty() {
        anyhow::bail!("💻 Kirim kodenya: `{}carbon <kode>` atau reply kode.", ctx.used_prefix);
    }
    let code = truncate_chars(&code, 2000);
    let lines = code.lines().count().clamp(1, 40);
    let height = (120 + lines as u32 * 34).min(1600);
    let png = render_card(
        &code,
        &CardStyle {
            bg: [40, 42, 54],
            fg: [248, 248, 242],
            width: 1000,
            height,
            center: false,
            bold: false,
            mono: true,
            max_font: 30.0,
        },
    )?;
    setup::send_image(ctx.client(), ctx.chat(), png, Some("💻 *Carbon* (render lokal)")).await
}

async fn nulis(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "nulis teks yang mau ditulis")?.to_string();
    if text.chars().count() > 600 {
        anyhow::bail!("teks kepanjangan, maks 600 karakter");
    }
    // Kertas bergaris + teks (font sistem; bukan tulisan tangan asli).
    let font = load_font(false, false)?;
    let ss = 2.0f32;
    let (w, h) = (900u32, 1200u32);
    let mut img = image::RgbaImage::from_pixel(
        (w as f32 * ss) as u32,
        (h as f32 * ss) as u32,
        image::Rgba([253, 252, 245, 255]),
    );
    let line_gap = 64.0 * ss;
    let mut y = 140.0 * ss;
    while y < h as f32 * ss - 60.0 * ss {
        for x in 0..img.width() {
            let py = y as u32;
            if py < img.height() {
                img.put_pixel(x, py, image::Rgba([170, 190, 220, 255]));
            }
        }
        y += line_gap;
    }
    // Garis margin merah.
    for py in 0..img.height() {
        let px = (110.0 * ss) as u32;
        if px < img.width() {
            img.put_pixel(px, py, image::Rgba([230, 150, 150, 255]));
        }
    }
    let scale = PxScale::from(34.0 * ss);
    let lines = wrap_lines(&font, scale, &text, (w as f32 - 170.0) * ss);
    let ascent = font.as_scaled(scale).ascent();
    let mut ly = 140.0 * ss - line_gap + 18.0 * ss;
    for line in lines.iter().take(16) {
        draw_line(&mut img, &font, scale, line, 130.0 * ss, ly + ascent, [35, 35, 90]);
        ly += line_gap;
    }
    let img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Lanczos3);
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    setup::send_image(ctx.client(), ctx.chat(), out.into_inner(), Some("✍️ *Nulis*")).await
}

async fn quote_card(ctx: &Ctx, as_sticker: bool) -> anyhow::Result<()> {
    // Teks dari argumen, atau pesan yang direply.
    let (name, text) = if !ctx.text.trim().is_empty() {
        (ctx.m.push_name.clone(), ctx.text.trim().to_string())
    } else if let Some(q) = &ctx.m.quoted {
        (q.sender.split('@').next().unwrap_or("User").to_string(), q.text.clone())
    } else {
        anyhow::bail!(
            "💬 Kirim teksnya: `{}qc <teks>` atau reply pesan teks.",
            ctx.used_prefix
        );
    };
    if text.trim().is_empty() || text.chars().count() > 500 {
        anyhow::bail!("teks kosong/kepanjangan (maks 500 karakter)");
    }
    let png = render_card(
        &format!("{name}\n\n{text}"),
        &CardStyle {
            bg: [17, 27, 33],
            fg: [233, 237, 239],
            width: 800,
            height: 600,
            center: false,
            bold: false,
            mono: false,
            max_font: 44.0,
        },
    )?;
    if as_sticker {
        setup::send_as_sticker(ctx.client(), ctx.chat(), png, "Quote", &name).await
    } else {
        setup::send_image(ctx.client(), ctx.chat(), png, Some("💬 *Quote*")).await
    }
}

async fn inspect_quoted(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.is_owner {
        anyhow::bail!("perintah ini khusus owner bot");
    }
    let Some(q) = &ctx.m.quoted else {
        anyhow::bail!("Reply pesan yang mau di-inspect.");
    };
    let info = json!({
        "mtype": q.mtype,
        "id": q.id,
        "sender": q.sender,
        "text": q.text,
        "is_animated": q.is_animated,
        "media_mimetype": setup::media_mimetype(&q.message),
        "chat": ctx.chat().to_string(),
        "mentioned_jid": ctx.m.mentioned_jid,
    });
    ctx.reply(format!(
        "🔍 *INSPECT*\n\n```json\n{}\n```",
        truncate_chars(&serde_json::to_string_pretty(&info).unwrap_or_default(), 3500)
    ))
    .await
}

/// Codepoint emoji untuk CDN twemoji/Noto: hex tanpa variation selector.
pub fn emoji_codepoints(text: &str) -> Vec<String> {
    text.chars()
        .filter(|c| *c as u32 >= 0x2000 && *c != '\u{fe0f}')
        .map(|c| format!("{:x}", c as u32))
        .collect()
}

fn first_emoji_cps(text: &str) -> anyhow::Result<Vec<String>> {
    // Ambil satu emoji (termasuk ZWJ sequence sederhana: berhenti di spasi).
    let token = text.trim().split_whitespace().next().unwrap_or("");
    let cps = emoji_codepoints(token);
    if cps.is_empty() {
        anyhow::bail!("Kirim emojinya. Contoh: `.emojitoimage 🔥`");
    }
    Ok(cps)
}

async fn emoji_image(ctx: &Ctx, animated: bool) -> anyhow::Result<()> {
    let text = need_text(ctx, "emojitoimage 🔥")?.to_string();
    let cps = first_emoji_cps(&text)?;
    if animated {
        // Noto animated emoji (fonts.gstatic.com, publik).
        let url = format!(
            "https://fonts.gstatic.com/s/e/notoemoji/latest/{}/512.gif",
            cps.join("_")
        );
        let bytes = scrape::download_bytes(&url, MAX_MEDIA)
            .await
            .map_err(|_| anyhow::anyhow!("emoji animasi tidak tersedia untuk emoji ini"))?;
        setup::send_as_sticker(ctx.client(), ctx.chat(), bytes, "Emoji", "Noto").await
    } else {
        let url = format!(
            "https://cdn.jsdelivr.net/gh/twitter/twemoji@14.0.2/assets/72x72/{}.png",
            cps.join("-")
        );
        let bytes = scrape::download_bytes(&url, MAX_MEDIA)
            .await
            .map_err(|_| anyhow::anyhow!("emoji tidak ditemukan di twemoji"))?;
        // Perbesar 512px agar tidak pecah.
        let img = image::load_from_memory(&bytes)
            .map_err(|_| anyhow::anyhow!("gambar emoji rusak"))?;
        let big = img.resize(512, 512, image::imageops::FilterType::Lanczos3);
        let mut out = Cursor::new(Vec::new());
        big.write_to(&mut out, image::ImageFormat::Png)?;
        setup::send_image(ctx.client(), ctx.chat(), out.into_inner(), Some("😀 *Emoji*")).await
    }
}

// --- Temp mail (guerrillamail, keyless, sesi per pengirim) ---

static TEMPMAIL: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);

fn tempmail_store() -> std::sync::MutexGuard<'static, Option<HashMap<String, (String, String)>>> {
    TEMPMAIL.lock().unwrap_or_else(|e| e.into_inner())
}

async fn guerrilla(params: &str, sid: Option<&str>) -> anyhow::Result<Value> {
    let client = scrape::http_client(30)?;
    let mut req = client
        .get(format!("https://api.guerrillamail.com/ajax.php?{params}"))
        .header("User-Agent", UA);
    if let Some(sid) = sid {
        req = req.header("Cookie", format!("PHPSESSID={sid}"));
    }
    let resp = req.send().await.map_err(|e| anyhow::anyhow!("guerrillamail tidak terjangkau: {e}"))?;
    if !resp.status().is_success() {
        anyhow::bail!("guerrillamail menjawab HTTP {}", resp.status().as_u16());
    }
    resp.json().await.map_err(|_| anyhow::anyhow!("respons guerrillamail tidak valid"))
}

async fn tempmail(ctx: &Ctx) -> anyhow::Result<()> {
    let key = format!("{}:{}", ctx.chat(), ctx.m.sender_number);
    let option = ctx.text.trim().to_lowercase();
    match option.as_str() {
        "create" | "buat" | "new" => {
            let v = guerrilla("f=get_email_address&lang=en", None).await?;
            let email = v["email_addr"].as_str().unwrap_or_default().to_string();
            let sid = v["sid_token"].as_str().unwrap_or_default().to_string();
            if email.is_empty() {
                anyhow::bail!("gagal membuat email sementara");
            }
            tempmail_store()
                .get_or_insert_with(HashMap::new)
                .insert(key, (email.clone(), sid));
            ctx.reply(format!(
                "📧 *TEMP MAIL*\n\n> Email kamu: *{email}*\n\nCek inbox: `{}tempmail inbox`\n_Email sementara, bisa hilang kapan saja._",
                ctx.used_prefix
            ))
            .await
        }
        "inbox" | "cek" | "check" => {
            let saved = tempmail_store()
                .as_ref()
                .and_then(|m| m.get(&key).cloned());
            let Some((email, sid)) = saved else {
                anyhow::bail!("belum punya email, buat dulu: `{}tempmail create`", ctx.used_prefix);
            };
            let v = guerrilla("f=check_email&seq=0", Some(&sid)).await?;
            let list = v["list"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                return ctx.reply(format!("📭 Inbox *{email}* masih kosong.")).await;
            }
            let mut out = format!("📬 *INBOX {email}*\n");
            for mail in list.iter().take(10) {
                out.push_str(&format!(
                    "\n> *Dari:* {}\n> *Subjek:* {}\n> {}\n",
                    mail["mail_from"].as_str().unwrap_or("-"),
                    mail["mail_subject"].as_str().unwrap_or("-"),
                    truncate_chars(mail["mail_excerpt"].as_str().unwrap_or(""), 200)
                ));
            }
            ctx.reply(truncate_chars(&out, 4000)).await
        }
        _ => {
            let saved = tempmail_store()
                .as_ref()
                .and_then(|m| m.get(&key).map(|(e, _)| e.clone()));
            ctx.reply(format!(
                "📧 *TEMP MAIL*\n\n> `{}tempmail create` — buat email baru\n> `{}tempmail inbox` — cek pesan masuk\n\n{}",
                ctx.used_prefix,
                ctx.used_prefix,
                saved
                    .map(|e| format!("> Email aktif: *{e}*"))
                    .unwrap_or_else(|| "> Belum punya email.".into())
            ))
            .await
        }
    }
}

async fn transkrip(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim();
    if text.starts_with("http") {
        let url = scrape::validate_public_url(text)
            .map_err(|e| anyhow::anyhow!(e))?
            .to_string();
        ctx.reply("⏳ Mengambil subtitle video...").await?;
        let subs = ytdlp_subs(&url).await?;
        if subs.is_empty() {
            anyhow::bail!("subtitle kosong");
        }
        return ctx
            .reply(format!("📝 *TRANSKRIP*\n\n{}", truncate_chars(&subs, 3800)))
            .await;
    }
    // STT audio lokal tidak tersedia (JS memakai Groq API key).
    anyhow::bail!(
        "transkrip audio/voice note butuh layanan STT (tidak ada yang keyless andal). \
         Untuk video, kirim linknya: `{}transkrip https://youtube.com/watch?v=…` (memakai subtitle)",
        ctx.used_prefix
    )
}

async fn tovn(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if !(mime.starts_with("audio/") || mime.starts_with("video/")) {
        anyhow::bail!("Reply audio/video dengan perintah ini.");
    }
    // send_audio mengonversi ke opus + ptt=true.
    setup::send_audio(ctx.client(), ctx.chat(), bytes, true).await
}

async fn ptv(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if !mime.starts_with("video/") {
        anyhow::bail!("Reply video dengan perintah ini.");
    }
    ctx.reply("⏳ Memotong video jadi persegi (PTV)...").await?;
    // whatsapp-rust 0.9 belum punya helper kirim PTV; hasil crop
    // persegi dikirim sebagai video biasa.
    let out = ffmpeg_pipe(
        &bytes,
        &[
            "-vf",
            "crop='min(iw,ih)':'min(iw,ih)',scale=480:480",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "23",
            "-c:a", "aac", "-movflags", "frag_keyframe+empty_moov", "-f", "mp4",
        ],
    )
    .await?;
    setup::send_video(
        ctx.client(),
        ctx.chat(),
        out,
        Some("⭕ *PTV* (video persegi; kirim PTV asli belum didukung library)"),
        false,
    )
    .await
}

async fn reminder(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "reminder 10m minum obat")?.to_string();
    let (first, rest) = text
        .split_once(char::is_whitespace)
        .ok_or_else(|| anyhow::anyhow!("Format: `{}reminder 10m <pesan>` (s/m/j/h)", ctx.used_prefix))?;
    let (num, unit) = first.split_at(first.len().saturating_sub(1));
    let amount: u64 = num.parse().map_err(|_| {
        anyhow::anyhow!("Format waktu tidak valid. Contoh: `{}reminder 10m minum obat`", ctx.used_prefix)
    })?;
    let secs = match unit {
        "s" | "d" => amount,
        "m" => amount * 60,
        "j" | "h" => amount * 3600,
        _ => anyhow::bail!("satuan waktu: s (detik), m (menit), j (jam)"),
    };
    if secs == 0 || secs > 24 * 3600 {
        anyhow::bail!("pengingat maks 24 jam");
    }
    let client = ctx.client().clone();
    let chat = ctx.chat().clone();
    let message = rest.trim().to_string();
    let who = ctx.m.push_name.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(secs)).await;
        let _ = setup::send_text(
            &client,
            &chat,
            &format!("⏰ *PENGINGAT* untuk {who}\n\n> {message}"),
        )
        .await;
    });
    ctx.reply(format!("⏰ Pengingat diatur {first} lagi: *{}*", rest.trim())).await
}

async fn cekidch(ctx: &Ctx) -> anyhow::Result<()> {
    let raw = need_text(ctx, "cekidch https://whatsapp.com/channel/xxxx")?.to_string();
    let id = raw
        .split("/channel/")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
        })
        .filter(|id| id.len() >= 10)
        .ok_or_else(|| anyhow::anyhow!("link channel WhatsApp tidak valid"))?;
    let mut name = String::new();
    if let Ok(html) = fetch_html(&format!("https://whatsapp.com/channel/{id}")).await {
        name = og_meta(&html, "title").unwrap_or_default();
    }
    ctx.reply(format!(
        "📢 *INFO CHANNEL*\n\n> Nama: {}\n> ID: `{id}`\n> Link: https://whatsapp.com/channel/{id}",
        if name.is_empty() { "-".into() } else { name }
    ))
    .await
}

async fn izen(ctx: &Ctx) -> anyhow::Result<()> {
    let url = need_url(ctx, "izen https://sfl.gl/xxxx")?;
    // Ikuti redirect (http_client memvalidasi tiap hop anti-SSRF)
    // dan laporkan URL tujuan akhir.
    let client = scrape::http_client(30)?;
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("gagal membuka link: {e}"))?;
    let final_url = resp.url().to_string();
    if final_url == url {
        ctx.reply(format!("🔗 Link tidak ber-redirect:\n> {url}")).await
    } else {
        ctx.reply(format!("🔗 *SKIPLINK*\n\n> Asli: {url}\n> Tujuan: {final_url}")).await
    }
}

async fn canlyrics(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "canlyrics judul lagu - artis")?.to_string();
    // lrclib.net publik tanpa key (sumber yang juga dipakai JS asli).
    let v = fetch_json(&format!(
        "https://lrclib.net/api/search?q={}",
        url_encode(&q)
    ))
    .await?;
    let results = v.as_array().cloned().unwrap_or_default();
    let first = results
        .first()
        .ok_or_else(|| anyhow::anyhow!("lirik tidak ditemukan untuk *{q}*"))?;
    let lyrics = first["plainLyrics"].as_str().unwrap_or_default();
    if lyrics.is_empty() {
        anyhow::bail!("lirik kosong untuk lagu ini");
    }
    ctx.reply(truncate_chars(
        &format!(
            "🎤 *{}* — {}\n\n{}",
            first["trackName"].as_str().unwrap_or("-"),
            first["artistName"].as_str().unwrap_or("-"),
            lyrics
        ),
        4000,
    ))
    .await
}

async fn ttselon(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "ttselon hello everyone")?.to_string();
    if text.chars().count() > 500 {
        anyhow::bail!("teks kepanjangan, maks 500 karakter");
    }
    // translate_tts keyless (en) + pitch-down ffmpeg ala suara berat.
    let mut mp3: Vec<u8> = Vec::new();
    for chunk in super::noapi_pack::tts_chunks(&text) {
        let bytes = fetch_bytes_capped(
            &format!(
                "https://translate.google.com/translate_tts?ie=UTF-8&client=tw-ob&tl=en&q={}",
                url_encode(&chunk)
            ),
            2 * 1024 * 1024,
            20,
        )
        .await
        .map_err(|_| anyhow::anyhow!("gagal mengambil suara dari server"))?;
        mp3.extend_from_slice(&bytes);
    }
    let out = ffmpeg_pipe(
        &mp3,
        &["-vn", "-af", "asetrate=44100*0.75,atempo=1.15", "-f", "mp3"],
    )
    .await?;
    setup::send_audio(ctx.client(), ctx.chat(), out, true).await
}

// ---------------------------------------------------------------------------
// Sticker
// ---------------------------------------------------------------------------

const ATTP_COLORS: &[[u8; 3]] = &[
    [255, 0, 0], [255, 127, 0], [255, 215, 0], [0, 200, 0],
    [0, 150, 255], [130, 0, 255], [255, 0, 200], [0, 220, 220],
];

async fn attp(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "attp teks stiker")?.to_string();
    if text.chars().count() > 100 {
        anyhow::bail!("teks kepanjangan, maks 100 karakter");
    }
    // Frame teks berwarna berganti -> WebP animasi lokal.
    let mut frames = Vec::new();
    for color in ATTP_COLORS {
        frames.push(render_card(
            &text,
            &CardStyle {
                bg: [255, 255, 255],
                fg: *color,
                width: 512,
                height: 512,
                center: true,
                bold: true,
                mono: false,
                max_font: 120.0,
            },
        )?);
    }
    let webp = frames_to_webp(&frames, 6).await?;
    setup::send_as_sticker(ctx.client(), ctx.chat(), webp, &text, "ATTP").await
}

async fn ttp(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "ttp teks stiker")?.to_string();
    if text.chars().count() > 100 {
        anyhow::bail!("teks kepanjangan, maks 100 karakter");
    }
    let color = ATTP_COLORS[rand_idx(ATTP_COLORS.len())];
    let png = render_card(
        &text,
        &CardStyle {
            bg: [255, 255, 255],
            fg: color,
            width: 512,
            height: 512,
            center: true,
            bold: true,
            mono: false,
            max_font: 120.0,
        },
    )?;
    setup::send_as_sticker(ctx.client(), ctx.chat(), png, &text, "TTP").await
}

async fn brat_color(ctx: &Ctx, bg: [u8; 3], fg: [u8; 3]) -> anyhow::Result<()> {
    let text = need_text(ctx, &format!("{} teks brat", ctx.command))?.to_string();
    if text.chars().count() > 250 {
        anyhow::bail!("karakter terbatas, maksimal 250");
    }
    let png = render_card(
        &text,
        &CardStyle {
            bg,
            fg,
            width: 512,
            height: 512,
            center: false,
            bold: true,
            mono: false,
            max_font: 150.0,
        },
    )?;
    let author = format!("asuma multi device - {}", ctx.m.push_name);
    setup::send_as_sticker(ctx.client(), ctx.chat(), png, &text, &author).await
}

async fn brat_vid(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "bratvid teks brat")?.to_string();
    if text.chars().count() > 250 {
        anyhow::bail!("karakter terbatas, maksimal 250");
    }
    // Animasi: teks muncul kata demi kata.
    let words: Vec<&str> = text.split_whitespace().collect();
    let steps = words.len().clamp(1, 12);
    let mut frames = Vec::new();
    for i in 1..=steps {
        let shown = words[..i.min(words.len())].join(" ");
        frames.push(render_card(
            &shown,
            &CardStyle {
                bg: [255, 255, 255],
                fg: [0, 0, 0],
                width: 512,
                height: 512,
                center: false,
                bold: true,
                mono: false,
                max_font: 150.0,
            },
        )?);
    }
    // Tahan frame terakhir lebih lama.
    if let Some(last) = frames.last().cloned() {
        frames.push(last.clone());
        frames.push(last);
    }
    let webp = frames_to_webp(&frames, 3).await?;
    let author = format!("asuma multi device - {}", ctx.m.push_name);
    setup::send_as_sticker(ctx.client(), ctx.chat(), webp, &text, &author).await
}

/// Tanggal rilis Emoji Kitchen yang dikenal (pola URL gstatic).
const EMOJI_KITCHEN_DATES: &[&str] = &[
    "20201001", "20210218", "20210521", "20210831", "20211115", "20220110",
    "20220406", "20220506", "20220815", "20220823", "20221101", "20230126",
    "20230202", "20230418", "20230803", "20231113", "20231128", "20231221",
    "20240119", "20240206", "20240227", "20240301", "20240530", "20240610",
    "20240829", "20240930", "20241021", "20241023", "20241112", "20241120",
    "20250108", "20250219", "20250320", "20250515",
];

async fn emojimix(ctx: &Ctx) -> anyhow::Result<()> {
    let text = need_text(ctx, "emojimix 😂🔥")?.to_string();
    let emojis: Vec<String> = text
        .chars()
        .filter(|c| (*c as u32) >= 0x2000 && *c != '\u{fe0f}')
        .map(|c| format!("u{:x}", c as u32))
        .collect();
    if emojis.len() < 2 {
        anyhow::bail!("Masukkan 2 emoji. Contoh: `{}emojimix 😂🔥`", ctx.used_prefix);
    }
    let (a, b) = (&emojis[0], &emojis[1]);
    // Google Emoji Kitchen CDN publik: coba tanggal rilis dikenal,
    // dua urutan kombinasi.
    for date in EMOJI_KITCHEN_DATES.iter().rev() {
        for (x, y) in [(a, b), (b, a)] {
            let url = format!(
                "https://www.gstatic.com/android/keyboard/emojikitchen/{date}/{x}/{x}_{y}.png"
            );
            if let Ok(bytes) = scrape::download_bytes(&url, 4 * 1024 * 1024).await {
                return setup::send_as_sticker(ctx.client(), ctx.chat(), bytes, "EmojiMix", "Google")
                    .await;
            }
        }
    }
    anyhow::bail!("kombinasi emoji ini tidak ada di Emoji Kitchen, coba pasangan lain")
}

/// Caption meme: bar hitam atas/bawah berisi teks.
fn meme_caption(img_bytes: &[u8], top: &str, bottom: &str) -> anyhow::Result<Vec<u8>> {
    let img = image::load_from_memory(img_bytes)
        .map_err(|_| anyhow::anyhow!("gambar tidak bisa dibaca"))?
        .resize(512, 512, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let bar = |text: &str| -> anyhow::Result<Option<image::RgbaImage>> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let png = render_card(
            text,
            &CardStyle {
                bg: [0, 0, 0],
                fg: [255, 255, 255],
                width: 512,
                height: 110,
                center: true,
                bold: true,
                mono: false,
                max_font: 44.0,
            },
        )?;
        Ok(Some(image::load_from_memory(&png)?.to_rgba8()))
    };
    let top_bar = bar(top)?;
    let bottom_bar = bar(bottom)?;
    let total_h = img.height()
        + top_bar.as_ref().map(|b| b.height()).unwrap_or(0)
        + bottom_bar.as_ref().map(|b| b.height()).unwrap_or(0);
    let mut canvas = image::RgbaImage::from_pixel(512, total_h, image::Rgba([0, 0, 0, 255]));
    let mut y = 0i64;
    if let Some(b) = &top_bar {
        image::imageops::overlay(&mut canvas, b, 0, y);
        y += b.height() as i64;
    }
    image::imageops::overlay(&mut canvas, &img, (512 - img.width() as i64) / 2, y);
    y += img.height() as i64;
    if let Some(b) = &bottom_bar {
        image::imageops::overlay(&mut canvas, b, 0, y);
    }
    let mut out = Cursor::new(Vec::new());
    canvas.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

fn parse_meme_text(text: &str) -> (String, String) {
    match text.split_once('|') {
        Some((top, bottom)) => (top.trim().to_string(), bottom.trim().to_string()),
        None => (String::new(), text.trim().to_string()),
    }
}

async fn smeme(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if !mime.starts_with("image/") {
        anyhow::bail!("Reply gambar + teks meme. Contoh: `{}smeme atas|bawah`", ctx.used_prefix);
    }
    let (top, bottom) = parse_meme_text(&ctx.text);
    if top.is_empty() && bottom.is_empty() {
        anyhow::bail!("Kasih teks memenya: `{}smeme teks atas|teks bawah`", ctx.used_prefix);
    }
    let png = meme_caption(&bytes, &top, &bottom)?;
    setup::send_as_sticker(ctx.client(), ctx.chat(), png, "Meme", &ctx.m.push_name).await
}

async fn smemevid(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if !mime.starts_with("video/") {
        anyhow::bail!("Reply video + teks meme. Contoh: `{}smemevid atas|bawah`", ctx.used_prefix);
    }
    let (top, bottom) = parse_meme_text(&ctx.text);
    if top.is_empty() && bottom.is_empty() {
        anyhow::bail!("Kasih teks memenya: `{}smemevid teks atas|teks bawah`", ctx.used_prefix);
    }
    let esc = |s: &str| {
        s.replace('\\', "\\\\")
            .replace(':', "\\:")
            .replace('\'', "\\'")
            .replace('%', "\\%")
    };
    let font = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf";
    let mut filters = vec!["scale=512:512:force_original_aspect_ratio=decrease".to_string()];
    if !top.is_empty() {
        filters.push(format!(
            "drawtext=fontfile={font}:text='{}':fontsize=36:fontcolor=white:borderw=3:bordercolor=black:x=(w-text_w)/2:y=16",
            esc(&top)
        ));
    }
    if !bottom.is_empty() {
        filters.push(format!(
            "drawtext=fontfile={font}:text='{}':fontsize=36:fontcolor=white:borderw=3:bordercolor=black:x=(w-text_w)/2:y=h-text_h-16",
            esc(&bottom)
        ));
    }
    let out = ffmpeg_pipe(
        &bytes,
        &[
            "-t", "6",
            "-vf", &filters.join(","),
            "-an", "-c:v", "libwebp", "-loop", "0", "-f", "webp",
        ],
    )
    .await?;
    setup::send_as_sticker(ctx.client(), ctx.chat(), out, "Meme", &ctx.m.push_name).await
}

async fn swm(ctx: &Ctx) -> anyhow::Result<()> {
    let (bytes, mime) = quoted_media(ctx).await?;
    if mime != "image/webp" {
        anyhow::bail!("Reply stiker yang mau diganti packname/author-nya.");
    }
    let (pack, author) = match ctx.text.split_once('|') {
        Some((p, a)) => (p.trim().to_string(), a.trim().to_string()),
        None if !ctx.text.trim().is_empty() => (ctx.text.trim().to_string(), ctx.m.push_name.clone()),
        None => anyhow::bail!(
            "Format: `{}swm <packname>|<author>` (reply stiker)",
            ctx.used_prefix
        ),
    };
    // send_as_sticker menulis ulang EXIF pack/author (lib/exif.rs).
    setup::send_as_sticker(ctx.client(), ctx.chat(), bytes, &pack, &author).await
}

/// .sa — stiker bersuara NATIVE WhatsApp (audioStickerMessage):
/// - reply video: frame video jadi stiker animasi + audio video itu
///   sendiri (atau `.sa <query>` buat ganti suaranya dari MyInstants)
/// - reply stiker animasi/GIF/gambar + `.sa <query>`: visual itu +
///   suara MyInstants
/// - reply audio saja: tidak bisa, butuh visualnya
async fn sticker_audio(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_string();
    let (bytes, mime) = quoted_media(ctx).await.map_err(|_| {
        anyhow::anyhow!(
            "Reply video/stiker/gambar dengan `{}sa` (video pakai suaranya sendiri; stiker/gambar tambah nama suara, mis. `{}sa bruh`).",
            ctx.used_prefix, ctx.used_prefix
        )
    })?;
    if mime.starts_with("audio/") {
        anyhow::bail!(
            "Itu cuma audio, stiker bersuara butuh visualnya. Reply video/stiker/gambar dengan `{}sa{}`.",
            ctx.used_prefix,
            if query.is_empty() { " bruh".to_string() } else { format!(" {query}") }
        );
    }
    let visual = mime.starts_with("video/")
        || mime.starts_with("image/")
        || mime == "image/webp"
        || mime == "image/gif";
    if !visual {
        anyhow::bail!("Reply video/stiker animasi/GIF/gambar dengan perintah ini.");
    }
    let _ = ctx.m.react("⏳").await;

    // Sumber suara: query MyInstants, atau audio bawaan video.
    let audio_bytes = if !query.is_empty() {
        let (title, mp3) =
            crate::plugins::extra::sound_pack::fetch_sound(&query).await?;
        let _ = title;
        mp3
    } else if mime.starts_with("video/") {
        bytes.clone()
    } else {
        anyhow::bail!(
            "Stiker/gambar tidak punya suara bawaan. Tambah nama suara: `{}sa bruh`",
            ctx.used_prefix
        );
    };

    let (webp, opus) = tokio::try_join!(
        crate::core::media::sound_sticker_webp(bytes),
        crate::core::media::sound_sticker_opus(audio_bytes),
    )?;
    let (opus, seconds, waveform) = opus;
    setup::send_audio_sticker(
        ctx.client(),
        ctx.chat(),
        webp,
        opus,
        seconds,
        waveform,
        "Sound Sticker",
        &ctx.m.push_name,
    )
    .await
}

async fn search_linesticker(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "linesticker kata kunci")?.to_string();
    let html = fetch_html(&format!(
        "https://store.line.me/search/en?q={}",
        url_encode(&q)
    ))
    .await?;
    let links = parse_links(&html, "https://store.line.me", "/stickershop/product/")
        .into_iter()
        .take(8)
        .collect::<Vec<_>>();
    if links.is_empty() {
        // Cadangan pencarian web.
        return search_site(ctx, "store.line.me/stickershop", "💚 *LINE STICKER*").await;
    }
    let mut out = format!("💚 *LINE STICKER*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url)) in links.iter().enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 80), url));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

async fn search_stickerpack(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "stickerpack kata kunci")?.to_string();
    let html = fetch_html(&format!(
        "https://getstickerpack.com/stickers?query={}",
        url_encode(&q)
    ))
    .await?;
    let links = parse_links(&html, "https://getstickerpack.com", "getstickerpack.com/")
        .into_iter()
        .filter(|(_, u)| !u.contains("query="))
        .take(8)
        .collect::<Vec<_>>();
    if links.is_empty() {
        return search_site(ctx, "getstickerpack.com", "🎨 *STICKER PACK*").await;
    }
    let mut out = format!("🎨 *STICKER PACK*\n\n> Pencarian: *{q}*\n");
    for (i, (title, url)) in links.iter().enumerate() {
        out.push_str(&format!("\n{}. *{}*\n{}", i + 1, truncate_chars(title, 80), url));
    }
    ctx.reply(truncate_chars(&out, 4000)).await
}

/// URL gambar hasil pencarian Pinterest (pola info_pack .pin).
async fn pinterest_images(query: &str) -> anyhow::Result<Vec<String>> {
    let html = fetch_html(&format!(
        "https://id.pinterest.com/search/pins/?q={}",
        url_encode(query)
    ))
    .await?;
    let mut images: Vec<String> = find_urls(&html.replace("\\u002F", "/"))
        .into_iter()
        .filter(|u| u.contains("i.pinimg.com") && (u.ends_with(".jpg") || u.ends_with(".png")))
        .collect();
    images.dedup();
    Ok(images)
}

async fn pinpack(ctx: &Ctx) -> anyhow::Result<()> {
    let q = need_text(ctx, "pinpack kata kunci")?.to_string();
    ctx.reply("⏳ Mencari stiker Pinterest...").await?;
    let images = pinterest_images(&q).await?;
    if images.is_empty() {
        anyhow::bail!("tidak ditemukan gambar Pinterest untuk *{q}*");
    }
    let start = rand_idx(images.len());
    let mut sent = 0;
    for i in 0..images.len().min(10) {
        if sent >= 5 {
            break;
        }
        let url = &images[(start + i) % images.len()];
        if let Ok(bytes) = scrape::download_bytes(url, MAX_MEDIA).await {
            if setup::send_as_sticker(ctx.client(), ctx.chat(), bytes, &q, "Pinterest")
                .await
                .is_ok()
            {
                sent += 1;
            }
        }
    }
    if sent == 0 {
        anyhow::bail!("gagal mengunduh gambar Pinterest");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Random
// ---------------------------------------------------------------------------

async fn random_anime(ctx: &Ctx, kind: &str) -> anyhow::Result<()> {
    // waifu.pics publik tanpa key (tipe sama dengan JS asli).
    let v = fetch_json(&format!("https://api.waifu.pics/sfw/{kind}")).await?;
    let url = v["url"].as_str().unwrap_or_default();
    if url.is_empty() {
        anyhow::bail!("gambar {kind} tidak tersedia");
    }
    if url.ends_with(".gif") {
        let bytes = scrape::download_bytes(url, MAX_MEDIA).await?;
        return setup::send_video(
            ctx.client(),
            ctx.chat(),
            bytes,
            Some(&format!("🌸 *{}*", kind.to_uppercase())),
            true,
        )
        .await;
    }
    send_image_url(ctx, url, &format!("🌸 *{}*", kind.to_uppercase())).await
}

async fn random_meme(ctx: &Ctx) -> anyhow::Result<()> {
    ctx.reply("⏳ Mencari meme...").await?;
    // Scrape halaman utama lahelu.com, ambil gambar postingan acak.
    let html = fetch_html("https://lahelu.com/").await?;
    let mut images: Vec<String> = find_urls(&html.replace("\\u002F", "/"))
        .into_iter()
        .filter(|u| {
            (u.ends_with(".jpg") || u.ends_with(".png") || u.ends_with(".webp"))
                && !u.contains("logo")
                && !u.contains("avatar")
                && !u.contains("icon")
        })
        .collect();
    images.dedup();
    if images.is_empty() {
        if let Some(og) = og_meta(&html, "image") {
            return send_image_url(ctx, &og, "🤣 *MEME*").await;
        }
        anyhow::bail!("meme tidak ditemukan (lahelu mungkin mengubah halaman)");
    }
    let pick = &images[rand_idx(images.len())];
    send_image_url(ctx, pick, "🤣 *MEME INDONESIA*").await
}

async fn ppcouple(ctx: &Ctx) -> anyhow::Result<()> {
    ctx.reply("⏳ Mencari PP couple...").await?;
    let images = pinterest_images("pp couple aesthetic").await?;
    if images.len() < 2 {
        anyhow::bail!("PP couple tidak ditemukan");
    }
    let start = rand_idx(images.len() - 1);
    send_image_url(ctx, &images[start], "💑 *PP COUPLE 1/2*").await?;
    send_image_url(ctx, &images[start + 1], "💑 *PP COUPLE 2/2*").await
}

const QUOTES: &[&str] = &[
    "Hidup itu seperti naik sepeda. Untuk menjaga keseimbangan, kamu harus terus bergerak. — Albert Einstein",
    "Jangan menunggu waktu yang tepat. Waktu tidak akan pernah tepat. — Napoleon Hill",
    "Kesuksesan adalah kemampuan berpindah dari kegagalan ke kegagalan tanpa kehilangan semangat. — Winston Churchill",
    "Satu-satunya cara melakukan pekerjaan hebat adalah mencintai apa yang kamu lakukan. — Steve Jobs",
    "Masa depan adalah milik mereka yang percaya pada keindahan mimpi mereka. — Eleanor Roosevelt",
    "Jangan bandingkan awalmu dengan pertengahan orang lain. — Jon Acuff",
    "Disiplin adalah jembatan antara tujuan dan pencapaian. — Jim Rohn",
    "Kamu tidak harus hebat untuk memulai, tapi kamu harus memulai untuk menjadi hebat. — Zig Ziglar",
];

async fn quotes_image(ctx: &Ctx) -> anyhow::Result<()> {
    let quote = if ctx.text.trim().is_empty() {
        QUOTES[rand_idx(QUOTES.len())].to_string()
    } else {
        ctx.text.trim().to_string()
    };
    let palettes: [([u8; 3], [u8; 3]); 4] = [
        ([24, 24, 38], [240, 240, 230]),
        ([38, 24, 24], [245, 235, 220]),
        ([18, 38, 32], [230, 245, 235]),
        ([245, 240, 225], [40, 35, 30]),
    ];
    let (bg, fg) = palettes[rand_idx(palettes.len())];
    let png = render_card(
        &quote,
        &CardStyle {
            bg,
            fg,
            width: 1000,
            height: 1000,
            center: true,
            bold: false,
            mono: false,
            max_font: 54.0,
        },
    )?;
    setup::send_image(ctx.client(), ctx.chat(), png, Some("💬 *Quotes*")).await
}

async fn ba_random(ctx: &Ctx) -> anyhow::Result<()> {
    ctx.reply("⏳ Mengambil karakter Blue Archive...").await?;
    // Halaman acak wiki Blue Archive -> og:image + judul.
    let client = scrape::http_client(30)?;
    let resp = client
        .get("https://bluearchive.wiki/wiki/Special:Random")
        .header("User-Agent", UA)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("wiki tidak terjangkau: {e}"))?;
    let final_url = resp.url().to_string();
    let bytes = resp.bytes().await.unwrap_or_default();
    let html = String::from_utf8_lossy(&bytes);
    let title = og_meta(&html, "title").unwrap_or_else(|| "Blue Archive".into());
    let caption = format!("🎓 *BLUE ARCHIVE*\n\n> {title}\n> {final_url}");
    match og_meta(&html, "image") {
        Some(img) if send_image_url(ctx, &img, &caption).await.is_ok() => Ok(()),
        _ => ctx.reply(caption).await,
    }
}

// ---------------------------------------------------------------------------
// AudioFX (filter sama persis dengan convert/audiofx.js)
// ---------------------------------------------------------------------------

pub fn audio_effect(name: &str) -> Option<&'static str> {
    Some(match name {
        "bass" => "bass=g=20:f=110:w=0.6",
        "blown" => "acrusher=level_in=4:level_out=5:bits=8:mode=log:aa=1",
        "deep" => "asetrate=44100*0.7,atempo=1.3",
        "earrape" => "volume=10,bass=g=30:f=80:w=0.6,acrusher=level_in=8:level_out=12:bits=4:mode=log:aa=1",
        "echo" => "aecho=0.8:0.88:60:0.4",
        "fast" => "atempo=1.5",
        "fat" => "bass=g=15:f=60:w=0.8,lowpass=f=3000,volume=1.5",
        "nightcore" => "asetrate=44100*1.25,atempo=0.9",
        "reverse" => "areverse",
        "robot" => "afftfilt=real='hypot(re,im)*sin(0)':imag='hypot(re,im)*cos(0)':win_size=512:overlap=0.75",
        "slow" => "atempo=0.8,asetrate=44100*0.9",
        "smooth" => "lowpass=f=4000,bass=g=3:f=100,treble=g=-2:f=3000,aecho=0.8:0.88:60:0.4",
        "tupai" => "asetrate=44100*1.5,atempo=0.8",
        "superfast" => "atempo=2.0",
        "superslow" => "atempo=0.5",
        "tremolo" => "tremolo=f=8:d=0.7",
        "vibrato" => "vibrato=f=7:d=0.5",
        "phone" => "highpass=f=300,lowpass=f=3400,volume=1.5",
        "cave" => "aecho=0.8:0.9:500:0.3,aecho=0.8:0.9:1000:0.2",
        "radio" => "highpass=f=300,lowpass=f=3000,acrusher=level_in=2:level_out=3:bits=12:mode=log:aa=1",
        "demon" => "asetrate=44100*0.5,atempo=1.5,aecho=0.8:0.88:200:0.5",
        "underwater" => "lowpass=f=500,tremolo=f=2:d=0.4",
        "concert" => "aecho=0.8:0.88:40:0.4,aecho=0.8:0.88:80:0.3,treble=g=3:f=4000",
        "8bit" => "acrusher=level_in=3:level_out=4:bits=4:mode=log:aa=0,aresample=8000",
        "helium" => "asetrate=44100*2.0,atempo=0.6",
        _ => return None,
    })
}

async fn audiofx(ctx: &Ctx, effect: Option<&str>) -> anyhow::Result<()> {
    let name = match effect {
        Some(e) => e.to_string(),
        None => ctx.text.trim().to_lowercase(),
    };
    let Some(filter) = audio_effect(&name) else {
        anyhow::bail!(
            "🎚️ *AUDIOFX*\n\nReply audio/video dengan nama efek:\n> bass, blown, deep, earrape, echo, fast, fat, nightcore, reverse, robot, slow, smooth, tupai, superfast, superslow, tremolo, vibrato, phone, cave, radio, demon, underwater, concert, 8bit, helium\n\nContoh: `{}nightcore` (reply lagu)",
            ctx.used_prefix
        );
    };
    let (bytes, mime) = quoted_media(ctx).await?;
    if !(mime.starts_with("audio/") || mime.starts_with("video/")) {
        anyhow::bail!("Reply audio/video dengan perintah ini.");
    }
    ctx.reply(format!("⏳ Menerapkan efek {name}...")).await?;
    let out = ffmpeg_pipe(&bytes, &["-vn", "-af", filter, "-f", "mp3"]).await?;
    setup::send_audio(ctx.client(), ctx.chat(), out, false).await
}

// ---------------------------------------------------------------------------
// Tests (parser fixture + logika lokal; tanpa jaringan)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converter_satuan() {
        assert_eq!(convert_unit("10 km ke mil").unwrap(), "🔄 10 km = *6.213712 mil*");
        assert_eq!(convert_unit("100 cm ke m").unwrap(), "🔄 100 cm = *1 m*");
        assert_eq!(convert_unit("1 kg ke gram").unwrap(), "🔄 1 kg = *1000 gram*");
        assert_eq!(convert_unit("100 c ke f").unwrap(), "🔄 100 c = *212 f*");
        assert_eq!(convert_unit("32 f ke c").unwrap(), "🔄 32 f = *0 c*");
        assert!(convert_unit("5 km ke kg").unwrap().contains("tidak bisa"));
        assert!(convert_unit("mp3").is_none());
        assert!(convert_unit("halo dunia").is_none());
    }

    #[test]
    fn kalender_dan_pasaran() {
        // 17 Agustus 1945 = Jumat Legi (patokan).
        assert_eq!(pasaran(1945, 8, 17), "Legi");
        assert_eq!(DAYS_ID[weekday(days_from_civil(1945, 8, 17))], "Jumat");
        // 1 Januari 2026 = Kamis.
        assert_eq!(DAYS_ID[weekday(days_from_civil(2026, 1, 1))], "Kamis");
        // Roundtrip sipil.
        for (y, m, d) in [(2026, 12, 20), (2000, 2, 29), (1945, 8, 17)] {
            assert_eq!(civil_from_days(days_from_civil(y, m, d)), (y, m, d));
        }
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2024, 2), 29);
        let cal = calendar_text(2026, 12, Some(20));
        assert!(cal.contains("KALENDER Desember 2026"));
        assert!(cal.contains("[20]"));
        assert!(cal.contains("Hijriah:"));
        // 20 Desember 2026 ~ 10 Rajab 1448 H (aritmetik, ±1 hari).
        let (hy, hm, hd) = hijri(2026, 12, 20);
        assert_eq!((hy, hm), (1448, 7));
        assert!((9..=11).contains(&hd), "hari hijriah {hd}");
    }

    #[test]
    fn phising_heuristik() {
        let (score, reasons) = phising_score("https://www.google.com/search");
        assert!(score < 25, "google resmi skor {score}: {reasons:?}");
        let (score, _) = phising_score("http://whatsapp-login-gratis.xyz/verifikasi-otp");
        assert!(score >= 50, "phising jelas skor {score}");
        let (score, _) = phising_score("https://192.168.1.1/login");
        assert!(score >= 25, "IP mentah skor {score}");
        let (score, _) = phising_score("https://dana.id/");
        assert!(score < 25, "dana resmi skor {score}");
        let (score, _) = phising_score("https://xn--whatsapp-9we.com/");
        assert!(score >= 25, "punycode skor {score}");
    }

    #[test]
    fn parser_ddg_dan_links() {
        let html = r##"<a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fhalo&rut=x">Judul <b>Halo</b></a>
        <a class="result__snippet" href="#">Cuplikan &amp; isi</a>"##;
        let results = parse_ddg(html);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, "Judul Halo");
        assert_eq!(results[0].1, "https://example.com/halo");
        assert!(results[0].2.contains("Cuplikan & isi"));

        let html = r#"<a href="/xiaomi_redmi_note_13-123.php">Xiaomi Redmi Note 13</a>
        <a href="https://www.gsmarena.com/samsung_galaxy_a55-456.php">Samsung Galaxy A55</a>"#;
        let links = parse_links(html, "https://www.gsmarena.com", "gsmarena.com");
        // Link relatif tanpa host tidak mengandung gsmarena.com di href
        // mentah, tapi setelah absolut mengandung; keduanya lolos filter
        // karena must_contain dicek pada URL absolut.
        assert_eq!(links.len(), 2);
        assert_eq!(links[1].0, "Samsung Galaxy A55");
    }

    #[test]
    fn parser_gsmarena_specs() {
        let html = r##"<table><tr><td class="ttl"><a href="#">Size</a></td>
        <td class="nfo">6.67 inches</td></tr>
        <tr><td class="ttl">Chipset</td><td class="nfo">Dimensity 6080</td></tr></table>"##;
        let specs = parse_gsmarena_specs(html);
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0], ("Size".into(), "6.67 inches".into()));
        assert_eq!(specs[1].1, "Dimensity 6080");
    }

    #[test]
    fn parser_vtt_dan_html() {
        let vtt = "WEBVTT\nKind: captions\n\n00:00:01.000 --> 00:00:03.000\nHalo <b>dunia</b>\n\n00:00:03.000 --> 00:00:05.000\nHalo dunia\n\n00:00:05.000 --> 00:00:07.000\nBaris kedua &amp; terakhir\n";
        assert_eq!(parse_vtt(vtt), "Halo dunia Baris kedua & terakhir");
        assert_eq!(
            html_to_text("<p>Halo&nbsp;<b>dunia</b></p><script>jahat()</script>"),
            "Halo dunia"
        );
        assert_eq!(decode_entities("a &amp; b &#8212; c"), "a & b — c");
    }

    #[test]
    fn parser_url_lainnya() {
        assert_eq!(
            pixeldrain_id("https://pixeldrain.com/u/AbC123xY").as_deref(),
            Some("AbC123xY")
        );
        assert_eq!(pixeldrain_id("https://example.com/"), None);
        assert_eq!(
            parse_github_repo("https://github.com/renzydafirenze-gif/asuma-bot-rust"),
            Some(("renzydafirenze-gif".into(), "asuma-bot-rust".into(), None))
        );
        assert_eq!(
            parse_github_repo("owner/repo/tree/dev"),
            Some(("owner".into(), "repo".into(), Some("dev".into())))
        );
        assert_eq!(parse_github_repo("https://github.com/"), None);
        assert_eq!(emoji_codepoints("🔥"), vec!["1f525".to_string()]);
        assert_eq!(format_rupiah(1_250_000), "1.250.000");
        assert_eq!(format_rupiah(-500), "-500");
        assert!(audio_effect("nightcore").is_some());
        assert!(audio_effect("tidakada").is_none());
        assert_eq!(url_encode("a b&c"), "a%20b%26c");
        assert_eq!(url_decode("a%20b%26c"), "a b&c");
    }

    #[test]
    fn commands_unik_dan_menu_ada() {
        let mut seen = std::collections::HashSet::new();
        for cmd in COMMANDS {
            assert!(seen.insert(cmd), "command duplikat: {cmd}");
        }
        assert!(COMMANDS.len() > 200, "breadth: {}", COMMANDS.len());
        assert!(MENU.contains(".aio") && MENU.contains(".attp"));
        // Nama yang sengaja tidak dibuat.
        for banned in ["loli", "nikparser", "spamngl", "sendngl", "terabox", "shopeedl"] {
            assert!(!COMMANDS.contains(&banned), "{banned} tidak boleh ada");
        }
    }

    #[test]
    fn render_card_png_valid() {
        if load_font(true, false).is_err() {
            return;
        }
        let png = render_card(
            "brat",
            &CardStyle {
                bg: [138, 206, 0],
                fg: [0, 0, 0],
                width: 512,
                height: 512,
                center: false,
                bold: true,
                mono: false,
                max_font: 150.0,
            },
        )
        .unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!((img.width(), img.height()), (512, 512));
    }
}
