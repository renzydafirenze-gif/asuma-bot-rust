//! Porting logika scraper dari @asuma-labs/scrape v1.0.0
//! (https://github.com/asuma-labs/scrape, lisensi MIT,
//! Copyright (c) 2026 Asuma Labs) ke Rust murni:
//! - TikTok via tikwm (src/scrapers/tiktok/downloader.js)
//! - YouTube via Savetube (src/scrapers/savetube/downloader.js),
//!   payload info terenkripsi AES-128-CBC (IV = 16 byte pertama)
//! - Screenshot via Microlink (src/scrapers/microlink/screenshot.js)
//! - Metadata halaman (src/scrapers/page + src/extractors/metadata.js)
//! - Validasi URL anti-SSRF (src/utils/url.js: assertSafeUrl)
//!
//! Perilaku disesuaikan kebutuhan bot: hasil langsung berupa URL
//! media/metadata siap kirim, unduhan dibatasi ukuran (streaming cap).

use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use cipher::{BlockModeDecrypt, KeyIvInit};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Validasi URL anti-SSRF (port utils/url.js)
// ---------------------------------------------------------------------------

const BLOCKED_HOSTS: &[&str] = &["localhost", "metadata.google.internal"];
const BLOCKED_SUFFIXES: &[&str] = &[
    ".localhost",
    ".local",
    ".internal",
    ".localdomain",
    ".home.arpa",
];

fn is_private_ipv4(o: [u8; 4]) -> bool {
    let [a, b, c, _] = o;
    a == 0
        || a == 10
        || a == 127
        || a >= 224
        || (a == 100 && (64..=127).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 198 && (b == 18 || b == 19 || (b == 51 && c == 100)))
        || (a == 203 && b == 0 && c == 113)
}

pub fn is_private_host(hostname: &str) -> bool {
    let mut host = hostname.to_lowercase();
    if host.starts_with('[') && host.ends_with(']') {
        host = host[1..host.len() - 1].to_string();
    }
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        return true;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => is_private_ipv4(v4.octets()),
            IpAddr::V6(v6) => {
                let seg = v6.segments();
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (seg[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                    || (seg[0] & 0xffc0) == 0xfe80 // link local fe80::/10
                    || (seg[0] & 0xff00) == 0xff00 // multicast
                    || (seg[0] == 0x2001 && seg[1] == 0x0db8) // documentation
                    // NAT64 64:ff9b::/96 & 6to4 2002::/16 menyematkan IPv4
                    || ((seg[0] == 0x0064 && seg[1] == 0xff9b)
                        && is_private_ipv4([
                            (seg[6] >> 8) as u8,
                            (seg[6] & 0xff) as u8,
                            (seg[7] >> 8) as u8,
                            (seg[7] & 0xff) as u8,
                        ]))
                    || (seg[0] == 0x2002
                        && is_private_ipv4([
                            (seg[1] >> 8) as u8,
                            (seg[1] & 0xff) as u8,
                            (seg[2] >> 8) as u8,
                            (seg[2] & 0xff) as u8,
                        ]))
                    || v6
                        .to_ipv4_mapped()
                        .map(|v4| is_private_ipv4(v4.octets()))
                        .unwrap_or(false)
                    // IPv4-compatible ::a.b.c.d (selain :: dan ::1 di atas)
                    || (seg[..6].iter().all(|&s| s == 0)
                        && is_private_ipv4([
                            (seg[6] >> 8) as u8,
                            (seg[6] & 0xff) as u8,
                            (seg[7] >> 8) as u8,
                            (seg[7] & 0xff) as u8,
                        ]))
            }
        };
    }
    if BLOCKED_HOSTS.contains(&host) {
        return true;
    }
    if BLOCKED_SUFFIXES.iter().any(|s| host.ends_with(s)) {
        return true;
    }
    // Hostname satu label (tanpa titik) dianggap internal.
    !host.contains('.')
}

/// Normalisasi + validasi URL publik (port normalizeUrl + assertSafeUrl):
/// skema https ditambahkan bila belum ada, kredensial ditolak,
/// host privat/internal ditolak. Catatan: DNS rebinding masih mungkin
/// (sama seperti versi JS); redirect divalidasi ulang per hop.
pub fn validate_public_url(raw: &str) -> Result<reqwest::Url, String> {
    let mut value = raw.trim().to_string();
    if value.is_empty() {
        return Err("URL kosong".into());
    }
    let has_scheme = value
        .split("://")
        .next()
        .map(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                && value.contains("://")
        })
        .unwrap_or(false);
    if !has_scheme {
        value = format!("https://{}", value.trim_start_matches("//"));
    }
    let url = reqwest::Url::parse(&value).map_err(|_| "URL tidak valid".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("URL harus http:// atau https://".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URL tidak boleh mengandung kredensial".into());
    }
    let host = url.host_str().ok_or("URL tanpa host")?;
    if is_private_host(host) {
        return Err("Host privat/internal tidak diizinkan".into());
    }
    Ok(url)
}

/// Pre-resolve DNS: tolak hostname yang resolve ke IP privat
/// (anti DNS-rebinding sederhana; TOCTOU sisa diterima).
pub async fn ensure_public_dns(url: &reqwest::Url) -> anyhow::Result<()> {
    let Some(host) = url.host_str() else {
        anyhow::bail!("URL tanpa host");
    };
    if host.parse::<std::net::IpAddr>().is_ok() {
        return Ok(()); // IP literal sudah divalidasi tekstual
    }
    let port = url.port().unwrap_or(if url.scheme() == "https" { 443 } else { 80 });
    let addrs: Vec<_> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| anyhow::anyhow!("DNS gagal: {e}"))?
        .collect();
    if addrs.is_empty() {
        anyhow::bail!("DNS tidak menghasilkan alamat");
    }
    for addr in addrs {
        if is_private_host(&addr.ip().to_string()) {
            anyhow::bail!("Host resolve ke alamat privat/internal");
        }
    }
    Ok(())
}

/// Client HTTP dengan redirect terbatas yang memvalidasi ulang
/// setiap hop (anti SSRF via redirect ke alamat internal).
/// Client di-cache per kelas timeout dan dipakai ulang (clone
/// reqwest::Client murah, pool koneksi bersama) agar koneksi
/// keep-alive ke host yang sama (tikwm/CDN) tidak handshake ulang
/// TLS di setiap perintah.
pub fn http_client(timeout_secs: u64) -> anyhow::Result<reqwest::Client> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static CLIENTS: OnceLock<Mutex<HashMap<u64, reqwest::Client>>> = OnceLock::new();
    let mut cache = CLIENTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap();
    if let Some(client) = cache.get(&timeout_secs) {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(15))
        .tcp_nodelay(true)
        .pool_max_idle_per_host(16)
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("terlalu banyak redirect");
            }
            match attempt.url().host_str() {
                Some(host) if !is_private_host(host) => attempt.follow(),
                _ => attempt.error("redirect ke host privat/internal diblokir"),
            }
        }))
        .build()?;
    cache.insert(timeout_secs, client.clone());
    Ok(client)
}

