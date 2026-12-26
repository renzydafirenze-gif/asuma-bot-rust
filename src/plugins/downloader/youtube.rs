//! .play/.ytmp3/.ytmp4 via yt-dlp subprocess (tanpa API key).
//! Bila yt-dlp gagal dan target berupa URL, cadangan Savetube
//! (port @asuma-labs/scrape, MIT). Batas ukuran 64 MB, timeout,
//! file temp selalu dibersihkan.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::lib::handle::Ctx;
use crate::lib::scrape;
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

/// File cookies YouTube opsional (ekspor dari browser yang sudah
/// login). Bila ada, yt-dlp memakainya — cara paling ampuh lolos
/// cek bot dari IP server. Path bisa diganti lewat env
/// YTDLP_COOKIES; default di volume database agar awet.
fn cookies_path() -> Option<PathBuf> {
    let path = std::env::var("YTDLP_COOKIES")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/app/database/cookies.txt"));
    path.is_file().then_some(path)
}

fn is_bot_check(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    lower.contains("page needs to be reloaded") || lower.contains("sign in to confirm")
}

async fn run_ytdlp(target: &str, mode: YtMode, dir: &PathBuf) -> anyhow::Result<PathBuf> {
    // Percobaan 1: client default yt-dlp. Bila kena cek bot, coba
    // sekali lagi dengan client android_vr/tv_downgraded yang tidak
    // butuh PO token.
    match run_ytdlp_once(target, mode, dir, None).await {
        Ok(path) => Ok(path),
        Err(e) if is_bot_check(&e.to_string()) => {
            eprintln!("yt-dlp kena cek bot, retry player_client=android_vr,tv_downgraded");
            run_ytdlp_once(
                target,
                mode,
                dir,
                Some("youtube:player_client=android_vr,tv_downgraded"),
            )
            .await
            .map_err(|e2| anyhow::anyhow!("{}", friendly_ytdlp_error(&e2.to_string())))
        }
        Err(e) => Err(anyhow::anyhow!("{}", friendly_ytdlp_error(&e.to_string()))),
    }
}

