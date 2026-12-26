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

/// Sticker animasi -> mp4 (pengganti ezgif di toimg.js, lokal).
pub async fn webp_to_mp4(bytes: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    to_mp4(bytes).await
}

const MAX_FRAMES: usize = 600;
const MAX_DURATION_MS: u64 = 15_000;
const OUT_FPS: u32 = 20;

/// Media apa pun yang masuk akal -> mp4 H.264 yuv420p untuk .tovid:
/// - WebP animasi: frame di-decode di Rust (image-webp) lalu di-encode
///   ffmpeg dari rawvideo. ffmpeg sendiri TIDAK bisa decode WebP
///   animasi ("skipping unsupported chunk: ANIM/ANMF", exit 69) —
///   itu akar .tovid selalu gagal untuk stiker animasi.
/// - GIF: ffmpeg bisa decode lewat pipe.
/// - Gambar statis (webp/png/jpg): video diam 3 detik.
/// - Video mp4: dikembalikan apa adanya; .mov (brand qt) di-transcode.
pub async fn to_mp4(bytes: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    if is_video(&bytes) {
        if &bytes[8..12] == b"qt  " {
            return ffmpeg_pipe(
                &bytes,
                &[
                    "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p",
                    "-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "23",
                    "-movflags", "frag_keyframe+empty_moov+default_base_moof",
                    "-f", "mp4",
                ],
            )
            .await;
        }
        return Ok(bytes);
    }
    if is_gif(&bytes) {
        return ffmpeg_pipe(
            &bytes,
            &[
                "-vf", "fps=30,scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p",
                "-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "23",
                "-movflags", "frag_keyframe+empty_moov+default_base_moof",
                "-f", "mp4",
            ],
        )
        .await
        .map_err(|e| anyhow::anyhow!("gagal convert GIF ke video: {e}"));
    }
    if is_webp(&bytes) && webp_is_animated(&bytes) {
        let (w, h, frames) = decode_animated_webp(&bytes)?;
        return encode_rgba_mp4(w, h, frames).await;
    }
    // Gambar statis: decode murni Rust (webp statis/png/jpg), tampil 3 dtk.
    let img = image::load_from_memory(&bytes)
        .map_err(|e| anyhow::anyhow!("media tidak dikenali sebagai gambar/gif/video: {e}"))?;
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    encode_rgba_mp4(w, h, vec![(rgba.into_raw(), 3_000)]).await
}

/// Decode semua frame WebP animasi jadi RGBA full-canvas + durasi ms.
fn decode_animated_webp(bytes: &[u8]) -> anyhow::Result<(u32, u32, Vec<(Vec<u8>, u32)>)> {
    let mut dec = image_webp::WebPDecoder::new(Cursor::new(bytes))
        .map_err(|e| anyhow::anyhow!("WebP animasi tidak bisa dibaca: {e}"))?;
    let (w, h) = dec.dimensions();
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        anyhow::bail!("dimensi stiker tidak wajar: {w}x{h}");
    }
    let buf_size = dec
        .output_buffer_size()
        .ok_or_else(|| anyhow::anyhow!("ukuran frame WebP tidak diketahui"))?;
    // Budget kumulatif frame RGBA: stiker solid-color kecil bisa
    // memaksa alokasi puluhan GB (4096x4096x600 frame).
    let frame_bytes = (w as u64) * (h as u64) * 4;
    if frame_bytes > 256 * 1024 * 1024 {
        anyhow::bail!("frame stiker terlalu besar: {w}x{h}");
    }
    let max_frames_by_budget = ((256 * 1024 * 1024) / frame_bytes.max(1)) as usize;
    let has_alpha = dec.has_alpha();
    let mut frames: Vec<(Vec<u8>, u32)> = Vec::new();
    let mut total_ms: u64 = 0;
    while frames.len() < MAX_FRAMES.min(max_frames_by_budget) && total_ms < MAX_DURATION_MS {
        let mut buf = vec![0u8; buf_size];
        match dec.read_frame(&mut buf) {
            Ok(duration_ms) => {
                let duration_ms = duration_ms.max(20);
                total_ms += duration_ms as u64;
                let rgba = if has_alpha {
                    buf
                } else {
                    // RGB -> RGBA
                    let mut out = Vec::with_capacity((w * h * 4) as usize);
                    for px in buf.chunks_exact(3) {
                        out.extend_from_slice(px);
                        out.push(255);
                    }
                    out
                };
                frames.push((rgba, duration_ms));
            }
            Err(image_webp::DecodingError::NoMoreFrames) => break,
            Err(e) => {
                if frames.is_empty() {
                    anyhow::bail!("frame WebP animasi gagal di-decode: {e}");
                }
                break; // frame rusak di tengah: pakai yang sudah dapat
            }
        }
    }
    if frames.is_empty() {
        anyhow::bail!("WebP animasi tidak punya frame");
    }
    Ok((w, h, frames))
}

