//! .iqc (stiker quote dirender lokal), .toaudio (video -> audio),
//! .readvo (buka pesan sekali lihat dari quoted message).

use std::io::Cursor;
use std::process::Stdio;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use whatsapp_rust::prelude::*;
use whatsapp_rust::waproto::whatsapp as wa;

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
            // Kata yang lebih lebar dari bubble dipecah per karakter.
            let mut chunks: Vec<String> = Vec::new();
            if width_of(word) > max_width {
                let mut chunk = String::new();
                for c in word.chars() {
                    if width_of(&format!("{chunk}{c}")) > max_width && !chunk.is_empty() {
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
                if width_of(&candidate) <= max_width || line.is_empty() {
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

const BOLD_FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
];

fn load_bold_font() -> anyhow::Result<FontVec> {
    for path in BOLD_FONT_PATHS {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = FontVec::try_from_vec(bytes) {
                return Ok(font);
            }
        }
    }
    anyhow::bail!("font bold tidak ditemukan")
}

fn text_width(font: &FontVec, scale: PxScale, text: &str) -> f32 {
    let scaled = font.as_scaled(scale);
    text.chars()
        .map(|c| scaled.h_advance(font.glyph_id(c)))
        .sum()
}

fn truncate_to_width(font: &FontVec, scale: PxScale, text: &str, max_width: f32) -> String {
    if text_width(font, scale, text) <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        if text_width(font, scale, &format!("{out}{c}…")) > max_width {
            break;
        }
        out.push(c);
    }
    format!("{out}…")
}

fn fill_circle(img: &mut image::RgbaImage, cx: f32, cy: f32, r: f32, color: [u8; 4]) {
    let x0 = (cx - r).floor().max(0.0) as u32;
    let x1 = ((cx + r).ceil() as u32).min(img.width());
    let y0 = (cy - r).floor().max(0.0) as u32;
    let y1 = ((cy + r).ceil() as u32).min(img.height());
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            if dx * dx + dy * dy <= r * r {
                img.put_pixel(px, py, image::Rgba(color));
            }
        }
    }
}

/// Garis kapsul (ujung membulat) dari (x1,y1) ke (x2,y2).
fn draw_line(img: &mut image::RgbaImage, x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: [u8; 4]) {
    let r = thickness / 2.0;
    let x0 = (x1.min(x2) - r).floor().max(0.0) as u32;
    let x_end = ((x1.max(x2) + r).ceil() as u32).min(img.width());
    let y0 = (y1.min(y2) - r).floor().max(0.0) as u32;
    let y_end = ((y1.max(y2) + r).ceil() as u32).min(img.height());
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len2 = dx * dx + dy * dy;
    for py in y0..y_end {
        for px in x0..x_end {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let t = if len2 == 0.0 {
                0.0
            } else {
                (((fx - x1) * dx + (fy - y1) * dy) / len2).clamp(0.0, 1.0)
            };
            let (cx, cy) = (x1 + t * dx, y1 + t * dy);
            if (fx - cx).powi(2) + (fy - cy).powi(2) <= r * r {
                img.put_pixel(px, py, image::Rgba(color));
            }
        }
    }
}

/// Busur setengah lingkaran atas (untuk wifi / mic), pusat (cx, cy).
fn draw_arc(img: &mut image::RgbaImage, cx: f32, cy: f32, radius: f32, thickness: f32, color: [u8; 4]) {
    let outer = radius + thickness / 2.0;
    let inner = radius - thickness / 2.0;
    let x0 = (cx - outer).floor().max(0.0) as u32;
    let x1 = ((cx + outer).ceil() as u32).min(img.width());
    let y0 = (cy - outer).floor().max(0.0) as u32;
    let y1 = (cy.ceil() as u32).min(img.height());
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            let d2 = dx * dx + dy * dy;
            if dy <= 0.0 && d2 <= outer * outer && d2 >= inner * inner {
                img.put_pixel(px, py, image::Rgba(color));
            }
        }
    }
}

