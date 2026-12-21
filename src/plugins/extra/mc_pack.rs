//! `.mcs <host>[:port]` (order Renzy 2026-12-21 "tambahin fitur
//! .mcs itu buat cek info server minecraft kek jumlah player").
//!
//! Status server Minecraft via API publik mcsrvstat.us (tanpa
//! key): Java `api.mcsrvstat.us/3/<host>`, Bedrock
//! `api.mcsrvstat.us/bedrock/3/<host>`. Default coba Java dulu,
//! offline -> fallback Bedrock; `.mcs bedrock <host>` langsung
//! Bedrock. IP dan port ditampilkan terpisah (preferensi Renzy).

use std::time::Instant;

use base64::Engine;
use serde_json::Value;

use crate::lib::handle::Ctx;
use crate::lib::scrape;
use crate::lib::setup;

pub const COMMANDS: &[&str] = &["mcs", "mcserver", "cekserver", "mcstatus"];

const UA: &str = "AsumaMD-Rust/1.0 (WhatsApp bot; +https://github.com/renzydafirenze-gif/asuma-bot-rust)";
pub const DEFAULT_JAVA_PORT: u16 = 25565;
pub const DEFAULT_BEDROCK_PORT: u16 = 19132;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Java,
    Bedrock,
}

impl Edition {
    pub fn label(self) -> &'static str {
        match self {
            Edition::Java => "Java",
            Edition::Bedrock => "Bedrock",
        }
    }
    pub fn default_port(self) -> u16 {
        match self {
            Edition::Java => DEFAULT_JAVA_PORT,
            Edition::Bedrock => DEFAULT_BEDROCK_PORT,
        }
    }
    fn api_url(self, host: &str, port: Option<u16>) -> String {
        let target = match port {
            Some(p) => format!("{host}:{p}"),
            None => host.to_string(),
        };
        match self {
            Edition::Java => format!("https://api.mcsrvstat.us/3/{target}"),
            Edition::Bedrock => format!("https://api.mcsrvstat.us/bedrock/3/{target}"),
        }
    }
}

/// Parse argumen: `[java|bedrock|pe] <host>[:port]`.
/// Host boleh pakai skema/path (dibuang), IPv6 pakai kurung siku.
pub fn parse_target(text: &str) -> Result<(Option<Edition>, String, Option<u16>), String> {
    let mut parts = text.split_whitespace();
    let first = parts.next().unwrap_or("").trim();
    if first.is_empty() {
        return Err("host kosong".into());
    }
    let (edition, host_raw) = match first.to_lowercase().as_str() {
        "java" => (Some(Edition::Java), parts.next().unwrap_or("")),
        "bedrock" | "pe" | "mcpe" => (Some(Edition::Bedrock), parts.next().unwrap_or("")),
        _ => (None, first),
    };
    if host_raw.is_empty() {
        return Err("host kosong".into());
    }
    // Buang skema dan path: https://play.example.com/abc -> play.example.com
    let mut s = host_raw.trim();
    if let Some(idx) = s.find("://") {
        s = &s[idx + 3..];
    }
    if let Some(idx) = s.find('/') {
        s = &s[..idx];
    }
    if let Some(idx) = s.rfind('@') {
        s = &s[idx + 1..];
    }
    let s = s.trim_end_matches('.');
    if s.is_empty() {
        return Err("host kosong".into());
    }
    // Pisah port: [ipv6]:port atau host:port.
    let (host, port) = if let Some(rest) = s.strip_prefix('[') {
        match rest.split_once(']') {
            Some((h, tail)) => {
                let p = if tail.is_empty() {
                    None
                } else if let Some(p) = tail.strip_prefix(':') {
                    Some(parse_port(p)?)
                } else {
                    return Err(format!("format host tidak valid: {host_raw}"));
                };
                (h.to_string(), p)
            }
            None => return Err(format!("format host tidak valid: {host_raw}")),
        }
    } else if let Some((h, p)) = s.rsplit_once(':') {
        if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() {
            (h.to_string(), Some(parse_port(p)?))
        } else {
            return Err(format!("port tidak valid: {p}"));
        }
    } else {
        (s.to_string(), None)
    };
    validate_host(&host)?;
    Ok((edition, host.to_lowercase(), port))
}

fn parse_port(p: &str) -> Result<u16, String> {
    match p.parse::<u32>() {
        Ok(n) if (1..=65535).contains(&n) => Ok(n as u16),
        _ => Err(format!("port tidak valid: {p} (harus 1-65535)")),
    }
}