const DOWNLOAD_UA: &str = "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.6723.86 Mobile Safari/537.36";
/// Chunk pertama sekaligus probe dukungan Range: 1 MiB.
const PROBE_BYTES: u64 = 1024 * 1024;
/// Sisa unduhan di atas ini dipecah paralel (CDN biasanya
/// men-throttle per koneksi, bukan per IP).
const PARALLEL_MIN_REMAINING: u64 = 1024 * 1024;
const PARALLEL_MAX_PARTS: usize = 8;

/// Parse header `Content-Range: bytes <start>-<end>/<total|*>`.
pub fn parse_content_range(value: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let total = if total.trim() == "*" {
        None
    } else {
        Some(total.trim().parse().ok()?)
    };
    Some((start.trim().parse().ok()?, end.trim().parse().ok()?, total))
}

/// Jumlah koneksi paralel untuk sisa `remaining` byte:
/// ~1 koneksi per MiB, dibatasi 2..=8.
pub fn parallel_parts(remaining: u64) -> usize {
    ((remaining / (1024 * 1024)) as usize).clamp(2, PARALLEL_MAX_PARTS)
}

/// Pecah rentang inklusif [start, end] jadi `parts` potongan
/// berurutan yang menutupi seluruh rentang tanpa celah/tumpang.
pub fn split_ranges(start: u64, end: u64, parts: usize) -> Vec<(u64, u64)> {
    let total = end + 1 - start;
    let parts = (parts as u64).clamp(1, total.max(1));
    let base = total / parts;
    let extra = total % parts;
    let mut out = Vec::with_capacity(parts as usize);
    let mut cur = start;
    for i in 0..parts {
        let len = base + u64::from(i < extra);
        out.push((cur, cur + len - 1));
        cur += len;
    }
    out
}

/// Gabung potongan hasil unduhan paralel (boleh tidak urut)
/// menjadi satu Vec; tiap potongan wajib sepanjang rentangnya.
pub fn reassemble_ranges(
    mut parts: Vec<((u64, u64), Vec<u8>)>,
    expected_total: usize,
) -> anyhow::Result<Vec<u8>> {
    parts.sort_by_key(|((start, _), _)| *start);
    let mut out = Vec::with_capacity(expected_total);
    for ((start, end), bytes) in parts {
        if bytes.len() as u64 != end + 1 - start {
            anyhow::bail!("potongan unduhan {start}-{end} tidak lengkap");
        }
        if out.len() as u64 != start {
            anyhow::bail!("potongan unduhan tidak berurutan di byte {start}");
        }
        out.extend_from_slice(&bytes);
    }
    if out.len() != expected_total {
        anyhow::bail!("hasil unduhan tidak lengkap");
    }
    Ok(out)
}

async fn read_capped(mut resp: reqwest::Response, max_bytes: usize) -> anyhow::Result<Vec<u8>> {
    let mut bytes: Vec<u8> =
        Vec::with_capacity(resp.content_length().unwrap_or(0).min(max_bytes as u64) as usize);
    while let Some(chunk) = resp.chunk().await? {
        if bytes.len() + chunk.len() > max_bytes {
            anyhow::bail!(
                "file melebihi batas {:.0} MB",
                max_bytes as f64 / 1048576.0
            );
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn download_range(
    client: &reqwest::Client,
    url: &reqwest::Url,
    start: u64,
    end: u64,
) -> anyhow::Result<Vec<u8>> {
    let mut last_err = None;
    for _ in 0..2 {
        let attempt = async {
            let resp = client
                .get(url.clone())
                .header("User-Agent", DOWNLOAD_UA)
                .header("Range", format!("bytes={start}-{end}"))
                .send()
                .await?;
            if resp.status().as_u16() != 206 {
                anyhow::bail!("server tidak menghormati Range (HTTP {})", resp.status().as_u16());
            }
            read_capped(resp, (end + 1 - start) as usize).await
        }
        .await;
        match attempt {
            Ok(bytes) if bytes.len() as u64 == end + 1 - start => return Ok(bytes),
            Ok(_) => last_err = Some(anyhow::anyhow!("potongan {start}-{end} terpotong")),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap())
}

/// Unduh URL publik dengan cap ukuran (streaming, tidak OOM).
/// Request pertama meminta 1 MiB pertama via Range sebagai probe:
/// server tanpa dukungan Range membalas 200 dan body-nya langsung
/// dipakai; server dengan Range dan file besar dilanjutkan dengan
/// 2-8 koneksi paralel (CDN men-throttle per koneksi), fallback
/// satu koneksi bila paralel gagal.
pub async fn download_bytes(url: &str, max_bytes: usize) -> anyhow::Result<Vec<u8>> {
    let parsed = validate_public_url(url).map_err(|e| anyhow::anyhow!(e))?;
    ensure_public_dns(&parsed).await?;
    download_bytes_inner(parsed, max_bytes).await
}

async fn download_bytes_inner(
    parsed: reqwest::Url,
    max_bytes: usize,
) -> anyhow::Result<Vec<u8>> {
    let client = http_client(120)?;
    let resp = client
        .get(parsed)
        .header("User-Agent", DOWNLOAD_UA)
        .header("Range", format!("bytes=0-{}", PROBE_BYTES - 1))
        .send()
        .await?;
    let status = resp.status().as_u16();
    if status == 200 {
        // Tidak mendukung Range: body ini file utuhnya.
        if let Some(len) = resp.content_length() {
            if len as usize > max_bytes {
                anyhow::bail!(
                    "file terlalu besar ({:.1} MB, maks {:.0} MB)",
                    len as f64 / 1048576.0,
                    max_bytes as f64 / 1048576.0
                );
            }
        }
        let bytes = read_capped(resp, max_bytes).await?;
        if bytes.is_empty() {
            anyhow::bail!("file hasil unduhan kosong");
        }
        return Ok(bytes);
    }
    if status != 206 {
        anyhow::bail!("unduhan gagal: HTTP {status}");
    }
    let final_url = resp.url().clone();
    let total = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_range)
        .and_then(|(_, _, total)| total);
    if let Some(total) = total {
        if total as usize > max_bytes {
            anyhow::bail!(
                "file terlalu besar ({:.1} MB, maks {:.0} MB)",
                total as f64 / 1048576.0,
                max_bytes as f64 / 1048576.0
            );
        }
    }
    let head = read_capped(resp, PROBE_BYTES as usize).await?;
    let got = head.len() as u64;
    let Some(total) = total else {
        // Total tidak diketahui: lanjutkan satu koneksi open-ended.
        let rest = download_range_open(&client, &final_url, got, max_bytes).await?;
        return finish(head, rest);
    };
    if got >= total {
        return finish(head, Vec::new());
    }
    let remaining = total - got;
    if remaining <= PARALLEL_MIN_REMAINING {
        let rest = download_range(&client, &final_url, got, total - 1).await?;
        return finish(head, rest);
    }
    // Paralel: pecah sisa jadi beberapa Range bersamaan.
    let ranges = split_ranges(got, total - 1, parallel_parts(remaining));
    let mut set = tokio::task::JoinSet::new();
    for (start, end) in ranges {
        let client = client.clone();
        let url = final_url.clone();
        set.spawn(async move {
            download_range(&client, &url, start, end)
                .await
                .map(|bytes| ((start, end), bytes))
        });
    }
    let mut parts: Vec<((u64, u64), Vec<u8>)> = Vec::new();
    let mut parallel_err: Option<anyhow::Error> = None;
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(part)) => parts.push(part),
            Ok(Err(e)) => parallel_err = Some(e),
            Err(e) => parallel_err = Some(e.into()),
        }
    }
    if parallel_err.is_none() {
        parts.push(((0, got - 1), head.clone()));
        match reassemble_ranges(parts, total as usize) {
            Ok(bytes) => return Ok(bytes),
            Err(e) => parallel_err = Some(e),
        }
    }
    // Fallback: satu koneksi untuk seluruh sisa.
    eprintln!(
        "unduhan paralel gagal ({:?}), fallback satu koneksi",
        parallel_err.map(|e| e.to_string())
    );
    let rest = download_range(&client, &final_url, got, total - 1).await?;
    finish(head, rest)
}