/// Busur setengah lingkaran bawah (bentuk U, untuk ikon mic).
fn draw_arc_bottom(img: &mut image::RgbaImage, cx: f32, cy: f32, radius: f32, thickness: f32, color: [u8; 4]) {
    let outer = radius + thickness / 2.0;
    let inner = radius - thickness / 2.0;
    let x0 = (cx - outer).floor().max(0.0) as u32;
    let x1 = ((cx + outer).ceil() as u32).min(img.width());
    let y0 = (cy.floor() as u32).min(img.height());
    let y1 = ((cy + outer).ceil() as u32).min(img.height());
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            let d2 = dx * dx + dy * dy;
            if dy >= 0.0 && d2 <= outer * outer && d2 >= inner * inner {
                img.put_pixel(px, py, image::Rgba(color));
            }
        }
    }
}

fn fill_polygon(img: &mut image::RgbaImage, points: &[(f32, f32)], color: [u8; 4]) {
    if points.len() < 3 {
        return;
    }
    let min_y = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let max_y = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    let y0 = min_y.floor().max(0.0) as u32;
    let y1 = (max_y.ceil() as u32).min(img.height());
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        let mut nodes: Vec<f32> = Vec::new();
        for i in 0..points.len() {
            let (x1, y1) = points[i];
            let (x2, y2) = points[(i + 1) % points.len()];
            if (y1 <= fy && y2 > fy) || (y2 <= fy && y1 > fy) {
                nodes.push(x1 + (fy - y1) / (y2 - y1) * (x2 - x1));
            }
        }
        nodes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in nodes.chunks(2) {
            if pair.len() == 2 {
                let xa = pair[0].ceil().max(0.0) as u32;
                let xb = (pair[1].floor() as u32).min(img.width().saturating_sub(1));
                for px in xa..=xb {
                    img.put_pixel(px, py, image::Rgba(color));
                }
            }
        }
    }
}

/// Emoji reaksi pill: Twemoji (CC-BY 4.0, https://twemoji.twitter.com),
/// 72x72 PNG tertanam sebagai byte di iqc_emoji.rs.
const IQC_EMOJIS: &[&[u8]] = &[
    super::iqc_emoji::EMOJI_1F44D, // 👍
    super::iqc_emoji::EMOJI_2764,  // ❤️
    super::iqc_emoji::EMOJI_1F602, // 😂
    super::iqc_emoji::EMOJI_1F62E, // 😮
    super::iqc_emoji::EMOJI_1F622, // 😢
    super::iqc_emoji::EMOJI_1F64F, // 🙏
];

fn blend_pixel(img: &mut image::RgbaImage, px: u32, py: u32, color: [u8; 4]) {
    if px >= img.width() || py >= img.height() {
        return;
    }
    let a = color[3] as f32 / 255.0;
    let p = img.get_pixel_mut(px, py);
    for i in 0..3 {
        p[i] = (color[i] as f32 * a + p[i] as f32 * (1.0 - a)) as u8;
    }
    p[3] = 255;
}

/// Rounded rect dengan alpha blending (untuk panel kaca / pill).
fn rounded_rect_alpha(img: &mut image::RgbaImage, x: f32, y: f32, w: f32, h: f32, r: f32, color: [u8; 4]) {
    let x0 = x.floor().max(0.0) as u32;
    let y0 = y.floor().max(0.0) as u32;
    let x1 = ((x + w).ceil() as u32).min(img.width());
    let y1 = ((y + h).ceil() as u32).min(img.height());
    for py in y0..y1 {
        for px in x0..x1 {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let cx = fx.clamp(x + r, x + w - r);
            let cy = fy.clamp(y + r, y + h - r);
            if (fx - cx).powi(2) + (fy - cy).powi(2) <= r * r {
                blend_pixel(img, px, py, color);
            }
        }
    }
}

fn stroke_polyline(img: &mut image::RgbaImage, pts: &[(f32, f32)], thickness: f32, color: [u8; 4], close: bool) {
    let n = pts.len();
    let segs = if close { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let (x1, y1) = pts[i];
        let (x2, y2) = pts[(i + 1) % n];
        draw_line(img, x1, y1, x2, y2, thickness, color);
    }
}

