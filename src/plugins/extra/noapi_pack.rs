//! Paket plugin "tanpa API" (order Renzy 2026-12-20): tidak ada API
//! key, tidak ada endpoint `api.*` REST. Semua komputasi lokal
//! (QR, dataset tertanam, hitung umur/shio/weton, ship, OCR via
//! tesseract di container) atau scrape halaman web publik
//! (KBBI kbbi.web.id, wallpaper Wallhaven) atau endpoint web
//! keyless keluarga Google Translate yang sama dengan .translate
//! (.tts memakai translate_tts).
//!
//! .meme sengaja tidak dibuat: sumber meme publik yang dicek
//! (old.reddit.com 302 ke login, memedroid 403, 1cak JS-heavy)
//! tidak bisa di-scrape andal tanpa API.

use std::io::Cursor;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::lib::handle::Ctx;
use crate::lib::{scrape, setup};

pub const COMMANDS: &[&str] = &[
    "qr", "qrcode",
    "tts", "speak",
    "kbbi", "arti",
    "quote", "quotes", "katabijak",
    "fakta", "fact",
    "pantun",
    "joke", "jokes", "lucu", "lelucon",
    "truth",
    "dare",
    "ship", "shipper",
    "hitungumur", "umurlahir",
    "shio",
    "weton",
    "wallpaper", "wp",
    "ocr", "totext",
];

const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    if matches!(cmd, "tts" | "speak" | "kbbi" | "arti" | "wallpaper" | "wp" | "ocr" | "totext") {
        let _ = ctx.m.react("⏳").await;
    }
    match cmd {
        "qr" | "qrcode" => qr(ctx).await?,
        "tts" | "speak" => tts(ctx).await?,
        "kbbi" | "arti" => kbbi(ctx).await?,
        "quote" | "quotes" | "katabijak" => {
            ctx.reply(format!("💬 *QUOTE*\n\n_\"{}\"_", pick(QUOTES))).await?
        }
        "fakta" | "fact" => {
            ctx.reply(format!("🧠 *FAKTA UNIK*\n\n{}", pick(FAKTA))).await?
        }
        "pantun" => ctx.reply(format!("🌸 *PANTUN*\n\n{}", pick(PANTUN))).await?,
        "joke" | "jokes" | "lucu" | "lelucon" => {
            ctx.reply(format!("🤣 *JOKE*\n\n{}", pick(JOKES))).await?
        }
        "truth" => ctx.reply(format!("🤫 *TRUTH*\n\n{}", pick(TRUTH))).await?,
        "dare" => ctx.reply(format!("🔥 *DARE*\n\n{}", pick(DARE))).await?,
        "ship" | "shipper" => ship(ctx).await?,
        "hitungumur" | "umurlahir" => hitung_umur(ctx).await?,
        "shio" => shio_cmd(ctx).await?,
        "weton" => weton_cmd(ctx).await?,
        "wallpaper" | "wp" => wallpaper(ctx).await?,
        "ocr" | "totext" => ocr(ctx).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Indeks acak sederhana dari jam sistem (cukup untuk fun).
fn pick_idx(len: usize) -> usize {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    // xorshift agar bit rendah tidak berpola.
    let mut x = nanos ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % len.max(1) as u64) as usize
}

fn pick(list: &'static [&'static str]) -> &'static str {
    list[pick_idx(list.len())]
}

// ---------------------------------------------------------------------------
// .qr — QR code lokal (crate qrcode, render PNG sendiri pakai image).
// ---------------------------------------------------------------------------

/// Render teks jadi PNG QR code (skala 12px/modul, quiet zone 4 modul).
pub fn qr_png(text: &str) -> anyhow::Result<Vec<u8>> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)
        .map_err(|e| anyhow::anyhow!("teks terlalu panjang untuk QR: {e}"))?;
    let width = code.width();
    let colors = code.to_colors();
    let scale: u32 = 12;
    let quiet: u32 = 4;
    let size = (width as u32 + quiet * 2) * scale;
    let mut img = image::GrayImage::from_pixel(size, size, image::Luma([255u8]));
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == qrcode::Color::Dark {
                let px = (x as u32 + quiet) * scale;
                let py = (y as u32 + quiet) * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        img.put_pixel(px + dx, py + dy, image::Luma([0u8]));
                    }
                }
            }
        }
    }
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)?;
    Ok(buf.into_inner())
}

