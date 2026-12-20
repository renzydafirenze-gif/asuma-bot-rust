//! .iqc (stiker quote dirender lokal), .toaudio (video -> audio),
//! .readvo (buka pesan sekali lihat dari quoted message).

use std::io::Cursor;
use std::process::Stdio;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use whatsapp_rust::prelude::*;

use crate::lib::handle::Ctx;
use crate::lib::setup;

// ---------------------------------------------------------------- iqc

const FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

fn load_font() -> anyhow::Result<FontVec> {
    for path in FONT_PATHS {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = FontVec::try_from_vec(bytes) {
                return Ok(font);
            }
        }
    }
    anyhow::bail!("font sistem tidak ditemukan (install fonts-dejavu-core)")
}

/// Bungkus teks per kata agar muat lebar maksimum (px) pada skala font.
fn wrap_text(font: &FontVec, scale: PxScale, text: &str, max_width: f32) -> Vec<String> {
    let scaled = font.as_scaled(scale);
    let width_of = |s: &str| -> f32 {
        s.chars()
            .map(|c| scaled.h_advance(font.glyph_id(c)))
            .sum()
    };
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if width_of(&candidate) <= max_width || line.is_empty() {
                line = candidate;
            } else {
                lines.push(line);
                line = word.to_string();
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn draw_text(
    img: &mut image::RgbaImage,
    font: &FontVec,
    scale: PxScale,
    text: &str,
    x0: f32,
    y_baseline: f32,
    color: [u8; 4],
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
                        pixel[i] = ((color[i] as f32 * coverage)
                            + (pixel[i] as f32 * (1.0 - coverage)))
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

fn rounded_rect(img: &mut image::RgbaImage, x: u32, y: u32, w: u32, h: u32, r: u32, color: [u8; 4]) {
    for py in y..y + h {
        for px in x..x + w {
            let cx = if px < x + r {
                x + r
            } else if px >= x + w - r {
                x + w - r - 1
            } else {
                px
            };
            let cy = if py < y + r {
                y + r
            } else if py >= y + h - r {
                y + h - r - 1
            } else {
                py
            };
            let dx = px as i64 - cx as i64;
            let dy = py as i64 - cy as i64;
            if dx * dx + dy * dy <= (r as i64) * (r as i64) {
                img.put_pixel(px, py, image::Rgba(color));
            }
        }
    }
}

/// Render bubble quote ala iPhone: latar transparan, bubble putih,
/// nama pengirim berwarna, teks hitam, jam kecil di kanan bawah.
pub fn render_iqc(name: &str, text: &str, time: &str) -> anyhow::Result<Vec<u8>> {
    let font = load_font()?;
    let width = 640u32;
    let padding = 36f32;
    let name_scale = PxScale::from(30.0);
    let text_scale = PxScale::from(34.0);
    let time_scale = PxScale::from(22.0);
    let max_text_width = width as f32 - padding * 2.0;
    let mut lines = wrap_text(&font, text_scale, text, max_text_width);
    lines.truncate(20);
    let line_height = 44f32;
    let height = (padding * 2.0 + 40.0 + lines.len() as f32 * line_height + 30.0) as u32;

    let mut img = image::RgbaImage::new(width, height);
    rounded_rect(&mut img, 4, 4, width - 8, height - 8, 36, [255, 255, 255, 255]);
    draw_text(
        &mut img,
        &font,
        name_scale,
        name,
        padding,
        padding + 30.0,
        [230, 126, 34, 255],
    );
    let mut y = padding + 40.0;
    for line in &lines {
        y += line_height;
        draw_text(&mut img, &font, text_scale, line, padding, y - 8.0, [20, 20, 20, 255]);
    }
    let scaled = font.as_scaled(time_scale);
    let time_width: f32 = time
        .chars()
        .map(|c| scaled.h_advance(font.glyph_id(c)))
        .sum();
    draw_text(
        &mut img,
        &font,
        time_scale,
        time,
        width as f32 - padding - time_width,
        height as f32 - padding + 6.0,
        [140, 140, 140, 255],
    );
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

pub async fn iqc(ctx: &Ctx) -> anyhow::Result<()> {
    // Teks dari argumen, atau dari pesan yang di-reply.
    let text = if !ctx.text.trim().is_empty() {
        ctx.text.trim().to_string()
    } else if let Some(q) = &ctx.m.quoted {
        q.text.trim().to_string()
    } else {
        String::new()
    };
    if text.chars().count() > 500 {
        return ctx.reply("❌ Teks terlalu panjang (maks 500 karakter).").await;
    }
    if text.is_empty() {
        return ctx
            .reply(format!(
                "📌 Contoh: {}iqc halo dunia\n(atau reply pesan teks dengan {}iqc)",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    }
    let name = if ctx.m.push_name.is_empty() {
        "Pengguna".to_string()
    } else {
        ctx.m.push_name.clone()
    };
    let time = chrono::Local::now().format("%H:%M").to_string();
    match render_iqc(&name, &text, &time) {
        Ok(png) => {
            setup::send_as_sticker(ctx.client(), ctx.chat(), png, "Asuma Bot", "ditss").await
        }
        Err(e) => ctx.reply(format!("❌ Gagal membuat stiker quote: {e}")).await,
    }
}

// ---------------------------------------------------------------- toaudio

async fn ffmpeg_to_mp3(input: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner", "-loglevel", "error", "-i", "pipe:0",
            "-vn", "-c:a", "libmp3lame", "-b:a", "128k", "-f", "mp3", "pipe:1",
        ])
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

pub async fn toaudio(ctx: &Ctx) -> anyhow::Result<()> {
    let (target_msg, mime) = match &ctx.m.quoted {
        Some(q) => (q.message.clone(), setup::media_mimetype(&q.message)),
        None => (
            (*ctx.m.message).clone(),
            setup::media_mimetype(&ctx.m.message),
        ),
    };
    if !mime.contains("video") && !mime.contains("audio") {
        return ctx
            .reply(format!(
                "❌ Reply video dengan {0}toaudio untuk mengubahnya jadi audio.",
                ctx.used_prefix
            ))
            .await;
    }
    let media = match setup::download_media(ctx.client(), &target_msg).await {
        Ok(m) => m,
        Err(_) => return ctx.reply("❌ Gagal mengunduh media").await,
    };
    match ffmpeg_to_mp3(&media).await {
        Ok(mp3) => setup::send_audio(ctx.client(), ctx.chat(), mp3, false).await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------- readvo

pub async fn readvo(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(quoted) = &ctx.m.quoted else {
        return ctx
            .reply(format!(
                "📌 Reply pesan sekali lihat (view once) dengan {}readvo",
                ctx.used_prefix
            ))
            .await;
    };
    let base = quoted.message.get_base_message();
    let is_vo = quoted.message.is_view_once();
    let mime = setup::media_mimetype(&quoted.message);
    if mime.is_empty() {
        // View once teks: tampilkan teksnya.
        if !quoted.text.is_empty() {
            return ctx
                .reply(format!("👁️ *View Once*\n\n{}", quoted.text))
                .await;
        }
        return ctx
            .reply("❌ Pesan yang di-reply tidak mengandung media/teks view once.")
            .await;
    }
    let caption = {
        let cap = base.get_caption().unwrap_or("").trim();
        if cap.is_empty() {
            "👁️ *View Once*".to_string()
        } else {
            format!("👁️ *View Once*\n\n{cap}")
        }
    };
    let _ = is_vo; // tetap dibuka walau bukan view once (reply media biasa)
    let bytes = match setup::download_media(ctx.client(), &quoted.message).await {
        Ok(b) => b,
        Err(e) => {
            return ctx
                .reply(format!(
                    "❌ Gagal mengunduh media view once (mungkin sudah kedaluwarsa): {e}"
                ))
                .await
        }
    };
    if mime.starts_with("image/") {
        setup::send_image(ctx.client(), ctx.chat(), bytes, Some(&caption)).await
    } else if mime.starts_with("video/") {
        setup::send_video(ctx.client(), ctx.chat(), bytes, Some(&caption), false).await
    } else if mime.starts_with("audio/") {
        setup::send_audio(ctx.client(), ctx.chat(), bytes, true).await
    } else {
        setup::send_document(
            ctx.client(),
            ctx.chat(),
            bytes,
            "viewonce",
            &mime,
            Some(&caption),
        )
        .await
    }
}