/// Outline rounded rect (ikon salin / ucapkan).
fn rounded_rect_outline(img: &mut image::RgbaImage, x: f32, y: f32, w: f32, h: f32, r: f32, thickness: f32, color: [u8; 4]) {
    // tepi lurus
    draw_line(img, x + r, y, x + w - r, y, thickness, color);
    draw_line(img, x + r, y + h, x + w - r, y + h, thickness, color);
    draw_line(img, x, y + r, x, y + h - r, thickness, color);
    draw_line(img, x + w, y + r, x + w, y + h - r, thickness, color);
    // sudut: busur seperempat
    for (cx, cy, start) in [
        (x + r, y + r, std::f32::consts::PI),
        (x + w - r, y + r, -std::f32::consts::FRAC_PI_2),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, std::f32::consts::FRAC_PI_2),
    ] {
        let steps = 12;
        let mut prev: Option<(f32, f32)> = None;
        for i in 0..=steps {
            let a = start + (i as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
            let p = (cx + r * a.cos(), cy + r * a.sin());
            if let Some(q) = prev {
                draw_line(img, q.0, q.1, p.0, p.1, thickness, color);
            }
            prev = Some(p);
        }
    }
}

/// Ikon menu konteks WA iOS (digambar garis, ukuran ~44 satuan logis).
fn draw_menu_icon(img: &mut image::RgbaImage, kind: &str, cx: f32, cy: f32, u: f32, color: [u8; 4]) {
    let t = 3.4 * u;
    match kind {
        "star" => {
            let mut pts = Vec::new();
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { 21.0 * u } else { 8.6 * u };
                pts.push((cx + r * a.cos(), cy + r * a.sin()));
            }
            stroke_polyline(img, &pts, t, color, true);
        }
        "reply" | "forward" => {
            let dir = if kind == "reply" { -1.0 } else { 1.0 };
            // kepala panah di sisi dir, badan: garis lurus lalu melengkung turun
            let tip = (cx + dir * 19.0 * u, cy - 6.0 * u);
            draw_line(img, tip.0, tip.1, cx + dir * 5.0 * u, cy - 19.0 * u, t, color);
            draw_line(img, tip.0, tip.1, cx + dir * 5.0 * u, cy + 7.0 * u, t, color);
            let mut pts = vec![tip, (cx - dir * 7.0 * u, cy - 6.0 * u)];
            for i in 1..=12 {
                let a = -std::f32::consts::FRAC_PI_2
                    + (i as f32 / 12.0) * std::f32::consts::PI;
                pts.push((
                    cx - dir * 7.0 * u - dir * 11.0 * u * a.cos(),
                    cy + 5.0 * u + 11.0 * u * a.sin(),
                ));
            }
            pts.push((cx + dir * 2.0 * u, cy + 16.0 * u));
            stroke_polyline(img, &pts, t, color, false);
        }
        "copy" => {
            rounded_rect_outline(img, cx - 6.0 * u, cy - 19.0 * u, 25.0 * u, 25.0 * u, 6.0 * u, t, color);
            rounded_rect_outline(img, cx - 19.0 * u, cy - 6.0 * u, 25.0 * u, 25.0 * u, 6.0 * u, t, color);
        }
        "chat" => {
            rounded_rect_outline(img, cx - 20.0 * u, cy - 17.0 * u, 40.0 * u, 30.0 * u, 8.0 * u, t, color);
            draw_line(img, cx - 10.0 * u, cy + 13.0 * u, cx - 12.0 * u, cy + 21.0 * u, t, color);
            draw_line(img, cx - 12.0 * u, cy + 21.0 * u, cx + 2.0 * u, cy + 13.0 * u, t, color);
        }
        "warn" => {
            let pts = [
                (cx, cy - 20.0 * u),
                (cx + 21.0 * u, cy + 16.0 * u),
                (cx - 21.0 * u, cy + 16.0 * u),
            ];
            stroke_polyline(img, &pts, t, color, true);
            draw_line(img, cx, cy - 6.0 * u, cx, cy + 6.0 * u, t, color);
            fill_circle(img, cx, cy + 11.5 * u, 2.2 * u, color);
        }
        "trash" => {
            draw_line(img, cx - 18.0 * u, cy - 13.0 * u, cx + 18.0 * u, cy - 13.0 * u, t, color);
            stroke_polyline(
                img,
                &[
                    (cx - 7.0 * u, cy - 13.0 * u),
                    (cx - 7.0 * u, cy - 19.0 * u),
                    (cx + 7.0 * u, cy - 19.0 * u),
                    (cx + 7.0 * u, cy - 13.0 * u),
                ],
                t,
                color,
                false,
            );
            stroke_polyline(
                img,
                &[
                    (cx - 14.0 * u, cy - 13.0 * u),
                    (cx - 12.0 * u, cy + 17.0 * u),
                    (cx + 12.0 * u, cy + 17.0 * u),
                    (cx + 14.0 * u, cy - 13.0 * u),
                ],
                t,
                color,
                false,
            );
            draw_line(img, cx - 5.0 * u, cy - 5.0 * u, cx - 4.0 * u, cy + 10.0 * u, t, color);
            draw_line(img, cx + 5.0 * u, cy - 5.0 * u, cx + 4.0 * u, cy + 10.0 * u, t, color);
        }
        _ => {}
    }
}

