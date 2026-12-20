//! .cekexif (alias .exif/.metadata): reply gambar/video/dokumen ->
//! metadata dibaca lokal, tanpa API (order Renzy 2026-12-20
//! "tambahin fitur cekexif").
//!
//! - Gambar: EXIF (kamadak-exif) — kamera, tanggal, GPS + link
//!   Maps, exposure, f-number, ISO, focal length, dimensi,
//!   software, orientasi. Catatan: foto yang dikirim sebagai
//!   gambar biasa EXIF-nya dihapus WhatsApp; kirim sebagai
//!   dokumen agar utuh.
//! - Video/audio: ffprobe (codec, resolusi, fps, durasi, bitrate,
//!   creation_time, tag lokasi bila ada).
//! - Stiker WebP: EXIF pack/author JSON khas WhatsApp.
//! - Dokumen/lainnya: tipe file dari magic bytes, ukuran, sha256.
//!
//! Privasi: hanya metadata media yang di-reply di chat itu.

use std::io::Cursor;

use sha2::{Digest, Sha256};
use whatsapp_rust::prelude::MessageExt as _;

use crate::lib::handle::Ctx;
use crate::lib::setup;

pub const COMMANDS: &[&str] = &["cekexif", "exif", "metadata"];

const MAX_MEDIA: usize = 64 * 1024 * 1024;

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if !COMMANDS.contains(&ctx.command.as_str()) {
        return Ok(false);
    }
    cek_exif(ctx).await?;
    Ok(true)
}

async fn cek_exif(ctx: &Ctx) -> anyhow::Result<()> {
    // Target: media yang di-reply, atau media sendiri bila perintah
    // ditulis sebagai caption.
    let (msg, quoted_id) = if let Some(q) = &ctx.m.quoted {
        if setup::media_mimetype(&q.message).is_empty() {
            return ctx
                .reply("📌 Reply gambar/video/dokumen/stiker dengan `.cekexif` buat lihat metadatanya.")
                .await;
        }
        (q.message.clone(), q.id.clone())
    } else if !setup::media_mimetype(&ctx.m.message).is_empty() {
        ((*ctx.m.message).clone(), String::new())
    } else {
        return ctx
            .reply("📌 Reply gambar/video/dokumen/stiker dengan `.cekexif` buat lihat metadatanya.")
            .await;
    };
    let mime = setup::media_mimetype(&msg);
    let file_name = msg
        .get_base_message()
        .document_message
        .as_option()
        .and_then(|d| d.file_name.clone());

    let _ = ctx.m.react("⏳").await;
    let bytes = download_with_cache(ctx, &msg, &quoted_id).await?;
    if bytes.len() > MAX_MEDIA {
        anyhow::bail!("media melebihi 64 MB, tidak dicek.");
    }
    let text = describe(&bytes, &mime, file_name.as_deref()).await;
    ctx.reply(text).await
}

/// Unduh media; bila salinan quoted kehilangan kunci unduhan,
/// coba pesan asli dari cache bot (pola .rvo/.tovid).
async fn download_with_cache(
    ctx: &Ctx,
    msg: &whatsapp_rust::waproto::whatsapp::Message,
    quoted_id: &str,
) -> anyhow::Result<Vec<u8>> {
    match setup::download_media(ctx.client(), msg).await {
        Ok(bytes) if !bytes.is_empty() => Ok(bytes),
        first => {
            if !quoted_id.is_empty() {
                if let Some(cached) = ctx
                    .state
                    .peek_cached_message(&ctx.m.chat.to_string(), quoted_id)
                {
                    if let Ok(bytes) =
                        setup::download_media(ctx.client(), &cached.message).await
                    {
                        if !bytes.is_empty() {
                            return Ok(bytes);
                        }
                    }
                }
            }
            match first {
                Ok(_) => anyhow::bail!("media hasil unduhan kosong"),
                Err(e) => Err(anyhow::anyhow!("gagal mengunduh media: {e}")),
            }
        }
    }
}

/// Susun laporan metadata sesuai jenis file (magic bytes dulu,
/// mimetype WhatsApp sebagai cadangan).
pub async fn describe(bytes: &[u8], mime: &str, file_name: Option<&str>) -> String {
    let kind = sniff(bytes);
    let mut out = String::from("🔍 *CEK EXIF / METADATA*\n");
    if let Some(name) = file_name.filter(|n| !n.is_empty()) {
        out.push_str(&format!("\n📄 Nama file: {name}"));
    }
    out.push_str(&format!("\n🗂️ Tipe: {}", kind.label()));
    if !mime.is_empty() {
        out.push_str(&format!("\n🏷️ Mimetype: {mime}"));
    }
    out.push_str(&format!("\n💾 Ukuran: {}", fmt_bytes(bytes.len())));

    match kind {
        Kind::WebP => out.push_str(&describe_webp(bytes)),
        Kind::Jpeg | Kind::Png | Kind::Tiff | Kind::Heic | Kind::Gif => {
            out.push_str(&describe_image(bytes, kind))
        }
        Kind::Mp4 | Kind::Mov | Kind::Mkv | Kind::WebM | Kind::Avi | Kind::Mp3
        | Kind::Ogg | Kind::Wav | Kind::Flac | Kind::M4a => {
            out.push_str(&describe_av(bytes).await)
        }
        _ => {
            if mime.starts_with("image/") {
                out.push_str(&describe_image(bytes, kind));
            } else if mime.starts_with("video/") || mime.starts_with("audio/") {
                out.push_str(&describe_av(bytes).await);
            }
        }
    }

    out.push_str(&format!("\n🔑 SHA-256: `{}`", sha256_hex(bytes)));
    out
}