/// Komposit alpha di atas putih + pad ke dimensi genap (syarat yuv420p).
fn prepare_frame(rgba: &[u8], w: u32, h: u32, out_w: u32, out_h: u32) -> Vec<u8> {
    let mut out = vec![255u8; (out_w * out_h * 4) as usize];
    for y in 0..h.min(out_h) {
        for x in 0..w.min(out_w) {
            let src = ((y * w + x) * 4) as usize;
            let dst = ((y * out_w + x) * 4) as usize;
            let a = rgba[src + 3] as u32;
            for c in 0..3 {
                out[dst + c] = ((rgba[src + c] as u32 * a + 255 * (255 - a)) / 255) as u8;
            }
            out[dst + 3] = 255;
        }
    }
    out
}

/// Urutan indeks frame pada OUT_FPS mengikuti durasi tiap frame.
/// Animasi sangat pendek (<1 dtk) di-loop sampai ~2 dtk biar kelihatan.
fn frame_schedule(durations_ms: &[u32]) -> Vec<usize> {
    let total: u64 = durations_ms.iter().map(|d| *d as u64).sum();
    let loops = if total == 0 {
        1
    } else if total < 1_000 {
        (2_000u64).div_ceil(total).min(10)
    } else {
        1
    };
    let mut schedule = Vec::new();
    for _ in 0..loops {
        // Rounding kumulatif agar total durasi akurat (frame 66ms di
        // 20fps kadang tampil 1x kadang 2x, bukan selalu 1x = ngebut).
        let mut t_ms: u64 = 0;
        let mut shown: u64 = 0;
        for (i, d) in durations_ms.iter().enumerate() {
            t_ms += *d as u64;
            let target = (t_ms * OUT_FPS as u64 + 500) / 1_000;
            let repeats = target.saturating_sub(shown);
            shown = target;
            schedule.extend(std::iter::repeat(i).take(repeats as usize));
        }
        if schedule.is_empty() {
            schedule.push(0);
        }
    }
    schedule.truncate((MAX_DURATION_MS * OUT_FPS as u64 / 1_000) as usize);
    schedule
}

