//! .ig/.igdl/.instagramdl — Instagram publik tanpa login, berlapis:
//! 1. oginstagram (semua slide carousel dari daftar offload di
//!    halamannya, dikirim sebagai album), 2. mirror InstaFix
//!    (ee/uuinstagram), 3. yt-dlp subprocess (carousel juga).
//!
//! Halaman embed instagram.com TIDAK dipakai lagi: isinya sekarang
//! app shell JS tanpa video_url/display_url sama sekali
//! (terverifikasi live 2026-12-20: 622 KB HTML, nol URL media) —
//! itu sebab .ig selalu gagal. oginstagram terverifikasi live hari
//! yang sama mengembalikan MP4 asli (magic ftyp) untuk reel publik.
//! Mirror InstaFix kadang me-redirect video ke cover JPG, jadi
//! hasil unduhan selalu dicek magic byte-nya; yang tidak cocok
//! dianggap gagal dan lanjut ke lapisan berikutnya, bukan dikirim
//! sebagai video palsu.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::lib::handle::Ctx;
use crate::lib::{scrape, setup};

const MAX_BYTES: usize = 64 * 1024 * 1024;
/// Carousel Instagram maks 20 slide; album WhatsApp maks 30 item
/// (send_album memecah selebihnya), jadi 20 aman dalam satu album.
const MAX_SLIDES: usize = 20;
/// Batas total byte satu album agar carousel video besar tidak
/// menghabiskan RAM bot; slide yang melewati sisa batas dilewati
/// dan dicatat, slide lain tetap terkirim.
const MAX_ALBUM_BYTES: usize = 128 * 1024 * 1024;
const DISCORD_UA: &str =
    "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)";
/// Layanan embed-fixer publik (tanpa API key), urutan = keandalan
/// terverifikasi 2026-12-20. ddinstagram/vxinstagram sudah mati.
const FIXERS: &[&str] = &["oginstagram.com", "eeinstagram.com", "uuinstagram.com"];

/// Target IG dari teks: (jenis, shortcode). Jenis dinormalisasi ke
/// "reel" atau "p" (tv ikut "p"). Host harus instagram.com /
/// subdomainnya / instagr.am / domain fixer yang dikenal — bukan
/// sekadar mengandung teks "instagram.com".
pub fn ig_target(text: &str) -> Option<(String, String)> {
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')'));
        let lower = token.to_lowercase();
        let rest = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
            .unwrap_or(&lower);
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let host = &rest[..host_end];
        let host_ok = host == "instagram.com"
            || host.ends_with(".instagram.com")
            || host == "instagr.am"
            || FIXERS.contains(&host);
        if !host_ok {
            continue;
        }
        let path = &rest[host_end..];
        // Shortcode case-sensitive: ambil dari token asli, bukan
        // versi lowercase (offset sama untuk URL ASCII).
        let orig_rest = if token.is_ascii() {
            &token[token.len() - rest.len()..]
        } else {
            rest
        };
        let orig_path = &orig_rest[host_end..];
        for (marker, kind) in [
            ("/reel/", "reel"),
            ("/reels/", "reel"),
            ("/p/", "p"),
            ("/tv/", "p"),
        ] {
            if let Some(pos) = path.find(marker) {
                let code: String = orig_path[pos + marker.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if code.len() >= 5 {
                    return Some((kind.to_string(), code));
                }
            }
        }
    }
    None
}

/// Shortcode saja (kompatibilitas pemanggil lama).
pub fn ig_shortcode(url: &str) -> Option<String> {
    ig_target(url).map(|(_, code)| code)
}

/// Link /share/... dari aplikasi: tokennya bukan shortcode, harus
/// diikuti redirect-nya sampai URL kanonis /reel/<code>/.
fn ig_share_url(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')'));
        let lower = token.to_lowercase();
        let candidate = if lower.starts_with("http") {
            token.to_string()
        } else {
            format!("https://{token}")
        };
        // Host harus persis instagram.com (substring bisa SSRF:
        // http://127.0.0.1/instagram.com/share/).
        if let Ok(u) = reqwest::Url::parse(&candidate) {
            let host_ok = matches!(
                u.host_str(),
                Some("instagram.com") | Some("www.instagram.com")
            );
            if host_ok && u.path().starts_with("/share/") {
                return Some(candidate);
            }
        }
    }
    None
}

fn unescape_url(raw: &str) -> String {
    raw.replace("\\u0026", "&")
        .replace("\\/", "/")
        .replace("&amp;", "&")
        .replace("&#38;", "&")
}

/// Ambil content meta tag (property/name, dua urutan atribut).
fn meta_content(html: &str, key: &str) -> Option<String> {
    for pat in [
        format!("property=\"{key}\" content=\""),
        format!("name=\"{key}\" content=\""),
    ] {
        if let Some(pos) = html.find(&pat) {
            let rest = &html[pos + pat.len()..];
            let end = rest.find('"').unwrap_or(rest.len());
            let url = unescape_url(&rest[..end]);
            if !url.is_empty() {
                return Some(url);
            }
        }
    }
    // Urutan terbalik: content="..." property="key"
    let pat = format!("\" property=\"{key}\"");
    if let Some(pos) = html.find(&pat) {
        if let Some(start) = html[..pos].rfind("content=\"") {
            let url = unescape_url(&html[start + "content=\"".len()..pos]);
            if !url.is_empty() {
                return Some(url);
            }
        }
    }
    None
}