// ------------------------------------------------------------ sniff

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Jpeg,
    Png,
    Gif,
    WebP,
    Tiff,
    Heic,
    Mp4,
    Mov,
    Mkv,
    WebM,
    Avi,
    Mp3,
    Ogg,
    Wav,
    Flac,
    M4a,
    Pdf,
    Zip,
    Rar,
    SevenZip,
    Gzip,
    Exe,
    Elf,
    Other,
}

impl Kind {
    pub fn label(&self) -> &'static str {
        match self {
            Kind::Jpeg => "JPEG",
            Kind::Png => "PNG",
            Kind::Gif => "GIF",
            Kind::WebP => "WebP (stiker/gambar)",
            Kind::Tiff => "TIFF",
            Kind::Heic => "HEIC/HEIF",
            Kind::Mp4 => "MP4",
            Kind::Mov => "MOV (QuickTime)",
            Kind::Mkv => "Matroska (MKV)",
            Kind::WebM => "WebM",
            Kind::Avi => "AVI",
            Kind::Mp3 => "MP3",
            Kind::Ogg => "Ogg (Opus/Vorbis)",
            Kind::Wav => "WAV",
            Kind::Flac => "FLAC",
            Kind::M4a => "M4A (AAC)",
            Kind::Pdf => "PDF",
            Kind::Zip => "ZIP (atau APK/DOCX/XLSX)",
            Kind::Rar => "RAR",
            Kind::SevenZip => "7-Zip",
            Kind::Gzip => "GZIP",
            Kind::Exe => "EXE/DLL Windows",
            Kind::Elf => "ELF (binary Linux/Android)",
            Kind::Other => "tidak dikenal",
        }
    }
}

pub fn sniff(b: &[u8]) -> Kind {
    let starts = |magic: &[u8]| b.len() >= magic.len() && &b[..magic.len()] == magic;
    if starts(&[0xFF, 0xD8, 0xFF]) {
        return Kind::Jpeg;
    }
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Kind::Png;
    }
    if starts(b"GIF8") {
        return Kind::Gif;
    }
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        return Kind::WebP;
    }
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        return Kind::Wav;
    }
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"AVI " {
        return Kind::Avi;
    }
    if starts(b"II*\x00") || starts(b"MM\x00*") {
        return Kind::Tiff;
    }
    if b.len() >= 12 && &b[4..8] == b"ftyp" {
        let brand = &b[8..12];
        return match brand {
            b"qt  " => Kind::Mov,
            b"M4A " | b"M4B " | b"M4P " => Kind::M4a,
            b"heic" | b"heix" | b"hevc" | b"heim" | b"heis" | b"mif1" | b"mif2"
            | b"msf1" | b"avif" => Kind::Heic,
            _ => Kind::Mp4,
        };
    }
    if starts(&[0x1A, 0x45, 0xDF, 0xA3]) {
        // DocType membedakan WebM vs Matroska; cari di 4 KB pertama.
        let head = &b[..b.len().min(4096)];
        if head.windows(4).any(|w| w == b"webm") {
            return Kind::WebM;
        }
        return Kind::Mkv;
    }
    if starts(b"ID3") || starts(&[0xFF, 0xFB]) || starts(&[0xFF, 0xF3]) || starts(&[0xFF, 0xF2]) {
        return Kind::Mp3;
    }
    if starts(b"OggS") {
        return Kind::Ogg;
    }
    if starts(b"fLaC") {
        return Kind::Flac;
    }
    if starts(b"%PDF") {
        return Kind::Pdf;
    }
    if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") || starts(b"PK\x07\x08") {
        return Kind::Zip;
    }
    if starts(b"Rar!") {
        return Kind::Rar;
    }
    if starts(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Kind::SevenZip;
    }
    if starts(&[0x1F, 0x8B]) {
        return Kind::Gzip;
    }
    if starts(b"MZ") {
        return Kind::Exe;
    }
    if starts(&[0x7F, b'E', b'L', b'F']) {
        return Kind::Elf;
    }
    Kind::Other
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn fmt_bytes(n: usize) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.2} {}", UNITS[i])
    }
}

// ------------------------------------------------------------ gambar

