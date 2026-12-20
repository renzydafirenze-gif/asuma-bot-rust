//! .tt/.tiktok/.ttmp4/.ttdl (video) & .ttmp3 (audio) via yt-dlp
//! subprocess (tanpa API). Batas ukuran 64 MB, timeout, file temp
//! selalu dibersihkan. Postingan foto/carousel: yt-dlp mengembalikan
//! gambar sebagai entri terpisah bila didukung; bila tidak, kegagalan
//! dilaporkan apa adanya.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::lib::handle::Ctx;
use crate::lib::setup;

const MAX_MB: u64 = 64;
const TIMEOUT_SECS: u64 = 180;
const MAX_ITEMS: usize = 50;

/// Ambil URL TikTok valid pertama dari teks. Host harus tiktok.com
/// atau subdomainnya (www/m/vm/vt), dan path harus postingan
/// (/video/, /photo/, /t/) atau link pendek vm/vt — link profil/
/// playlist ditolak agar yt-dlp tidak mengunduh banyak video.
pub fn tiktok_url(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')'));
        let lower = token.to_lowercase();
        let Some(rest) = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
        else {
            continue;
        };
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let host = &rest[..host_end];
        if host != "tiktok.com" && !host.ends_with(".tiktok.com") {
            continue;
        }
        let path = &rest[host_end..];
        let short_host = host == "vm.tiktok.com" || host == "vt.tiktok.com";
        if short_host
            || path.contains("/video/")
            || path.contains("/photo/")
            || path.starts_with("/t/")
            || path.starts_with("/v/")
        {
            return Some(token.to_string());
        }
    }
    None
}

fn unique_temp_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("asuma-tt-{}-{nanos}", std::process::id()))
}

struct Downloaded {
    /// File media hasil unduhan (video/audio, atau gambar-gambar carousel).
    files: Vec<PathBuf>,
    /// Metadata yt-dlp (--write-info-json) entri pertama, bila ada.
    info: Option<serde_json::Value>,
}

async fn run_ytdlp(url: &str, audio_only: bool, dir: &PathBuf) -> anyhow::Result<Downloaded> {
    tokio::fs::create_dir_all(dir).await?;
    // %(playlist_index)s agar carousel foto tidak saling menimpa;
    // untuk video tunggal nilainya "NA".
    let out_template = dir.join("media-%(playlist_index)s.%(ext)s");
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "--no-warnings",
        "--restrict-filenames",
        "--write-info-json",
        &format!("--max-filesize={MAX_MB}M"),
        &format!("--playlist-end={MAX_ITEMS}"),
        "-o",
    ])
    .arg(&out_template);
    if audio_only {
        cmd.args(["-x", "--audio-format", "mp3", "--audio-quality", "128K"]);
    } else {
        // Video mp4 tunggal bila ada; untuk foto, format gambar terbaik.
        cmd.args(["-f", "b[ext=mp4]/bv*+ba/b", "--merge-output-format", "mp4"]);
    }
    cmd.arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = tokio::time::timeout(Duration::from_secs(TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp timeout setelah {TIMEOUT_SECS} detik"))?
        .map_err(|e| anyhow::anyhow!("yt-dlp tidak tersedia di server: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("gagal");
        anyhow::bail!("yt-dlp gagal: {}", last.trim());
    }

    let mut files: Vec<PathBuf> = Vec::new();
    let mut info: Option<serde_json::Value> = None;
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".info.json") {
            if info.is_none() {
                if let Ok(raw) = tokio::fs::read_to_string(&path).await {
                    info = serde_json::from_str(&raw).ok();
                }
            }
            continue;
        }
        if name.ends_with(".part") || name.ends_with(".ytdl") {
            continue;
        }
        let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
        if size > MAX_MB * 1024 * 1024 {
            anyhow::bail!("file hasil unduhan melebihi {MAX_MB} MB");
        }
        if size > 0 {
            files.push(path);
        }
    }
    files.sort();
    files.truncate(MAX_ITEMS);
    if files.is_empty() {
        anyhow::bail!(
            "yt-dlp tidak menghasilkan file (mungkin melebihi batas {MAX_MB} MB, \
             atau postingan foto/carousel ini tidak didukung)"
        );
    }
    Ok(Downloaded { files, info })
}

fn is_image(path: &PathBuf) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp")
    )
}