/// Ekstrak URL media dari halaman fixer/embed: og:video /
/// twitter:player:stream dulu, lalu og:image, lalu JSON lama
/// video_url/display_url (termasuk varian ter-escape).
/// URL relatif dilengkapi dengan base fixer-nya.
pub fn extract_media_url(html: &str, base: &str) -> Option<(String, bool)> {
    for (key, is_video) in [
        ("og:video", true),
        ("og:video:secure_url", true),
        ("twitter:player:stream", true),
        ("og:image", false),
        ("twitter:image", false),
    ] {
        if let Some(url) = meta_content(html, key) {
            let url = if let Some(rel) = url.strip_prefix('/') {
                format!("https://{base}/{rel}")
            } else {
                url
            };
            if url.starts_with("http") {
                return Some((url, is_video));
            }
        }
    }
    for (key, is_video) in [
        ("\"video_url\":\"", true),
        ("\\\"video_url\\\":\\\"", true),
        ("\"display_url\":\"", false),
        ("\\\"display_url\\\":\\\"", false),
    ] {
        if let Some(pos) = html.find(key) {
            let rest = &html[pos + key.len()..];
            let end = rest.find('"').unwrap_or(rest.len());
            let url = unescape_url(rest[..end].trim_end_matches('\\'));
            if url.starts_with("http") {
                return Some((url, is_video));
            }
        }
    }
    None
}

/// Semua URL slide carousel dari halaman oginstagram. Selain meta
/// og:image slide pertama, halaman itu memuat daftar item carousel
/// sebagai URL `offload/<code>/<indeks>?v=2&kid=..&exp=..&sig=..`
/// per slide (terverifikasi live 2026-12-27 untuk carousel 10 foto:
/// 10 URL, masing-masing JPEG asli 2025x2700 s/d 3072x4096, bukan
/// thumbnail). Varian `thumbnail=1` di meta dan `avatar` dilewati;
/// hasil urut indeks numerik, dedupe per indeks.
pub fn extract_oginstagram_media_urls(html: &str, code: &str) -> Vec<(u32, String)> {
    // JSON di halaman bisa meng-escape slash dan ampersand.
    let normalized = html.replace("\\/", "/");
    let needle = format!("https://oginstagram.com/offload/{code}/");
    let mut by_index: std::collections::BTreeMap<u32, String> =
        std::collections::BTreeMap::new();
    let mut rest = normalized.as_str();
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos + needle.len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        let tail = &after[digits.len()..];
        let end = tail
            .find(|c| matches!(c, '"' | '\'' | '<' | '>' | ' ' | '\t' | '\n' | '\r'))
            .unwrap_or(tail.len());
        if let Ok(index) = digits.parse::<u32>() {
            if index >= 1 {
                let url = unescape_url(&format!("{needle}{digits}{}", &tail[..end]));
                // Meta og:image memakai varian thumbnail slide 1;
                // daftar item memakai URL penuh tanpa thumbnail.
                if !url.contains("thumbnail=1") {
                    by_index.entry(index).or_insert(url);
                }
            }
        }
        rest = after;
    }
    by_index.into_iter().take(MAX_SLIDES).collect()
}

fn decode_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Caption media: nama pemilik (tanpa @), lalu deskripsi postingan
/// apa adanya — og:description oginstagram sudah berisi
/// "❤️ <like>  💬 <komentar>" + caption + hashtag; mirror
/// InstaFix berisi caption + hashtag saja.
pub fn build_caption(title: Option<&str>, description: Option<&str>) -> String {
    let mut caption = "📸 *Instagram*".to_string();
    if let Some(title) = title.map(|t| decode_entities(t).replace('@', "")) {
        let title = title.trim();
        if !title.is_empty() {
            caption.push_str(&format!("\n> {title}"));
        }
    }
    if let Some(desc) = description.map(decode_entities) {
        let desc = desc.trim();
        if !desc.is_empty() {
            caption.push_str(&format!("\n\n{desc}"));
        }
    }
    // Caption media WhatsApp maks ~1024 karakter.
    if caption.chars().count() > 1000 {
        caption = caption.chars().take(999).collect::<String>() + "…";
    }
    caption
}

fn looks_like_video(bytes: &[u8]) -> bool {
    bytes.len() > 12 && &bytes[4..8] == b"ftyp"
}

fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) // JPEG
        || bytes.starts_with(b"\x89PNG")
        || (bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// Hasil satu lapisan fixer: item media urut slide (bytes, is_video),
/// jumlah slide yang diketahui halaman fixer (None = tidak diketahui,
/// mis. mirror InstaFix yang hanya menunjuk slide pertama), caption.
pub struct FixerResult {
    pub items: Vec<(Vec<u8>, bool)>,
    pub expected: Option<usize>,
    pub caption: String,
}

/// Unduh satu media fixer dan verifikasi magic byte. `expected_video`
/// Some(true/false) = jenis harus cocok (mirror InstaFix kadang
/// mengirim cover JPG untuk og:video; jangan kirim itu sebagai
/// video). None = jenis ditentukan dari magic byte (slide carousel
/// bisa campuran foto/video).
async fn download_fixer_media(
    host: &str,
    label: &str,
    media_url: &str,
    expected_video: Option<bool>,
    cap: usize,
) -> Option<(Vec<u8>, bool)> {
    let bytes = match scrape::download_bytes(media_url, cap).await {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => {
            eprintln!("ig fixer {host} {label}: unduhan media kosong");
            return None;
        }
        Err(e) => {
            eprintln!("ig fixer {host} {label}: unduhan media gagal: {e:#}");
            return None;
        }
    };
    let is_video = looks_like_video(&bytes);
    let is_image = looks_like_image(&bytes);
    let cocok = match expected_video {
        Some(true) => is_video,
        Some(false) => is_image,
        None => is_video || is_image,
    };
    if !cocok {
        eprintln!(
            "ig fixer {host} {label}: magic byte tidak cocok (expected_video={expected_video:?}, {} byte, awal={:02x?})",
            bytes.len(),
            &bytes[..bytes.len().min(16)]
        );
        return None;
    }
    eprintln!(
        "ig fixer {host} {label}: media valid (video={is_video}, {} byte)",
        bytes.len()
    );
    Some((bytes, is_video))
}

/// Satu lapisan fixer: ambil halaman og, unduh media, verifikasi
/// magic byte. Khusus oginstagram untuk postingan /p/: enumerasi
/// semua slide carousel dari daftar offload halamannya dan unduh
/// semuanya untuk dikirim sebagai album; slide yang gagal dilewati
/// (dicatat di log), bukan menggagalkan seluruh carousel.
/// Ok(None) = lapisan ini gagal, coba berikutnya.
async fn try_fixer(
    host: &str,
    kind: &str,
    code: &str,
) -> anyhow::Result<Option<FixerResult>> {
    let page = format!("https://{host}/{kind}/{code}/");
    let client = scrape::http_client(30)?;
    let resp = client
        .get(&page)
        .header("User-Agent", DISCORD_UA)
        .timeout(Duration::from_secs(25))
        .send()
        .await;
    let html = match resp {
        Ok(r) if r.status().is_success() => {
            let status = r.status();
            let final_url = r.url().clone();
            match r.text().await {
                Ok(html) => {
                    eprintln!(
                        "ig fixer {host}: halaman HTTP {status}, final={final_url}, html={} byte",
                        html.len()
                    );
                    html
                }
                Err(e) => {
                    eprintln!("ig fixer {host}: gagal membaca HTML: {e}");
                    return Ok(None);
                }
            }
        }
        Ok(r) => {
            eprintln!(
                "ig fixer {host}: halaman HTTP {}, final={}",
                r.status(),
                r.url()
            );
            return Ok(None);
        }
        Err(e) => {
            eprintln!("ig fixer {host}: request halaman gagal: {e}");
            return Ok(None);
        }
    };
    let caption = build_caption(
        meta_content(&html, "og:title").as_deref(),
        meta_content(&html, "og:description").as_deref(),
    );

    // Carousel: oginstagram mendaftar semua slide di halamannya.
    if host == "oginstagram.com" && kind == "p" {
        let urls = extract_oginstagram_media_urls(&html, code);
        if urls.len() > 1 {
            eprintln!(
                "ig fixer {host}: carousel {} slide terenumerasi",
                urls.len()
            );
            let mut items = Vec::with_capacity(urls.len());
            let mut total = 0usize;
            for (index, url) in &urls {
                let remaining = MAX_ALBUM_BYTES.saturating_sub(total);
                if remaining == 0 {
                    eprintln!(
                        "ig fixer {host} slide {index}: dilewati, batas total album {MAX_ALBUM_BYTES} byte tercapai"
                    );
                    continue;
                }
                let cap = MAX_BYTES.min(remaining);
                if let Some((bytes, is_video)) = download_fixer_media(
                    host,
                    &format!("slide {index}"),
                    url,
                    None,
                    cap,
                )
                .await
                {
                    total += bytes.len();
                    items.push((bytes, is_video));
                }
            }
            eprintln!(
                "ig fixer {host}: carousel {}/{} slide valid, total {total} byte",
                items.len(),
                urls.len()
            );
            if items.is_empty() {
                return Ok(None);
            }
            return Ok(Some(FixerResult {
                items,
                expected: Some(urls.len()),
                caption,
            }));
        }
        if urls.len() == 1 {
            // Postingan tunggal: URL item penuhnya lebih baik
            // daripada varian thumbnail di meta og:image.
            let (index, url) = &urls[0];
            eprintln!("ig fixer {host}: postingan tunggal, slide {index}");
            if let Some(item) =
                download_fixer_media(host, "media", url, None, MAX_BYTES).await
            {
                return Ok(Some(FixerResult {
                    items: vec![item],
                    expected: Some(1),
                    caption,
                }));
            }
            eprintln!("ig fixer {host}: URL item gagal, coba meta og");
        } else {
            eprintln!("ig fixer {host}: daftar slide offload kosong, coba meta og");
        }
    }

    let Some((media_url, is_video)) = extract_media_url(&html, host) else {
        eprintln!("ig fixer {host}: URL media tidak ditemukan di HTML");
        return Ok(None);
    };
    eprintln!(
        "ig fixer {host}: media terpilih video={is_video} url={media_url}"
    );
    Ok(
        download_fixer_media(host, "media", &media_url, Some(is_video), MAX_BYTES)
            .await
            .map(|item| FixerResult {
                items: vec![item],
                // Mirror hanya menunjuk slide pertama; jumlah slide
                // sebenarnya tidak diketahui dari halamannya.
                expected: None,
                caption,
            }),
    )
}

fn unique_temp_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("asuma-ig-{}-{nanos}", std::process::id()))
}