fn finish(mut head: Vec<u8>, rest: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    head.extend_from_slice(&rest);
    if head.is_empty() {
        anyhow::bail!("file hasil unduhan kosong");
    }
    Ok(head)
}

/// Range open-ended `bytes=<start>-` untuk total tidak diketahui.
async fn download_range_open(
    client: &reqwest::Client,
    url: &reqwest::Url,
    start: u64,
    max_bytes: usize,
) -> anyhow::Result<Vec<u8>> {
    let resp = client
        .get(url.clone())
        .header("User-Agent", DOWNLOAD_UA)
        .header("Range", format!("bytes={start}-"))
        .send()
        .await?;
    if resp.status().as_u16() != 206 {
        anyhow::bail!("unduhan gagal: HTTP {}", resp.status().as_u16());
    }
    read_capped(resp, max_bytes.saturating_sub(start as usize)).await
}

fn resolve_http_url(value: &str, base: &str) -> Option<String> {
    let base_url = reqwest::Url::parse(base).ok()?;
    let url = base_url.join(value).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.to_string())
}

fn text_of(v: Option<&Value>) -> Option<String> {
    v.and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

fn count_of(v: Option<&Value>) -> Option<u64> {
    v.and_then(|v| v.as_u64())
}

// ---------------------------------------------------------------------------
// TikTok via tikwm (port scrapers/tiktok/downloader.js)
// ---------------------------------------------------------------------------

const TIKWM_ENDPOINT: &str = "https://www.tikwm.com/api/";
const TIKWM_ORIGIN: &str = "https://www.tikwm.com";
const TIKWM_UA: &str = "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.6723.86 Mobile Safari/537.36";

#[derive(Debug, Clone, Default)]
#[allow(dead_code)] // field lengkap hasil porting, sebagian belum ditampilkan
pub struct TiktokData {
    pub title: Option<String>,
    pub author_nickname: Option<String>,
    pub author_username: Option<String>,
    /// URL video tanpa watermark (play).
    pub play: Option<String>,
    /// URL video HD tanpa watermark (hdplay), bila ada.
    pub play_hd: Option<String>,
    pub size: Option<u64>,
    pub size_hd: Option<u64>,
    /// Foto-foto postingan slideshow/carousel.
    pub images: Vec<String>,
    pub music_url: Option<String>,
    pub music_title: Option<String>,
    pub plays: Option<u64>,
    pub likes: Option<u64>,
    pub comments: Option<u64>,
    pub shares: Option<u64>,
}

/// Petakan respons tikwm jadi struktur stabil (port mapTiktokResult).
pub fn parse_tikwm(json: &Value) -> anyhow::Result<TiktokData> {
    let code = json
        .get("code")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| anyhow::anyhow!("tikwm: respons tidak dikenal"))?;
    if code != 0 {
        let msg = text_of(json.get("msg"))
            .unwrap_or_else(|| "tikwm mengembalikan error".to_string());
        anyhow::bail!("tikwm: {msg}");
    }
    let d = json
        .get("data")
        .filter(|v| v.is_object())
        .ok_or_else(|| anyhow::anyhow!("tikwm: tidak ada data"))?;
    let media = |key: &str| {
        text_of(d.get(key)).and_then(|u| resolve_http_url(&u, TIKWM_ORIGIN))
    };
    let images: Vec<String> = d
        .get("images")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .filter_map(|u| resolve_http_url(u, TIKWM_ORIGIN))
                .collect()
        })
        .unwrap_or_default();
    let author = d.get("author");
    let music = d.get("music_info");
    Ok(TiktokData {
        title: text_of(d.get("title")),
        author_nickname: text_of(author.and_then(|a| a.get("nickname"))),
        author_username: text_of(author.and_then(|a| a.get("unique_id"))),
        play: media("play"),
        play_hd: media("hdplay"),
        size: count_of(d.get("size")),
        size_hd: count_of(d.get("hd_size")),
        images,
        music_url: text_of(music.and_then(|m| m.get("play")))
            .or_else(|| text_of(d.get("music")))
            .and_then(|u| resolve_http_url(&u, TIKWM_ORIGIN)),
        music_title: text_of(music.and_then(|m| m.get("title"))),
        plays: count_of(d.get("play_count")),
        likes: count_of(d.get("digg_count")),
        comments: count_of(d.get("comment_count")),
        shares: count_of(d.get("share_count")),
    })
}

// tikwm free API: 1 request/detik. Limiter sederhana antar panggilan
// (port createLimiter minInterval 1100ms).
static TIKWM_LAST: Mutex<Option<Instant>> = Mutex::new(None);

async fn tikwm_throttle() {
    let wait = {
        let mut last = TIKWM_LAST.lock().unwrap();
        let now = Instant::now();
        let wait = last
            .map(|t| Duration::from_millis(1100).saturating_sub(now.duration_since(t)))
            .unwrap_or(Duration::ZERO);
        *last = Some(now + wait);
        wait
    };
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

pub async fn fetch_tiktok(url: &str) -> anyhow::Result<TiktokData> {
    tikwm_throttle().await;
    let client = http_client(30)?;
    let resp = client
        .post(TIKWM_ENDPOINT)
        .header("User-Agent", TIKWM_UA)
        .form(&[("url", url), ("hd", "1")])
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("tikwm: HTTP {}", resp.status().as_u16());
    }
    let json: Value = resp
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("tikwm: respons bukan JSON"))?;
    parse_tikwm(&json)
}

// ---------------------------------------------------------------------------
// YouTube via Savetube (port scrapers/savetube/downloader.js)
// ---------------------------------------------------------------------------

const SAVETUBE_RANDOM_CDN: &str = "https://media.savetube.vip/api/random-cdn";
const SAVETUBE_ORIGIN: &str = "https://save-tube.com";
/// Kunci AES bawaan dari script asuma-labs/scrape (publik di repo-nya).
const SAVETUBE_KEY_HEX: &str = "C5D58EF67A7584E4A29F6C35BBC4EB12";

