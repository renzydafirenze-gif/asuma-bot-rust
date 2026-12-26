//! Paket OSINT sumber publik (order Renzy 2026-12-20, lanjutan
//! konversi 788: kategori osint 36 + stalker 13 yang dulu di-skip).
//! Semua tanpa API key: scrape halaman publik atau endpoint
//! keyless (ipwho.is, RDAP rdap.org, DNS-over-HTTPS Cloudflare,
//! certspotter/crt.sh, archive.org, Roblox/Enka public API,
//! GoPay games user-account). Hasil berbasis status HTTP dilabeli
//! jujur ("mungkin") bila ambigu (403/429/login wall).
//!
//! Sengaja TIDAK dibuat (doxing/data pribadi/breach):
//! ceknik/nikparser, ceknomor, cekwa/wastalk/cekprofil (lookup
//! pemilik nomor), cekplat (data kendaraan-pemilik), cekpass
//! (data breach), laporpenipu (DB laporan pihak ketiga).
//! Tidak andal tanpa key/login (dicek live 2026-12-20):
//! mlstalk/stalkml (api.isan.eu.org 500), discordstalk (perlu
//! token bot), pintereststalk (tanpa og/meta publik),
//! countrystalk (restcountries v3.1 deprecated), cekup/cekvn/
//! cekvideo/cekzip/cekexe/cekapk/cekdokumen (bukan OSINT publik),
//! cekgempa/cekcuaca/cekch/cekgrup/idgrup/ceksaluran (sudah ada
//! padanannya: .gempa/.cuaca/.inspect/groupinfo).

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::time::Duration;

use serde_json::Value;

use crate::lib::handle::Ctx;
use crate::lib::scrape;

pub const COMMANDS: &[&str] = &[
    "menuosint",
    "username", "cekusername", "cekuser",
    "cekip", "ipinfo",
    "whois", "cekdomain", "domaininfo",
    "dns", "cekdns",
    "cekemail", "emailinfo",
    "subdomain", "ceksub",
    "cekssl", "sslinfo",
    "wayback", "archive",
    "githubuser", "stalkgithub", "ghstalk",
    "igstalk", "cekig", "instagramstalk",
    "ttstalk", "tiktokstalk", "stalktt",
    "ytstalk", "youtubestalk", "stalkyt",
    "robloxstalk", "robloxplayer", "robloxsearch",
    "ffstalk", "cekff",
    "genshinstalk", "cekgenshin",
    "cekshort", "expandurl", "unshort",
    "dork", "googledork",
    "lookup",
    "cekweb",
];

const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";
const MOBILE_UA: &str =
    "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Mobile Safari/537.36";

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    if cmd != "menuosint" && cmd != "dork" && cmd != "googledork" {
        let _ = ctx.m.react("⏳").await;
    }
    match cmd {
        "menuosint" => ctx.reply(menu_osint(ctx)).await?,
        "username" | "cekusername" | "cekuser" => username_cmd(ctx).await?,
        "cekip" | "ipinfo" => cekip_cmd(ctx).await?,
        "whois" | "cekdomain" | "domaininfo" => whois_cmd(ctx).await?,
        "dns" | "cekdns" => dns_cmd(ctx).await?,
        "cekemail" | "emailinfo" => cekemail_cmd(ctx).await?,
        "subdomain" | "ceksub" => subdomain_cmd(ctx).await?,
        "cekssl" | "sslinfo" => cekssl_cmd(ctx).await?,
        "wayback" | "archive" => wayback_cmd(ctx).await?,
        "githubuser" | "stalkgithub" | "ghstalk" => github_cmd(ctx).await?,
        "igstalk" | "cekig" | "instagramstalk" => ig_cmd(ctx).await?,
        "ttstalk" | "tiktokstalk" | "stalktt" => tt_cmd(ctx).await?,
        "ytstalk" | "youtubestalk" | "stalkyt" => yt_cmd(ctx).await?,
        "robloxstalk" | "robloxplayer" | "robloxsearch" => roblox_cmd(ctx).await?,
        "ffstalk" | "cekff" => ff_cmd(ctx).await?,
        "genshinstalk" | "cekgenshin" => genshin_cmd(ctx).await?,
        "cekshort" | "expandurl" | "unshort" => cekshort_cmd(ctx).await?,
        "dork" | "googledork" => dork_cmd(ctx).await?,
        "lookup" => lookup_cmd(ctx).await?,
        "cekweb" => cekweb_cmd(ctx).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn menu_osint(ctx: &Ctx) -> String {
    let p = &ctx.used_prefix;
    format!(
        "🕵️ *MENU OSINT* 💎 Premium (sumber publik, tanpa API key)\n\n\
         • `{p}username <nama>` — cek username di 40+ platform\n\
         • `{p}cekip <ip>` — info IP (negara/ISP/koordinat)\n\
         • `{p}whois <domain>` — data registrasi domain (RDAP)\n\
         • `{p}dns <domain>` — record DNS (A/AAAA/MX/TXT/NS)\n\
         • `{p}cekemail <email>` — format + MX + email sekali pakai\n\
         • `{p}subdomain <domain>` — subdomain dari log sertifikat\n\
         • `{p}cekssl <domain>` — sertifikat SSL + masa berlaku\n\
         • `{p}wayback <url>` — arsip web.archive.org\n\
         • `{p}cekshort <url>` — bongkar link pendek/redirect\n\
         • `{p}cekweb <url>` — ringkasan website\n\
         • `{p}lookup <domain/ip>` — ringkasan cepat\n\
         • `{p}dork <kata>` — generator Google dork\n\
         • `{p}githubuser <nama>` — profil GitHub publik\n\
         • `{p}igstalk <nama>` — profil Instagram publik\n\
         • `{p}ttstalk <nama>` — profil TikTok publik\n\
         • `{p}ytstalk <@handle>` — channel YouTube publik\n\
         • `{p}robloxstalk <nama>` — profil Roblox publik\n\
         • `{p}ffstalk <id>` — nickname Free Fire\n\
         • `{p}genshinstalk <uid>` — showcase Genshin (Enka)\n\n\
         _Hanya data yang memang dipublikasikan pemiliknya._"
    )
}

// ---------------------------------------------------------------------------
// Helper HTTP + parsing umum
// ---------------------------------------------------------------------------

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// GET dengan cap ukuran body; return (status, url_final, body).
async fn fetch_text(
    url: &str,
    ua: &str,
    max_bytes: usize,
    headers: &[(&str, &str)],
) -> anyhow::Result<(u16, String, String)> {
    let client = scrape::http_client(25)?;
    let mut req = client.get(url).header("User-Agent", ua);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut resp = req.send().await?;
    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if buf.len() + chunk.len() > max_bytes {
            buf.extend_from_slice(&chunk[..max_bytes.saturating_sub(buf.len())]);
            break;
        }
        buf.extend_from_slice(&chunk);
    }
    Ok((status, final_url, String::from_utf8_lossy(&buf).into_owned()))
}

async fn fetch_json(url: &str, headers: &[(&str, &str)]) -> anyhow::Result<(u16, Value)> {
    let (status, _, body) = fetch_text(url, BROWSER_UA, 3_000_000, headers).await?;
    let value = serde_json::from_str(&body)
        .map_err(|_| anyhow::anyhow!("respons bukan JSON (HTTP {status})"))?;
    Ok((status, value))
}

fn arg1(ctx: &Ctx) -> String {
    ctx.text.trim().split_whitespace().next().unwrap_or("").to_string()
}

/// Domain valid sederhana: label alfanumerik/strip, ada titik, TLD huruf.
pub fn valid_domain(raw: &str) -> Option<String> {
    let d = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_lowercase();
    if d.len() < 4 || d.len() > 253 || !d.contains('.') || scrape::is_private_host(&d) {
        return None;
    }
    let labels: Vec<&str> = d.split('.').collect();
    let ok = labels.iter().all(|l| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }) && labels
        .last()
        .map(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or(false);
    ok.then_some(d)
}