/// Lapisan terakhir: yt-dlp (di Docker bot sudah terpasang).
/// Mendukung carousel foto; file dikirim urut.
async fn try_ytdlp(ctx: &Ctx, kind: &str, code: &str) -> anyhow::Result<bool> {
    let url = format!("https://www.instagram.com/{kind}/{code}/");
    let dir = unique_temp_dir();
    let result = ytdlp_inner(ctx, &url, &dir).await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result
}

fn ytdlp_args() -> Vec<&'static str> {
    vec![
        "--no-warnings",
        // Carousel campuran: item yang gagal jangan membatalkan
        // item lain yang sudah berhasil diunduh.
        "--ignore-errors",
        // Post foto/carousel tidak punya format video; tanpa flag
        // ini yt-dlp berhenti di "No video formats found" sebelum
        // thumbnail (gambar aslinya) sempat ditulis. Satu kali
        // ekstraksi saja: request kedua ke Instagram gampang
        // kena HTTP 429 (terverifikasi live 2026-12-27).
        "--ignore-no-formats-error",
        "--write-thumbnail",
        "--convert-thumbnails",
        "jpg",
        "--concurrent-fragments",
        "8",
        "--socket-timeout",
        "20",
        "--restrict-filenames",
        "--max-filesize=64M",
        "--playlist-end=20",
        "--write-info-json",
        "-f",
        "b[ext=mp4]/bv*+ba/b",
        "--merge-output-format",
        "mp4",
    ]
}

fn ytdlp_sort_key(path: &PathBuf) -> (u32, String) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let index = name
        .strip_prefix("media-")
        .and_then(|rest| rest.split('.').next())
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(u32::MAX);
    (index, name)
}

async fn run_ytdlp(url: &str, dir: &PathBuf) {
    let out_template = dir.join("media-%(playlist_index)s.%(ext)s");
    // Thumbnail ke subfolder sendiri: untuk video/reel thumbnail
    // hanya cover dan tidak boleh ikut terkirim sebagai gambar;
    // untuk post foto thumbnail itulah gambar aslinya.
    let thumb_template = format!(
        "thumbnail:{}",
        dir.join("thumb")
            .join("media-%(playlist_index)s.%(ext)s")
            .display()
    );
    let mut cmd = Command::new("yt-dlp");
    cmd.args(ytdlp_args())
        .arg("-o")
        .arg(&out_template)
        .arg("-o")
        .arg(&thumb_template)
        .arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match tokio::time::timeout(Duration::from_secs(150), cmd.output()).await {
        Ok(Ok(o)) if o.status.success() => {
            eprintln!("ig yt-dlp: selesai");
        }
        Ok(Ok(o)) => {
            let err = String::from_utf8_lossy(&o.stderr);
            eprintln!(
                "ig yt-dlp selesai dengan error ({}): {}",
                o.status,
                err.lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("-")
            );
        }
        Ok(Err(e)) => eprintln!("ig yt-dlp tidak tersedia: {e}"),
        Err(_) => eprintln!("ig yt-dlp timeout"),
    }
}

async fn collect_ytdlp_files(dir: &PathBuf) -> anyhow::Result<(Vec<PathBuf>, String)> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut caption = "📸 *Instagram*".to_string();
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".info.json") {
            if let Ok(raw) = tokio::fs::read_to_string(&path).await {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let title = v["uploader"]
                        .as_str()
                        .or_else(|| v["uploader_id"].as_str());
                    let mut desc = String::new();
                    if let Some(likes) = v["like_count"].as_u64() {
                        desc.push_str(&format!("❤️ {likes}"));
                        if let Some(comments) = v["comment_count"].as_u64() {
                            desc.push_str(&format!("  💬 {comments}"));
                        }
                        desc.push_str("\n\n");
                    }
                    if let Some(d) = v["description"].as_str() {
                        desc.push_str(d);
                    }
                    // Info playlist/entry tanpa uploader+deskripsi
                    // jangan menimpa caption yang sudah lebih kaya.
                    if title.is_some() || !desc.trim().is_empty() {
                        caption = build_caption(title, Some(&desc));
                    }
                }
            }
            continue;
        }
        if name.ends_with(".part") || name.ends_with(".ytdl") || name.ends_with(".json") {
            continue;
        }
        let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
        if size > 0 && size <= MAX_BYTES as u64 {
            files.push(path);
        }
    }
    files.sort_by_key(ytdlp_sort_key);
    Ok((files, caption))
}

