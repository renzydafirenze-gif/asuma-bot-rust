//! .ssweb/.screenshot (Microlink, preset desktop/tablet/phone/all),
//! .scrape (metadata + link teratas) & .headers (status + header).
//! Port @asuma-labs/scrape (MIT) — lihat src/lib/scrape.rs.

use crate::lib::handle::Ctx;
use crate::lib::scrape;
use crate::lib::setup;

const MAX_IMAGE_MB: usize = 16;

pub async fn ssweb(ctx: &Ctx) -> anyhow::Result<()> {
    let (devices, url) = match scrape::parse_ssweb_args(&ctx.args) {
        Ok(v) => v,
        Err(_usage) => {
            return ctx
                .reply(format!(
                    "📌 Contoh: {}{} https://example.com\nPreset: {}{} phone|tablet|all https://example.com",
                    ctx.used_prefix, ctx.command, ctx.used_prefix, ctx.command
                ))
                .await
        }
    };
    if let Err(e) = scrape::validate_public_url(&url) {
        return ctx.reply(format!("❌ {e}")).await;
    }
    let total = devices.len();
    ctx.reply(if total > 1 {
        format!("⏳ Mengambil {total} screenshot (desktop/tablet/phone)...")
    } else {
        "⏳ Mengambil screenshot...".to_string()
    })
    .await?;
    let mut sent = 0;
    let mut failures: Vec<String> = Vec::new();
    for device in devices {
        let result = async {
            let shot = scrape::fetch_screenshot_preset(&url, device).await?;
            let bytes = scrape::download_bytes(&shot.url, MAX_IMAGE_MB * 1024 * 1024).await?;
            let caption = format!(
                "📸 *Screenshot {}* ({}×{})\n{url}",
                device.label, device.width, device.height
            );
            setup::send_image(ctx.client(), ctx.chat(), bytes, Some(&caption)).await
        }
        .await;
        match result {
            Ok(()) => sent += 1,
            Err(e) => failures.push(format!("{}: {e}", device.label)),
        }
    }
    if sent == 0 {
        ctx.reply(format!("❌ Screenshot gagal: {}", failures.join("; ")))
            .await
    } else if !failures.is_empty() {
        ctx.reply(format!("⚠️ Sebagian gagal: {}", failures.join("; ")))
            .await
    } else {
        Ok(())
    }
}

pub async fn scrape_page(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(url) = ctx.args.first() else {
        return ctx
            .reply(format!(
                "📌 Contoh: {}{} https://example.com",
                ctx.used_prefix, ctx.command
            ))
            .await;
    };
    if let Err(e) = scrape::validate_public_url(url) {
        return ctx.reply(format!("❌ {e}")).await;
    }
    ctx.reply("⏳ Mengambil halaman...").await?;
    match scrape::fetch_page_metadata(url).await {
        Ok((final_url, status, m)) => {
            let dash = |v: &Option<String>| v.as_deref().unwrap_or("-").to_string();
            let mut text = format!(
                "🕷️ *Scrape*\n\n*🔗 URL:* {final_url}\n*📡 Status:* {status}\n*📄 Judul:* {}\n*📝 Deskripsi:* {}",
                dash(&m.title),
                dash(&m.description)
            );
            if let Some(lang) = &m.language {
                text += &format!("\n*🌐 Bahasa:* {lang}");
            }
            if let Some(canonical) = &m.canonical {
                if canonical != &final_url {
                    text += &format!("\n*🧭 Canonical:* {canonical}");
                }
            }
            if let Some(og) = &m.og_image {
                text += &format!("\n*🖼️ OG Image:* {og}");
            }
            text += &format!("\n*🔗 Link:* {} | *🖼️ Gambar:* {}", m.links, m.images);
            if !m.top_links.is_empty() {
                text += "\n\n*🔗 Link teratas:*";
                for (i, link) in m.top_links.iter().enumerate() {
                    let shown_url: String = link.url.chars().take(120).collect();
                    if link.text.is_empty() {
                        text += &format!("\n{}. {shown_url}", i + 1);
                    } else {
                        let label: String = link.text.chars().take(60).collect();
                        text += &format!("\n{}. {label}\n{shown_url}", i + 1);
                    }
                }
            }
            ctx.reply(text).await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

pub async fn headers(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(url) = ctx.args.first() else {
        return ctx
            .reply(format!(
                "📌 Contoh: {}{} https://example.com",
                ctx.used_prefix, ctx.command
            ))
            .await;
    };
    if let Err(e) = scrape::validate_public_url(url) {
        return ctx.reply(format!("❌ {e}")).await;
    }
    ctx.reply("⏳ Mengambil headers...").await?;
    match scrape::fetch_headers(url).await {
        Ok(info) => ctx.reply(scrape::format_headers(&info)).await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}
