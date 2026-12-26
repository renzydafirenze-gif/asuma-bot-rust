//! Info pack: port plugin aman (tanpa API key) dari wa-bot-rust-src
//! (`religi.rs`, `islamic.rs`, `tools.rs`, `info.rs`, `search.rs`,
//! `anime.rs`, `random.rs`, `tools_net.rs`, `math.rs`, `http.rs`,
//! `doa_data.rs`, `styleteks_data.rs`) ke interface asuma-bot-rust.
//!
//! Yang sengaja TIDAK diport: semua yang butuh apikey/hardcoded key
//! (neoxr/cuki/anabot/izuka/nexray-keyed: meme, quotesimage, lahelu,
//! chords, carigrup, jadwalbola, izen), ipwho (lookup IP orang),
//! cekxl, shortlink, getpaste, videotranscribe, phisingataubukan,
//! setpp/setbio/setname/delpp (mutasi profil), toimg/cuaca/sholat/
//! wiki/translate/reminder (sudah ada di asuma), spotify/soundcloud/
//! mangatoon/mcpedl (keyed/scraping), gag/gag2/livescore (scraping
//! rapuh), topanime (izuka), barandom/anime-random (nexray, dan
//! varian "loli"), murrotal (scraping HTML + audio), changelog/
//! benefitpartner (teks bot lain). Tidak ada secret yang disalin.
//!
//! Semua fitur jaringan di file ini men-scrape halaman HTML publik
//! (equran.id, mui.or.id, kursdollar.org, BMKG/Kompas, jsDelivr,
//! AZLyrics/Lyrics.com, Pinterest, wiki Blue Archive) atau memakai
//! data lokal tertanam (asmaul husna, doa, niat sholat, hari libur
//! 2026). Tidak ada endpoint JSON pihak ketiga yang dipanggil;
//! berita tetap RSS resmi media.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

use crate::lib::handle::Ctx;

pub const COMMANDS: &[&str] = &[
    // religi / islamic
    "asmaulhusna", "asmaul", "husna", "99names",
    "doa", "berdoa",
    "niatsholat", "niatshalat",
    "gislam",
    "quran", "surah", "alquran", "bacaquran", "ayat",
    // tools offline
    "base64", "b64", "encode", "decode",
    "kalkulator", "calc", "hitung", "math",
    "kalkulatormbg", "kkmbg",
    "readmore", "selengkapnya", "spoiler",
    "styleteks", "fancytext", "font", "gaya", "tulisan", "fontstyle",
    "passgen", "genpass", "password", "buatpassword",
    "hitungwrmlbb", "wrml", "wrmlbb", "winrate",
    // info / search (HTTP tanpa key)
    "kurs", "currency", "konversiuang", "tukaruang",
    "gempa", "bmkg", "infogempa", "earthquake",
    "harilibur", "libur", "harinasional",
    "berita", "antara", "cnn", "cnbc", "sindonews",
    "npm", "npmsearch", "npmjs", "npmfind",
    "lirik", "lyric", "lyrics", "liriklagu",
    "pin2", "pinterest2", "pin", "pinterest",
    "bluearchive-char", "bachar",
];

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    // Perintah jaringan: beri tanda proses dulu.
    if matches!(
        cmd,
        "gislam" | "quran" | "surah" | "alquran" | "bacaquran"
            | "ayat" | "kurs" | "currency" | "konversiuang" | "tukaruang" | "gempa" | "bmkg"
            | "infogempa" | "earthquake" | "berita"
            | "antara" | "cnn" | "cnbc" | "sindonews" | "npm" | "npmsearch" | "npmjs"
            | "npmfind" | "lirik" | "lyric" | "lyrics" | "liriklagu" | "pin2" | "pinterest2"
            | "pin" | "pinterest" | "bluearchive-char" | "bachar"
    ) {
        let _ = ctx.m.react("⏳").await;
    }
    let result = match cmd {
        "asmaulhusna" | "asmaul" | "husna" | "99names" => asmaulhusna(ctx).await,
        "doa" | "berdoa" => doa(ctx).await,
        "niatsholat" | "niatshalat" => niat_sholat(ctx).await,
        "gislam" => gislam(ctx).await,
        "quran" | "surah" | "alquran" | "bacaquran" | "ayat" => quran(ctx).await,
        "base64" | "b64" | "encode" | "decode" => base64_cmd(ctx).await,
        "kalkulator" | "calc" | "hitung" | "math" => kalkulator(ctx).await,
        "kalkulatormbg" | "kkmbg" => kalkulatormbg(ctx).await,
        "readmore" | "selengkapnya" | "spoiler" => readmore(ctx).await,
        "styleteks" | "fancytext" | "font" | "gaya" | "tulisan" | "fontstyle" => {
            styleteks(ctx).await
        }
        "passgen" | "genpass" | "password" | "buatpassword" => passgen(ctx).await,
        "hitungwrmlbb" | "wrml" | "wrmlbb" | "winrate" => hitungwrmlbb(ctx).await,
        "kurs" | "currency" | "konversiuang" | "tukaruang" => kurs(ctx).await,
        "gempa" | "bmkg" | "infogempa" | "earthquake" => gempa(ctx).await,
        "harilibur" | "libur" | "harinasional" => harilibur(ctx).await,
        "berita" | "antara" | "cnn" | "cnbc" | "sindonews" => berita(ctx).await,
        "npm" | "npmsearch" | "npmjs" | "npmfind" => npm(ctx).await,
        "lirik" | "lyric" | "lyrics" | "liriklagu" => lirik(ctx).await,
        "pin2" | "pinterest2" | "pin" | "pinterest" => pin(ctx).await,
        "bluearchive-char" | "bachar" => bluearchive_char(ctx).await,
        _ => return Ok(false),
    };
    if let Err(e) = result {
        eprintln!("info_pack {cmd} error: {e}");
        let _ = ctx
            .reply(format!(
                "❌ Gagal menjalankan perintah *{cmd}*.\n> {}\n> Coba lagi nanti ya.",
                truncate_chars(&e.to_string(), 200)
            ))
            .await;
    }
    Ok(true)
}

// ---------------------------------------------------------------- helpers

fn pfx(ctx: &Ctx) -> &str {
    if ctx.used_prefix.is_empty() {
        "."
    } else {
        &ctx.used_prefix
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(max).collect::<String>())
    }
}

/// `1234567` -> `1.234.567` (gaya Indonesia).
fn thousands(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

/// Format angka gaya Indonesia: ribuan titik, desimal koma.
fn format_id(value: f64, max_frac: usize) -> String {
    let mut txt = format!("{value:.max_frac$}");
    if txt.contains('.') {
        while txt.ends_with('0') {
            txt.pop();
        }
        if txt.ends_with('.') {
            txt.pop();
        }
    }
    let (int_part, frac) = match txt.split_once('.') {
        Some((i, f)) => (i.to_owned(), format!(",{f}")),
        None => (txt, String::new()),
    };
    let neg = int_part.starts_with('-');
    let digits = int_part.trim_start_matches('-');
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    format!("{}{grouped}{frac}", if neg { "-" } else { "" })
}

/// Xorshift64* kecil pengganti crate rand (tidak untuk kriptografi;
/// seed passgen diambil dari /dev/urandom bila tersedia).
struct Rng(u64);

impl Rng {
    fn seeded() -> Self {
        let mut seed = 0u64;
        // Baca tepat 8 byte: /dev/urandom tidak punya EOF, fs::read
        // akan mengalokasi tanpa batas (OOM).
        {
            use std::io::Read;
            let mut buf = [0u8; 8];
            if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
                if f.read_exact(&mut buf).is_ok() {
                    seed = u64::from_le_bytes(buf);
                }
            }
        }
        if seed == 0 {
            seed = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E37_79B9_7F4A_7C15)
                ^ (std::process::id() as u64) << 32;
        }
        Rng(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        ((self.next_u64() as u128 * n as u128) >> 64) as usize
    }
}

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const MOBILE_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) \
    AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";

fn http_client_ua(ua: &str) -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(ua)
        .build()?)
}

fn http_client() -> anyhow::Result<reqwest::Client> {
    http_client_ua(BROWSER_UA)
}

/// Ambil halaman HTML (scrape). Error dibuat ramah & berbahasa
/// Indonesia supaya langsung layak ditampilkan ke pengguna.
async fn get_html(url: &str) -> anyhow::Result<String> {
    get_html_ua(url, BROWSER_UA).await
}

async fn get_html_ua(url: &str, ua: &str) -> anyhow::Result<String> {
    let resp = http_client_ua(ua)?
        .get(url)
        .header("Accept-Language", "id-ID,id;q=0.9,en;q=0.8")
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("gagal menghubungi situs sumber ({e})"))?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("situs sumber menjawab {status} (mungkin memblokir bot)");
    }
    resp.text()
        .await
        .map_err(|e| anyhow::anyhow!("gagal membaca halaman sumber ({e})"))
}

async fn get_text(url: &str) -> anyhow::Result<String> {
    get_html(url).await
}

/// Encode komponen URL (query/path segment) tanpa crate tambahan.
fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

/// Isi di antara `start` dan `end` pertama sesudahnya.
fn between<'a>(hay: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s = hay.find(start)? + start.len();
    let e = hay[s..].find(end)? + s;
    Some(&hay[s..e])
}

/// Semua kemunculan isi di antara `start`..`end` (tidak tumpang tindih).
fn between_all<'a>(hay: &'a str, start: &str, end: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = hay;
    while let Some(s) = rest.find(start) {
        let after = &rest[s + start.len()..];
        match after.find(end) {
            Some(e) => {
                out.push(&after[..e]);
                rest = &after[e + end.len()..];
            }
            None => break,
        }
    }
    out
}

/// Nilai atribut `attr="..."` pertama pada potongan tag.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!("{name}=\"");
    between(tag, &pat, "\"")
        .or_else(|| between(tag, &format!("{name}='"), "'"))
}

/// Isi `<meta property="og:x" content="...">` / `name=`.
fn meta_content(html: &str, key: &str) -> String {
    for chunk in html.split("<meta").skip(1) {
        let tag = chunk.split('>').next().unwrap_or("");
        if attr(tag, "property") == Some(key) || attr(tag, "name") == Some(key) {
            if let Some(c) = attr(tag, "content") {
                return decode_entities(c).trim().to_owned();
            }
        }
    }
    String::new()
}

