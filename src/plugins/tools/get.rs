use std::time::Duration;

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
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return ctx
            .reply("❌ URL harus diawali dengan http:// atau https://")
            .await;
    }
    let resp = ctx
        .state
        .http
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120.0 Safari/537.36",
        )
        .timeout(Duration::from_secs(15))
        .send()
        .await;
    let resp = match resp {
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
    let bytes = resp.bytes().await.unwrap_or_default();
    if bytes.len() > 10 * 1024 * 1024 {
        return ctx.reply("❌ Response terlalu besar (maks 10 MB).").await;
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