fn describe_image(bytes: &[u8], _kind: Kind) -> String {
    let mut out = String::new();
    if let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format() {
        if let Ok((w, h)) = reader.into_dimensions() {
            out.push_str(&format!("\n📐 Dimensi: {w}×{h} px"));
        }
    }
    match read_exif(bytes) {
        Some(exif) => out.push_str(&format_exif(&exif)),
        None => {
            out.push_str(
                "\n\nℹ️ Tidak ada data EXIF di file ini.\n\
                 _Foto yang dikirim sebagai gambar biasa EXIF-nya dihapus WhatsApp — \
                 kirim sebagai dokumen agar metadata kamera/GPS tetap utuh._",
            );
        }
    }
    out
}

fn read_exif(bytes: &[u8]) -> Option<exif::Exif> {
    let mut cursor = Cursor::new(bytes);
    exif::Reader::new().read_from_container(&mut cursor).ok()
}

fn ascii_field(exif: &exif::Exif, tag: exif::Tag) -> Option<String> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    if let exif::Value::Ascii(ref v) = field.value {
        let s = v
            .first()
            .map(|b| String::from_utf8_lossy(b).trim().trim_matches('\0').trim().to_string())?;
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

fn rational_field(exif: &exif::Exif, tag: exif::Tag) -> Option<f64> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    match field.value {
        exif::Value::Rational(ref v) => v.first().map(|r| r.to_f64()),
        exif::Value::SRational(ref v) => v.first().map(|r| r.to_f64()),
        _ => None,
    }
}

fn int_field(exif: &exif::Exif, tag: exif::Tag) -> Option<u32> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    match field.value {
        exif::Value::Short(ref v) => v.first().map(|&n| n as u32),
        exif::Value::Long(ref v) => v.first().copied(),
        exif::Value::Byte(ref v) => v.first().map(|&n| n as u32),
        _ => None,
    }
}

/// DMS (derajat/menit/detik) + ref mata angin -> derajat desimal.
pub fn dms_to_decimal(dms: [f64; 3], ref_: &str) -> f64 {
    let v = dms[0] + dms[1] / 60.0 + dms[2] / 3600.0;
    if ref_.eq_ignore_ascii_case("S") || ref_.eq_ignore_ascii_case("W") {
        -v
    } else {
        v
    }
}

fn gps_coord(exif: &exif::Exif, tag: exif::Tag, ref_tag: exif::Tag) -> Option<f64> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    let exif::Value::Rational(ref v) = field.value else {
        return None;
    };
    if v.len() < 3 {
        return None;
    }
    let dms = [v[0].to_f64(), v[1].to_f64(), v[2].to_f64()];
    let ref_ = ascii_field(exif, ref_tag).unwrap_or_default();
    Some(dms_to_decimal(dms, &ref_))
}

pub fn fmt_exposure(sec: f64) -> String {
    if sec >= 1.0 {
        format!("{sec:.1} detik")
    } else if sec > 0.0 {
        format!("1/{} detik", (1.0 / sec).round() as u64)
    } else {
        "-".into()
    }
}

/// "2024:01:15 10:30:00" -> "15 Jan 2024, 10:30:00".
pub fn fmt_exif_datetime(s: &str) -> String {
    const BULAN: &[&str] = &[
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    let mut parts = s.split_whitespace();
    let (Some(date), time) = (parts.next(), parts.next().unwrap_or("")) else {
        return s.to_string();
    };
    let d: Vec<&str> = date.split(':').collect();
    if d.len() != 3 {
        return s.to_string();
    }
    let month: usize = d[1].parse().unwrap_or(0);
    if !(1..=12).contains(&month) {
        return s.to_string();
    }
    let day: u32 = d[2].parse().unwrap_or(0);
    if time.is_empty() {
        format!("{day} {} {}", BULAN[month - 1], d[0])
    } else {
        format!("{day} {} {}, {time}", BULAN[month - 1], d[0])
    }
}

fn orientation_text(n: u32) -> &'static str {
    match n {
        1 => "normal (0°)",
        2 => "cermin horizontal",
        3 => "terbalik (180°)",
        4 => "cermin vertikal",
        5 => "cermin + putar 270°",
        6 => "putar 90° CW (portrait)",
        7 => "cermin + putar 90°",
        8 => "putar 270° CW (portrait)",
        _ => "tidak dikenal",
    }
}

