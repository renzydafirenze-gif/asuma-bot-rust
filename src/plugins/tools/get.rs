use std::net::IpAddr;
use std::time::Duration;

/// Validasi URL .get anti-SSRF: hanya http/https ke host publik.
/// IP privat/loopback/link-local/metadata dan hostname lokal ditolak.
/// Catatan: DNS rebinding masih mungkin; redirect tidak diikuti.
pub fn validate_public_url(raw: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(raw).map_err(|_| "URL tidak valid".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("URL harus http:// atau https://".into());
    }
    let host = url.host_str().ok_or("URL tanpa host")?.to_lowercase();
    let host = host.trim_matches(|c| c == '[' || c == ']');
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local")
        || host.ends_with(".internal") || !host.contains('.') && host.parse::<IpAddr>().is_err()
    {
        return Err("Host lokal/internal tidak diizinkan".into());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        let blocked = match ip {
            IpAddr::V4(v4) => {
                v4.is_private() || v4.is_loopback() || v4.is_link_local()
                    || v4.is_unspecified() || v4.is_broadcast() || v4.is_documentation()
                    || v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1])
                    || v4.octets()[0] >= 240
            }
            IpAddr::V6(v6) => {
                v6.is_loopback() || v6.is_unspecified()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
                    || v6.to_ipv4_mapped().map(|v4| {
                        v4.is_private() || v4.is_loopback() || v4.is_link_local()
                    }).unwrap_or(false)
            }
        };
        if blocked {
            return Err("IP privat/internal tidak diizinkan".into());
        }
    }
    Ok(url)
}

use crate::lib::handle::Ctx;

fn detect_language(url: &str, content_type: &str, data: &str) -> &'static str {
    let url = url.to_lowercase();
    if url.ends_with(".json") || content_type.contains("application/json") {
        "json"
    } else if url.ends_with(".xml") || content_type.contains("xml") || data.trim_start().starts_with("<?xml") {
        "xml"
    } else if url.ends_with(".html") || url.ends_with(".htm") || content_type.contains("text/html") || data.contains("<!DOCTYPE html") {
        "html"
    } else if url.ends_with(".css") || content_type.contains("text/css") {
        "css"
    } else if url.ends_with(".js") || url.ends_with(".mjs") || content_type.contains("javascript") {
        "javascript"
    } else if url.ends_with(".py") {
        "python"
    } else if url.ends_with(".yaml") || url.ends_with(".yml") {
        "yaml"
    } else if url.ends_with(".md") {
        "markdown"
    } else if url.ends_with(".sh") || url.ends_with(".bash") {
        "bash"
    } else if url.ends_with(".rs") {
        "rust"
    } else if url.ends_with(".go") {
        "golang"
    } else if url.ends_with(".php") {
        "php"
    } else if url.ends_with(".sql") {
        "sql"
    } else if url.ends_with(".toml") {
        "toml"
    } else {
        "javascript"
    }
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(url) = ctx.args.first() else {
        return ctx
            .reply(format!(
                "📌 *Cara penggunaan:*\n{}{} <url>\n\nContoh:\n{}{} https://asuma.my.id",
                ctx.used_prefix, ctx.command, ctx.used_prefix, ctx.command
            ))
            .await;
    };
    let parsed = match validate_public_url(url) {
        Ok(u) => u,
        Err(e) => return ctx.reply(format!("❌ {e}")).await,
    };
    if let Err(e) = crate::lib::scrape::ensure_public_dns(&parsed).await {
        return ctx.reply(format!("❌ {e}")).await;
    }
    // Client khusus tanpa redirect (anti SSRF via redirect) + timeout.
    let client = match reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(c) => c,
        Err(e) => return ctx.reply(format!("❌ GAGAL GET\n\n{e}")).await,
    };
    let resp = client
        .get(parsed)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120.0 Safari/537.36",
        )
        .send()
        .await;
    let mut resp = match resp {
        Ok(r) => r,
        Err(e) if e.is_timeout() => {
            return ctx
                .reply("❌ Request timeout. Server tidak merespon dalam 15 detik.")
                .await;
        }
        Err(e) => {
            return ctx.reply(format!("❌ GAGAL GET\n\n{e}")).await;
        }
    };
    let status = resp.status().as_u16();
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    // Streaming dengan cap 5 MB agar response raksasa tidak OOM.
    const MAX_BYTES: usize = 5 * 1024 * 1024;
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if bytes.len() + chunk.len() > MAX_BYTES {
                    return ctx.reply("❌ Response terlalu besar (maks 5 MB).").await;
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(e) => return ctx.reply(format!("❌ GAGAL GET\n\n{e}")).await,
        }
    }
    let raw = String::from_utf8_lossy(&bytes).to_string();
    let lang = detect_language(url, &content_type, &raw);
    let (title, body) = if lang == "html" {
        let title = raw
            .split("<title>")
            .nth(1)
            .and_then(|s| s.split("</title>").next())
            .unwrap_or(url)
            .trim()
            .to_string();
        // Buang tag HTML sederhana.
        let mut text = String::new();
        let mut in_tag = false;
        for c in raw.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => text.push(c),
                _ => {}
            }
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (format!("📄 {title}"), truncate(&text, 3000))
    } else {
        (format!("📡 {url}"), truncate(&raw, 5000))
    };
    // JS memakai sendRichCodeMessage; Rust mengirim teks terformat setara.
    ctx.reply(format!(
        "🌐 *GET Response*\n{title}\n\n```{lang}\n{body}\n```\n✅ Status: {status} | Type: {lang}"
    ))
    .await
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}... (truncated)", s.chars().take(max).collect::<String>())
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::validate_public_url;

    #[test]
    fn ssrf_ditolak() {
        for u in [
            "http://127.0.0.1/admin",
            "http://10.0.0.1/",
            "http://172.16.0.1/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://localhost:8080/",
            "http://foo.local/",
            "file:///etc/passwd",
            "gopher://example.com/",
        ] {
            assert!(validate_public_url(u).is_err(), "{u}");
        }
        assert!(validate_public_url("https://example.com/path").is_ok());
        assert!(validate_public_url("https://8.8.8.8/").is_ok());
    }
}