/// Teks bersih dari potongan HTML: <br> jadi newline, tag lain
/// dibuang, entitas didecode, spasi berlebih dirapikan per baris.
fn html_to_text(html: &str) -> String {
    let mut s = html.to_owned();
    for br in ["<br>", "<br/>", "<br />", "</p>", "</div>", "</li>", "</tr>"] {
        s = s.replace(br, "\n");
    }
    // Buang script/style beserta isinya.
    for tag in ["script", "style"] {
        loop {
            let lower = s.to_lowercase();
            let Some(start) = lower.find(&format!("<{tag}")) else { break };
            let Some(end_rel) = lower[start..].find(&format!("</{tag}>")) else { break };
            let end = start + end_rel + tag.len() + 3;
            s.replace_range(start..end, " ");
        }
    }
    let stripped = strip_tags_keep_lines(&s);
    let decoded = decode_entities(&stripped);
    let mut lines: Vec<String> = Vec::new();
    for line in decoded.lines() {
        let clean = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if clean.is_empty() {
            if lines.last().is_some_and(|l: &String| !l.is_empty()) {
                lines.push(String::new());
            }
        } else {
            lines.push(clean);
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

fn strip_tags_keep_lines(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        match rest[start..].find('>') {
            Some(end) => rest = &rest[start + end + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Semua anchor `<a href="...">teks</a>` sebagai (href, teks bersih).
fn extract_anchors(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<a ") {
        let after = &rest[start..];
        let Some(gt) = after.find('>') else { break };
        let tag = &after[..gt];
        let body_start = gt + 1;
        let Some(close) = after[body_start..].find("</a>") else { break };
        let body = &after[body_start..body_start + close];
        if let Some(href) = attr(tag, "href") {
            let text = html_to_text(body).replace('\n', " ");
            out.push((decode_entities(href), text.trim().to_owned()));
        }
        rest = &after[body_start + close + 4..];
    }
    out
}

/// Baris tabel HTML sebagai daftar sel teks bersih.
fn extract_table_rows(html: &str) -> Vec<Vec<String>> {
    between_all(html, "<tr", "</tr>")
        .iter()
        .map(|row| {
            let mut cells = Vec::new();
            let mut rest = *row;
            loop {
                let td = rest.find("<td");
                let th = rest.find("<th");
                let start = match (td, th) {
                    (Some(a), Some(b)) => a.min(b),
                    (Some(a), None) => a,
                    (None, Some(b)) => b,
                    (None, None) => break,
                };
                let after = &rest[start..];
                let Some(gt) = after.find('>') else { break };
                let body = &after[gt + 1..];
                let end = ["</td>", "</th>"]
                    .iter()
                    .filter_map(|c| body.find(c))
                    .min()
                    .unwrap_or(body.len());
                cells.push(html_to_text(&body[..end]).replace('\n', " "));
                rest = &body[end..];
            }
            cells
        })
        .filter(|r| !r.is_empty())
        .collect()
}

/// Angka gaya Indonesia dari teks scrape: `18.448,00 (+31,00)` -> 18448.0
fn parse_id_number(text: &str) -> Option<f64> {
    let token: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    if token.is_empty() {
        return None;
    }
    token.replace('.', "").replace(',', ".").parse().ok()
}

/// Unduh gambar (hanya https, maks 8 MiB) lalu kirim; false bila gagal
/// supaya pemanggil bisa fallback ke teks.
async fn send_image_url(ctx: &Ctx, url: &str, caption: &str) -> bool {
    if !url.starts_with("https://") {
        return false;
    }
    let Ok(client) = http_client() else { return false };
    let Ok(mut resp) = client.get(url).send().await else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    if resp.content_length().is_some_and(|n| n > 8 * 1024 * 1024) {
        return false;
    }
    // Streaming cap: jangan buffer body tak terbatas dulu.
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
                    return false;
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return false,
        }
    }
    if bytes.is_empty() {
        return false;
    }
    crate::lib::setup::send_image(
        &ctx.m.client,
        &ctx.m.chat,
        bytes,
        Some(&truncate_chars(caption, 1000)),
    )
    .await
    .is_ok()
}

/// Decode entitas HTML/XML dasar (port `islamic::decode_entities`).
fn decode_entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let semi = tail.find(';').filter(|&e| e <= 10);
        match semi {
            Some(end) => {
                let ent = &tail[1..end];
                let decoded = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" | "#39" => Some('\''),
                    "nbsp" => Some(' '),
                    _ => ent
                        .strip_prefix("#x")
                        .or_else(|| ent.strip_prefix("#X"))
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse::<u32>().ok()))
                        .and_then(char::from_u32),
                };
                match decoded {
                    Some(c) => {
                        out.push(c);
                        rest = &tail[end + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = &tail[1..];
                    }
                }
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

/// Hapus tag HTML sederhana (untuk deskripsi RSS).
fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        match rest[start..].find('>') {
            Some(end) => rest = &rest[start + end + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    decode_entities(&out).trim().to_owned()
}

// ---------------------------------------------------------------- religi

/// 99 nama Allah (data lokal dari `religi.rs`).
const ASMAUL_HUSNA: &[(&str, &str, &str, &str)] = &[
    ("Ar-Rahman", "الرَّحْمَنُ", "Maha Pengasih", "The Most Compassionate"),
    ("Ar-Rahim", "الرَّحِيمُ", "Maha Penyayang", "The Most Merciful"),
    ("Al-Malik", "الْمَلِكُ", "Maha Raja", "The King"),
    ("Al-Quddus", "الْقُدُّوسُ", "Maha Suci", "The Most Holy"),
    ("As-Salam", "السَّلَامُ", "Maha Pemberi Kesejahteraan", "The Source of Peace"),
    ("Al-Mu'min", "الْمُؤْمِنُ", "Maha Pemberi Keamanan", "The Guarantor of Security"),
    ("Al-Muhaimin", "الْمُهَيْمِنُ", "Maha Pemelihara", "The Guardian"),
    ("Al-Aziz", "الْعَزِيزُ", "Maha Perkasa", "The Almighty"),
    ("Al-Jabbar", "الْجَبَّارُ", "Maha Memaksa", "The Compeller"),
    ("Al-Mutakabbir", "الْمُتَكَبِّرُ", "Maha Megah", "The Supreme"),
    ("Al-Khaliq", "الْخَالِقُ", "Maha Pencipta", "The Creator"),
    ("Al-Bari'", "الْبَارِئُ", "Maha Mengadakan", "The Originator"),
    ("Al-Musawwir", "الْمُصَوِّرُ", "Maha Membentuk Rupa", "The Fashioner"),
    ("Al-Ghaffar", "الْغَفَّارُ", "Maha Pengampun", "The Ever-Forgiving"),
    ("Al-Qahhar", "الْقَهَّارُ", "Maha Menaklukkan", "The Subduer"),
    ("Al-Wahhab", "الْوَهَّابُ", "Maha Pemberi Karunia", "The Bestower"),
    ("Ar-Razzaq", "الرَّزَّاقُ", "Maha Pemberi Rezeki", "The Provider"),
    ("Al-Fattah", "الْفَتَّاحُ", "Maha Pembuka", "The Opener"),
    ("Al-Alim", "الْعَلِيمُ", "Maha Mengetahui", "The All-Knowing"),
    ("Al-Qabid", "الْقَابِضُ", "Maha Menyempitkan", "The Withholder"),
    ("Al-Basit", "الْبَاسِطُ", "Maha Melapangkan", "The Extender"),
    ("Al-Khafid", "الْخَافِضُ", "Maha Merendahkan", "The Abaser"),
    ("Ar-Rafi'", "الرَّافِعُ", "Maha Meninggikan", "The Exalter"),
    ("Al-Mu'izz", "الْمُعِزُّ", "Maha Memuliakan", "The Bestower of Honor"),
    ("Al-Mudhill", "الْمُذِلُّ", "Maha Menghinakan", "The Dishonorer"),
    ("As-Sami'", "السَّمِيعُ", "Maha Mendengar", "The All-Hearing"),
    ("Al-Basir", "الْبَصِيرُ", "Maha Melihat", "The All-Seeing"),
    ("Al-Hakam", "الْحَكَمُ", "Maha Menetapkan", "The Judge"),
    ("Al-Adl", "الْعَدْلُ", "Maha Adil", "The Utterly Just"),
    ("Al-Latif", "اللَّطِيفُ", "Maha Lembut", "The Subtle"),
    ("Al-Khabir", "الْخَبِيرُ", "Maha Mengetahui Rahasia", "The Aware"),
    ("Al-Halim", "الْحَلِيمُ", "Maha Penyantun", "The Forbearing"),
    ("Al-Azim", "الْعَظِيمُ", "Maha Agung", "The Magnificent"),
    ("Al-Ghafur", "الْغَفُورُ", "Maha Pengampun", "The Great Forgiver"),
    ("Asy-Syakur", "الشَّكُورُ", "Maha Pembalas yang Baik", "The Most Appreciative"),
    ("Al-Ali", "الْعَلِيُّ", "Maha Tinggi", "The Most High"),
    ("Al-Kabir", "الْكَبِيرُ", "Maha Besar", "The Most Great"),
    ("Al-Hafiz", "الْحَفِيظُ", "Maha Memelihara", "The Preserver"),
    ("Al-Muqit", "الْمُقِيتُ", "Maha Memberi Kecukupan", "The Sustainer"),
    ("Al-Hasib", "الْحَسِيبُ", "Maha Membuat Perhitungan", "The Reckoner"),
    ("Al-Jalil", "الْجَلِيلُ", "Maha Luhur", "The Majestic"),
    ("Al-Karim", "الْكَرِيمُ", "Maha Pemurah", "The Generous"),
    ("Ar-Raqib", "الرَّقِيبُ", "Maha Mengawasi", "The Watchful"),
    ("Al-Mujib", "الْمُجِيبُ", "Maha Mengabulkan", "The Responsive"),
    ("Al-Wasi'", "الْوَاسِعُ", "Maha Luas", "The All-Encompassing"),
    ("Al-Hakim", "الْحَكِيمُ", "Maha Bijaksana", "The Wise"),
    ("Al-Wadud", "الْوَدُودُ", "Maha Mencintai", "The Most Loving"),
    ("Al-Majid", "الْمَاجِدُ", "Maha Mulia", "The Illustrious"),
    ("Al-Ba'ith", "الْبَاعِثُ", "Maha Membangkitkan", "The Resurrector"),
    ("Asy-Syahid", "الشَّهِيدُ", "Maha Menyaksikan", "The Witness"),
    ("Al-Haqq", "الْحَقُّ", "Maha Benar", "The Absolute Truth"),
    ("Al-Wakil", "الْوَكِيلُ", "Maha Memelihara Urusan", "The Disposer of Affairs"),
    ("Al-Qawiyy", "الْقَوِيُّ", "Maha Kuat", "The All-Strong"),
    ("Al-Matin", "الْمَتِينُ", "Maha Kokoh", "The Firm"),
    ("Al-Waliyy", "الْوَلِيُّ", "Maha Melindungi", "The Protecting Friend"),
    ("Al-Hamid", "الْحَمِيدُ", "Maha Terpuji", "The Praiseworthy"),
    ("Al-Muhsi", "الْمُحْصِي", "Maha Menghitung", "The Accounter"),
    ("Al-Mubdi'", "الْمُبْدِئُ", "Maha Memulai", "The Originator of Creation"),
    ("Al-Mu'id", "الْمُعِيدُ", "Maha Mengembalikan", "The Restorer"),
    ("Al-Muhyi", "الْمُحْيِي", "Maha Menghidupkan", "The Giver of Life"),
    ("Al-Mumit", "الْمُمِيتُ", "Maha Mematikan", "The Bringer of Death"),
    ("Al-Hayy", "الْحَيُّ", "Maha Hidup", "The Ever-Living"),
    ("Al-Qayyum", "الْقَيُّومُ", "Maha Berdiri Sendiri", "The Self-Subsisting"),
    ("Al-Wajid", "الْوَاجِدُ", "Maha Menemukan", "The Perceiver"),
    ("Al-Maajid", "الْمَاجِدُ", "Maha Mulia", "The Illustrious"),
    ("Al-Wahid", "الْوَاحِدُ", "Maha Esa", "The One"),
    ("Al-Ahad", "الْأَحَدُ", "Maha Tunggal", "The Unique"),
    ("As-Samad", "الصَّمَدُ", "Maha Dibutuhkan", "The Eternal Sustainer"),
    ("Al-Qadir", "الْقَادِرُ", "Maha Mampu", "The Omnipotent"),
    ("Al-Muqtadir", "الْمُقْتَدِرُ", "Maha Berkuasa Menentukan", "The All-Determining"),
    ("Al-Muqaddim", "الْمُقَدِّمُ", "Maha Mendahulukan", "The Expediter"),
    ("Al-Mu'akhkhir", "الْمُؤَخِّرُ", "Maha Mengakhirkan", "The Delayer"),
    ("Al-Awwal", "الْأَوَّلُ", "Maha Awal", "The First"),
    ("Al-Akhir", "الْآخِرُ", "Maha Akhir", "The Last"),
    ("Az-Zahir", "الظَّاهِرُ", "Maha Nyata", "The Manifest"),
    ("Al-Batin", "الْبَاطِنُ", "Maha Tersembunyi", "The Hidden"),
    ("Al-Wali", "الْوَالِي", "Maha Mengurus", "The Governor"),
    ("Al-Muta'ali", "الْمُتَعَالِي", "Maha Tinggi", "The Most Exalted"),
    ("Al-Barr", "الْبَرُّ", "Maha Baik", "The Source of Goodness"),
    ("At-Tawwab", "التَّوَّابُ", "Maha Penerima Taubat", "The Ever-Accepting of Repentance"),
    ("Al-Muntaqim", "الْمُنْتَقِمُ", "Maha Pemberi Balasan", "The Avenger"),
    ("Al-Afuww", "الْعَفُوُّ", "Maha Pemaaf", "The Pardoner"),
    ("Ar-Ra'uf", "الرَّؤُوفُ", "Maha Belaskasih", "The Most Kind"),
    ("Malikul Mulk", "مَالِكُ الْمُلْكِ", "Maha Penguasa Kerajaan", "The Lord of Power"),
    ("Dzul Jalali wal Ikram", "ذُو الْجَلَالِ وَالْإِكْرَامِ", "Maha Pemilik Keagungan dan Kemuliaan", "The Lord of Majesty and Bounty"),
    ("Al-Muqsit", "الْمُقْسِطُ", "Maha Pemberi Keadilan", "The Equitable"),
    ("Al-Jami'", "الْجَامِعُ", "Maha Mengumpulkan", "The Gatherer"),
    ("Al-Ghaniyy", "الْغَنِيُّ", "Maha Kaya", "The Self-Sufficient"),
    ("Al-Mughni", "الْمُغْنِي", "Maha Pemberi Kekayaan", "The Enricher"),
    ("Al-Mani'", "الْمَانِعُ", "Maha Penghalang", "The Preventer"),
    ("Ad-Darr", "الضَّارُّ", "Maha Pemberi Mudarat", "The Distresser"),
    ("An-Nafi'", "النَّافِعُ", "Maha Pemberi Manfaat", "The Benefactor"),
    ("An-Nur", "النُّورُ", "Maha Bercahaya", "The Light"),
    ("Al-Hadi", "الْهَادِي", "Maha Pemberi Petunjuk", "The Guide"),
    ("Al-Badi'", "الْبَدِيعُ", "Maha Pencipta Baru", "The Incomparable Originator"),
    ("Al-Baqi", "الْبَاقِي", "Maha Kekal", "The Everlasting"),
    ("Al-Warith", "الْوَارِثُ", "Maha Pewaris", "The Inheritor"),
    ("Ar-Rasyid", "الرَّشِيدُ", "Maha Pandai", "The Guide to the Right Path"),
    ("As-Sabur", "الصَّبُورُ", "Maha Sabar", "The Most Patient"),
];

/// Doa harian lokal (dari `doa_data.rs`).
/// `DOA_LIST` di doa.js.
pub const DOA_LIST: &[(&str, &str, &str, &str)] = &[
    ("Doa Sebelum Tidur", "بِسْمِكَ اللّٰهُمَّ اَحْيَا وَاَمُوْتُ", "Bismikallaahumma ahyaa wa amuut.", "Dengan menyebut nama-Mu ya Allah, aku hidup dan aku mati."),
    ("Doa Bangun Tidur", "اَلْحَمْدُ لِلّٰهِ الَّذِىْ اَحْيَانَا بَعْدَمَا اَمَاتَنَا وَاِلَيْهِ النُّشُوْرُ", "Alhamdu lillaahil ladzii ahyaanaa ba'da maa amaatanaa wa ilaihin nusyuur.", "Segala puji bagi Allah yang telah menghidupkan kami sesudah kami mati dan hanya kepada-Nya kami dikembalikan."),
    ("Doa Sebelum Makan", "اَللّٰهُمَّ بَارِكْ لَنَا فِيْمَا رَزَقْتَنَا وَقِنَا عَذَابَ النَّارِ", "Allaahumma baarik lanaa fiimaa razaqtanaa wa qinaa 'adzaaban naar.", "Ya Allah, berkahilah kami dalam rezeki yang telah Engkau berikan kepada kami dan peliharalah kami dari siksa api neraka."),
    ("Doa Sesudah Makan", "اَلْحَمْدُ لِلّٰهِ الَّذِىْ اَطْعَمَنَا وَسَقَانَا وَجَعَلَنَا مُسْلِمِيْنَ", "Alhamdu lillaahil ladzii ath'amanaa wa saqaanaa wa ja'alanaa muslimiin.", "Segala puji bagi Allah yang telah memberi kami makan dan minum serta menjadikan kami termasuk golongan orang-orang muslim."),
    ("Doa Keluar Rumah", "بِسْمِ اللّٰهِ تَوَكَّلْتُ عَلَى اللّٰهِ لَا حَوْلَ وَلَا قُوَّةَ اِلَّا بِاللّٰهِ", "Bismillaahi tawakkaltu 'alallaahi, laa haula wa laa quwwata illaa billaah.", "Dengan menyebut nama Allah, aku bertawakal kepada Allah, tiada daya dan kekuatan melainkan dengan pertolongan Allah."),
    ("Doa Memohon Ilmu Bermanfaat", "اَللّٰهُمَّ اِنِّىْ اَسْأَلُكَ عِلْمًا نَافِعًا وَرِزْقًا طَيِّبًا وَعَمَلًا مُتَقَبَّلًا", "Allaahumma innii as-aluka 'ilman naafi'an, wa rizqan thayyiban, wa 'amalan mutaqabbalan.", "Ya Allah, sesungguhnya aku memohon kepada-Mu ilmu yang bermanfaat, rezeki yang baik, dan amal yang diterima."),
    ("Doa Kebaikan Dunia & Akhirat", "رَبَّنَا آتِنَا فِي الدُّنْيَا حَسَنَةً وَفِي الْآخِرَةِ حَسَنَةً وَقِنَا عَذَابَ النَّارِ", "Rabbanaa aatinaa fid dunyaa hasanah, wa fil aakhirati hasanah, wa qinaa 'adzaaban naar.", "Ya Tuhan kami, berilah kami kebaikan di dunia dan kebaikan di akhirat, dan lindungilah kami dari azab neraka."),
];

async fn asmaulhusna(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_owned();
    let detail = |index: usize| {
        let name = &ASMAUL_HUSNA[index];
        format!(
            "☪️ *ASMAUL HUSNA*\n\n```📍 Nomor : {}\n🔤 Latin : {}\n📜 Arab  : {}```\n\n> 🇮🇩 Arti (ID): {}\n> 🇬🇧 Arti (EN): {}",
            index + 1,
            name.0,
            name.1,
            name.2,
            name.3
        )
    };
    if query.is_empty() {
        let index = Rng::seeded().below(ASMAUL_HUSNA.len());
        return ctx.reply(detail(index)).await;
    }
    let lower = query.to_lowercase();
    let mut parts = lower.split_whitespace();
    if matches!(parts.next(), Some("all" | "semua")) {
        let page: usize = parts.next().and_then(|p| p.parse().ok()).unwrap_or(1);
        let page = page.clamp(1, 3);
        let start = (page - 1) * 33;
        let mut text = String::from("☪️ *ASMAUL HUSNA*\n> 99 Nama Allah SWT\n\n```");
        for (i, n) in ASMAUL_HUSNA.iter().enumerate().skip(start).take(33) {
            text += &format!("{}. {}\n", i + 1, n.0);
        }
        text += &format!(
            "```\n> Halaman {page}/3\n\n_Gunakan {}asmaulhusna semua {} untuk halaman berikutnya, atau {}asmaulhusna [nomor] untuk detail_",
            pfx(ctx),
            if page < 3 { page + 1 } else { 1 },
            pfx(ctx)
        );
        return ctx.reply(text).await;
    }
    if query.chars().all(|c| c.is_ascii_digit()) {
        let index: usize = query.parse().unwrap_or(0);
        if !(1..=99).contains(&index) {
            return ctx.reply("❌ Nomor harus antara 1-99!").await;
        }
        return ctx.reply(detail(index - 1)).await;
    }
    let norm = |x: &str| {
        x.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let q = norm(&query);
    match ASMAUL_HUSNA.iter().position(|n| norm(n.0).contains(&q)) {
        Some(index) => ctx.reply(detail(index)).await,
        None => {
            ctx.reply("❌ Nama tidak ditemukan!\n_Coba nomor 1-99 atau nama latin, mis. `rahman`_")
                .await
        }
    }
}

async fn doa(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_owned();
    let detail = |item: &(&str, &str, &str, &str)| {
        format!(
            "🤲 *{}*\n\n📄 Ayat: {}\n🔤 Latin: {}\n🌍 Artinya: {}",
            item.0.to_uppercase(),
            item.1,
            item.2,
            item.3
        )
    };
    if query.is_empty() {
        let mut out = String::from("🤲 *DAFTAR DOA HARIAN*\n\n");
        for (i, item) in DOA_LIST.iter().enumerate() {
            out += &format!("{}. {}\n", i + 1, item.0);
        }
        out += &format!(
            "\n_Contoh: `{}doa sebelum tidur`, `{}doa 1`, atau `{}doa acak`_",
            pfx(ctx),
            pfx(ctx),
            pfx(ctx)
        );
        return ctx.reply(out).await;
    }
    let lower = query.to_lowercase();
    if matches!(lower.as_str(), "acak" | "random") {
        let item = &DOA_LIST[Rng::seeded().below(DOA_LIST.len())];
        return ctx.reply(detail(item)).await;
    }
    if let Ok(n) = query.parse::<usize>() {
        if (1..=DOA_LIST.len()).contains(&n) {
            return ctx.reply(detail(&DOA_LIST[n - 1])).await;
        }
        return ctx
            .reply(format!("❌ Nomor doa harus 1-{}.", DOA_LIST.len()))
            .await;
    }
    match DOA_LIST
        .iter()
        .find(|item| item.0.to_lowercase().contains(&lower))
    {
        Some(item) => ctx.reply(detail(item)).await,
        None => {
            ctx.reply(format!(
                "❌ Doa yang kamu cari tidak ditemukan. Ketik `{}doa` untuk daftarnya.",
                pfx(ctx)
            ))
            .await
        }
    }
}

/// Niat sholat fardhu 5 waktu, data lokal (diunduh sekali dari
/// endpoint lama saat refactor, lalu ditanam di sini).
const NIAT_SHOLAT: &[(&str, &str, &str, &str)] = &[
    (
        "Niat Sholat Subuh",
        "اُصَلِّى فَرْضَ الصُّبْحِ رَكْعَتَيْنِ مُسْتَقْبِلَ الْقِبْلَةِ اَدَاءً ِللهِ تَعَالَى",
        "Ushalli fardhosh shubhi rok'ataini mustaqbilal qiblati adaa-an lillaahi ta'aala",
        "Aku berniat shalat fardhu Shubuh dua raka'at menghadap kiblat karena Allah Ta'ala",
    ),
    (
        "Niat Sholat Dzuhur",
        "اُصَلِّى فَرْضَ الظُّهْرِ اَرْبَعَ رَكَعَاتٍ مُسْتَقْبِلَ الْقِبْلَةِ اَدَاءً ِللهِ تَعَالَى",
        "Ushalli fardhodl dhuhri arba'a raka'aatim mustaqbilal qiblati adaa-an lillaahi ta'aala",
        "Aku berniat shalat fardhu Dzuhur empat raka'at menghadap kiblat karena Allah Ta'ala",
    ),
    (
        "Niat Sholat Ashar",
        "اُصَلِّى فَرْضَ الْعَصْرِ اَرْبَعَ رَكَعَاتٍ مُسْتَقْبِلَ الْقِبْلَةِ اَدَاءً ِللهِ تَعَالَى",
        "Ushalli fardhol 'ashri arba'a raka'aatim mustaqbilal qiblati adaa-an lillaahi ta'aala",
        "Aku berniat shalat fardhu 'Ashar empat raka'at menghadap kiblat karena Allah Ta'ala",
    ),
    (
        "Niat Sholat Maghrib",
        "اُصَلِّى فَرْضَ الْمَغْرِبِ ثَلاَثَ رَكَعَاتٍ مُسْتَقْبِلَ الْقِبْلَةِ اَدَاءً ِللهِ تَعَالَى",
        "Ushalli fardhol maghribi tsalaata raka'aatim mustaqbilal qiblati adaa-an lillaahi ta'aala",
        "Aku berniat shalat fardhu Maghrib tiga raka'at menghadap kiblat karena Allah Ta'ala",
    ),
    (
        "Niat Sholat Isya",
        "اُصَلِّى فَرْضَ الْعِشَاءِ اَرْبَعَ رَكَعَاتٍ مُسْتَقْبِلَ الْقِبْلَةِ اَدَاءً ِللهِ تَعَالَى",
        "Ushalli fardhol 'isyaa-i arba'a raka'aatim mustaqbilal qiblati adaa-an lillaahi ta'aala",
        "Aku berniat shalat fardhu Isya empat raka'at menghadap kiblat karena Allah Ta'ala",
    ),
];

/// `.niatsholat [nama]`: niat sholat fardhu dari data lokal.
async fn niat_sholat(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_lowercase();
    if query.is_empty() {
        let mut out = String::from("📋 *DAFTAR NIAT SHOLAT*\n\n");
        for item in NIAT_SHOLAT {
            out += &format!("- {}\n", item.0);
        }
        out += &format!("\n_Contoh: `{}niatsholat subuh`_", pfx(ctx));
        return ctx.reply(out).await;
    }
    // Terima juga ejaan umum: zuhur/dhuhur, ashar, magrib, isya'.
    let query = query
        .replace("zuhur", "dzuhur")
        .replace("dhuhur", "dzuhur")
        .replace("ashar", "ashar")
        .replace("magrib", "maghrib");
    match NIAT_SHOLAT
        .iter()
        .find(|item| item.0.to_lowercase().contains(&query))
    {
        Some(item) => {
            ctx.reply(format!(
                "🕋 *{}*\n\n📄 Arab: {}\n🔤 Latin: {}\n🌍 Terjemahan: {}",
                item.0.to_uppercase(),
                item.1,
                item.2,
                item.3
            ))
            .await
        }
        None => {
            ctx.reply("❌ Niat sholat yang kamu cari tidak ditemukan. Cek lagi nama sholatnya!")
                .await
        }
    }
}

/// Ekstrak hasil pencarian artikel dari halaman search mui.or.id:
/// anchor ke `/baca/...` yang judul/slug-nya memuat kata kunci.
fn extract_mui_articles(html: &str, query: &str) -> Vec<(String, String)> {
    let tokens: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .filter(|t| t.len() > 2)
        .map(str::to_owned)
        .collect();
    let mut out: Vec<(String, String)> = Vec::new();
    for (href, text) in extract_anchors(html) {
        if !href.contains("mui.or.id/baca/") || text.chars().count() < 20 {
            continue;
        }
        if out.iter().any(|(u, _)| *u == href) {
            continue;
        }
        let hay = format!("{} {}", href.to_lowercase(), text.to_lowercase());
        if !tokens.is_empty() && !tokens.iter().any(|t| hay.contains(t)) {
            continue;
        }
        // Buang awalan kategori/tanggal dari teks anchor bila ada.
        let title = text
            .split(" | ")
            .last()
            .unwrap_or(&text)
            .trim()
            .to_owned();
        out.push((href, title));
        if out.len() >= 5 {
            break;
        }
    }
    out
}

/// `.gislam <kata kunci>`: cari artikel Islam dengan men-scrape
/// halaman pencarian mui.or.id (HTML, tanpa key).
async fn gislam(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_owned();
    if query.is_empty() {
        return ctx
            .reply(format!(
                "❓ Mau cari artikel tentang apa?\nContoh: `{}gislam puasa`",
                pfx(ctx)
            ))
            .await;
    }
    let url = format!("https://mui.or.id/?s={}", url_encode(&query));
    let html = match get_html(&url).await {
        Ok(h) => h,
        Err(e) => {
            return ctx
                .reply(format!(
                    "❌ Gagal mengambil artikel dari mui.or.id.\n> {e}\n> Coba lagi nanti ya."
                ))
                .await
        }
    };
    let articles = extract_mui_articles(&html, &query);
    if articles.is_empty() {
        return ctx
            .reply(format!("❌ Artikel tentang *{query}* tidak ditemukan."))
            .await;
    }
    let mut out = format!("📚 *HASIL PENCARIAN: {}*\n\n", query.to_uppercase());
    for (i, (url, title)) in articles.iter().enumerate() {
        out += &format!("{}. *{}*\n🔗 {}\n\n", i + 1, truncate_chars(title, 160), url);
    }
    out += "_Sumber: mui.or.id_";
    ctx.reply(out).await
}

/// Nama surah Indonesia yang umum -> nomor, untuk pencarian nama
/// yang dipakai pengguna (resolusi nama murni lokal).
const SURAH_ALIASES: &[(&str, u64)] = &[
    ("fatihah", 1), ("baqarah", 2), ("imran", 3), ("nisa", 4),
    ("maidah", 5), ("anam", 6), ("araf", 7), ("anfal", 8),
    ("taubah", 9), ("yunus", 10), ("hud", 11), ("yusuf", 12),
    ("rad", 13), ("ibrahim", 14), ("hijr", 15), ("nahl", 16),
    ("isra", 17), ("kahfi", 18), ("maryam", 19), ("taha", 20),
    ("anbiya", 21), ("hajj", 22), ("haji", 22), ("muminun", 23),
    ("nur", 24), ("furqan", 25), ("syuara", 26), ("naml", 27),
    ("qasas", 28), ("ankabut", 29), ("rum", 30), ("luqman", 31),
    ("sajdah", 32), ("ahzab", 33), ("saba", 34), ("fatir", 35),
    ("yasin", 36), ("yaasin", 36), ("saffat", 37), ("sad", 38),
    ("zumar", 39), ("gafir", 40), ("fussilat", 41), ("syura", 42),
    ("zukhruf", 43), ("dukhan", 44), ("jasiyah", 45), ("ahqaf", 46),
    ("muhammad", 47), ("fath", 48), ("hujurat", 49), ("qaf", 50),
    ("zariyat", 51), ("tur", 52), ("najm", 53), ("qamar", 54),
    ("rahman", 55), ("waqiah", 56), ("hadid", 57), ("mujadalah", 58),
    ("hasyr", 59), ("mumtahanah", 60), ("saff", 61), ("jumuah", 62),
    ("munafiqun", 63), ("tagabun", 64), ("talaq", 65), ("tahrim", 66),
    ("mulk", 67), ("qalam", 68), ("haqqah", 69), ("maarij", 70),
    ("nuh", 71), ("jin", 72), ("jinn", 72), ("muzzammil", 73),
    ("muddassir", 74), ("qiyamah", 75), ("insan", 76), ("mursalat", 77),
    ("naba", 78), ("naziat", 79), ("abasa", 80), ("takwir", 81),
    ("infitar", 82), ("mutaffifin", 83), ("insyiqaq", 84), ("buruj", 85),
    ("tariq", 86), ("ala", 87), ("gasyiyah", 88), ("fajr", 89),
    ("balad", 90), ("syams", 91), ("lail", 92), ("duha", 93),
    ("insyirah", 94), ("syarh", 94), ("tin", 95), ("alaq", 96),
    ("qadr", 97), ("bayyinah", 98), ("zalzalah", 99), ("adiyat", 100),
    ("qariah", 101), ("takasur", 102), ("asr", 103), ("humazah", 104),
    ("fil", 105), ("quraisy", 106), ("maun", 107), ("kausar", 108),
    ("kafirun", 109), ("nasr", 110), ("lahab", 111), ("ikhlas", 112),
    ("falaq", 113), ("nas", 114), ("annas", 114),
];

fn norm_name(x: &str) -> String {
    x.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

struct Ayat {
    arab: String,
    latin: String,
    arti: String,
}

/// Isi `<p ...>` pertama sesudah penanda `marker` di dalam chunk.
fn p_after(chunk: &str, marker: &str) -> String {
    let Some(pos) = chunk.find(marker) else {
        return String::new();
    };
    let after = &chunk[pos..];
    let Some(gt) = after.find('>') else {
        return String::new();
    };
    let body = &after[gt + 1..];
    let end = body.find("</p>").unwrap_or(body.len());
    html_to_text(&body[..end]).replace('\n', " ")
}

/// Ekstrak ayat-ayat dari halaman surat equran.id: tiap ayat ada di
/// `<div id="ayat-N"><article ...>` berisi <p lang="ar"> (Arab),
/// <p class="...italic..."> (latin), <p class="max-w-3xl..."> (arti).
fn extract_equran_ayat(html: &str) -> Vec<Ayat> {
    let mut out = Vec::new();
    for chunk in html.split("id=\"ayat-").skip(1) {
        // Batasi chunk sampai awal ayat berikutnya sudah ditangani
        // split; cukup ambil 4000 char pertama supaya p_after tidak
        // nyasar ke footer.
        // Header tiap ayat (tombol/svg) bisa ~6 KB sebelum teks Arab.
        let mut end = chunk.len().min(24_000);
        while !chunk.is_char_boundary(end) {
            end -= 1;
        }
        let chunk = &chunk[..end];
        let Some(arab_pos) = chunk.find("lang=\"ar\"") else {
            continue;
        };
        // Latin & arti dicari sesudah teks Arab supaya tidak nyasar
        // ke class tombol di header ayat.
        let tail = &chunk[arab_pos..];
        let arab = p_after(tail, "lang=\"ar\"");
        if arab.is_empty() {
            continue;
        }
        out.push(Ayat {
            arab,
            latin: p_after(tail, "italic"),
            arti: p_after(tail, "max-w-3xl"),
        });
    }
    out
}

/// Nama surat dari <h1> halaman equran.id.
fn extract_equran_name(html: &str) -> String {
    between(html, "<h1", "</h1>")
        .map(|h| {
            let body = h.split_once('>').map(|(_, b)| b).unwrap_or(h);
            html_to_text(body).replace('\n', " ")
        })
        .unwrap_or_default()
}

/// Baris info header equran.id, mis. "Pembukaan · 7 ayat · Mekah".
fn extract_equran_info(html: &str, total: usize, name: &str) -> String {
    let text = html_to_text(html);
    let needle = format!("· {total} ayat ·");
    if let Some(pos) = text.find(&needle) {
        let before = &text[..pos];
        // Arti surat ada sesudah nama surat, sebelum "· N ayat ·".
        let meaning = before
            .rsplit(name)
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let meaning = if meaning.is_empty() || meaning.chars().count() > 40 {
            name.to_owned()
        } else {
            meaning
        };
        let after = &text[pos + needle.len()..];
        let place = after
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_alphabetic());
        if !place.is_empty() {
            return format!("{meaning} · {total} ayat · {place}");
        }
    }
    format!("{total} ayat")
}

/// `.quran <nomor|nama> [ayat|ayat-ayat]` / `.surah 36` / `.ayat 2:255`.
/// Men-scrape halaman surat equran.id (HTML SSR: Arab + latin +
/// terjemahan Indonesia), tanpa cache.
async fn quran(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim().to_owned();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "📖 *QURAN*\n\n> Masukkan nama/nomor surah, boleh tambah ayat.\n\n`{p}quran al fatihah`\n`{p}surah 36`\n`{p}ayat 2:255`\n`{p}quran al baqarah 1-5`",
                p = pfx(ctx)
            ))
            .await;
    }
    let (surah_query, range) = parse_surah_query(&text);
    let number = if let Ok(n) = surah_query.parse::<u64>() {
        if !(1..=114).contains(&n) {
            return ctx.reply("❌ Nomor surah harus antara 1-114.").await;
        }
        n
    } else {
        let q = norm_name(&surah_query);
        let q_bare = q.strip_prefix("al").unwrap_or(&q).to_owned();
        match SURAH_ALIASES
            .iter()
            .find(|(name, _)| *name == q || *name == q_bare)
            .or_else(|| {
                SURAH_ALIASES
                    .iter()
                    .find(|(name, _)| name.contains(&q_bare) && q_bare.len() >= 4)
            }) {
            Some((_, n)) => *n,
            None => {
                return ctx
                    .reply(format!(
                        "❌ Surah *{surah_query}* tidak ditemukan. Coba nomornya, mis. `{}surah 36`.",
                        pfx(ctx)
                    ))
                    .await
            }
        }
    };

    let url = format!("https://equran.id/surat/{number}");
    let html = match get_html(&url).await {
        Ok(h) => h,
        Err(e) => {
            return ctx
                .reply(format!(
                    "❌ Gagal mengambil teks surah dari equran.id.\n> {e}\n> Coba lagi nanti ya."
                ))
                .await
        }
    };
    let ayahs = extract_equran_ayat(&html);
    if ayahs.is_empty() {
        return ctx
            .reply("❌ Gagal membaca teks surah dari equran.id. Coba lagi nanti.")
            .await;
    }
    let total = ayahs.len() as u64;
    let (from, to) = match range {
        Some((a, b)) => (a.max(1), b.min(total)),
        None => (1, total),
    };
    if from > to || from > total {
        return ctx
            .reply(format!("❌ Ayat tidak valid. Surah ini punya {total} ayat."))
            .await;
    }
    let name = {
        let n = extract_equran_name(&html);
        if n.is_empty() {
            format!("Surat {number}")
        } else {
            n
        }
    };
    let mut out = format!(
        "📖 *{}*\n{}{}\n\n",
        name,
        extract_equran_info(&html, ayahs.len(), &name),
        if range.is_some() {
            format!(" • menampilkan ayat {from}-{to}")
        } else {
            String::new()
        }
    );
    let mut truncated = false;
    for i in (from - 1)..to {
        let ayat = &ayahs[i as usize];
        let block = format!(
            "۝ *Ayat {}*\n{}\n_{}_\n{}\n\n",
            i + 1,
            ayat.arab.trim(),
            ayat.latin.trim(),
            ayat.arti.trim(),
        );
        if out.chars().count() + block.chars().count() > 12_000 {
            truncated = true;
            break;
        }
        out += &block;
    }
    if truncated {
        out += &format!(
            "_…dipotong karena terlalu panjang. Minta per rentang ayat, mis. `{}quran {} {}-{}`_",
            pfx(ctx),
            number,
            from,
            (from + 9).min(total)
        );
    }
    out += "\n_Sumber: equran.id_";
    ctx.reply(out.trim_end().to_owned()).await
}

/// "2:255" -> ("2", 255-255); "al mulk 1-3" -> ("al mulk", 1-3);
/// "36" -> ("36", None); "al fatihah" -> ("al fatihah", None).
fn parse_surah_query(text: &str) -> (String, Option<(u64, u64)>) {
    let text = text.trim();
    if let Some((a, b)) = text.split_once(':') {
        if let (Ok(_), Ok(ayat)) = (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
            return (a.trim().to_owned(), Some((ayat, ayat)));
        }
    }
    let mut parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() >= 2 {
        if let Some(last) = parts.last() {
            let range = if let Some((a, b)) = last.split_once('-') {
                match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(a), Ok(b)) if a <= b => Some((a, b)),
                    _ => None,
                }
            } else {
                last.parse::<u64>().ok().map(|a| (a, a))
            };
            if let Some(range) = range {
                parts.pop();
                return (parts.join(" "), Some(range));
            }
        }
    }
    (text.to_owned(), None)
}

