//! Tools info tanpa API key: cuaca (Open-Meteo), sholat (Aladhan),
//! wiki (Wikipedia ID), translate (MyMemory).

use std::time::Duration;

use crate::lib::handle::Ctx;

async fn get_json(ctx: &Ctx, url: &str, query: &[(&str, &str)]) -> anyhow::Result<serde_json::Value> {
    let resp = ctx
        .state
        .http
        .get(url)
        .query(query)
        .timeout(Duration::from_secs(20))
        .send()
        .await?;
    Ok(resp.error_for_status()?.json().await?)
}

fn weather_desc(code: i64) -> &'static str {
    match code {
        0 => "Cerah ☀️",
        1..=3 => "Berawan sebagian ⛅",
        45 | 48 => "Berkabut 🌫️",
        51..=57 => "Gerimis 🌦️",
        61..=67 => "Hujan 🌧️",
        71..=77 => "Salju ❄️",
        80..=82 => "Hujan deras 🌧️",
        95..=99 => "Badai petir ⛈️",
        _ => "Tidak diketahui",
    }
}

pub async fn cuaca(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.text.trim().is_empty() {
        return ctx
            .reply(format!("📌 Contoh: {}cuaca Jakarta", ctx.used_prefix))
            .await;
    }
    let geo = get_json(
        ctx,
        "https://geocoding-api.open-meteo.com/v1/search",
        &[("name", ctx.text.trim()), ("count", "1"), ("language", "id")],
    )
    .await;
    let place = geo
        .ok()
        .and_then(|v| v.pointer("/results/0").cloned());
    let Some(place) = place else {
        return ctx
            .reply(format!("❌ Kota \"{}\" tidak ditemukan.", ctx.text.trim()))
            .await;
    };
    let lat = place.get("latitude").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let lon = place.get("longitude").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let name = place.get("name").and_then(|v| v.as_str()).unwrap_or("-");
    let region = place.get("admin1").and_then(|v| v.as_str()).unwrap_or("");
    let fc = get_json(
        ctx,
        "https://api.open-meteo.com/v1/forecast",
        &[
            ("latitude", &lat.to_string()),
            ("longitude", &lon.to_string()),
            (
                "current",
                "temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m",
            ),
            ("daily", "temperature_2m_max,temperature_2m_min"),
            ("timezone", "auto"),
            ("forecast_days", "1"),
        ],
    )
    .await;
    let Ok(fc) = fc else {
        return ctx.reply("❌ Gagal mengambil data cuaca. Coba lagi nanti.").await;
    };
    let cur = fc.get("current").cloned().unwrap_or_default();
    let num = |v: &serde_json::Value, key: &str| {
        v.get(key)
            .and_then(|x| x.as_f64())
            .map(|x| format!("{x:.0}"))
            .unwrap_or_else(|| "-".into())
    };
    let code = cur.get("weather_code").and_then(|v| v.as_i64()).unwrap_or(-1);
    let daily = fc.get("daily").cloned().unwrap_or_default();
    let day_num = |key: &str| {
        daily
            .get(key)
            .and_then(|a| a.get(0))
            .and_then(|x| x.as_f64())
            .map(|x| format!("{x:.0}"))
            .unwrap_or_else(|| "-".into())
    };
    ctx.reply(format!(
        "🌤️ *Cuaca {name}* {}\n\n🌡️ Suhu: {}°C (terasa {}°C)\n📈 Maks {}°C / 📉 Min {}°C\n💧 Kelembapan: {}%\n💨 Angin: {} km/jam\n📝 Kondisi: {}",
        if region.is_empty() {
            String::new()
        } else {
            format!("({region})")
        },
        num(&cur, "temperature_2m"),
        num(&cur, "apparent_temperature"),
        day_num("temperature_2m_max"),
        day_num("temperature_2m_min"),
        num(&cur, "relative_humidity_2m"),
        num(&cur, "wind_speed_10m"),
        weather_desc(code),
    ))
    .await
}