pub fn valid_username(raw: &str) -> Option<String> {
    let u = raw.trim().trim_start_matches('@');
    if u.is_empty()
        || u.len() > 39
        || !u.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return None;
    }
    Some(u.to_string())
}

/// Ambil isi atribut meta og:/name= dari HTML (urutan atribut bebas).
pub fn meta_content(html: &str, key: &str) -> Option<String> {
    for tag in html.split('<').filter(|t| t.starts_with("meta")) {
        if tag.contains(&format!("\"{key}\"")) || tag.contains(&format!("'{key}'")) {
            if let Some(pos) = tag.find("content=\"") {
                let rest = &tag[pos + 9..];
                if let Some(end) = rest.find('"') {
                    return Some(html_unescape(&rest[..end]));
                }
            }
            if let Some(pos) = tag.find("content='") {
                let rest = &tag[pos + 9..];
                if let Some(end) = rest.find('\'') {
                    return Some(html_unescape(&rest[..end]));
                }
            }
        }
    }
    None
}

pub fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

/// Angka ringkas: 98100000 -> "98,1 jt".
pub fn fmt_num(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.1} M", n as f64 / 1e9).replace('.', ",")
    } else if n >= 1_000_000 {
        format!("{:.1} jt", n as f64 / 1e6).replace('.', ",")
    } else if n >= 1_000 {
        format!("{:.1} rb", n as f64 / 1e3).replace('.', ",")
    } else {
        n.to_string()
    }
}

/// Hari sejak epoch untuk tanggal YYYY-MM-DD (algoritma civil).
pub fn days_from_ymd(y: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn today_days() -> i64 {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        / 86_400) as i64
}

/// Sisa hari sampai tanggal ISO (YYYY-MM-DD...), None bila tak terparse.
pub fn days_until_iso(iso: &str) -> Option<i64> {
    let date = iso.get(..10)?;
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let d: u32 = it.next()?.parse().ok()?;
    Some(days_from_ymd(y, m, d) - today_days())
}

// ---------------------------------------------------------------------------
// .username — cek keberadaan username di platform publik (status HTTP).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Found,
    NotFound,
    Maybe,
}

/// Klasifikasi jujur dari status + URL final: 200 = ada, 404/410 =
/// tidak ada, sisanya (403/429/redirect login) = mungkin.
pub fn classify_status(status: u16, final_url: &str) -> Presence {
    let lower = final_url.to_lowercase();
    if lower.contains("/login") || lower.contains("accounts/login") || lower.contains("/signin") {
        return Presence::Maybe;
    }
    match status {
        200..=299 => Presence::Found,
        404 | 410 => Presence::NotFound,
        _ => Presence::Maybe,
    }
}

/// (nama platform, template URL; {} = username ter-encode)
pub const PLATFORMS: &[(&str, &str)] = &[
    ("GitHub", "https://github.com/{}"),
    ("GitLab", "https://gitlab.com/{}"),
    ("Bitbucket", "https://bitbucket.org/{}/"),
    ("Codeberg", "https://codeberg.org/{}"),
    ("npm", "https://www.npmjs.com/~{}"),
    ("PyPI", "https://pypi.org/user/{}/"),
    ("Docker Hub", "https://hub.docker.com/u/{}"),
    ("DEV", "https://dev.to/{}"),
    ("Medium", "https://medium.com/@{}"),
    ("Hashnode", "https://hashnode.com/@{}"),
    ("Reddit", "https://www.reddit.com/user/{}/"),
    ("X/Twitter", "https://x.com/{}"),
    ("Instagram", "https://www.instagram.com/{}/"),
    ("TikTok", "https://www.tiktok.com/@{}"),
    ("YouTube", "https://www.youtube.com/@{}"),
    ("Twitch", "https://www.twitch.tv/{}"),
    ("Steam", "https://steamcommunity.com/id/{}"),
    ("Pinterest", "https://www.pinterest.com/{}/"),
    ("SoundCloud", "https://soundcloud.com/{}"),
    ("Spotify", "https://open.spotify.com/user/{}"),
    ("Telegram", "https://t.me/{}"),
    ("Wattpad", "https://www.wattpad.com/user/{}"),
    ("Chess.com", "https://www.chess.com/member/{}"),
    ("Lichess", "https://lichess.org/@/{}"),
    ("Codeforces", "https://codeforces.com/profile/{}"),
    ("LeetCode", "https://leetcode.com/u/{}/"),
    ("HackerRank", "https://www.hackerrank.com/profile/{}"),
    ("Kaggle", "https://www.kaggle.com/{}"),
    ("Replit", "https://replit.com/@{}"),
    ("Product Hunt", "https://www.producthunt.com/@{}"),
    ("Behance", "https://www.behance.net/{}"),
    ("Dribbble", "https://dribbble.com/{}"),
    ("ArtStation", "https://www.artstation.com/{}"),
    ("Bandcamp", "https://{}.bandcamp.com/"),
    ("Tumblr", "https://{}.tumblr.com/"),
    ("WordPress", "https://{}.wordpress.com/"),
    ("Blogspot", "https://{}.blogspot.com/"),
    ("Gravatar", "https://gravatar.com/{}"),
    ("Keybase", "https://keybase.io/{}"),
    ("about.me", "https://about.me/{}"),
    ("Linktree", "https://linktr.ee/{}"),
    ("Carrd", "https://{}.carrd.co/"),
    ("Fiverr", "https://www.fiverr.com/{}"),
    ("Patreon", "https://www.patreon.com/{}"),
    ("Ko-fi", "https://ko-fi.com/{}"),
    ("AniList", "https://anilist.co/user/{}/"),
    ("MyAnimeList", "https://myanimelist.net/profile/{}"),
    ("Letterboxd", "https://letterboxd.com/{}/"),
];

async fn username_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(user) = valid_username(&arg1(ctx)) else {
        return ctx
            .reply(format!(
                "📌 Contoh: `{}username renzy` (huruf/angka/titik/strip, maks 39)",
                ctx.used_prefix
            ))
            .await;
    };
    let enc = url_encode(&user);
    let mut handles = Vec::new();
    for (name, tpl) in PLATFORMS {
        let url = tpl.replace("{}", &enc);
        handles.push(tokio::spawn(async move {
            let client = match scrape::http_client(12) {
                Ok(c) => c,
                Err(_) => return (*name, url, Presence::Maybe),
            };
            // Hanya header yang dibutuhkan; body tidak dibaca.
            match tokio::time::timeout(
                Duration::from_secs(12),
                client.get(&url).header("User-Agent", BROWSER_UA).send(),
            )
            .await
            {
                Ok(Ok(resp)) => {
                    let presence = classify_status(resp.status().as_u16(), resp.url().as_str());
                    (*name, url, presence)
                }
                _ => (*name, url, Presence::Maybe),
            }
        }));
    }
    let mut found: Vec<String> = Vec::new();
    let mut maybe: Vec<&str> = Vec::new();
    let mut notfound = 0usize;
    for h in handles {
        if let Ok((name, url, presence)) = h.await {
            match presence {
                Presence::Found => found.push(format!("✅ {name}: {url}")),
                Presence::Maybe => maybe.push(name),
                Presence::NotFound => notfound += 1,
            }
        }
    }
    let mut out = format!(
        "🕵️ *CEK USERNAME: {user}*\nDicek di {} platform publik\n\n",
        PLATFORMS.len()
    );
    if found.is_empty() {
        out += "Tidak ditemukan yang pasti ada.\n";
    } else {
        out += &found.join("\n");
        out += "\n";
    }
    if !maybe.is_empty() {
        out += &format!(
            "\n❓ Mungkin (diblokir/login wall, cek manual): {}",
            maybe.join(", ")
        );
    }
    out += &format!(
        "\n❌ Tidak ada di {notfound} platform.\n\n_Catatan: berbasis status HTTP, bisa false-positive/negative._"
    );
    ctx.reply(out).await
}

