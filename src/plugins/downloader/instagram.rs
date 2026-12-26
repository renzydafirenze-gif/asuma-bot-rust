//! .ig/.igdl/.instagramdl — Instagram publik tanpa login, berlapis:
//! 1. oginstagram (og:video/og:image), 2. mirror InstaFix
//!    (ee/uuinstagram), 3. yt-dlp subprocess (carousel juga).
//!
//! Halaman embed instagram.com TIDAK dipakai lagi: isinya sekarang
//! app shell JS tanpa video_url/display_url sama sekali
//! (terverifikasi live 2026-12-20: 622 KB HTML, nol URL media) —
//! itu sebab .ig selalu gagal. oginstagram terverifikasi live hari
//! yang sama mengembalikan MP4 asli (magic ftyp) untuk reel publik.
//! Mirror InstaFix kadang me-redirect video ke cover JPG, jadi
//! hasil unduhan selalu dicek magic byte-nya; yang tidak cocok
//! dianggap gagal dan lanjut ke lapisan berikutnya, bukan dikirim
//! sebagai video palsu.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::lib::handle::Ctx;
use crate::lib::{scrape, setup};

const MAX_BYTES: usize = 64 * 1024 * 1024;
const DISCORD_UA: &str =
    "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)";
/// Layanan embed-fixer publik (tanpa API key), urutan = keandalan
/// terverifikasi 2026-12-20. ddinstagram/vxinstagram sudah mati.
const FIXERS: &[&str] = &["oginstagram.com", "eeinstagram.com", "uuinstagram.com"];

/// Target IG dari teks: (jenis, shortcode). Jenis dinormalisasi ke
/// "reel" atau "p" (tv ikut "p"). Host harus instagram.com /
/// subdomainnya / instagr.am / domain fixer yang dikenal — bukan
/// sekadar mengandung teks "instagram.com".
pub fn ig_target(text: &str) -> Option<(String, String)> {
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')'));
        let lower = token.to_lowercase();
        let rest = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
            .unwrap_or(&lower);
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let host = &rest[..host_end];
        let host_ok = host == "instagram.com"
            || host.ends_with(".instagram.com")
            || host == "instagr.am"
            || FIXERS.contains(&host);
        if !host_ok {
            continue;
        }
        let path = &rest[host_end..];
        // Shortcode case-sensitive: ambil dari token asli, bukan
        // versi lowercase (offset sama untuk URL ASCII).
        let orig_rest = if token.is_ascii() {
            &token[token.len() - rest.len()..]
        } else {
            rest
        };
        let orig_path = &orig_rest[host_end..];
        for (marker, kind) in [
            ("/reel/", "reel"),
            ("/reels/", "reel"),
            ("/p/", "p"),
            ("/tv/", "p"),
        ] {
            if let Some(pos) = path.find(marker) {
                let code: String = orig_path[pos + marker.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if code.len() >= 5 {
                    return Some((kind.to_string(), code));
                }
            }
        }
    }
    None
}

/// Shortcode saja (kompatibilitas pemanggil lama).
pub fn ig_shortcode(url: &str) -> Option<String> {
    ig_target(url).map(|(_, code)| code)
}

/// Link /share/... dari aplikasi: tokennya bukan shortcode, harus
/// diikuti redirect-nya sampai URL kanonis /reel/<code>/.
fn ig_share_url(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')'));
        let lower = token.to_lowercase();
        let candidate = if lower.starts_with("http") {
            token.to_string()
        } else {
            format!("https://{token}")
        };
        // Host harus persis instagram.com (substring bisa SSRF:
        // http://127.0.0.1/instagram.com/share/).
        if let Ok(u) = reqwest::Url::parse(&candidate) {
            let host_ok = matches!(
                u.host_str(),
                Some("instagram.com") | Some("www.instagram.com")
            );
            if host_ok && u.path().starts_with("/share/") {
                return Some(candidate);
            }
        }
    }
    None
}

fn unescape_url(raw: &str) -> String {
    raw.replace("\\u0026", "&")
        .replace("\\/", "/")
        .replace("&amp;", "&")
        .replace("&#38;", "&")
}

/// Ambil content meta tag (property/name, dua urutan atribut).
fn meta_content(html: &str, key: &str) -> Option<String> {
    for pat in [
        format!("property=\"{key}\" content=\""),
        format!("name=\"{key}\" content=\""),
    ] {
        if let Some(pos) = html.find(&pat) {
            let rest = &html[pos + pat.len()..];
            let end = rest.find('"').unwrap_or(rest.len());
            let url = unescape_url(&rest[..end]);
            if !url.is_empty() {
                return Some(url);
            }
        }
    }
    // Urutan terbalik: content="..." property="key"
    let pat = format!("\" property=\"{key}\"");
    if let Some(pos) = html.find(&pat) {
        if let Some(start) = html[..pos].rfind("content=\"") {
            let url = unescape_url(&html[start + "content=\"".len()..pos]);
            if !url.is_empty() {
                return Some(url);
            }
        }
    }
    None
}