async fn qr(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "🔳 *QR CODE*\n\n> Buat QR dari teks/link, lokal tanpa API.\n\n*Contoh:*\n> {}qr https://example.com",
                ctx.used_prefix
            ))
            .await;
    }
    if text.chars().count() > 1000 {
        return ctx.reply("❌ Teks kepanjangan, maks 1000 karakter.").await;
    }
    match qr_png(text) {
        Ok(png) => {
            setup::send_image(ctx.client(), ctx.chat(), png, Some(&format!("🔳 QR: {text}"))).await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// .tts — endpoint web Google Translate (translate_tts, keyless,
// keluarga yang sama dengan .translate). Hasil MP3 dikirim voice note.
// ---------------------------------------------------------------------------

const TTS_LANGS: &[&str] = &[
    "id", "en", "ja", "ko", "zh", "ar", "ms", "th", "vi", "hi", "es", "fr", "de", "ru", "pt",
    "it", "nl", "tr", "jv", "su",
];

/// Parse argumen tts: "[kode bahasa] <teks>" -> (bahasa, teks).
/// Bahasa default "id"; kode hanya dikenali bila token pertama
/// ada di daftar bahasa yang didukung.
pub fn parse_tts(text: &str) -> (String, String) {
    let text = text.trim();
    if let Some((first, rest)) = text.split_once(char::is_whitespace) {
        let code = first.trim().to_lowercase();
        if TTS_LANGS.contains(&code.as_str()) && !rest.trim().is_empty() {
            return (code, rest.trim().to_string());
        }
    }
    ("id".to_string(), text.to_string())
}

/// Potong teks jadi chunk <= 180 karakter di batas kata
/// (batas endpoint translate_tts sekitar 200 karakter).
pub fn tts_chunks(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if cur.chars().count() + word.chars().count() + 1 > 180 && !cur.is_empty() {
            chunks.push(cur.clone());
            cur.clear();
        }
        // Kata tunggal super panjang dipotong paksa.
        let mut w = word;
        while w.chars().count() > 180 {
            let cut: String = w.chars().take(180).collect();
            if !cur.is_empty() {
                chunks.push(cur.clone());
                cur.clear();
            }
            chunks.push(cut);
            w = &w[w.char_indices().nth(180).map(|(i, _)| i).unwrap_or(w.len())..];
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks
}

async fn tts(ctx: &Ctx) -> anyhow::Result<()> {
    let (lang, text) = parse_tts(&ctx.text);
    if text.is_empty() {
        return ctx
            .reply(format!(
                "🔊 *TTS*\n\n> Teks jadi suara (voice note).\n\n*Contoh:*\n> {0}tts halo semuanya\n> {0}tts en hello everyone",
                ctx.used_prefix
            ))
            .await;
    }
    if text.chars().count() > 1000 {
        return ctx.reply("❌ Teks kepanjangan, maks 1000 karakter.").await;
    }
    let mut mp3: Vec<u8> = Vec::new();
    for chunk in tts_chunks(&text) {
        let resp = ctx
            .state
            .http
            .get("https://translate.google.com/translate_tts")
            .query(&[
                ("ie", "UTF-8"),
                ("client", "tw-ob"),
                ("tl", lang.as_str()),
                ("q", chunk.as_str()),
            ])
            .header("User-Agent", BROWSER_UA)
            .timeout(Duration::from_secs(20))
            .send()
            .await;
        match resp {
            Ok(r) if r.status().is_success() => match r.bytes().await {
                Ok(b) if !b.is_empty() => mp3.extend_from_slice(&b),
                _ => return ctx.reply("❌ Gagal mengambil suara dari server.").await,
            },
            _ => return ctx.reply("❌ Gagal mengambil suara dari server.").await,
        }
    }
    if mp3.is_empty() {
        return ctx.reply("❌ Gagal mengambil suara dari server.").await;
    }
    // MP3 gabungan -> opus voice note via ffmpeg (setup::send_audio).
    setup::send_audio(ctx.client(), ctx.chat(), mp3, true).await
}

// ---------------------------------------------------------------------------
// .kbbi — scrape kbbi.web.id (halaman publik, tanpa API).
// ---------------------------------------------------------------------------

/// Decode entitas HTML umum + numerik (&#183; dll).
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let ent = &tail[1..end];
        let decoded: Option<String> = match ent {
            "amp" => Some("&".into()),
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "quot" => Some("\"".into()),
            "apos" | "#39" => Some("'".into()),
            "nbsp" => Some(" ".into()),
            _ if ent.starts_with('#') => ent[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string()),
            _ => None,
        };
        match decoded {
            Some(d) => {
                out.push_str(&d);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Buang tag HTML, <br> jadi baris baru, rapikan spasi.
fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(pos) = rest.find('<') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find('>') else { break };
        let tag = tail[1..end].trim().to_lowercase();
        if tag.starts_with("br") {
            out.push('\n');
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    let decoded = decode_entities(&out);
    decoded
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Ambil definisi dari HTML kbbi.web.id (div#d1). None bila kata
/// tidak ditemukan.
pub fn parse_kbbi(html: &str) -> Option<String> {
    let start = html.find("id=\"d1\"")?;
    let after = &html[start..];
    let gt = after.find('>')?;
    let body = &after[gt + 1..];
    // Definisi berakhir di penutup div berikutnya / blok turunan.
    let end = ["</div>", "id=\"d2\"", "<h3"]
        .iter()
        .filter_map(|m| body.find(m))
        .min()
        .unwrap_or(body.len().min(6000));
    let text = strip_html(&body[..end]);
    if text.is_empty() || text.to_lowercase().contains("tidak ditemukan") {
        return None;
    }
    Some(text.chars().take(1500).collect())
}

async fn kbbi(ctx: &Ctx) -> anyhow::Result<()> {
    let word = ctx.text.trim().to_lowercase();
    let word = word.split_whitespace().next().unwrap_or("");
    if word.is_empty() || !word.chars().all(|c| c.is_alphabetic() || c == '-') {
        return ctx
            .reply(format!(
                "📖 *KBBI*\n\n> Arti kata menurut Kamus Besar Bahasa Indonesia.\n\n*Contoh:*\n> {}kbbi cinta",
                ctx.used_prefix
            ))
            .await;
    }
    let url = format!("https://kbbi.web.id/{word}");
    let resp = ctx
        .state
        .http
        .get(&url)
        .header("User-Agent", BROWSER_UA)
        .header("Accept-Language", "id-ID,id;q=0.9")
        .timeout(Duration::from_secs(20))
        .send()
        .await;
    let html = match resp {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => return ctx.reply("❌ Gagal mengambil data KBBI, coba lagi nanti.").await,
    };
    match parse_kbbi(&html) {
        Some(def) => {
            ctx.reply(format!("📖 *KBBI — {word}*\n\n{def}\n\n_Sumber: kbbi.web.id_"))
                .await
        }
        None => {
            ctx.reply(format!(
                "❌ Kata *{word}* tidak ditemukan di KBBI. Cek ejaannya ya."
            ))
            .await
        }
    }
}

// ---------------------------------------------------------------------------
// .ship — kecocokan dua orang, deterministik dari nama (lokal).
// ---------------------------------------------------------------------------

/// Skor ship 0-100 deterministik, tidak peduli urutan nama.
pub fn ship_score(a: &str, b: &str) -> u32 {
    let mut pair = [a.trim().to_lowercase(), b.trim().to_lowercase()];
    pair.sort();
    let joined = format!("{}❤{}", pair[0], pair[1]);
    // FNV-1a 64-bit.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in joined.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 101) as u32
}

fn ship_bar(score: u32) -> String {
    let filled = (score / 10) as usize;
    format!("{}{}", "❤️".repeat(filled), "🤍".repeat(10 - filled))
}

fn ship_desc(score: u32) -> &'static str {
    match score {
        90..=100 => "Jodoh banget! Langsung gas nikah 💍",
        75..=89 => "Cocok banget, tinggal berani nembak 💕",
        60..=74 => "Ada chemistry, lanjutkan pendekatan 😊",
        45..=59 => "Lumayan, butuh usaha lebih 🤔",
        30..=44 => "Agak berat, tapi siapa tau 😅",
        _ => "Mending temenan aja deh 🙏",
    }
}

async fn ship(ctx: &Ctx) -> anyhow::Result<()> {
    // Dua mention, atau dua nama dipisah "|" / spasi.
    let mentions = &ctx.m.mentioned_jid;
    let (a, b, mention_jids): (String, String, Vec<String>) = if mentions.len() >= 2 {
        let num = |j: &str| {
            j.split('@')
                .next()
                .unwrap_or(j)
                .split(':')
                .next()
                .unwrap_or(j)
                .to_string()
        };
        (
            num(&mentions[0]),
            num(&mentions[1]),
            vec![mentions[0].clone(), mentions[1].clone()],
        )
    } else {
        let text = ctx.text.trim();
        let parts: Vec<&str> = if text.contains('|') {
            text.split('|').map(|s| s.trim()).filter(|s| !s.is_empty()).collect()
        } else {
            text.split_whitespace().collect()
        };
        if parts.len() < 2 {
            return ctx
                .reply(format!(
                    "💘 *SHIP*\n\n> Cek kecocokan dua orang.\n\n*Contoh:*\n> {0}ship @user1 @user2\n> {0}ship Budi|Sari",
                    ctx.used_prefix
                ))
                .await;
        }
        (
            parts[0].trim_start_matches('@').to_string(),
            parts[1].trim_start_matches('@').to_string(),
            Vec::new(),
        )
    };
    let score = ship_score(&a, &b);
    let label = |n: &str| {
        if n.chars().all(|c| c.is_ascii_digit()) {
            format!("@{n}")
        } else {
            n.to_string()
        }
    };
    let text = format!(
        "💘 *SHIP*\n\n{} ❤️ {}\n\n{}\n*Kecocokan: {score}%*\n{}",
        label(&a),
        label(&b),
        ship_bar(score),
        ship_desc(score)
    );
    if mention_jids.is_empty() {
        ctx.reply(text).await
    } else {
        setup::send_text_mentions(ctx.client(), ctx.chat(), &text, mention_jids).await
    }
}

// ---------------------------------------------------------------------------
// Tanggal lokal: .hitungumur / .shio / .weton.
// ---------------------------------------------------------------------------

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(month: u32, year: i64) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Parse tanggal "dd-mm-yyyy" / "dd/mm/yyyy" / "yyyy-mm-dd".
pub fn parse_tanggal(s: &str) -> Option<(u32, u32, i64)> {
    let s = s.trim();
    let parts: Vec<&str> = s.split(['-', '/', '.']).collect();
    if parts.len() != 3 {
        return None;
    }
    let nums: Vec<i64> = parts.iter().map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let (day, month, year) = if parts[0].len() == 4 {
        (nums[2] as u32, nums[1] as u32, nums[0])
    } else {
        (nums[0] as u32, nums[1] as u32, nums[2])
    };
    if !(1..=12).contains(&month) || !(1900..=2100).contains(&year) {
        return None;
    }
    if day == 0 || day > days_in_month(month, year) {
        return None;
    }
    Some((day, month, year))
}

/// Hari sejak 1970-01-01 (days_from_civil Howard Hinnant).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

const HARI: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];
const NEPTU_HARI: [u32; 7] = [5, 4, 3, 7, 8, 6, 9];
const PASARAN: [&str; 5] = ["Legi", "Pahing", "Pon", "Wage", "Kliwon"];
const NEPTU_PASARAN: [u32; 5] = [5, 9, 7, 4, 8];

/// (nama hari, pasaran, total neptu). Jangkar: 17-08-1945 = Jumat Legi.
pub fn weton_of(day: u32, month: u32, year: i64) -> (&'static str, &'static str, u32) {
    let days = days_from_civil(year, month, day);
    let hari_idx = (days + 4).rem_euclid(7) as usize; // 1970-01-01 = Kamis
    let anchor = days_from_civil(1945, 8, 17);
    let pasaran_idx = (days - anchor).rem_euclid(5) as usize;
    (
        HARI[hari_idx],
        PASARAN[pasaran_idx],
        NEPTU_HARI[hari_idx] + NEPTU_PASARAN[pasaran_idx],
    )
}

fn pasaran_sifat(pasaran: &str) -> &'static str {
    match pasaran {
        "Legi" => "tenang, mudah bergaul, rezeki lancar",
        "Pahing" => "ambisius, pekerja keras, pantang menyerah",
        "Pon" => "bijaksana, suka menolong, disegani",
        "Wage" => "sederhana, setia, berpikir sebelum bertindak",
        _ => "peka, intuitif, punya daya tarik kuat", // Kliwon
    }
}

const SHIO: [(&str, &str); 12] = [
    ("Tikus", "🐀"),
    ("Kerbau", "🐂"),
    ("Macan", "🐅"),
    ("Kelinci", "🐇"),
    ("Naga", "🐉"),
    ("Ular", "🐍"),
    ("Kuda", "🐎"),
    ("Kambing", "🐐"),
    ("Monyet", "🐒"),
    ("Ayam", "🐓"),
    ("Anjing", "🐕"),
    ("Babi", "🐖"),
];
const UNSUR: [&str; 5] = ["Kayu", "Api", "Tanah", "Logam", "Air"];

/// (shio, emoji, unsur) dari tahun Masehi. Jangkar: 2024 = Naga Kayu.
/// Catatan: tahun shio berganti saat Imlek, jadi kelahiran Januari/
/// awal Februari bisa masuk shio tahun sebelumnya.
pub fn shio_of(year: i64) -> (&'static str, &'static str, &'static str) {
    let idx = (year - 4).rem_euclid(12) as usize;
    let unsur = UNSUR[((year - 4).rem_euclid(10) / 2) as usize];
    (SHIO[idx].0, SHIO[idx].1, unsur)
}

fn zodiac_of(day: u32, month: u32) -> &'static str {
    const STARTS: [(u32, u32, &str); 12] = [
        (1, 20, "Aquarius"),
        (2, 19, "Pisces"),
        (3, 21, "Aries"),
        (4, 20, "Taurus"),
        (5, 21, "Gemini"),
        (6, 21, "Cancer"),
        (7, 23, "Leo"),
        (8, 23, "Virgo"),
        (9, 23, "Libra"),
        (10, 23, "Scorpio"),
        (11, 22, "Sagitarius"),
        (12, 22, "Capricorn"),
    ];
    let mut current = "Capricorn";
    for (m, d, name) in STARTS {
        if (month, day) >= (m, d) {
            current = name;
        }
    }
    current
}

/// Umur (tahun, bulan, hari) dari tanggal lahir ke tanggal acuan.
pub fn umur_of(lahir: (u32, u32, i64), kini: (u32, u32, i64)) -> Option<(i64, i64, i64)> {
    let (d1, m1, y1) = lahir;
    let (d2, m2, y2) = kini;
    if days_from_civil(y1, m1, d1) > days_from_civil(y2, m2, d2) {
        return None;
    }
    let mut tahun = y2 - y1;
    let mut bulan = i64::from(m2) - i64::from(m1);
    let mut hari = i64::from(d2) - i64::from(d1);
    if hari < 0 {
        bulan -= 1;
        // Hari di bulan sebelum bulan acuan.
        let (pm, py) = if m2 == 1 { (12, y2 - 1) } else { (m2 - 1, y2) };
        hari += i64::from(days_in_month(pm, py));
    }
    if bulan < 0 {
        tahun -= 1;
        bulan += 12;
    }
    Some((tahun, bulan, hari))
}

fn today_wib() -> (u32, u32, i64) {
    use chrono::Datelike;
    let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
    let now = chrono::Utc::now().with_timezone(&offset);
    (now.day(), now.month(), i64::from(now.year()))
}

async fn hitung_umur(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(lahir) = parse_tanggal(ctx.text.trim()) else {
        return ctx
            .reply(format!(
                "🎂 *HITUNG UMUR*\n\n> Masukkan tanggal lahir.\n\n*Contoh:*\n> {}hitungumur 17-08-2005",
                ctx.used_prefix
            ))
            .await;
    };
    let kini = today_wib();
    let Some((tahun, bulan, hari)) = umur_of(lahir, kini) else {
        return ctx.reply("❌ Tanggal lahirnya di masa depan tuh 😅").await;
    };
    let (d, m, y) = lahir;
    let total_hari = days_from_civil(kini.2, kini.1, kini.0) - days_from_civil(y, m, d);
    // Ulang tahun berikutnya.
    let mut ultah_tahun = kini.2;
    if (m, d) <= (kini.1, kini.0) {
        ultah_tahun += 1;
    }
    let d_ultah = d.min(days_in_month(m, ultah_tahun));
    let sisa = days_from_civil(ultah_tahun, m, d_ultah)
        - days_from_civil(kini.2, kini.1, kini.0);
    let (hari_nama, pasaran, neptu) = weton_of(d, m, y);
    let (shio, emoji, unsur) = shio_of(y);
    ctx.reply(format!(
        "🎂 *HITUNG UMUR*\n\n\
         Lahir: {d:02}-{m:02}-{y} ({hari_nama} {pasaran})\n\
         Umur: *{tahun} tahun {bulan} bulan {hari} hari*\n\
         Total hidup: {total_hari} hari\n\
         Ulang tahun ke-{}: {sisa} hari lagi 🎉\n\n\
         ⭐ Zodiak: {}\n\
         {emoji} Shio: {shio} {unsur}\n\
         🧮 Neptu weton: {neptu}",
        tahun + 1,
        zodiac_of(d, m)
    ))
    .await
}

async fn shio_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim();
    let year = parse_tanggal(text)
        .map(|(_, _, y)| y)
        .or_else(|| text.parse::<i64>().ok().filter(|y| (1900..=2100).contains(y)));
    let Some(year) = year else {
        return ctx
            .reply(format!(
                "🐉 *SHIO*\n\n> Masukkan tahun atau tanggal lahir.\n\n*Contoh:*\n> {0}shio 2008\n> {0}shio 17-08-2008",
                ctx.used_prefix
            ))
            .await;
    };
    let (shio, emoji, unsur) = shio_of(year);
    ctx.reply(format!(
        "{emoji} *SHIO {year}*\n\nShio: *{shio} {unsur}*\n\n_Catatan: tahun shio berganti saat Imlek, kelahiran Januari/awal Februari bisa masuk shio tahun sebelumnya._"
    ))
    .await
}

async fn weton_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((d, m, y)) = parse_tanggal(ctx.text.trim()) else {
        return ctx
            .reply(format!(
                "🧮 *WETON*\n\n> Hitung weton Jawa dari tanggal.\n\n*Contoh:*\n> {}weton 17-08-1945",
                ctx.used_prefix
            ))
            .await;
    };
    let (hari, pasaran, neptu) = weton_of(d, m, y);
    ctx.reply(format!(
        "🧮 *WETON*\n\nTanggal: {d:02}-{m:02}-{y}\nWeton: *{hari} {pasaran}*\nNeptu: {neptu} (hari {} + pasaran {})\nSifat {pasaran}: {}",
        NEPTU_HARI[HARI.iter().position(|h| *h == hari).unwrap_or(0)],
        NEPTU_PASARAN[PASARAN.iter().position(|p| *p == pasaran).unwrap_or(0)],
        pasaran_sifat(pasaran)
    ))
    .await
}

// ---------------------------------------------------------------------------
// .wallpaper — scrape pencarian Wallhaven (purity SFW), gambar full
// dari w.wallhaven.cc. Tanpa API key (API resminya tidak dipakai).
// ---------------------------------------------------------------------------

/// Ambil id wallpaper dari HTML hasil pencarian Wallhaven.
pub fn parse_wallhaven_ids(html: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("wallhaven.cc/w/") {
        let tail = &rest[pos + "wallhaven.cc/w/".len()..];
        let id: String = tail.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if id.len() >= 5 && !ids.contains(&id) {
            ids.push(id);
        }
        rest = tail;
    }
    ids
}

/// URL gambar full dari id (ekstensi dicoba jpg lalu png).
pub fn wallhaven_full_urls(id: &str) -> Vec<String> {
    let prefix = &id[..2.min(id.len())];
    vec![
        format!("https://w.wallhaven.cc/full/{prefix}/wallhaven-{id}.jpg"),
        format!("https://w.wallhaven.cc/full/{prefix}/wallhaven-{id}.png"),
    ]
}

async fn wallpaper(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim();
    if query.is_empty() {
        return ctx
            .reply(format!(
                "🖼️ *WALLPAPER*\n\n> Cari wallpaper dari Wallhaven.\n\n*Contoh:*\n> {}wallpaper anime girl",
                ctx.used_prefix
            ))
            .await;
    }
    let resp = ctx
        .state
        .http
        .get("https://wallhaven.cc/search")
        .query(&[
            ("q", query),
            ("categories", "111"),
            ("purity", "100"),
            ("sorting", "relevance"),
        ])
        .header("User-Agent", BROWSER_UA)
        .timeout(Duration::from_secs(20))
        .send()
        .await;
    let html = match resp {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => return ctx.reply("❌ Gagal mengambil wallpaper, coba lagi nanti.").await,
    };
    let ids = parse_wallhaven_ids(&html);
    if ids.is_empty() {
        return ctx
            .reply(format!("❌ Wallpaper *{query}* tidak ditemukan."))
            .await;
    }
    // Coba beberapa kandidat acak sampai ada yang terunduh <= 16 MB.
    let start = pick_idx(ids.len());
    for i in 0..ids.len().min(5) {
        let id = &ids[(start + i) % ids.len()];
        for url in wallhaven_full_urls(id) {
            if let Ok(bytes) = scrape::download_bytes(&url, 16 * 1024 * 1024).await {
                return setup::send_image(
                    ctx.client(),
                    ctx.chat(),
                    bytes,
                    Some(&format!(
                        "🖼️ Wallpaper: {query}\nSumber: wallhaven.cc/w/{id}"
                    )),
                )
                .await;
            }
        }
    }
    ctx.reply("❌ Wallpaper ketemu tapi gagal diunduh (mungkin terlalu besar).")
        .await
}

// ---------------------------------------------------------------------------
// .ocr — baca teks dari gambar, lokal via tesseract di container
// (Dockerfile: tesseract-ocr + tesseract-ocr-ind). Tanpa API.
// ---------------------------------------------------------------------------

/// Jalankan tesseract atas byte gambar, kembalikan teksnya.
pub async fn run_ocr(image_bytes: &[u8]) -> anyhow::Result<String> {
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new("tesseract")
        .args(["stdin", "stdout", "-l", "ind+eng", "--psm", "6"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("tesseract tidak tersedia di server: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let bytes = image_bytes.to_vec();
        tokio::spawn(async move {
            let _ = stdin.write_all(&bytes).await;
        });
    }
    let out = tokio::time::timeout(Duration::from_secs(60), child.wait_with_output())
        .await
        .map_err(|_| anyhow::anyhow!("OCR timeout"))??;
    if !out.status.success() {
        anyhow::bail!("tesseract gagal membaca gambar");
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

async fn ocr(ctx: &Ctx) -> anyhow::Result<()> {
    let (target_msg, mime) = match &ctx.m.quoted {
        Some(q) => (q.message.clone(), setup::media_mimetype(&q.message)),
        None => (
            (*ctx.m.message).clone(),
            setup::media_mimetype(&ctx.m.message),
        ),
    };
    if !mime.starts_with("image/") && mime != "image/webp" {
        return ctx
            .reply(format!(
                "🔍 *OCR*\n\n> Reply gambar dengan {}ocr untuk membaca teks di dalamnya.",
                ctx.used_prefix
            ))
            .await;
    }
    let media = match setup::download_media(ctx.client(), &target_msg).await {
        Ok(m) if m.len() <= 10 * 1024 * 1024 => m,
        Ok(_) => return ctx.reply("❌ Gambar terlalu besar (maks 10 MB).").await,
        Err(_) => return ctx.reply("❌ Gagal mengunduh gambar.").await,
    };
    match run_ocr(&media).await {
        Ok(text) if !text.is_empty() => {
            ctx.reply(format!("🔍 *HASIL OCR*\n\n{text}")).await
        }
        Ok(_) => ctx.reply("❌ Tidak ada teks yang terbaca di gambar itu.").await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// Dataset lokal tertanam (tanpa API): quote, fakta, pantun, joke,
// truth, dare. Ditulis untuk bot ini; pantun memakai pola tradisional.
// ---------------------------------------------------------------------------

const QUOTES: &[&str] = &[
    "Jangan menunggu waktu yang tepat, karena waktu tidak akan pernah terasa tepat. Mulai saja dulu.",
    "Disiplin adalah jembatan antara tujuan dan pencapaian.",
    "Langkah kecil setiap hari lebih baik daripada rencana besar yang tidak pernah dijalankan.",
    "Kegagalan bukan lawan kesuksesan, melainkan bagian dari prosesnya.",
    "Fokus pada progres, bukan kesempurnaan.",
    "Konsistensi mengalahkan bakat ketika bakat tidak bekerja keras.",
    "Jangan takut berjalan lambat, takutlah jika hanya berdiri diam.",
    "Setiap ahli dulunya pemula yang tidak menyerah.",
    "Hidup itu seperti naik sepeda, untuk menjaga keseimbangan kamu harus terus bergerak. — Albert Einstein",
    "Satu-satunya cara melakukan pekerjaan hebat adalah mencintai apa yang kamu lakukan. — Steve Jobs",
    "Masa depan milik mereka yang percaya pada keindahan mimpi mereka. — Eleanor Roosevelt",
    "Berani bermimpi besar, tapi jangan lupa bangun dan bekerja.",
    "Tidak ada jalan pintas menuju tempat yang layak dituju.",
    "Waktu yang kamu buang hari ini adalah penyesalanmu besok.",
    "Orang kuat bukan yang tidak pernah jatuh, tapi yang selalu bangkit.",
    "Belajar dari kemarin, hidup untuk hari ini, berharap untuk besok.",
    "Kesuksesan adalah hasil dari persiapan, kerja keras, dan belajar dari kegagalan.",
    "Jangan bandingkan bab pertama hidupmu dengan bab kedua puluh hidup orang lain.",
    "Yang membedakan pemenang dan pecundang adalah cara mereka bangkit dari kegagalan.",
    "Mimpi tidak akan bekerja kecuali kamu yang bekerja.",
    "Sabar itu pahit, tapi buahnya manis.",
    "Sedikit demi sedikit, lama-lama menjadi bukit.",
    "Berakit-rakit ke hulu, berenang-renang ke tepian. Bersakit-sakit dahulu, bersenang-senang kemudian.",
    "Ilmu tanpa amal seperti pohon tanpa buah.",
    "Hari ini berjuang, besok bercerita.",
    "Jangan menyerah, permulaan memang selalu yang terberat.",
    "Kamu lebih kuat dari alasanmu.",
    "Istirahat boleh, berhenti jangan.",
    "Hasil tidak akan mengkhianati usaha yang jujur.",
    "Bersyukur membuat yang sedikit terasa cukup.",
    "Jadilah versi terbaik dirimu, bukan tiruan orang lain.",
    "Keberuntungan adalah pertemuan antara persiapan dan kesempatan.",
    "Tidak apa-apa gagal, yang tidak boleh adalah tidak mencoba.",
    "Tertawalah sebelum tertawa itu dilarang. — Warkop DKI",
    "Hidup terlalu singkat untuk diisi dengan penyesalan.",
    "Mulailah dari yang kecil, kerjakan yang bisa, capai yang mustahil.",
];

const FAKTA: &[&str] = &[
    "Gurita punya tiga jantung dan darah berwarna biru.",
    "Madu tidak pernah basi; madu berusia 3.000 tahun dari makam Mesir kuno masih bisa dimakan.",
    "Pisang secara botani adalah buah beri, sedangkan stroberi bukan.",
    "Siput bisa tidur hingga tiga tahun.",
    "Jantung udang terletak di kepalanya.",
    "Ada lebih banyak kemungkinan susunan kocokan kartu remi daripada jumlah atom di Bumi.",
    "Koala punya sidik jari yang sangat mirip manusia.",
    "Air panas bisa membeku lebih cepat daripada air dingin, disebut efek Mpemba.",
    "Bulan menjauhi Bumi sekitar 3,8 cm setiap tahun.",
    "Manusia berbagi sekitar 60% DNA dengan pisang.",
    "Kuda nil menghasilkan keringat berwarna merah muda yang berfungsi sebagai tabir surya.",
    "Satu hari di Venus lebih lama daripada satu tahun di Venus.",
    "Lidah jerapah bisa mencapai panjang 45 cm dan berwarna kebiruan.",
    "Bintang neutron sangat padat: satu sendok tehnya seberat sekitar satu miliar ton.",
    "Ayam adalah kerabat hidup terdekat T. rex.",
    "Telinga dan hidung manusia terus tumbuh seumur hidup.",
    "Ada lebih banyak pohon di Bumi daripada bintang di galaksi Bima Sakti.",
    "Berang-berang laut berpegangan tangan saat tidur agar tidak terpisah arus.",
    "Kucing tidak bisa merasakan rasa manis.",
    "Suara paus biru adalah suara hewan terkeras di Bumi.",
    "Indonesia punya lebih dari 17.000 pulau, menjadikannya negara kepulauan terbesar di dunia.",
    "Candi Borobudur adalah candi Buddha terbesar di dunia.",
    "Komodo hanya hidup liar di Indonesia dan bisa berlari hingga 20 km/jam.",
    "Bunga Rafflesia arnoldii dari Sumatra adalah bunga tunggal terbesar di dunia.",
    "Danau Toba adalah danau vulkanik terbesar di dunia.",
    "Bahasa Indonesia adalah bahasa resmi dengan penutur terbanyak di Asia Tenggara.",
    "Kopi luwak adalah salah satu kopi termahal di dunia dan berasal dari Indonesia.",
    "Otak manusia menghasilkan listrik cukup untuk menyalakan lampu kecil.",
    "Tulang manusia lebih kuat dari beton dalam menahan tekanan.",
    "Semut tidak pernah tidur dan tidak punya paru-paru.",
    "Ikan mas koki bisa membedakan warna dan mengingat wajah manusia.",
    "Gunung Everest tumbuh sekitar 4 mm setiap tahun.",
    "Petir lima kali lebih panas dari permukaan Matahari.",
    "Sidik jari setiap manusia unik, bahkan pada kembar identik.",
    "Kelelawar adalah satu-satunya mamalia yang benar-benar bisa terbang.",
    "Wombat menghasilkan kotoran berbentuk kubus.",
];

const PANTUN: &[&str] = &[
    "Pergi ke pasar membeli pepaya,\nPepaya dimakan bersama kawan.\nKalau kamu ingin bahagia,\nJangan lupa bersyukur kawan.",
    "Jalan-jalan ke kota Blitar,\nJangan lupa membeli duku.\nKalau belajar janganlah gentar,\nIlmu berguna sepanjang waktu.",
    "Anak ayam turun sepuluh,\nMati satu tinggal sembilan.\nTuntutlah ilmu bersungguh-sungguh,\nSupaya kelak tidak menyesal kemudian.",
    "Bunga mawar bunga melati,\nHarum baunya semerbak wangi.\nRajin belajar setiap hari,\nPrestasi datang menghampiri.",
    "Pergi ke sawah menanam padi,\nPadi ditanam di tepi kali.\nKalau ingin jadi orang berbudi,\nHormati orang tua setiap hari.",
    "Burung merpati terbang ke awan,\nHinggap sebentar di pohon randu.\nHati siapa tidak tertawan,\nMelihat senyummu yang selalu merindu.",
    "Ke pasar pagi membeli jamu,\nJamu diminum badan pun sehat.\nSelamat pagi untuk kamu,\nSemoga harimu penuh berkat.",
    "Ikan gabus di dalam kolam,\nIkan lele di dalam rawa.\nKalau kamu sedang tenggelam dalam diam,\nCerita saja, aku siap mendengar semua.",
    "Naik perahu ke Pulau Seribu,\nOmbak datang bergulung-gulung.\nJangan sedih janganlah pilu,\nAda aku tempatmu bergantung.",
    "Makan sate di pinggir jalan,\nMinumnya es teh manis sekali.\nKalau ada kesalahan,\nMohon dimaafkan sepenuh hati.",
    "Pohon kelapa di tepi pantai,\nBuahnya jatuh ke atas pasir.\nHidup ini memang tak selalu santai,\nTapi tetap semangat janganlah kikir.",
    "Beli buku di toko Gramedia,\nBukunya tebal isinya padat.\nBelajar itu memang mulia,\nBekal hidup dunia akhirat.",
    "Ayam berkokok di pagi hari,\nMatahari terbit dari timur.\nBangun pagi rezeki menanti,\nJangan malas janganlah tidur.",
    "Kupu-kupu terbang melayang,\nHinggap di bunga yang sedang mekar.\nHatiku senang bukan kepalang,\nMelihat kamu tersenyum lebar.",
    "Pergi ke kebun memetik mangga,\nMangga dimakan rasanya manis.\nKalau kamu merasa bangga,\nJangan lupa tetaplah manis.",
    "Sungai mengalir ke laut lepas,\nAirnya jernih ikannya banyak.\nHati yang ikhlas rezeki pun deras,\nHidup tenang tidak bergejolak.",
    "Main layangan di tanah lapang,\nBenangnya putus terbang melayang.\nKalau hatimu sedang bimbang,\nIstirahat dulu jangan dipaksakan sayang.",
    "Beli roti di warung Bu Tini,\nRotinya empuk cokelat isinya.\nKamu itu manis sekali,\nBikin aku senyum tiap harinya.",
    "Hujan turun membasahi bumi,\nTanah basah pohon pun segar.\nJangan bersedih wahai kekasih hati,\nBadai pasti berlalu, sabar.",
    "Ke gunung Bromo melihat sunrise,\nUdaranya dingin menusuk tulang.\nKerja keras jangan kompromis,\nHasilnya nanti pasti gemilang.",
    "Anak kambing makan rumput,\nRumput hijau di padang luas.\nKalau ilmu ingin kau jemput,\nBelajar tekun janganlah malas.",
    "Bunga sakura mekar di Jepang,\nWarnanya pink indah sekali.\nJarak kita memanglah panjang,\nTapi doaku menyertai setiap hari.",
    "Pergi memancing di danau Toba,\nDapat ikan besar sekali.\nKalau kamu lagi berduka,\nIngat aku selalu di sini.",
    "Makan bakso pakai sambal,\nSambalnya pedas bikin keringatan.\nKalau janji jangan asal,\nTepati selalu biar dipercaya kawan.",
    "Burung elang terbang tinggi,\nMencari mangsa di tengah sawah.\nCita-cita setinggi langit biru ini,\nKejar terus jangan menyerah.",
    "Beli sepeda di pasar loak,\nSepedanya tua rodanya dua.\nHidup sederhana tidaklah rusak,\nYang penting hati bahagia selalu.",
    "Daun sirih daun kemangi,\nDimasak enak jadi lalapan.\nSelamat malam mimpi yang wangi,\nBesok bangun penuh harapan.",
    "Ikan hiu makan tomat,\nTomatnya merah segar sekali.\nI love you so much banget,\nJangan pernah pergi dari hati ini.",
    "Jalan ke Bandung lewat Cipularang,\nMampir sebentar beli oleh-oleh.\nKalau rindu jangan ditahan sayang,\nChat saja aku, tidak usah sungkan boleh.",
    "Pohon bambu tumbuh berumpun,\nDi tepi sungai airnya jernih.\nIlmu yang sedikit tapi tekun,\nLebih baik dari banyak tapi letih.",
    "Kucing oren tidur di sofa,\nBangun-bangun minta makan.\nKamu itu luar biasa,\nJangan dengarkan omongan orang, jalan terus kawan.",
    "Pergi ke pantai melihat ombak,\nOmbaknya besar menghantam karang.\nHati yang kuat tidak mudah retak,\nTetap berdiri walau diterjang.",
];

const JOKES: &[&str] = &[
    "Kenapa ayam menyeberang jalan? Karena mau ke seberang. Udah, itu aja. 🐔",
    "Apa bedanya kucing sama kucring? Kalau kucing kakinya empat, kalau kucring kakinya emprat.",
    "Kenapa pohon kelapa di depan rumah harus ditebang? Karena kalau dicabut berat.",
    "Hewan apa yang paling taat? Kutu rambut, karena selalu di kepala.",
    "Kenapa komputer masuk angin? Karena kebanyakan buka Windows.",
    "Apa bahasa Jepangnya tukang ojek? Takasi Nengokomas.",
    "Kenapa ikan tidak bisa main bola? Karena takut kena jaring.",
    "Benda apa yang kalau diputar malah diam? Kunci yang patah di dalam lubang.",
    "Kenapa superman bajunya ketat? Karena ukurannya S.",
    "Apa bedanya sarung sama kotak? Kalau sarung bisa kotak-kotak, kalau kotak tidak bisa sarung-sarung.",
    "Kenapa dokter bedah pakai masker? Biar pasiennya nggak kenal kalau operasinya gagal.",
    "Hewan apa yang selalu salah? Kancil, karena selalu mencuri timun.",
    "Kenapa air laut asin? Karena ikannya keringetan.",
    "Apa yang lebih berat dari gajah? Gajah yang lagi gendong gajah.",
    "Kenapa burung terbang ke selatan? Karena kalau jalan kaki kejauhan.",
    "Kota apa yang paling romantis? Purwokerto, karena ada kata 'purwo'... eh bukan. Paris van Java lah.",
    "Kenapa tukang bakso nggak boleh naik haji? Karena kalau naik haji jadi haji bakso, nanti dipanggilnya... ya tetap tukang bakso.",
    "Apa bedanya orang pintar sama orang bodoh? Orang pintar minum tolak angin, orang bodoh minum tolak peluru.",
    "Kenapa kucing kalau dikejar anjing selalu naik pohon? Karena kalau naik daun nanti sombong.",
    "Buah apa yang durhaka? Melon kundang.",
    "Kenapa matematika menyedihkan? Karena selalu punya masalah.",
    "Apa kata satu dinding ke dinding lain? Sampai jumpa di sudut.",
    "Kenapa sepeda tidak bisa berdiri sendiri? Karena dia two-tired... eh, karena standarnya lagi dipakai.",
    "Hewan apa yang paling kecil? Kuman, karena kalau gajah kelihatan.",
    "Kenapa nasi goreng spesial lebih mahal? Karena nasinya digoreng pakai perasaan.",
    "Apa bedanya uang seratus ribu sama pacar? Uang seratus ribu nggak bakal ninggalin kamu demi yang lebih kaya.",
    "Kenapa kalender selalu sedih? Karena hari-harinya terhitung.",
    "Ikan apa yang bisa terbang? Ikan yang lagi dilempar.",
    "Kenapa orang kalau bangun tidur rambutnya berantakan? Karena semalaman mimpi jadi rocker.",
    "Apa yang dikatakan laut kepada pantai? Nggak ada, dia cuma melambai.",
    "Kenapa buku matematika selalu murung? Karena isinya masalah semua.",
    "Kentang apa yang bisa bikin ketawa? Kentang-kentang... kentangtawaan.",
];

const TRUTH: &[&str] = &[
    "Siapa orang terakhir yang kamu stalk di media sosial?",
    "Apa kebohongan terbesar yang pernah kamu ucapkan ke orang tua?",
    "Kapan terakhir kali kamu menangis, dan kenapa?",
    "Siapa crush pertamamu, dan apakah dia tahu?",
    "Apa hal paling memalukan yang pernah terjadi padamu di sekolah/kampus?",
    "Pernah nggak kamu pura-pura sakit buat bolos? Ceritakan.",
    "Apa rahasia yang belum pernah kamu ceritakan ke siapa pun di grup ini?",
    "Siapa orang di kontakmu yang paling sering kamu chat tengah malam?",
    "Apa ketakutan terbesarmu yang orang lain tidak tahu?",
    "Pernahkah kamu menyukai pacar temanmu sendiri?",
    "Apa barang termahal yang pernah kamu beli dan langsung menyesal?",
    "Kapan terakhir kamu berbohong, dan kepada siapa?",
    "Siapa yang paling kamu rindukan saat ini?",
    "Apa kebiasaan anehmu yang tidak diketahui orang lain?",
    "Pernahkah kamu membaca chat orang lain tanpa izin?",
    "Apa mimpi teraneh yang pernah kamu alami?",
    "Siapa orang pertama yang akan kamu hubungi kalau dapat uang 1 miliar?",
    "Apa hal yang paling kamu sesali sampai hari ini?",
    "Pernahkah kamu naksir guru/dosenmu?",
    "Apa lagu yang diam-diam kamu hafal tapi malu mengakuinya?",
    "Kapan terakhir kamu kentut di tempat umum dan pura-pura tidak tahu?",
    "Siapa mantan yang paling susah dilupakan? Kenapa?",
    "Apa isi pencarian terakhir di browser-mu? Jujur!",
    "Pernahkah kamu pura-pura sibuk untuk menghindari seseorang?",
    "Apa keahlian yang kamu pura-pura bisa padahal tidak?",
    "Siapa orang yang paling sering muncul di mimpimu?",
    "Apa hal paling kekanak-kanakan yang masih kamu lakukan?",
    "Pernahkah kamu menghapus chat karena takut ketahuan?",
    "Kalau bisa bertukar hidup dengan seseorang selama sehari, siapa?",
    "Apa pujian yang paling membuatmu senang sampai sekarang?",
    "Pernah nggak kamu makan makanan yang jatuh ke lantai?",
];

const DARE: &[&str] = &[
    "Kirim voice note menyanyikan lagu anak-anak pilihan grup.",
    "Ganti foto profilmu jadi foto kucing selama 1 jam.",
    "Chat orang terakhir di kontakmu: 'Aku tahu rahasiamu' lalu screenshot reaksinya.",
    "Lakukan 20 push-up sekarang, kirim buktinya.",
    "Kirim selfie dengan ekspresi paling jelek yang bisa kamu buat.",
    "Telepon temanmu dan nyanyikan 'Selamat Ulang Tahun' walau bukan ulang tahunnya.",
    "Tulis status 'Aku kangen mantan' selama 30 menit.",
    "Makan satu sendok sambal tanpa minum, rekam reaksimu.",
    "Kirim voice note membaca pantun dengan gaya penyiar berita.",
    "Ganti namamu di grup jadi 'Raja/Ratu Drama' selama sehari.",
    "Kirim foto isi kulkas atau dapurmu sekarang.",
    "Lakukan tarian 15 detik dan kirim videonya ke grup.",
    "Chat crush-mu 'hai' tanpa konteks, screenshot balasannya.",
    "Berbicara dengan logat daerah lain di voice note selama 30 detik.",
    "Kirim foto masa kecilmu yang paling memalukan.",
    "Tahan tawa sambil menonton video lucu pilihan grup, rekam wajahmu.",
    "Kirim stiker paling aneh yang kamu punya ke grup keluarga.",
    "Lakukan plank 1 menit, kirim timer-nya.",
    "Tulis puisi 4 baris tentang orang di sebelahmu, kirim ke grup.",
    "Ganti wallpaper HP jadi foto temanmu selama sehari, screenshot buktinya.",
    "Kirim voice note tertawa selama 20 detik tanpa berhenti.",
    "Makan nasi pakai sendok teh sampai habis, foto buktinya.",
    "Chat guru/dosen/atasanmu 'terima kasih ya' tanpa alasan.",
    "Lakukan impersonasi selebriti pilihan grup di voice note.",
    "Kirim foto tanganmu menggambar wajah di telapak tangan.",
    "Berdiri satu kaki sambil menyanyikan lagu kebangsaan, rekam.",
    "Kirim screenshot galeri foto terakhirmu (yang aman).",
    "Tulis dengan huruf kapital semua chatmu selama 10 menit ke depan.",
    "Kirim voice note mengaku cinta pada makanan favoritmu.",
    "Lakukan 30 jumping jack sekarang juga.",
    "Kirim foto sepatu yang sedang kamu pakai, dari atas.",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dataset_cukup_banyak() {
        assert!(QUOTES.len() >= 30, "quotes {}", QUOTES.len());
        assert!(FAKTA.len() >= 30, "fakta {}", FAKTA.len());
        assert!(PANTUN.len() >= 30, "pantun {}", PANTUN.len());
        assert!(JOKES.len() >= 30, "jokes {}", JOKES.len());
        assert!(TRUTH.len() >= 30, "truth {}", TRUTH.len());
        assert!(DARE.len() >= 30, "dare {}", DARE.len());
        for p in PANTUN {
            assert_eq!(p.lines().count(), 4, "pantun harus 4 baris: {p}");
        }
    }

    #[test]
    fn qr_png_valid() {
        let png = qr_png("https://example.com").unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 500);
        // Teks berbeda -> QR berbeda.
        assert_ne!(png, qr_png("halo dunia").unwrap());
    }

    #[test]
    fn tts_parse_dan_chunk() {
        assert_eq!(parse_tts("halo semuanya"), ("id".into(), "halo semuanya".into()));
        assert_eq!(
            parse_tts("en hello everyone"),
            ("en".into(), "hello everyone".into())
        );
        // Kata pertama bukan kode bahasa -> tetap teks Indonesia.
        assert_eq!(parse_tts("aku pergi"), ("id".into(), "aku pergi".into()));
        let long = "kata ".repeat(100);
        let chunks = tts_chunks(long.trim());
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.chars().count() <= 180));
    }

    #[test]
    fn kbbi_parse_fixture() {
        let html = r#"<div id="d1"><b>cin&#183;ta</b> <em>a</em> <b>1</b> suka sekali; sayang benar: <em>orang tuaku cukup &#150; kepada kami;</em><br/><b>-- bebas</b> hubungan pria wanita</div><div id="d2">lain</div>"#;
        let def = parse_kbbi(html).unwrap();
        assert!(def.contains("cin·ta"));
        assert!(def.contains("suka sekali"));
        assert!(!def.contains("lain"));
        assert!(parse_kbbi("<div id=\"d1\">kata tidak ditemukan</div>").is_none());
        assert!(parse_kbbi("<html>tanpa d1</html>").is_none());
    }

    #[test]
    fn ship_deterministik() {
        assert_eq!(ship_score("Budi", "Sari"), ship_score("Sari", "Budi"));
        assert_eq!(ship_score("budi", "sari"), ship_score("Budi", "Sari"));
        assert!(ship_score("Budi", "Sari") <= 100);
        assert_ne!(ship_score("Budi", "Sari"), ship_score("Budi", "Rina"));
    }

    #[test]
    fn tanggal_parse() {
        assert_eq!(parse_tanggal("17-08-1945"), Some((17, 8, 1945)));
        assert_eq!(parse_tanggal("17/8/1945"), Some((17, 8, 1945)));
        assert_eq!(parse_tanggal("1945-08-17"), Some((17, 8, 1945)));
        assert_eq!(parse_tanggal("31-02-2000"), None);
        assert_eq!(parse_tanggal("29-02-2024"), Some((29, 2, 2024)));
        assert_eq!(parse_tanggal("29-02-2023"), None);
        assert_eq!(parse_tanggal("halo"), None);
    }

    #[test]
    fn weton_jangkar() {
        // Proklamasi 17-08-1945 = Jumat Legi, neptu 6+5=11.
        assert_eq!(weton_of(17, 8, 1945), ("Jumat", "Legi", 11));
        // 01-01-2000 = Sabtu; pasaran 5 hari setelah Jumat Legi cycle:
        // selisih hari dari jangkar mod 5 menentukan pasaran.
        let (hari, pasaran, neptu) = weton_of(1, 1, 2000);
        assert_eq!(hari, "Sabtu");
        assert_eq!(pasaran, "Legi");
        assert_eq!(neptu, 14);
        // Siklus pasaran berulang tiap 5 hari, hari tiap 7.
        assert_eq!(weton_of(22, 8, 1945).1, "Legi");
        assert_eq!(weton_of(24, 8, 1945).0, "Jumat");
    }

    #[test]
    fn shio_jangkar() {
        assert_eq!(shio_of(2024), ("Naga", "🐉", "Kayu"));
        assert_eq!(shio_of(2025).0, "Ular");
        assert_eq!(shio_of(2026).0, "Kuda");
        assert_eq!(shio_of(2008).0, "Tikus");
        assert_eq!(shio_of(1996), ("Tikus", "🐀", "Api"));
        assert_eq!(shio_of(2024).2, shio_of(1984).2); // siklus unsur 40 thn? kayu 1984 & 2024
    }

    #[test]
    fn umur_hitung() {
        assert_eq!(umur_of((17, 8, 2005), (20, 12, 2026)), Some((21, 4, 3)));
        assert_eq!(umur_of((25, 12, 2000), (20, 12, 2026)), Some((25, 11, 25)));
        assert_eq!(umur_of((1, 1, 2030), (20, 12, 2026)), None);
        assert_eq!(umur_of((29, 2, 2024), (28, 2, 2025)), Some((0, 11, 30)));
    }

    #[test]
    fn wallhaven_parse() {
        let html = r#"<a href="https://wallhaven.cc/w/42djdm"><img src="https://th.wallhaven.cc/small/42/42djdm.jpg"></a>
        <a href="https://wallhaven.cc/w/nzmrdo">x</a><a href="https://wallhaven.cc/w/42djdm">dup</a>"#;
        assert_eq!(parse_wallhaven_ids(html), vec!["42djdm", "nzmrdo"]);
        assert_eq!(
            wallhaven_full_urls("42djdm")[0],
            "https://w.wallhaven.cc/full/42/wallhaven-42djdm.jpg"
        );
    }
}