// ---------------------------------------------------------------------------
// .cekip — ipwho.is keyless + reverse DNS via DoH.
// ---------------------------------------------------------------------------

pub fn parse_ipwho(v: &Value) -> Option<String> {
    if v["success"].as_bool() != Some(true) {
        return None;
    }
    let g = |path: &[&str]| -> String {
        let mut cur = v;
        for p in path {
            cur = &cur[p];
        }
        match cur {
            Value::String(s) if !s.is_empty() => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => if *b { "ya" } else { "tidak" }.to_string(),
            _ => "-".into(),
        }
    };
    Some(format!(
        "🌐 *IP LOOKUP*\n\n\
         > IP: {} ({})\n\
         > Negara: {} ({})\n\
         > Wilayah: {}\n\
         > Kota: {}\n\
         > ISP: {}\n\
         > Organisasi: {}\n\
         > ASN: {}\n\
         > Zona waktu: {} (UTC{})\n\
         > Koordinat: {}, {}\n\
         > Kode pos: {}\n\
         > VPN/Proxy/Tor: {}/{}/{}",
        g(&["ip"]),
        g(&["type"]),
        g(&["country"]),
        g(&["country_code"]),
        g(&["region"]),
        g(&["city"]),
        g(&["connection", "isp"]),
        g(&["connection", "org"]),
        g(&["connection", "asn"]),
        g(&["timezone", "id"]),
        g(&["timezone", "utc"]),
        g(&["latitude"]),
        g(&["longitude"]),
        g(&["postal"]),
        g(&["security", "vpn"]),
        g(&["security", "proxy"]),
        g(&["security", "tor"]),
    ))
}

async fn cekip_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let raw = arg1(ctx);
    let Ok(ip) = raw.parse::<IpAddr>() else {
        return ctx
            .reply(format!("📌 Contoh: `{}cekip 8.8.8.8`", ctx.used_prefix))
            .await;
    };
    if scrape::is_private_host(&ip.to_string()) {
        return ctx.reply("❌ Itu IP privat/lokal, tidak ada data publiknya.").await;
    }
    let (_, v) = fetch_json(&format!("https://ipwho.is/{ip}"), &[]).await?;
    let Some(mut out) = parse_ipwho(&v) else {
        return ctx
            .reply(format!(
                "❌ IP tidak ditemukan: {}",
                v["message"].as_str().unwrap_or("-")
            ))
            .await;
    };
    if let Some(ptr) = reverse_dns(ip).await {
        out += &format!("\n> Reverse DNS: {ptr}");
    }
    out += &format!("\n> Peta: https://maps.google.com/?q={},{}", v["latitude"], v["longitude"]);
    ctx.reply(out).await
}

async fn reverse_dns(ip: IpAddr) -> Option<String> {
    let name = match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            format!("{}.{}.{}.{}.in-addr.arpa", o[3], o[2], o[1], o[0])
        }
        IpAddr::V6(_) => return None,
    };
    let answers = doh_query(&name, "PTR").await.ok()?;
    answers.first().map(|a| a.trim_end_matches('.').to_string())
}

// ---------------------------------------------------------------------------
// DNS-over-HTTPS (Cloudflare, keyless) — dipakai .dns/.cekemail/PTR.
// ---------------------------------------------------------------------------

pub fn parse_doh(v: &Value) -> Vec<String> {
    v["Answer"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["data"].as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

async fn doh_query(name: &str, rtype: &str) -> anyhow::Result<Vec<String>> {
    let url = format!(
        "https://cloudflare-dns.com/dns-query?name={}&type={}",
        url_encode(name),
        rtype
    );
    let (_, v) = fetch_json(&url, &[("accept", "application/dns-json")]).await?;
    Ok(parse_doh(&v))
}

async fn dns_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(domain) = valid_domain(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}dns google.com`", ctx.used_prefix))
            .await;
    };
    let mut out = format!("🧭 *DNS: {domain}*");
    let mut any = false;
    for rtype in ["A", "AAAA", "CNAME", "MX", "NS", "TXT"] {
        if let Ok(answers) = doh_query(&domain, rtype).await {
            if !answers.is_empty() {
                any = true;
                let shown: Vec<String> = answers
                    .iter()
                    .take(8)
                    .map(|a| {
                        let a = a.trim_matches('"');
                        if a.chars().count() > 120 {
                            format!("{}…", a.chars().take(120).collect::<String>())
                        } else {
                            a.to_string()
                        }
                    })
                    .collect();
                out += &format!("\n\n*{rtype}*\n{}", shown.join("\n"));
            }
        }
    }
    if !any {
        out += "\n\nTidak ada record / domain tidak resolve.";
    }
    ctx.reply(out).await
}

// ---------------------------------------------------------------------------
// .whois — RDAP (rdap.org bootstrap, keyless).
// ---------------------------------------------------------------------------

pub fn parse_rdap(v: &Value) -> String {
    let mut out = format!(
        "📇 *WHOIS: {}*",
        v["ldhName"].as_str().unwrap_or("-").to_lowercase()
    );
    if let Some(status) = v["status"].as_array() {
        let list: Vec<&str> = status.iter().filter_map(|s| s.as_str()).collect();
        if !list.is_empty() {
            out += &format!("\n> Status: {}", list.join(", "));
        }
    }
    // Registrar dari entities[].roles mengandung "registrar".
    if let Some(entities) = v["entities"].as_array() {
        for e in entities {
            let is_registrar = e["roles"]
                .as_array()
                .map(|r| r.iter().any(|x| x.as_str() == Some("registrar")))
                .unwrap_or(false);
            if is_registrar {
                if let Some(card) = e["vcardArray"][1].as_array() {
                    for item in card {
                        if item[0].as_str() == Some("fn") {
                            if let Some(name) = item[3].as_str() {
                                out += &format!("\n> Registrar: {name}");
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(events) = v["events"].as_array() {
        for e in events {
            let label = match e["eventAction"].as_str() {
                Some("registration") => "Terdaftar",
                Some("expiration") => "Kedaluwarsa",
                Some("last changed") => "Terakhir diubah",
                _ => continue,
            };
            if let Some(date) = e["eventDate"].as_str() {
                out += &format!("\n> {label}: {}", &date[..date.len().min(10)]);
                if label == "Kedaluwarsa" {
                    if let Some(days) = days_until_iso(date) {
                        out += &format!(" ({days} hari lagi)");
                    }
                }
            }
        }
    }
    if let Some(ns) = v["nameservers"].as_array() {
        let list: Vec<String> = ns
            .iter()
            .filter_map(|n| n["ldhName"].as_str().map(|s| s.to_lowercase()))
            .collect();
        if !list.is_empty() {
            out += &format!("\n> Nameserver: {}", list.join(", "));
        }
    }
    if let Some(signed) = v["secureDNS"]["delegationSigned"].as_bool() {
        out += &format!("\n> DNSSEC: {}", if signed { "aktif" } else { "tidak" });
    }
    out
}

async fn whois_text(domain: &str) -> anyhow::Result<String> {
    let (status, v) = fetch_json(
        &format!("https://rdap.org/domain/{}", url_encode(domain)),
        &[("accept", "application/rdap+json")],
    )
    .await?;
    if status == 404 {
        anyhow::bail!("domain tidak terdaftar / tidak ada data RDAP");
    }
    if status != 200 {
        anyhow::bail!("RDAP menjawab HTTP {status}");
    }
    Ok(parse_rdap(&v))
}

async fn whois_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(domain) = valid_domain(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}whois google.com`", ctx.used_prefix))
            .await;
    };
    match whois_text(&domain).await {
        Ok(text) => ctx.reply(text).await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// .cekemail — format + MX (DoH) + domain sekali pakai (daftar lokal).
// ---------------------------------------------------------------------------

const DISPOSABLE: &[&str] = &[
    "tempmail.com", "temp-mail.org", "10minutemail.com", "guerrillamail.com",
    "mailinator.com", "yopmail.com", "throwawaymail.com", "getnada.com",
    "maildrop.cc", "dispostable.com", "fakeinbox.com", "sharklasers.com",
    "trashmail.com", "mintemail.com", "mohmal.com", "emailondeck.com",
    "tempinbox.com", "spamgourmet.com", "mytemp.email", "tmpmail.org",
    "burnermail.io", "inboxkitten.com", "mailnesia.com", "anonaddy.me",
    "simplelogin.io", "duck.com", "relay.firefox.com", "33mail.com",
    "harakirimail.com", "tempmailo.com", "mail.tm", "1secmail.com",
    "vjuum.com", "laafd.com", "dropmail.me", "mailcatch.com",
];

/// (valid_format, domain) untuk alamat email.
pub fn parse_email(raw: &str) -> Option<(String, String)> {
    let email = raw.trim().to_lowercase();
    let (local, domain) = email.split_once('@')?;
    if local.is_empty()
        || local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || !local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c))
    {
        return None;
    }
    let domain = valid_domain(domain)?;
    Some((email, domain))
}

