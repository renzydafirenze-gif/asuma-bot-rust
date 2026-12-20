//! .brat — stiker teks gaya sampul album "brat", dirender lokal
//! (tanpa API): kanvas putih 512x512, teks hitam bold rata kiri,
//! leading rapat, ukuran font menyesuaikan panjang teks.
//! Kapitalisasi dipertahankan persis seperti yang diketik pengguna.

use std::io::Cursor;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

use crate::lib::handle::Ctx;
use crate::lib::setup;

const SIZE: u32 = 512;
/// Render 2x lalu diperkecil agar tepinya halus (seperti .iqc).
const SS: f32 = 2.0;
const MARGIN: f32 = 42.0;
const MAX_FONT: f32 = 150.0;
const MIN_FONT: f32 = 16.0;
/// Leading rapat khas brat.
const LEADING: f32 = 1.02;

const BOLD_FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
];
const FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

fn load_font() -> anyhow::Result<FontVec> {
    for path in BOLD_FONT_PATHS.iter().chain(FONT_PATHS) {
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
    text.chars()
        .map(|c| scaled.h_advance(font.glyph_id(c)))
        .sum()
}

/// Bungkus teks per kata agar muat lebar maksimum; kata yang lebih
/// lebar dari kanvas dipecah per karakter. Baris kosong dipertahankan.
fn wrap_text(font: &FontVec, scale: PxScale, text: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let mut chunks: Vec<String> = Vec::new();
            if text_width(font, scale, word) > max_width {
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
            } else {
                chunks.push(word.to_string());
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

fn draw_text(
    img: &mut image::RgbaImage,
    font: &FontVec,
    scale: PxScale,
    text: &str,
    x0: f32,
    y_baseline: f32,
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
                        pixel[i] = (pixel[i] as f32 * (1.0 - coverage)) as u8;
                    }
                    pixel[3] = 255;
                }
            });
        }
        caret += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

/// Render teks jadi PNG 512x512 putih, teks hitam bold rata kiri.
/// Ukuran font dicari terbesar yang masih muat (lebar + tinggi).
pub fn render_brat(text: &str) -> anyhow::Result<Vec<u8>> {
    let font = load_font()?;
    let text = text.trim();
    let avail_w = (SIZE as f32 - MARGIN * 2.0) * SS;
    let avail_h = (SIZE as f32 - MARGIN * 2.0) * SS;

    let mut chosen: Option<(f32, Vec<String>)> = None;
    let mut size = MAX_FONT;
    while size >= MIN_FONT {
        let scale = PxScale::from(size * SS);
        let lines = wrap_text(&font, scale, text, avail_w);
        let height = lines.len() as f32 * size * SS * LEADING;
        if height <= avail_h {
            chosen = Some((size, lines));
            break;
        }
        size -= 2.0;
    }
    let (size, mut lines) = chosen.unwrap_or_else(|| {
        let scale = PxScale::from(MIN_FONT * SS);
        (MIN_FONT, wrap_text(&font, scale, text, avail_w))
    });
    // Jaring pengaman: potong baris berlebih pada font terkecil.
    let max_lines = (avail_h / (size * SS * LEADING)).floor().max(1.0) as usize;
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }

    let canvas = (SIZE as f32 * SS) as u32;
    let mut img = image::RgbaImage::from_pixel(canvas, canvas, image::Rgba([255, 255, 255, 255]));
    let scale = PxScale::from(size * SS);
    let ascent = font.as_scaled(scale).ascent();
    let mut y = MARGIN * SS;
    for line in &lines {
        draw_text(&mut img, &font, scale, line, MARGIN * SS, y + ascent);
        y += size * SS * LEADING;
    }

    let img = image::imageops::resize(&img, SIZE, SIZE, image::imageops::FilterType::Lanczos3);
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.text.trim().is_empty() {
        return ctx
            .reply(format!(
                "⚠️ Contoh penggunaan:\n.{} DitssGanteng",
                ctx.command
            ))
            .await;
    }
    if ctx.text.chars().count() > 250 {
        return ctx.reply("⚠️ Karakter terbatas, maksimal 250!").await;
    }
    let png = match render_brat(&ctx.text) {
        Ok(p) => p,
        Err(_) => return ctx.reply("❌ Gagal membuat stiker. Coba lagi nanti.").await,
    };
    let author = format!("asuma multi device - {}", ctx.m.push_name);
    if setup::send_as_sticker(ctx.client(), ctx.chat(), png, &ctx.text, &author)
        .await
        .is_err()
    {
        return ctx.reply("❌ Gagal membuat stiker. Coba lagi nanti.").await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brat_render_valid_512_putih_ada_teks_hitam() {
        if load_font().is_err() {
            return; // mesin tanpa font sistem: lewati
        }
        let png = render_brat("brat").unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "harus PNG valid");
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((img.width(), img.height()), (512, 512));
        // Sudut-sudut putih.
        for (x, y) in [(0, 0), (511, 0), (0, 511), (511, 511)] {
            assert_eq!(img.get_pixel(x, y).0, [255, 255, 255, 255], "sudut {x},{y}");
        }
        // Ada piksel teks yang (hampir) hitam.
        let dark = img.pixels().filter(|p| p[0] < 60 && p[1] < 60 && p[2] < 60).count();
        assert!(dark > 500, "teks hitam harus tergambar, dark={dark}");
    }

    #[test]
    fn brat_teks_panjang_tetap_valid_dan_muat() {
        if load_font().is_err() {
            return;
        }
        let png = render_brat(&"ini teks brat yang cukup panjang ".repeat(7)).unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((img.width(), img.height()), (512, 512));
        // Teks tidak menyentuh tepi bawah kanvas (masih ada margin putih).
        let bottom_dark = (0..512)
            .filter(|&x| img.get_pixel(x, 511)[0] < 200)
            .count();
        assert_eq!(bottom_dark, 0);
    }

    #[test]
    fn brat_wrap_per_kata_dan_kata_panjang_dipecah() {
        let Ok(font) = load_font() else { return };
        let scale = PxScale::from(60.0);
        let lines = wrap_text(&font, scale, "halo dunia ini stiker brat", 300.0);
        assert!(lines.len() > 1, "harus membungkus: {lines:?}");
        for line in &lines {
            assert!(text_width(&font, scale, line) <= 300.0, "baris terlalu lebar: {line}");
        }
        // Satu kata sangat panjang dipecah per karakter, tetap muat.
        let lines = wrap_text(&font, scale, &"a".repeat(100), 300.0);
        assert!(lines.len() > 3);
        for line in &lines {
            assert!(text_width(&font, scale, line) <= 300.0);
        }
        assert_eq!(lines.concat(), "a".repeat(100), "tidak ada karakter hilang");
    }

    /// Render contoh ke /tmp untuk dicek visual manual.
    #[test]
    #[ignore]
    fn brat_contoh_visual() {
        std::fs::write("/tmp/brat-sample.png", render_brat("brat").unwrap()).unwrap();
        std::fs::write(
            "/tmp/brat-sample-long.png",
            render_brat("well well well bot rust ramnya cuma segini doang").unwrap(),
        )
        .unwrap();
    }
}