// ---------------------------------------------------------------- tools

fn base64_encode(input: &str) -> String {
    B64.encode(input.as_bytes())
}

/// Decode base64: ketat dulu (crate base64), kalau gagal pakai cara
/// longgar sumber lama (buang karakter di luar alfabet, berhenti di
/// padding) supaya input hasil copy-paste tetap terbaca.
fn base64_decode(input: &str) -> String {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if let Ok(bytes) = B64.decode(&cleaned) {
        return String::from_utf8_lossy(&bytes).into_owned();
    }
    let mut bits = 0u32;
    let mut nbits = 0u32;
    let mut bytes = Vec::new();
    for c in input.chars() {
        let v = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' => 62,
            '/' => 63,
            '=' => break,
            _ => continue,
        };
        bits = (bits << 6) | v;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            bytes.push((bits >> nbits) as u8);
            bits &= (1 << nbits) - 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn hex_encode(input: &str) -> String {
    input.bytes().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(input: &str) -> Option<String> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() || cleaned.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::new();
    for pair in cleaned.as_bytes().chunks(2) {
        bytes.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?);
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

async fn base64_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let (mode, input) = if matches!(ctx.command.as_str(), "encode" | "decode") {
        (ctx.command.clone(), ctx.text.trim().to_owned())
    } else {
        let mode = ctx
            .args
            .first()
            .map(|a| a.to_lowercase())
            .unwrap_or_default();
        let from_args = ctx.args.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
        let input = if !from_args.trim().is_empty() {
            from_args.trim().to_owned()
        } else {
            ctx.m
                .quoted
                .as_ref()
                .map(|q| q.text.trim().to_owned())
                .unwrap_or_default()
        };
        (mode, input)
    };
    if !matches!(mode.as_str(), "encode" | "decode" | "hex" | "unhex") || input.is_empty() {
        return ctx
            .reply(format!(
                "🔠 *TEXT ENCODER / DECODER*\n\n• `{p}base64 encode <teks>`\n• `{p}base64 decode <base64>`\n• `{p}base64 hex <teks>`\n• `{p}base64 unhex <hex>`",
                p = pfx(ctx)
            ))
            .await;
    }
    let output = match mode.as_str() {
        "encode" => base64_encode(&input),
        "decode" => base64_decode(&input),
        "hex" => hex_encode(&input),
        _ => match hex_decode(&input) {
            Some(x) => x,
            None => return ctx.reply("❌ Input hex tidak valid (harus genap & 0-9a-f).").await,
        },
    };
    if output.is_empty() {
        return ctx.reply("❌ Hasil kosong — inputnya mungkin bukan base64/hex yang valid.").await;
    }
    ctx.reply(format!(
        "✅ *HASIL {}*\n\n```{}```",
        mode.to_uppercase(),
        truncate_chars(&output, 4000)
    ))
    .await
}

// Parser ekspresi aritmetika, port `math.rs` sumber: `+ - * / % ^`
// (pangkat asosiatif kanan) dan tanda kurung.
#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Op(char),
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            let n = text
                .parse::<f64>()
                .map_err(|_| format!("angka tidak valid: {text}"))?;
            tokens.push(Token::Num(n));
        } else if "+-*/%^".contains(c) {
            tokens.push(Token::Op(c));
            i += 1;
        } else if c == '(' {
            tokens.push(Token::LParen);
            i += 1;
        } else if c == ')' {
            tokens.push(Token::RParen);
            i += 1;
        } else {
            return Err(format!("karakter tidak dikenal: {c}"));
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut value = self.term()?;
        while let Some(Token::Op(op @ ('+' | '-'))) = self.peek().cloned() {
            self.next();
            let rhs = self.term()?;
            value = if op == '+' { value + rhs } else { value - rhs };
        }
        Ok(value)
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut value = self.unary()?;
        while let Some(Token::Op(op @ ('*' | '/' | '%'))) = self.peek().cloned() {
            self.next();
            let rhs = self.unary()?;
            value = match op {
                '*' => value * rhs,
                '/' => value / rhs,
                _ => value % rhs,
            };
        }
        Ok(value)
    }

    fn unary(&mut self) -> Result<f64, String> {
        self.depth += 1;
        if self.depth > 50 {
            return Err("ekspresi terlalu dalam".into());
        }
        let result = if let Some(Token::Op('-')) = self.peek() {
            self.next();
            self.unary().map(|v| -v)
        } else if let Some(Token::Op('+')) = self.peek() {
            self.next();
            self.unary()
        } else {
            self.power()
        };
        self.depth -= 1;
        result
    }

    fn power(&mut self) -> Result<f64, String> {
        let base = self.atom()?;
        if let Some(Token::Op('^')) = self.peek() {
            self.next();
            let exp = self.unary()?;
            return Ok(base.powf(exp));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Token::Num(n)) => Ok(n),
            Some(Token::LParen) => {
                self.depth += 1;
                if self.depth > 50 {
                    return Err("ekspresi terlalu dalam".into());
                }
                let v = self.expr()?;
                self.depth -= 1;
                match self.next() {
                    Some(Token::RParen) => Ok(v),
                    _ => Err("kurung tutup ')' hilang".into()),
                }
            }
            Some(t) => Err(format!("token tidak terduga: {t:?}")),
            None => Err("ekspresi tidak lengkap".into()),
        }
    }
}