/// Encode frame RGBA -> mp4 via ffmpeg rawvideo pipe.
async fn encode_rgba_mp4(
    w: u32,
    h: u32,
    frames: Vec<(Vec<u8>, u32)>,
) -> anyhow::Result<Vec<u8>> {
    if frames.is_empty() || w == 0 || h == 0 {
        anyhow::bail!("tidak ada frame untuk di-encode");
    }
    let out_w = (w + 1) / 2 * 2;
    let out_h = (h + 1) / 2 * 2;
    let prepared: Vec<Vec<u8>> = frames
        .iter()
        .map(|(rgba, _)| prepare_frame(rgba, w, h, out_w, out_h))
        .collect();
    let durations: Vec<u32> = frames.iter().map(|(_, d)| *d).collect();
    let schedule = frame_schedule(&durations);
    let vf = if out_w > 1280 {
        "scale=1280:-2,format=yuv420p".to_string()
    } else {
        "format=yuv420p".to_string()
    };
    let size = format!("{out_w}x{out_h}");
    let fps = OUT_FPS.to_string();
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner", "-loglevel", "error",
            "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps,
            "-i", "pipe:0",
            "-an", "-vf", &vf,
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "23",
            "-movflags", "frag_keyframe+empty_moov+default_base_moof",
            "-f", "mp4", "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| anyhow::anyhow!("ffmpeg tidak tersedia: {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin");
    let writer = tokio::spawn(async move {
        for idx in schedule {
            if stdin.write_all(&prepared[idx]).await.is_err() {
                break;
            }
        }
        let _ = stdin.shutdown().await;
    });
    let output = wait_ffmpeg(child).await?;
    let _ = writer.await;
    if !output.status.success() || output.stdout.is_empty() {
        anyhow::bail!(
            "ffmpeg gagal encode video: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

/// Tunggu ffmpeg maks 120 dtk; bunuh bila lewat (anti hang selamanya).
async fn wait_ffmpeg(
    child: tokio::process::Child,
) -> anyhow::Result<std::process::Output> {
    // kill_on_drop(true) di spawn: timeout -> future di-drop -> ffmpeg mati.
    match tokio::time::timeout(std::time::Duration::from_secs(120), child.wait_with_output())
        .await
    {
        Ok(out) => Ok(out?),
        Err(_) => anyhow::bail!("ffmpeg timeout (>120 detik)"),
    }
}

async fn ffmpeg_pipe(input: &[u8], args: &[&str]) -> anyhow::Result<Vec<u8>> {
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i", "pipe:0"])
        .args(args)
        .arg("pipe:1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| anyhow::anyhow!("ffmpeg tidak tersedia: {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin");
    let input_owned = input.to_vec();
    let writer = tokio::spawn(async move {
        let _ = stdin.write_all(&input_owned).await;
        let _ = stdin.shutdown().await;
    });
    let output = wait_ffmpeg(child).await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    /// WebP animasi 64x64, 4 frame x 200ms (dibuat PIL, 502 byte).
    const ANIM_WEBP_B64: &str = "UklGRu4BAABXRUJQVlA4WAoAAAASAAAAPwAAPwAAQU5JTQYAAAAAAAAAAABBTk1GagAAAAAAAAAAAD8AAD8AAMgAAAJWUDggUgAAALAEAJ0BKkAAQAA+bTaZSSQjIqEiCACADYlpBigAmQH4AAiBktlWJj2n15tXQAAA/vCbQ//+QXLC65Gv//yA/5Af8gP/5AflTZnMXkaKqgnwgABBTk1GZgAAAAAAAAAAAD8AAD8AAMgAAABWUDggTgAAADQEAJ0BKkAAQAA+bTKSSQIgAADYlpANWqgH4AfgACLt0ZQYR2nUfk1bsAD+5Yc//7WgODVf5n//+++FEduv9CX6YXsil/xM5+NS/wXAAEFOTUZ2AAAAAAAAAAAAPwAAPwAAyAAAAkFMUEgKAAAAAQdQwIgIRET/A1ZQOCBMAAAAcAQAnQEqQABAAD5tNplJJCMioSIIAIANiWkGKACZAAfxrvSJxkrcMhPxgAAA/vkd2//+QH/+QH/+QH/8gP/+IXeyHPwd2m/bvtyAAEFOTUZkAAAAAAAAAAAAPwAAPwAAyAAAAFZQOCBMAAAA1AMAnQEqQABAAD5tMpJJAiAAANiWkGKACZAAhXstVF5TUfk1cS/AAP74bjP//kcf/kcf/kcf/I4//UjDF2P3p1gmfCF/zSZiDgAAAA==";

    fn assert_mp4(bytes: &[u8]) {
        assert!(bytes.len() > 1_000, "mp4 terlalu kecil: {}", bytes.len());
        assert_eq!(&bytes[4..8], b"ftyp");
    }

    #[test]
    fn decode_webp_animasi_dapat_semua_frame() {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(ANIM_WEBP_B64)
            .unwrap();
        assert!(webp_is_animated(&bytes));
        let (w, h, frames) = decode_animated_webp(&bytes).unwrap();
        assert_eq!((w, h), (64, 64));
        assert_eq!(frames.len(), 4);
        assert!(frames.iter().all(|(f, d)| f.len() == 64 * 64 * 4 && *d == 200));
    }

    #[tokio::test]
    async fn tovid_webp_animasi_jadi_mp4() {
        // Regresi: ffmpeg tidak bisa decode ANIM/ANMF, dulu selalu gagal.
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(ANIM_WEBP_B64)
            .unwrap();
        assert_mp4(&to_mp4(bytes).await.unwrap());
    }

    #[tokio::test]
    async fn tovid_gif_jadi_mp4() {
        // GIF animasi dibuat pakai encoder image crate.
        let mut gif = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut gif);
            for color in [[255u8, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
                let frame = image::Frame::new(image::RgbaImage::from_pixel(
                    63,
                    63,
                    image::Rgba(color),
                ));
                enc.encode_frame(frame).unwrap();
            }
        }
        assert!(is_gif(&gif));
        assert_mp4(&to_mp4(gif).await.unwrap());
    }

    #[tokio::test]
    async fn tovid_gambar_statis_ukuran_ganjil_jadi_mp4() {
        let img = image::RgbaImage::from_pixel(65, 63, image::Rgba([10, 20, 30, 128]));
        let mut png = Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        assert_mp4(&to_mp4(png.into_inner()).await.unwrap());
    }

    #[test]
    fn schedule_loop_animasi_pendek_dan_alpha_ke_putih() {
        // 4x200ms = 800ms -> di-loop 3x jadi 2,4 dtk pada 20fps.
        assert_eq!(frame_schedule(&[200, 200, 200, 200]).len(), 48);
        // 3 dtk statis -> 60 frame.
        assert_eq!(frame_schedule(&[3_000]).len(), 60);
        // 30 frame x 66ms = 1,98 dtk -> 40 frame di 20fps (bukan 30).
        assert_eq!(frame_schedule(&[66; 30]).len(), 40);
        // Alpha 0 -> putih, alpha 255 -> warna asli.
        let frame = prepare_frame(&[0, 0, 0, 0, 255, 0, 0, 255], 2, 1, 2, 2);
        assert_eq!(&frame[0..4], &[255, 255, 255, 255]);
        assert_eq!(&frame[4..8], &[255, 0, 0, 255]);
    }
}

/// WebP stiker bersuara native WA: animasi 512x512 maks 500 KB.
/// Video/GIF di-encode ffmpeg libwebp_anim (crop persegi, fps 15,
/// potong 10 dtk) dengan quality/fps stepdown sampai muat; WebP
/// animasi yang sudah muat dipakai apa adanya, yang kegedean
/// di-decode frame-nya di Rust (ffmpeg tidak bisa decode ANIM)
/// lalu di-encode ulang. Gambar statis -> WebP 512 (to_webp_sticker).
pub async fn sound_sticker_webp(bytes: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    const MAX: usize = 500 * 1024;
    if is_webp(&bytes) && webp_is_animated(&bytes) {
        if bytes.len() <= MAX {
            return Ok(bytes);
        }
        let (w, h, frames) = decode_animated_webp(&bytes)?;
        for (fps, q) in [(15u32, 45u32), (12, 32), (10, 22), (8, 14)] {
            let out = encode_rgba_webp(w, h, &frames, fps, q).await?;
            if out.len() <= MAX {
                return Ok(out);
            }
        }
        anyhow::bail!("stiker animasi terlalu besar (>500 KB) walau sudah dikompres");
    }
    if is_video(&bytes) || is_gif(&bytes) {
        for (fps, q) in [(15u32, 55u32), (15, 40), (12, 30), (10, 20), (8, 12)] {
            let vf = format!(
                "fps={fps},scale=512:512:force_original_aspect_ratio=increase,crop=512:512"
            );
            let q = q.to_string();
            let out = ffmpeg_pipe(
                &bytes,
                &[
                    "-t", "10", "-vf", &vf, "-an",
                    "-c:v", "libwebp_anim", "-loop", "0", "-lossless", "0",
                    "-q:v", &q, "-f", "webp",
                ],
            )
            .await?;
            if out.len() <= MAX {
                return Ok(out);
            }
        }
        anyhow::bail!("video terlalu ramai untuk stiker 500 KB, coba klip lebih pendek");
    }
    to_webp_sticker(bytes).await
}

/// Encode frame RGBA (stiker animasi hasil decode) -> WebP animasi
/// 512x512 via ffmpeg rawvideo + libwebp_anim.
async fn encode_rgba_webp(
    w: u32,
    h: u32,
    frames: &[(Vec<u8>, u32)],
    fps: u32,
    quality: u32,
) -> anyhow::Result<Vec<u8>> {
    // Resample ke fps target mengikuti durasi frame asli, maks 10 dtk.
    let mut schedule: Vec<usize> = Vec::new();
    let mut t_ms: u64 = 0;
    let mut shown: u64 = 0;
    for (i, (_, d)) in frames.iter().enumerate() {
        t_ms += *d as u64;
        if t_ms > 10_000 {
            break;
        }
        let target = (t_ms * fps as u64 + 500) / 1_000;
        schedule.extend(std::iter::repeat(i).take(target.saturating_sub(shown) as usize));
        shown = target;
    }
    if schedule.is_empty() {
        schedule.push(0);
    }
    let size = format!("{w}x{h}");
    let fps_s = fps.to_string();
    let q = quality.to_string();
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner", "-loglevel", "error",
            "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps_s,
            "-i", "pipe:0",
            "-vf", "scale=512:512:force_original_aspect_ratio=increase,crop=512:512",
            "-an", "-c:v", "libwebp_anim", "-loop", "0", "-lossless", "0",
            "-q:v", &q, "-f", "webp", "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| anyhow::anyhow!("ffmpeg tidak tersedia: {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin");
    let prepared: Vec<Vec<u8>> = schedule.iter().map(|&i| frames[i].0.clone()).collect();
    let writer = tokio::spawn(async move {
        for frame in &prepared {
            if stdin.write_all(frame).await.is_err() {
                break;
            }
        }
        let _ = stdin.shutdown().await;
    });
    let output = wait_ffmpeg(child).await?;
    let _ = writer.await;
    if !output.status.success() || output.stdout.is_empty() {
        anyhow::bail!(
            "ffmpeg gagal encode stiker animasi: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

/// Audio stiker bersuara: Ogg/Opus mono 48 kHz, potong 10 detik.
/// Return (opus, durasi_detik, waveform 64 byte amplitudo 0-100).
pub async fn sound_sticker_opus(bytes: Vec<u8>) -> anyhow::Result<(Vec<u8>, u32, Vec<u8>)> {
    // PCM 8 kHz mono buat durasi + waveform (sekalian validasi ada audio).
    let pcm = ffmpeg_pipe(
        &bytes,
        &["-t", "10", "-vn", "-ac", "1", "-ar", "8000", "-f", "s16le"],
    )
    .await
    .map_err(|_| anyhow::anyhow!("media tidak punya trek audio"))?;
    let samples = pcm.len() / 2;
    if samples < 800 {
        anyhow::bail!("audio terlalu pendek (<0,1 detik)");
    }
    let seconds = ((samples as f64 / 8000.0).round() as u32).clamp(1, 10);
    let waveform = waveform_from_pcm(&pcm, 64);
    let opus = ffmpeg_pipe(
        &bytes,
        &[
            "-t", "10", "-vn", "-c:a", "libopus", "-b:a", "48k",
            "-ac", "1", "-ar", "48000", "-f", "ogg",
        ],
    )
    .await?;
    Ok((opus, seconds, waveform))
}

/// Waveform gaya WA: N bucket amplitudo puncak diskala 0-100.
pub fn waveform_from_pcm(pcm_s16le: &[u8], buckets: usize) -> Vec<u8> {
    let samples: Vec<i16> = pcm_s16le
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect();
    if samples.is_empty() || buckets == 0 {
        return vec![0; buckets];
    }
    let per = (samples.len() / buckets).max(1);
    (0..buckets)
        .map(|i| {
            let start = (i * per).min(samples.len() - 1);
            let end = ((i + 1) * per).min(samples.len());
            let peak = samples[start..end.max(start + 1)]
                .iter()
                .map(|s| (*s as i32).unsigned_abs())
                .max()
                .unwrap_or(0);
            ((peak * 100) / 32768).min(100) as u8
        })
        .collect()
}

#[cfg(test)]
mod sound_sticker_media_tests {
    use super::*;

    #[test]
    fn waveform_bucket() {
        // 8000 sampel: separuh diam, separuh keras.
        let mut pcm = Vec::new();
        for i in 0..8000 {
            let v: i16 = if i < 4000 { 0 } else { 16000 };
            pcm.extend_from_slice(&v.to_le_bytes());
        }
        let wf = waveform_from_pcm(&pcm, 64);
        assert_eq!(wf.len(), 64);
        assert_eq!(wf[0], 0);
        assert!((45..=55).contains(&wf[63]));
    }

    #[tokio::test]
    async fn video_jadi_webp_animasi_dan_opus() {
        if Command::new("ffmpeg").arg("-version").output().await.is_err() {
            return; // ffmpeg tidak ada di mesin test
        }
        // Fixture: video 2 dtk testsrc + sine 440Hz.
        let out = Command::new("ffmpeg")
            .args([
                "-hide_banner", "-loglevel", "error",
                "-f", "lavfi", "-i", "testsrc=size=320x240:rate=15:duration=2",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=2",
                "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
                "-movflags", "frag_keyframe+empty_moov+default_base_moof",
                "-f", "mp4", "pipe:1",
            ])
            .output()
            .await
            .unwrap();
        assert!(out.status.success(), "fixture ffmpeg gagal");
        let video = out.stdout;

        let webp = sound_sticker_webp(video.clone()).await.unwrap();
        assert!(is_webp(&webp) && webp_is_animated(&webp));
        assert!(webp.len() <= 500 * 1024, "webp {} byte", webp.len());

        let (opus, seconds, waveform) = sound_sticker_opus(video).await.unwrap();
        assert!(opus.starts_with(b"OggS"));
        assert_eq!(seconds, 2);
        assert_eq!(waveform.len(), 64);
    }
}