fn format_exif(exif: &exif::Exif) -> String {
    let mut out = String::from("\n\n📸 *EXIF KAMERA*");
    let mut any = false;
    let mut line = |out: &mut String, label: &str, value: String| {
        out.push_str(&format!("\n{label}: {value}"));
        any = true;
    };

    let make = ascii_field(exif, exif::Tag::Make);
    let model = ascii_field(exif, exif::Tag::Model);
    match (make, model) {
        (Some(mk), Some(md)) => {
            let cam = if md.to_lowercase().starts_with(&mk.to_lowercase()) {
                md
            } else {
                format!("{mk} {md}")
            };
            line(&mut out, "📷 Kamera", cam);
        }
        (Some(mk), None) => line(&mut out, "📷 Kamera", mk),
        (None, Some(md)) => line(&mut out, "📷 Kamera", md),
        (None, None) => {}
    }
    if let Some(lens) = ascii_field(exif, exif::Tag::LensModel) {
        line(&mut out, "🔭 Lensa", lens);
    }
    let dt = ascii_field(exif, exif::Tag::DateTimeOriginal)
        .or_else(|| ascii_field(exif, exif::Tag::DateTime));
    if let Some(dt) = dt {
        line(&mut out, "🕐 Tanggal foto", fmt_exif_datetime(&dt));
    }
    if let (Some(lat), Some(lon)) = (
        gps_coord(exif, exif::Tag::GPSLatitude, exif::Tag::GPSLatitudeRef),
        gps_coord(exif, exif::Tag::GPSLongitude, exif::Tag::GPSLongitudeRef),
    ) {
        if lat != 0.0 || lon != 0.0 {
            line(&mut out, "📍 GPS", format!("{lat:.6}, {lon:.6}"));
            out.push_str(&format!(
                "\n🗺️ Maps: https://maps.google.com/?q={lat:.6},{lon:.6}"
            ));
        }
    }
    if let Some(alt) = rational_field(exif, exif::Tag::GPSAltitude) {
        let below = int_field(exif, exif::Tag::GPSAltitudeRef) == Some(1);
        line(
            &mut out,
            "⛰️ Ketinggian",
            format!("{:.0} m{}", alt, if below { " di bawah laut" } else { "" }),
        );
    }
    if let Some(exp) = rational_field(exif, exif::Tag::ExposureTime) {
        line(&mut out, "⏱️ Exposure", fmt_exposure(exp));
    }
    if let Some(f) = rational_field(exif, exif::Tag::FNumber) {
        line(&mut out, "🔆 Aperture", format!("f/{f:.1}"));
    }
    if let Some(iso) = int_field(exif, exif::Tag::PhotographicSensitivity) {
        line(&mut out, "🎞️ ISO", iso.to_string());
    }
    if let Some(fl) = rational_field(exif, exif::Tag::FocalLength) {
        let eq35 = int_field(exif, exif::Tag::FocalLengthIn35mmFilm)
            .map(|n| format!(" (setara {n}mm)"))
            .unwrap_or_default();
        line(&mut out, "🔍 Focal length", format!("{fl:.1} mm{eq35}"));
    }
    if let (Some(w), Some(h)) = (
        int_field(exif, exif::Tag::PixelXDimension),
        int_field(exif, exif::Tag::PixelYDimension),
    ) {
        line(&mut out, "📐 Resolusi EXIF", format!("{w}×{h} px"));
    }
    if let Some(o) = int_field(exif, exif::Tag::Orientation) {
        line(&mut out, "🧭 Orientasi", format!("{o} — {}", orientation_text(o)));
    }
    if let Some(sw) = ascii_field(exif, exif::Tag::Software) {
        line(&mut out, "💻 Software", sw);
    }
    if !any {
        out.push_str("\n(data EXIF ada tapi kosong/tidak terbaca)");
    }
    out
}

// ------------------------------------------------------------ webp/stiker

/// Chunk RIFF WebP: (fourcc, data).
fn webp_chunks(bytes: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut chunks = Vec::new();
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let fourcc: [u8; 4] = bytes[pos..pos + 4].try_into().unwrap();
        let size =
            u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let end = (pos + 8 + size).min(bytes.len());
        chunks.push((fourcc, &bytes[pos + 8..end]));
        pos = pos + 8 + size + (size % 2);
    }
    chunks
}

pub fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    for (fourcc, data) in webp_chunks(bytes) {
        match &fourcc {
            b"VP8X" if data.len() >= 10 => {
                let w = 1 + u32::from_le_bytes([data[4], data[5], data[6], 0]);
                let h = 1 + u32::from_le_bytes([data[7], data[8], data[9], 0]);
                return Some((w, h));
            }
            b"VP8L" if data.len() >= 5 && data[0] == 0x2F => {
                let bits = u32::from_le_bytes(data[1..5].try_into().ok()?);
                return Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1));
            }
            b"VP8 " if data.len() >= 10 && &data[3..6] == b"\x9D\x01\x2A" => {
                let w = u16::from_le_bytes(data[6..8].try_into().ok()?) as u32 & 0x3FFF;
                let h = u16::from_le_bytes(data[8..10].try_into().ok()?) as u32 & 0x3FFF;
                return Some((w, h));
            }
            _ => {}
        }
    }
    None
}

