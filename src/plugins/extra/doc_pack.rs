//! .cekdoc (alias .cekdokumen/.docinfo): reply dokumen (atau caption
//! .cekdoc di dokumen sendiri) -> isi & metadata dokumen dibaca
//! lokal, tanpa API (order Renzy 2026-12-21 "tambah fitur .cekdoc").
//!
//! - Umum: nama file, ekstensi vs tipe asli (magic bytes) + peringatan
//!   bila tidak cocok, ukuran, SHA-256.
//! - PDF: versi, jumlah halaman, judul/penulis/creator/producer,
//!   tanggal buat/ubah, terenkripsi atau tidak.
//! - DOCX/XLSX/PPTX: jumlah entri ZIP, docProps/core.xml (judul,
//!   penulis, dibuat/diubah), docProps/app.xml (aplikasi, halaman,
//!   kata/slide bila ada).
//! - ZIP/RAR/7z: daftar entri (20 teratas) + total, ukuran total
//!   setelah ekstrak, entri mencurigakan (exe/apk/sh/bat/dll)
//!   ditandai, path traversal & rasio zip-bomb diperingatkan.
//! - APK: entri, classes.dex, ABI lib/, sertifikat META-INF, dan
//!   dugaan package dari string pool AndroidManifest.xml biner.
//! - Teks: baris, karakter, kata, tebakan encoding.
//! - Gambar: dimensi dasar (detail EXIF tetap di .cekexif).
//!
//! Semua parser manual + flate2 (inflate entri ZIP); input tidak
//! tepercaya, jadi setiap offset dicek batasnya (tanpa panic).

use std::io::Read;

use whatsapp_rust::prelude::MessageExt as _;

use crate::lib::handle::Ctx;
use crate::lib::setup;

use super::exif_pack::{fmt_bytes, sha256_hex, sniff, webp_dimensions, Kind};

pub const COMMANDS: &[&str] = &["cekdoc", "cekdokumen", "docinfo"];

const MAX_MEDIA: usize = 64 * 1024 * 1024;
/// Batas hasil inflate satu entri (XML metadata kecil; anti zip-bomb).
const MAX_ENTRY_READ: u64 = 4 * 1024 * 1024;
/// Cap anti-OOM parser arsip (BUG-AUDIT-2 H-A): header craft bisa
/// menunjuk byte yang sama berulang-ulang, jadi nama/string per entri
/// dan totalnya dibatasi jauh di bawah ukuran file maksimum.
const MAX_NAME_BYTES: usize = 1024;
const MAX_TOTAL_NAME_BYTES: usize = 1024 * 1024;

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if !COMMANDS.contains(&ctx.command.as_str()) {
        return Ok(false);
    }
    cek_doc(ctx).await?;
    Ok(true)
}

async fn cek_doc(ctx: &Ctx) -> anyhow::Result<()> {
    // Target: media yang di-reply, atau media sendiri bila perintah
    // ditulis sebagai caption (pola .cekexif).
    let (msg, quoted_id) = if let Some(q) = &ctx.m.quoted {
        if setup::media_mimetype(&q.message).is_empty() {
            return ctx
                .reply("📌 Reply dokumen dengan `.cekdoc` buat cek isinya (PDF/DOCX/ZIP/APK/dll).")
                .await;
        }
        (q.message.clone(), q.id.clone())
    } else if !setup::media_mimetype(&ctx.m.message).is_empty() {
        ((*ctx.m.message).clone(), String::new())
    } else {
        return ctx
            .reply("📌 Reply dokumen dengan `.cekdoc` buat cek isinya (PDF/DOCX/ZIP/APK/dll).")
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
        anyhow::bail!("dokumen melebihi 64 MB, tidak dicek.");
    }
    let text = describe(&bytes, &mime, file_name.as_deref());
    ctx.reply(text).await
}

/// Unduh media; bila salinan quoted kehilangan kunci unduhan,
/// coba pesan asli dari cache bot (pola .rvo/.cekexif).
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

// ------------------------------------------------------------ tipe asli

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealType {
    Pdf,
    Zip,
    Rar,
    SevenZip,
    Gzip,
    Ole2, // DOC/XLS/PPT lama, MSI
    Rtf,
    Text,
    Image(Kind),
    Exe,
    Elf,
    Other(Kind),
}

impl RealType {
    pub fn label(&self) -> String {
        match self {
            RealType::Pdf => "PDF".into(),
            RealType::Zip => "ZIP (atau DOCX/XLSX/PPTX/APK)".into(),
            RealType::Rar => "RAR".into(),
            RealType::SevenZip => "7-Zip".into(),
            RealType::Gzip => "GZIP".into(),
            RealType::Ole2 => "OLE2 (DOC/XLS/PPT lama atau MSI)".into(),
            RealType::Rtf => "RTF".into(),
            RealType::Text => "Teks".into(),
            RealType::Image(k) => k.label().into(),
            RealType::Exe => "EXE/DLL Windows".into(),
            RealType::Elf => "ELF (binary Linux/Android)".into(),
            RealType::Other(k) => k.label().into(),
        }
    }
}

pub fn real_type(b: &[u8]) -> RealType {
    if b.starts_with(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1") {
        return RealType::Ole2;
    }
    if b.starts_with(b"{\\rtf") {
        return RealType::Rtf;
    }
    match sniff(b) {
        Kind::Pdf => RealType::Pdf,
        Kind::Zip => RealType::Zip,
        Kind::Rar => RealType::Rar,
        Kind::SevenZip => RealType::SevenZip,
        Kind::Gzip => RealType::Gzip,
        Kind::Exe => RealType::Exe,
        Kind::Elf => RealType::Elf,
        k @ (Kind::Jpeg | Kind::Png | Kind::Gif | Kind::WebP | Kind::Tiff | Kind::Heic) => {
            RealType::Image(k)
        }
        Kind::Other if looks_like_text(b) => RealType::Text,
        k => RealType::Other(k),
    }
}

pub fn extension_of(file_name: Option<&str>) -> Option<String> {
    let name = file_name?;
    let base = name.rsplit(['/', '\\']).next()?;
    let (_, ext) = base.rsplit_once('.')?;
    let ext = ext.trim().to_lowercase();
    if ext.is_empty() || ext.len() > 10 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(ext)
}

/// Keluarga tipe yang diharapkan dari ekstensi (None = tidak dikenal).
fn expected_family(ext: &str) -> Option<RealType> {
    Some(match ext {
        "pdf" => RealType::Pdf,
        "zip" | "jar" | "apk" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp"
        | "epub" | "cbz" => RealType::Zip,
        "rar" | "cbr" => RealType::Rar,
        "7z" => RealType::SevenZip,
        "gz" | "tgz" => RealType::Gzip,
        "doc" | "xls" | "ppt" | "msi" => RealType::Ole2,
        "rtf" => RealType::Rtf,
        "txt" | "md" | "csv" | "json" | "xml" | "log" | "ini" | "yaml" | "yml"
        | "toml" | "srt" => RealType::Text,
        "jpg" | "jpeg" => RealType::Image(Kind::Jpeg),
        "png" => RealType::Image(Kind::Png),
        "gif" => RealType::Image(Kind::Gif),
        "webp" => RealType::Image(Kind::WebP),
        "exe" | "dll" | "scr" | "com" => RealType::Exe,
        _ => return None,
    })
}

/// Peringatan bila ekstensi tidak cocok dengan magic bytes.
pub fn mismatch_warning(ext: Option<&str>, real: RealType) -> Option<String> {
    let ext = ext?;
    let expected = expected_family(ext)?;
    if expected == real {
        return None;
    }
    // Gambar beda format tetap gambar: cukup catatan, bukan bahaya.
    if matches!(expected, RealType::Image(_)) && matches!(real, RealType::Image(_)) {
        return Some(format!(
            "ℹ️ Ekstensi .{ext} tapi isinya {} (sama-sama gambar).",
            real.label()
        ));
    }
    let danger = matches!(real, RealType::Exe | RealType::Elf)
        || (real == RealType::Zip
            && matches!(expected, RealType::Pdf | RealType::Text | RealType::Image(_)));
    Some(format!(
        "{} Ekstensi .{ext} tapi isi aslinya {} — {}",
        if danger { "🚨" } else { "⚠️" },
        real.label(),
        if danger {
            "hati-hati, ini pola file menyamar!"
        } else {
            "ekstensinya tidak cocok dengan isinya."
        }
    ))
}

// ------------------------------------------------------------ laporan