pub fn is_disposable(domain: &str) -> bool {
    DISPOSABLE.contains(&domain)
}

async fn cekemail_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((email, domain)) = parse_email(&arg1(ctx)) else {
        return ctx
            .reply(format!(
                "📌 Format email tidak valid. Contoh: `{}cekemail nama@gmail.com`",
                ctx.used_prefix
            ))
            .await;
    };
    let mx = doh_query(&domain, "MX").await.unwrap_or_default();
    let a = if mx.is_empty() {
        doh_query(&domain, "A").await.unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut out = format!(
        "📧 *CEK EMAIL*\n\n> Email: {email}\n> Format: valid\n> Domain: {domain}\n> Sekali pakai: {}",
        if is_disposable(&domain) { "ya ⚠️" } else { "tidak terdeteksi" }
    );
    if !mx.is_empty() {
        out += &format!("\n> MX (bisa terima email): ya\n{}", mx.join("\n"));
    } else if !a.is_empty() {
        out += "\n> MX: tidak ada, tapi domain punya record A (mungkin bisa terima email)";
    } else {
        out += "\n> MX: tidak ada — domain ini tidak bisa menerima email ❌";
    }
    out += "\n\n_Catatan: ini cek format + DNS saja, bukan bukti mailbox-nya ada._";
    ctx.reply(out).await
}

// ---------------------------------------------------------------------------
// .subdomain / .cekssl — log transparansi sertifikat (certspotter
// keyless, fallback crt.sh).
// ---------------------------------------------------------------------------

pub fn certspotter_names(v: &Value, domain: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    if let Some(arr) = v.as_array() {
        for cert in arr {
            if let Some(names) = cert["dns_names"].as_array() {
                for n in names.iter().filter_map(|n| n.as_str()) {
                    let name = n.trim_start_matches("*.").to_lowercase();
                    if name.ends_with(&format!(".{domain}")) {
                        set.insert(name);
                    }
                }
            }
        }
    }
    set
}

pub fn crtsh_names(v: &Value, domain: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    if let Some(arr) = v.as_array() {
        for cert in arr {
            if let Some(names) = cert["name_value"].as_str() {
                for n in names.lines() {
                    let name = n.trim().trim_start_matches("*.").to_lowercase();
                    if name.ends_with(&format!(".{domain}")) {
                        set.insert(name);
                    }
                }
            }
        }
    }
    set
}