/// JSON metadata pack stiker WhatsApp dari chunk EXIF WebP
/// (TIFF tag 0x5741 berisi JSON; fallback pindai kurung kurawal).
pub fn sticker_pack_json(bytes: &[u8]) -> Option<serde_json::Value> {
    let exif = webp_chunks(bytes)
        .into_iter()
        .find(|(f, _)| f == b"EXIF")
        .map(|(_, d)| d)?;
    // Jalur TIFF: header II/MM, IFD pertama, cari tag 0x5741.
    if exif.len() >= 8 {
        let le = &exif[0..2] == b"II";
        let be = &exif[0..2] == b"MM";
        if le || be {
            let rd16 = |o: usize| -> Option<u16> {
                let b = exif.get(o..o + 2)?;
                Some(if le {
                    u16::from_le_bytes(b.try_into().ok()?)
                } else {
                    u16::from_be_bytes(b.try_into().ok()?)
                })
            };
            let rd32 = |o: usize| -> Option<u32> {
                let b = exif.get(o..o + 4)?;
                Some(if le {
                    u32::from_le_bytes(b.try_into().ok()?)
                } else {
                    u32::from_be_bytes(b.try_into().ok()?)
                })
            };
            if let Some(ifd) = rd32(4).map(|n| n as usize) {
                if let Some(count) = rd16(ifd) {
                    for i in 0..count as usize {
                        let e = ifd + 2 + i * 12;
                        if rd16(e) == Some(0x5741) {
                            let len = rd32(e + 4)? as usize;
                            let off = rd32(e + 8)? as usize;
                            let raw = exif.get(off..off + len)?;
                            if let Ok(v) = serde_json::from_slice(raw) {
                                return Some(v);
                            }
                        }
                    }
                }
            }
        }
    }
    // Fallback: JSON mentah di dalam chunk.
    let start = exif.iter().position(|&b| b == b'{')?;
    let end = exif.iter().rposition(|&b| b == b'}')?;
    serde_json::from_slice(&exif[start..=end]).ok()
}

fn describe_webp(bytes: &[u8]) -> String {
    let mut out = String::new();
    if let Some((w, h)) = webp_dimensions(bytes) {
        out.push_str(&format!("\n📐 Dimensi: {w}×{h} px"));
    }
    let animated = crate::core::media::webp_is_animated(bytes);
    out.push_str(&format!(
        "\n🎞️ Animasi: {}",
        if animated { "ya" } else { "tidak (statis)" }
    ));
    match sticker_pack_json(bytes) {
        Some(json) => {
            out.push_str("\n\n🧩 *METADATA STIKER*");
            if let Some(name) = json.get("sticker-pack-name").and_then(|v| v.as_str()) {
                out.push_str(&format!("\n📦 Nama pack: {name}"));
            }
            if let Some(pub_) = json.get("sticker-pack-publisher").and_then(|v| v.as_str()) {
                out.push_str(&format!("\n👤 Publisher: {pub_}"));
            }
            if let Some(id) = json.get("sticker-pack-id").and_then(|v| v.as_str()) {
                out.push_str(&format!("\n🆔 Pack ID: {id}"));
            }
            if let Some(emojis) = json.get("emojis").and_then(|v| v.as_array()) {
                let list: Vec<&str> =
                    emojis.iter().filter_map(|e| e.as_str()).filter(|s| !s.is_empty()).collect();
                if !list.is_empty() {
                    out.push_str(&format!("\n😀 Emoji: {}", list.join(" ")));
                }
            }
            if let Some(sha) = json.get("sound-sha256").and_then(|v| v.as_str()) {
                out.push_str(&format!("\n🔊 Stiker bersuara (sound-sha256: {}…)", &sha[..sha.len().min(12)]));
            }
        }
        None => {
            // Bukan stiker WA: mungkin EXIF kamera standar di WebP.
            if let Some(exif) = read_exif(bytes) {
                out.push_str(&format_exif(&exif));
            } else {
                out.push_str("\nℹ️ Tidak ada metadata pack stiker/EXIF.");
            }
        }
    }
    out
}

// ------------------------------------------------------------ video/audio

async fn describe_av(bytes: &[u8]) -> String {
    match ffprobe_json(bytes).await {
        Ok(json) => format_ffprobe(&json),
        Err(e) => format!("\n⚠️ ffprobe gagal: {e}"),
    }
}

async fn ffprobe_json(bytes: &[u8]) -> anyhow::Result<serde_json::Value> {
    let path = std::env::temp_dir().join(format!(
        "asuma-cekexif-{}-{}.bin",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    tokio::fs::write(&path, bytes).await?;
    let result = async {
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            tokio::process::Command::new("ffprobe")
                .args([
                    "-v",
                    "quiet",
                    "-print_format",
                    "json",
                    "-show_format",
                    "-show_streams",
                ])
                .arg(&path)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| anyhow::anyhow!("ffprobe timeout"))??;
        if !output.status.success() {
            anyhow::bail!("file tidak dikenali ffprobe");
        }
        Ok::<_, anyhow::Error>(serde_json::from_slice(&output.stdout)?)
    }
    .await;
    let _ = tokio::fs::remove_file(&path).await;
    result
}

pub fn fmt_duration(sec: f64) -> String {
    let total = sec.round() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}j {m}m {s}d")
    } else if m > 0 {
        format!("{m}m {s}d")
    } else {
        format!("{s} detik")
    }
}

/// Tag lokasi ISO6709 "+-6.2088+106.8456/" -> (lat, lon).
pub fn parse_iso6709(s: &str) -> Option<(f64, f64)> {
    let s = s.trim().trim_end_matches('/');
    // Pisah di tanda +/- kedua.
    let bytes = s.as_bytes();
    let mut split = None;
    for i in 1..bytes.len() {
        if bytes[i] == b'+' || bytes[i] == b'-' {
            split = Some(i);
            break;
        }
    }
    let i = split?;
    let lat: f64 = s[..i].parse().ok()?;
    let rest = &s[i..];
    // Buang ketinggian bila ada tanda ketiga.
    let end = rest[1..]
        .find(['+', '-'])
        .map(|p| p + 1)
        .unwrap_or(rest.len());
    let lon: f64 = rest[..end].parse().ok()?;
    Some((lat, lon))
}