pub fn describe(bytes: &[u8], mime: &str, file_name: Option<&str>) -> String {
    let real = real_type(bytes);
    let ext = extension_of(file_name);
    let mut out = String::from("📄 *CEK DOKUMEN*");
    if let Some(name) = file_name.filter(|n| !n.is_empty()) {
        out.push_str(&format!("\n\n📄 Nama file: {name}"));
    }
    if let Some(ext) = &ext {
        out.push_str(&format!("\n🔤 Ekstensi: .{ext}"));
    }
    out.push_str(&format!("\n🗂️ Tipe asli: {}", real.label()));
    if !mime.is_empty() {
        out.push_str(&format!("\n🏷️ Mimetype: {mime}"));
    }
    out.push_str(&format!("\n💾 Ukuran: {}", fmt_bytes(bytes.len())));
    if let Some(warn) = mismatch_warning(ext.as_deref(), real) {
        out.push_str(&format!("\n{warn}"));
    }

    match real {
        RealType::Pdf => out.push_str(&describe_pdf(bytes)),
        RealType::Zip => out.push_str(&describe_zip(bytes, ext.as_deref())),
        RealType::Rar => out.push_str(&describe_archive_entries(parse_rar(bytes), "RAR")),
        RealType::SevenZip => out.push_str(&describe_7z(bytes)),
        RealType::Gzip => out.push_str(&describe_gzip(bytes)),
        RealType::Ole2 => {
            let legacy = match ext.as_deref() {
                Some("doc") => "dokumen Word lama (.doc)",
                Some("xls") => "spreadsheet Excel lama (.xls)",
                Some("ppt") => "presentasi PowerPoint lama (.ppt)",
                Some("msi") => "installer Windows (.msi) — file program!",
                _ => "compound file OLE2",
            };
            out.push_str(&format!(
                "\n\nℹ️ Format {legacy}. Metadata detail format lama ini tidak dibaca bot."
            ));
        }
        RealType::Rtf => {
            let text = String::from_utf8_lossy(bytes);
            out.push_str(&format!(
                "\n\n📝 RTF: {} baris mentah, {} karakter mentah.",
                text.lines().count(),
                text.chars().count()
            ));
        }
        RealType::Text => out.push_str(&describe_text(bytes)),
        RealType::Image(kind) => out.push_str(&describe_image_basic(bytes, kind)),
        RealType::Exe | RealType::Elf => {
            out.push_str(
                "\n\n🚨 Ini file program/binary, bukan dokumen. \
                 Jangan dijalankan bila sumbernya tidak jelas.",
            );
        }
        RealType::Other(_) => {
            out.push_str("\n\nℹ️ Tipe file tidak dikenali dari magic bytes-nya.");
        }
    }

    out.push_str(&format!("\n🔑 SHA-256: `{}`", sha256_hex(bytes)));
    if out.chars().count() > 6000 {
        out = out.chars().take(6000).collect::<String>() + "\n…(dipotong)";
    }
    out
}

fn describe_image_basic(bytes: &[u8], kind: Kind) -> String {
    let mut out = String::new();
    let dims = if kind == Kind::WebP {
        webp_dimensions(bytes)
    } else {
        image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok())
    };
    if let Some((w, h)) = dims {
        out.push_str(&format!("\n📐 Dimensi: {w}×{h} px"));
    }
    out.push_str("\nℹ️ Ini gambar — detail EXIF/GPS pakai `.cekexif`.");
    out
}

// ------------------------------------------------------------ PDF

pub struct PdfInfo {
    pub version: String,
    pub pages: Option<u64>,
    pub pages_estimated: bool,
    pub encrypted: bool,
    pub title: Option<String>,
    pub author: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
}

pub fn parse_pdf(b: &[u8]) -> PdfInfo {
    let version = b
        .get(5..8)
        .map(|v| String::from_utf8_lossy(v).to_string())
        .unwrap_or_default();
    // Hitung objek halaman: "/Type" + spasi opsional + "/Page"
    // yang tidak diikuti 's' (/Pages = pohon katalog).
    let mut pages = 0u64;
    let mut i = 0usize;
    while let Some(pos) = find_subslice(&b[i..], b"/Type") {
        let mut j = i + pos + 5;
        while j < b.len() && matches!(b[j], b' ' | b'\t' | b'\r' | b'\n') {
            j += 1;
        }
        if b[j..].starts_with(b"/Page") && b.get(j + 5) != Some(&b's') {
            pages += 1;
        }
        i += pos + 5;
    }
    let (pages, estimated) = if pages > 0 {
        (Some(pages), false)
    } else {
        // PDF terkompresi (object stream): ambil /Count terbesar
        // yang masuk akal sebagai perkiraan dari katalog.
        let mut best: Option<u64> = None;
        let mut i = 0usize;
        while let Some(pos) = find_subslice(&b[i..], b"/Count") {
            let mut j = i + pos + 6;
            while j < b.len() && matches!(b[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            let start = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if let Ok(n) = std::str::from_utf8(&b[start..j]).unwrap_or("").parse::<u64>() {
                if (1..=100_000).contains(&n) {
                    best = Some(best.map_or(n, |m: u64| m.max(n)));
                }
            }
            i += pos + 6;
        }
        (best, best.is_some())
    };
    PdfInfo {
        version,
        pages,
        pages_estimated: estimated,
        encrypted: find_subslice(b, b"/Encrypt").is_some(),
        title: pdf_info_string(b, b"/Title"),
        author: pdf_info_string(b, b"/Author"),
        creator: pdf_info_string(b, b"/Creator"),
        producer: pdf_info_string(b, b"/Producer"),
        created: pdf_info_string(b, b"/CreationDate"),
        modified: pdf_info_string(b, b"/ModDate"),
    }
}

/// Nilai string Info dict PDF: literal ( ... ) atau hex < ... >.
fn pdf_info_string(b: &[u8], key: &[u8]) -> Option<String> {
    let mut i = 0usize;
    while let Some(pos) = find_subslice(&b[i..], key) {
        let mut j = i + pos + key.len();
        // Kunci harus utuh (bukan /TitleX).
        if b.get(j).is_some_and(|c| c.is_ascii_alphanumeric()) {
            i += pos + key.len();
            continue;
        }
        while j < b.len() && matches!(b[j], b' ' | b'\t' | b'\r' | b'\n') {
            j += 1;
        }
        match b.get(j) {
            Some(b'(') => {
                let raw = parse_pdf_literal(&b[j + 1..])?;
                let s = decode_pdf_text(&raw);
                if !s.trim().is_empty() {
                    return Some(s.trim().to_string());
                }
                return None;
            }
            Some(b'<') if b.get(j + 1) != Some(&b'<') => {
                let end = find_subslice(&b[j..], b">")? + j;
                let hex: String = b[j + 1..end]
                    .iter()
                    .filter(|c| c.is_ascii_hexdigit())
                    .map(|c| *c as char)
                    .collect();
                let mut raw = Vec::new();
                let hb = hex.as_bytes();
                let mut k = 0;
                while k + 1 < hb.len() {
                    if let Ok(v) = u8::from_str_radix(&hex[k..k + 2], 16) {
                        raw.push(v);
                    }
                    k += 2;
                }
                let s = decode_pdf_text(&raw);
                if !s.trim().is_empty() {
                    return Some(s.trim().to_string());
                }
                return None;
            }
            _ => {
                i += pos + key.len();
            }
        }
    }
    None
}

fn parse_pdf_literal(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut depth = 1usize;
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                i += 1;
                match b.get(i) {
                    Some(b'n') => out.push(b'\n'),
                    Some(b'r') => out.push(b'\r'),
                    Some(b't') => out.push(b'\t'),
                    Some(c @ (b'(' | b')' | b'\\')) => out.push(*c),
                    Some(c) if (b'0'..=b'7').contains(c) => {
                        let mut val = (*c - b'0') as u32;
                        for _ in 0..2 {
                            match b.get(i + 1) {
                                Some(d) if (b'0'..=b'7').contains(d) => {
                                    val = val * 8 + (*d - b'0') as u32;
                                    i += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push(val as u8);
                    }
                    Some(_) => {}
                    None => return None,
                }
            }
            b'(' => {
                depth += 1;
                out.push(b'(');
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(out);
                }
                out.push(b')');
            }
            c => out.push(c),
        }
        i += 1;
    }
    None
}

/// Teks PDF: UTF-16BE bila BOM FEFF, selain itu Latin-1.
fn decode_pdf_text(raw: &[u8]) -> String {
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let units: Vec<u16> = raw[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        raw.iter().map(|c| *c as char).collect()
    }
}

/// "D:20261220153000+07'00'" -> "20 Des 2026, 15:30:00 (UTC+07)".
pub fn fmt_pdf_date(s: &str) -> String {
    const BULAN: &[&str] = &[
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    let t = s.trim().trim_start_matches("D:");
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() < 8 {
        return s.to_string();
    }
    let (y, mo, d) = (&digits[0..4], &digits[4..6], &digits[6..8]);
    let month: usize = mo.parse().unwrap_or(0);
    if !(1..=12).contains(&month) {
        return s.to_string();
    }
    let day: u32 = d.parse().unwrap_or(0);
    let mut out = format!("{day} {} {y}", BULAN[month - 1]);
    if digits.len() >= 14 {
        out.push_str(&format!(
            ", {}:{}:{}",
            &digits[8..10],
            &digits[10..12],
            &digits[12..14]
        ));
    }
    if let Some(tz) = t.get(digits.len()..) {
        let tz = tz.trim().trim_matches('\'');
        if tz == "Z" {
            out.push_str(" (UTC)");
        } else if tz.len() >= 3 {
            let tz3: String = tz.chars().take(3).collect();
            out.push_str(&format!(" (UTC{tz3})"));
        }
    }
    out
}

fn describe_pdf(bytes: &[u8]) -> String {
    let info = parse_pdf(bytes);
    let mut out = String::from("\n\n📕 *PDF*");
    if !info.version.is_empty() {
        out.push_str(&format!("\n🔢 Versi PDF: {}", info.version));
    }
    match info.pages {
        Some(n) => out.push_str(&format!(
            "\n📑 Halaman: {n}{}",
            if info.pages_estimated {
                " (perkiraan dari katalog, isi terkompresi)"
            } else {
                ""
            }
        )),
        None => out.push_str("\n📑 Halaman: tidak terbaca (isi terkompresi)"),
    }
    if let Some(v) = &info.title {
        out.push_str(&format!("\n📌 Judul: {v}"));
    }
    if let Some(v) = &info.author {
        out.push_str(&format!("\n✍️ Penulis: {v}"));
    }
    if let Some(v) = &info.creator {
        out.push_str(&format!("\n🛠️ Creator: {v}"));
    }
    if let Some(v) = &info.producer {
        out.push_str(&format!("\n🏭 Producer: {v}"));
    }
    if let Some(v) = &info.created {
        out.push_str(&format!("\n🕐 Dibuat: {}", fmt_pdf_date(v)));
    }
    if let Some(v) = &info.modified {
        out.push_str(&format!("\n🕐 Diubah: {}", fmt_pdf_date(v)));
    }
    out.push_str(&format!(
        "\n🔐 Terenkripsi/password: {}",
        if info.encrypted { "ya" } else { "tidak" }
    ));
    out
}

pub fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

// ------------------------------------------------------------ teks & gzip

pub fn looks_like_text(b: &[u8]) -> bool {
    if b.is_empty() {
        return false;
    }
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        return true; // UTF-16 BOM
    }
    let sample = &b[..b.len().min(8192)];
    if sample.contains(&0) {
        return false;
    }
    let printable = sample
        .iter()
        .filter(|c| matches!(c, 0x09 | 0x0A | 0x0D | 0x20..=0x7E) || **c >= 0x80)
        .count();
    printable * 100 / sample.len() >= 95
}

pub fn guess_encoding(b: &[u8]) -> &'static str {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        "UTF-8 (BOM)"
    } else if b.starts_with(&[0xFF, 0xFE]) {
        "UTF-16 LE"
    } else if b.starts_with(&[0xFE, 0xFF]) {
        "UTF-16 BE"
    } else if std::str::from_utf8(b).is_ok() {
        if b.is_ascii() {
            "ASCII"
        } else {
            "UTF-8"
        }
    } else {
        "Latin-1/Windows-1252 (tebakan)"
    }
}