fn hex_to_bytes(hex: &str) -> anyhow::Result<Vec<u8>> {
    if hex.len() % 2 != 0 {
        anyhow::bail!("kunci hex tidak valid");
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .map_err(|_| anyhow::anyhow!("kunci hex tidak valid"))
        })
        .collect()
}

/// Dekripsi payload info Savetube: base64(IV 16 byte || AES-128-CBC
/// ciphertext PKCS7) -> JSON (port decryptInfo, WebCrypto -> aes/cbc).
pub fn decrypt_savetube_info(data_b64: &str, key_hex: &str) -> anyhow::Result<Value> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_b64.replace(char::is_whitespace, ""))
        .map_err(|_| anyhow::anyhow!("payload Savetube bukan base64 valid"))?;
    if bytes.len() < 17 {
        anyhow::bail!("payload Savetube terlalu pendek");
    }
    let key = hex_to_bytes(key_hex)?;
    if key.len() != 16 {
        anyhow::bail!("kunci Savetube harus 16 byte");
    }
    let (iv, ciphertext) = bytes.split_at(16);
    let key_arr: [u8; 16] = key.as_slice().try_into().unwrap();
    let iv_arr: [u8; 16] = iv.try_into().unwrap();
    let plain = cbc::Decryptor::<aes::Aes128>::new((&key_arr).into(), (&iv_arr).into())
        .decrypt_padded_vec::<cipher::block_padding::Pkcs7>(ciphertext)
        .map_err(|_| {
            anyhow::anyhow!(
                "gagal mendekripsi payload Savetube (kunci AES/format mungkin berubah)"
            )
        })?;
    Ok(serde_json::from_slice(&plain)?)
}

#[derive(Debug, Clone)]
#[allow(dead_code)] // field lengkap hasil porting, sebagian belum ditampilkan
pub struct SavetubeFormat {
    pub quality: String,
    pub label: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SavetubeInfo {
    pub title: Option<String>,
    pub key: Option<String>,
    pub video_formats: Vec<SavetubeFormat>,
    pub audio_formats: Vec<SavetubeFormat>,
}

fn parse_formats(v: Option<&Value>) -> Vec<SavetubeFormat> {
    v.and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    let quality = f
                        .get("quality")
                        .and_then(|q| {
                            q.as_str()
                                .map(|s| s.to_string())
                                .or_else(|| q.as_u64().map(|n| n.to_string()))
                        })
                        .or_else(|| {
                            f.get("height")
                                .and_then(|h| h.as_u64())
                                .map(|n| n.to_string())
                        })?;
                    Some(SavetubeFormat {
                        quality,
                        label: text_of(f.get("label")).unwrap_or_default(),
                        url: text_of(f.get("url")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_savetube_info(info: &Value) -> SavetubeInfo {
    SavetubeInfo {
        title: text_of(info.get("title")),
        key: text_of(info.get("key")),
        video_formats: parse_formats(info.get("video_formats")),
        audio_formats: parse_formats(info.get("audio_formats")),
    }
}

/// Pilih format terbaik: video tertinggi <= 720p, audio tertinggi.
pub fn pick_format<'a>(formats: &'a [SavetubeFormat], video: bool) -> Option<&'a SavetubeFormat> {
    let q = |f: &SavetubeFormat| f.quality.parse::<u64>().unwrap_or(0);
    if video {
        formats
            .iter()
            .filter(|f| q(f) <= 720)
            .max_by_key(|f| q(f))
            .or_else(|| formats.iter().min_by_key(|f| q(f)))
    } else {
        formats.iter().max_by_key(|f| q(f))
    }
}

fn savetube_headers(req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    req.header(
        "User-Agent",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36",
    )
    .header("Accept", "application/json, text/plain, */*")
    .header("Origin", SAVETUBE_ORIGIN)
    .header("Referer", format!("{SAVETUBE_ORIGIN}/"))
    .header("Accept-Language", "id-ID,id;q=0.9,en-US;q=0.8,en;q=0.7")
}

/// Ambil URL unduhan YouTube via Savetube (random CDN -> /v2/info
/// terenkripsi -> /download bila format belum punya URL langsung).
pub async fn fetch_savetube(video_url: &str, video: bool) -> anyhow::Result<(Option<String>, String)> {
    let client = http_client(60)?;
    // 1. CDN acak.
    let cdn_json: Value = client
        .get(SAVETUBE_RANDOM_CDN)
        .header("Referer", format!("{SAVETUBE_ORIGIN}/"))
        .send()
        .await?
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("Savetube: respons CDN tidak valid"))?;
    let cdn = text_of(cdn_json.get("cdn"))
        .filter(|h| {
            h.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
                && h.contains('.')
        })
        .ok_or_else(|| anyhow::anyhow!("Savetube tidak mengembalikan host CDN valid"))?;
    let base = format!("https://{cdn}");

    // 2. Info terenkripsi.
    let info_resp: Value = savetube_headers(client.post(format!("{base}/v2/info")))
        .json(&serde_json::json!({ "url": video_url }))
        .send()
        .await?
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("Savetube: respons info tidak valid"))?;
    if info_resp.get("status").and_then(|v| v.as_bool()) != Some(true) {
        let msg = text_of(info_resp.get("message"))
            .unwrap_or_else(|| "Savetube menolak permintaan".to_string());
        anyhow::bail!("Savetube: {msg}");
    }
    let payload = text_of(info_resp.get("data"))
        .ok_or_else(|| anyhow::anyhow!("Savetube: payload info kosong"))?;
    let info = parse_savetube_info(&decrypt_savetube_info(&payload, SAVETUBE_KEY_HEX)?);

    // 3. Pilih format, resolve URL bila perlu.
    let formats = if video {
        &info.video_formats
    } else {
        &info.audio_formats
    };
    let format = pick_format(formats, video)
        .ok_or_else(|| anyhow::anyhow!("Savetube: tidak ada format tersedia"))?
        .clone();
    if let Some(url) = format.url {
        return Ok((info.title, url));
    }
    let key = info
        .key
        .ok_or_else(|| anyhow::anyhow!("Savetube: kunci unduhan tidak ada"))?;
    let dl_resp: Value = savetube_headers(client.post(format!("{base}/download")))
        .json(&serde_json::json!({
            "downloadType": if video { "video" } else { "audio" },
            "quality": format.quality,
            "key": key,
        }))
        .send()
        .await?
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("Savetube: respons download tidak valid"))?;
    let url = dl_resp
        .get("data")
        .and_then(|d| text_of(d.get("downloadUrl")))
        .ok_or_else(|| {
            let msg = text_of(dl_resp.get("message"))
                .unwrap_or_else(|| "Savetube tidak mengembalikan URL unduhan".to_string());
            anyhow::anyhow!("Savetube: {msg}")
        })?;
    Ok((info.title, url))
}

// ---------------------------------------------------------------------------
// Screenshot via Microlink (port scrapers/microlink/screenshot.js)
// ---------------------------------------------------------------------------

const MICROLINK_ENDPOINT: &str = "https://api.microlink.io/";

#[derive(Debug, Clone)]
#[allow(dead_code)] // field lengkap hasil porting, sebagian belum ditampilkan
pub struct Screenshot {
    pub url: String,
    pub width: Option<u64>,
    pub height: Option<u64>,
}

