//! Porting src/core/media.js + konversi src/lib/exif.js (ffmpeg).
//! Gambar statis dikonversi murni Rust (image crate); video/gif/audio
//! memakai ffmpeg subprocess seperti aslinya (fluent-ffmpeg).

use std::io::Cursor;
use std::process::Stdio;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

pub fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

pub fn webp_is_animated(bytes: &[u8]) -> bool {
    is_webp(bytes)
        && bytes
            .windows(4)
            .any(|w| w == b"ANIM" || w == b"ANMF")
}

fn is_video(bytes: &[u8]) -> bool {
    bytes.len() > 12 && &bytes[4..8] == b"ftyp"
}

fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF8")
}

/// imageToWebp/videoToWebp/gifToWebp JS: hasil WebP maks 512x512.
pub async fn to_webp_sticker(bytes: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    if is_webp(&bytes) {
        return Ok(bytes);
    }
    if is_video(&bytes) || is_gif(&bytes) {
        // videoToWebp: maks 320x320, fps 15, potong 5 detik, tanpa audio.
        return ffmpeg_pipe(
            &bytes,
            &[
                "-t", "5",
                "-vf", "scale=320:320:force_original_aspect_ratio=decrease,fps=15,pad=320:320:(ow-iw)/2:(oh-ih)/2:color=0x00000000",
                "-an", "-c:v", "libwebp", "-loop", "0", "-f", "webp",
            ],
        )
        .await;
    }
    // Gambar statis: resize pad 512x512 transparan, encode WebP.
    let img = image::load_from_memory(&bytes)?;
    let resized = img.resize(512, 512, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::new(512, 512);
    let x = (512 - resized.width()) / 2;
    let y = (512 - resized.height()) / 2;
    image::imageops::overlay(&mut canvas, &resized.to_rgba8(), x as i64, y as i64);
    let mut out = Cursor::new(Vec::new());
    canvas.write_to(&mut out, image::ImageFormat::WebP)?;
    Ok(out.into_inner())
}

/// sendAudio JS: ffmpeg -> Ogg/Opus 64k mono 48kHz.
pub async fn to_opus(bytes: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    if bytes.starts_with(b"OggS") {
        return Ok(bytes);
    }
    ffmpeg_pipe(
        &bytes,
        &[
            "-vn", "-c:a", "libopus", "-b:a", "64k", "-ac", "1", "-ar", "48000",
            "-f", "ogg",
        ],
    )
    .await
}

/// Sticker animasi -> mp4 (pengganti ezgif di toimg.js, lokal via ffmpeg).
pub async fn webp_to_mp4(bytes: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    ffmpeg_pipe(
        &bytes,
        &[
            "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-movflags", "frag_keyframe+empty_moov",
            "-f", "mp4",
        ],
    )
    .await
}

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
    let input_owned = input.to_vec();
    let writer = tokio::spawn(async move {
        let _ = stdin.write_all(&input_owned).await;
        let _ = stdin.shutdown().await;
    });
    let output = child.wait_with_output().await?;
    let _ = writer.await;
    if !output.status.success() || output.stdout.is_empty() {
        anyhow::bail!(
            "ffmpeg gagal: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

/// getBuffer JS.
pub async fn get_buffer(http: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    let resp = http.get(url).send().await?.error_for_status()?;
    Ok(resp.bytes().await?.to_vec())
}