fn decode_text(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|c| *c as char).collect(),
    }
}

fn describe_text(bytes: &[u8]) -> String {
    let text = decode_text(bytes);
    let lines = text.lines().count();
    let chars = text.chars().count();
    let words = text.split_whitespace().count();
    let newline = if text.contains("\r\n") {
        "CRLF (Windows)"
    } else if text.contains('\n') {
        "LF (Unix)"
    } else {
        "-"
    };
    format!(
        "\n\n📝 *TEKS*\n🔤 Encoding: {}\n📄 Baris: {lines}\n🔡 Karakter: {chars}\n💬 Kata: {words}\n↩️ Newline: {newline}",
        guess_encoding(bytes)
    )
}

fn describe_gzip(bytes: &[u8]) -> String {
    let mut out = String::from("\n\n🗜️ *GZIP*");
    // Header: ID1 ID2 CM FLG MTIME(4) XFL OS [extra] [name] [comment]
    if bytes.len() >= 10 {
        let flg = bytes[3];
        let mtime = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        if mtime > 0 {
            if let Some(dt) = chrono::DateTime::from_timestamp(mtime as i64, 0) {
                let wib = dt + chrono::Duration::hours(7);
                out.push_str(&format!("\n🕐 Dibuat: {} WIB", wib.format("%d %b %Y, %H:%M:%S")));
            }
        }
        let mut pos = 10usize;
        if flg & 0x04 != 0 && bytes.len() >= pos + 2 {
            let xlen = u16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap()) as usize;
            pos += 2 + xlen;
        }
        if flg & 0x08 != 0 && pos < bytes.len() {
            if let Some(end) = bytes[pos..].iter().position(|c| *c == 0) {
                let name = String::from_utf8_lossy(&bytes[pos..pos + end]);
                if !name.is_empty() {
                    out.push_str(&format!("\n📄 Nama file asli: {name}"));
                }
            }
        }
    }
    // ISIZE: 4 byte terakhir = ukuran asli mod 2^32.
    if bytes.len() >= 4 {
        let isize = u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap());
        out.push_str(&format!(
            "\n📦 Ukuran setelah ekstrak: ±{}",
            fmt_bytes(isize as usize)
        ));
    }
    out
}

// ------------------------------------------------------------ ZIP

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub compressed: u64,
    pub uncompressed: u64,
    pub encrypted: bool,
    pub local_offset: u64,
}

fn rd16(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn rd32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn rd64(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

/// Parse central directory ZIP (termasuk ZIP64 dasar).
pub fn parse_zip(b: &[u8]) -> Option<Vec<ZipEntry>> {
    // EOCD: cari dari belakang (komentar maks 64 KB).
    let tail_start = b.len().saturating_sub(22 + 65_536);
    let mut eocd = None;
    let mut i = b.len().saturating_sub(22);
    loop {
        if b[i..].starts_with(b"PK\x05\x06") {
            eocd = Some(i);
            break;
        }
        if i == tail_start {
            break;
        }
        i -= 1;
    }
    let eocd = eocd?;
    let mut count = rd16(b, eocd + 10)? as u64;
    let mut cd_offset = rd32(b, eocd + 16)? as u64;
    if count == 0xFFFF || cd_offset == 0xFFFF_FFFF {
        // ZIP64: locator 20 byte sebelum EOCD -> record PK\x06\x06.
        let loc = eocd.checked_sub(20)?;
        if !b[loc..].starts_with(b"PK\x06\x07") {
            return None;
        }
        let z64 = rd64(b, loc + 8)? as usize;
        if !b.get(z64..).is_some_and(|s| s.starts_with(b"PK\x06\x06")) {
            return None;
        }
        count = rd64(b, z64 + 32)?;
        cd_offset = rd64(b, z64 + 48)?;
    }
    let mut entries = Vec::new();
    let mut total_name_bytes = 0usize;
    let mut pos = cd_offset as usize;
    for _ in 0..count.min(100_000) {
        if !b.get(pos..).is_some_and(|s| s.starts_with(b"PK\x01\x02")) {
            break;
        }
        let flags = rd16(b, pos + 8)?;
        let method = rd16(b, pos + 10)?;
        let mut compressed = rd32(b, pos + 20)? as u64;
        let mut uncompressed = rd32(b, pos + 24)? as u64;
        let name_len = rd16(b, pos + 28)? as usize;
        let extra_len = rd16(b, pos + 30)? as usize;
        let comment_len = rd16(b, pos + 32)? as usize;
        let mut local_offset = rd32(b, pos + 42)? as u64;
        let name_start = pos.checked_add(46)?;
        let name_end = name_start.checked_add(name_len)?;
        let name_bytes = b.get(name_start..name_end)?;
        // Nama sah jauh di bawah 1 KB; potong sisanya.
        let name = String::from_utf8_lossy(&name_bytes[..name_bytes.len().min(MAX_NAME_BYTES)])
            .to_string();
        total_name_bytes += name.len();
        if total_name_bytes > MAX_TOTAL_NAME_BYTES {
            break;
        }
        // Extra field ZIP64 (0x0001): nilai yang 0xFFFFFFFF diganti
        // berurutan uncompressed, compressed, local offset.
        let extra = name_end
            .checked_add(extra_len)
            .and_then(|end| b.get(name_end..end));
        if let Some(extra) = extra {
            let mut e = 0usize;
            while e + 4 <= extra.len() {
                let tag = rd16(extra, e)?;
                let size = rd16(extra, e + 2)? as usize;
                let data = extra.get(e + 4..e + 4 + size).unwrap_or(&[]);
                if tag == 0x0001 {
                    let mut d = 0usize;
                    if uncompressed == 0xFFFF_FFFF {
                        uncompressed = rd64(data, d).unwrap_or(uncompressed);
                        d += 8;
                    }
                    if compressed == 0xFFFF_FFFF {
                        compressed = rd64(data, d).unwrap_or(compressed);
                        d += 8;
                    }
                    if local_offset == 0xFFFF_FFFF {
                        local_offset = rd64(data, d).unwrap_or(local_offset);
                    }
                }
                e += 4 + size;
            }
        }
        entries.push(ZipEntry {
            name,
            method,
            compressed,
            uncompressed,
            encrypted: flags & 1 != 0,
            local_offset,
        });
        pos = name_end.checked_add(extra_len)?.checked_add(comment_len)?;
    }
    Some(entries)
}

/// Baca isi satu entri (stored/deflate), dibatasi MAX_ENTRY_READ.
pub fn read_zip_entry(b: &[u8], entry: &ZipEntry) -> Option<Vec<u8>> {
    if entry.encrypted || entry.uncompressed > MAX_ENTRY_READ {
        return None;
    }
    let pos = entry.local_offset as usize;
    if !b.get(pos..).is_some_and(|s| s.starts_with(b"PK\x03\x04")) {
        return None;
    }
    let name_len = rd16(b, pos + 26)? as usize;
    let extra_len = rd16(b, pos + 28)? as usize;
    let start = pos.checked_add(30)?.checked_add(name_len)?.checked_add(extra_len)?;
    let data = b.get(start..start.checked_add(entry.compressed as usize)?)?;
    match entry.method {
        0 => Some(data.to_vec()),
        8 => {
            let mut out = Vec::new();
            flate2::read::DeflateDecoder::new(data)
                .take(MAX_ENTRY_READ + 1)
                .read_to_end(&mut out)
                .ok()?;
            if out.len() as u64 > MAX_ENTRY_READ {
                return None;
            }
            Some(out)
        }
        _ => None,
    }
}

fn entry_text(b: &[u8], entries: &[ZipEntry], name: &str) -> Option<String> {
    let entry = entries.iter().find(|e| e.name == name)?;
    let raw = read_zip_entry(b, entry)?;
    Some(String::from_utf8_lossy(&raw).to_string())
}

/// Subtipe keluarga ZIP dari nama entri khasnya.
pub fn zip_subtype(entries: &[ZipEntry]) -> Option<&'static str> {
    let has = |n: &str| entries.iter().any(|e| e.name == n);
    if has("word/document.xml") {
        Some("DOCX (Word)")
    } else if has("xl/workbook.xml") {
        Some("XLSX (Excel)")
    } else if has("ppt/presentation.xml") {
        Some("PPTX (PowerPoint)")
    } else if has("AndroidManifest.xml") && entries.iter().any(|e| e.name.ends_with(".dex")) {
        Some("APK (Android)")
    } else if has("META-INF/MANIFEST.MF") {
        Some("JAR (Java)")
    } else if has("content.xml") && has("mimetype") {
        Some("ODF (OpenDocument)")
    } else {
        None
    }
}

const SUSPICIOUS_EXTS: &[&str] = &[
    "exe", "dll", "scr", "com", "bat", "cmd", "ps1", "vbs", "js", "jse", "wsf",
    "sh", "apk", "msi", "jar", "hta", "reg", "lnk",
];

pub fn is_suspicious_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.contains("../") || lower.starts_with('/') || lower.contains("..\\") {
        return true;
    }
    match lower.rsplit('.').next() {
        Some(ext) if lower.contains('.') => SUSPICIOUS_EXTS.contains(&ext),
        _ => false,
    }
}