pub fn parse_microlink(json: &Value) -> anyhow::Result<Screenshot> {
    if json.get("status").and_then(|v| v.as_str()) != Some("success") {
        let msg = text_of(json.get("message"))
            .unwrap_or_else(|| "Microlink mengembalikan respons gagal".to_string());
        anyhow::bail!("Microlink: {msg}");
    }
    let shot = json.get("data").and_then(|d| d.get("screenshot"));
    let url = text_of(shot.and_then(|s| s.get("url")))
        .and_then(|u| resolve_http_url(&u, MICROLINK_ENDPOINT))
        .ok_or_else(|| anyhow::anyhow!("Microlink tidak mengembalikan URL screenshot valid"))?;
    // URL hasil tidak boleh menunjuk alamat internal (port parseScreenshot).
    let parsed = reqwest::Url::parse(&url).map_err(|_| anyhow::anyhow!("URL screenshot tidak valid"))?;
    if parsed.host_str().map(is_private_host).unwrap_or(true) {
        anyhow::bail!("Microlink mengembalikan URL screenshot internal");
    }
    Ok(Screenshot {
        url,
        width: count_of(shot.and_then(|s| s.get("width"))),
        height: count_of(shot.and_then(|s| s.get("height"))),
    })
}

/// Preset perangkat screenshot (port DEVICE_PRESETS versi JS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DevicePreset {
    pub name: &'static str,
    pub label: &'static str,
    pub width: u32,
    pub height: u32,
    pub is_mobile: bool,
}

pub const DEVICE_PRESETS: &[DevicePreset] = &[
    DevicePreset { name: "desktop", label: "Desktop", width: 1366, height: 768, is_mobile: false },
    DevicePreset { name: "tablet", label: "Tablet", width: 768, height: 1024, is_mobile: true },
    DevicePreset { name: "phone", label: "Phone", width: 390, height: 844, is_mobile: true },
];

pub fn device_preset(name: &str) -> Option<DevicePreset> {
    let key = match name.to_lowercase().as_str() {
        "hp" | "mobile" => "phone".to_string(),
        other => other.to_string(),
    };
    DEVICE_PRESETS.iter().find(|d| d.name == key).copied()
}

/// Parse argumen .ssweb: `[desktop|tablet|phone|all] <url>`.
/// Tanpa preset = desktop. "all" = ketiga preset (urutan JS:
/// desktop, tablet, phone). Error berisi contoh pemakaian.
pub fn parse_ssweb_args(args: &[String]) -> Result<(Vec<DevicePreset>, String), String> {
    let usage = "Contoh: .ssweb https://example.com | .ssweb phone https://example.com | .ssweb all https://example.com";
    let Some(first) = args.first() else {
        return Err(usage.into());
    };
    let lower = first.to_lowercase();
    if lower == "all" || device_preset(&lower).is_some() {
        let Some(url) = args.get(1) else {
            return Err(usage.into());
        };
        let devices = if lower == "all" {
            DEVICE_PRESETS.to_vec()
        } else {
            vec![device_preset(&lower).unwrap()]
        };
        Ok((devices, url.clone()))
    } else {
        Ok((vec![DEVICE_PRESETS[0]], first.clone()))
    }
}

/// Screenshot satu preset perangkat via Microlink.
pub async fn fetch_screenshot_preset(
    target: &str,
    device: DevicePreset,
) -> anyhow::Result<Screenshot> {
    let parsed = validate_public_url(target).map_err(|e| anyhow::anyhow!(e))?;
    let client = http_client(90)?;
    let json: Value = client
        .get(MICROLINK_ENDPOINT)
        .query(&[
            ("url", parsed.as_str()),
            ("screenshot", "true"),
            ("meta", "false"),
            ("viewport.width", &device.width.to_string()),
            ("viewport.height", &device.height.to_string()),
            ("viewport.isMobile", &device.is_mobile.to_string()),
        ])
        .send()
        .await?
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("Microlink: respons bukan JSON"))?;
    parse_microlink(&json)
}

// ---------------------------------------------------------------------------
// Metadata halaman (port scrapers/page + extractors/metadata.js)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
#[allow(dead_code)] // field lengkap hasil porting, sebagian belum ditampilkan
pub struct PageMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub canonical: Option<String>,
    pub favicon: Option<String>,
    pub og_title: Option<String>,
    pub og_description: Option<String>,
    pub og_image: Option<String>,
    pub links: usize,
    pub images: usize,
    /// 10 link teratas (dedup, absolut) untuk ditampilkan .scrape.
    pub top_links: Vec<PageLink>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLink {
    pub url: String,
    pub text: String,
}

fn clean(s: &str) -> Option<String> {
    let text = s.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// Ambil nilai atribut dari potongan tag HTML (name=".." / name='..' / name=..).
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let mut search = 0;
    while let Some(pos) = lower[search..].find(name) {
        let start = search + pos;
        // Pastikan nama atribut berdiri sendiri (bukan bagian atribut lain).
        let before_ok = start == 0
            || matches!(lower.as_bytes()[start - 1], b' ' | b'\t' | b'\n' | b'<');
        let after = &tag[start + name.len()..];
        let after_trim = after.trim_start();
        if before_ok && after_trim.starts_with('=') {
            let value = after_trim[1..].trim_start();
            if let Some(rest) = value.strip_prefix('"') {
                return rest.split('"').next().map(|s| s.to_string());
            }
            if let Some(rest) = value.strip_prefix('\'') {
                return rest.split('\'').next().map(|s| s.to_string());
            }
            return value
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .map(|s| s.to_string());
        }
        search = start + name.len();
    }
    None
}

/// Semua tag `<nama ...>` dalam HTML (kasar, cukup untuk metadata).
fn tags<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let lower = html.to_lowercase();
    let needle = format!("<{name}");
    let mut out = Vec::new();
    let mut search = 0;
    while let Some(pos) = lower[search..].find(&needle) {
        let start = search + pos;
        let after = start + needle.len();
        // Karakter berikutnya harus pemisah, bukan huruf (mis. <metadata).
        let boundary = lower[after..]
            .chars()
            .next()
            .map(|c| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(false);
        if boundary {
            if let Some(end) = html[start..].find('>') {
                out.push(&html[start..start + end + 1]);
                search = start + end + 1;
                continue;
            }
        }
        search = after;
    }
    out
}

fn meta_content(html: &str, key_attr: &str, key: &str) -> Option<String> {
    tags(html, "meta").into_iter().find_map(|tag| {
        let k = attr(tag, key_attr)?;
        if k.eq_ignore_ascii_case(key) {
            attr(tag, "content").and_then(|c| clean(&c))
        } else {
            None
        }
    })
}