pub fn validate_host(host: &str) -> Result<(), String> {
    if host.is_empty() || host.len() > 253 {
        return Err("host tidak valid".into());
    }
    // IPv6 polos (tanpa kurung) diterima apa adanya bila parse.
    if host.contains(':') {
        return if host.parse::<std::net::Ipv6Addr>().is_ok() {
            Ok(())
        } else {
            Err(format!("host tidak valid: {host}"))
        };
    }
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(format!("host tidak valid: {host}"));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(format!("host tidak valid: {host}"));
        }
        if !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!("host tidak valid: {host}"));
        }
    }
    Ok(())
}

/// Buang kode format Minecraft (§x, termasuk hex §x§f§f..) dari teks.
pub fn clean_motd_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            // Lewati satu karakter kode sesudahnya.
            let _ = chars.next();
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// MOTD bersih dari JSON API: utamakan motd.clean, fallback raw
/// yang dibersihkan dari kode §.
pub fn motd_lines(v: &Value) -> Vec<String> {
    let motd = &v["motd"];
    for key in ["clean", "raw"] {
        if let Some(arr) = motd[key].as_array() {
            let lines: Vec<String> = arr
                .iter()
                .filter_map(|x| x.as_str())
                .map(clean_motd_line)
                .filter(|l| !l.is_empty())
                .collect();
            if !lines.is_empty() {
                return lines;
            }
        }
        if let Some(s) = motd[key].as_str() {
            let lines: Vec<String> = s
                .lines()
                .map(clean_motd_line)
                .filter(|l| !l.is_empty())
                .collect();
            if !lines.is_empty() {
                return lines;
            }
        }
    }
    Vec::new()
}

pub fn player_names(v: &Value) -> Vec<String> {
    let Some(arr) = v["players"]["list"].as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|p| {
            p.as_str()
                .map(|s| s.to_string())
                .or_else(|| p["name"].as_str().map(|s| s.to_string()))
        })
        .map(|n| clean_motd_line(&n))
        .filter(|n| !n.is_empty())
        .collect()
}

/// Icon server: data URI base64 PNG dari API -> bytes (maks 512 KB).
pub fn icon_bytes(v: &Value) -> Option<Vec<u8>> {
    let icon = v["icon"].as_str()?;
    let b64 = icon.split_once(",").map(|(_, b)| b).unwrap_or(icon);
    if b64.len() > 700_000 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    if bytes.is_empty() || bytes.len() > 512 * 1024 {
        return None;
    }
    Some(bytes)
}