fn eval_expr(expr: &str) -> Result<f64, String> {
    if expr.len() > 200 {
        return Err("ekspresi terlalu panjang (maks 200 karakter)".into());
    }
    let mut parser = Parser {
        tokens: tokenize(expr)?,
        pos: 0,
        depth: 0,
    };
    let value = parser.expr()?;
    if parser.pos != parser.tokens.len() {
        return Err("ada sisa input yang tidak dipakai".into());
    }
    if !value.is_finite() {
        return Err("Hasil tidak terdefinisi (Infinity/NaN)".into());
    }
    Ok(value)
}

fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let mut txt = format!("{n:.8}");
    while txt.ends_with('0') {
        txt.pop();
    }
    if txt.ends_with('.') {
        txt.pop();
    }
    txt
}

async fn kalkulator(ctx: &Ctx) -> anyhow::Result<()> {
    let expr = ctx.text.trim().to_owned();
    if expr.is_empty() {
        return ctx
            .reply(format!(
                "🧮 *KALKULATOR*\n\n> Masukkan operasi hitung.\n> Contoh: `{}calc (125 * 8) - 250`",
                pfx(ctx)
            ))
            .await;
    }
    let sanitized = expr
        .replace(['x', 'X', '×'], "*")
        .replace([':', '÷'], "/")
        .replace(',', ".");
    let valid = sanitized
        .chars()
        .all(|c| c.is_ascii_digit() || "+-*/().%^ ".contains(c));
    if !valid {
        return ctx
            .reply("❌ *EKSPRESI TIDAK VALID*\n\n> Hanya gunakan angka dan operator `+ - * / % ( ) ^`.")
            .await;
    }
    match eval_expr(&sanitized) {
        Ok(result) => {
            ctx.reply(format!(
                "🧮 *HASIL PERHITUNGAN*\n\n• *Soal*: `{expr}`\n• *Hasil*: *{}*",
                format_number(result)
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ *ERROR PERHITUNGAN*\n\n> {e}")).await,
    }
}

/// `.kalkulatormbg <nominal>`: durasi dana program MBG (murni hitungan,
/// port `tools.rs` sumber).
async fn kalkulatormbg(ctx: &Ctx) -> anyhow::Result<()> {
    const PENGELUARAN_PER_HARI: f64 = 319_600_000_000.0;
    const HARGA_PORSI: f64 = 15_000.0;
    const PEMAIN: &[(&str, f64)] = &[
        ("Cristiano Ronaldo (Al Nassr)", 4_500_000_000_000.0),
        ("Lionel Messi (Inter Miami)", 2_100_000_000_000.0),
        ("Karim Benzema (Al-Ittihad)", 1_700_000_000_000.0),
        ("Kylian Mbappé (Real Madrid)", 1_500_000_000_000.0),
        ("Erling Haaland (Man City)", 1_300_000_000_000.0),
        ("Vinícius Jr. (Real Madrid)", 960_000_000_000.0),
        ("Mohamed Salah (Liverpool)", 880_000_000_000.0),
        ("Sadio Mané (Al Nassr)", 864_000_000_000.0),
        ("Jude Bellingham (Real Madrid)", 704_000_000_000.0),
        ("Lamine Yamal (Barcelona)", 688_000_000_000.0),
    ];
    let format_rupiah = |angka: i64| {
        if angka < 1000 {
            format!("{} Perak", thousands(angka))
        } else {
            format!("Rp {}", thousands(angka))
        }
    };
    let Some(first) = ctx.args.first() else {
        return ctx
            .reply(format!(
                "🧮 *KALKULATOR MBG (Makan Bergizi Gratis)* 🧮\n\nPenasaran berapa lama uang kamu bisa nyuplai program Makan Bergizi Gratis se-Indonesia?\n\n*Cara Pakai:* `{}kkmbg <nominal uang>`\n*Contoh:* `{}kkmbg 1000000000`",
                pfx(ctx),
                pfx(ctx)
            ))
            .await;
    };
    let uang = first
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse::<f64>()
        .unwrap_or(f64::NAN);
    if !uang.is_finite() || uang <= 0.0 {
        return ctx
            .reply("❌ Tolong masukin angka uang yang valid ya! (Cuma angka aja, misal 500000)")
            .await;
    }
    let hari_float = uang / PENGELUARAN_PER_HARI;
    let tahun = (hari_float / 365.0).floor() as i64;
    let bulan = ((hari_float % 365.0) / 30.0).floor() as i64;
    let hari = (hari_float % 30.0).floor() as i64;
    let jam = ((hari_float % 1.0) * 24.0).floor() as i64;
    let menit = (((hari_float * 24.0) % 1.0) * 60.0).floor() as i64;
    let detik = ((hari_float * 24.0 * 60.0) % 1.0) * 60.0;
    let porsi = (uang / HARGA_PORSI).floor() as i64;

    let mut txt = format!("🍽️ *HASIL HITUNG KALKULATOR MBG* 🍽️\n\n💰 *Dana :* {}\n\n", format_rupiah(uang as i64));
    txt += "⏳ *Durasi MBG:*\n";
    txt += &format!("{tahun} TAHUN, {bulan} BULAN, {hari} HARI\n");
    txt += &format!("{jam} JAM, {menit} MENIT, {detik:.2} DETIK\n");
    txt += &format!(
        "_(Berdasarkan pengeluaran ~Rp {:.1} Miliar/hari)_\n\n",
        PENGELUARAN_PER_HARI / 1_000_000_000.0
    );
    txt += "🍱 *Setara Porsi Makan:*\n";
    txt += &format!("{} porsi (@ Rp 15.000/porsi)\n\n", thousands(porsi));
    txt += "📊 *Perbandingan Gaji Indonesia:*\n";
    txt += &format!("🏢 UMR DKI Jakarta (Rp 5,4 Jt/bulan): {:.1}%\n", uang / 5_400_000.0 * 100.0);
    txt += &format!("🏭 UMR Jawa Tengah (Rp 2,04 Jt/bulan): {:.1}%\n", uang / 2_040_000.0 * 100.0);
    txt += &format!("👨‍🏫 Gaji Guru Honorer (Rp 300rb/bulan): {:.1}x\n\n", uang / 300_000.0);
    txt += "⚽ *Perbandingan Gaji Pesepakbola:*\n";
    for (nama, gaji) in PEMAIN {
        let persen = uang / gaji * 100.0;
        let persen = if persen < 0.0001 {
            "0%".to_owned()
        } else {
            format!("{persen:.4}%")
        };
        txt += &format!("🏆 {nama}\n💵 {}/tahun\n📈 Persentase: {persen}\n\n", format_rupiah(*gaji as i64));
    }
    ctx.reply(txt.trim_end().to_owned()).await
}

async fn readmore(ctx: &Ctx) -> anyhow::Result<()> {
    let text = if !ctx.text.trim().is_empty() {
        ctx.text.clone()
    } else {
        ctx.m
            .quoted
            .as_ref()
            .map(|q| q.text.clone())
            .unwrap_or_default()
    };
    if text.trim().is_empty() {
        return ctx
            .reply(format!(
                "⚠️ Masukan text!\nContoh: `{}{} Halo|Ini teks tersembunyi`",
                pfx(ctx),
                ctx.command
            ))
            .await;
    }
    let (l, r) = text.split_once('|').unwrap_or((text.as_str(), ""));
    let readmore = "\u{200e}".repeat(4001);
    ctx.reply(format!("{l}{readmore}{r}")).await
}

/// Tabel font `styleteks.js`: nama -> 52 glyph (a-z lalu A-Z), urutan dipertahankan.
pub const FONTS: &[(&str, [&str; 52])] = &[
    ("Cursive", [
        "𝓪", "𝓫", "𝓬", "𝓭", "𝓮", "𝓯", "𝓰", "𝓱", "𝓲", "𝓳", "𝓴", "𝓵", "𝓶",
        "𝓷", "𝓸", "𝓹", "𝓺", "𝓻", "𝓼", "𝓽", "𝓾", "𝓿", "𝔀", "𝔁", "𝔂", "𝔃",
        "𝓐", "𝓑", "𝓒", "", "𝓔", "𝓕", "𝓖", "𝓗", "𝓘", "𝓙", "𝓚", "𝓛", "𝓜",
        "𝓝", "𝓞", "𝓟", "𝓠", "𝓡", "𝓢", "𝓣", "𝓤", "𝓥", "𝓦", "𝓧", "𝓨", "𝓩",
    ]),
    ("Double Struck", [
        "𝕒", "𝕓", "𝕔", "𝕕", "𝕖", "𝕗", "𝕘", "𝕙", "𝕚", "𝕛", "𝕜", "𝕝", "𝕞",
        "𝕟", "𝕠", "𝕡", "𝕢", "𝕣", "𝕤", "𝕥", "𝕦", "𝕧", "𝕨", "𝕩", "𝕪", "𝕫",
        "𝔸", "𝔹", "ℂ", "𝔻", "𝔼", "𝔽", "𝔾", "ℍ", "𝕀", "𝕁", "𝕂", "𝕃", "𝕄",
        "ℕ", "𝕆", "ℙ", "ℚ", "ℝ", "𝕊", "𝕋", "𝕌", "𝕍", "𝕎", "𝕏", "𝕐", "ℤ",
    ]),
    ("Old English", [
        "𝔞", "𝔟", "𝔠", "𝔡", "𝔢", "𝔣", "𝔤", "𝔥", "𝔦", "𝔧", "𝔨", "𝔩", "𝔪",
        "𝔫", "𝔬", "𝔭", "𝔮", "𝔯", "𝔰", "𝔱", "𝔲", "𝔳", "𝔴", "𝔵", "𝔶", "𝔷",
        "𝔄", "𝔅", "ℭ", "𝔇", "𝔈", "𝔉", "𝔊", "ℌ", "ℑ", "𝔍", "𝔎", "𝔏", "𝔐",
        "𝔑", "𝔒", "𝔓", "𝔔", "ℜ", "𝔖", "𝔗", "𝔘", "𝔙", "𝔚", "𝔛", "𝔜", "ℨ",
    ]),
    ("Monospace", [
        "𝚊", "𝚋", "𝚌", "𝚍", "𝚎", "𝚏", "𝚐", "𝚑", "𝚒", "𝚓", "𝚔", "𝚕", "𝚖",
        "𝚗", "𝚘", "𝚙", "𝚚", "𝚛", "𝚜", "𝚝", "𝚞", "𝚟", "𝚠", "𝚡", "𝚢", "𝚣",
        "𝙰", "𝙱", "𝙲", "𝙳", "𝙴", "𝙵", "𝙶", "𝙷", "𝙸", "𝙹", "𝙺", "𝙻", "𝙼",
        "𝙽", "𝙾", "𝙿", "𝚀", "𝚁", "𝚂", "𝚃", "𝚄", "𝚅", "𝚆", "𝚇", "𝚈", "𝚉",
    ]),
    ("Bold", [
        "𝐚", "𝐛", "𝐜", "𝐝", "𝐞", "𝐟", "𝐠", "𝐡", "𝐢", "𝐣", "𝐤", "𝐥", "𝐦",
        "𝐧", "𝐨", "𝐩", "𝐪", "𝐫", "𝐬", "𝐭", "𝐮", "𝐯", "𝐰", "𝐱", "𝐲", "𝐳",
        "𝐀", "𝐁", "𝐂", "𝐃", "𝐄", "𝐅", "𝐆", "𝐇", "𝐈", "𝐉", "𝐊", "𝐋", "𝐌",
        "𝐍", "𝐎", "𝐏", "𝐐", "𝐑", "𝐒", "𝐓", "𝐔", "𝐕", "𝐖", "𝐗", "𝐘", "𝐙",
    ]),
    ("Bold Sans", [
        "𝗮", "𝗯", "𝗰", "𝗱", "𝗲", "𝗳", "𝗴", "𝗵", "𝗶", "𝗷", "𝗸", "𝗹", "𝗺",
        "𝗻", "𝗼", "𝗽", "𝗾", "𝗿", "𝘀", "𝘁", "𝘂", "𝘃", "𝘄", "𝘅", "𝘆", "𝘇",
        "𝗔", "𝗕", "𝗖", "𝗗", "𝗘", "𝗙", "𝗚", "𝗛", "𝗜", "𝗝", "𝗞", "𝗟", "𝗠",
        "𝗡", "𝗢", "𝗣", "𝗤", "𝗥", "𝗦", "𝗧", "𝗨", "𝗩", "𝗪", "𝗫", "𝗬", "𝗭",
    ]),
    ("Italic", [
        "𝘢", "𝘣", "𝘤", "𝘥", "𝘦", "𝘧", "𝘨", "𝘩", "𝘪", "𝘫", "𝘬", "𝘭", "𝘮",
        "𝘯", "𝘰", "𝘱", "𝘲", "𝘳", "𝘴", "𝘵", "𝘶", "𝘷", "𝘸", "𝘹", "𝘺", "𝘻",
        "𝘈", "𝘉", "𝘊", "𝘋", "𝘌", "𝘍", "𝘎", "𝘏", "𝘐", "𝘑", "𝘒", "𝘓", "𝘔",
        "𝘕", "𝘖", "𝘗", "𝘘", "𝘙", "𝘚", "𝘛", "𝘜", "𝘝", "𝘞", "𝘟", "𝘠", "𝘡",
    ]),
    ("Wide", [
        "ａ", "ｂ", "ｃ", "ｄ", "ｅ", "ｆ", "ｇ", "ｈ", "ｉ", "ｊ", "ｋ", "ｌ", "ｍ",
        "ｎ", "ｏ", "ｐ", "ｑ", "ｒ", "ｓ", "ｔ", "ｕ", "ｖ", "ｗ", "ｘ", "ｙ", "ｚ",
        "Ａ", "Ｂ", "Ｃ", "Ｄ", "Ｅ", "Ｆ", "Ｇ", "Ｈ", "Ｉ", "Ｊ", "Ｋ", "Ｌ", "Ｍ",
        "Ｎ", "Ｏ", "Ｐ", "Ｑ", "Ｒ", "Ｓ", "Ｔ", "Ｕ", "Ｖ", "Ｗ", "Ｘ", "Ｙ", "Ｚ",
    ]),
    ("Squares", [
        "🄰", "🄱", "🄲", "🄳", "🄴", "🄵", "🄶", "🄷", "🄸", "🄹", "🄺", "🄻", "🄼",
        "🄽", "🄾", "🄿", "🅀", "🅁", "🅂", "🅃", "🅄", "🅅", "🅆", "🅇", "🅈", "🅉",
        "🄰", "🄱", "🄲", "🄳", "🄴", "🄵", "🄶", "🄷", "🄸", "🄹", "🄺", "🄻", "🄼",
        "🄽", "🄾", "🄿", "🅀", "🅁", "🅂", "🅃", "🅄", "🅅", "🅆", "🅇", "🅈", "🅉",
    ]),
    ("Bubbles", [
        "ⓐ", "ⓑ", "ⓒ", "ⓓ", "ⓔ", "ⓕ", "ⓖ", "ⓗ", "ⓘ", "ⓙ", "ⓚ", "ⓛ", "ⓜ",
        "ⓝ", "ⓞ", "ⓟ", "ⓠ", "ⓡ", "ⓢ", "ⓣ", "ⓤ", "ⓥ", "ⓦ", "ⓧ", "ⓨ", "ⓩ",
        "Ⓐ", "Ⓑ", "Ⓒ", "Ⓓ", "Ⓔ", "Ⓕ", "Ⓖ", "Ⓗ", "Ⓘ", "Ⓙ", "Ⓚ", "Ⓛ", "Ⓜ",
        "Ⓝ", "Ⓞ", "Ⓟ", "Ⓠ", "Ⓡ", "Ⓢ", "Ⓣ", "Ⓤ", "Ⓥ", "Ⓦ", "Ⓧ", "Ⓨ", "Ⓩ",
    ]),
    ("Future Alien", [
        "ᗩ", "ᗷ", "ᑢ", "ᕲ", "ᘿ", "ᖴ", "ᘜ", "ᕼ", "ᓰ", "ᒚ", "ᖽᐸ", "ᒪ", "ᘻ",
        "ᘉ", "ᓍ", "ᕵ", "ᕴ", "ᖇ", "S", "ᖶ", "ᑘ", "ᐺ", "ᘺ", "᙭", "ᖻ", "ᗱ",
        "ᗩ", "ᗷ", "ᑢ", "ᕲ", "ᘿ", "ᖴ", "ᘜ", "ᕼ", "ᓰ", "ᒚ", "ᖽᐸ", "ᒪ", "ᘻ",
        "ᘉ", "ᓍ", "ᕵ", "ᕴ", "ᖇ", "S", "ᖶ", "ᑘ", "ᐺ", "ᘺ", "᙭", "ᖻ", "ᗱ",
    ]),
    ("Subscript", [
        "ₐ", "b", "c", "d", "ₑ", "f", "g", "ₕ", "ᵢ", "ⱼ", "ₖ", "ₗ", "ₘ",
        "ₙ", "ₒ", "ₚ", "q", "ᵣ", "ₛ", "ₜ", "ᵤ", "ᵥ", "w", "ₓ", "y", "z",
        "ₐ", "B", "C", "D", "ₑ", "F", "G", "ₕ", "ᵢ", "ⱼ", "ₖ", "ₗ", "ₘ",
        "ₙ", "ₒ", "ₚ", "Q", "ᵣ", "ₛ", "ₜ", "ᵤ", "ᵥ", "W", "ₓ", "Y", "Z",
    ]),
    ("Superscript", [
        "ᵃ", "ᵇ", "ᶜ", "ᵈ", "ᵉ", "ᶠ", "ᵍ", "ʰ", "ⁱ", "ʲ", "ᵏ", "ˡ", "ᵐ",
        "ⁿ", "ᵒ", "ᵖ", "q", "ʳ", "ˢ", "ᵗ", "ᵘ", "ᵛ", "ʷ", "ˣ", "ʸ", "ᶻ",
        "ᴬ", "ᴮ", "ᶜ", "ᴰ", "ᴱ", "ᶠ", "ᴳ", "ᴴ", "ᴵ", "ᴶ", "ᴷ", "ᴸ", "ᴹ",
        "ᴺ", "ᴼ", "ᴾ", "Q", "ᴿ", "ˢ", "ᵀ", "ᵁ", "ⱽ", "ᵂ", "ˣ", "ʸ", "ᶻ",
    ]),
    ("Tiny", [
        "ᴀ", "ʙ", "ᴄ", "ᴅ", "ᴇ", "ꜰ", "ɢ", "ʜ", "ɪ", "ᴊ", "ᴋ", "ʟ", "ᴍ",
        "ɴ", "ᴏ", "ᴘ", "q", "ʀ", "ꜱ", "ᴛ", "ᴜ", "ᴠ", "ᴡ", "x", "ʏ", "ᴢ",
        "ᴀ", "ʙ", "ᴄ", "ᴅ", "ᴇ", "ꜰ", "ɢ", "ʜ", "ɪ", "ᴊ", "ᴋ", "ʟ", "ᴍ",
        "ɴ", "ᴏ", "ᴘ", "Q", "ʀ", "ꜱ", "ᴛ", "ᴜ", "ᴠ", "ᴡ", "x", "ʏ", "ᴢ",
    ]),
];

fn apply_style(text: &str, map: &[&str; 52]) -> String {
    const ALPHA: &[u8; 52] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut result = String::new();
    for c in text.chars() {
        match ALPHA.iter().position(|a| *a as char == c) {
            Some(i) if !map[i].is_empty() => result.push_str(map[i]),
            _ => result.push(c),
        }
    }
    result
}

fn strike_through(text: &str) -> String {
    text.chars().flat_map(|c| [c, '\u{0336}']).collect()
}

fn underline(text: &str) -> String {
    text.chars().flat_map(|c| [c, '\u{0332}']).collect()
}

fn slash_through(text: &str) -> String {
    text.chars().flat_map(|c| [c, '\u{0337}']).collect()
}

async fn styleteks(ctx: &Ctx) -> anyhow::Result<()> {
    let extras: [(&str, fn(&str) -> String); 3] = [
        ("Strike Through", strike_through),
        ("Underline", underline),
        ("Slash Through", slash_through),
    ];
    let text = ctx.text.trim().to_owned();
    if text.is_empty() {
        let mut help = String::from("✨ *FANCY TEXT GENERATOR* ✨\n\n🔮 *DAFTAR GAYA FONT:*\n");
        for (name, map) in FONTS {
            help += &format!("🔹 *{name}* ➔ {}\n", apply_style("Zann", map));
        }
        for (name, f) in extras {
            help += &format!("🔹 *{name}* ➔ {}\n", f("Zann"));
        }
        help += &format!(
            "\n*CARA PENGGUNAAN:*\n- `{p}styleteks <Nama Font> | <Teks>`\n- Contoh: `{p}styleteks Cursive | Ini tulisan keren`\n- Atau `{p}styleteks <teks>` untuk lihat semua gaya sekaligus",
            p = pfx(ctx)
        );
        return ctx.reply(help).await;
    }
    if !text.contains('|') {
        // Tanpa pemisah: tampilkan teks dalam semua gaya.
        let mut out = format!("✨ *STYLE TEKS: {text}*\n\n");
        for (name, map) in FONTS {
            out += &format!("🔹 *{name}*\n{}\n\n", apply_style(&text, map));
        }
        for (name, f) in extras {
            out += &format!("🔹 *{name}*\n{}\n\n", f(&text));
        }
        return ctx.reply(out.trim_end().to_owned()).await;
    }
    let (font_raw, teks_asli) = text.split_once('|').unwrap();
    let font_terpilih = font_raw.trim().to_lowercase();
    let teks_asli = teks_asli.trim();
    if teks_asli.is_empty() {
        return ctx
            .reply(format!(
                "❌ *TEKS KOSONG*\n\nJangan lupa teks setelah garis lurus.\nContoh: `{}styleteks Cursive | Halo Dunia`",
                pfx(ctx)
            ))
            .await;
    }
    for (name, map) in FONTS {
        if name.to_lowercase() == font_terpilih {
            return ctx.reply(apply_style(teks_asli, map)).await;
        }
    }
    for (name, f) in extras {
        let n = name.to_lowercase();
        let first = n.split(' ').next().unwrap_or(&n);
        if font_terpilih == n || font_terpilih == first {
            return ctx.reply(f(teks_asli)).await;
        }
    }
    ctx.reply(format!(
        "❌ *FONT TIDAK DITEMUKAN*\n\nGaya font *{}* tidak terdaftar.\nKetik `{}styleteks` untuk daftar font.",
        font_raw.trim(),
        pfx(ctx)
    ))
    .await
}

const PASSGEN_CHARSET: &[u8] =
    b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*_-+=";

fn gen_password(rng: &mut Rng, length: usize) -> String {
    // Jamin minimal satu huruf besar, kecil, angka, dan simbol.
    let classes: [&[u8]; 4] = [
        b"ABCDEFGHJKLMNPQRSTUVWXYZ",
        b"abcdefghijkmnopqrstuvwxyz",
        b"23456789",
        b"!@#$%&*_-+=",
    ];
    let mut chars: Vec<u8> = Vec::with_capacity(length);
    for class in classes.iter().take(length.min(4)) {
        chars.push(class[rng.below(class.len())]);
    }
    while chars.len() < length {
        chars.push(PASSGEN_CHARSET[rng.below(PASSGEN_CHARSET.len())]);
    }
    // Fisher-Yates supaya posisi kelas terjamin tidak ketebak.
    for i in (1..chars.len()).rev() {
        let j = rng.below(i + 1);
        chars.swap(i, j);
    }
    String::from_utf8(chars).unwrap_or_default()
}

async fn passgen(ctx: &Ctx) -> anyhow::Result<()> {
    let mut length = ctx
        .args
        .first()
        .and_then(|a| a.parse::<i64>().ok())
        .unwrap_or(16);
    if length < 8 {
        length = 16;
    }
    if length > 64 {
        length = 64;
    }
    let password = gen_password(&mut Rng::seeded(), length as usize);
    ctx.reply(format!(
        "🔐 *PASSWORD GENERATOR*\n\n• *Panjang*: {length} karakter\n• *Password*: ```{password}```\n\n> Simpan password ini di tempat yang aman, jangan dibagikan."
    ))
    .await
}

/// Win beruntun (tanpa lose) yang dibutuhkan untuk mencapai target WR.
/// `None` bila target >= 100% (mustahil tanpa lose selamanya).
fn wr_wins_needed(total: f64, wr_now: f64, wr_target: f64) -> Option<f64> {
    if wr_target >= 100.0 {
        return None;
    }
    if wr_now >= wr_target {
        return Some(0.0);
    }
    let wins = total * wr_now / 100.0;
    let target = wr_target / 100.0;
    // (wins + x) / (total + x) = target  =>  x = (target*total - wins) / (1 - target)
    let x = (target * total - wins) / (1.0 - target);
    Some(x.ceil().max(0.0))
}

/// `.hitungwrmlbb <total> <wr sekarang> <wr target>`: sumber lama
/// memanggil API nexray; hitungannya murni matematika, jadi offline.
async fn hitungwrmlbb(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.args.len() < 3 {
        let name = if ctx.m.push_name.is_empty() {
            "Kak".to_owned()
        } else {
            ctx.m.push_name.clone()
        };
        return ctx
            .reply(format!(
                "Halo *{name}* 👋\n\nUntuk menghitung target Win Rate MLBB kamu, gunakan format:\n- `{p}hitungwrmlbb <total_match> <wr_sekarang> <wr_target>`\n\nContoh:\n- `{p}hitungwrmlbb 4242 22 88`",
                p = pfx(ctx)
            ))
            .await;
    }
    let parse = |x: &str| x.trim_end_matches('%').replace(',', ".").parse::<f64>();
    let (Ok(total), Ok(wr_now), Ok(wr_target)) = (
        parse(&ctx.args[0]),
        parse(&ctx.args[1]),
        parse(&ctx.args[2]),
    ) else {
        return ctx
            .reply(format!(
                "❌ Angka tidak valid. Pastikan semua yang dimasukkan adalah angka (tanpa %). Contoh: `{}hitungwrmlbb 4242 22 88`",
                pfx(ctx)
            ))
            .await;
    };
    if total <= 0.0 || !(0.0..=100.0).contains(&wr_now) || !(0.0..=100.0).contains(&wr_target) {
        return ctx
            .reply("❌ Angka tidak masuk akal: total match harus > 0 dan WR antara 0-100.")
            .await;
    }
    let hasil = match wr_wins_needed(total, wr_now, wr_target) {
        None => "Target WR 100% tidak bisa dicapai kalau sudah pernah lose. Turunkan targetnya sedikit ya.".to_owned(),
        Some(0.0) => format!(
            "WR kamu sekarang (*{}%*) sudah mencapai/melewati target *{}%*. Pertahankan!",
            format_number(wr_now),
            format_number(wr_target)
        ),
        Some(x) => {
            let new_total = total + x;
            let new_wr = (total * wr_now / 100.0 + x) / new_total * 100.0;
            format!(
                "Kamu butuh *{} win beruntun tanpa lose* untuk mencapai WR *{}%*.\n📊 Total match nanti: *{}* (WR akhir ≈ {}%)",
                thousands(x as i64),
                format_number(wr_target),
                thousands(new_total as i64),
                format_id(new_wr, 2)
            )
        }
    };
    ctx.reply(format!(
        "🎮 *KALKULATOR WINRATE MLBB* 🎮\n\n📊 Total Match: *{}*\n📉 WR Sekarang: *{}%*\n📈 WR Target: *{}%*\n\n💡 *Hasil Analisa:*\n{hasil}",
        thousands(total as i64),
        format_number(wr_now),
        format_number(wr_target)
    ))
    .await
}

// ---------------------------------------------------------------- info

/// Ekstrak tabel kurs kursdollar.org: baris `USD ↑ | beli | jual |
/// tengah | spot` -> (kode, kurs tengah vs IDR).
fn extract_kurs_table(html: &str) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for row in extract_table_rows(html) {
        if row.len() < 4 {
            continue;
        }
        let code: String = row[0]
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        if code.len() != 3 || out.iter().any(|(c, _)| *c == code) {
            continue;
        }
        // Kolom tengah adalah sel ke-4 (indeks 3).
        if let Some(rate) = parse_id_number(&row[3]).filter(|r| *r > 0.0) {
            out.push((code, rate));
        }
    }
    out
}

/// `.kurs <jumlah> <dari> <ke>`: men-scrape tabel kurs tengah
/// kursdollar.org (vs IDR), konversi silang lewat IDR.
/// Tanpa argumen: tampilkan kurs mata uang utama vs IDR.
async fn kurs(ctx: &Ctx) -> anyhow::Result<()> {
    let amount = ctx.args.first().and_then(|a| {
        let cleaned = if a.contains(',') {
            a.replace('.', "").replace(',', ".")
        } else {
            a.clone()
        };
        cleaned.parse::<f64>().ok()
    });
    let from = ctx
        .args
        .get(1)
        .map(|a| a.to_uppercase())
        .unwrap_or_default();
    let to = ctx
        .args
        .get(2)
        .map(|a| a.to_uppercase())
        .unwrap_or_else(|| "IDR".into());
    let valid_code = |c: &str| c.len() == 3 && c.chars().all(|x| x.is_ascii_alphabetic());
    let show_table = amount.filter(|a| *a > 0.0).is_none() || !valid_code(&from) || !valid_code(&to);

    let html = match get_html("https://kursdollar.org/").await {
        Ok(h) => h,
        Err(e) => {
            return ctx
                .reply(format!(
                    "❌ Gagal mengambil kurs dari kursdollar.org.\n> {e}\n> Coba lagi nanti ya."
                ))
                .await
        }
    };
    let table = extract_kurs_table(&html);
    if table.is_empty() {
        return ctx
            .reply("❌ Tabel kurs tidak terbaca dari kursdollar.org. Coba lagi nanti.")
            .await;
    }
    if show_table {
        let mut out = String::from("💱 *KURS MATA UANG vs IDR*\n> Kurs tengah Bank Indonesia\n\n");
        for code in ["USD", "SGD", "EUR", "GBP", "JPY", "AUD", "MYR", "SAR", "CNY", "HKD", "KRW"] {
            if let Some((_, rate)) = table.iter().find(|(c, _)| c == code) {
                out += &format!("• 1 {code} = Rp {}\n", format_id(*rate, 2));
            }
        }
        out += &format!(
            "\n> Konversi: `{p}kurs <jumlah> <DARI> <KE>`\n> Contoh: `{p}kurs 50 USD IDR`\n_Sumber: kursdollar.org_",
            p = pfx(ctx)
        );
        return ctx.reply(out).await;
    }
    let amount = amount.unwrap_or(0.0);
    let rate_of = |code: &str| -> Option<f64> {
        if code == "IDR" {
            Some(1.0)
        } else {
            table.iter().find(|(c, _)| c == code).map(|(_, r)| *r)
        }
    };
    let (Some(from_idr), Some(to_idr)) = (rate_of(&from), rate_of(&to)) else {
        let known: Vec<&str> = table.iter().map(|(c, _)| c.as_str()).collect();
        return ctx
            .reply(format!(
                "❌ Kode mata uang *{from}* atau *{to}* tidak ada di tabel kurs.\n> Yang tersedia: IDR, {}",
                known.join(", ")
            ))
            .await;
    };
    let rate = from_idr / to_idr;
    ctx.reply(format!(
        "💱 *HASIL KONVERSI KURS*\n\n• *Dari*: {} {from}\n• *Ke*: *{} {to}*\n• *Rate*: 1 {from} = {} {to}\n\n_Sumber: kursdollar.org (kurs tengah BI)_",
        format_id(amount, 3),
        format_id(amount * rate, 2),
        format_id(rate, 4)
    ))
    .await
}

#[derive(Default, Debug, PartialEq)]
struct GempaInfo {
    waktu: String,
    magnitude: String,
    kedalaman: String,
    koordinat: String,
    lokasi: String,
    potensi: String,
    dirasakan: String,
    shakemap: String,
}

/// Ambil nilai sesudah label pada teks bersih, mis. "Magnitude 5.2"
/// atau "Magnitude: 5.2". Berhenti di label berikutnya / akhir baris.
fn label_value(text: &str, labels: &[&str]) -> String {
    for label in labels {
        if let Some(pos) = text.find(label) {
            let after = text[pos + label.len()..].trim_start_matches([':', ' ', '\t']);
            let mut value = after.lines().next().unwrap_or("").trim().to_owned();
            // Potong bila label lain ikut terbawa dalam satu baris.
            for other in [
                "Magnitude", "Kedalaman", "Koordinat", "Lokasi", "Wilayah", "Potensi",
                "Dirasakan", "Waktu", "Tanggal", "Jam",
            ] {
                if other != *label {
                    if let Some(cut) = value.find(other) {
                        if cut > 0 {
                            value.truncate(cut);
                        }
                    }
                }
            }
            let value = value.trim().trim_end_matches(['|', '·', '-']).trim().to_owned();
            if !value.is_empty() && value.chars().count() <= 160 {
                return value;
            }
        }
    }
    String::new()
}

/// Ekstrak info gempa dari halaman HTML BMKG (label teks + URL
/// gambar shakemap bila ada di HTML).
fn extract_bmkg_gempa(html: &str) -> GempaInfo {
    let text = html_to_text(html);
    let shakemap = between_all(html, "https://", "\"")
        .into_iter()
        .chain(between_all(html, "https://", "'"))
        .map(|u| format!("https://{}", u.trim()))
        .find(|u| {
            let l = u.to_lowercase();
            (l.contains("shakemap") || l.contains("autogempa"))
                && (l.ends_with(".jpg") || l.ends_with(".png") || l.ends_with(".jpeg"))
        })
        .unwrap_or_default();
    GempaInfo {
        waktu: label_value(&text, &["Waktu Gempa", "Waktu", "Tanggal"]),
        magnitude: label_value(&text, &["Magnitude", "Magnitudo"]),
        kedalaman: label_value(&text, &["Kedalaman"]),
        koordinat: label_value(&text, &["Koordinat", "Coordinates"]),
        lokasi: label_value(&text, &["Lokasi", "Wilayah", "Pusat gempa"]),
        potensi: label_value(&text, &["Potensi"]),
        dirasakan: label_value(&text, &["Dirasakan"]),
        shakemap,
    }
}

/// Fallback bila BMKG memblokir: headline gempa terbaru dari halaman
/// tag Kompas.com (scrape HTML).
fn extract_kompas_gempa(html: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (href, text) in extract_anchors(html) {
        if !href.contains("kompas.com/read/") || text.chars().count() < 25 {
            continue;
        }
        if !text.to_lowercase().contains("gempa") {
            continue;
        }
        if out.iter().any(|(u, _)| *u == href) {
            continue;
        }
        out.push((href, text));
        if out.len() >= 5 {
            break;
        }
    }
    out
}

/// `.gempa`: gempa terkini dengan men-scrape halaman BMKG; bila BMKG
/// memblokir bot, fallback ke headline gempa Kompas.com.
async fn gempa(ctx: &Ctx) -> anyhow::Result<()> {
    if let Ok(html) = get_html("https://www.bmkg.go.id/gempabumi/").await {
        let g = extract_bmkg_gempa(&html);
        if !g.magnitude.is_empty() || !g.lokasi.is_empty() {
            let mut lines = vec!["🌍 *Info Gempa Terkini — BMKG*".to_owned(), String::new()];
            for (emoji, label, value) in [
                ("🕐", "Waktu", &g.waktu),
                ("💥", "Magnitude", &g.magnitude),
                ("🔽", "Kedalaman", &g.kedalaman),
                ("📐", "Koordinat", &g.koordinat),
                ("🗺️", "Wilayah", &g.lokasi),
                ("⚠️", "Potensi", &g.potensi),
                ("🏠", "Dirasakan", &g.dirasakan),
            ] {
                if !value.is_empty() {
                    lines.push(format!("> {emoji} {label}: *{value}*"));
                }
            }
            lines.push(String::new());
            lines.push("_Sumber: BMKG Indonesia_".to_owned());
            let text = lines.join("\n");
            if !g.shakemap.is_empty() && send_image_url(ctx, &g.shakemap, &text).await {
                return Ok(());
            }
            return ctx.reply(text).await;
        }
    }
    // BMKG tidak terbaca (sering memblokir IP datacenter): fallback.
    match get_html("https://www.kompas.com/tag/gempa-bumi").await {
        Ok(html) => {
            let items = extract_kompas_gempa(&html);
            if items.is_empty() {
                return ctx
                    .reply("❌ Data gempa BMKG tidak terbaca saat ini. Coba lagi nanti ya.")
                    .await;
            }
            let mut out = String::from(
                "🌍 *Info Gempa Terkini*\n> Halaman BMKG sedang tidak bisa diakses bot, ini berita gempa terbaru:\n\n",
            );
            for (i, (url, title)) in items.iter().enumerate() {
                out += &format!("{}. *{}*\n🔗 {}\n\n", i + 1, truncate_chars(title, 160), url);
            }
            out += "_Sumber: Kompas.com (tag gempa bumi)_";
            ctx.reply(out).await
        }
        Err(e) => {
            ctx.reply(format!(
                "❌ Gagal mengambil info gempa.\n> {e}\n> Coba lagi nanti ya."
            ))
            .await
        }
    }
}

/// Hari libur nasional + cuti bersama 2026 (SKB 3 Menteri
/// 19 September 2025), ditanam lokal: (bulan, tanggal, nama, cuti?).
/// Perbarui tabel ini tiap tahun saat SKB tahun berikutnya terbit.
const HARI_LIBUR_2026: &[(u32, u32, &str, bool)] = &[
    (1, 1, "Tahun Baru 2026 Masehi", false),
    (1, 16, "Isra Mikraj Nabi Muhammad SAW", false),
    (2, 16, "Cuti Bersama Tahun Baru Imlek 2577 Kongzili", true),
    (2, 17, "Tahun Baru Imlek 2577 Kongzili", false),
    (3, 18, "Cuti Bersama Hari Suci Nyepi (Tahun Baru Saka 1948)", true),
    (3, 19, "Hari Suci Nyepi (Tahun Baru Saka 1948)", false),
    (3, 20, "Cuti Bersama Idulfitri 1447 Hijriah", true),
    (3, 21, "Idulfitri 1447 Hijriah (hari pertama)", false),
    (3, 22, "Idulfitri 1447 Hijriah (hari kedua)", false),
    (3, 23, "Cuti Bersama Idulfitri 1447 Hijriah", true),
    (3, 24, "Cuti Bersama Idulfitri 1447 Hijriah", true),
    (4, 3, "Wafat Yesus Kristus", false),
    (4, 5, "Kebangkitan Yesus Kristus (Paskah)", false),
    (5, 1, "Hari Buruh Internasional", false),
    (5, 14, "Kenaikan Yesus Kristus", false),
    (5, 15, "Cuti Bersama Kenaikan Yesus Kristus", true),
    (5, 27, "Iduladha 1447 Hijriah", false),
    (5, 28, "Cuti Bersama Iduladha 1447 Hijriah", true),
    (5, 31, "Hari Raya Waisak 2570 BE", false),
    (6, 1, "Hari Lahir Pancasila", false),
    (6, 16, "1 Muharam Tahun Baru Islam 1448 Hijriah", false),
    (8, 17, "Proklamasi Kemerdekaan", false),
    (8, 25, "Maulid Nabi Muhammad SAW", false),
    (12, 24, "Cuti Bersama Kelahiran Yesus Kristus (Natal)", true),
    (12, 25, "Kelahiran Yesus Kristus (Natal)", false),
];

const NAMA_BULAN: &[&str] = &[
    "Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus",
    "September", "Oktober", "November", "Desember",
];

/// Hari sejak epoch Unix untuk tanggal sipil (algoritma Hinnant).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Kebalikan `days_from_civil`: (tahun, bulan, tanggal).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Tanggal hari ini di WIB (UTC+7) sebagai hari sejak epoch.
fn today_wib_days() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    (secs + 7 * 3600).div_euclid(86_400)
}

/// `.harilibur`: hari libur & cuti bersama mendatang dari tabel
/// lokal 2026 (SKB 3 Menteri).
async fn harilibur(ctx: &Ctx) -> anyhow::Result<()> {
    let today = today_wib_days();
    let (year, _, _) = civil_from_days(today);
    let mut caption = String::from("📅 *HARI LIBUR & NASIONAL MENDATANG* 📅\n");
    caption += "> Data lokal: SKB 3 Menteri tahun 2026\n\n";
    if year > 2026 {
        caption += "⚠️ Tabel lokal baru sampai 2026, SKB tahun berjalan belum ditanam.\n\n";
    }
    let upcoming: Vec<(i64, u32, u32, &str, bool)> = HARI_LIBUR_2026
        .iter()
        .map(|(m, d, name, cuti)| (days_from_civil(2026, *m, *d), *m, *d, *name, *cuti))
        .filter(|(days, ..)| *days >= today)
        .collect();
    if upcoming.is_empty() {
        caption += "Tidak ada hari libur tersisa di tabel 2026.";
        return ctx.reply(caption).await;
    }
    let today_events: Vec<_> = upcoming.iter().filter(|(days, ..)| *days == today).collect();
    if !today_events.is_empty() {
        caption += "*Hari Ini*\n";
        for (_, _, _, name, _) in &today_events {
            caption += &format!("- {name}\n");
        }
        caption += "\n";
    }
    caption += "*Hari Libur Mendatang*\n";
    for (days, m, d, name, _) in upcoming.iter().take(8) {
        let left = days - today;
        caption += &format!(
            "- {} {} 2026: {} ({})\n",
            d,
            NAMA_BULAN[(*m - 1) as usize],
            name,
            if left == 0 {
                "hari ini".to_owned()
            } else {
                format!("{left} hari lagi")
            }
        );
    }
    ctx.reply(caption.trim_end().to_owned()).await
}

const NEWS_SOURCES: &[(&str, &str, &str, &str)] = &[
    ("antara", "https://www.antaranews.com/rss/terkini.xml", "Antara News", "📰"),
    ("cnn", "https://www.cnnindonesia.com/nasional/rss", "CNN Indonesia", "📺"),
    ("cnbc", "https://www.cnbcindonesia.com/rss", "CNBC Indonesia", "💹"),
    ("sindonews", "https://international.sindonews.com/rss", "Sindo News", "📰"),
];

struct RssItem {
    title: String,
    link: String,
    pub_date: String,
    description: String,
}

/// Isi elemen `<tag>` pertama di dalam `block` (XML sederhana).
fn xml_tag(block: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let Some(start) = block.find(&open) else {
        return String::new();
    };
    let Some(gt) = block[start..].find('>') else {
        return String::new();
    };
    let content_start = start + gt + 1;
    let Some(end) = block[content_start..].find(&close) else {
        return String::new();
    };
    let raw = &block[content_start..content_start + end];
    let raw = raw.trim_start_matches("<![CDATA[").trim_end_matches("]]>");
    decode_entities(raw).trim().to_owned()
}

fn parse_rss(xml: &str) -> Vec<RssItem> {
    let mut items = Vec::new();
    let mut pos = 0;
    while let Some(rel) = xml[pos..].find("<item") {
        let start = pos + rel;
        let end = xml[start..]
            .find("</item>")
            .map(|e| start + e)
            .unwrap_or(xml.len());
        let block = &xml[start..end];
        let title = xml_tag(block, "title");
        let link = xml_tag(block, "link");
        if !title.is_empty() && !link.is_empty() {
            items.push(RssItem {
                title,
                link,
                pub_date: xml_tag(block, "pubDate"),
                description: truncate_chars(&strip_tags(&xml_tag(block, "description")), 150),
            });
        }
        if items.len() >= 10 {
            break;
        }
        pos = end.max(start + 1);
    }
    items
}

/// `.berita [sumber]` / `.antara` / `.cnn` / `.cnbc` / `.sindonews`:
/// berita terkini dari RSS resmi masing-masing media.
async fn berita(ctx: &Ctx) -> anyhow::Result<()> {
    let cmd = ctx.command.as_str();
    let source = if cmd == "berita" {
        let arg = ctx.text.trim().to_lowercase();
        if arg.is_empty() {
            let mut txt = String::from("📰 *DAFTAR SUMBER BERITA*\n\n");
            for (key, _, name, emoji) in NEWS_SOURCES {
                txt += &format!("> {emoji} `{}{key}` - {name}\n", pfx(ctx));
            }
            txt += &format!("\n_Atau gunakan: `{}berita <sumber>`_", pfx(ctx));
            return ctx.reply(txt).await;
        }
        if !NEWS_SOURCES.iter().any(|(key, ..)| *key == arg) {
            return ctx
                .reply(format!(
                    "❌ Sumber berita tidak ditemukan.\n> Gunakan: `{}berita` untuk melihat daftar.",
                    pfx(ctx)
                ))
                .await;
        }
        arg
    } else {
        cmd.to_owned()
    };
    let Some((_, url, name, emoji)) = NEWS_SOURCES.iter().find(|(key, ..)| *key == source) else {
        return ctx.reply("❌ Sumber berita tidak valid.").await;
    };
    let xml = get_text(url).await?;
    let articles = parse_rss(&xml);
    if articles.is_empty() {
        return ctx.reply("❌ Tidak ada berita ditemukan.").await;
    }
    let mut txt = format!("{emoji} *{}*\n━━━━━━━━━━━━━━━\n\n", name.to_uppercase());
    for (i, article) in articles.iter().take(7).enumerate() {
        txt += &format!("*{}. {}*\n", i + 1, article.title);
        if !article.description.is_empty() {
            txt += &format!("{}...\n", article.description.trim_end_matches('…'));
        }
        txt += &format!("🔗 {}\n", article.link);
        if !article.pub_date.is_empty() {
            txt += &format!("📅 _{}_\n", article.pub_date);
        }
        txt += "\n";
    }
    txt += &format!("━━━━━━━━━━━━━━━\n_Total: {} artikel tersedia_", articles.len());
    ctx.reply(txt).await
}

// ---------------------------------------------------------------- search

struct NpmInfo {
    name: String,
    version: String,
    description: String,
    license: String,
    keywords: String,
}

/// Ekstrak info package dari halaman jsDelivr
/// (www.jsdelivr.com/package/npm/<nama>): <h1>, deskripsi, versi,
/// lisensi, keywords. Halaman npmjs.com sendiri memblokir bot (403),
/// jsDelivr menampilkan data package yang sama.
fn extract_jsdelivr_package(html: &str) -> Option<NpmInfo> {
    let name = between(html, "<h1", "</h1>")
        .map(|h| {
            let body = h.split_once('>').map(|(_, b)| b).unwrap_or(h);
            html_to_text(body).replace('\n', " ")
        })
        .unwrap_or_default();
    if name.is_empty() {
        return None;
    }
    let description = between(html, "package-description\">", "</p>")
        .map(|d| html_to_text(d).replace('\n', " "))
        .unwrap_or_default();
    let version = between(html, "Version <span>", "</span>")
        .map(|v| html_to_text(v))
        .unwrap_or_default();
    let license = between(html, "License <span>", "</span>")
        .map(|v| html_to_text(v))
        .unwrap_or_default();
    let keywords = between(html, "package-keywords_list\">", "</div>")
        .map(|k| {
            html_to_text(k)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    Some(NpmInfo {
        name,
        version,
        description,
        license,
        keywords,
    })
}

/// `.npm <nama package>`: info package npm dengan men-scrape halaman
/// jsDelivr (npmjs.com memblokir bot). Nama persis, mis. `axios`
/// atau `@scope/nama`.
async fn npm(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_owned();
    if query.is_empty() {
        return ctx
            .reply(format!(
                "⚠️ *CARA PAKAI*\n\n> `{p}npm <nama package>`\n> Contoh: `{p}npm axios`",
                p = pfx(ctx)
            ))
            .await;
    }
    // Nama package npm tidak mengandung spasi; ambil token pertama.
    let pkg = query.split_whitespace().next().unwrap_or("").to_lowercase();
    let valid = !pkg.is_empty()
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._/@".contains(c));
    if !valid {
        return ctx
            .reply(format!(
                "❌ Nama package tidak valid.\n> Contoh: `{}npm axios`",
                pfx(ctx)
            ))
            .await;
    }
    let url = format!("https://www.jsdelivr.com/package/npm/{pkg}");
    let html = match get_html(&url).await {
        Ok(h) => h,
        Err(e) => {
            return ctx
                .reply(format!(
                    "❌ *TIDAK DITEMUKAN*\n\n> Package \"{pkg}\" tidak ditemukan atau halaman sumber tidak bisa diakses.\n> {e}"
                ))
                .await
        }
    };
    let Some(info) = extract_jsdelivr_package(&html) else {
        return ctx
            .reply(format!(
                "❌ *TIDAK DITEMUKAN*\n\n> Package \"{pkg}\" tidak ditemukan"
            ))
            .await;
    };
    let mut text = String::from("📦 *NPM PACKAGE*\n\n");
    text += &format!("1. *{}*\n", info.name);
    if !info.version.is_empty() {
        text += &format!("> 📌 v{}\n", info.version);
    }
    if !info.description.is_empty() {
        text += &format!("> 📝 {}\n", truncate_chars(&info.description, 160));
    }
    text += &format!("> 🔗 https://www.npmjs.com/package/{pkg}\n");
    if !info.license.is_empty() {
        text += &format!("> ⚖️ License: {}\n", info.license);
    }
    if !info.keywords.is_empty() {
        text += &format!("> 🏷️ {}\n", truncate_chars(&info.keywords, 120));
    }
    text += "\n_Sumber: jsDelivr (data package npm)_";
    ctx.reply(text).await
}

/// Link lagu pertama dari halaman hasil pencarian AZLyrics.
fn extract_azlyrics_first(html: &str) -> Option<String> {
    extract_anchors(html)
        .into_iter()
        .map(|(href, _)| href)
        .find(|href| href.contains("azlyrics.com/lyrics/"))
}

/// Judul + lirik dari halaman lagu AZLyrics: lirik ada di <div>
/// sesudah komentar penanda penggunaan, baris dipisah <br>.
fn extract_azlyrics_song(html: &str) -> (String, String, String) {
    let title_tag = between(html, "<title>", "</title>")
        .map(|t| decode_entities(t).trim().to_owned())
        .unwrap_or_default();
    // Format: Artis - Lirik lagu "Judul" | Lyrics at AZLyrics.com
    // atau: Artis - "Judul" | Lyrics at AZLyrics.com
    let (artist, title) = match title_tag.split_once(" - ") {
        Some((a, rest)) => {
            let t = between(rest, "\"", "\"").unwrap_or(rest).to_owned();
            (a.trim().to_owned(), t)
        }
        None => (String::new(), title_tag.clone()),
    };
    let lyrics = html
        .find("Usage of azlyrics")
        .and_then(|pos| html[pos..].find("-->").map(|e| &html[pos + e + 3..]))
        .and_then(|after| between(after, "<div>", "</div>"))
        .map(html_to_text)
        .unwrap_or_default();
    (artist, title, lyrics)
}

/// Fallback lyrics.com: hasil pencarian memuat cuplikan lirik di
/// <pre class="lyric-body" onclick="location.href='.../Artist/Title'">
fn extract_lyricscom_snippet(html: &str, query: &str) -> Option<(String, String, String)> {
    let tokens: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .filter(|t| t.len() > 2)
        .map(str::to_owned)
        .collect();
    let mut best: Option<(usize, String, String, String)> = None;
    for chunk in html.split("<pre class=\"lyric-body\"").skip(1) {
        let Some(href) = between(chunk, "location.href='", "'") else {
            continue;
        };
        let Some(body) = between(chunk, ">", "</pre>") else {
            continue;
        };
        let lyrics = html_to_text(body);
        if lyrics.chars().count() < 80 {
            continue;
        }
        // href: https://www.lyrics.com/lyric/123/Artist+Name/Title
        let parts: Vec<&str> = href.trim_end_matches('/').split('/').collect();
        let (artist, title) = if parts.len() >= 2 {
            (
                parts[parts.len() - 2].replace('+', " "),
                parts[parts.len() - 1].replace('+', " "),
            )
        } else {
            (String::new(), String::new())
        };
        let hay = format!("{} {}", artist.to_lowercase(), title.to_lowercase());
        let score = tokens.iter().filter(|t| hay.contains(t.as_str())).count();
        if best.as_ref().is_none_or(|(s, ..)| score > *s) {
            best = Some((score, artist, title, lyrics));
        }
    }
    best.map(|(_, a, t, l)| (a, t, l))
}

/// `.lirik <judul [artis]>`: scrape AZLyrics (pencarian + halaman
/// lagu); bila subdomain pencariannya tidak terjangkau, fallback ke
/// cuplikan lirik lyrics.com.
async fn lirik(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim().to_owned();
    if query.is_empty() {
        return ctx
            .reply(format!(
                "Hai kak! ✨ Lupa masukin judul lagunya ya? 😅\n\nCoba ketik: *{}lirik sempurna andra and the backbone* 🎶",
                pfx(ctx)
            ))
            .await;
    }
    // Jalur utama: AZLyrics.
    let search_url = format!(
        "https://search.azlyrics.com/search.php?q={}",
        url_encode(&query)
    );
    if let Ok(html) = get_html(&search_url).await {
        if let Some(song_url) = extract_azlyrics_first(&html) {
            if let Ok(song_html) = get_html(&song_url).await {
                let (artist, title, lyrics) = extract_azlyrics_song(&song_html);
                if !lyrics.trim().is_empty() {
                    return ctx
                        .reply(format!(
                            "🎵 *Judul:* {}\n🎤 *Artis:* {}\n\n{}\n\n_Sumber: AZLyrics_",
                            if title.is_empty() { query.as_str() } else { &title },
                            if artist.is_empty() { "Tidak diketahui" } else { &artist },
                            truncate_chars(lyrics.trim(), 6000)
                        ))
                        .await;
                }
            }
        }
    }
    // Fallback: cuplikan lyrics.com.
    let url = format!(
        "https://www.lyrics.com/serp.php?st={}&qtype=1",
        url_encode(&query)
    );
    if let Ok(html) = get_html(&url).await {
        if let Some((artist, title, lyrics)) = extract_lyricscom_snippet(&html, &query) {
            return ctx
                .reply(format!(
                    "🎵 *Judul:* {}\n🎤 *Artis:* {}\n\n{}\n\n_Sumber: Lyrics.com_",
                    if title.is_empty() { query.as_str() } else { &title },
                    if artist.is_empty() { "Tidak diketahui" } else { &artist },
                    truncate_chars(lyrics.trim(), 6000)
                ))
                .await;
        }
    }
    ctx.reply(format!(
        "Waduh, maaf kak 🥺 lirik lagu *{query}* nggak ketemu. Coba kata kunci yang lebih spesifik ya!"
    ))
    .await
}

/// Peringkat ukuran gambar Pinterest (kecil = lebih disukai).
/// Ukuran mungil (236x ke bawah) tidak dipakai sama sekali.
fn pin_size_rank(size: &str) -> Option<u8> {
    match size {
        "originals" => Some(0),
        "736x" => Some(1),
        "564x" => Some(2),
        "474x" => Some(3),
        _ => None,
    }
}

/// Ekstrak URL gambar pin dari halaman pencarian Pinterest.
/// Semua ukuran i.pinimg.com dikenali; gambar yang sama (path
/// sama, ukuran beda) didedupe dan diambil ukuran terbaiknya
/// (originals > 736x > 564x > 474x), urutan kemunculan pertama
/// dipertahankan.
fn extract_pin_images(html: &str) -> Vec<String> {
    // (path, rank terbaik, url terbaik) sesuai urutan pertama muncul.
    let mut found: Vec<(String, u8, String)> = Vec::new();
    for part in html.split("https://i.pinimg.com/").skip(1) {
        let Some((size, rest)) = part.split_once('/') else {
            continue;
        };
        let Some(rank) = pin_size_rank(size) else {
            continue;
        };
        let path: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || "/._-".contains(*c))
            .collect();
        let lower = path.to_lowercase();
        if !(lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".png")
            || lower.ends_with(".webp"))
        {
            continue;
        }
        let url = format!("https://i.pinimg.com/{size}/{path}");
        match found.iter_mut().find(|(p, _, _)| *p == path) {
            Some(entry) => {
                if rank < entry.1 {
                    entry.1 = rank;
                    entry.2 = url;
                }
            }
            None => found.push((path, rank, url)),
        }
        if found.len() >= 60 {
            break;
        }
    }
    found.into_iter().map(|(_, _, url)| url).collect()
}

/// Parse argumen `.pin <query> [jumlah]`: angka 1-10 di akhir
/// jadi jumlah gambar album (default 10); angka lain (mis.
/// tahun) tetap bagian query.
fn parse_pin_args(text: &str) -> (String, usize) {
    let text = text.trim();
    if let Some((head, tail)) = text.rsplit_once(char::is_whitespace) {
        if let Ok(n) = tail.trim().parse::<usize>() {
            if (1..=10).contains(&n) && !head.trim().is_empty() {
                return (head.trim().to_owned(), n);
            }
        }
    }
    (text.to_owned(), 10)
}

/// Unduh satu gambar Pinterest (maks 8 MiB). Bila versi
/// originals gagal/kegedean, coba turun ke 736x.
async fn download_pin_image(url: &str) -> Option<Vec<u8>> {
    async fn fetch(url: &str) -> Option<Vec<u8>> {
        let client = http_client().ok()?;
        let resp = client.get(url).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        if resp.content_length().is_some_and(|n| n > 8 * 1024 * 1024) {
            return None;
        }
        let bytes = resp.bytes().await.ok()?;
        if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
            return None;
        }
        Some(bytes.to_vec())
    }
    if let Some(bytes) = fetch(url).await {
        return Some(bytes);
    }
    if url.contains("/originals/") {
        return fetch(&url.replace("/originals/", "/736x/")).await;
    }
    None
}