/// Ekstrak URL media dari halaman fixer/embed: og:video /
/// twitter:player:stream dulu, lalu og:image, lalu JSON lama
/// video_url/display_url (termasuk varian ter-escape).
/// URL relatif dilengkapi dengan base fixer-nya.
pub fn extract_media_url(html: &str, base: &str) -> Option<(String, bool)> {
    for (key, is_video) in [
        ("og:video", true),
        ("og:video:secure_url", true),
        ("twitter:player:stream", true),
        ("og:image", false),
        ("twitter:image", false),
    ] {
        if let Some(url) = meta_content(html, key) {
            let url = if let Some(rel) = url.strip_prefix('/') {
                format!("https://{base}/{rel}")
            } else {
                url
            };
            if url.starts_with("http") {
                return Some((url, is_video));
            }
        }
    }
    for (key, is_video) in [
        ("\"video_url\":\"", true),
        ("\\\"video_url\\\":\\\"", true),
        ("\"display_url\":\"", false),
        ("\\\"display_url\\\":\\\"", false),
    ] {
        if let Some(pos) = html.find(key) {
            let rest = &html[pos + key.len()..];
            let end = rest.find('"').unwrap_or(rest.len());
            let url = unescape_url(rest[..end].trim_end_matches('\\'));
            if url.starts_with("http") {
                return Some((url, is_video));
            }
        }
    }
    None
}

fn decode_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Caption media: nama pemilik (tanpa @), lalu deskripsi postingan
/// apa adanya — og:description oginstagram sudah berisi
/// "❤️ <like>  💬 <komentar>" + caption + hashtag; mirror
/// InstaFix berisi caption + hashtag saja.
pub fn build_caption(title: Option<&str>, description: Option<&str>) -> String {
    let mut caption = "📸 *Instagram*".to_string();
    if let Some(title) = title.map(|t| decode_entities(t).replace('@', "")) {
        let title = title.trim();
        if !title.is_empty() {
            caption.push_str(&format!("\n> {title}"));
        }
    }
    if let Some(desc) = description.map(decode_entities) {
        let desc = desc.trim();
        if !desc.is_empty() {
            caption.push_str(&format!("\n\n{desc}"));
        }
    }
    // Caption media WhatsApp maks ~1024 karakter.
    if caption.chars().count() > 1000 {
        caption = caption.chars().take(999).collect::<String>() + "…";
    }
    caption
}

fn looks_like_video(bytes: &[u8]) -> bool {
    bytes.len() > 12 && &bytes[4..8] == b"ftyp"
}

fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) // JPEG
        || bytes.starts_with(b"\x89PNG")
        || (bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// Satu lapisan fixer: ambil halaman og, unduh media, verifikasi
/// magic byte. Ok(None) = lapisan ini gagal, coba berikutnya.
async fn try_fixer(
    host: &str,
    kind: &str,
    code: &str,
) -> anyhow::Result<Option<(Vec<u8>, bool, String)>> {
    let page = format!("https://{host}/{kind}/{code}/");
    let client = scrape::http_client(30)?;
    let resp = client
        .get(&page)
        .header("User-Agent", DISCORD_UA)
        .timeout(Duration::from_secs(25))
        .send()
        .await;
    let html = match resp {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => return Ok(None),
    };
    let Some((media_url, is_video)) = extract_media_url(&html, host) else {
        return Ok(None);
    };
    let caption = build_caption(
        meta_content(&html, "og:title").as_deref(),
        meta_content(&html, "og:description").as_deref(),
    );
    let bytes = match scrape::download_bytes(&media_url, MAX_BYTES).await {
        Ok(b) if !b.is_empty() => b,
        _ => return Ok(None),
    };
    // Mirror InstaFix kadang mengirim cover JPG untuk og:video;
    // jangan kirim itu sebagai video.
    let cocok = if is_video {
        looks_like_video(&bytes)
    } else {
        looks_like_image(&bytes)
    };
    if !cocok {
        eprintln!("ig fixer {host}: magic byte tidak cocok (video={is_video})");
        return Ok(None);
    }
    Ok(Some((bytes, is_video, caption)))
}

fn unique_temp_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("asuma-ig-{}-{nanos}", std::process::id()))
}