/// Pilih satu file per indeks carousel: video menang atas
/// thumbnail/cover gambar pada indeks yang sama; indeks foto
/// tanpa video memakai gambarnya.
fn select_ytdlp_entries(entries: Vec<(u32, bool, PathBuf)>) -> Vec<PathBuf> {
    let mut chosen: std::collections::BTreeMap<u32, (bool, PathBuf)> =
        std::collections::BTreeMap::new();
    for (index, is_video, path) in entries {
        match chosen.get(&index) {
            Some((existing_video, _)) if *existing_video || !is_video => {}
            _ => {
                chosen.insert(index, (is_video, path));
            }
        }
    }
    chosen.into_values().map(|(_, path)| path).collect()
}

async fn filter_ytdlp_files(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut entries = Vec::new();
    for path in files {
        let Ok(bytes) = tokio::fs::read(&path).await else {
            continue;
        };
        let is_video = looks_like_video(&bytes);
        if is_video || looks_like_image(&bytes) {
            entries.push((ytdlp_sort_key(&path).0, is_video, path));
        } else {
            eprintln!(
                "ig yt-dlp: lewati {} (magic byte bukan gambar/video, {} byte)",
                path.display(),
                bytes.len()
            );
        }
    }
    select_ytdlp_entries(entries)
}

/// Unduh via yt-dlp ke `dir` dalam satu ekstraksi: media video
/// di `dir`, thumbnail/gambar di `dir/thumb` (yt-dlp kadang tetap
/// menaruh thumbnail di folder utama, jadi dua-duanya digabung
/// lalu dipilih per indeks carousel).
async fn download_ytdlp_files(
    url: &str,
    dir: &PathBuf,
) -> anyhow::Result<Option<(Vec<PathBuf>, String)>> {
    tokio::fs::create_dir_all(dir.join("thumb")).await?;
    run_ytdlp(url, dir).await;
    let (mut files, caption) = collect_ytdlp_files(dir).await?;
    let (thumbs, _) = collect_ytdlp_files(&dir.join("thumb")).await?;
    files.extend(thumbs);
    let files = filter_ytdlp_files(files).await;
    if files.is_empty() {
        eprintln!("ig yt-dlp: media dan thumbnail sama-sama kosong");
        return Ok(None);
    }
    eprintln!("ig yt-dlp: {} file media terkumpul", files.len());
    Ok(Some((files, caption)))
}