/// Susun laporan status. `host`/`port` = yang diketik user (port
/// None = default edisi); IP hasil resolve API ditampilkan
/// terpisah dari port.
pub fn format_status(
    v: &Value,
    edition: Edition,
    host: &str,
    port: Option<u16>,
    api_ms: Option<u128>,
) -> String {
    let online = v["online"].as_bool().unwrap_or(false);
    let shown_port = v["port"]
        .as_u64()
        .map(|p| p as u16)
        .unwrap_or_else(|| port.unwrap_or_else(|| edition.default_port()));
    let mut out = String::new();
    if online {
        out += &format!("🟢 *Server Minecraft ONLINE* ({})\n", edition.label());
    } else {
        out += &format!("🔴 *Server Minecraft OFFLINE* ({})\n", edition.label());
    }
    out += &format!("\n🌐 Host: {host}\n");
    // IP resolve: jangan tampilkan 127.0.0.1 palsu saat DNS gagal.
    if let Some(ip) = v["ip"].as_str() {
        if online || ip != "127.0.0.1" {
            out += &format!("📍 IP: {ip}\n");
        }
    }
    out += &format!("🔌 Port: {shown_port}\n");
    if !online {
        if let Some(errors) = v["debug"]["errors"].as_array() {
            for e in errors {
                if let Some(msg) = e["message"].as_str() {
                    out += &format!("\n⚠️ {msg}");
                }
            }
        }
        out += "\n\nServer tidak merespons ping. Cek lagi host/port-nya, atau servernya memang mati.";
        return out;
    }
    let motd = motd_lines(v);
    if !motd.is_empty() {
        out += &format!("\n📜 *MOTD:*\n{}\n", motd.join("\n"));
    }
    if let Some(version) = v["version"].as_str() {
        if !version.trim().is_empty() {
            out += &format!("\n🧩 Versi: {}", clean_motd_line(version));
        }
    }
    if let Some(proto) = v["protocol"]["name"].as_str() {
        if !proto.trim().is_empty() {
            out += &format!("\n📡 Protokol: {proto}");
        }
    }
    if let Some(software) = v["software"].as_str() {
        if !software.trim().is_empty() {
            out += &format!("\n⚙️ Software: {}", clean_motd_line(software));
        }
    }
    if let Some(map) = v["map"]["clean"].as_str().or_else(|| v["map"].as_str()) {
        if !map.trim().is_empty() {
            out += &format!("\n🗺️ Map: {}", clean_motd_line(map));
        }
    }
    if let Some(mode) = v["gamemode"].as_str() {
        if !mode.trim().is_empty() {
            out += &format!("\n🎮 Gamemode: {mode}");
        }
    }
    let online_n = v["players"]["online"].as_u64();
    let max_n = v["players"]["max"].as_u64();
    if let (Some(o), Some(m)) = (online_n, max_n) {
        out += &format!("\n\n👥 *Player: {o}/{m} online*");
        let names = player_names(v);
        if !names.is_empty() {
            let shown: Vec<&String> = names.iter().take(20).collect();
            out += &format!(
                "\n{}",
                shown
                    .iter()
                    .map(|n| format!("• {n}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            if names.len() > 20 {
                out += &format!("\n…dan {} lainnya", names.len() - 20);
            }
        }
    }
    if let Some(ms) = api_ms {
        out += &format!("\n\n⏱️ Respons API: {ms} ms");
    }
    out
}

async fn fetch_status(edition: Edition, host: &str, port: Option<u16>) -> anyhow::Result<(Value, u128)> {
    let url = edition.api_url(host, port);
    let start = Instant::now();
    let resp = scrape::http_client(15)?
        .get(&url)
        .header("User-Agent", UA)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("gagal menghubungi mcsrvstat.us ({e})"))?;
    let status = resp.status();
    if status.as_u16() == 429 {
        anyhow::bail!("mcsrvstat.us rate limit (429), tunggu sebentar lalu coba lagi");
    }
    if !status.is_success() {
        anyhow::bail!("mcsrvstat.us menjawab {status}");
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("respons mcsrvstat.us tidak valid"))?;
    Ok((body, start.elapsed().as_millis()))
}

async fn mcs(ctx: &Ctx) -> anyhow::Result<()> {
    let p = &ctx.used_prefix;
    let text = ctx.text.trim();
    if text.is_empty() {
        return ctx
            .reply(format!(
                "⛏️ *CEK SERVER MINECRAFT*\n\nContoh:\n{p}mcs play.example.com\n{p}mcs mc.hypixel.net\n{p}mcs play.example.com:25566\n{p}mcs bedrock play.example.com"
            ))
            .await;
    }
    let (edition, host, port) = match parse_target(text) {
        Ok(t) => t,
        Err(e) => {
            return ctx
                .reply(format!(
                    "❌ {e}\nContoh: {p}mcs play.example.com atau {p}mcs bedrock play.example.com:19132"
                ))
                .await;
        }
    };
    // Edisi eksplisit: satu kali cek. Tanpa edisi: Java dulu,
    // offline -> fallback Bedrock (port sama bila user menulisnya).
    let attempts: Vec<Edition> = match edition {
        Some(e) => vec![e],
        None => vec![Edition::Java, Edition::Bedrock],
    };
    let mut last: Option<(Edition, Value, u128)> = None;
    let mut last_err: Option<String> = None;
    for ed in attempts {
        match fetch_status(ed, &host, port).await {
            Ok((v, ms)) => {
                let online = v["online"].as_bool().unwrap_or(false);
                last = Some((ed, v, ms));
                if online {
                    break;
                }
            }
            Err(e) => last_err = Some(e.to_string()),
        }
    }
    let Some((ed, v, ms)) = last else {
        return ctx
            .reply(format!(
                "❌ {}",
                last_err.unwrap_or_else(|| "gagal mengecek server".into())
            ))
            .await;
    };
    let report = format_status(&v, ed, &host, port, Some(ms));
    if let Some(icon) = icon_bytes(&v) {
        // Icon server sebagai gambar + laporan jadi caption;
        // gagal kirim gambar -> fallback teks.
        if setup::send_image(ctx.client(), ctx.chat(), icon, Some(&report))
            .await
            .is_ok()
        {
            return Ok(());
        }
    }
    ctx.reply(report).await
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if !COMMANDS.contains(&ctx.command.as_str()) {
        return Ok(false);
    }
    mcs(ctx).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_host_port_edition() {
        assert_eq!(
            parse_target("mc.hypixel.net").unwrap(),
            (None, "mc.hypixel.net".into(), None)
        );
        assert_eq!(
            parse_target("play.example.com:25566").unwrap(),
            (None, "play.example.com".into(), Some(25566))
        );
        assert_eq!(
            parse_target("bedrock play.example.com").unwrap(),
            (Some(Edition::Bedrock), "play.example.com".into(), None)
        );
        assert_eq!(
            parse_target("java 67.213.113.125:47136").unwrap(),
            (Some(Edition::Java), "67.213.113.125".into(), Some(47136))
        );
        assert_eq!(
            parse_target("https://play.example.com/abc").unwrap().1,
            "play.example.com"
        );
        assert!(parse_target("").is_err());
        assert!(parse_target("bedrock").is_err());
        assert!(parse_target("host:99999").is_err());
        assert!(parse_target("host:abc").is_err());
        assert!(parse_target("host spasi.com").is_ok()); // ambil token pertama
        assert!(parse_target("-jelek-.com").is_err());
        assert!(parse_target("a..b").is_err());
    }

    #[test]
    fn motd_cleaning() {
        assert_eq!(clean_motd_line("§aHypixel §c§lSALE"), "Hypixel SALE");
        assert_eq!(
            clean_motd_line("§x§f§f§0§0§0§0Merah"),
            "Merah"
        );
        assert_eq!(clean_motd_line("  polos  "), "polos");
        let v = json!({"motd": {"raw": ["§6Server §lKeren", "§7Selamat datang"]}});
        assert_eq!(motd_lines(&v), vec!["Server Keren", "Selamat datang"]);
        let v2 = json!({"motd": {"clean": ["Bersih"], "raw": ["§aBersih"]}});
        assert_eq!(motd_lines(&v2), vec!["Bersih"]);
    }

    #[test]
    fn format_online_fixture() {
        let v = json!({
            "ip": "172.65.197.160", "port": 25565, "online": true,
            "hostname": "mc.hypixel.net",
            "motd": {"clean": ["Hypixel Network [1.8/26.4]", "HOLIDAY SALE"],
                     "raw": ["§aHypixel Network"]},
            "players": {"online": 17190, "max": 200000,
                        "list": [{"name": "Steve"}, {"name": "Alex"}]},
            "version": "Requires MC 1.8 / 1.21",
            "protocol": {"version": 47, "name": "1.8.9"}
        });
        let s = format_status(&v, Edition::Java, "mc.hypixel.net", None, Some(123));
        assert!(s.contains("ONLINE"), "{s}");
        assert!(s.contains("IP: 172.65.197.160"), "{s}");
        assert!(s.contains("Port: 25565"), "{s}");
        assert!(!s.contains("172.65.197.160:25565"), "IP/port harus terpisah: {s}");
        assert!(s.contains("Hypixel Network"), "{s}");
        assert!(s.contains("Player: 17190/200000"), "{s}");
        assert!(s.contains("• Steve"), "{s}");
        assert!(s.contains("Versi: Requires MC"), "{s}");
    }

    #[test]
    fn format_offline_bedrock_fixture() {
        let v = json!({
            "ip": "127.0.0.1", "port": 19132, "online": false,
            "hostname": "tidakada.example.com",
            "debug": {"errors": [{"type": "ip", "message": "DNS lookup failed, no IP detected."}]}
        });
        let s = format_status(&v, Edition::Bedrock, "tidakada.example.com", None, None);
        assert!(s.contains("OFFLINE"), "{s}");
        assert!(s.contains("Port: 19132"), "{s}");
        assert!(!s.contains("127.0.0.1"), "IP palsu DNS gagal jangan tampil: {s}");
        assert!(s.contains("DNS lookup failed"), "{s}");
    }

    #[test]
    fn icon_decode() {
        // PNG 1x1 transparan.
        let v = json!({"icon": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8Xw8AAwMCAO+ip1sAAAAASUVORK5CYII="});
        let bytes = icon_bytes(&v).unwrap();
        assert_eq!(&bytes[..4], b"\x89PNG");
        assert!(icon_bytes(&json!({})).is_none());
        assert!(icon_bytes(&json!({"icon": "data:image/png;base64,!!!bukan"})).is_none());
    }
}