/// `.pin <query> [jumlah]` (alias pinterest): album sampai 10
/// gambar Pinterest. `.pin2 <query>` (alias pinterest2): satu
/// gambar acak. Scrape HTML pencarian (UA mobile supaya
/// Pinterest mengirim SSR berisi URL gambar).
async fn pin(ctx: &Ctx) -> anyhow::Result<()> {
    let single = matches!(ctx.command.as_str(), "pin2" | "pinterest2");
    let (query, count) = if single {
        (ctx.text.trim().to_owned(), 1)
    } else {
        parse_pin_args(&ctx.text)
    };
    if query.is_empty() {
        return ctx
            .reply(format!(
                "❌ Masukkan kata kunci pencarian.\n\nContoh: `{}pin kucing` (album) atau `{}pin2 kucing` (satu gambar)",
                pfx(ctx),
                pfx(ctx)
            ))
            .await;
    }
    let url = format!(
        "https://id.pinterest.com/search/pins/?q={}",
        url_encode(&query)
    );
    let html = match get_html_ua(&url, MOBILE_UA).await {
        Ok(h) => h,
        Err(e) => {
            return ctx
                .reply(format!(
                    "❌ Gagal mengambil gambar dari Pinterest.\n> {e}\n> Coba lagi nanti ya."
                ))
                .await
        }
    };
    let results = extract_pin_images(&html);
    if results.is_empty() {
        return ctx
            .reply(format!(
                "❌ Waduh, pencarian untuk *{query}* tidak ditemukan. Coba kata kunci lain."
            ))
            .await;
    }
    if single {
        let idx = Rng::seeded().below(results.len());
        let image_url = &results[idx];
        let caption = format!(
            "📸 *PINTEREST SEARCH*\n\n> Pencarian: *{query}*\n> Sumber: Pinterest\n\n> 🔁 Gambar lain: `{}pin2 {query}`",
            pfx(ctx)
        );
        if send_image_url(ctx, image_url, &caption).await {
            return Ok(());
        }
        return ctx.reply(format!("{caption}\n\n🔗 {image_url}")).await;
    }
    // Album: gambar teratas sesuai urutan hasil, unduh paralel,
    // yang gagal dilewati, urutan dipertahankan.
    let chosen: Vec<String> = results.into_iter().take(count).collect();
    let mut set = tokio::task::JoinSet::new();
    for (i, image_url) in chosen.iter().enumerate() {
        let image_url = image_url.clone();
        set.spawn(async move { (i, download_pin_image(&image_url).await) });
    }
    let mut slots: Vec<Option<Vec<u8>>> = (0..chosen.len()).map(|_| None).collect();
    while let Some(joined) = set.join_next().await {
        if let Ok((i, bytes)) = joined {
            slots[i] = bytes;
        }
    }
    let items: Vec<crate::lib::setup::AlbumItem> = slots
        .into_iter()
        .flatten()
        .map(crate::lib::setup::AlbumItem::Image)
        .collect();
    if items.is_empty() {
        let links = chosen
            .iter()
            .map(|u| format!("🔗 {u}"))
            .collect::<Vec<_>>()
            .join("\n");
        return ctx
            .reply(format!(
                "📸 *PINTEREST SEARCH*\n\n> Pencarian: *{query}*\n> Sumber: Pinterest\n\n{links}"
            ))
            .await;
    }
    let caption = format!(
        "📸 *PINTEREST SEARCH*\n\n> Pencarian: *{query}*\n> Jumlah: {} gambar\n> Sumber: Pinterest\n\n> 🔁 Satu gambar acak: `{}pin2 {query}`",
        items.len(),
        pfx(ctx)
    );
    // send_album menangani <2 item sebagai kiriman tunggal.
    crate::lib::setup::send_album(&ctx.m.client, &ctx.m.chat, items, Some(&caption)).await
}