pub fn format_ffprobe(json: &serde_json::Value) -> String {
    let mut out = String::from("\n\n🎬 *METADATA MEDIA*");
    let format = &json["format"];
    if let Some(name) = format["format_long_name"].as_str() {
        out.push_str(&format!("\n📦 Container: {name}"));
    }
    if let Some(dur) = format["duration"].as_str().and_then(|s| s.parse::<f64>().ok()) {
        out.push_str(&format!("\n⏱️ Durasi: {}", fmt_duration(dur)));
    }
    if let Some(br) = format["bit_rate"].as_str().and_then(|s| s.parse::<f64>().ok()) {
        out.push_str(&format!("\n📶 Bitrate total: {:.0} kbps", br / 1000.0));
    }
    let tags = &format["tags"];
    let tag = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|k| tags.get(*k).and_then(|v| v.as_str()).map(|s| s.to_string()))
    };
    if let Some(ct) = tag(&["creation_time", "com.apple.quicktime.creationdate"]) {
        out.push_str(&format!("\n🕐 Dibuat: {}", ct.replace('T', " ").trim_end_matches('Z')));
    }
    if let Some(loc) = tag(&["location", "com.apple.quicktime.location.ISO6709"]) {
        if let Some((lat, lon)) = parse_iso6709(&loc) {
            out.push_str(&format!("\n📍 GPS: {lat:.6}, {lon:.6}"));
            out.push_str(&format!("\n🗺️ Maps: https://maps.google.com/?q={lat:.6},{lon:.6}"));
        } else {
            out.push_str(&format!("\n📍 Lokasi: {loc}"));
        }
    }
    if let Some(make) = tag(&["com.apple.quicktime.make", "make"]) {
        let model = tag(&["com.apple.quicktime.model", "model"]).unwrap_or_default();
        out.push_str(&format!("\n📷 Perangkat: {make} {model}"));
    }
    if let Some(title) = tag(&["title"]) {
        out.push_str(&format!("\n🎵 Judul: {title}"));
    }
    if let Some(artist) = tag(&["artist"]) {
        out.push_str(&format!("\n🎤 Artis: {artist}"));
    }

    if let Some(streams) = json["streams"].as_array() {
        for st in streams {
            let codec = st["codec_name"].as_str().unwrap_or("?");
            match st["codec_type"].as_str() {
                Some("video") => {
                    let w = st["width"].as_u64().unwrap_or(0);
                    let h = st["height"].as_u64().unwrap_or(0);
                    let fps = st["avg_frame_rate"]
                        .as_str()
                        .and_then(|r| {
                            let (a, b) = r.split_once('/')?;
                            let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
                            if b == 0.0 { None } else { Some(a / b) }
                        })
                        .map(|f| format!(", {f:.0} fps"))
                        .unwrap_or_default();
                    out.push_str(&format!("\n🎞️ Video: {codec} {w}×{h}{fps}"));
                    if let Some(rot) = st["side_data_list"]
                        .as_array()
                        .and_then(|list| {
                            list.iter().find_map(|sd| sd["rotation"].as_i64())
                        })
                        .or_else(|| {
                            st["tags"]["rotate"].as_str().and_then(|s| s.parse().ok())
                        })
                    {
                        if rot != 0 {
                            out.push_str(&format!("\n🧭 Rotasi: {rot}°"));
                        }
                    }
                }
                Some("audio") => {
                    let ch = st["channels"].as_u64().unwrap_or(0);
                    let sr = st["sample_rate"].as_str().unwrap_or("?");
                    let br = st["bit_rate"]
                        .as_str()
                        .and_then(|s| s.parse::<f64>().ok())
                        .map(|b| format!(", {:.0} kbps", b / 1000.0))
                        .unwrap_or_default();
                    out.push_str(&format!("\n🔊 Audio: {codec}, {ch} channel, {sr} Hz{br}"));
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bangun JPEG 4x4 + segmen APP1 EXIF (TIFF little-endian)
    /// berisi Make/Model/Software/Orientation, ExifIFD (tanggal,
    /// exposure, f-number, ISO, focal) dan GPS IFD (Jakarta).
    fn fixture_jpeg_exif() -> Vec<u8> {
        // Encode JPEG polos pakai image crate.
        let img = image::RgbImage::from_pixel(4, 4, image::Rgb([200, 30, 30]));
        let mut jpeg = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let jpeg = jpeg.into_inner();

        // Susun TIFF: header 8, IFD0, ExifIFD, GPS IFD, lalu data.
        // Offset dihitung manual dari layout tetap di bawah.
        fn entry(tag: u16, typ: u16, count: u32, value: [u8; 4]) -> Vec<u8> {
            let mut e = Vec::new();
            e.extend_from_slice(&tag.to_le_bytes());
            e.extend_from_slice(&typ.to_le_bytes());
            e.extend_from_slice(&count.to_le_bytes());
            e.extend_from_slice(&value);
            e
        }
        fn inline_short(n: u16) -> [u8; 4] {
            [n.to_le_bytes()[0], n.to_le_bytes()[1], 0, 0]
        }
        fn off(n: u32) -> [u8; 4] {
            n.to_le_bytes()
        }

        // Layout (offset dari awal TIFF):
        // 0 header, 8 IFD0 (6 entry), 8+2+72+4=86 ExifIFD (6 entry),
        // 86+2+72+4=164 GPS IFD (4 entry), 164+2+48+4=218 data.
        const IFD0: u32 = 8;
        const EXIF_IFD: u32 = 86;
        const GPS_IFD: u32 = 164;
        const DATA: u32 = 218;
        let mut data: Vec<u8> = Vec::new();
        let mut push_data = |bytes: &[u8]| -> u32 {
            let o = DATA + data.len() as u32;
            data.extend_from_slice(bytes);
            if data.len() % 2 == 1 {
                data.push(0);
            }
            o
        };
        let make_off = push_data(b"Xiaomi\0");
        let model_off = push_data(b"Redmi Note 13\0");
        let soft_off = push_data(b"HyperOS 1.0\0");
        let dt_off = push_data(b"2026:12:20 15:30:00\0");
        let mut rat = |num: u32, den: u32| -> Vec<u8> {
            let mut v = Vec::new();
            v.extend_from_slice(&num.to_le_bytes());
            v.extend_from_slice(&den.to_le_bytes());
            v
        };
        let exp_off = push_data(&rat(1, 125));
        let fnum_off = push_data(&rat(18, 10));
        let focal_off = push_data(&rat(559, 100));
        // GPS Jakarta: lat 6°12'31.68"S, lon 106°50'44.16"E.
        let mut dms = |d: u32, m: u32, s_num: u32| -> Vec<u8> {
            let mut v = Vec::new();
            v.extend_from_slice(&rat(d, 1));
            v.extend_from_slice(&rat(m, 1));
            v.extend_from_slice(&rat(s_num, 100));
            v
        };
        let lat_off = push_data(&dms(6, 12, 3168));
        let lon_off = push_data(&dms(106, 50, 4416));

        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II*\x00");
        tiff.extend_from_slice(&IFD0.to_le_bytes());
        // IFD0
        tiff.extend_from_slice(&6u16.to_le_bytes());
        tiff.extend_from_slice(&entry(0x010F, 2, 7, off(make_off))); // Make
        tiff.extend_from_slice(&entry(0x0110, 2, 14, off(model_off))); // Model
        tiff.extend_from_slice(&entry(0x0112, 3, 1, inline_short(6))); // Orientation
        tiff.extend_from_slice(&entry(0x0131, 2, 12, off(soft_off))); // Software
        tiff.extend_from_slice(&entry(0x8769, 4, 1, off(EXIF_IFD))); // ExifIFD ptr
        tiff.extend_from_slice(&entry(0x8825, 4, 1, off(GPS_IFD))); // GPS ptr
        tiff.extend_from_slice(&0u32.to_le_bytes());
        // ExifIFD
        tiff.extend_from_slice(&6u16.to_le_bytes());
        tiff.extend_from_slice(&entry(0x829A, 5, 1, off(exp_off))); // ExposureTime
        tiff.extend_from_slice(&entry(0x829D, 5, 1, off(fnum_off))); // FNumber
        tiff.extend_from_slice(&entry(0x8827, 3, 1, inline_short(100))); // ISO
        tiff.extend_from_slice(&entry(0x9003, 2, 20, off(dt_off))); // DateTimeOriginal
        tiff.extend_from_slice(&entry(0x920A, 5, 1, off(focal_off))); // FocalLength
        tiff.extend_from_slice(&entry(0xA405, 3, 1, inline_short(26))); // 35mm eq
        tiff.extend_from_slice(&0u32.to_le_bytes());
        // GPS IFD
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&entry(0x0001, 2, 2, [b'S', 0, 0, 0])); // LatRef
        tiff.extend_from_slice(&entry(0x0002, 5, 3, off(lat_off))); // Latitude
        tiff.extend_from_slice(&entry(0x0003, 2, 2, [b'E', 0, 0, 0])); // LonRef
        tiff.extend_from_slice(&entry(0x0004, 5, 3, off(lon_off))); // Longitude
        tiff.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(tiff.len() as u32, DATA);
        tiff.extend_from_slice(&data);

        // Segmen APP1: FF D8 | FF E1 len "Exif\0\0" TIFF | sisa JPEG.
        let mut app1 = Vec::new();
        app1.extend_from_slice(&[0xFF, 0xE1]);
        app1.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);
        let mut out = Vec::new();
        out.extend_from_slice(&jpeg[..2]);
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn exif_jpeg_fixture_terbaca() {
        let jpeg = fixture_jpeg_exif();
        assert_eq!(sniff(&jpeg), Kind::Jpeg);
        let exif = read_exif(&jpeg).expect("EXIF harus terbaca");
        let text = format_exif(&exif);
        assert!(text.contains("Xiaomi Redmi Note 13"), "{text}");
        assert!(text.contains("20 Des 2026, 15:30:00"), "{text}");
        assert!(text.contains("1/125 detik"), "{text}");
        assert!(text.contains("f/1.8"), "{text}");
        assert!(text.contains("ISO: 100"), "{text}");
        assert!(text.contains("5.6 mm (setara 26mm)"), "{text}");
        assert!(text.contains("HyperOS 1.0"), "{text}");
        assert!(text.contains("putar 90°"), "{text}");
        // GPS Jakarta selatan-timur: lat negatif, lon positif.
        assert!(text.contains("-6.208800, 106.845600"), "{text}");
        assert!(text.contains("maps.google.com/?q=-6.208800,106.845600"), "{text}");
    }

    #[test]
    fn jpeg_tanpa_exif_dijelaskan() {
        let img = image::RgbImage::from_pixel(2, 2, image::Rgb([0, 0, 0]));
        let mut jpeg = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let text = describe_image(&jpeg.into_inner(), Kind::Jpeg);
        assert!(text.contains("Tidak ada data EXIF"), "{text}");
        assert!(text.contains("2×2"), "{text}");
    }

    #[test]
    fn stiker_webp_pack_json() {
        // WebP VP8X minimal 512x512 + chunk dummy, lalu write_exif
        // bawaan bot menyisipkan JSON pack; parser harus membacanya.
        let mut chunks = Vec::new();
        chunks.extend_from_slice(b"VP8X");
        chunks.extend_from_slice(&10u32.to_le_bytes());
        chunks.push(0); // flags
        chunks.extend_from_slice(&[0, 0, 0]);
        chunks.extend_from_slice(&511u32.to_le_bytes()[..3]);
        chunks.extend_from_slice(&511u32.to_le_bytes()[..3]);
        let mut webp = Vec::new();
        webp.extend_from_slice(b"RIFF");
        webp.extend_from_slice(&((4 + chunks.len()) as u32).to_le_bytes());
        webp.extend_from_slice(b"WEBP");
        webp.extend_from_slice(&chunks);
        let webp = crate::lib::exif::write_exif(&webp, "Pack Renzy", "Renzy")
            .expect("write_exif harus berhasil");
        assert_eq!(sniff(&webp), Kind::WebP);
        assert_eq!(webp_dimensions(&webp), Some((512, 512)));
        let json = sticker_pack_json(&webp).expect("JSON pack harus terbaca");
        assert_eq!(json["sticker-pack-name"], "Pack Renzy");
        assert_eq!(json["sticker-pack-publisher"], "Renzy");
        let text = describe_webp(&webp);
        assert!(text.contains("Nama pack: Pack Renzy"), "{text}");
    }

    #[test]
    fn sniff_dan_sha256() {
        assert_eq!(sniff(b"%PDF-1.7"), Kind::Pdf);
        assert_eq!(sniff(b"PK\x03\x04xxxx"), Kind::Zip);
        assert_eq!(sniff(b"\x00\x00\x00\x18ftypmp42"), Kind::Mp4);
        assert_eq!(sniff(b"\x00\x00\x00\x18ftypqt  "), Kind::Mov);
        assert_eq!(sniff(b"\x00\x00\x00\x18ftypheic"), Kind::Heic);
        assert_eq!(sniff(b"halo"), Kind::Other);
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1536), "1.50 KB");
    }

    #[test]
    fn ffprobe_json_format() {
        let json = serde_json::json!({
            "format": {
                "format_long_name": "QuickTime / MOV",
                "duration": "12.5",
                "bit_rate": "8000000",
                "tags": {
                    "creation_time": "2026-12-20T08:30:00.000000Z",
                    "com.apple.quicktime.location.ISO6709": "-6.2088+106.8456+010.000/",
                    "com.apple.quicktime.make": "Apple",
                    "com.apple.quicktime.model": "iPhone 15"
                }
            },
            "streams": [
                {"codec_type": "video", "codec_name": "hevc", "width": 1920,
                 "height": 1080, "avg_frame_rate": "30/1",
                 "side_data_list": [{"rotation": -90}]},
                {"codec_type": "audio", "codec_name": "aac", "channels": 2,
                 "sample_rate": "48000", "bit_rate": "128000"}
            ]
        });
        let text = format_ffprobe(&json);
        assert!(text.contains("hevc 1920×1080, 30 fps"), "{text}");
        assert!(text.contains("Rotasi: -90°"), "{text}");
        assert!(text.contains("aac, 2 channel, 48000 Hz, 128 kbps"), "{text}");
        assert!(text.contains("-6.208800, 106.845600"), "{text}");
        assert!(text.contains("Apple iPhone 15"), "{text}");
        assert_eq!(parse_iso6709("+40.7128-74.0060/"), Some((40.7128, -74.0060)));
        assert_eq!(fmt_duration(3661.0), "1j 1m 1d");
        assert_eq!(fmt_exposure(2.0), "2.0 detik");
    }
}