fn trunc_name(name: &str, max: usize) -> String {
    if name.chars().count() > max {
        format!("{}…", name.chars().take(max).collect::<String>())
    } else {
        name.to_string()
    }
}

/// Daftar entri arsip generik (ZIP/RAR): 20 teratas + ringkasan.
fn archive_listing(names_sizes: &[(String, u64)], total_uncompressed: u64, file_size: usize) -> String {
    let mut out = format!("\n📦 Total entri: {}", names_sizes.len());
    out.push_str(&format!(
        "\n📂 Ukuran setelah ekstrak: {}",
        fmt_bytes(total_uncompressed as usize)
    ));
    if file_size > 0 && total_uncompressed > 10 * 1024 * 1024 {
        let ratio = total_uncompressed as f64 / file_size as f64;
        if ratio > 100.0 {
            out.push_str(&format!(
                "\n🚨 Rasio kompresi {ratio:.0}× — pola zip bomb, hati-hati mengekstrak!"
            ));
        }
    }
    let suspicious: Vec<&String> = names_sizes
        .iter()
        .map(|(n, _)| n)
        .filter(|n| is_suspicious_name(n))
        .collect();
    out.push_str("\n\n🗂️ *ISI ARSIP*");
    for (name, size) in names_sizes.iter().take(20) {
        let flag = if is_suspicious_name(name) { " ⚠️" } else { "" };
        out.push_str(&format!(
            "\n• {}{} ({})",
            trunc_name(name, 60),
            flag,
            fmt_bytes(*size as usize)
        ));
    }
    if names_sizes.len() > 20 {
        out.push_str(&format!("\n…dan {} entri lain", names_sizes.len() - 20));
    }
    if !suspicious.is_empty() {
        out.push_str(&format!(
            "\n⚠️ {} entri mencurigakan (program/script/path traversal) ditandai ⚠️ di atas.",
            suspicious.len()
        ));
    }
    out
}

fn describe_archive_entries(entries: Option<Vec<(String, u64)>>, label: &str) -> String {
    match entries {
        Some(list) if !list.is_empty() => {
            let total: u64 = list.iter().map(|(_, s)| s).sum();
            format!("\n\n🗜️ *{label}*{}", archive_listing(&list, total, 0))
        }
        _ => format!(
            "\n\n🗜️ *{label}*\nℹ️ Daftar entri tidak terbaca (arsip terenkripsi/rusak/format baru)."
        ),
    }
}

// ------------------------------------------------------------ OOXML & APK

/// Ambil teks elemen XML sederhana: <tag ...>isi</tag>.
pub fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let after = &xml[start + open.len()..];
    // Tag harus utuh: karakter berikutnya '>', ' ', atau '/'.
    if !after.starts_with(['>', ' ', '\t', '\r', '\n', '/']) {
        return None;
    }
    let gt = after.find('>')?;
    if after[..gt].ends_with('/') {
        return None; // elemen kosong
    }
    let rest = &after[gt + 1..];
    let end = rest.find(&format!("</{tag}>"))?;
    let value = decode_xml_entities(rest[..end].trim());
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

pub fn decode_xml_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(semi) = tail.find(';').filter(|n| *n <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..semi];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                if let Some(c) = u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                {
                    out.push(c);
                }
            }
            _ if entity.starts_with('#') => {
                if let Some(c) = entity[1..].parse::<u32>().ok().and_then(char::from_u32) {
                    out.push(c);
                }
            }
            _ => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &tail[semi + 1..];
    }
    out.push_str(rest);
    out
}

