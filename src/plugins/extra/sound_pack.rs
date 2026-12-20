//! Stiker suara (order Renzy 2026-12-20 "gas tambah fitur stiker
//! suara"): sound effect meme dikirim sebagai voice note (PTT).
//!
//! - `.stikersuara <query> [nomor]` — scrape pencarian MyInstants
//!   (myinstants.com, halaman publik tanpa key), unduh mp3 hasil
//!   teratas (atau hasil ke-nomor), kirim sebagai voice note.
//! - `.stikersuara` tanpa argumen — daftar suara populer kurasi,
//!   tinggal ketik ulang perintahnya.
//! - Reply audio/video + `.stikersuara` — media sendiri dijadikan
//!   voice note (logika sama dengan .tovn).
//!
//! Semua unduhan lewat scrape::download_bytes (validasi SSRF +
//! cap ukuran + redirect revalidate).

use crate::lib::handle::Ctx;
use crate::lib::{scrape, setup};

pub const COMMANDS: &[&str] = &["stikersuara", "sound", "sfx", "suara"];

const MAX_SOUND: usize = 5 * 1024 * 1024;
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";

const POPULAR: &[(&str, &str)] = &[
    ("bruh", "Bruh"),
    ("vine boom", "Vine Boom"),
    ("fbi open up", "FBI Open Up"),
    ("emotional damage", "Emotional Damage"),
    ("among us", "Among Us"),
    ("sigma", "Sigma"),
    ("rizz", "Rizz"),
    ("tung tung sahur", "Tung Tung Sahur"),
    ("mewing", "Mewing"),
    ("sad trombone", "Sad Trombone"),
    ("dun dun dun", "Dun Dun Dun"),
    ("oh my god", "Oh My God"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct SoundHit {
    pub title: String,
    pub mp3_url: String,
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if !COMMANDS.contains(&ctx.command.as_str()) {
        return Ok(false);
    }
    stiker_suara(ctx).await?;
    Ok(true)
}

/// Pisah query dan nomor pilihan di akhir: "bruh 2" -> ("bruh", 2).
/// Nomor hanya 1..=5 dan query harus tersisa.
pub fn parse_query(args: &[String]) -> (String, usize) {
    if args.len() >= 2 {
        if let Ok(n) = args[args.len() - 1].parse::<usize>() {
            if (1..=5).contains(&n) {
                return (args[..args.len() - 1].join(" "), n);
            }
        }
    }
    (args.join(" "), 1)
}

/// Parse halaman pencarian MyInstants: tiap hasil berbentuk
/// `onclick="play('/media/sounds/x.mp3', ...)"` diikuti
/// `<a ... class="instant-link ...">Judul</a>`.
pub fn parse_myinstants(html: &str) -> Vec<SoundHit> {
    let mut hits = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("play('/media/sounds/") {
        let after = &rest[pos + "play('".len()..];
        let Some(end) = after.find('\'') else { break };
        let path = &after[..end];
        if !path.ends_with(".mp3") {
            rest = &after[end..];
            continue;
        }
        // Judul dari instant-link berikutnya setelah tombol play.
        let tail = &after[end..];
        let title = tail
            .find("instant-link")
            .and_then(|p| tail[p..].find('>').map(|g| &tail[p + g + 1..]))
            .and_then(|t| t.find("</a>").map(|e| decode_entities(t[..e].trim())));
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            let url = format!("https://www.myinstants.com{path}");
            if !hits.iter().any(|h: &SoundHit| h.mp3_url == url) {
                hits.push(SoundHit { title, mp3_url: url });
            }
        }
        rest = tail;
    }
    hits
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

pub async fn search_myinstants(query: &str) -> anyhow::Result<Vec<SoundHit>> {
    let url = format!(
        "https://www.myinstants.com/en/search/?name={}",
        urlencoding(query)
    );
    let client = scrape::http_client(20)?;
    let resp = client
        .get(&url)
        .header("User-Agent", BROWSER_UA)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("MyInstants tidak bisa dihubungi: {e}"))?;
    if !resp.status().is_success() {
        anyhow::bail!(
            "MyInstants menolak pencarian (HTTP {}), coba lagi nanti.",
            resp.status().as_u16()
        );
    }
    let html = resp.text().await?;
    Ok(parse_myinstants(&html))
}

fn urlencoding(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

async fn stiker_suara(ctx: &Ctx) -> anyhow::Result<()> {
    // Reply audio/video: jadikan voice note dari media sendiri.
    if let Some(q) = &ctx.m.quoted {
        let mime = setup::media_mimetype(&q.message);
        if mime.starts_with("audio/") || mime.starts_with("video/") {
            let bytes = setup::download_media(ctx.client(), &q.message)
                .await
                .map_err(|e| anyhow::anyhow!("gagal mengunduh media: {e}"))?;
            if bytes.len() > 64 * 1024 * 1024 {
                anyhow::bail!("media melebihi 64 MB");
            }
            return setup::send_audio(ctx.client(), ctx.chat(), bytes, true).await;
        }
    }

    let (query, pick) = parse_query(&ctx.args);
    if query.trim().is_empty() {
        let mut text = String::from(
            "🔊 *STIKER SUARA*\n\nKetik `.stikersuara <nama suara>`, contoh:\n",
        );
        for (q, label) in POPULAR {
            text.push_str(&format!("• `.stikersuara {q}` — {label}\n"));
        }
        text.push_str(
            "\nPilih hasil lain: `.stikersuara bruh 2`\n\
             Atau reply audio/video dengan `.stikersuara` buat jadiin voice note.",
        );
        return ctx.reply(text).await;
    }

    let _ = ctx.m.react("⏳").await;
    let hits = search_myinstants(&query).await?;
    if hits.is_empty() {
        anyhow::bail!("Suara \"{query}\" tidak ditemukan di MyInstants. Coba kata lain.");
    }
    let idx = pick.min(hits.len()) - 1;
    let hit = &hits[idx];
    let bytes = scrape::download_bytes(&hit.mp3_url, MAX_SOUND).await?;
    setup::send_audio(ctx.client(), ctx.chat(), bytes, true).await?;

    // Voice note tidak punya caption; judul + alternatif via teks.
    let mut text = format!("🔊 *{}*", hit.title);
    let alts: Vec<String> = hits
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != idx)
        .take(4)
        .map(|(i, h)| format!("{}. {} → `.stikersuara {} {}`", i + 1, h.title, query, i + 1))
        .collect();
    if !alts.is_empty() {
        text.push_str("\n\nHasil lain:\n");
        text.push_str(&alts.join("\n"));
    }
    ctx.reply(text).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"
<div class="instant">
<button class="small-button" onclick="play('/media/sounds/movie_1.mp3', 'loader-23010', 'bruh')" title="Play BRUH sound"></button>
<a href="/en/instant/bruh/" class="instant-link link-secondary">BRUH</a>
</div>
<div class="instant">
<button class="small-button" onclick="play('/media/sounds/bruh-sound-effect_WstdzdM.mp3', 'loader-1', 'x')"></button>
<a href="/en/instant/bruh-sound-effect-26614/" class="instant-link link-secondary">BRUH sound effect!</a>
</div>
<div class="instant">
<button class="small-button" onclick="play('/media/sounds/movie_1.mp3', 'loader-2', 'dup')"></button>
<a href="/en/instant/bruh2/" class="instant-link link-secondary">Duplikat</a>
</div>
<div class="instant">
<button class="small-button" onclick="play('/media/sounds/tom &amp; jerry.mp3', 'loader-3', 'x')"></button>
<a href="/en/instant/tj/" class="instant-link link-secondary">Tom &amp; Jerry</a>
</div>"#;

    #[test]
    fn parse_fixture() {
        let hits = parse_myinstants(FIXTURE);
        assert_eq!(hits.len(), 3, "duplikat mp3 dibuang: {hits:?}");
        assert_eq!(hits[0].title, "BRUH");
        assert_eq!(
            hits[0].mp3_url,
            "https://www.myinstants.com/media/sounds/movie_1.mp3"
        );
        assert_eq!(hits[1].title, "BRUH sound effect!");
        assert_eq!(hits[2].title, "Tom & Jerry");
    }

    #[test]
    fn parse_kosong() {
        assert!(parse_myinstants("<html>tidak ada</html>").is_empty());
    }

    #[test]
    fn query_dan_nomor() {
        let a = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(parse_query(&a("bruh")), ("bruh".into(), 1));
        assert_eq!(parse_query(&a("bruh 2")), ("bruh".into(), 2));
        assert_eq!(parse_query(&a("vine boom 3")), ("vine boom".into(), 3));
        // Angka di luar 1..=5 bukan nomor pilihan.
        assert_eq!(parse_query(&a("top 10")), ("top 10".into(), 1));
        assert_eq!(parse_query(&a("")), ("".into(), 1));
    }
}

/// Ambil mp3 suara teratas MyInstants buat query (dipakai .sa).
pub async fn fetch_sound(query: &str) -> anyhow::Result<(String, Vec<u8>)> {
    let hits = search_myinstants(query).await?;
    let hit = hits
        .first()
        .ok_or_else(|| anyhow::anyhow!("Suara \"{query}\" tidak ditemukan di MyInstants."))?;
    let bytes = scrape::download_bytes(&hit.mp3_url, MAX_SOUND).await?;
    Ok((hit.title.clone(), bytes))
}