async fn subdomain_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(domain) = valid_domain(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}subdomain google.com`", ctx.used_prefix))
            .await;
    };
    let mut names = BTreeSet::new();
    let mut source = "certspotter";
    let url = format!(
        "https://api.certspotter.com/v1/issuances?domain={}&include_subdomains=true&expand=dns_names",
        url_encode(&domain)
    );
    if let Ok((200, v)) = fetch_json(&url, &[]).await {
        names = certspotter_names(&v, &domain);
    }
    if names.is_empty() {
        source = "crt.sh";
        let url = format!(
            "https://crt.sh/?q=%25.{}&output=json&exclude=expired",
            url_encode(&domain)
        );
        match fetch_json(&url, &[]).await {
            Ok((200, v)) => names = crtsh_names(&v, &domain),
            Ok((status, _)) => {
                return ctx
                    .reply(format!(
                        "❌ Gagal mengambil data sertifikat (HTTP {status}, mungkin rate-limit). Coba lagi nanti."
                    ))
                    .await
            }
            Err(e) => return ctx.reply(format!("❌ {e}")).await,
        }
    }
    if names.is_empty() {
        return ctx
            .reply(format!(
                "🔎 Tidak ada subdomain {domain} di log sertifikat publik."
            ))
            .await;
    }
    let total = names.len();
    let shown: Vec<String> = names.into_iter().take(50).collect();
    let mut out = format!(
        "🔎 *SUBDOMAIN: {domain}*\nDitemukan {total} (sumber: {source}, log sertifikat)\n\n{}",
        shown.join("\n")
    );
    if total > shown.len() {
        out += &format!("\n…dan {} lainnya", total - shown.len());
    }
    ctx.reply(out).await
}

/// Ringkasan sertifikat terbaru dari respons certspotter.
pub fn parse_ssl(v: &Value, domain: &str) -> Option<String> {
    let arr = v.as_array()?;
    let latest = arr
        .iter()
        .max_by_key(|c| c["not_after"].as_str().unwrap_or("").to_string())?;
    let issuer = latest["issuer"]["friendly_name"]
        .as_str()
        .unwrap_or("-");
    let not_before = latest["not_before"].as_str().unwrap_or("-");
    let not_after = latest["not_after"].as_str().unwrap_or("-");
    let revoked = latest["revoked"].as_bool().unwrap_or(false);
    let mut out = format!(
        "🔐 *SSL: {domain}*\n\n> Penerbit: {issuer}\n> Berlaku sejak: {}\n> Kedaluwarsa: {}",
        &not_before[..not_before.len().min(10)],
        &not_after[..not_after.len().min(10)],
    );
    if let Some(days) = days_until_iso(not_after) {
        out += &format!(
            "\n> Sisa: {days} hari{}",
            if days < 0 { " (sudah kedaluwarsa ❌)" } else { "" }
        );
    }
    if revoked {
        out += "\n> Status: DICABUT ⚠️";
    }
    Some(out)
}

async fn cekssl_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(domain) = valid_domain(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}cekssl google.com`", ctx.used_prefix))
            .await;
    };
    let url = format!(
        "https://api.certspotter.com/v1/issuances?domain={}&expand=issuer",
        url_encode(&domain)
    );
    match fetch_json(&url, &[]).await {
        Ok((200, v)) => match parse_ssl(&v, &domain) {
            Some(text) => ctx.reply(text).await,
            None => {
                ctx.reply(format!(
                    "🔐 Tidak ada sertifikat publik tercatat untuk {domain}."
                ))
                .await
            }
        },
        Ok((status, _)) => {
            ctx.reply(format!(
                "❌ Gagal mengambil data sertifikat (HTTP {status}, mungkin rate-limit)."
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// .wayback — archive.org availability + snapshot pertama (CDX).
// ---------------------------------------------------------------------------

pub fn parse_wayback(v: &Value, target: &str) -> String {
    let closest = &v["archived_snapshots"]["closest"];
    if closest["available"].as_bool() != Some(true) {
        return format!("🗄️ *WAYBACK*\n\n{target} belum pernah diarsipkan web.archive.org.");
    }
    let ts = closest["timestamp"].as_str().unwrap_or("-");
    let date = if ts.len() >= 8 {
        format!("{}-{}-{}", &ts[0..4], &ts[4..6], &ts[6..8])
    } else {
        ts.to_string()
    };
    format!(
        "🗄️ *WAYBACK: {target}*\n\n> Snapshot terdekat: {date}\n> Status saat itu: {}\n> Link: {}",
        closest["status"].as_str().unwrap_or("-"),
        closest["url"].as_str().unwrap_or("-"),
    )
}

async fn wayback_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let target = arg1(ctx);
    if target.is_empty() || scrape::validate_public_url(&target).is_err() {
        return ctx
            .reply(format!("📌 Contoh: `{}wayback google.com`", ctx.used_prefix))
            .await;
    }
    let url = format!(
        "https://archive.org/wayback/available?url={}",
        url_encode(&target)
    );
    match fetch_json(&url, &[]).await {
        Ok((200, v)) => {
            let mut out = parse_wayback(&v, &target);
            // Snapshot pertama via CDX (best effort).
            let cdx = format!(
                "https://web.archive.org/cdx/search/cdx?url={}&output=json&limit=1&fl=timestamp",
                url_encode(&target)
            );
            if let Ok((200, rows)) = fetch_json(&cdx, &[]).await {
                if let Some(ts) = rows[1][0].as_str() {
                    if ts.len() >= 8 {
                        out += &format!(
                            "\n> Snapshot pertama: {}-{}-{}",
                            &ts[0..4],
                            &ts[4..6],
                            &ts[6..8]
                        );
                    }
                }
            }
            ctx.reply(out).await
        }
        Ok((status, _)) => ctx.reply(format!("❌ archive.org menjawab HTTP {status}")).await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// .cekshort — ikuti rantai redirect manual (validasi SSRF per hop).
// ---------------------------------------------------------------------------

async fn cekshort_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let raw = arg1(ctx);
    let Ok(mut url) = scrape::validate_public_url(&raw) else {
        return ctx
            .reply(format!(
                "📌 Contoh: `{}cekshort https://bit.ly/xxxx`",
                ctx.used_prefix
            ))
            .await;
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut chain: Vec<String> = vec![url.to_string()];
    let mut final_status = 0u16;
    for _ in 0..10 {
        let resp = match client
            .get(url.clone())
            .header("User-Agent", BROWSER_UA)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return ctx.reply(format!("❌ Gagal membuka link: {e}")).await,
        };
        final_status = resp.status().as_u16();
        if !(300..400).contains(&final_status) {
            break;
        }
        let Some(location) = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
        else {
            break;
        };
        let Ok(next) = url.join(location) else { break };
        if next
            .host_str()
            .map(scrape::is_private_host)
            .unwrap_or(true)
        {
            return ctx
                .reply("❌ Redirect ke host privat/internal diblokir.")
                .await;
        }
        url = next;
        chain.push(url.to_string());
    }
    let mut out = format!("🔗 *CEK LINK PENDEK*\n\n{}", chain.join("\n⬇️\n"));
    out += &format!("\n\n> Tujuan akhir: {url}\n> Status akhir: HTTP {final_status}");
    if chain.len() == 1 {
        out += "\n> (tidak ada redirect)";
    }
    ctx.reply(out).await
}

// ---------------------------------------------------------------------------
// .dork — generator query Google dork (lokal, hanya membuat link).
// ---------------------------------------------------------------------------

pub fn dork_links(keyword: &str) -> Vec<(String, String)> {
    let queries = [
        ("Umum", format!("\"{keyword}\"")),
        ("Di judul", format!("intitle:\"{keyword}\"")),
        ("Di URL", format!("inurl:\"{keyword}\"")),
        ("File PDF", format!("\"{keyword}\" filetype:pdf")),
        ("File dokumen", format!("\"{keyword}\" (filetype:doc OR filetype:xls OR filetype:ppt)")),
        ("Di situs .id", format!("\"{keyword}\" site:.id")),
        ("Di GitHub", format!("\"{keyword}\" site:github.com")),
        ("Di media sosial", format!("\"{keyword}\" (site:instagram.com OR site:tiktok.com OR site:x.com)")),
    ];
    queries
        .into_iter()
        .map(|(label, q)| {
            (
                label.to_string(),
                format!("https://www.google.com/search?q={}", url_encode(&q)),
            )
        })
        .collect()
}

async fn dork_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let keyword = ctx.text.trim();
    if keyword.is_empty() || keyword.len() > 100 {
        return ctx
            .reply(format!("📌 Contoh: `{}dork nama perusahaan`", ctx.used_prefix))
            .await;
    }
    let lines: Vec<String> = dork_links(keyword)
        .into_iter()
        .map(|(label, link)| format!("• {label}: {link}"))
        .collect();
    ctx.reply(format!(
        "🔍 *GOOGLE DORK: {keyword}*\n\n{}\n\n_Klik untuk membuka hasil pencarian publik._",
        lines.join("\n")
    ))
    .await
}

// ---------------------------------------------------------------------------
// .lookup — ringkasan cepat domain/IP. .cekweb — ringkasan website.
// ---------------------------------------------------------------------------

async fn lookup_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let raw = arg1(ctx);
    if let Ok(ip) = raw.parse::<IpAddr>() {
        if scrape::is_private_host(&ip.to_string()) {
            return ctx.reply("❌ Itu IP privat/lokal.").await;
        }
        let (_, v) = fetch_json(&format!("https://ipwho.is/{ip}"), &[]).await?;
        return match parse_ipwho(&v) {
            Some(text) => ctx.reply(text).await,
            None => ctx.reply("❌ IP tidak ditemukan.").await,
        };
    }
    let Some(domain) = valid_domain(&raw) else {
        return ctx
            .reply(format!(
                "📌 Contoh: `{}lookup google.com` atau `{}lookup 8.8.8.8`",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    let mut out = format!("🔎 *LOOKUP: {domain}*");
    if let Ok(a) = doh_query(&domain, "A").await {
        if !a.is_empty() {
            out += &format!("\n> IP: {}", a.join(", "));
            if let Some(first) = a.first() {
                if let Ok((_, v)) = fetch_json(&format!("https://ipwho.is/{first}"), &[]).await {
                    if v["success"].as_bool() == Some(true) {
                        out += &format!(
                            "\n> Server di: {}, {} — {}",
                            v["city"].as_str().unwrap_or("-"),
                            v["country"].as_str().unwrap_or("-"),
                            v["connection"]["isp"].as_str().unwrap_or("-")
                        );
                    }
                }
            }
        }
    }
    if let Ok(mx) = doh_query(&domain, "MX").await {
        if !mx.is_empty() {
            out += &format!("\n> MX: {}", mx.join(", "));
        }
    }
    match whois_text(&domain).await {
        Ok(w) => {
            out += "\n\n";
            out += &w;
        }
        Err(e) => out += &format!("\n\n_WHOIS: {e}_"),
    }
    ctx.reply(out).await
}

async fn cekweb_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let raw = arg1(ctx);
    let Ok(url) = scrape::validate_public_url(&raw) else {
        return ctx
            .reply(format!("📌 Contoh: `{}cekweb google.com`", ctx.used_prefix))
            .await;
    };
    let (status, final_url, html) =
        match fetch_text(url.as_str(), BROWSER_UA, 1_500_000, &[]).await {
            Ok(r) => r,
            Err(e) => return ctx.reply(format!("❌ Gagal membuka website: {e}")).await,
        };
    let meta = scrape::extract_metadata(&html, &final_url);
    let title = meta
        .title
        .as_deref()
        .or(meta.og_title.as_deref())
        .unwrap_or("-");
    let mut out = format!(
        "🌍 *CEK WEB*\n\n> URL: {final_url}\n> Status: HTTP {status}\n> Judul: {title}"
    );
    if let Some(description) = meta.description.as_deref().or(meta.og_description.as_deref()) {
        let desc: String = description.chars().take(200).collect();
        out += &format!("\n> Deskripsi: {desc}");
    }
    if let Some(host) = reqwest::Url::parse(&final_url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
    {
        if let Some(domain) = valid_domain(&host) {
            let ssl_url = format!(
                "https://api.certspotter.com/v1/issuances?domain={}&expand=issuer",
                url_encode(&domain)
            );
            if let Ok((200, v)) = fetch_json(&ssl_url, &[]).await {
                if let Some(arr) = v.as_array() {
                    if let Some(latest) = arr
                        .iter()
                        .max_by_key(|c| c["not_after"].as_str().unwrap_or("").to_string())
                    {
                        let not_after = latest["not_after"].as_str().unwrap_or("-");
                        out += &format!(
                            "\n> SSL: {} s.d. {}",
                            latest["issuer"]["friendly_name"].as_str().unwrap_or("-"),
                            &not_after[..not_after.len().min(10)]
                        );
                    }
                }
            }
        }
    }
    out += &format!(
        "\n\nDetail: `{}headers {}` • `{}scrape {}`",
        ctx.used_prefix, raw, ctx.used_prefix, raw
    );
    ctx.reply(out).await
}

// ---------------------------------------------------------------------------
// Stalker profil publik: GitHub / Instagram / TikTok / YouTube /
// Roblox / Free Fire / Genshin. Hanya data yang dipublikasikan.
// ---------------------------------------------------------------------------

pub fn parse_github_html(html: &str, user: &str) -> Option<String> {
    let title = meta_content(html, "og:title")?;
    if !title.to_lowercase().starts_with(&user.to_lowercase()) {
        return None;
    }
    let desc = meta_content(html, "og:description").unwrap_or_default();
    // og:description pola: "<user> has N repositories available. ..."
    let repos = desc
        .split(" has ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .unwrap_or("-");
    Some(format!(
        "🐙 *GITHUB: {user}*\n\n> Repositori publik: {repos}\n> Profil: https://github.com/{user}"
    ))
}

async fn github_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(user) = valid_username(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}githubuser torvalds`", ctx.used_prefix))
            .await;
    };
    // API resmi keyless dulu (rate-limit IP bersama sering habis),
    // fallback scrape halaman profil publik.
    let api = format!("https://api.github.com/users/{}", url_encode(&user));
    if let Ok((200, v)) = fetch_json(&api, &[("accept", "application/vnd.github+json")]).await {
        let g = |k: &str| -> String {
            match &v[k] {
                Value::String(s) if !s.is_empty() => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => "-".into(),
            }
        };
        return ctx
            .reply(format!(
                "🐙 *GITHUB: {}*\n\n\
                 > Nama: {}\n> Bio: {}\n> Lokasi: {}\n> Perusahaan: {}\n\
                 > Repositori publik: {}\n> Followers: {}\n> Following: {}\n\
                 > Bergabung: {}\n> Profil: {}",
                g("login"),
                g("name"),
                g("bio"),
                g("location"),
                g("company"),
                g("public_repos"),
                g("followers"),
                g("following"),
                &g("created_at")[..g("created_at").len().min(10)],
                g("html_url"),
            ))
            .await;
    }
    let (status, _, html) = fetch_text(
        &format!("https://github.com/{}", url_encode(&user)),
        BROWSER_UA,
        1_500_000,
        &[],
    )
    .await?;
    if status == 404 {
        return ctx.reply(format!("❌ User GitHub {user} tidak ditemukan.")).await;
    }
    match parse_github_html(&html, &user) {
        Some(text) => ctx.reply(text).await,
        None => ctx
            .reply("❌ Gagal membaca profil GitHub (mungkin rate-limit), coba lagi nanti.")
            .await,
    }
}

pub fn parse_ig_json(v: &Value) -> Option<String> {
    let u = &v["data"]["user"];
    let username = u["username"].as_str()?;
    let count = |k: &str| u[k]["count"].as_u64().unwrap_or(0);
    Some(format!(
        "📸 *INSTAGRAM: @{username}*\n\n\
         > Nama: {}\n> Bio: {}\n\
         > Postingan: {}\n> Followers: {}\n> Following: {}\n\
         > Privat: {}\n> Terverifikasi: {}\n\
         > Profil: https://www.instagram.com/{username}/",
        u["full_name"].as_str().unwrap_or("-"),
        u["biography"].as_str().unwrap_or("-"),
        fmt_num(count("edge_owner_to_timeline_media")),
        fmt_num(count("edge_followed_by")),
        fmt_num(count("edge_follow")),
        if u["is_private"].as_bool().unwrap_or(false) { "ya" } else { "tidak" },
        if u["is_verified"].as_bool().unwrap_or(false) { "ya ✅" } else { "tidak" },
    ))
}

async fn ig_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(user) = valid_username(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}igstalk instagram`", ctx.used_prefix))
            .await;
    };
    // Endpoint web publik yang dipakai instagram.com sendiri
    // (tanpa login); sering 429 dari IP datacenter — jujur saja.
    let url = format!(
        "https://www.instagram.com/api/v1/users/web_profile_info/?username={}",
        url_encode(&user)
    );
    match fetch_json(&url, &[("x-ig-app-id", "936619743392459")]).await {
        Ok((200, v)) => match parse_ig_json(&v) {
            Some(text) => ctx.reply(text).await,
            None => ctx.reply(format!("❌ Akun Instagram @{user} tidak ditemukan.")).await,
        },
        Ok((404, _)) => ctx.reply(format!("❌ Akun Instagram @{user} tidak ditemukan.")).await,
        Ok((status, _)) => ctx
            .reply(format!(
                "❌ Instagram membatasi permintaan dari server bot (HTTP {status}). Coba lagi nanti atau cek manual: https://www.instagram.com/{user}/"
            ))
            .await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

/// Ambil angka setelah `"key":` di potongan JSON tertanam HTML.
fn json_num_after(haystack: &str, key: &str) -> Option<u64> {
    let pos = haystack.find(&format!("\"{key}\":"))? + key.len() + 3;
    let digits: String = haystack[pos..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn json_str_after(haystack: &str, key: &str) -> Option<String> {
    let pos = haystack.find(&format!("\"{key}\":\""))? + key.len() + 4;
    let rest = &haystack[pos..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

pub fn parse_tiktok_html(html: &str, user: &str) -> Option<String> {
    // Cari blok user yang uniqueId-nya cocok, baca statistik di sekitarnya.
    let needle = format!("\"uniqueId\":\"{user}\"");
    let lower = html.to_lowercase();
    let pos = lower.find(&needle.to_lowercase())?;
    let window = &html[pos..(pos + 6000).min(html.len())];
    let nickname = json_str_after(window, "nickname").unwrap_or_else(|| user.to_string());
    let followers = json_num_after(window, "followerCount")?;
    let following = json_num_after(window, "followingCount").unwrap_or(0);
    let hearts = json_num_after(window, "heartCount")
        .or_else(|| json_num_after(window, "heart"))
        .unwrap_or(0);
    let videos = json_num_after(window, "videoCount").unwrap_or(0);
    let verified = window.contains("\"verified\":true");
    Some(format!(
        "🎵 *TIKTOK: @{user}*\n\n\
         > Nama: {nickname}{}\n\
         > Followers: {}\n> Following: {}\n> Likes: {}\n> Video: {}\n\
         > Profil: https://www.tiktok.com/@{user}",
        if verified { " ✅" } else { "" },
        fmt_num(followers),
        fmt_num(following),
        fmt_num(hearts),
        fmt_num(videos),
    ))
}

async fn tt_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(user) = valid_username(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}ttstalk tiktok`", ctx.used_prefix))
            .await;
    };
    let (status, _, html) = fetch_text(
        &format!("https://www.tiktok.com/@{}", url_encode(&user)),
        BROWSER_UA,
        2_500_000,
        &[],
    )
    .await?;
    if status == 404 {
        return ctx.reply(format!("❌ Akun TikTok @{user} tidak ditemukan.")).await;
    }
    match parse_tiktok_html(&html, &user) {
        Some(text) => ctx.reply(text).await,
        None => ctx
            .reply(format!(
                "❌ Gagal membaca profil TikTok @{user} (mungkin diblokir/berubah). Cek manual: https://www.tiktok.com/@{user}"
            ))
            .await,
    }
}

pub fn parse_youtube_html(html: &str, handle: &str) -> Option<String> {
    let title = meta_content(html, "og:title")?;
    let desc = meta_content(html, "og:description")
        .or_else(|| meta_content(html, "description"))
        .unwrap_or_default();
    let url = meta_content(html, "og:url").unwrap_or_else(|| format!("https://www.youtube.com/@{handle}"));
    let mut out = format!("▶️ *YOUTUBE: {title}*\n\n> Handle: @{handle}");
    if !desc.is_empty() {
        let short: String = desc.chars().take(200).collect();
        out += &format!("\n> Deskripsi: {short}");
    }
    // Subscriber best-effort dari teks aksesibilitas tertanam.
    if let Some(pos) = html.find("subscriber") {
        let start = pos.saturating_sub(40);
        let window = &html[start..pos];
        if let Some(num) = window
            .rsplit(|c: char| !(c.is_ascii_digit() || ".,".contains(c)))
            .next()
            .filter(|s| !s.is_empty())
        {
            out += &format!("\n> Subscriber: ±{num}");
        }
    }
    out += &format!("\n> Channel: {url}");
    Some(out)
}

async fn yt_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(handle) = valid_username(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}ytstalk @YouTube`", ctx.used_prefix))
            .await;
    };
    let (status, _, html) = fetch_text(
        &format!("https://www.youtube.com/@{}", url_encode(&handle)),
        BROWSER_UA,
        2_500_000,
        &[("accept-language", "id-ID,id;q=0.9")],
    )
    .await?;
    if status == 404 {
        return ctx
            .reply(format!("❌ Channel YouTube @{handle} tidak ditemukan."))
            .await;
    }
    match parse_youtube_html(&html, &handle) {
        Some(text) => ctx.reply(text).await,
        None => ctx
            .reply(format!(
                "❌ Gagal membaca channel @{handle}. Cek manual: https://www.youtube.com/@{handle}"
            ))
            .await,
    }
}

async fn roblox_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(user) = valid_username(&arg1(ctx)) else {
        return ctx
            .reply(format!("📌 Contoh: `{}robloxstalk builderman`", ctx.used_prefix))
            .await;
    };
    // API publik resmi Roblox (tanpa key).
    let client = scrape::http_client(20)?;
    let resp = client
        .post("https://users.roblox.com/v1/usernames/users")
        .header("User-Agent", BROWSER_UA)
        .json(&serde_json::json!({"usernames": [user], "excludeBannedUsers": false}))
        .send()
        .await?;
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    let Some(id) = v["data"][0]["id"].as_u64() else {
        return ctx
            .reply(format!("❌ User Roblox {user} tidak ditemukan."))
            .await;
    };
    let (_, profile) = fetch_json(&format!("https://users.roblox.com/v1/users/{id}"), &[]).await?;
    let friends = fetch_json(
        &format!("https://friends.roblox.com/v1/users/{id}/friends/count"),
        &[],
    )
    .await
    .map(|(_, v)| v["count"].as_u64().unwrap_or(0))
    .unwrap_or(0);
    let followers = fetch_json(
        &format!("https://friends.roblox.com/v1/users/{id}/followers/count"),
        &[],
    )
    .await
    .map(|(_, v)| v["count"].as_u64().unwrap_or(0))
    .unwrap_or(0);
    ctx.reply(format!(
        "🧱 *ROBLOX: {}*\n\n\
         > Display name: {}\n> ID: {id}\n> Teman: {}\n> Followers: {}\n\
         > Bergabung: {}\n> Banned: {}\n\
         > Profil: https://www.roblox.com/users/{id}/profile",
        profile["name"].as_str().unwrap_or(&user),
        profile["displayName"].as_str().unwrap_or("-"),
        fmt_num(friends),
        fmt_num(followers),
        &profile["created"].as_str().unwrap_or("-")[..profile["created"].as_str().unwrap_or("-").len().min(10)],
        if profile["isBanned"].as_bool().unwrap_or(false) { "ya" } else { "tidak" },
    ))
    .await
}

pub fn parse_ff_json(v: &Value, id: &str) -> Option<String> {
    let data = &v["data"];
    let username = data["username"]
        .as_str()
        .or_else(|| data["nickname"].as_str())
        .or_else(|| v["username"].as_str())?;
    Some(format!(
        "🔥 *FREE FIRE*\n\n> ID: {id}\n> Nickname: {username}"
    ))
}

async fn ff_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let id = arg1(ctx);
    if id.is_empty() || id.len() > 20 || !id.chars().all(|c| c.is_ascii_digit()) {
        return ctx
            .reply(format!("📌 Contoh: `{}ffstalk 123456789`", ctx.used_prefix))
            .await;
    }
    // Endpoint publik GoPay Games (cek akun sebelum top-up, tanpa key).
    let client = scrape::http_client(20)?;
    let resp = client
        .post("https://gopay.co.id/games/v1/order/user-account")
        .header("User-Agent", MOBILE_UA)
        .json(&serde_json::json!({"code": "FREEFIRE", "data": {"userId": id}}))
        .send()
        .await?;
    let status = resp.status().as_u16();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if status == 404 {
        return ctx
            .reply(format!("❌ ID Free Fire {id} tidak ditemukan."))
            .await;
    }
    match parse_ff_json(&v, &id) {
        Some(text) => ctx.reply(text).await,
        None => ctx
            .reply(format!(
                "❌ Gagal cek ID Free Fire {id} (HTTP {status}). Coba lagi nanti."
            ))
            .await,
    }
}

pub fn parse_enka_json(v: &Value, uid: &str) -> Option<String> {
    let p = &v["playerInfo"];
    let nickname = p["nickname"].as_str()?;
    let chars = p["showAvatarInfoList"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    Some(format!(
        "✨ *GENSHIN IMPACT*\n\n\
         > UID: {uid} ({})\n> Nickname: {nickname}\n\
         > Level AR: {}\n> World Level: {}\n> Signature: {}\n\
         > Achievement: {}\n> Karakter showcase: {chars}",
        v["region"].as_str().unwrap_or("-"),
        p["level"].as_u64().unwrap_or(0),
        p["worldLevel"].as_u64().unwrap_or(0),
        p["signature"].as_str().unwrap_or("-"),
        p["finishAchievementNum"].as_u64().unwrap_or(0),
    ))
}

async fn genshin_cmd(ctx: &Ctx) -> anyhow::Result<()> {
    let uid = arg1(ctx);
    if uid.len() < 9 || uid.len() > 10 || !uid.chars().all(|c| c.is_ascii_digit()) {
        return ctx
            .reply(format!("📌 Contoh: `{}genshinstalk 800000001`", ctx.used_prefix))
            .await;
    }
    // Enka.Network API publik keyless (data showcase in-game).
    match fetch_json(
        &format!("https://enka.network/api/uid/{uid}"),
        &[("user-agent", "asuma-bot-rust")],
    )
    .await
    {
        Ok((200, v)) => match parse_enka_json(&v, &uid) {
            Some(text) => ctx.reply(text).await,
            None => ctx.reply(format!("❌ UID {uid} tidak ditemukan/showcase tertutup.")).await,
        },
        Ok((404, _)) => ctx.reply(format!("❌ UID {uid} tidak ditemukan.")).await,
        Ok((status, _)) => ctx
            .reply(format!("❌ Enka menjawab HTTP {status}, coba lagi nanti."))
            .await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// Tests parser (fixture, tanpa jaringan).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn platform_dan_klasifikasi() {
        assert!(PLATFORMS.len() >= 40, "platform {}", PLATFORMS.len());
        assert_eq!(classify_status(200, "https://github.com/x"), Presence::Found);
        assert_eq!(classify_status(404, "https://github.com/x"), Presence::NotFound);
        assert_eq!(classify_status(403, "https://x.com/x"), Presence::Maybe);
        assert_eq!(classify_status(429, "https://instagram.com/x"), Presence::Maybe);
        assert_eq!(
            classify_status(200, "https://www.instagram.com/accounts/login/?next=/x"),
            Presence::Maybe
        );
    }

    #[test]
    fn validasi_input() {
        assert_eq!(valid_domain("https://Google.COM/path"), Some("google.com".into()));
        assert_eq!(valid_domain("localhost"), None);
        assert_eq!(valid_domain("192.168.1.1"), None);
        assert_eq!(valid_domain("bukan domain"), None);
        assert_eq!(valid_username("@renzy_1"), Some("renzy_1".into()));
        assert_eq!(valid_username("a b"), None);
        assert_eq!(valid_username(""), None);
    }

    #[test]
    fn parse_ipwho_dan_doh() {
        let v = json!({"success":true,"ip":"8.8.8.8","type":"IPv4","country":"United States",
            "country_code":"US","region":"California","city":"San Jose","latitude":37.3,
            "longitude":-121.8,"postal":"95025",
            "connection":{"isp":"Google LLC","org":"Google","asn":15169},
            "timezone":{"id":"America/Los_Angeles","utc":"-08:00"},
            "security":{"vpn":false,"proxy":false,"tor":false}});
        let text = parse_ipwho(&v).unwrap();
        assert!(text.contains("Google LLC") && text.contains("15169"));
        assert!(parse_ipwho(&json!({"success":false})).is_none());

        let doh = json!({"Answer":[{"data":"10 smtp.google.com."},{"data":"20 alt.google.com."}]});
        assert_eq!(parse_doh(&doh).len(), 2);
        assert!(parse_doh(&json!({})).is_empty());
    }

    #[test]
    fn parse_rdap_fixture() {
        let v = json!({
            "ldhName":"GOOGLE.COM","status":["client delete prohibited"],
            "entities":[{"roles":["registrar"],"vcardArray":["vcard",[["fn",{},"text","MarkMonitor Inc."]]]}],
            "events":[{"eventAction":"registration","eventDate":"1997-09-15T04:00:00Z"},
                      {"eventAction":"expiration","eventDate":"2028-09-14T04:00:00Z"}],
            "nameservers":[{"ldhName":"NS1.GOOGLE.COM"}],
            "secureDNS":{"delegationSigned":true}
        });
        let text = parse_rdap(&v);
        assert!(text.contains("google.com"));
        assert!(text.contains("MarkMonitor"));
        assert!(text.contains("1997-09-15"));
        assert!(text.contains("ns1.google.com"));
        assert!(text.contains("DNSSEC: aktif"));
    }

    #[test]
    fn parse_email_dan_disposable() {
        assert_eq!(
            parse_email("Nama@Gmail.com"),
            Some(("nama@gmail.com".into(), "gmail.com".into()))
        );
        assert!(parse_email("bukan-email").is_none());
        assert!(parse_email("@gmail.com").is_none());
        assert!(parse_email("a@localhost").is_none());
        assert!(is_disposable("mailinator.com"));
        assert!(!is_disposable("gmail.com"));
    }

    #[test]
    fn parse_sertifikat() {
        let v = json!([
            {"dns_names":["*.example.com","example.com","www.example.com"]},
            {"dns_names":["api.example.com","lain.org"]}
        ]);
        let names = certspotter_names(&v, "example.com");
        assert_eq!(names.len(), 2);
        assert!(names.contains("www.example.com"));

        let crt = json!([{"name_value":"*.example.com\nmail.example.com"}]);
        assert!(crtsh_names(&crt, "example.com").contains("mail.example.com"));

        let ssl = json!([{"issuer":{"friendly_name":"Sectigo"},
            "not_before":"2026-09-24T00:00:00Z","not_after":"2026-12-21T09:32:54Z","revoked":false}]);
        let text = parse_ssl(&ssl, "example.com").unwrap();
        assert!(text.contains("Sectigo") && text.contains("2026-12-21"));
        assert!(parse_ssl(&json!([]), "example.com").is_none());
    }

    #[test]
    fn parse_wayback_dan_dork() {
        let v = json!({"archived_snapshots":{"closest":{"available":true,"status":"200",
            "url":"http://web.archive.org/web/20261220000021/https://www.google.com/",
            "timestamp":"20261220000021"}}});
        let text = parse_wayback(&v, "google.com");
        assert!(text.contains("2026-12-20"));
        assert!(parse_wayback(&json!({"archived_snapshots":{}}), "x.com").contains("belum"));

        let links = dork_links("renzy");
        assert!(links.len() >= 6);
        assert!(links.iter().all(|(_, l)| l.starts_with("https://www.google.com/search?q=")));
    }

    #[test]
    fn parse_stalker_fixture() {
        let gh = r#"<meta property="og:title" content="torvalds - Overview" />
            <meta property="og:description" content="torvalds has 13 repositories available." />"#;
        assert!(parse_github_html(gh, "torvalds").unwrap().contains("13"));
        assert!(parse_github_html(gh, "oranglain").is_none());

        let ig = json!({"data":{"user":{"username":"instagram","full_name":"Instagram",
            "biography":"bio","is_private":false,"is_verified":true,
            "edge_followed_by":{"count":650000000},"edge_follow":{"count":10},
            "edge_owner_to_timeline_media":{"count":7000}}}});
        let text = parse_ig_json(&ig).unwrap();
        assert!(text.contains("@instagram") && text.contains("650,0 jt"));

        let tt = r#"{"user":{"uniqueId":"tiktok","nickname":"TikTok","verified":true},
            "stats":{"followerCount":98100000,"followingCount":10,"heartCount":1000,"videoCount":5}}"#;
        let text = parse_tiktok_html(tt, "tiktok").unwrap();
        assert!(text.contains("98,1 jt") && text.contains("✅"));
        assert!(parse_tiktok_html(tt, "bukan").is_none());

        let yt = r#"<meta property="og:title" content="YouTube">
            <meta property="og:description" content="Channel resmi">
            <meta property="og:url" content="https://www.youtube.com/channel/UCx">"#;
        assert!(parse_youtube_html(yt, "YouTube").unwrap().contains("Channel resmi"));

        let ff = json!({"data":{"username":"RenzyFF"}});
        assert!(parse_ff_json(&ff, "123").unwrap().contains("RenzyFF"));
        assert!(parse_ff_json(&json!({}), "123").is_none());

        let enka = json!({"region":"ASIA","playerInfo":{"nickname":"CYn1","level":25,
            "worldLevel":1,"signature":"halo","finishAchievementNum":11,
            "showAvatarInfoList":[{},{}]}});
        let text = parse_enka_json(&enka, "800000001").unwrap();
        assert!(text.contains("CYn1") && text.contains("Karakter showcase: 2"));
    }

    #[test]
    fn tanggal_dan_angka() {
        assert_eq!(days_from_ymd(1970, 1, 1), 0);
        assert_eq!(days_from_ymd(2000, 1, 1), 10957);
        assert!(days_until_iso("2999-01-01T00:00:00Z").unwrap() > 0);
        assert!(days_until_iso("bukan").is_none());
        assert_eq!(fmt_num(999), "999");
        assert_eq!(fmt_num(1500), "1,5 rb");
        assert_eq!(fmt_num(2_000_000), "2,0 jt");
    }
}
