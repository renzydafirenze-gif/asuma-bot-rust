//! .igdl — Instagram via halaman embed publik (best-effort, tanpa login).
//! Instagram sering memblokir scraping; kegagalan dilaporkan jujur.

use std::time::Duration;

use crate::core::media::get_buffer;
use crate::lib::handle::Ctx;
use crate::lib::setup;

/// Ambil shortcode dari URL /p/<code>/, /reel/<code>/, /tv/<code>/.
pub fn ig_shortcode(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    if !lower.contains("instagram.com/") {
        return None;
    }
    for marker in ["/p/", "/reel/", "/reels/", "/tv/"] {
        if let Some(pos) = lower.find(marker) {
            let rest = &url[pos + marker.len()..];
            let code: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if code.len() >= 5 {
                return Some(code);
            }
        }
    }
    None
}

/// Ekstrak URL media dari HTML embed: cari "video_url" lalu display_url /
/// og:image. URL di HTML ter-escape (\u0026, \/), dibersihkan di sini.
pub fn extract_media_url(html: &str) -> Option<(String, bool)> {
    for (key, is_video) in [
        ("\"video_url\":\"", true),
        ("\"display_url\":\"", false),
        ("property=\"og:video\" content=\"", true),
        ("property=\"og:image\" content=\"", false),
    ] {
        if let Some(pos) = html.find(key) {
            let rest = &html[pos + key.len()..];
            let end = rest.find('"').unwrap_or(rest.len());
            let raw = &rest[..end];
            let url = raw
                .replace("\\u0026", "&")
                .replace("\\/", "/")
                .replace("&amp;", "&");
            if url.starts_with("http") {
                return Some((url, is_video));
            }
        }
    }
    None
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(code) = ig_shortcode(&ctx.text) else {
        return ctx
            .reply(format!(
                "📌 Contoh: {}igdl https://www.instagram.com/reel/xxxxxxx/",
                ctx.used_prefix
            ))
            .await;
    };
    ctx.reply("⏳ Mengambil media Instagram...").await?;
    let embed_url = format!("https://www.instagram.com/p/{code}/embed/captioned/");
    let resp = ctx
        .state
        .http
        .get(&embed_url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120.0 Safari/537.36",
        )
        .timeout(Duration::from_secs(30))
        .send()
        .await;
    let html = match resp {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => String::new(),
    };
    let Some((media_url, is_video)) = extract_media_url(&html) else {
        return ctx
            .reply(
                "❌ Gagal mengambil media Instagram. Postingan mungkin privat, \
                 atau Instagram sedang memblokir akses tanpa login. Coba link lain / lagi nanti.",
            )
            .await;
    };
    match get_buffer(&ctx.state.http, &media_url).await {
        Ok(bytes) if !bytes.is_empty() => {
            if is_video {
                setup::send_video(
                    ctx.client(),
                    ctx.chat(),
                    bytes,
                    Some("📸 *Instagram*"),
                    false,
                )
                .await
            } else {
                setup::send_image(ctx.client(), ctx.chat(), bytes, Some("📸 *Instagram*")).await
            }
        }
        _ => ctx.reply("❌ Media ditemukan tapi gagal diunduh.").await,
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_media_url, ig_shortcode};

    #[test]
    fn shortcode_dari_url() {
        assert_eq!(
            ig_shortcode("https://www.instagram.com/reel/CxYz123_ab/?igsh=x").as_deref(),
            Some("CxYz123_ab")
        );
        assert_eq!(
            ig_shortcode("https://instagram.com/p/ABC12345/").as_deref(),
            Some("ABC12345")
        );
        assert_eq!(ig_shortcode("https://example.com/p/ABC12345/"), None);
    }

    #[test]
    fn ekstrak_video_url_terescape() {
        let html = r#"{"video_url":"https:\/\/scontent.cdninstagram.com\/v.mp4?x=1\u0026y=2","display_url":"https://x/img.jpg"}"#;
        let (url, is_video) = extract_media_url(html).unwrap();
        assert!(is_video);
        assert_eq!(url, "https://scontent.cdninstagram.com/v.mp4?x=1&y=2");
    }
}