/// "2026-12-21T09:30:00Z" -> "21 Des 2026, 09:30:00 UTC".
pub fn fmt_iso_date(s: &str) -> String {
    const BULAN: &[&str] = &[
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    let t = s.trim();
    let parts: Vec<&str> = t.splitn(2, 'T').collect();
    let date: Vec<&str> = parts[0].split('-').collect();
    if date.len() != 3 {
        return s.to_string();
    }
    let month: usize = date[1].parse().unwrap_or(0);
    if !(1..=12).contains(&month) {
        return s.to_string();
    }
    let day: u32 = date[2].parse().unwrap_or(0);
    let mut out = format!("{day} {} {}", BULAN[month - 1], date[0]);
    if parts.len() == 2 {
        let time = parts[1].trim_end_matches('Z');
        let time = time.split(['+', '.']).next().unwrap_or(time);
        if !time.is_empty() {
            out.push_str(&format!(", {time}"));
            if parts[1].ends_with('Z') {
                out.push_str(" UTC");
            }
        }
    }
    out
}

fn describe_ooxml(bytes: &[u8], entries: &[ZipEntry], subtype: &str) -> String {
    let mut out = format!("\n\n📘 *{subtype}*");
    out.push_str(&format!("\n📦 Total entri: {}", entries.len()));
    let total: u64 = entries.iter().map(|e| e.uncompressed).sum();
    out.push_str(&format!(
        "\n📂 Ukuran setelah ekstrak: {}",
        fmt_bytes(total as usize)
    ));
    if let Some(core) = entry_text(bytes, entries, "docProps/core.xml") {
        if let Some(v) = xml_tag(&core, "dc:title") {
            out.push_str(&format!("\n📌 Judul: {v}"));
        }
        if let Some(v) = xml_tag(&core, "dc:creator") {
            out.push_str(&format!("\n✍️ Penulis: {v}"));
        }
        if let Some(v) = xml_tag(&core, "cp:lastModifiedBy") {
            out.push_str(&format!("\n✏️ Terakhir diubah oleh: {v}"));
        }
        if let Some(v) = xml_tag(&core, "dcterms:created") {
            out.push_str(&format!("\n🕐 Dibuat: {}", fmt_iso_date(&v)));
        }
        if let Some(v) = xml_tag(&core, "dcterms:modified") {
            out.push_str(&format!("\n🕐 Diubah: {}", fmt_iso_date(&v)));
        }
        if let Some(v) = xml_tag(&core, "cp:revision") {
            out.push_str(&format!("\n🔁 Revisi: {v}"));
        }
    }
    if let Some(app) = entry_text(bytes, entries, "docProps/app.xml") {
        if let Some(v) = xml_tag(&app, "Application") {
            out.push_str(&format!("\n🛠️ Aplikasi: {v}"));
        }
        if let Some(v) = xml_tag(&app, "Company") {
            out.push_str(&format!("\n🏢 Perusahaan: {v}"));
        }
        if let Some(v) = xml_tag(&app, "Pages") {
            out.push_str(&format!("\n📑 Halaman: {v}"));
        }
        if let Some(v) = xml_tag(&app, "Words") {
            out.push_str(&format!("\n💬 Kata: {v}"));
        }
        if let Some(v) = xml_tag(&app, "Slides") {
            out.push_str(&format!("\n🖼️ Slide: {v}"));
        }
    }
    // Media tertanam (gambar di dokumen).
    let media: Vec<&ZipEntry> = entries
        .iter()
        .filter(|e| {
            let n = e.name.to_lowercase();
            n.contains("/media/") || n.starts_with("word/media") || n.starts_with("xl/media")
                || n.starts_with("ppt/media")
        })
        .collect();
    if !media.is_empty() {
        let mtotal: u64 = media.iter().map(|e| e.uncompressed).sum();
        out.push_str(&format!(
            "\n🖼️ Media tertanam: {} file ({})",
            media.len(),
            fmt_bytes(mtotal as usize)
        ));
    }
    out
}

/// Dugaan package APK dari string pool AndroidManifest.xml biner (AXML).
pub fn apk_package_guess(manifest: &[u8]) -> Option<String> {
    // Header file AXML 8 byte, lalu chunk string pool (tipe 0x0001).
    let mut pos = 8usize;
    let strings = loop {
        let chunk_type = rd16(manifest, pos)?;
        let header_size = rd16(manifest, pos + 2)? as usize;
        let chunk_size = rd32(manifest, pos + 4)? as usize;
        if chunk_size < header_size || chunk_size == 0 {
            return None;
        }
        if chunk_type == 0x0001 {
            let count = rd32(manifest, pos + 8)? as usize;
            let flags = rd32(manifest, pos + 16)?;
            let strings_start = rd32(manifest, pos + 20)? as usize;
            let utf8 = flags & 0x100 != 0;
            let mut out = Vec::new();
            let mut seen_offsets = std::collections::HashSet::new();
            let mut total_bytes = 0usize;
            for i in 0..count.min(4096) {
                let off = rd32(manifest, pos + header_size + i * 4)? as usize;
                // Offset duplikat = string yang sama; jangan salin ulang
                // (4096 offset ke string 3,9 MB = ~16 GB sebelum fix ini).
                if !seen_offsets.insert(off) {
                    continue;
                }
                let start = pos.checked_add(strings_start)?.checked_add(off)?;
                let s = if utf8 {
                    // Panjang UTF-16 lalu UTF-8 (1-2 byte varint), lalu bytes.
                    let mut p = start;
                    for _ in 0..2 {
                        let first = *manifest.get(p)?;
                        p += if first & 0x80 != 0 { 2 } else { 1 };
                    }
                    // Cap panjang string: package name sah jauh di bawah 1 KB.
                    let scan_end = p.saturating_add(MAX_NAME_BYTES).min(manifest.len());
                    let scan = manifest.get(p..scan_end)?;
                    let end = scan.iter().position(|c| *c == 0)? + p;
                    String::from_utf8_lossy(&manifest[p..end]).to_string()
                } else {
                    let mut p = start;
                    let first = rd16(manifest, p)? as usize;
                    p += 2;
                    let len = if first & 0x8000 != 0 {
                        let second = rd16(manifest, p)? as usize;
                        p += 2;
                        ((first & 0x7FFF) << 16) | second
                    } else {
                        first
                    };
                    let units: Vec<u16> = (0..len.min(512))
                        .filter_map(|k| rd16(manifest, p + k * 2))
                        .collect();
                    String::from_utf16_lossy(&units)
                };
                total_bytes += s.len();
                if total_bytes > MAX_TOTAL_NAME_BYTES {
                    break;
                }
                out.push(s);
            }
            break out;
        }
        pos = pos.checked_add(chunk_size)?;
        if pos >= manifest.len() {
            return None;
        }
    };
    // Kandidat package: segmen huruf kecil dipisah titik, bukan
    // namespace Android/XML, dan bukan nama kelas (segmen terakhir
    // diawali huruf kecil juga — kelas biasanya Kapital).
    let is_package = |s: &str| -> bool {
        let segs: Vec<&str> = s.split('.').collect();
        segs.len() >= 2
            && s.len() <= 100
            && segs.iter().all(|seg| {
                !seg.is_empty()
                    && seg.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                    && seg
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
            && !s.starts_with("android.")
            && !s.starts_with("schemas.")
            && !s.starts_with("org.w3c")
            && !s.starts_with("java.")
            && !s.starts_with("kotlin.")
    };
    // Package biasanya muncul sebagai nilai atribut "package";
    // ambil kandidat pertama yang bukan nama permission/aksi.
    strings
        .iter()
        .find(|s| {
            is_package(s)
                && !s.contains("permission")
                && !s.contains(".action.")
                && !s.contains(".category.")
        })
        .cloned()
}

fn describe_apk(bytes: &[u8], entries: &[ZipEntry]) -> String {
    let mut out = String::from("\n\n🤖 *APK (Android)*");
    out.push_str(&format!("\n📦 Total entri: {}", entries.len()));
    let total: u64 = entries.iter().map(|e| e.uncompressed).sum();
    out.push_str(&format!(
        "\n📂 Ukuran setelah ekstrak: {}",
        fmt_bytes(total as usize)
    ));
    if let Some(manifest) = entries.iter().find(|e| e.name == "AndroidManifest.xml") {
        if let Some(raw) = read_zip_entry(bytes, manifest) {
            if let Some(pkg) = apk_package_guess(&raw) {
                out.push_str(&format!("\n📱 Package (dugaan): `{pkg}`"));
            }
        }
    }
    let dex: Vec<&ZipEntry> = entries
        .iter()
        .filter(|e| e.name.ends_with(".dex") && !e.name.contains('/'))
        .collect();
    if !dex.is_empty() {
        let dtotal: u64 = dex.iter().map(|e| e.uncompressed).sum();
        out.push_str(&format!(
            "\n🧩 Kode DEX: {} file ({})",
            dex.len(),
            fmt_bytes(dtotal as usize)
        ));
    }
    let mut abis: Vec<&str> = entries
        .iter()
        .filter_map(|e| e.name.strip_prefix("lib/"))
        .filter_map(|rest| rest.split('/').next())
        .collect();
    abis.sort_unstable();
    abis.dedup();
    if !abis.is_empty() {
        out.push_str(&format!("\n🏗️ Library native (ABI): {}", abis.join(", ")));
    }
    let certs: Vec<&ZipEntry> = entries
        .iter()
        .filter(|e| {
            e.name.starts_with("META-INF/")
                && (e.name.ends_with(".RSA")
                    || e.name.ends_with(".DSA")
                    || e.name.ends_with(".EC")
                    || e.name.ends_with(".SF"))
        })
        .collect();
    if !certs.is_empty() {
        let names: Vec<String> = certs.iter().map(|e| trunc_name(&e.name, 40)).collect();
        out.push_str(&format!("\n✍️ Tanda tangan: {}", names.join(", ")));
    }
    out
}

fn describe_zip(bytes: &[u8], ext: Option<&str>) -> String {
    let Some(entries) = parse_zip(bytes) else {
        return "\n\n🗜️ *ZIP*\nℹ️ Central directory tidak terbaca (arsip rusak/terpotong)."
            .to_string();
    };
    let subtype = zip_subtype(&entries);
    let mut out = String::new();
    if let Some(sub) = subtype {
        // Ekstensi generik .zip tapi isinya dokumen/APK: beri tahu.
        if ext == Some("zip") {
            out.push_str(&format!("\nℹ️ Berisi {sub} (keluarga ZIP)."));
        }
        // Ekstensi OOXML/APK tapi subtipe lain: peringatan.
        let ext_sub = match ext {
            Some("docx") => Some("DOCX (Word)"),
            Some("xlsx") => Some("XLSX (Excel)"),
            Some("pptx") => Some("PPTX (PowerPoint)"),
            Some("apk") => Some("APK (Android)"),
            _ => None,
        };
        if let Some(want) = ext_sub {
            if want != sub {
                out.push_str(&format!(
                    "\n⚠️ Ekstensi .{} tapi isinya {sub}!",
                    ext.unwrap_or("")
                ));
            }
        }
    }
    match subtype {
        Some(sub @ ("DOCX (Word)" | "XLSX (Excel)" | "PPTX (PowerPoint)")) => {
            out.push_str(&describe_ooxml(bytes, &entries, sub));
        }
        Some("APK (Android)") => {
            out.push_str(&describe_apk(bytes, &entries));
        }
        _ => {
            let label = subtype.unwrap_or("ZIP");
            let list: Vec<(String, u64)> = entries
                .iter()
                .map(|e| (e.name.clone(), e.uncompressed))
                .collect();
            let total: u64 = entries.iter().map(|e| e.uncompressed).sum();
            out.push_str(&format!("\n\n🗜️ *{label}*"));
            out.push_str(&archive_listing(&list, total, bytes.len()));
            let encrypted = entries.iter().filter(|e| e.encrypted).count();
            if encrypted > 0 {
                out.push_str(&format!("\n🔐 {encrypted} entri terenkripsi/password."));
            }
        }
    }
    out
}

// ------------------------------------------------------------ RAR

/// Daftar (nama, ukuran asli) entri RAR4/RAR5; None bila tidak terbaca.
pub fn parse_rar(b: &[u8]) -> Option<Vec<(String, u64)>> {
    if b.starts_with(b"Rar!\x1A\x07\x01\x00") {
        parse_rar5(b)
    } else if b.starts_with(b"Rar!\x1A\x07\x00") {
        parse_rar4(b)
    } else {
        None
    }
}

fn parse_rar4(b: &[u8]) -> Option<Vec<(String, u64)>> {
    let mut entries = Vec::new();
    let mut total_name_bytes = 0usize;
    let mut pos = 7usize; // signature
    while pos + 7 <= b.len() && entries.len() < 100_000 {
        let head_type = b[pos + 2];
        let flags = rd16(b, pos + 3)?;
        let head_size = rd16(b, pos + 5)? as usize;
        if head_size < 7 {
            break;
        }
        let add_size = if flags & 0x8000 != 0 {
            rd32(b, pos + 7)? as usize
        } else {
            0
        };
        if head_type == 0x74 {
            // File header: pack u32@7, unp u32@11, name_size u16@26.
            let pack = rd32(b, pos + 7)? as u64;
            let mut unp = rd32(b, pos + 11)? as u64;
            let name_size = rd16(b, pos + 26)? as usize;
            let mut name_off = pos + 32;
            if flags & 0x0100 != 0 {
                // Ukuran 64-bit: high pack @32, high unp @36.
                let high_pack = rd32(b, pos + 32)? as u64;
                let high_unp = rd32(b, pos + 36)? as u64;
                unp |= high_unp << 32;
                let _ = high_pack;
                name_off = pos + 40;
            }
            // Nama harus muat di dalam header-nya sendiri; header
            // berulang 32 byte dengan name_size=0xFFFF menunjuk byte
            // yang sama 100.000x = ~6,5 GB sebelum fix ini.
            let name_end = name_off.checked_add(name_size)?;
            if name_size > MAX_NAME_BYTES || name_end > pos.checked_add(head_size)? {
                break;
            }
            let name_bytes = b.get(name_off..name_end)?;
            // Nama Unicode RAR4 dipisah NUL; ambil bagian ASCII.
            let ascii = name_bytes.split(|c| *c == 0).next().unwrap_or(name_bytes);
            let name = String::from_utf8_lossy(ascii).replace('\\', "/");
            if flags & 0x0200 == 0 {
                // Bukan lanjutan split-volume.
                total_name_bytes += name.len();
                if total_name_bytes > MAX_TOTAL_NAME_BYTES {
                    break;
                }
                entries.push((name, unp));
            }
            pos = pos.checked_add(head_size)?.checked_add(pack as usize)?;
        } else {
            pos = pos.checked_add(head_size)?.checked_add(add_size)?;
        }
    }
    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

/// Varint RAR5: 7 bit per byte, bit tinggi = lanjut.
fn rar5_vint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = *b.get(*pos)?;
        *pos += 1;
        value |= ((byte & 0x7F) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
        if shift >= 64 {
            return None;
        }
    }
}

fn parse_rar5(b: &[u8]) -> Option<Vec<(String, u64)>> {
    let mut entries = Vec::new();
    let mut total_name_bytes = 0usize;
    let mut pos = 8usize; // signature
    while pos + 4 < b.len() && entries.len() < 100_000 {
        pos += 4; // header CRC32
        let header_size = rar5_vint(b, &mut pos)? as usize;
        let header_start = pos;
        let header_type = rar5_vint(b, &mut pos)?;
        let header_flags = rar5_vint(b, &mut pos)?;
        let mut data_size = 0u64;
        if header_flags & 0x0001 != 0 {
            rar5_vint(b, &mut pos)?; // extra area size
        }
        if header_flags & 0x0002 != 0 {
            data_size = rar5_vint(b, &mut pos)?;
        }
        if header_type == 2 {
            // File header.
            let file_flags = rar5_vint(b, &mut pos)?;
            let unpacked = rar5_vint(b, &mut pos)?;
            rar5_vint(b, &mut pos)?; // attributes
            if file_flags & 0x0002 != 0 {
                pos += 4; // mtime
            }
            if file_flags & 0x0004 != 0 {
                pos += 4; // data CRC32
            }
            rar5_vint(b, &mut pos)?; // compression info
            rar5_vint(b, &mut pos)?; // host OS
            let name_len = rar5_vint(b, &mut pos)? as usize;
            // Nama harus muat di sisa header; tolak header bohong.
            let header_end = header_start.checked_add(header_size)?;
            let name_end = pos.checked_add(name_len)?;
            if name_len > MAX_NAME_BYTES || name_end > header_end {
                break;
            }
            let name_bytes = b.get(pos..name_end)?;
            let name = String::from_utf8_lossy(name_bytes).replace('\\', "/");
            total_name_bytes += name.len();
            if total_name_bytes > MAX_TOTAL_NAME_BYTES {
                break;
            }
            entries.push((name, unpacked));
        }
        let next = header_start
            .checked_add(header_size)?
            .checked_add(data_size as usize)?;
        if next <= pos {
            break; // header_size 0 / mundur: hindari loop tak berujung
        }
        pos = next;
    }
    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

// ------------------------------------------------------------ 7z

/// Varint 7z: bit tinggi byte pertama menandai byte tambahan.
fn seven_vint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let first = *b.get(*pos)?;
    *pos += 1;
    let mut mask = 0x80u8;
    let mut value = 0u64;
    for i in 0..8 {
        if first & mask == 0 {
            value |= ((first & (mask - 1)) as u64) << (8 * i);
            return Some(value);
        }
        let byte = *b.get(*pos)?;
        *pos += 1;
        value |= (byte as u64) << (8 * i);
        mask >>= 1;
    }
    Some(value)
}

/// Nama entri 7z bila header tidak terenkripsi/terkompresi.
/// Ok(nama) / Err(alasan tidak terbaca).
pub fn parse_7z_names(b: &[u8]) -> Result<Vec<String>, &'static str> {
    if b.len() < 32 || !b.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Err("bukan file 7z");
    }
    let next_offset = rd64(b, 12).ok_or("header terpotong")? as usize;
    let next_size = rd64(b, 20).ok_or("header terpotong")? as usize;
    let header = b
        .get(32 + next_offset..32 + next_offset + next_size)
        .ok_or("header di luar file")?;
    let mut pos = 0usize;
    match header.get(pos) {
        Some(0x17) => return Err("header terkompresi (encoded)"), // kEncodedHeader
        Some(0x01) => pos += 1,                                   // kHeader
        _ => return Err("header tidak dikenal"),
    }
    // Lewati MainStreamsInfo (0x04) sampai FilesInfo (0x05)/End (0x00):
    // struktur streams rumit, jadi pindai mencari pola FilesInfo yang
    // valid: 0x05, num_files, lalu properti 0x11 (kName).
    while pos < header.len() {
        if header[pos] == 0x05 {
            let mut p = pos + 1;
            if let Some(num_files) = seven_vint(header, &mut p) {
                if (1..=100_000).contains(&num_files) {
                    // Properti FilesInfo sampai kEnd (0x00).
                    let mut q = p;
                    while q < header.len() {
                        let prop = header[q];
                        q += 1;
                        if prop == 0x00 {
                            break;
                        }
                        let size = match seven_vint(header, &mut q) {
                            Some(s) => s as usize,
                            None => break,
                        };
                        if prop == 0x11 {
                            // kName: external byte, lalu nama UTF-16LE NUL.
                            let external = *header.get(q).ok_or("nama terpotong")?;
                            if external != 0 {
                                return Err("nama entri disimpan terpisah");
                            }
                            let mut names = Vec::new();
                            let mut r = q + 1;
                            for _ in 0..num_files {
                                let mut units = Vec::new();
                                loop {
                                    let u = rd16(header, r).ok_or("nama terpotong")?;
                                    r += 2;
                                    if u == 0 {
                                        break;
                                    }
                                    units.push(u);
                                    if units.len() > 1024 {
                                        return Err("nama entri terlalu panjang");
                                    }
                                }
                                names.push(String::from_utf16_lossy(&units).replace('\\', "/"));
                            }
                            return Ok(names);
                        }
                        q = match q.checked_add(size) {
                            Some(v) => v,
                            None => break,
                        };
                    }
                }
            }
        }
        pos += 1;
    }
    Err("FilesInfo tidak ditemukan")
}

fn describe_7z(bytes: &[u8]) -> String {
    match parse_7z_names(bytes) {
        Ok(names) => {
            let list: Vec<(String, u64)> = names.into_iter().map(|n| (n, 0)).collect();
            let mut out = String::from("\n\n🗜️ *7-Zip*");
            out.push_str(&format!("\n📦 Total entri: {}", list.len()));
            let suspicious = list.iter().filter(|(n, _)| is_suspicious_name(n)).count();
            out.push_str("\n\n🗂️ *ISI ARSIP*");
            for (name, _) in list.iter().take(20) {
                let flag = if is_suspicious_name(name) { " ⚠️" } else { "" };
                out.push_str(&format!("\n• {}{}", trunc_name(name, 60), flag));
            }
            if list.len() > 20 {
                out.push_str(&format!("\n…dan {} entri lain", list.len() - 20));
            }
            if suspicious > 0 {
                out.push_str(&format!(
                    "\n⚠️ {suspicious} entri mencurigakan ditandai ⚠️ di atas."
                ));
            }
            out.push_str("\nℹ️ Ukuran per entri 7z tidak dibaca bot.");
            out
        }
        Err(reason) => format!(
            "\n\n🗜️ *7-Zip*\nℹ️ Daftar entri tidak bisa dibaca lokal ({reason}) — \
             kebanyakan file 7z memang begitu. Ekstrak dengan aplikasi 7-Zip buat lihat isinya."
        ),
    }
}

// ------------------------------------------------------------ test

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Bangun ZIP valid: entri (nama, isi, deflate?).
    fn fixture_zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data, deflate) in entries {
            let (method, stored): (u16, Vec<u8>) = if *deflate {
                let mut enc =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                enc.write_all(data).unwrap();
                (8, enc.finish().unwrap())
            } else {
                (0, data.to_vec())
            };
            let local_offset = out.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes()); // version
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc (parser tidak cek)
            out.extend_from_slice(&(stored.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&stored);

            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes()); // version made by
            central.extend_from_slice(&20u16.to_le_bytes()); // version needed
            central.extend_from_slice(&0u16.to_le_bytes()); // flags
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&(stored.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // comment
            central.extend_from_slice(&0u16.to_le_bytes()); // disk
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attr
            central.extend_from_slice(&0u32.to_le_bytes()); // external attr
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn zip_parse_dan_isi() {
        let zip = fixture_zip(&[
            ("halo.txt", b"halo dunia", false),
            ("folder/data.bin", &[7u8; 100], true),
            ("jahat.exe", b"MZxxxx", false),
        ]);
        let entries = parse_zip(&zip).expect("zip harus terbaca");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].name, "halo.txt");
        assert_eq!(entries[1].uncompressed, 100);
        assert_eq!(read_zip_entry(&zip, &entries[1]).unwrap(), vec![7u8; 100]);
        assert_eq!(zip_subtype(&entries), None);
        assert!(is_suspicious_name("jahat.exe"));
        assert!(is_suspicious_name("../keluar.txt"));
        assert!(!is_suspicious_name("dokumen.pdf"));

        let text = describe(&zip, "application/zip", Some("arsip.zip"));
        assert!(text.contains("Total entri: 3"), "{text}");
        assert!(text.contains("jahat.exe ⚠️"), "{text}");
        assert!(text.contains("1 entri mencurigakan"), "{text}");
    }

    #[test]
    fn docx_core_dan_app_xml() {
        let core = br#"<?xml version="1.0"?><cp:coreProperties xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:cp="x" xmlns:dcterms="y"><dc:title>Tugas &amp; Laporan</dc:title><dc:creator>Renzy</dc:creator><cp:lastModifiedBy>Kenny</cp:lastModifiedBy><dcterms:created>2026-12-20T08:30:00Z</dcterms:created><dcterms:modified>2026-12-21T09:00:00Z</dcterms:modified></cp:coreProperties>"#;
        let app = br#"<Properties><Application>Microsoft Office Word</Application><Pages>5</Pages><Words>1234</Words></Properties>"#;
        let zip = fixture_zip(&[
            ("[Content_Types].xml", b"<Types/>", true),
            ("word/document.xml", b"<w:document/>", true),
            ("docProps/core.xml", core, true),
            ("docProps/app.xml", app, false),
            ("word/media/image1.png", b"\x89PNG", false),
        ]);
        let entries = parse_zip(&zip).unwrap();
        assert_eq!(zip_subtype(&entries), Some("DOCX (Word)"));

        let text = describe(
            &zip,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Some("tugas.docx"),
        );
        assert!(text.contains("DOCX (Word)"), "{text}");
        assert!(text.contains("Judul: Tugas & Laporan"), "{text}");
        assert!(text.contains("Penulis: Renzy"), "{text}");
        assert!(text.contains("Terakhir diubah oleh: Kenny"), "{text}");
        assert!(text.contains("20 Des 2026, 08:30:00 UTC"), "{text}");
        assert!(text.contains("Aplikasi: Microsoft Office Word"), "{text}");
        assert!(text.contains("Halaman: 5"), "{text}");
        assert!(text.contains("Kata: 1234"), "{text}");
        assert!(text.contains("Media tertanam: 1 file"), "{text}");
        assert!(!text.contains("⚠️"), "{text}");
    }

    #[test]
    fn pdf_info_dan_halaman() {
        let pdf = b"%PDF-1.7\n\
            1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
            2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj\n\
            3 0 obj << /Type /Page /Parent 2 0 R >> endobj\n\
            4 0 obj << /Type/Page /Parent 2 0 R >> endobj\n\
            5 0 obj << /Title (Laporan \\(Final\\)) /Author (Renzy) \
            /Creator (Word) /Producer (Acrobat) \
            /CreationDate (D:20261220153000+07'00') >> endobj\n\
            trailer << /Root 1 0 R /Info 5 0 R >>\n%%EOF";
        let info = parse_pdf(pdf);
        assert_eq!(info.version, "1.7");
        assert_eq!(info.pages, Some(2));
        assert!(!info.pages_estimated);
        assert!(!info.encrypted);
        assert_eq!(info.title.as_deref(), Some("Laporan (Final)"));
        assert_eq!(info.author.as_deref(), Some("Renzy"));
        assert_eq!(fmt_pdf_date("D:20261220153000+07'00'"), "20 Des 2026, 15:30:00 (UTC+07)");

        let text = describe(pdf, "application/pdf", Some("laporan.pdf"));
        assert!(text.contains("Halaman: 2"), "{text}");
        assert!(text.contains("Terenkripsi/password: tidak"), "{text}");
    }

    #[test]
    fn pdf_hex_utf16_dan_encrypt() {
        // Judul UTF-16BE "Halo" sebagai hex string + /Encrypt.
        let pdf = b"%PDF-2.0\ntrailer << /Encrypt 9 0 R >>\n\
            5 0 obj << /Title <FEFF00480061006C006F> >> endobj";
        let info = parse_pdf(pdf);
        assert!(info.encrypted);
        assert_eq!(info.title.as_deref(), Some("Halo"));
    }

    #[test]
    fn mismatch_ekstensi() {
        // EXE menyamar jadi PDF: bahaya.
        let exe = b"MZ\x90\x00program";
        assert_eq!(real_type(exe), RealType::Exe);
        let warn = mismatch_warning(Some("pdf"), RealType::Exe).unwrap();
        assert!(warn.contains("🚨"), "{warn}");
        // Cocok: tidak ada peringatan.
        assert!(mismatch_warning(Some("pdf"), RealType::Pdf).is_none());
        assert!(mismatch_warning(Some("docx"), RealType::Zip).is_none());
        // PNG dinamai .jpg: catatan ringan.
        let warn = mismatch_warning(Some("jpg"), RealType::Image(Kind::Png)).unwrap();
        assert!(warn.contains("ℹ️"), "{warn}");
        assert_eq!(extension_of(Some("Tugas.DOCX")).as_deref(), Some("docx"));
        assert_eq!(extension_of(Some("tanpa-ekstensi")), None);

        let text = describe(exe, "application/pdf", Some("tugas.pdf"));
        assert!(text.contains("🚨"), "{text}");
        assert!(text.contains("file program/binary"), "{text}");
    }

    #[test]
    fn teks_encoding_dan_statistik() {
        let text = "halo dunia\nbaris kedua\n".as_bytes();
        assert_eq!(real_type(text), RealType::Text);
        assert_eq!(guess_encoding(text), "ASCII");
        let report = describe(text, "text/plain", Some("catatan.txt"));
        assert!(report.contains("Baris: 2"), "{report}");
        assert!(report.contains("Kata: 4"), "{report}");
        assert!(report.contains("LF (Unix)"), "{report}");

        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("halo\n".encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        assert_eq!(guess_encoding(&utf16), "UTF-16 LE");
        assert_eq!(real_type(&utf16), RealType::Text);
    }

    #[test]
    fn rar4_daftar_entri() {
        // Signature + main header + satu file header "halo.txt" (unp 9).
        let mut rar = Vec::new();
        rar.extend_from_slice(b"Rar!\x1A\x07\x00");
        // Main header: crc(2) type 0x73 flags 0 size 13 + 6 byte isi.
        rar.extend_from_slice(&[0, 0, 0x73, 0, 0, 13, 0, 0, 0, 0, 0, 0, 0]);
        // File header 32 byte + nama; pack_size 0 (stored kosong di fixture).
        let name = b"halo.txt";
        let mut fh = vec![0u8; 32];
        fh[2] = 0x74;
        fh[5..7].copy_from_slice(&((32 + name.len()) as u16).to_le_bytes());
        fh[7..11].copy_from_slice(&0u32.to_le_bytes()); // pack
        fh[11..15].copy_from_slice(&9u32.to_le_bytes()); // unp
        fh[26..28].copy_from_slice(&(name.len() as u16).to_le_bytes());
        rar.extend_from_slice(&fh);
        rar.extend_from_slice(name);
        let entries = parse_rar(&rar).expect("rar4 harus terbaca");
        assert_eq!(entries, vec![("halo.txt".to_string(), 9)]);
    }

    #[test]
    fn tujuh_z_header_poloso_dan_encoded() {
        // Header polos: kHeader, FilesInfo(2 file), kName "a.txt","b.exe", kEnd.
        let mut header = vec![0x01u8, 0x05, 0x02, 0x11];
        let mut names = vec![0u8]; // external = 0
        for n in ["a.txt", "b.exe"] {
            for u in n.encode_utf16() {
                names.extend_from_slice(&u.to_le_bytes());
            }
            names.extend_from_slice(&0u16.to_le_bytes());
        }
        header.push(names.len() as u8); // ukuran properti (<128, vint 1 byte)
        header.extend_from_slice(&names);
        header.push(0x00); // kEnd FilesInfo
        header.push(0x00); // kEnd header

        let mut seven = Vec::new();
        seven.extend_from_slice(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0, 4]);
        seven.extend_from_slice(&0u32.to_le_bytes()); // start header crc
        seven.extend_from_slice(&0u64.to_le_bytes()); // next header offset
        seven.extend_from_slice(&(header.len() as u64).to_le_bytes());
        seven.extend_from_slice(&0u32.to_le_bytes()); // next header crc
        seven.extend_from_slice(&header);
        let names = parse_7z_names(&seven).expect("7z polos harus terbaca");
        assert_eq!(names, vec!["a.txt".to_string(), "b.exe".to_string()]);
        let report = describe(&seven, "application/x-7z-compressed", Some("arsip.7z"));
        assert!(report.contains("b.exe ⚠️"), "{report}");

        // Header encoded: jujur tidak terbaca.
        let mut enc = seven.clone();
        enc[32] = 0x17;
        assert!(parse_7z_names(&enc).is_err());
    }

    #[test]
    fn apk_package_dan_dex() {
        // AXML minimal: header file + string pool UTF-16.
        let strings = ["package", "com.renzy.asuma", "android.permission.INTERNET"];
        let mut pool_data = Vec::new();
        let mut offsets = Vec::new();
        for s in strings {
            offsets.push(pool_data.len() as u32);
            let units: Vec<u16> = s.encode_utf16().collect();
            pool_data.extend_from_slice(&(units.len() as u16).to_le_bytes());
            for u in units {
                pool_data.extend_from_slice(&u.to_le_bytes());
            }
            pool_data.extend_from_slice(&0u16.to_le_bytes());
        }
        let header_size = 28usize;
        let strings_start = header_size + offsets.len() * 4;
        let chunk_size = strings_start + pool_data.len();
        let mut manifest = Vec::new();
        manifest.extend_from_slice(&0x0003u16.to_le_bytes()); // RES_XML_TYPE
        manifest.extend_from_slice(&8u16.to_le_bytes());
        manifest.extend_from_slice(&((8 + chunk_size) as u32).to_le_bytes());
        manifest.extend_from_slice(&0x0001u16.to_le_bytes()); // string pool
        manifest.extend_from_slice(&(header_size as u16).to_le_bytes());
        manifest.extend_from_slice(&(chunk_size as u32).to_le_bytes());
        manifest.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        manifest.extend_from_slice(&0u32.to_le_bytes()); // style count
        manifest.extend_from_slice(&0u32.to_le_bytes()); // flags (UTF-16)
        manifest.extend_from_slice(&(strings_start as u32).to_le_bytes());
        manifest.extend_from_slice(&0u32.to_le_bytes()); // styles start
        for o in offsets {
            manifest.extend_from_slice(&o.to_le_bytes());
        }
        manifest.extend_from_slice(&pool_data);

        assert_eq!(
            apk_package_guess(&manifest).as_deref(),
            Some("com.renzy.asuma")
        );

        let zip = fixture_zip(&[
            ("AndroidManifest.xml", &manifest, true),
            ("classes.dex", b"dex\n035\0", false),
            ("classes2.dex", b"dex\n035\0", false),
            ("lib/arm64-v8a/libnative.so", b"\x7FELF", false),
            ("META-INF/CERT.RSA", b"cert", false),
        ]);
        let text = describe(&zip, "application/vnd.android.package-archive", Some("asuma.apk"));
        assert!(text.contains("APK (Android)"), "{text}");
        assert!(text.contains("Package (dugaan): `com.renzy.asuma`"), "{text}");
        assert!(text.contains("Kode DEX: 2 file"), "{text}");
        assert!(text.contains("arm64-v8a"), "{text}");
        assert!(text.contains("META-INF/CERT.RSA"), "{text}");
    }


    #[test]
    fn parser_craft_tidak_oom() {
        // Regresi BUG-AUDIT-2 H-A: header bohong tidak boleh memicu
        // alokasi jauh melebihi ukuran file.
        // RAR4: header 32 byte berulang, name_size=0xFFFF menunjuk
        // byte yang sama (dulu 100.000 x 64 KB).
        let mut rar = Vec::new();
        rar.extend_from_slice(b"Rar!\x1A\x07\x00");
        let mut fh = vec![0u8; 32];
        fh[2] = 0x74;
        fh[5..7].copy_from_slice(&32u16.to_le_bytes());
        fh[26..28].copy_from_slice(&0xFFFFu16.to_le_bytes());
        for _ in 0..1000 {
            rar.extend_from_slice(&fh);
        }
        rar.extend_from_slice(&[b'A'; 65_536]);
        assert!(parse_rar(&rar).is_none());

        // RAR5: name_len raksasa di header kecil.
        let mut rar5 = Vec::new();
        rar5.extend_from_slice(b"Rar!\x1A\x07\x01\x00");
        rar5.extend_from_slice(&0u32.to_le_bytes()); // crc
        let body: &[u8] = &[
            2, 0, // type=file, flags
            0, 1, 0, // file_flags, unpacked, attributes
            0, 0, // compression, host OS
            0xFF, 0xFF, 0x03, // name_len vint = 65535
        ];
        rar5.push(body.len() as u8); // header_size
        rar5.extend_from_slice(body);
        rar5.extend_from_slice(&[b'A'; 65_536]);
        assert!(parse_rar(&rar5).is_none());

        // APK string pool UTF-8: 4096 offset semua menunjuk string
        // yang sama (dulu ~16 GB salinan untuk string 3,9 MB).
        let build_pool = |pool_data: &[u8]| -> Vec<u8> {
            let header_size = 28usize;
            let count = 4096usize;
            let strings_start = header_size + count * 4;
            let chunk_size = strings_start + pool_data.len();
            let mut m = Vec::new();
            m.extend_from_slice(&0x0003u16.to_le_bytes());
            m.extend_from_slice(&8u16.to_le_bytes());
            m.extend_from_slice(&((8 + chunk_size) as u32).to_le_bytes());
            m.extend_from_slice(&0x0001u16.to_le_bytes());
            m.extend_from_slice(&(header_size as u16).to_le_bytes());
            m.extend_from_slice(&(chunk_size as u32).to_le_bytes());
            m.extend_from_slice(&(count as u32).to_le_bytes());
            m.extend_from_slice(&0u32.to_le_bytes());
            m.extend_from_slice(&0x100u32.to_le_bytes()); // flags UTF-8
            m.extend_from_slice(&(strings_start as u32).to_le_bytes());
            m.extend_from_slice(&0u32.to_le_bytes());
            for _ in 0..count {
                m.extend_from_slice(&0u32.to_le_bytes()); // semua offset 0
            }
            m.extend_from_slice(pool_data);
            m
        };
        // String sah + offset duplikat: tetap terbaca sekali.
        let mut pool = vec![15u8, 15];
        pool.extend_from_slice(b"com.renzy.asuma\0");
        assert_eq!(
            apk_package_guess(&build_pool(&pool)).as_deref(),
            Some("com.renzy.asuma")
        );
        // String raksasa tanpa NUL dalam cap: ditolak, bukan disalin.
        let mut pool = vec![0xFFu8, 0xFF, 0xFF, 0xFF];
        pool.extend_from_slice(&[b'a'; 100_000]);
        pool.push(0);
        assert!(apk_package_guess(&build_pool(&pool)).is_none());
    }

    #[test]
    fn xml_entities_dan_tag() {
        let xml = "<dc:title>A &amp; B &#8212; C</dc:title><Pages>3</Pages><Empty/>";
        assert_eq!(xml_tag(xml, "dc:title").as_deref(), Some("A & B — C"));
        assert_eq!(xml_tag(xml, "Pages").as_deref(), Some("3"));
        assert_eq!(xml_tag(xml, "Empty"), None);
        assert_eq!(xml_tag(xml, "TidakAda"), None);
        assert_eq!(fmt_iso_date("2026-12-21T09:30:00Z"), "21 Des 2026, 09:30:00 UTC");
    }
}