async fn ytdlp_inner(ctx: &Ctx, url: &str, dir: &PathBuf) -> anyhow::Result<bool> {
    let Some((files, caption)) = download_ytdlp_files(url, dir).await? else {
        return Ok(false);
    };
    // Carousel: satu album WhatsApp, bukan spam satu-satu.
    let mut items = Vec::with_capacity(files.len());
    let mut total = 0usize;
    for path in &files {
        let bytes = tokio::fs::read(path).await?;
        if total + bytes.len() > MAX_ALBUM_BYTES {
            eprintln!(
                "ig yt-dlp: lewati {} (batas total album {MAX_ALBUM_BYTES} byte)",
                path.display()
            );
            continue;
        }
        if looks_like_image(&bytes) {
            total += bytes.len();
            items.push(setup::AlbumItem::Image(bytes));
        } else if looks_like_video(&bytes) {
            total += bytes.len();
            items.push(setup::AlbumItem::Video(bytes));
        } else {
            eprintln!(
                "ig yt-dlp: lewati {} (magic byte bukan gambar/video, {} byte)",
                path.display(),
                bytes.len()
            );
        }
    }
    if items.is_empty() {
        eprintln!("ig yt-dlp: semua file gagal cek magic byte");
        return Ok(false);
    }
    setup::send_album(ctx.client(), ctx.chat(), items, Some(&caption)).await?;
    Ok(true)
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let target = match ig_target(&ctx.text) {
        Some(t) => Some(t),
        None => match ig_share_url(&ctx.text) {
            // Ikuti redirect link share sampai URL kanonisnya.
            Some(share) => {
                let client = scrape::http_client(30)?;
                match client
                    .get(&share)
                    .header("User-Agent", DISCORD_UA)
                    .timeout(Duration::from_secs(25))
                    .send()
                    .await
                {
                    Ok(r) => ig_target(r.url().as_str()),
                    Err(_) => None,
                }
            }
            None => None,
        },
    };
    let Some((kind, code)) = target else {
        return ctx
            .reply(format!(
                "📌 Contoh: {0}ig https://www.instagram.com/reel/xxxxxxx/\n\
                 Link postingan/reel publik ya — story & akun privat tidak bisa.",
                ctx.used_prefix
            ))
            .await;
    };
    ctx.reply("⏳ Mengambil media Instagram...").await?;

    // Hasil satu slide yang mungkin hanya slide pertama carousel
    // (mirror tidak tahu jumlah slide, atau carousel oginstagram
    // yang slide lainnya gagal): simpan sebagai cadangan terakhir,
    // beri yt-dlp kesempatan mengambil album lengkapnya dulu.
    let mut single_fallback: Option<FixerResult> = None;
    for host in FIXERS {
        match try_fixer(host, &kind, &code).await {
            Ok(Some(result)) if result.items.len() > 1 => {
                // Carousel: semua slide satu album, urut.
                let items = result
                    .items
                    .into_iter()
                    .map(|(bytes, is_video)| {
                        if is_video {
                            setup::AlbumItem::Video(bytes)
                        } else {
                            setup::AlbumItem::Image(bytes)
                        }
                    })
                    .collect();
                return setup::send_album(
                    ctx.client(),
                    ctx.chat(),
                    items,
                    Some(&result.caption),
                )
                .await;
            }
            Ok(Some(result)) => {
                let (bytes, is_video) = result.items.into_iter().next().unwrap();
                // Reel dan postingan yang terbukti tunggal langsung
                // dikirim; selain itu ini mungkin slide 1 carousel.
                if kind == "reel" || result.expected == Some(1) {
                    return if is_video {
                        setup::send_video(
                            ctx.client(),
                            ctx.chat(),
                            bytes,
                            Some(&result.caption),
                            false,
                        )
                        .await
                    } else {
                        setup::send_image(
                            ctx.client(),
                            ctx.chat(),
                            bytes,
                            Some(&result.caption),
                        )
                        .await
                    };
                }
                eprintln!(
                    "ig fixer {host}: satu slide (expected={:?}), simpan cadangan, coba album lengkap",
                    result.expected
                );
                if single_fallback.is_none() {
                    single_fallback = Some(FixerResult {
                        items: vec![(bytes, is_video)],
                        expected: result.expected,
                        caption: result.caption,
                    });
                }
            }
            Ok(None) => continue,
            Err(e) => {
                eprintln!("ig fixer {host} error: {e}");
                continue;
            }
        }
    }

    if try_ytdlp(ctx, &kind, &code).await? {
        return Ok(());
    }

    // Album lengkap gagal semua jalur: kirim slide cadangan
    // daripada tidak mengirim apa-apa.
    if let Some(result) = single_fallback {
        let (bytes, is_video) = result.items.into_iter().next().unwrap();
        eprintln!("ig: kirim slide cadangan tunggal");
        return if is_video {
            setup::send_video(ctx.client(), ctx.chat(), bytes, Some(&result.caption), false)
                .await
        } else {
            setup::send_image(ctx.client(), ctx.chat(), bytes, Some(&result.caption)).await
        };
    }

    ctx.reply(
        "❌ Gagal mengambil media Instagram. Postingan mungkin privat/dihapus, \
         atau Instagram sedang memblokir akses tanpa login. Coba link lain / lagi nanti.",
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::{
        build_caption, download_ytdlp_files, extract_media_url,
        extract_oginstagram_media_urls, ig_shortcode, ig_target, looks_like_image,
        looks_like_video, select_ytdlp_entries, try_fixer, unique_temp_dir, ytdlp_args,
        ytdlp_sort_key, FIXERS, MAX_SLIDES,
    };
    use std::path::PathBuf;

    #[test]
    fn target_dari_url() {
        assert_eq!(
            ig_target("https://www.instagram.com/reel/CxYz123_ab/?igsh=x"),
            Some(("reel".into(), "CxYz123_ab".into()))
        );
        assert_eq!(
            ig_target(".ig https://instagram.com/p/ABC12345/"),
            Some(("p".into(), "ABC12345".into()))
        );
        assert_eq!(
            ig_target("https://www.instagram.com/muradosmann/reels/C2mwxDYvQju/"),
            Some(("reel".into(), "C2mwxDYvQju".into()))
        );
        assert_eq!(
            ig_target("instagram.com/tv/ABC12345/"),
            Some(("p".into(), "ABC12345".into()))
        );
        // Host palsu / bukan postingan ditolak.
        assert_eq!(ig_target("https://instagram.com.evil.com/reel/ABC12345/"), None);
        assert_eq!(ig_target("https://example.com/p/ABC12345/"), None);
        assert_eq!(ig_target("https://www.instagram.com/muradosmann/"), None);
        assert_eq!(
            ig_shortcode("https://www.instagram.com/reel/CxYz123_ab/").as_deref(),
            Some("CxYz123_ab")
        );
    }

    #[test]
    fn ekstrak_og_video_oginstagram() {
        // Bentuk halaman oginstagram terverifikasi live 2026-12-20.
        let html = r#"<meta property="og:title" content="MURAD OSMANN (@muradosmann)"/>
<meta property="og:image" content="https://oginstagram.com/offload/C2mwxDYvQju/1?thumbnail=1&amp;v=2"/>
<meta property="og:video" content="https://oginstagram.com/offload/C2mwxDYvQju/1?v=2&amp;sig=abc"/>"#;
        let (url, is_video) = extract_media_url(html, "oginstagram.com").unwrap();
        assert!(is_video);
        assert_eq!(
            url,
            "https://oginstagram.com/offload/C2mwxDYvQju/1?v=2&sig=abc"
        );
    }

    #[test]
    fn ekstrak_semua_slide_carousel_oginstagram() {
        // Bentuk halaman oginstagram carousel terverifikasi live
        // 2026-12-27: meta thumbnail slide 1 + daftar item offload
        // per slide + avatar yang harus dilewati.
        let html = r#"<meta property="og:image" content="https://oginstagram.com/offload/ABC12345/1?thumbnail=1&amp;v=2&amp;sig=t"/>
<script>{"items":[{"media":{"url":"https://oginstagram.com/offload/ABC12345/2?v=2&sig=b"}},{"media":{"url":"https://oginstagram.com/offload/ABC12345/10?v=2&sig=j"}},{"media":{"url":"https://oginstagram.com/offload/ABC12345/1?v=2&sig=a"}},{"media":{"url":"https://oginstagram.com/offload/ABC12345/avatar?v=2&sig=x"}},{"media":{"url":"https://oginstagram.com/offload/LAIN9999/3?v=2&sig=z"}}]}</script>"#;
        let urls = extract_oginstagram_media_urls(html, "ABC12345");
        let indexes: Vec<u32> = urls.iter().map(|(i, _)| *i).collect();
        // Urut numerik (10 sesudah 2), thumbnail/avatar/kode lain
        // tidak ikut, slide 1 memakai URL item penuh bukan thumbnail.
        assert_eq!(indexes, [1, 2, 10]);
        assert_eq!(
            urls[0].1,
            "https://oginstagram.com/offload/ABC12345/1?v=2&sig=a"
        );
    }

    #[test]
    fn ekstrak_slide_oginstagram_batas_dan_escape() {
        // Slash ter-escape di JSON tetap terbaca; jumlah slide
        // dibatasi MAX_SLIDES.
        let mut html = String::new();
        for i in 1..=(MAX_SLIDES + 5) {
            html.push_str(&format!(
                r#"{{"url":"https:\/\/oginstagram.com\/offload\/ABC12345\/{i}?v=2&amp;sig=s{i}"}}"#
            ));
        }
        let urls = extract_oginstagram_media_urls(&html, "ABC12345");
        assert_eq!(urls.len(), MAX_SLIDES);
        assert_eq!(urls[0].0, 1);
        assert_eq!(urls[MAX_SLIDES - 1].0, MAX_SLIDES as u32);
        assert!(urls[0].1.contains("v=2&sig=s1"));
        // Halaman tanpa daftar slide -> kosong (jalur meta og).
        assert!(extract_oginstagram_media_urls("<html></html>", "ABC12345").is_empty());
    }

    #[test]
    fn ekstrak_stream_relatif_instafix() {
        let html = r#"<meta name="twitter:player:stream" content="/videos/C2mwxDYvQju/1?audio=1"/>"#;
        let (url, is_video) = extract_media_url(html, "eeinstagram.com").unwrap();
        assert!(is_video);
        assert_eq!(url, "https://eeinstagram.com/videos/C2mwxDYvQju/1?audio=1");
    }

    #[test]
    fn ekstrak_video_url_terescape() {
        let html = r#"{\"video_url\":\"https:\/\/scontent.cdninstagram.com\/v.mp4?x=1\u0026y=2\"}"#;
        let (url, is_video) = extract_media_url(html, "instagram.com").unwrap();
        assert!(is_video);
        assert_eq!(url, "https://scontent.cdninstagram.com/v.mp4?x=1&y=2");
    }

    #[test]
    fn caption_tanpa_at_dengan_deskripsi_like_hashtag() {
        let caption = build_caption(
            Some("SaxzuV8 (@saxzuv8)"),
            Some("❤️ 12,345  💬 67\n\nGetting ready &amp; leaving #carmeet #v8"),
        );
        assert!(!caption.contains('@'));
        assert!(caption.contains("> SaxzuV8 (saxzuv8)"));
        assert!(caption.contains("❤️ 12,345"));
        assert!(caption.contains("Getting ready & leaving #carmeet #v8"));
        // Deskripsi super panjang dipotong di bawah batas WA.
        let long = "x".repeat(5000);
        assert!(build_caption(None, Some(&long)).chars().count() <= 1000);
    }

    #[test]
    fn magic_byte() {
        let mut mp4 = vec![0u8; 16];
        mp4[4..8].copy_from_slice(b"ftyp");
        assert!(looks_like_video(&mp4));
        assert!(!looks_like_image(&mp4));
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0];
        assert!(looks_like_image(&jpg));
        assert!(!looks_like_video(&jpg));
    }

    #[test]
    fn ytdlp_thumbnail_fallback_args() {
        let args = ytdlp_args();
        assert!(args.contains(&"--ignore-errors"));
        // Tanpa dua flag ini post foto/carousel gagal total di
        // "No video formats found" (terverifikasi live 2026-12-27).
        assert!(args.contains(&"--ignore-no-formats-error"));
        assert!(args.contains(&"--write-thumbnail"));
        // Media video tetap diunduh dalam ekstraksi yang sama;
        // --skip-download akan mematikan jalur reel.
        assert!(!args.contains(&"--skip-download"));
    }

    #[test]
    fn ytdlp_urutan_carousel_numerik() {
        let mut files = vec![
            PathBuf::from("media-10.jpg"),
            PathBuf::from("media-2.jpg"),
            PathBuf::from("media-1.jpg"),
        ];
        files.sort_by_key(ytdlp_sort_key);
        let names: Vec<_> = files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, ["media-1.jpg", "media-2.jpg", "media-10.jpg"]);
    }

    #[test]
    fn ytdlp_pilih_video_atas_cover_per_indeks() {
        let chosen = select_ytdlp_entries(vec![
            (1, false, PathBuf::from("media-1.jpg")),
            (1, true, PathBuf::from("media-1.mp4")),
            (2, false, PathBuf::from("media-2.jpg")),
            (3, true, PathBuf::from("media-3.mp4")),
            (3, false, PathBuf::from("thumb/media-3.jpg")),
        ]);
        let names: Vec<_> = chosen
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        assert_eq!(names, ["media-1.mp4", "media-2.jpg", "media-3.mp4"]);
    }

    /// Harness live carousel .ig: fixer harus mengambil SEMUA
    /// slide untuk dikirim sebagai album, bukan cuma slide 1.
    /// Jalankan manual di container:
    /// cargo test ig_live_carousel_album -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "live network harness"]
    async fn ig_live_carousel_album() {
        // Carousel 10 foto: semua slide valid dari oginstagram.
        let result = try_fixer("oginstagram.com", "p", "Df2E00LkrsI")
            .await
            .expect("try_fixer tidak error")
            .expect("oginstagram carousel harus menghasilkan media");
        assert_eq!(result.expected, Some(10), "slide terenumerasi");
        assert_eq!(result.items.len(), 10, "semua slide terunduh");
        let mut total = 0usize;
        for (i, (bytes, is_video)) in result.items.iter().enumerate() {
            assert!(!is_video, "slide {} harus foto", i + 1);
            assert!(looks_like_image(bytes), "magic gambar slide {}", i + 1);
            total += bytes.len();
        }
        eprintln!(
            "ig harness carousel Df2E00LkrsI: OK 10 slide, {total} byte siap album"
        );

        // Postingan tunggal tetap satu item.
        let single = try_fixer("oginstagram.com", "p", "DhXsEQ1PauU")
            .await
            .expect("try_fixer tidak error")
            .expect("oginstagram postingan tunggal harus menghasilkan media");
        assert_eq!(single.expected, Some(1));
        assert_eq!(single.items.len(), 1);
        assert!(looks_like_image(&single.items[0].0));
        eprintln!(
            "ig harness tunggal DhXsEQ1PauU: OK 1 item, {} byte",
            single.items[0].0.len()
        );
    }

    /// Harness live fallback yt-dlp untuk post foto/carousel.
    /// Terpisah dari harness carousel: ekstraksi yt-dlp berulang
    /// kena HTTP 429 Instagram dari IP suki, jadi jalankan hemat.
    /// cargo test ig_live_ytdlp_fallback -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "live network harness"]
    async fn ig_live_ytdlp_fallback() {
        for code in ["DhXsEQ1PauU", "Df2E00LkrsI"] {
            let dir = unique_temp_dir();
            let url = format!("https://www.instagram.com/p/{code}/");
            let downloaded = download_ytdlp_files(&url, &dir).await;
            let result = match downloaded {
                Ok(Some((files, _))) => {
                    let mut total = 0usize;
                    for path in &files {
                        let data = tokio::fs::read(path).await.expect("baca hasil yt-dlp");
                        assert!(
                            looks_like_image(&data) || looks_like_video(&data),
                            "magic byte hasil yt-dlp {code}: {}",
                            path.display()
                        );
                        total += data.len();
                    }
                    eprintln!(
                        "ig harness yt-dlp {code}: OK {} file, {total} byte",
                        files.len()
                    );
                    true
                }
                Ok(None) => false,
                Err(e) => {
                    eprintln!("ig harness yt-dlp {code}: error {e:#}");
                    false
                }
            };
            let _ = tokio::fs::remove_dir_all(&dir).await;
            assert!(result, "fallback yt-dlp gagal untuk post {code}");
        }
    }

}