/// Render fake chat iQC gaya WhatsApp iOS dark-mode: menu konteks
/// long-press (pill reaksi + bubble + menu kaca) di atas latar chat blur.
/// Layout/warna diporting dari iqc-maker v1.0.14 (MIT, Lynxcode-id)
/// tema 'whatsapp'; font DejaVu, emoji Twemoji CC-BY 4.0.
/// Digambar 2x lalu diperkecil agar tepinya halus (anti-alias).
pub fn render_iqc(_name: &str, text: &str, time: &str) -> anyhow::Result<Vec<u8>> {
    let font = load_font()?;
    let bold = load_bold_font().unwrap_or_else(|_| load_font().expect("font"));
    const SS: f32 = 2.0;
    let s = |v: f32| v * SS;
    let width = 750u32;
    let w = (width as f32 * SS) as u32;

    // --- ukur teks bubble ---
    let text_scale = PxScale::from(s(34.0));
    let line_height = s(44.0);
    let bubble_max_w = s(560.0);
    let pad_x = s(26.0);
    let mut lines = wrap_text(&font, text_scale, text, bubble_max_w - pad_x * 2.0);
    if lines.len() > 20 {
        lines.truncate(20);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    let text_w = lines
        .iter()
        .map(|l| text_width(&font, text_scale, l))
        .fold(0f32, f32::max);
    let time_w = text_width(&font, PxScale::from(s(24.0)), time);
    let bubble_w = (text_w.max(time_w + s(30.0)) + pad_x * 2.0).clamp(s(120.0), bubble_max_w);
    let bubble_h = lines.len() as f32 * line_height + s(20.0) + s(36.0);

    // --- layout vertikal (satuan logis 750px) ---
    let margin = s(28.0);
    let pill_y = s(440.0);
    let pill_h = s(92.0);
    let bubble_y = pill_y + pill_h + s(28.0);
    let menu_y = bubble_y + bubble_h + s(22.0);
    let row_h = s(88.0);
    let menu_h = row_h * 7.0;
    let height_logis = (menu_y + menu_h + s(56.0)) / SS;
    let h = (height_logis * SS) as u32;

    // --- latar: chat gelap blur ---
    let mut bg = image::RgbaImage::from_pixel(w, h, image::Rgba([11, 17, 21, 255]));
    // header chat
    rounded_rect_alpha(&mut bg, 0.0, s(64.0), w as f32, s(96.0), 0.0, [31, 44, 52, 255]);
    fill_circle(&mut bg, s(120.0), s(112.0), s(34.0), [160, 170, 175, 255]);
    rounded_rect_alpha(&mut bg, s(180.0), s(92.0), s(220.0), s(26.0), s(13.0), [120, 135, 142, 255]);
    rounded_rect_alpha(&mut bg, s(180.0), s(128.0), s(140.0), s(18.0), s(9.0), [90, 105, 112, 255]);
    // bubble-bubble chat di belakang
    let out_green = [0, 92, 75, 255];
    let in_gray = [31, 44, 52, 255];
    rounded_rect_alpha(&mut bg, s(360.0), s(200.0), s(350.0), s(150.0), s(24.0), out_green);
    rounded_rect_alpha(&mut bg, s(28.0), s(385.0), s(300.0), s(64.0), s(20.0), in_gray);
    rounded_rect_alpha(&mut bg, s(210.0), bubble_y - s(10.0), s(512.0), s(190.0), s(24.0), out_green);
    rounded_rect_alpha(&mut bg, s(430.0), menu_y + s(330.0), s(292.0), s(210.0), s(24.0), out_green);
    rounded_rect_alpha(&mut bg, s(470.0), menu_y + menu_h - s(60.0), s(252.0), s(150.0), s(24.0), out_green);
    // blur murah: perkecil 6x, blur ringan, besarkan lagi
    let small = image::imageops::resize(&bg, w / 6, h / 6, image::imageops::FilterType::Triangle);
    let small = image::imageops::blur(&small, 2.0);
    let mut img = image::imageops::resize(&small, w, h, image::imageops::FilterType::Triangle);
    // gelapkan latar (overlay hitam 38% ala iqc-maker)
    for p in img.pixels_mut() {
        for i in 0..3 {
            p[i] = (p[i] as f32 * 0.62) as u8;
        }
    }

    let white = [255, 255, 255, 255];

    // --- status bar iOS: sinyal + carrier kiri, jam tengah, wifi + baterai kanan ---
    for i in 0..4 {
        let bh = s(9.0 + i as f32 * 5.0);
        rounded_rect(
            &mut img,
            (s(28.0) + i as f32 * s(13.0)) as u32,
            (s(44.0) - bh) as u32,
            s(8.0) as u32,
            bh as u32,
            s(2.0) as u32,
            white,
        );
    }
    draw_text(&mut img, &bold, PxScale::from(s(27.0)), "TRI LTE", s(88.0), s(44.0), white);
    let clock_scale = PxScale::from(s(30.0));
    let clock_w = text_width(&bold, clock_scale, time);
    draw_text(&mut img, &bold, clock_scale, time, (w as f32 - clock_w) / 2.0, s(45.0), white);
    // wifi
    for r in [s(16.0), s(9.5)] {
        draw_arc(&mut img, s(572.0), s(46.0), r, s(4.5), white);
    }
    fill_circle(&mut img, s(572.0), s(44.0), s(3.6), white);
    // persen + baterai
    let pct = "86%";
    let pct_scale = PxScale::from(s(27.0));
    let pct_w = text_width(&font, pct_scale, pct);
    draw_text(&mut img, &font, pct_scale, pct, s(656.0) - pct_w, s(44.0), white);
    rounded_rect_alpha(&mut img, s(664.0), s(24.0), s(48.0), s(23.0), s(7.0), [255, 255, 255, 140]);
    rounded_rect_alpha(&mut img, s(666.0), s(26.0), s(44.0), s(19.0), s(5.0), [20, 24, 28, 255]);
    rounded_rect_alpha(&mut img, s(668.0), s(28.0), s(34.0), s(15.0), s(3.5), white);
    rounded_rect_alpha(&mut img, s(714.0), s(31.0), s(4.0), s(9.0), s(2.0), [255, 255, 255, 140]);

    // --- pill reaksi ---
    let pill_w = s(640.0);
    rounded_rect_alpha(&mut img, margin, pill_y, pill_w, pill_h, pill_h / 2.0, [44, 44, 46, 242]);
    rounded_rect_alpha(&mut img, margin, pill_y, pill_w, s(2.0), s(1.0), [255, 255, 255, 26]);
    let emoji_size = s(62.0) as u32;
    for (i, bytes) in IQC_EMOJIS.iter().enumerate() {
        if let Ok(emoji) = image::load_from_memory(bytes) {
            let emoji = image::imageops::resize(
                &emoji.to_rgba8(),
                emoji_size,
                emoji_size,
                image::imageops::FilterType::Lanczos3,
            );
            let ex = margin + s(34.0) + i as f32 * s(98.0);
            let ey = pill_y + (pill_h - emoji_size as f32) / 2.0;
            image::imageops::overlay(&mut img, &emoji, ex as i64, ey as i64);
        }
    }

    // --- bubble pesan masuk ---
    rounded_rect_alpha(&mut img, margin, bubble_y, bubble_w, bubble_h, s(26.0), [38, 38, 42, 255]);
    let mut y = bubble_y + s(12.0);
    for line in &lines {
        y += line_height;
        draw_text(&mut img, &font, text_scale, line, margin + pad_x, y - s(10.0), white);
    }
    draw_text(
        &mut img,
        &font,
        PxScale::from(s(24.0)),
        time,
        margin + bubble_w - pad_x - time_w,
        bubble_y + bubble_h - s(16.0),
        [141, 141, 146, 255],
    );

    // --- menu konteks kaca ---
    let menu_w = s(540.0);
    rounded_rect_alpha(&mut img, margin, menu_y, menu_w, menu_h, s(28.0), [36, 36, 38, 238]);
    rounded_rect_alpha(&mut img, margin, menu_y, menu_w, s(2.0), s(1.0), [255, 255, 255, 30]);
    let rows: [(&str, &str, bool); 7] = [
        ("Beri Bintang", "star", false),
        ("Balas", "reply", false),
        ("Teruskan", "forward", false),
        ("Salin", "copy", false),
        ("Ucapkan", "chat", false),
        ("Laporkan", "warn", false),
        ("Hapus", "trash", true),
    ];
    let label_scale = PxScale::from(s(34.0));
    for (i, (label, icon, danger)) in rows.iter().enumerate() {
        let ry = menu_y + i as f32 * row_h;
        let color = if *danger { [255, 69, 58, 255] } else { white };
        draw_text(
            &mut img,
            &font,
            label_scale,
            label,
            margin + s(36.0),
            ry + row_h / 2.0 + s(12.0),
            color,
        );
        draw_menu_icon(
            &mut img,
            icon,
            margin + menu_w - s(58.0),
            ry + row_h / 2.0,
            SS,
            color,
        );
        if i + 1 < rows.len() {
            rounded_rect_alpha(
                &mut img,
                margin,
                ry + row_h - s(1.0),
                menu_w,
                s(1.6),
                0.0,
                [255, 255, 255, 24],
            );
        }
    }

    // perkecil dari supersample ke ukuran akhir
    let img = image::imageops::resize(
        &img,
        width,
        height_logis as u32,
        image::imageops::FilterType::Lanczos3,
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

/// Pilih sumber media .rvo: pesan asli dari cache bot bila ada,
/// selain itu salinan quoted. Salinan quoted view-once dari WhatsApp
/// mediaKey/url/directPath-nya dilucuti (privasi), jadi mengunduh
/// dari quoted saja hampir selalu gagal — pesan asli yang diterima
/// bot (ter-cache saat masuk) yang punya kunci unduhan lengkap.
/// Return (pesan, dari_cache).
pub fn pick_rvo_source(
    cached: Option<wa::Message>,
    quoted: &wa::Message,
) -> (wa::Message, bool) {
    match cached {
        Some(msg) => (msg, true),
        None => (quoted.clone(), false),
    }
}

pub async fn readvo(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(quoted) = &ctx.m.quoted else {
        return ctx
            .reply(format!(
                "📌 Reply pesan sekali lihat (view once) dengan {}readvo",
                ctx.used_prefix
            ))
            .await;
    };
    // Pesan asli dari cache (stanza_id quoted = id pesan asli).
    let cached = if quoted.id.is_empty() {
        None
    } else {
        ctx.state
            .peek_cached_message(&ctx.m.chat.to_string(), &quoted.id)
            .map(|c| c.message)
    };
    eprintln!(
        "[rvo] cache {} chat={} id={}",
        if cached.is_some() { "hit" } else { "miss" },
        ctx.m.chat,
        quoted.id
    );
    let (source, from_cache) = pick_rvo_source(cached, &quoted.message);
    let base = source.get_base_message();
    let mime = setup::media_mimetype(&source);
    if mime.is_empty() {
        // View once teks: tampilkan teksnya.
        let text = crate::core::serialize::extract_body(&source);
        let text = if text.is_empty() { quoted.text.clone() } else { text };
        if !text.is_empty() {
            return ctx.reply(format!("👁️ *View Once*\n\n{text}")).await;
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
    let bytes = match setup::download_media(ctx.client(), &source).await {
        Ok(b) => b,
        Err(e) => {
            let hint = if from_cache {
                "mungkin sudah kedaluwarsa di server WhatsApp"
            } else {
                "pesan aslinya tidak ada di cache bot (pesan masuk sebelum bot online / cache sudah terbuang), dan salinan quoted view-once tidak membawa kunci unduhan"
            };
            return ctx
                .reply(format!("❌ Gagal mengunduh media view once: {hint}. ({e})"))
                .await;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn dims(png: &[u8]) -> (u32, u32) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "harus PNG valid");
        let img = image::load_from_memory(png).expect("PNG bisa dibaca");
        (img.width(), img.height())
    }

    #[test]
    fn iqc_render_pendek_valid() {
        if load_font().is_err() {
            return; // mesin tanpa font sistem: lewati
        }
        let png = render_iqc("Renzy", "halo dunia", "13:42").unwrap();
        let (w, h) = dims(&png);
        assert_eq!(w, 750);
        assert!((1100..1600).contains(&h), "tinggi pendek masuk akal: {h}");
    }

    #[test]
    fn iqc_teks_panjang_membungkus_dan_lebih_tinggi() {
        if load_font().is_err() {
            return;
        }
        let pendek = render_iqc("Renzy", "halo", "13:42").unwrap();
        let panjang = render_iqc(
            "Renzy",
            &"ini pesan yang sangat panjang ".repeat(12),
            "13:42",
        )
        .unwrap();
        let (_, h_pendek) = dims(&pendek);
        let (w, h_panjang) = dims(&panjang);
        assert_eq!(w, 750);
        assert!(h_panjang > h_pendek + 200, "{h_panjang} vs {h_pendek}");
    }

    #[test]
    fn iqc_kata_sangat_panjang_dipecah() {
        let Ok(font) = load_font() else { return };
        let lines = wrap_text(&font, PxScale::from(38.0), &"a".repeat(200), 400.0);
        assert!(lines.len() > 3);
        for line in &lines {
            assert!(text_width(&font, PxScale::from(38.0), line) <= 400.0);
        }
    }

    /// Render contoh ke /tmp untuk dicek visual manual.
    #[test]
    #[ignore]
    fn iqc_contoh_visual() {
        let png = render_iqc(
            "Renzy",
            "well well well, bot Rust RAM-nya cuma 2,6 MB wkwk gacor parah ini mah",
            "13:42",
        )
        .unwrap();
        std::fs::write("/home/hatch/workspace/iqc-sample2.png", png).unwrap();
        let png2 = render_iqc("Abyan", "halo", "09:41").unwrap();
        std::fs::write("/home/hatch/workspace/iqc-sample2-short.png", png2).unwrap();
    }

    #[test]
    fn rvo_sumber_dari_cache() {
        // Quoted view-once: wrapper V2, media tanpa mediaKey (dilucuti WA).
        let mut img = wa::message::ImageMessage::default();
        img.mimetype = Some("image/jpeg".into());
        img.view_once = Some(true);
        let mut inner = wa::Message::default();
        inner.image_message = MessageField::some(img);
        let mut quoted = wa::Message::default();
        let mut fp = wa::message::FutureProofMessage::default();
        fp.message = MessageField::some(inner);
        quoted.view_once_message_v2 = MessageField::some(fp);
        assert!(quoted.is_view_once());
        assert_eq!(setup::media_mimetype(&quoted), "image/jpeg");

        // Tanpa cache: jatuh ke quoted.
        let (src, from_cache) = pick_rvo_source(None, &quoted);
        assert!(!from_cache);
        assert!(src.is_view_once());

        // Dengan cache: pesan asli (punya mediaKey) yang dipakai.
        let mut img2 = wa::message::ImageMessage::default();
        img2.mimetype = Some("image/jpeg".into());
        img2.view_once = Some(true);
        img2.media_key = Some(vec![7u8; 32]);
        let mut original = wa::Message::default();
        original.image_message = MessageField::some(img2);
        let (src, from_cache) = pick_rvo_source(Some(original), &quoted);
        assert!(from_cache);
        let key = src
            .get_base_message()
            .image_message
            .as_option()
            .and_then(|m| m.media_key.clone());
        assert_eq!(key, Some(vec![7u8; 32]));
    }
}