/// Caption dari metadata yt-dlp, format mirip versi API lama.
fn caption(info: Option<&serde_json::Value>, photo: bool, index: usize, total: usize) -> String {
    let s = |key: &str| {
        info.and_then(|v| v.get(key))
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .unwrap_or("-")
    };
    let n = |key: &str| {
        info.and_then(|v| v.get(key))
            .and_then(|v| v.as_u64())
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into())
    };
    // uploader_id TikTok di yt-dlp berbentuk "@username".
    let author_id = s("uploader_id").trim_start_matches('@');
    if photo {
        format!(
            "📸 *TikTok Foto*\n\n*👤 Author:* {} (@{author_id})\n*🎬 Judul:* {}\n*❤️ Likes:* {}\n*💬 Comments:* {}\n\nFoto {}/{total}",
            s("uploader"),
            s("title"),
            n("like_count"),
            n("comment_count"),
            index + 1
        )
    } else {
        format!(
            "🎵 *TikTok Video*\n\n*👤Author:* {} (@{author_id})\n*🎬Judul:* {}\n*📊Views:* {}\n*❤️Likes:* {}\n*💬Comments:* {}\n*🔁Share:* {}",
            s("uploader"),
            s("title"),
            n("view_count"),
            n("like_count"),
            n("comment_count"),
            n("repost_count")
        )
    }
}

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
    let Some(url) = tiktok_url(&text) else {
        return ctx.reply("Url Tidak Mengandung Link TikTok!").await;
    };

    ctx.reply("⏳ Mengunduh, tunggu sebentar...").await?;
    let audio_only = ctx.command == "ttmp3";
    let dir = unique_temp_dir();
    let result = run_ytdlp(&url, audio_only, &dir).await;
    let outcome = match result {
        Ok(dl) => send_downloaded(ctx, &dl, audio_only).await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    };
    let _ = tokio::fs::remove_dir_all(&dir).await;
    outcome
}

async fn send_downloaded(ctx: &Ctx, dl: &Downloaded, audio_only: bool) -> anyhow::Result<()> {
    let info = dl.info.as_ref();
    if audio_only {
        let bytes = tokio::fs::read(&dl.files[0]).await.unwrap_or_default();
        if bytes.is_empty() {
            return ctx.reply("❌ File hasil unduhan kosong.").await;
        }
        return setup::send_audio(ctx.client(), ctx.chat(), bytes, false).await;
    }
    let total = dl.files.len();
    for (i, path) in dl.files.iter().enumerate() {
        let bytes = tokio::fs::read(path).await.unwrap_or_default();
        if bytes.is_empty() {
            continue;
        }
        if is_image(path) {
            // Carousel foto: kirim berurutan, caption di foto pertama.
            let cap = (i == 0).then(|| caption(info, true, i, total));
            setup::send_image(ctx.client(), ctx.chat(), bytes, cap.as_deref()).await?;
        } else {
            let cap = caption(info, false, i, total);
            setup::send_video(ctx.client(), ctx.chat(), bytes, Some(&cap), false).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::tiktok_url;

    #[test]
    fn url_video_dan_foto_valid() {
        assert_eq!(
            tiktok_url("https://www.tiktok.com/@username/video/123456789").as_deref(),
            Some("https://www.tiktok.com/@username/video/123456789")
        );
        assert_eq!(
            tiktok_url("cek ini https://www.tiktok.com/@u/photo/987654321?lang=id bagus")
                .as_deref(),
            Some("https://www.tiktok.com/@u/photo/987654321?lang=id")
        );
        assert_eq!(
            tiktok_url("https://vm.tiktok.com/ZMabcdef/").as_deref(),
            Some("https://vm.tiktok.com/ZMabcdef/")
        );
        assert_eq!(
            tiktok_url("https://vt.tiktok.com/ZSabcdef/").as_deref(),
            Some("https://vt.tiktok.com/ZSabcdef/")
        );
        assert_eq!(
            tiktok_url("https://m.tiktok.com/v/123456789.html").as_deref(),
            Some("https://m.tiktok.com/v/123456789.html")
        );
    }

    #[test]
    fn url_bukan_tiktok_ditolak() {
        assert_eq!(tiktok_url("https://www.youtube.com/watch?v=abc"), None);
        assert_eq!(tiktok_url("bukan link sama sekali"), None);
        assert_eq!(tiktok_url(""), None);
        // Host mirip tapi bukan tiktok.com.
        assert_eq!(
            tiktok_url("https://tiktok.com.evil.com/@u/video/123"),
            None
        );
        assert_eq!(
            tiktok_url("https://evil-tiktok.com/@u/video/123"),
            None
        );
        // Link profil/playlist ditolak (bukan postingan).
        assert_eq!(tiktok_url("https://www.tiktok.com/@username"), None);
        // Tanpa skema ditolak.
        assert_eq!(tiktok_url("www.tiktok.com/@u/video/123"), None);
    }
}