pub async fn sholat(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.text.trim().is_empty() {
        return ctx
            .reply(format!("📌 Contoh: {}sholat Jakarta", ctx.used_prefix))
            .await;
    }
    // Method 20 = Kemenag RI.
    let data = get_json(
        ctx,
        "https://api.aladhan.com/v1/timingsByCity",
        &[
            ("city", ctx.text.trim()),
            ("country", "Indonesia"),
            ("method", "20"),
        ],
    )
    .await;
    let timings = data
        .ok()
        .and_then(|v| v.pointer("/data/timings").cloned());
    let Some(t) = timings else {
        return ctx
            .reply(format!(
                "❌ Jadwal sholat untuk \"{}\" tidak ditemukan. Coba nama kota lain.",
                ctx.text.trim()
            ))
            .await;
    };
    let get = |key: &str| {
        t.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("-")
            .chars()
            .take(5)
            .collect::<String>()
    };
    ctx.reply(format!(
        "🕌 *Jadwal Sholat {}*\n\n🌅 Subuh: {}\n🌄 Terbit: {}\n☀️ Dzuhur: {}\n🌤️ Ashar: {}\n🌇 Maghrib: {}\n🌙 Isya: {}",
        ctx.text.trim(),
        get("Fajr"),
        get("Sunrise"),
        get("Dhuhr"),
        get("Asr"),
        get("Maghrib"),
        get("Isha"),
    ))
    .await
}

pub async fn wiki(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.text.trim().is_empty() {
        return ctx
            .reply(format!("📌 Contoh: {}wiki Indonesia", ctx.used_prefix))
            .await;
    }
    let title = ctx.text.trim().replace(' ', "_");
    let url = format!(
        "https://id.wikipedia.org/api/rest_v1/page/summary/{}",
        urlencoding(&title)
    );
    let data = get_json(ctx, &url, &[]).await;
    let Ok(data) = data else {
        return ctx
            .reply(format!(
                "❌ Artikel \"{}\" tidak ditemukan di Wikipedia Indonesia.",
                ctx.text.trim()
            ))
            .await;
    };
    let heading = data.get("title").and_then(|v| v.as_str()).unwrap_or("-");
    let extract = data.get("extract").and_then(|v| v.as_str()).unwrap_or("");
    let link = data
        .pointer("/content_urls/desktop/page")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let short: String = extract.chars().take(1500).collect();
    ctx.reply(format!("📚 *{heading}*\n\n{short}\n\n🔗 {link}"))
        .await
}

/// Encoding URL minimal untuk judul artikel.
fn urlencoding(s: &str) -> String {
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

/// Parse argumen translate: "<kode> <teks>" -> (kode, teks).
pub fn parse_translate(text: &str) -> Option<(String, String)> {
    let mut parts = text.trim().splitn(2, char::is_whitespace);
    let code = parts.next()?.trim().to_lowercase();
    let body = parts.next()?.trim().to_string();
    if code.len() < 2 || code.len() > 5 || body.is_empty() {
        return None;
    }
    Some((code, body))
}

pub async fn translate(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((code, body)) = parse_translate(&ctx.text) else {
        return ctx
            .reply(format!(
                "📌 Contoh: {0}translate en halo apa kabar\n{0}translate id hello how are you",
                ctx.used_prefix
            ))
            .await;
    };
    // MyMemory gratis tanpa key; sumber "autodetect" best-effort.
    let mut translated: Option<String> = None;
    for source in ["autodetect", "id", "en"] {
        if source == code {
            continue;
        }
        let langpair = format!("{source}|{code}");
        if let Ok(v) = get_json(
            ctx,
            "https://api.mymemory.translated.net/get",
            &[("q", body.as_str()), ("langpair", langpair.as_str())],
        )
        .await
        {
            if let Some(t) = v
                .pointer("/responseData/translatedText")
                .and_then(|x| x.as_str())
            {
                if !t.is_empty()
                    && !t.to_uppercase().contains("INVALID")
                    && !t.to_uppercase().contains("QUERY LENGTH")
                {
                    translated = Some(t.to_string());
                    break;
                }
            }
        }
    }
    match translated {
        Some(t) => ctx.reply(format!("🌐 *Terjemahan ({code})*\n\n{t}")).await,
        None => ctx
            .reply("❌ Gagal menerjemahkan. Cek kode bahasa (en/id/ja/ko/ar/dll) lalu coba lagi.")
            .await,
    }
}

#[cfg(test)]
mod tests {
    use super::parse_translate;

    #[test]
    fn parse_argumen_translate() {
        assert_eq!(
            parse_translate("en halo apa kabar"),
            Some(("en".into(), "halo apa kabar".into()))
        );
        assert_eq!(parse_translate("en"), None);
        assert_eq!(parse_translate(""), None);
    }
}