async fn run_ytdlp_once(
    target: &str,
    mode: YtMode,
    dir: &PathBuf,
    extractor_args: Option<&str>,
) -> anyhow::Result<PathBuf> {
    tokio::fs::create_dir_all(dir).await?;
    let out_template = dir.join("media.%(ext)s");
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        // Fragment paralel + chunk besar melawan throttle YouTube.
        "--concurrent-fragments", "8",
        "--buffer-size", "64K",
        "--http-chunk-size", "10M",
        "--socket-timeout", "20",
        "--restrict-filenames",
        &format!("--max-filesize={MAX_MB}M"),
        "-o",
    ])
    .arg(&out_template);
    if let Some(args) = extractor_args {
        cmd.args(["--extractor-args", args]);
    }
    if let Some(cookies) = cookies_path() {
        cmd.arg("--cookies").arg(cookies);
    }
    match mode {
        YtMode::Audio => {
            // Tanpa -x mp3: send_audio mengonversi ke Opus (passthrough
            // bila sudah Ogg/Opus), jadi tidak ada encode dobel.
            cmd.args(["-f", "ba[acodec^=opus]/ba/b"]);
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
        // Log mentah buat diagnosis; pesan ke pengguna diterjemahkan
        // di run_ytdlp.
        eprintln!(
            "yt-dlp gagal: {}",
            err.lines().rev().take(3).collect::<Vec<_>>().join(" | ")
        );
        anyhow::bail!("{err}");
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

/// Terjemahkan error yt-dlp jadi pesan yang jelas buat pengguna.
pub fn friendly_ytdlp_error(stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    if lower.contains("page needs to be reloaded") || lower.contains("sign in to confirm") {
        return "YouTube menolak permintaan bot (yt-dlp perlu diperbarui / kena cek bot). Coba lagi nanti.".to_string();
    }
    if lower.contains("video unavailable") || lower.contains("private video") {
        return "Video tidak tersedia / privat.".to_string();
    }
    if lower.contains("age") && lower.contains("confirm") {
        return "Video dibatasi umur, tidak bisa diunduh bot.".to_string();
    }
    if lower.contains("max-filesize") || lower.contains("larger than") {
        return format!("File melebihi batas {MAX_MB} MB.");
    }
    let last = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("gagal")
        .trim()
        .trim_start_matches("ERROR:")
        .trim();
    format!("Gagal mengunduh: {last}")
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
    // .play judul: ubah pencarian jadi URL video dulu supaya bila
    // yt-dlp kena cek bot, cadangan Savetube tetap bisa dipakai
    // (Savetube butuh URL, bukan kata kunci).
    let target = if let Some(query) = target.strip_prefix("ytsearch1:") {
        resolve_search(query).await.unwrap_or(target)
    } else {
        target
    };
    let dir = unique_temp_dir();
    let result = run_ytdlp(&target, mode, &dir).await;
    let outcome = match result {
        Ok(path) => {
            let bytes = tokio::fs::read(&path).await.unwrap_or_default();
            send_media(ctx, mode, bytes, None).await
        }
        Err(e) => {
            // Cadangan Savetube hanya untuk target URL (.play judul
            // hasil pencarian tidak punya URL untuk diberikan).
            if target.starts_with("http") {
                eprintln!("yt-dlp gagal ({e}), fallback Savetube");
                match savetube_download(&target, mode).await {
                    Ok((title, bytes)) => send_media(ctx, mode, bytes, title).await,
                    Err(se) => ctx.reply(format!("❌ {e}\n(Savetube: {se})")).await,
                }
            } else {
                ctx.reply(format!("❌ {e}")).await
            }
        }
    };
    let _ = tokio::fs::remove_dir_all(&dir).await;
    outcome
}

/// Cari video teratas untuk kata kunci, kembalikan URL-nya.
/// Endpoint pencarian biasanya tetap jalan walau unduhan kena cek bot.
async fn resolve_search(query: &str) -> Option<String> {
    let mut cmd = Command::new("yt-dlp");
    cmd.args([
        "--flat-playlist",
        "--no-warnings",
        "--socket-timeout",
        "20",
        "--print",
        "%(webpage_url)s",
    ]);
    if let Some(cookies) = cookies_path() {
        cmd.arg("--cookies").arg(cookies);
    }
    cmd.arg(format!("ytsearch1:{query}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let output = tokio::time::timeout(Duration::from_secs(60), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    url.starts_with("http").then_some(url)
}

async fn send_media(
    ctx: &Ctx,
    mode: YtMode,
    bytes: Vec<u8>,
    title: Option<String>,
) -> anyhow::Result<()> {
    if bytes.is_empty() {
        return ctx.reply("❌ File hasil unduhan kosong.").await;
    }
    if mode == YtMode::Audio {
        setup::send_audio(ctx.client(), ctx.chat(), bytes, false).await
    } else {
        let caption = title
            .map(|t| format!("🎬 *{t}*"))
            .unwrap_or_else(|| "🎬 *YouTube Video*".to_string());
        setup::send_video(ctx.client(), ctx.chat(), bytes, Some(&caption), false).await
    }
}

async fn savetube_download(
    url: &str,
    mode: YtMode,
) -> anyhow::Result<(Option<String>, Vec<u8>)> {
    let (title, dl_url) = scrape::fetch_savetube(url, mode == YtMode::Video).await?;
    let bytes = scrape::download_bytes(&dl_url, (MAX_MB * 1024 * 1024) as usize).await?;
    Ok((title, bytes))
}

#[cfg(test)]
mod tests {
    use super::{friendly_ytdlp_error, yt_target};

    #[test]
    fn error_ytdlp_jelas() {
        assert!(friendly_ytdlp_error("ERROR: The page needs to be reloaded.")
            .contains("yt-dlp perlu diperbarui"));
        assert!(friendly_ytdlp_error("ERROR: Video unavailable").contains("tidak tersedia"));
        assert!(friendly_ytdlp_error("ERROR: sesuatu").contains("sesuatu"));
    }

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