struct BaInfo {
    name: String,
    bio: String,
    fields: Vec<(String, String)>,
    image: String,
}

/// Ekstrak info karakter dari halaman wiki (MediaWiki / Fandom):
/// <h1>, paragraf pembuka, baris infobox <th>/<td> dan portable
/// infobox pi-data, gambar og:image.
fn extract_wiki_character(html: &str) -> Option<BaInfo> {
    let name = between(html, "<h1", "</h1>")
        .map(|h| {
            let body = h.split_once('>').map(|(_, b)| b).unwrap_or(h);
            html_to_text(body).replace('\n', " ")
        })
        .unwrap_or_default();
    if name.is_empty() || name.to_lowercase().contains("just a moment") {
        return None;
    }
    // Paragraf pembuka: <p> panjang pertama di konten utama.
    let content = html
        .split("mw-parser-output")
        .nth(1)
        .unwrap_or(html);
    let mut bio = String::new();
    for chunk in content.split("<p").skip(1).take(12) {
        let Some(gt) = chunk.find('>') else { continue };
        let body = &chunk[gt + 1..];
        let end = body.find("</p>").unwrap_or(body.len());
        let text = html_to_text(&body[..end]).replace('\n', " ");
        if text.chars().count() >= 80 {
            bio = text;
            break;
        }
    }
    // Infobox klasik: <tr><th>Label</th><td>Nilai</td></tr>
    let mut fields: Vec<(String, String)> = Vec::new();
    for row in extract_table_rows(html) {
        if row.len() == 2 {
            let (label, value) = (row[0].trim().to_owned(), row[1].trim().to_owned());
            if !label.is_empty()
                && !value.is_empty()
                && label.chars().count() <= 30
                && value.chars().count() <= 120
                && !fields.iter().any(|(l, _)| *l == label)
            {
                fields.push((label, value));
            }
        }
        if fields.len() >= 14 {
            break;
        }
    }
    // Portable infobox (Fandom): pi-data-label / pi-data-value.
    if fields.is_empty() {
        for chunk in html.split("pi-data-label").skip(1) {
            let label = between(chunk, ">", "<")
                .map(|s| decode_entities(s).trim().to_owned())
                .unwrap_or_default();
            let value = between(chunk, "pi-data-value", "</div>")
                .and_then(|v| v.split_once('>').map(|(_, b)| b))
                .map(|v| html_to_text(v).replace('\n', " "))
                .unwrap_or_default();
            if !label.is_empty() && !value.is_empty() && value.chars().count() <= 120 {
                fields.push((label, value.trim().to_owned()));
            }
            if fields.len() >= 14 {
                break;
            }
        }
    }
    let image = meta_content(html, "og:image");
    if bio.is_empty() && fields.is_empty() {
        return None;
    }
    Some(BaInfo {
        name,
        bio,
        fields,
        image,
    })
}