fn strip_tags(fragment: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in fragment.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Daftar link halaman (port extractors/html.js: extractLinks):
/// href kosong/# dilewati, URL di-resolve absolut, dedup,
/// skema non-http(s) dibuang.
pub fn extract_links(html: &str, base_url: &str) -> Vec<PageLink> {
    let lower = html.to_lowercase();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut search = 0;
    while let Some(pos) = lower[search..].find("<a") {
        let start = search + pos;
        let after = start + 2;
        let boundary = lower[after..]
            .chars()
            .next()
            .map(|c| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(false);
        if !boundary {
            search = after;
            continue;
        }
        let Some(open_end) = html[start..].find('>').map(|e| start + e + 1) else {
            break;
        };
        let tag = &html[start..open_end];
        let close = lower[open_end..]
            .find("</a>")
            .map(|e| open_end + e)
            .unwrap_or(open_end);
        search = close.max(open_end);
        let Some(href) = attr(tag, "href") else { continue };
        let href = href.trim();
        if href.is_empty() || href.starts_with('#') {
            continue;
        }
        let Some(url) = resolve_http_url(href, base_url) else {
            continue;
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        let text = clean(&strip_tags(&html[open_end..close])).unwrap_or_default();
        out.push(PageLink { url, text });
    }
    out
}

/// Ekstrak metadata dari HTML (port extractMetadata, tanpa cheerio).
pub fn extract_metadata(html: &str, base_url: &str) -> PageMetadata {
    let lower = html.to_lowercase();
    let title = lower
        .find("<title")
        .and_then(|start| {
            let open_end = html[start..].find('>')? + start + 1;
            let close = lower[open_end..].find("</title>")? + open_end;
            clean(&html[open_end..close])
        });
    let canonical = tags(html, "link").into_iter().find_map(|tag| {
        let rel = attr(tag, "rel")?;
        if rel.eq_ignore_ascii_case("canonical") {
            attr(tag, "href").and_then(|h| resolve_http_url(&h, base_url))
        } else {
            None
        }
    });
    let favicon = tags(html, "link").into_iter().find_map(|tag| {
        let rel = attr(tag, "rel")?;
        if rel.split_whitespace().any(|r| r.eq_ignore_ascii_case("icon")) {
            attr(tag, "href").and_then(|h| resolve_http_url(&h, base_url))
        } else {
            None
        }
    });
    let og_title = meta_content(html, "property", "og:title");
    PageMetadata {
        title: title.or_else(|| og_title.clone()),
        description: meta_content(html, "name", "description")
            .or_else(|| meta_content(html, "property", "og:description")),
        language: tags(html, "html")
            .first()
            .and_then(|tag| attr(tag, "lang"))
            .and_then(|l| clean(&l)),
        canonical,
        favicon,
        og_title,
        og_description: meta_content(html, "property", "og:description"),
        og_image: meta_content(html, "property", "og:image")
            .and_then(|u| resolve_http_url(&u, base_url)),
        links: tags(html, "a")
            .iter()
            .filter(|tag| attr(tag, "href").is_some())
            .count(),
        images: tags(html, "img").len(),
        top_links: extract_links(html, base_url).into_iter().take(10).collect(),
    }
}

/// Ambil halaman HTML publik (cap 2 MB) + metadata-nya (port page.scrape).
pub async fn fetch_page_metadata(target: &str) -> anyhow::Result<(String, u16, PageMetadata)> {
    let parsed = validate_public_url(target).map_err(|e| anyhow::anyhow!(e))?;
    let client = http_client(30)?;
    let mut resp = client
        .get(parsed.clone())
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36",
        )
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .send()
        .await?;
    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if !content_type.contains("html") && !content_type.contains("xml") {
        anyhow::bail!(
            "bukan dokumen HTML (content-type: {})",
            if content_type.is_empty() { "tidak diketahui" } else { &content_type }
        );
    }
    const MAX_BYTES: usize = 2 * 1024 * 1024;
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    let html = String::from_utf8_lossy(&bytes);
    Ok((final_url.clone(), status, extract_metadata(&html, &final_url)))
}

// ---------------------------------------------------------------------------
// Headers halaman (port scrapers/page: fetchPage)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PageHeaders {
    pub status: u16,
    pub final_url: String,
    /// Header terpilih (nama lowercase, nilai), urutan tampil tetap.
    pub headers: Vec<(String, String)>,
}

const KEY_HEADERS: &[&str] = &[
    "content-type",
    "content-length",
    "server",
    "x-powered-by",
    "cache-control",
    "etag",
    "last-modified",
    "date",
    "cf-ray",
    "location",
];

/// Ambil status + header kunci sebuah URL publik. Redirect diikuti
/// (maks 5, tiap hop divalidasi anti-SSRF oleh http_client); body
/// tidak diunduh. Content-Length dari header, atau ukuran body
/// terunduh terpotong bila header tidak ada — di sini hanya header.
pub async fn fetch_headers(target: &str) -> anyhow::Result<PageHeaders> {
    let parsed = validate_public_url(target).map_err(|e| anyhow::anyhow!(e))?;
    let client = http_client(30)?;
    let resp = client
        .get(parsed)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36",
        )
        .send()
        .await?;
    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let mut headers = Vec::new();
    for name in KEY_HEADERS {
        if let Some(v) = resp.headers().get(*name).and_then(|v| v.to_str().ok()) {
            headers.push((name.to_string(), v.to_string()));
        }
    }
    // Content-Length kadang hanya ada di resp.content_length().
    if !headers.iter().any(|(n, _)| n == "content-length") {
        if let Some(len) = resp.content_length() {
            headers.push(("content-length".into(), len.to_string()));
        }
    }
    Ok(PageHeaders { status, final_url, headers })
}

