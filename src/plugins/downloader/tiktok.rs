use std::time::Duration;

use crate::core::media::get_buffer;
use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.args.join(" ");
    if text.trim().is_empty() {
        return ctx
            .reply(format!(
                "Example: {}{} https://www.tiktok.com/@username/video/123456789 ",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    if !text.contains("tiktok.com") {
        return ctx.reply("Url Tidak Mengandung Link TikTok!").await;
    }

    // config.fetchApi('/v1/downloader/tiktok') dengan retry 3x jeda 2 detik.
    let mut data: Option<serde_json::Value> = None;
    for attempt in 0..3 {
        let resp = ctx
            .state
            .http
            .get(format!("{}/v1/downloader/tiktok", ctx.state.config.api_base))
            .query(&[("url", text.as_str())])
            .timeout(Duration::from_secs(100))
            .send()
            .await;
        if let Ok(r) = resp {
            if let Ok(v) = r.json::<serde_json::Value>().await {
                if let Some(d) = v.pointer("/result/data") {
                    data = Some(d.clone());
                    break;
                }
            }
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
    let Some(data) = data else {
        return ctx
            .reply("❌ Gagal mengambil data TikTok setelah 3x percobaan. Coba lagi nanti.")
            .await;
    };

    let author_nick = data
        .pointer("/author/nickname")
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let author_id = data
        .pointer("/author/unique_id")
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("-");
    let num = |key: &str| {
        data.get(key)
            .map(|v| match v {
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::String(s) => s.clone(),
                _ => "-".into(),
            })
            .unwrap_or_else(|| "-".into())
    };

    let images: Vec<String> = data
        .get("images")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .take(50)
                .collect()
        })
        .unwrap_or_default();

    if !images.is_empty() {
        // JS: carousel interaktif. Rust: kirim foto berurutan, caption di foto pertama.
        let total = images.len();
        for (i, url) in images.iter().enumerate() {
            if let Ok(bytes) = get_buffer(&ctx.state.http, url).await {
                let caption = if i == 0 {
                    Some(format!(
                        "📸 *TikTok Foto*\n\n*👤 Author:* {author_nick} (@{author_id})\n*🎬 Judul:* {title}\n*❤️ Likes:* {}\n*💬 Comments:* {}\n\nFoto {}/{total}",
                        num("digg_count"),
                        num("comment_count"),
                        i + 1
                    ))
                } else {
                    None
                };
                let _ = setup::send_image(
                    ctx.client(),
                    ctx.chat(),
                    bytes,
                    caption.as_deref(),
                )
                .await;
            }
        }
    } else if let Some(play) = data.get("play").and_then(|v| v.as_str()) {
        let caption = format!(
            "🎵 *TikTok Video*\n\n*👤Author:* {author_nick} (@{author_id})\n*🎬Judul:* {title}\n*📊Views:* {}\n*❤️Likes:* {}\n*💬Comments:* {}\n*🔁Share:* {}",
            num("play_count"),
            num("digg_count"),
            num("comment_count"),
            num("share_count")
        );
        let bytes = get_buffer(&ctx.state.http, play).await?;
        setup::send_video(ctx.client(), ctx.chat(), bytes, Some(&caption), false).await?;
    }

    // Audio musik sebagai voice note.
    if let Some(music) = data
        .pointer("/music_info/play")
        .and_then(|v| v.as_str())
        .or_else(|| data.get("music").and_then(|v| v.as_str()))
    {
        if let Ok(bytes) = get_buffer(&ctx.state.http, music).await {
            let _ = setup::send_audio(ctx.client(), ctx.chat(), bytes, true).await;
        }
    }
    Ok(())
}