/// `.bluearchive-char <nama>`: info karakter Blue Archive dengan
/// men-scrape halaman wiki (bluearchive.wiki.gg, fallback Fandom).
/// Keduanya kadang memblokir IP datacenter; error disampaikan apa
/// adanya.
async fn bluearchive_char(ctx: &Ctx) -> anyhow::Result<()> {
    let name = ctx.text.trim().to_owned();
    if name.is_empty() {
        return ctx
            .reply(format!(
                "🎮 *BLUE ARCHIVE CHARACTER*\n\n> Lihat info character Blue Archive\n\n> *Contoh:*\n> {p}bluearchive-char shiroko\n> {p}bachar hoshino",
                p = pfx(ctx)
            ))
            .await;
    }
    // Slug wiki: tiap kata Title Case, dipisah underscore.
    let slug = name
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => {
                    first.to_uppercase().collect::<String>()
                        + &chars.as_str().to_lowercase()
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("_");
    let mut found: Option<(BaInfo, &str)> = None;
    let mut last_err = String::new();
    for (base, source) in [
        ("https://bluearchive.wiki.gg/wiki/", "bluearchive.wiki.gg"),
        ("https://blue-archive.fandom.com/wiki/", "blue-archive.fandom.com"),
    ] {
        match get_html(&format!("{base}{slug}")).await {
            Ok(html) => {
                if let Some(info) = extract_wiki_character(&html) {
                    found = Some((info, source));
                    break;
                }
                last_err = format!("halaman {source} tidak terbaca");
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let Some((info, source)) = found else {
        return ctx
            .reply(format!(
                "❌ Character \"{name}\" tidak ditemukan atau wiki sedang memblokir bot.\n> {last_err}\n> Coba nama persisnya, mis. `{}bachar shiroko`.",
                pfx(ctx)
            ))
            .await;
    };
    let mut caption = format!("🎮 *{}*\n\n", info.name.to_uppercase());
    if !info.bio.is_empty() {
        caption += &format!("> {}\n\n", truncate_chars(&info.bio, 300));
    }
    if !info.fields.is_empty() {
        caption += "—–·「 📋 *PROFILE* 」\n";
        for (label, value) in info.fields.iter().take(12) {
            caption += &format!("   ✧ {label}: *{value}*\n");
        }
        caption += "\n";
    }
    caption += &format!("_Sumber: {source}_");
    if info.image.starts_with("https://")
        && send_image_url(ctx, &info.image, &caption).await
    {
        return Ok(());
    }
    ctx.reply(caption.trim_end().to_owned()).await
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for text in ["Halo Dunia", "Renzy 🐤", "", "a", "ab", "abc"] {
            assert_eq!(base64_decode(&base64_encode(text)), text);
        }
        assert_eq!(base64_encode("Halo"), "SGFsbw==");
        assert_eq!(base64_decode("SGFsbw=="), "Halo");
        // Longgar: whitespace dan karakter asing dibuang.
        assert_eq!(base64_decode("SGFs bw==\n"), "Halo");
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(hex_encode("Halo"), "48616c6f");
        assert_eq!(hex_decode("48616c6f").as_deref(), Some("Halo"));
        assert_eq!(hex_decode("48616c6"), None);
        assert_eq!(hex_decode("zzzz"), None);
    }

    #[test]
    fn kalkulator_precedence_and_power() {
        assert_eq!(eval_expr("(25 * 4) + 150 / 3").unwrap(), 150.0);
        assert_eq!(eval_expr("2 + 3 * 4").unwrap(), 14.0);
        assert_eq!(eval_expr("2^3^2").unwrap(), 512.0);
        assert_eq!(eval_expr("-5 + 10").unwrap(), 5.0);
        assert_eq!(eval_expr("10 % 3").unwrap(), 1.0);
        assert!(eval_expr("1 +").is_err());
        assert!(eval_expr("(1 + 2").is_err());
        assert!(eval_expr("1 / 0").is_err());
        assert!(eval_expr("abc").is_err());
        // Anti stack-overflow: kurung/unary sangat dalam ditolak.
        assert!(eval_expr(&"(".repeat(5000)).is_err());
        assert!(eval_expr(&"-".repeat(5000)).is_err());
        assert!(eval_expr(&"1+".repeat(500)).is_err());
        assert_eq!(format_number(150.0), "150");
        assert_eq!(format_number(3.5), "3.5");
    }

    #[test]
    fn passgen_length_and_charset() {
        let mut rng = Rng(0x1234_5678_9ABC_DEF1);
        for len in [8usize, 16, 64] {
            let pw = gen_password(&mut rng, len);
            assert_eq!(pw.chars().count(), len);
            assert!(pw.bytes().all(|b| PASSGEN_CHARSET.contains(&b)));
            assert!(pw.bytes().any(|b| b.is_ascii_uppercase()));
            assert!(pw.bytes().any(|b| b.is_ascii_lowercase()));
            assert!(pw.bytes().any(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn asmaulhusna_count_99() {
        assert_eq!(ASMAUL_HUSNA.len(), 99);
        assert_eq!(ASMAUL_HUSNA[0].0, "Ar-Rahman");
        assert_eq!(ASMAUL_HUSNA[98].0, "As-Sabur");
        assert!(!DOA_LIST.is_empty());
        assert!(FONTS.iter().all(|(_, map)| map.len() == 52));
    }

    #[test]
    fn wr_needed_math() {
        // Sudah di atas target.
        assert_eq!(wr_wins_needed(100.0, 60.0, 50.0), Some(0.0));
        // 100 match, 50% -> target 60%: (50+x)/(100+x)=0.6 => x=25.
        assert_eq!(wr_wins_needed(100.0, 50.0, 60.0), Some(25.0));
        // Target 100% mustahil.
        assert_eq!(wr_wins_needed(100.0, 50.0, 100.0), None);
    }

    #[test]
    fn surah_query_parsing() {
        assert_eq!(parse_surah_query("2:255"), ("2".into(), Some((255, 255))));
        assert_eq!(
            parse_surah_query("al mulk 1-3"),
            ("al mulk".into(), Some((1, 3)))
        );
        assert_eq!(parse_surah_query("36"), ("36".into(), None));
        assert_eq!(
            parse_surah_query("al fatihah"),
            ("al fatihah".into(), None)
        );
    }

    #[test]
    fn rss_parsing() {
        let xml = r#"<rss><channel><item><title>Judul &amp; Satu</title><link>https://x/1</link><pubDate>Sen, 1 Jan</pubDate><description><![CDATA[<p>Isi</p>]]></description></item><item><title>Judul 2</title><link>https://x/2</link></item></channel></rss>"#;
        let items = parse_rss(xml);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Judul & Satu");
        assert_eq!(items[0].link, "https://x/1");
        assert_eq!(items[0].description, "Isi");
    }

    #[test]
    fn styleteks_apply() {
        let (_, map) = FONTS.iter().find(|(name, _)| *name == "Bold").unwrap();
        assert_eq!(apply_style("Halo", map), "𝐇𝐚𝐥𝐨");
        assert_eq!(thousands(1_234_567), "1.234.567");
        assert_eq!(format_id(1234.5, 2), "1.234,5");
    }

    #[test]
    fn embedded_local_data() {
        assert_eq!(NIAT_SHOLAT.len(), 5);
        assert!(NIAT_SHOLAT.iter().all(|n| !n.1.is_empty() && !n.2.is_empty() && !n.3.is_empty()));
        assert_eq!(ASMAUL_HUSNA.len(), 99);
        // 17 libur nasional + 8 cuti bersama 2026.
        assert_eq!(HARI_LIBUR_2026.len(), 25);
        assert_eq!(HARI_LIBUR_2026.iter().filter(|h| h.3).count(), 8);
        assert!(HARI_LIBUR_2026.windows(2).all(|w| (w[0].0, w[0].1) <= (w[1].0, w[1].1)));
    }

    #[test]
    fn civil_date_roundtrip() {
        assert_eq!(civil_from_days(days_from_civil(2026, 12, 20)), (2026, 12, 20));
        assert_eq!(civil_from_days(days_from_civil(1970, 1, 1)), (1970, 1, 1));
        assert_eq!(days_from_civil(2026, 12, 25) - days_from_civil(2026, 12, 20), 5);
    }

    #[test]
    fn equran_extractor() {
        let html = r#"<h1 class="x">Al-Fatihah</h1><div>SURAT 001 / 114 Al-Fatihah Pembukaan · 2 ayat · Mekah</div>
        <div id="ayat-1"><article aria-label="Al-Fatihah ayat 1"><p lang="ar" dir="rtl" class="font-arabic">بِسْمِ اللّٰهِ</p><p class="text-[15px] italic">Bismillāh(i).</p><p class="max-w-3xl text-[16px]">Dengan nama Allah.</p></article></div>
        <div id="ayat-2"><article><p lang="ar">اَلْحَمْدُ لِلّٰهِ</p><p class="italic">Al-ḥamdu lillāh(i).</p><p class="max-w-3xl">Segala puji bagi Allah.</p></article></div>"#;
        let ayat = extract_equran_ayat(html);
        assert_eq!(ayat.len(), 2);
        assert_eq!(ayat[0].latin, "Bismillāh(i).");
        assert_eq!(ayat[1].arti, "Segala puji bagi Allah.");
        assert!(!ayat[0].arab.is_empty());
        assert_eq!(extract_equran_name(html), "Al-Fatihah");
    }

    #[test]
    fn kurs_extractor() {
        let html = r#"<table><tr><td>USD ↑</td><td>18.355,76 (+ 30,84 )</td><td>18.540,24</td><td>18.448,00 ( +31,00 )</td><td>18.425,90</td></tr>
        <tr><td>JPY ↑</td><td>113,17</td><td>114,34</td><td>113,76</td><td>113,91</td></tr></table>"#;
        let table = extract_kurs_table(html);
        assert_eq!(table.len(), 2);
        assert_eq!(table[0], ("USD".into(), 18448.0));
        assert_eq!(parse_id_number("1.234,56"), Some(1234.56));
    }

    #[test]
    fn bmkg_extractor() {
        let html = r#"<div><p>Waktu Gempa: 20 Desember 2026 10:00 WIB</p><p>Magnitude: 5.2</p>
        <p>Kedalaman: 10 km</p><p>Koordinat: 1.5 LS - 100.2 BT</p>
        <p>Lokasi: 50 km BaratDaya KOTA-X</p><p>Potensi: Tidak berpotensi tsunami</p>
        <img src="https://www.bmkg.go.id/shakemap_20261220.jpg"></div>"#;
        let g = extract_bmkg_gempa(html);
        assert_eq!(g.magnitude, "5.2");
        assert_eq!(g.kedalaman, "10 km");
        assert!(g.lokasi.contains("BaratDaya"));
        assert!(g.potensi.contains("tsunami"));
        assert!(g.shakemap.ends_with("shakemap_20261220.jpg"));
    }

    #[test]
    fn mui_and_pin_extractors() {
        let html = r#"<a href="https://mui.or.id/baca/bimbingan/bolehkah-puasa-sunnah">Bimbingan Bolehkah Puasa Sunnah pada Hari Jumat?</a>
        <a href="https://mui.or.id/baca/berita/lainnya">Berita Warisan Kerap Picu Konflik Keluarga Besar</a>"#;
        let articles = extract_mui_articles(html, "puasa");
        assert_eq!(articles.len(), 1);
        assert!(articles[0].1.contains("Puasa"));

        let pin_html = r#"{"a":"https://i.pinimg.com/736x/6c/33/b4/abc.jpg","b":"https://i.pinimg.com/736x/6c/33/b4/abc.jpg","c":"https://i.pinimg.com/236x/aa/bb/cc/dd.jpg"}"#;
        assert_eq!(
            extract_pin_images(pin_html),
            vec!["https://i.pinimg.com/736x/6c/33/b4/abc.jpg".to_owned()]
        );
    }

    #[test]
    fn pin_dedupe_best_size_and_count_parse() {
        // Gambar sama dalam banyak ukuran: ambil yang terbaik,
        // urutan kemunculan pertama dipertahankan, 236x dibuang.
        let html = concat!(
            r#"{"a":"https://i.pinimg.com/236x/aa/bb/cc/satu.jpg","#,
            r#""b":"https://i.pinimg.com/474x/aa/bb/cc/satu.jpg","#,
            r#""c":"https://i.pinimg.com/736x/dd/ee/ff/dua.png","#,
            r#""d":"https://i.pinimg.com/originals/aa/bb/cc/satu.jpg","#,
            r#""e":"https://i.pinimg.com/564x/dd/ee/ff/dua.png","#,
            r#""f":"https://i.pinimg.com/736x/gg/hh/ii/tiga.webp","#,
            r#""g":"https://i.pinimg.com/736x/gg/hh/ii/bukan-gambar.mp4"}"#,
        );
        assert_eq!(
            extract_pin_images(html),
            vec![
                "https://i.pinimg.com/originals/aa/bb/cc/satu.jpg".to_owned(),
                "https://i.pinimg.com/736x/dd/ee/ff/dua.png".to_owned(),
                "https://i.pinimg.com/736x/gg/hh/ii/tiga.webp".to_owned(),
            ]
        );

        assert_eq!(parse_pin_args("kucing"), ("kucing".to_owned(), 10));
        assert_eq!(parse_pin_args("kucing lucu 5"), ("kucing lucu".to_owned(), 5));
        assert_eq!(parse_pin_args("anime 10"), ("anime".to_owned(), 10));
        assert_eq!(parse_pin_args("anime 1"), ("anime".to_owned(), 1));
        // Angka di luar 1-10 tetap bagian query (mis. tahun).
        assert_eq!(parse_pin_args("anime 2024"), ("anime 2024".to_owned(), 10));
        assert_eq!(parse_pin_args("anime 0"), ("anime 0".to_owned(), 10));
        assert_eq!(parse_pin_args("5"), ("5".to_owned(), 10));
    }

    #[test]
    fn npm_lirik_ba_extractors() {
        let html = r#"<h1>axios</h1><p class="package-description">Promise based HTTP client</p>
        <span title="1.22.0">Version <span>1.22.0</span></span> <span>License <span>MIT</span></span>"#;
        let info = extract_jsdelivr_package(html).unwrap();
        assert_eq!(info.name, "axios");
        assert_eq!(info.version, "1.22.0");
        assert_eq!(info.license, "MIT");

        let az = "<title>Andra And The BackBone - Lirik lagu \"Sempurna\" | Lyrics at AZLyrics.com</title><!-- Usage of azlyrics.com content --><div>Kau begitu sempurna<br>\nDimataku kau begitu indah<br></div>";
        let (artist, title, lyrics) = extract_azlyrics_song(az);
        assert_eq!(artist, "Andra And The BackBone");
        assert_eq!(title, "Sempurna");
        assert!(lyrics.contains("Kau begitu sempurna"));

        let lc = r#"<pre class="lyric-body" onclick="location.href='https://www.lyrics.com/lyric/1/Andra/Sempurna';">Kau begitu sempurna dimataku kau begitu indah kau membuat diriku akan selalu memujimu di setiap langkahku</pre>"#;
        let (artist, title, _) = extract_lyricscom_snippet(lc, "sempurna andra").unwrap();
        assert_eq!((artist.as_str(), title.as_str()), ("Andra", "Sempurna"));

        let wiki = r#"<html><head><meta property="og:image" content="https://img.example/shiroko.png"></head>
        <body><h1 id="firstHeading">Shiroko</h1><div class="mw-parser-output">
        <table><tr><th>School</th><td>Abydos</td></tr><tr><th>Club</th><td>Countermeasures Committee</td></tr></table>
        <p>Sunaookami Shiroko is a student at Abydos High School who serves as the field captain of the Countermeasures Committee.</p>
        </div></body></html>"#;
        let ba = extract_wiki_character(wiki).unwrap();
        assert_eq!(ba.name, "Shiroko");
        assert!(ba.bio.contains("Abydos"));
        assert!(ba.fields.iter().any(|(l, v)| l == "School" && v == "Abydos"));
        assert!(ba.image.ends_with("shiroko.png"));
    }

    #[test]
    fn html_helpers() {
        assert_eq!(url_encode("puasa sunnah&x"), "puasa+sunnah%26x");
        assert_eq!(html_to_text("<p>Halo<br><b>Dunia</b> &amp; kawan</p>"), "Halo\nDunia & kawan");
        assert_eq!(between("a[b]c", "[", "]"), Some("b"));
    }
}