/// Format hasil .headers untuk WhatsApp.
pub fn format_headers(info: &PageHeaders) -> String {
    let mut text = format!(
        "📡 *Headers*\n\n*🔗 URL:* {}\n*📶 Status:* {}",
        info.final_url, info.status
    );
    for (name, value) in &info.headers {
        let label = match name.as_str() {
            "content-type" => "Content-Type",
            "content-length" => "Content-Length",
            "server" => "Server",
            "x-powered-by" => "X-Powered-By",
            "cache-control" => "Cache-Control",
            "etag" => "ETag",
            "last-modified" => "Last-Modified",
            "date" => "Date",
            "cf-ray" => "CF-Ray",
            "location" => "Location",
            other => other,
        };
        let shown = if name == "content-length" {
            value
                .parse::<f64>()
                .map(|n| format!("{} ({:.1} KB)", value, n / 1024.0))
                .unwrap_or_else(|_| value.clone())
        } else {
            value.clone()
        };
        text += &format!("\n*🧾 {label}:* {shown}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use cipher::BlockModeEncrypt;

    #[test]
    fn ssrf_ditolak() {
        for u in [
            "http://127.0.0.1/admin",
            "http://10.0.0.1/",
            "http://172.16.0.1/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[fd00::1]/",
            "http://[fe80::1]/",
            "http://localhost:8080/",
            "http://foo.local/",
            "http://metadata.google.internal/",
            "http://intranet/",
            "https://user:pass@example.com/",
            "file:///etc/passwd",
            "gopher://example.com/",
        ] {
            assert!(validate_public_url(u).is_err(), "{u}");
        }
        assert!(validate_public_url("https://example.com/path").is_ok());
        assert!(validate_public_url("example.com/path").is_ok());
        assert!(validate_public_url("https://8.8.8.8/").is_ok());
        assert!(validate_public_url("https://[64:ff9b::a9fe:a9fe]/").is_err());
        assert!(validate_public_url("https://[2002:7f00:1::]/").is_err());
    }

    #[test]
    fn parse_tikwm_fixture() {
        let json = serde_json::json!({
            "code": 0, "msg": "success",
            "data": {
                "id": "7720189789248539910", "title": "Hello world",
                "play": "https://www.tikwm.com/video/media/play/1.mp4",
                "hdplay": "/video/media/hdplay/1.mp4", "size": 100, "hd_size": 400,
                "music": "https://cdn.example.com/music.mp3",
                "music_info": {"title": "Song", "play": "https://cdn.example.com/music.mp3"},
                "play_count": 1000, "digg_count": 50, "comment_count": 5, "share_count": 2,
                "author": {"unique_id": "sipaling8005", "nickname": "Si Paling"}
            }
        });
        let d = parse_tikwm(&json).unwrap();
        assert_eq!(d.title.as_deref(), Some("Hello world"));
        assert_eq!(
            d.play_hd.as_deref(),
            Some("https://www.tikwm.com/video/media/hdplay/1.mp4")
        );
        assert_eq!(d.author_username.as_deref(), Some("sipaling8005"));
        assert_eq!(d.likes, Some(50));
        assert!(d.images.is_empty());

        // Slideshow + URL javascript dibuang.
        let mut slide = json.clone();
        slide["data"]["images"] = serde_json::json!([
            "https://cdn.example.com/1.jpg", "/img/2.jpg", "javascript:alert(1)"
        ]);
        let d = parse_tikwm(&slide).unwrap();
        assert_eq!(
            d.images,
            vec![
                "https://cdn.example.com/1.jpg".to_string(),
                "https://www.tikwm.com/img/2.jpg".to_string()
            ]
        );

        // Error provider.
        let err = parse_tikwm(&serde_json::json!({"code": -1, "msg": "Url parsing is failed!"}))
            .unwrap_err();
        assert!(err.to_string().contains("Url parsing"));
    }

    #[test]
    fn savetube_crypto_roundtrip() {
        // Enkripsi seperti tests/savetube.test.js, dekripsi pakai port Rust.
        let info = serde_json::json!({
            "id": "abc123", "title": "Demo", "key": "download-key",
            "video_formats": [
                {"quality": "720", "label": "720p", "url": "https://cdn.example.com/720.mp4"},
                {"quality": "360", "label": "360p", "url": null},
                {"quality": "1080", "label": "1080p", "url": null}
            ],
            "audio_formats": [{"quality": "128", "label": "128kbps", "url": null}]
        });
        let key = hex_to_bytes(SAVETUBE_KEY_HEX).unwrap();
        let iv = [7u8; 16];
        let key_arr: [u8; 16] = key.as_slice().try_into().unwrap();
        let cipher = cbc::Encryptor::<aes::Aes128>::new((&key_arr).into(), (&iv).into())
            .encrypt_padded_vec::<cipher::block_padding::Pkcs7>(
                serde_json::to_string(&info).unwrap().as_bytes(),
            );
        let mut joined = iv.to_vec();
        joined.extend_from_slice(&cipher);
        let b64 = base64::engine::general_purpose::STANDARD.encode(joined);

        let decrypted = decrypt_savetube_info(&b64, SAVETUBE_KEY_HEX).unwrap();
        assert_eq!(decrypted, info);
        let parsed = parse_savetube_info(&decrypted);
        assert_eq!(parsed.title.as_deref(), Some("Demo"));
        // Video: tertinggi <= 720 (bukan 1080).
        assert_eq!(pick_format(&parsed.video_formats, true).unwrap().quality, "720");
        assert_eq!(pick_format(&parsed.audio_formats, false).unwrap().quality, "128");
        // Payload rusak ditolak.
        assert!(decrypt_savetube_info("bukan-base64!!", SAVETUBE_KEY_HEX).is_err());
    }

    #[test]
    fn parse_microlink_fixture() {
        let json = serde_json::json!({
            "status": "success",
            "data": {"screenshot": {
                "url": "https://iad.microlink.io/abc.png",
                "width": 2732, "height": 1536, "size": 254395, "type": "png"
            }}
        });
        let shot = parse_microlink(&json).unwrap();
        assert_eq!(shot.url, "https://iad.microlink.io/abc.png");
        assert_eq!(shot.width, Some(2732));
        // URL internal ditolak.
        let evil = serde_json::json!({
            "status": "success",
            "data": {"screenshot": {"url": "http://127.0.0.1/shot.png"}}
        });
        assert!(parse_microlink(&evil).is_err());
        let fail = serde_json::json!({"status": "fail", "message": "blocked"});
        assert!(parse_microlink(&fail).unwrap_err().to_string().contains("blocked"));
    }

    #[test]
    fn extract_metadata_fixture() {
        let html = r#"<!DOCTYPE html><html lang="id"><head>
            <title>  Contoh   Judul </title>
            <meta name="description" content="Deskripsi contoh">
            <meta property="og:title" content="Judul OG">
            <meta property="og:image" content="/img/og.jpg">
            <link rel="canonical" href="https://example.com/contoh">
            <link rel="icon" href="/favicon.ico">
            </head><body>
            <a href="/a">A</a><a href="https://example.com/b">B</a><a>tanpa href</a>
            <img src="/1.jpg"><img src="/2.jpg">
            </body></html>"#;
        let m = extract_metadata(html, "https://example.com/contoh");
        assert_eq!(m.title.as_deref(), Some("Contoh Judul"));
        assert_eq!(m.description.as_deref(), Some("Deskripsi contoh"));
        assert_eq!(m.language.as_deref(), Some("id"));
        assert_eq!(m.og_title.as_deref(), Some("Judul OG"));
        assert_eq!(m.og_image.as_deref(), Some("https://example.com/img/og.jpg"));
        assert_eq!(m.favicon.as_deref(), Some("https://example.com/favicon.ico"));
        assert_eq!(m.links, 2);
        assert_eq!(m.images, 2);
    }

    #[test]
    fn parse_ssweb_preset() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (d, u) = parse_ssweb_args(&a(&["https://example.com"])).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].name, "desktop");
        assert_eq!((d[0].width, d[0].height, d[0].is_mobile), (1366, 768, false));
        assert_eq!(u, "https://example.com");
        let (d, _) = parse_ssweb_args(&a(&["phone", "example.com"])).unwrap();
        assert_eq!((d[0].name, d[0].width, d[0].height, d[0].is_mobile), ("phone", 390, 844, true));
        let (d, _) = parse_ssweb_args(&a(&["TABLET", "example.com"])).unwrap();
        assert_eq!((d[0].width, d[0].height), (768, 1024));
        let (d, u) = parse_ssweb_args(&a(&["all", "example.com"])).unwrap();
        assert_eq!(d.iter().map(|x| x.name).collect::<Vec<_>>(), ["desktop", "tablet", "phone"]);
        assert_eq!(u, "example.com");
        assert!(parse_ssweb_args(&a(&[])).is_err());
        assert!(parse_ssweb_args(&a(&["phone"])).is_err());
        assert!(parse_ssweb_args(&a(&["all"])).is_err());
    }

    #[test]
    fn extract_links_fixture() {
        let html = r##"<body>
            <a href="/a"> Halaman <b>A</b> </a>
            <a href="https://example.com/a">duplikat</a>
            <a href="#frag">anchor</a>
            <a href="javascript:alert(1)">jahat</a>
            <a href="mailto:x@example.com">email</a>
            <a href="relatif">Relatif</a>
            <a>tanpa href</a>
            <abbr title="x">bukan link</abbr>
        </body>"##;
        let links = extract_links(html, "https://example.com/dir/page");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].url, "https://example.com/a");
        assert_eq!(links[0].text, "Halaman A");
        assert_eq!(links[1].url, "https://example.com/dir/relatif");
        assert_eq!(links[1].text, "Relatif");
    }

    #[test]
    fn format_headers_fixture() {
        let info = PageHeaders {
            status: 200,
            final_url: "https://example.com/akhir".into(),
            headers: vec![
                ("content-type".into(), "text/html; charset=utf-8".into()),
                ("content-length".into(), "2048".into()),
                ("server".into(), "nginx".into()),
            ],
        };
        let text = format_headers(&info);
        assert!(text.contains("*🔗 URL:* https://example.com/akhir"));
        assert!(text.contains("*📶 Status:* 200"));
        assert!(text.contains("*🧾 Content-Type:* text/html; charset=utf-8"));
        assert!(text.contains("*🧾 Content-Length:* 2048 (2.0 KB)"));
        assert!(text.contains("*🧾 Server:* nginx"));
    }

    #[test]
    fn range_math() {
        assert_eq!(parse_content_range("bytes 0-1048575/5242880"), Some((0, 1048575, Some(5242880))));
        assert_eq!(parse_content_range("bytes 100-199/*"), Some((100, 199, None)));
        assert_eq!(parse_content_range("items 0-1/2"), None);
        assert_eq!(parallel_parts(1024 * 1024), 2);
        assert_eq!(parallel_parts(5 * 1024 * 1024), 5);
        assert_eq!(parallel_parts(64 * 1024 * 1024), 8);
        // Split menutupi rentang persis, tanpa celah.
        for (start, end, parts) in [(0u64, 99u64, 8usize), (1048576, 5242879, 4), (5, 5, 8)] {
            let ranges = split_ranges(start, end, parts);
            assert_eq!(ranges.first().unwrap().0, start);
            assert_eq!(ranges.last().unwrap().1, end);
            for w in ranges.windows(2) {
                assert_eq!(w[0].1 + 1, w[1].0);
            }
            let covered: u64 = ranges.iter().map(|(a, b)| b + 1 - a).sum();
            assert_eq!(covered, end + 1 - start);
        }
        // Reassemble urutan acak + tolak potongan kurang.
        let data: Vec<u8> = (0..100u8).collect();
        let parts: Vec<((u64, u64), Vec<u8>)> = split_ranges(0, 99, 4)
            .into_iter()
            .rev()
            .map(|(a, b)| ((a, b), data[a as usize..=b as usize].to_vec()))
            .collect();
        assert_eq!(reassemble_ranges(parts, 100).unwrap(), data);
        let short = vec![((0u64, 49u64), vec![0u8; 50])];
        assert!(reassemble_ranges(short, 100).is_err());
    }

    /// Server HTTP lokal (std::net) yang menghormati Range,
    /// untuk membuktikan unduhan paralel menyusun file utuh.
    fn mock_range_server(data: Vec<u8>, honor_range: bool) -> (String, std::sync::Arc<Mutex<usize>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = std::sync::Arc::new(Mutex::new(0usize));
        let hits_thread = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let data = data.clone();
                let hits = hits_thread.clone();
                std::thread::spawn(move || {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                    *hits.lock().unwrap() += 1;
                    let range = req.lines().find_map(|l| {
                        l.strip_prefix("range: bytes=").map(|r| {
                            let (a, b) = r.trim().split_once('-').unwrap();
                            (a.parse::<usize>().unwrap(), b.parse::<usize>().ok())
                        })
                    });
                    let total = data.len();
                    let (status, body, extra) = match (honor_range, range) {
                        (true, Some((start, end))) => {
                            let end = end.unwrap_or(total - 1).min(total - 1);
                            (
                                "206 Partial Content",
                                &data[start..=end],
                                format!("Content-Range: bytes {start}-{end}/{total}\r\n"),
                            )
                        }
                        _ => ("200 OK", &data[..], String::new()),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(body);
                });
            }
        });
        (format!("http://{addr}/file.bin"), hits)
    }

    #[tokio::test]
    async fn download_paralel_mock() {
        // 3,5 MiB pola deterministik: probe 1 MiB + sisa paralel.
        let data: Vec<u8> = (0..(3 * 1024 * 1024 + 512 * 1024))
            .map(|i| (i % 251) as u8)
            .collect();
        let (url, hits) = mock_range_server(data.clone(), true);
        let got = download_bytes_inner(reqwest::Url::parse(&url).unwrap(), 64 * 1024 * 1024)
            .await
            .unwrap();
        assert_eq!(got, data);
        // Probe + minimal 2 potongan paralel.
        assert!(*hits.lock().unwrap() >= 3, "hits={}", hits.lock().unwrap());
    }

    #[tokio::test]
    async fn download_tanpa_range_mock() {
        let data: Vec<u8> = (0..500_000).map(|i| (i % 241) as u8).collect();
        let (url, hits) = mock_range_server(data.clone(), false);
        let got = download_bytes_inner(reqwest::Url::parse(&url).unwrap(), 64 * 1024 * 1024)
            .await
            .unwrap();
        assert_eq!(got, data);
        assert_eq!(*hits.lock().unwrap(), 1);
    }

    /// Benchmark manual: cargo test bench_download -- --ignored --nocapture
    /// (Di VM dev gagal UnknownIssuer karena proxy MITM; jalan di
    /// mesin dengan internet langsung seperti tame-crow.)
    #[tokio::test]
    #[ignore]
    async fn bench_download_live() {
        let url = "https://upload.wikimedia.org/wikipedia/commons/3/3f/Walking_tiger_female.jpg";
        let t = std::time::Instant::now();
        let got = download_bytes(url, 64 * 1024 * 1024).await.unwrap();
        println!(
            "download_bytes: {} byte dalam {:.2}s ({:.2} MB/s)",
            got.len(),
            t.elapsed().as_secs_f64(),
            got.len() as f64 / 1048576.0 / t.elapsed().as_secs_f64()
        );
    }

    #[tokio::test]
    async fn download_kecil_range_mock() {
        // Di bawah probe: satu request 206 langsung selesai.
        let data: Vec<u8> = (0..100_000).map(|i| (i % 239) as u8).collect();
        let (url, hits) = mock_range_server(data.clone(), true);
        let got = download_bytes_inner(reqwest::Url::parse(&url).unwrap(), 64 * 1024 * 1024)
            .await
            .unwrap();
        assert_eq!(got, data);
        assert_eq!(*hits.lock().unwrap(), 1);
    }
}