/// Lapisan terakhir: yt-dlp (di Docker bot sudah terpasang).
/// Mendukung carousel foto; file dikirim urut.
async fn try_ytdlp(ctx: &Ctx, kind: &str, code: &str) -> anyhow::Result<bool> {
    let url = format!("https://www.instagram.com/{kind}/{code}/");
    let dir = unique_temp_dir();
    let result = ytdlp_inner(ctx, &url, &dir).await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result
}

async fn ytdlp_inner(ctx: &Ctx, url: &str, dir: &PathBuf) -> anyhow::Result<bool> {
    tokio::fs::create_dir_all(dir).await?;
    let out_template = dir.join("media-%(playlist_index)s.%(ext)s");
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "--no-warnings",
        "--concurrent-fragments",
        "8",
        "--socket-timeout",
        "20",
        "--restrict-filenames",
        "--max-filesize=64M",
        "--playlist-end=10",
        "--write-info-json",
        "-f",
        "b[ext=mp4]/bv*+ba/b",
        "--merge-output-format",
        "mp4",
        "-o",
    ])
    .arg(&out_template)
    .arg("--")
    .arg(url)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let output = tokio::time::timeout(Duration::from_secs(150), cmd.output()).await;
    let output = match output {
        Ok(Ok(o)) if o.status.success() => o,
        Ok(Ok(o)) => {
            let err = String::from_utf8_lossy(&o.stderr);
            eprintln!(
                "ig yt-dlp gagal: {}",
                err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("-")
            );
            return Ok(false);
        }
        Ok(Err(e)) => {
            eprintln!("ig yt-dlp tidak tersedia: {e}");
            return Ok(false);
        }
        Err(_) => {
            eprintln!("ig yt-dlp timeout");
            return Ok(false);
        }
    };
    drop(output);

    let mut files: Vec<PathBuf> = Vec::new();
    let mut caption = "📸 *Instagram*".to_string();
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".info.json") {
            if let Ok(raw) = tokio::fs::read_to_string(&path).await {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let title = v["uploader"]
                        .as_str()
                        .or_else(|| v["uploader_id"].as_str());
                    let mut desc = String::new();
                    if let Some(likes) = v["like_count"].as_u64() {
                        desc.push_str(&format!("❤️ {likes}"));
                        if let Some(comments) = v["comment_count"].as_u64() {
                            desc.push_str(&format!("  💬 {comments}"));
                        }
                        desc.push_str("\n\n");
                    }
                    if let Some(d) = v["description"].as_str() {
                        desc.push_str(d);
                    }
                    caption = build_caption(title, Some(&desc));
                }
            }
            continue;
        }
        if name.ends_with(".part") || name.ends_with(".ytdl") || name.ends_with(".json") {
            continue;
        }
        let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
        if size > 0 && size <= MAX_BYTES as u64 {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        return Ok(false);
    }
    // Carousel: satu album WhatsApp, bukan spam satu-satu.
    let mut items = Vec::with_capacity(files.len());
    for path in &files {
        let bytes = tokio::fs::read(path).await?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") || looks_like_image(&bytes) {
            items.push(setup::AlbumItem::Image(bytes));
        } else {
            items.push(setup::AlbumItem::Video(bytes));
        }
    }
    setup::send_album(ctx.client(), ctx.chat(), items, Some(&caption)).await?;
    Ok(true)
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let target = match ig_target(&ctx.text) {
        Some(t) => Some(t),
        None => match ig_share_url(&ctx.text) {
            // Ikuti redirect link share sampai URL kanonisnya.
            Some(share) => {
                let client = scrape::http_client(30)?;
                match client
                    .get(&share)
                    .header("User-Agent", DISCORD_UA)
                    .timeout(Duration::from_secs(25))
                    .send()
                    .await
                {
                    Ok(r) => ig_target(r.url().as_str()),
                    Err(_) => None,
                }
            }
            None => None,
        },
    };
    let Some((kind, code)) = target else {
        return ctx
            .reply(format!(
                "📌 Contoh: {0}ig https://www.instagram.com/reel/xxxxxxx/\n\
                 Link postingan/reel publik ya — story & akun privat tidak bisa.",
                ctx.used_prefix
            ))
            .await;
    };
    ctx.reply("⏳ Mengambil media Instagram...").await?;

    for host in FIXERS {
        match try_fixer(host, &kind, &code).await {
            Ok(Some((bytes, is_video, caption))) => {
                return if is_video {
                    setup::send_video(ctx.client(), ctx.chat(), bytes, Some(&caption), false)
                        .await
                } else {
                    setup::send_image(ctx.client(), ctx.chat(), bytes, Some(&caption)).await
                };
            }
            Ok(None) => continue,
            Err(e) => {
                eprintln!("ig fixer {host} error: {e}");
                continue;
            }
        }
    }

    if try_ytdlp(ctx, &kind, &code).await? {
        return Ok(());
    }

    ctx.reply(
        "❌ Gagal mengambil media Instagram. Postingan mungkin privat/dihapus, \
         atau Instagram sedang memblokir akses tanpa login. Coba link lain / lagi nanti.",
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::{
        build_caption, extract_media_url, ig_shortcode, ig_target, looks_like_image,
        looks_like_video,
    };

    #[test]
    fn target_dari_url() {
        assert_eq!(
            ig_target("https://www.instagram.com/reel/CxYz123_ab/?igsh=x"),
            Some(("reel".into(), "CxYz123_ab".into()))
        );
        assert_eq!(
            ig_target(".ig https://instagram.com/p/ABC12345/"),
            Some(("p".into(), "ABC12345".into()))
        );
        assert_eq!(
            ig_target("https://www.instagram.com/muradosmann/reels/C2mwxDYvQju/"),
            Some(("reel".into(), "C2mwxDYvQju".into()))
        );
        assert_eq!(
            ig_target("instagram.com/tv/ABC12345/"),
            Some(("p".into(), "ABC12345".into()))
        );
        // Host palsu / bukan postingan ditolak.
        assert_eq!(ig_target("https://instagram.com.evil.com/reel/ABC12345/"), None);
        assert_eq!(ig_target("https://example.com/p/ABC12345/"), None);
        assert_eq!(ig_target("https://www.instagram.com/muradosmann/"), None);
        assert_eq!(
            ig_shortcode("https://www.instagram.com/reel/CxYz123_ab/").as_deref(),
            Some("CxYz123_ab")
        );
    }

    #[test]
    fn ekstrak_og_video_oginstagram() {
        // Bentuk halaman oginstagram terverifikasi live 2026-12-20.
        let html = r#"<meta property="og:title" content="MURAD OSMANN (@muradosmann)"/>
<meta property="og:image" content="https://oginstagram.com/offload/C2mwxDYvQju/1?thumbnail=1&amp;v=2"/>
<meta property="og:video" content="https://oginstagram.com/offload/C2mwxDYvQju/1?v=2&amp;sig=abc"/>"#;
        let (url, is_video) = extract_media_url(html, "oginstagram.com").unwrap();
        assert!(is_video);
        assert_eq!(
            url,
            "https://oginstagram.com/offload/C2mwxDYvQju/1?v=2&sig=abc"
        );
    }

    #[test]
    fn ekstrak_stream_relatif_instafix() {
        let html = r#"<meta name="twitter:player:stream" content="/videos/C2mwxDYvQju/1?audio=1"/>"#;
        let (url, is_video) = extract_media_url(html, "eeinstagram.com").unwrap();
        assert!(is_video);
        assert_eq!(url, "https://eeinstagram.com/videos/C2mwxDYvQju/1?audio=1");
    }

    #[test]
    fn ekstrak_video_url_terescape() {
        let html = r#"{\"video_url\":\"https:\/\/scontent.cdninstagram.com\/v.mp4?x=1\u0026y=2\"}"#;
        let (url, is_video) = extract_media_url(html, "instagram.com").unwrap();
        assert!(is_video);
        assert_eq!(url, "https://scontent.cdninstagram.com/v.mp4?x=1&y=2");
    }

    #[test]
    fn caption_tanpa_at_dengan_deskripsi_like_hashtag() {
        let caption = build_caption(
            Some("SaxzuV8 (@saxzuv8)"),
            Some("❤️ 12,345  💬 67\n\nGetting ready &amp; leaving #carmeet #v8"),
        );
        assert!(!caption.contains('@'));
        assert!(caption.contains("> SaxzuV8 (saxzuv8)"));
        assert!(caption.contains("❤️ 12,345"));
        assert!(caption.contains("Getting ready & leaving #carmeet #v8"));
        // Deskripsi super panjang dipotong di bawah batas WA.
        let long = "x".repeat(5000);
        assert!(build_caption(None, Some(&long)).chars().count() <= 1000);
    }

    #[test]
    fn magic_byte() {
        let mut mp4 = vec![0u8; 16];
        mp4[4..8].copy_from_slice(b"ftyp");
        assert!(looks_like_video(&mp4));
        assert!(!looks_like_image(&mp4));
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0];
        assert!(looks_like_image(&jpg));
        assert!(!looks_like_video(&jpg));
    }
}
