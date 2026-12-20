//! .play/.ytmp3/.ytmp4 via yt-dlp subprocess (tanpa API key).
//! Batas ukuran 64 MB, timeout, file temp selalu dibersihkan.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::lib::handle::Ctx;
use crate::lib::setup;

const MAX_MB: u64 = 64;
const TIMEOUT_SECS: u64 = 240;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum YtMode {
    Audio,
    Video,
}

/// Target yt-dlp: URL apa adanya, atau pencarian YouTube untuk .play judul.
pub fn yt_target(command: &str, text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.starts_with("http://") || text.starts_with("https://") {
        return Some(text.to_string());
    }
    if command == "play" {
        return Some(format!("ytsearch1:{text}"));
    }
    None
}

fn unique_temp_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("asuma-yt-{}-{nanos}", std::process::id()))
}

async fn run_ytdlp(target: &str, mode: YtMode, dir: &PathBuf) -> anyhow::Result<PathBuf> {
    tokio::fs::create_dir_all(dir).await?;
    let out_template = dir.join("media.%(ext)s");
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "--restrict-filenames",
        &format!("--max-filesize={MAX_MB}M"),
        "-o",
    ])
    .arg(&out_template);
    match mode {
        YtMode::Audio => {
            cmd.args(["-x", "--audio-format", "mp3", "--audio-quality", "128K"]);
        }
        YtMode::Video => {
            cmd.args([
                "-f",
                "bv*[height<=720][ext=mp4]+ba[ext=m4a]/b[height<=720][ext=mp4]/b[height<=720]",
                "--merge-output-format",
                "mp4",
            ]);
        }
    }
    cmd.arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = tokio::time::timeout(Duration::from_secs(TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp timeout setelah {TIMEOUT_SECS} detik"))?
        .map_err(|e| anyhow::anyhow!("yt-dlp tidak tersedia di server: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("gagal");
        anyhow::bail!("yt-dlp gagal: {}", last.trim());
    }
    // Cari file hasil unduhan di folder temp.
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_file() {
            let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
            if size > MAX_MB * 1024 * 1024 {
                anyhow::bail!("file hasil unduhan melebihi {MAX_MB} MB");
            }
            return Ok(path);
        }
    }
    anyhow::bail!("yt-dlp tidak menghasilkan file (mungkin melebihi batas {MAX_MB} MB)")
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let mode = if ctx.command == "ytmp4" {
        YtMode::Video
    } else {
        YtMode::Audio
    };
    let Some(target) = yt_target(&ctx.command, &ctx.text) else {
        return ctx
            .reply(format!(
                "📌 Contoh:\n{0}play judul lagu\n{0}ytmp3 https://youtu.be/xxxx\n{0}ytmp4 https://youtu.be/xxxx",
                ctx.used_prefix
            ))
            .await;
    };
    ctx.reply("⏳ Mengunduh, tunggu sebentar...").await?;
    let dir = unique_temp_dir();
    let result = run_ytdlp(&target, mode, &dir).await;
    let outcome = match result {
        Ok(path) => {
            let bytes = tokio::fs::read(&path).await.unwrap_or_default();
            if bytes.is_empty() {
                ctx.reply("❌ File hasil unduhan kosong.").await
            } else if mode == YtMode::Audio {
                setup::send_audio(ctx.client(), ctx.chat(), bytes, false).await
            } else {
                setup::send_video(
                    ctx.client(),
                    ctx.chat(),
                    bytes,
                    Some("🎬 *YouTube Video*"),
                    false,
                )
                .await
            }
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    };
    let _ = tokio::fs::remove_dir_all(&dir).await;
    outcome
}

#[cfg(test)]
mod tests {
    use super::yt_target;

    #[test]
    fn target_play_judul_jadi_pencarian() {
        assert_eq!(
            yt_target("play", "lagu galau").as_deref(),
            Some("ytsearch1:lagu galau")
        );
        assert_eq!(
            yt_target("play", "https://youtu.be/abc").as_deref(),
            Some("https://youtu.be/abc")
        );
        assert_eq!(yt_target("ytmp3", "bukan link"), None);
        assert_eq!(yt_target("play", "  "), None);
    }
}
