//! Tools info tanpa REST API / API key:
//! - cuaca: scrape teks wttr.in (format kustom satu baris)
//! - sholat: hitung lokal astronomis (sudut Kemenag), tanpa jaringan
//! - wiki: scrape HTML artikel Wikipedia Indonesia
//! - translate: endpoint web Google Translate (scrape, tanpa key)

use std::time::Duration;

use crate::lib::handle::Ctx;

const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";

/// Ambil halaman web sebagai teks (scrape). Mengembalikan
/// (status HTTP, URL final setelah redirect, body).
async fn fetch_text(
    ctx: &Ctx,
    url: &str,
    query: &[(&str, &str)],
) -> Option<(u16, String, String)> {
    let resp = ctx
        .state
        .http
        .get(url)
        .query(query)
        .header("User-Agent", BROWSER_UA)
        .header("Accept-Language", "id-ID,id;q=0.9,en;q=0.8")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .ok()?;
    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let body = resp.text().await.ok()?;
    Some((status, final_url, body))
}

/// Encoding URL minimal (persen-encoding byte UTF-8).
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

// ------------------------------------------------------------------ cuaca
// Scrape wttr.in format teks satu baris:
//   https://wttr.in/<kota>?m&lang=id&format=%l|%C|%t|%f|%h|%w|%p|%P
// %l lokasi, %C kondisi, %t suhu, %f terasa, %h kelembapan,
// %w angin, %p curah hujan, %P tekanan. "m" = satuan metrik.

#[derive(Debug, PartialEq)]
struct Wttr {
    location: String,
    condition: String,
    temp: String,
    feels: String,
    humidity: String,
    wind: String,
    precip: String,
    pressure: String,
}

/// Terjemahkan kondisi bahasa Inggris wttr ke Indonesia; teks yang sudah
/// Indonesia (lang=id) diteruskan apa adanya.
fn condition_id(raw: &str) -> String {
    let c = raw.trim();
    let low = c.to_lowercase();
    let mapped = if low.contains("thunder") {
        Some("Badai petir ⛈️")
    } else if low.contains("drizzle") || low.contains("light rain") {
        Some("Gerimis 🌦️")
    } else if low.contains("heavy rain") || low.contains("torrential") {
        Some("Hujan deras 🌧️")
    } else if low.contains("rain") || low.contains("shower") {
        Some("Hujan 🌧️")
    } else if low.contains("snow") || low.contains("sleet") || low.contains("blizzard") {
        Some("Salju ❄️")
    } else if low.contains("fog") || low.contains("mist") {
        Some("Berkabut 🌫️")
    } else if low.contains("partly cloudy") {
        Some("Berawan sebagian ⛅")
    } else if low.contains("overcast") {
        Some("Mendung ☁️")
    } else if low.contains("cloudy") {
        Some("Berawan ☁️")
    } else if low.contains("sunny") || low.contains("clear") {
        Some("Cerah ☀️")
    } else {
        None
    };
    mapped.map(|s| s.to_string()).unwrap_or_else(|| c.to_string())
}

fn clean_temp(s: &str) -> String {
    s.trim().trim_start_matches('+').trim().to_string()
}

/// Parse baris teks wttr.in hasil format kustom di atas.
fn parse_wttr(body: &str) -> Option<Wttr> {
    let line = body.trim();
    let low = line.to_lowercase();
    if line.is_empty()
        || low.contains("unknown location")
        || low.contains("<html")
        || low.contains("<!doctype")
    {
        return None;
    }
    let parts: Vec<&str> = line.split('|').collect();
    if parts.len() < 8 {
        return None;
    }
    let location = parts[0].trim();
    let temp = clean_temp(parts[2]);
    // Suhu wajib mengandung angka; kalau tidak, ini bukan data cuaca
    // (mis. halaman error / kota tidak dikenal).
    if location.is_empty() || !temp.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(Wttr {
        location: location.to_string(),
        condition: condition_id(parts[1]),
        temp,
        feels: clean_temp(parts[3]),
        humidity: parts[4].trim().to_string(),
        wind: parts[5].trim().replace("km/h", "km/jam"),
        precip: parts[6].trim().replace("mm", " mm"),
        pressure: parts[7].trim().replace("hPa", " hPa"),
    })
}

pub async fn cuaca(ctx: &Ctx) -> anyhow::Result<()> {
    let city = ctx.text.trim();
    if city.is_empty() {
        return ctx
            .reply(format!("📌 Contoh: {}cuaca Jakarta", ctx.used_prefix))
            .await;
    }
    let format = urlencoding("%l|%C|%t|%f|%h|%w|%p|%P");
    let url = format!(
        "https://wttr.in/{}?m&lang=id&format={format}",
        urlencoding(city)
    );
    let fetched = fetch_text(ctx, &url, &[]).await;
    let Some((status, _final_url, body)) = fetched else {
        return ctx
            .reply("❌ Gagal mengambil data cuaca. Coba lagi nanti.")
            .await;
    };
    if status == 404 || body.to_lowercase().contains("unknown location") {
        return ctx
            .reply(format!("❌ Kota \"{city}\" tidak ditemukan."))
            .await;
    }
    let Some(w) = parse_wttr(&body).filter(|_| (200..300).contains(&status)) else {
        return ctx
            .reply("❌ Gagal mengambil data cuaca. Coba lagi nanti.")
            .await;
    };
    ctx.reply(format!(
        "🌤️ *Cuaca {}*\n\n🌡️ Suhu: {} (terasa {})\n📝 Kondisi: {}\n💧 Kelembapan: {}\n💨 Angin: {}\n🌧️ Curah hujan: {}\n🧭 Tekanan: {}",
        w.location, w.temp, w.feels, w.condition, w.humidity, w.wind, w.precip, w.pressure,
    ))
    .await
}

// ----------------------------------------------------------------- sholat
// Perhitungan lokal (tanpa jaringan) metode Kemenag RI:
// sudut Subuh 20°, Isya 18°, Ashar faktor bayangan 1 (Syafi'i),
// terbit/maghrib matahari -0,833°, ihtiyath +2 menit
// (terbit -2 menit). Posisi matahari: deklinasi + equation of time
// dari bujur ekliptika rata-rata (algoritma PrayTimes/NOAA ringkas).

struct City {
    name: &'static str,
    lat: f64,
    lon: f64,
    /// Offset UTC dalam jam (WIB 7, WITA 8, WIT 9).
    tz: i32,
}

const CITIES: &[City] = &[
    City { name: "Jakarta", lat: -6.2088, lon: 106.8456, tz: 7 },
    City { name: "Bogor", lat: -6.5971, lon: 106.8060, tz: 7 },
    City { name: "Depok", lat: -6.4025, lon: 106.7942, tz: 7 },
    City { name: "Tangerang", lat: -6.1702, lon: 106.6403, tz: 7 },
    City { name: "Bekasi", lat: -6.2383, lon: 106.9756, tz: 7 },
    City { name: "Bandung", lat: -6.9175, lon: 107.6191, tz: 7 },
    City { name: "Semarang", lat: -6.9667, lon: 110.4167, tz: 7 },
    City { name: "Yogyakarta", lat: -7.7956, lon: 110.3695, tz: 7 },
    City { name: "Surabaya", lat: -7.2575, lon: 112.7521, tz: 7 },
    City { name: "Medan", lat: 3.5952, lon: 98.6722, tz: 7 },
    City { name: "Palembang", lat: -2.9761, lon: 104.7754, tz: 7 },
    City { name: "Makassar", lat: -5.1477, lon: 119.4327, tz: 8 },
    City { name: "Denpasar", lat: -8.6705, lon: 115.2126, tz: 8 },
    City { name: "Balikpapan", lat: -1.2379, lon: 116.8529, tz: 8 },
    City { name: "Pontianak", lat: -0.0263, lon: 109.3425, tz: 7 },
    City { name: "Manado", lat: 1.4748, lon: 124.8421, tz: 8 },
    City { name: "Jayapura", lat: -2.5489, lon: 140.7017, tz: 9 },
    City { name: "Banda Aceh", lat: 5.5483, lon: 95.3238, tz: 7 },
    City { name: "Padang", lat: -0.9471, lon: 100.4172, tz: 7 },
    City { name: "Pekanbaru", lat: 0.5071, lon: 101.4478, tz: 7 },
    City { name: "Banjarmasin", lat: -3.3194, lon: 114.5908, tz: 8 },
    City { name: "Mataram", lat: -8.5833, lon: 116.1167, tz: 8 },
    City { name: "Kupang", lat: -10.1772, lon: 123.6070, tz: 8 },
    City { name: "Ambon", lat: -3.6954, lon: 128.1814, tz: 9 },
];

fn find_city(query: &str) -> Option<&'static City> {
    let q = query
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let canonical = match q.as_str() {
        "jogja" | "yogya" | "jogjakarta" => "yogyakarta",
        "aceh" => "banda aceh",
        "dki jakarta" | "jakarta pusat" => "jakarta",
        other => other,
    };
    CITIES.iter().find(|c| c.name.to_lowercase() == canonical)
}

fn fix_angle(a: f64) -> f64 {
    a.rem_euclid(360.0)
}

fn fix_hour(h: f64) -> f64 {
    h.rem_euclid(24.0)
}

/// Hari Julian untuk tanggal (tengah malam) kalender Gregorian.
fn julian_day(year: i32, month: u32, day: u32) -> f64 {
    let (mut y, mut m) = (year, month as i32);
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let a = y.div_euclid(100);
    let b = 2 - a + a.div_euclid(4);
    (365.25 * (y + 4716) as f64).floor()
        + (30.6001 * (m + 1) as f64).floor()
        + day as f64
        + b as f64
        - 1524.5
}

/// Posisi matahari pada hari Julian `jd`:
/// (deklinasi derajat, equation of time dalam jam).
fn sun_position(jd: f64) -> (f64, f64) {
    let d = jd - 2451545.0;
    let g = fix_angle(357.529 + 0.98560028 * d).to_radians(); // anomali rata-rata
    let q = fix_angle(280.459 + 0.98564736 * d); // bujur rata-rata
    let l = fix_angle(q + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians(); // bujur ekliptika
    let e = (23.439 - 0.00000036 * d).to_radians(); // kemiringan ekliptika
    let ra = fix_hour((e.cos() * l.sin()).atan2(l.cos()).to_degrees() / 15.0);
    let decl = (e.sin() * l.sin()).asin().to_degrees();
    let mut eqt = q / 15.0 - ra;
    if eqt > 12.0 {
        eqt -= 24.0;
    } else if eqt < -12.0 {
        eqt += 24.0;
    }
    (decl, eqt)
}

/// Jadwal sholat satu hari dalam jam lokal (desimal), urutan:
/// [Subuh, Terbit, Dzuhur, Ashar, Maghrib, Isya], sudah termasuk ihtiyath.
fn prayer_times(city: &City, year: i32, month: u32, day: u32) -> [f64; 6] {
    let jdate = julian_day(year, month, day) - city.lon / (15.0 * 24.0);
    let lat = city.lat.to_radians();

    let mid_day = |t: f64| fix_hour(12.0 - sun_position(jdate + t).1);
    // Waktu matahari berada `angle` derajat di bawah ufuk
    // (angle negatif = di atas ufuk, untuk Ashar).
    // dir -1 = pagi (sebelum tengah hari), +1 = sore.
    let sun_angle_time = |angle: f64, t: f64, dir: f64| {
        let decl = sun_position(jdate + t).0.to_radians();
        let noon = mid_day(t);
        let cos_h = (-angle.to_radians().sin() - decl.sin() * lat.sin())
            / (decl.cos() * lat.cos());
        let h = cos_h.clamp(-1.0, 1.0).acos().to_degrees() / 15.0;
        noon + dir * h
    };
    let asr_time = |t: f64| {
        let decl = sun_position(jdate + t).0;
        // Faktor bayangan 1: cot(alt) = 1 + tan(|lat - decl|).
        let angle = -(1.0 / (1.0 + (city.lat - decl).abs().to_radians().tan()))
            .atan()
            .to_degrees();
        sun_angle_time(angle, t, 1.0)
    };

    // Dua putaran: tebakan awal lalu hitung ulang dengan t = hasil/24
    // agar deklinasi/EqT dievaluasi dekat waktu kejadiannya.
    let mut times = [5.0, 6.0, 12.0, 13.0, 18.0, 18.0];
    for _ in 0..2 {
        let t: Vec<f64> = times.iter().map(|h| h / 24.0).collect();
        times = [
            sun_angle_time(20.0, t[0], -1.0),   // Subuh, Kemenag 20°
            sun_angle_time(0.833, t[1], -1.0),  // Terbit
            mid_day(t[2]),                      // Dzuhur
            asr_time(t[3]),                     // Ashar, faktor 1
            sun_angle_time(0.833, t[4], 1.0),   // Maghrib = terbenam
            sun_angle_time(18.0, t[5], 1.0),    // Isya, Kemenag 18°
        ];
    }

    // Ke jam lokal + ihtiyath Kemenag (+2 menit, terbit -2 menit).
    let ihtiyath_min = [2.0, -2.0, 2.0, 2.0, 2.0, 2.0];
    for (time, iht) in times.iter_mut().zip(ihtiyath_min) {
        *time += city.tz as f64 - city.lon / 15.0 + iht / 60.0;
    }
    times
}

fn fmt_time(hours: f64) -> String {
    let total_min = (hours * 60.0).round() as i64;
    let m = total_min.rem_euclid(24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

pub async fn sholat(ctx: &Ctx) -> anyhow::Result<()> {
    use chrono::Datelike;

    let query = ctx.text.trim();
    let city = if query.is_empty() {
        find_city("Jakarta").expect("Jakarta ada di tabel")
    } else {
        match find_city(query) {
            Some(c) => c,
            None => {
                let supported: Vec<&str> = CITIES.iter().map(|c| c.name).collect();
                return ctx
                    .reply(format!(
                        "❌ Kota \"{query}\" belum didukung.\n\nKota yang didukung:\n{}",
                        supported.join(", ")
                    ))
                    .await;
            }
        }
    };

    // Tanggal hari ini menurut zona waktu kota tersebut.
    let offset = chrono::FixedOffset::east_opt(city.tz * 3600).expect("offset valid");
    let today = chrono::Utc::now().with_timezone(&offset).date_naive();
    let times = prayer_times(city, today.year(), today.month(), today.day());
    let months = [
        "Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus",
        "September", "Oktober", "November", "Desember",
    ];
    let tz_label = match city.tz {
        7 => "WIB",
        8 => "WITA",
        _ => "WIT",
    };
    ctx.reply(format!(
        "🕌 *Jadwal Sholat {}*\n📅 {} {} {} ({tz_label})\n\n🌅 Subuh: {}\n🌄 Terbit: {}\n☀️ Dzuhur: {}\n🌤️ Ashar: {}\n🌇 Maghrib: {}\n🌙 Isya: {}",
        city.name,
        today.day(),
        months[(today.month() - 1) as usize],
        today.year(),
        fmt_time(times[0]),
        fmt_time(times[1]),
        fmt_time(times[2]),
        fmt_time(times[3]),
        fmt_time(times[4]),
        fmt_time(times[5]),
    ))
    .await
}

// ------------------------------------------------------------------- wiki
// Scrape HTML https://id.wikipedia.org/wiki/<Topik>: ambil paragraf
// pertama bermakna dari mw-parser-output (infobox berupa tabel dan
// penanda referensi <sup> dibuang). Kalau artikel tidak ada, scrape
// Special:Search dan buka hasil pertama.

fn ascii_lower(s: &str) -> String {
    let bytes: Vec<u8> = s
        .bytes()
        .map(|b| if b.is_ascii_uppercase() { b + 32 } else { b })
        .collect();
    // Hanya byte ASCII yang berubah, jadi tetap UTF-8 valid dan
    // panjangnya sama (indeks aman dipakai ke string asli).
    String::from_utf8(bytes).unwrap_or_else(|_| s.to_string())
}

/// Buang blok <tag>...</tag> (sup/style/script) beserta isinya.
fn remove_blocks(html: &str, tag: &str) -> String {
    let mut s = html.to_string();
    loop {
        let low = ascii_lower(&s);
        let Some(start) = low.find(&format!("<{tag}")) else {
            break;
        };
        let next = s[start + 1 + tag.len()..].chars().next();
        if !matches!(next, Some(' ' | '>' | '/' | '\t' | '\n' | '\r')) {
            // Bukan tag ini (mis. <support>), tandai agar tidak loop.
            s.replace_range(start..start + 1, " ");
            continue;
        }
        let close = format!("</{tag}>");
        match low[start..].find(&close) {
            Some(rel) => s.replace_range(start..start + rel + close.len(), " "),
            None => break,
        }
    }
    s
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(idx) = rest.find('&') {
        out.push_str(&rest[..idx]);
        let tail = &rest[idx..];
        let Some(end) = tail.find(';').filter(|&e| e <= 12) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded: Option<String> = if let Some(hex) = entity
            .strip_prefix("#x")
            .or_else(|| entity.strip_prefix("#X"))
        {
            u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
        } else if let Some(num) = entity.strip_prefix('#') {
            num.parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
        } else {
            match entity {
                "amp" => Some("&".into()),
                "lt" => Some("<".into()),
                "gt" => Some(">".into()),
                "quot" => Some("\"".into()),
                "apos" => Some("'".into()),
                "nbsp" => Some(" ".into()),
                "ndash" | "mdash" | "minus" => Some("-".into()),
                "hellip" => Some("…".into()),
                "deg" => Some("°".into()),
                "times" => Some("×".into()),
                _ => None,
            }
        };
        match decoded {
            Some(d) => {
                out.push_str(&d);
                rest = &tail[end + 1..];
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

/// HTML fragmen -> teks polos: buang sup/style/script, semua tag,
/// decode entitas, rapikan spasi.
fn strip_html(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["sup", "style", "script"] {
        s = remove_blocks(&s, tag);
    }
    let mut text = String::with_capacity(s.len());
    let mut rest = s.as_str();
    loop {
        match rest.find('<') {
            None => {
                text.push_str(rest);
                break;
            }
            Some(idx) => {
                text.push_str(&rest[..idx]);
                let tail = &rest[idx..];
                if let Some(comment) = tail.strip_prefix("<!--") {
                    match comment.find("-->") {
                        Some(end) => rest = &comment[end + 3..],
                        None => break,
                    }
                } else {
                    match tail.find('>') {
                        Some(end) => {
                            text.push(' ');
                            rest = &tail[end + 1..];
                        }
                        None => break,
                    }
                }
            }
        }
    }
    let decoded = decode_entities(&text);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .replace(" .", ".")
        .replace(" ,", ",")
        .replace(" )", ")")
        .replace("( ", "(")
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    match cut.rfind(' ') {
        Some(idx) if idx > max / 2 => format!("{}…", &cut[..idx]),
        _ => format!("{cut}…"),
    }
}

/// Ekstrak (judul, ringkasan) dari HTML artikel Wikipedia.
fn extract_wiki(html: &str) -> Option<(Option<String>, String)> {
    let low = ascii_lower(html);
    let title = low.find("firstheading").and_then(|idx| {
        let open_end = low[idx..].find('>')? + idx + 1;
        let close = low[open_end..].find("</h1>")? + open_end;
        let t = strip_html(&html[open_end..close]);
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    });

    let start = low.find("mw-parser-output").unwrap_or(0);
    let body = &html[start..];
    let body_low = ascii_lower(body);
    let mut paragraphs: Vec<String> = Vec::new();
    let mut total = 0usize;
    let mut pos = 0usize;
    while pos < body.len() {
        let Some(rel) = body_low[pos..].find("<p") else {
            break;
        };
        let p_start = pos + rel;
        let next = body[p_start + 2..].chars().next();
        if !matches!(next, Some(' ' | '>' | '\t' | '\n' | '\r')) {
            pos = p_start + 2;
            continue;
        }
        let Some(open_rel) = body_low[p_start..].find('>') else {
            break;
        };
        let open_end = p_start + open_rel + 1;
        let opening_tag = &body_low[p_start..open_end];
        let Some(close_rel) = body_low[open_end..].find("</p>") else {
            break;
        };
        let close = open_end + close_rel;
        pos = close + 4;
        if opening_tag.contains("mw-empty-elt") {
            continue;
        }
        let mut text = strip_html(&body[open_end..close]);
        // Buang sisa koordinat yang kadang menempel di paragraf awal.
        if let Some(idx) = text.find("Koordinat:") {
            text.truncate(idx);
            text = text.trim().to_string();
        }
        if text.chars().count() < 40 {
            continue;
        }
        total += text.chars().count();
        paragraphs.push(text);
        if paragraphs.len() >= 3 || total >= 900 {
            break;
        }
    }
    if paragraphs.is_empty() {
        return None;
    }
    Some((title, truncate_chars(&paragraphs.join("\n\n"), 1500)))
}

/// Hasil pertama halaman Special:Search -> path "/wiki/...".
fn parse_search_result(html: &str) -> Option<String> {
    let low = ascii_lower(html);
    let heading = low.find("mw-search-result-heading")?;
    let href_rel = low[heading..].find("href=\"")? + heading + 6;
    let end = html[href_rel..].find('"')? + href_rel;
    let path = &html[href_rel..end];
    if path.starts_with("/wiki/") && !path.contains(':') {
        Some(path.to_string())
    } else {
        None
    }
}

async fn reply_wiki(ctx: &Ctx, query: &str, link: &str, html: &str) -> Option<anyhow::Result<()>> {
    let (title, extract) = extract_wiki(html)?;
    let heading = title.as_deref().unwrap_or(query);
    Some(
        ctx.reply(format!("📚 *{heading}*\n\n{extract}\n\n🔗 {link}"))
            .await,
    )
}

pub async fn wiki(ctx: &Ctx) -> anyhow::Result<()> {
    let query = ctx.text.trim();
    if query.is_empty() {
        return ctx
            .reply(format!("📌 Contoh: {}wiki Indonesia", ctx.used_prefix))
            .await;
    }
    let title = query.split_whitespace().collect::<Vec<_>>().join("_");
    let url = format!("https://id.wikipedia.org/wiki/{}", urlencoding(&title));
    match fetch_text(ctx, &url, &[]).await {
        Some((status, final_url, body))
            if (200..300).contains(&status) && !body.contains("noarticletext") =>
        {
            if let Some(result) = reply_wiki(ctx, query, &final_url, &body).await {
                return result;
            }
        }
        Some(_) => {}
        None => {
            return ctx
                .reply("❌ Gagal mengambil artikel Wikipedia. Coba lagi nanti.")
                .await;
        }
    }
    // Artikel persis tidak ada: scrape pencarian, buka hasil pertama.
    if let Some((_, _, search_html)) = fetch_text(
        ctx,
        "https://id.wikipedia.org/wiki/Special:Search",
        &[("search", query), ("fulltext", "1")],
    )
    .await
    {
        if let Some(path) = parse_search_result(&search_html) {
            let article_url = format!("https://id.wikipedia.org{path}");
            if let Some((status, final_url, body)) = fetch_text(ctx, &article_url, &[]).await {
                if (200..300).contains(&status) {
                    if let Some(result) = reply_wiki(ctx, query, &final_url, &body).await {
                        return result;
                    }
                }
            }
        }
    }
    ctx.reply(format!(
        "❌ Artikel \"{query}\" tidak ditemukan di Wikipedia Indonesia."
    ))
    .await
}

// -------------------------------------------------------------- translate
// Scrape endpoint web Google Translate yang dipakai translate.google.com
// (translate_a/single?client=gtx), bukan API resmi dan tanpa API key.
// Respons: array bersarang [[["hasil","asal",...],...],...,"id",...].

/// Parse argumen translate: "<kode> <teks>" -> (kode, teks).
pub fn parse_translate(text: &str) -> Option<(String, String)> {
    let mut parts = text.trim().splitn(2, char::is_whitespace);
    let code = parts.next()?.trim().to_lowercase();
    let body = parts.next()?.trim().to_string();
    let code_ok = (2..=5).contains(&code.len())
        && code.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !code_ok || body.is_empty() {
        return None;
    }
    Some((code, body))
}

/// Parse respons endpoint web Google Translate:
/// (teks hasil gabungan segmen, kode bahasa asal terdeteksi).
fn parse_translate_response(v: &serde_json::Value) -> Option<(String, Option<String>)> {
    let segments = v.get(0)?.as_array()?;
    let mut out = String::new();
    for seg in segments {
        if let Some(s) = seg.get(0).and_then(|x| x.as_str()) {
            out.push_str(s);
        }
    }
    if out.trim().is_empty() {
        return None;
    }
    let detected = v.get(2).and_then(|x| x.as_str()).map(|s| s.to_string());
    Some((out, detected))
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
    let fetched = fetch_text(
        ctx,
        "https://translate.googleapis.com/translate_a/single",
        &[
            ("client", "gtx"),
            ("sl", "auto"),
            ("tl", code.as_str()),
            ("dt", "t"),
            ("q", body.as_str()),
        ],
    )
    .await;
    let parsed = fetched.and_then(|(status, _url, text)| {
        if !(200..300).contains(&status) {
            return None;
        }
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        parse_translate_response(&value)
    });
    match parsed {
        Some((translated, detected)) => {
            let mut reply = format!("🌐 *Terjemahan ({code})*\n\n{translated}");
            if let Some(src) = detected.filter(|src| src != &code) {
                reply.push_str(&format!("\n\n_Bahasa asal terdeteksi: {src}_"));
            }
            ctx.reply(reply).await
        }
        None => {
            ctx.reply("❌ Gagal menerjemahkan. Cek kode bahasa (en/id/ja/ko/ar/dll) lalu coba lagi.")
                .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_argumen_translate() {
        assert_eq!(
            parse_translate("en halo apa kabar"),
            Some(("en".into(), "halo apa kabar".into()))
        );
        assert_eq!(
            parse_translate("zh-CN halo"),
            Some(("zh-cn".into(), "halo".into()))
        );
        assert_eq!(parse_translate("en"), None);
        assert_eq!(parse_translate(""), None);
        assert_eq!(parse_translate("123 halo"), None);
    }

    #[test]
    fn parse_wttr_fixture() {
        let w = parse_wttr(
            "Jakarta, Indonesia|Partly cloudy|+31°C|+35°C|70%|↗13km/h|0.0mm|1010hPa",
        )
        .expect("fixture valid");
        assert_eq!(w.location, "Jakarta, Indonesia");
        assert_eq!(w.condition, "Berawan sebagian ⛅");
        assert_eq!(w.temp, "31°C");
        assert_eq!(w.feels, "35°C");
        assert_eq!(w.humidity, "70%");
        assert_eq!(w.wind, "↗13km/jam");
        assert_eq!(w.precip, "0.0 mm");
        assert_eq!(w.pressure, "1010 hPa");
        // Kondisi yang sudah Indonesia (lang=id) diteruskan apa adanya.
        let w2 = parse_wttr("Bandung|Hujan ringan|+24°C|+24°C|88%|←7km/h|1.2mm|1012hPa")
            .expect("fixture valid");
        assert_eq!(w2.condition, "Hujan ringan");
    }

    #[test]
    fn parse_wttr_tidak_ditemukan_dan_html() {
        assert_eq!(
            parse_wttr("Unknown location; please try ~Jakarta"),
            None
        );
        assert_eq!(parse_wttr("<!DOCTYPE html><html><body>blocked</body>"), None);
        assert_eq!(parse_wttr(""), None);
        assert_eq!(parse_wttr("bukan data cuaca"), None);
    }

    fn minutes(hhmm: &str) -> i64 {
        let (h, m) = hhmm.split_once(':').unwrap();
        h.parse::<i64>().unwrap() * 60 + m.parse::<i64>().unwrap()
    }

    #[test]
    fn sholat_jakarta_2026_12_20_masuk_akal() {
        let jakarta = find_city("jakarta").unwrap();
        let t = prayer_times(jakarta, 2026, 12, 20);
        let fmt: Vec<String> = t.iter().map(|h| fmt_time(*h)).collect();
        // Acuan Kemenag Jakarta akhir Desember: Subuh ~04:10,
        // Maghrib ~18:05 (toleransi ±10 menit).
        assert!(
            (minutes(&fmt[0]) - minutes("04:10")).abs() <= 10,
            "Subuh {} di luar toleransi",
            fmt[0]
        );
        assert!(
            (minutes(&fmt[4]) - minutes("18:05")).abs() <= 10,
            "Maghrib {} di luar toleransi",
            fmt[4]
        );
        assert!(
            (minutes(&fmt[2]) - minutes("11:53")).abs() <= 10,
            "Dzuhur {} di luar toleransi",
            fmt[2]
        );
        // Urutan wajib naik.
        for pair in t.windows(2) {
            assert!(pair[0] < pair[1], "urutan jadwal salah: {fmt:?}");
        }
    }

    #[test]
    fn sholat_semua_kota_urutan_benar() {
        for city in CITIES {
            for (y, m, d) in [(2026, 6, 21), (2026, 12, 20), (2026, 3, 20)] {
                let t = prayer_times(city, y, m, d);
                for pair in t.windows(2) {
                    assert!(
                        pair[0] < pair[1],
                        "{} {y}-{m}-{d}: {:?}",
                        city.name,
                        t.iter().map(|h| fmt_time(*h)).collect::<Vec<_>>()
                    );
                }
                // Subuh Indonesia selalu dini hari, Isya malam awal.
                assert!((3.0..6.0).contains(&t[0]), "{} Subuh {}", city.name, t[0]);
                assert!((18.5..21.0).contains(&t[5]), "{} Isya {}", city.name, t[5]);
            }
        }
        assert_eq!(find_city("Jogja").unwrap().name, "Yogyakarta");
        assert_eq!(find_city("aceh").unwrap().name, "Banda Aceh");
        assert!(find_city("Kota Fiktif").is_none());
    }

    #[test]
    fn wiki_ekstrak_fixture() {
        let html = r##"<!DOCTYPE html><html><body>
        <h1 id="firstHeading" class="firstHeading mw-first-heading"><span class="mw-page-title-main">Indonesia</span></h1>
        <div id="mw-content-text"><div class="mw-parser-output">
        <table class="infobox"><tbody><tr><td>Koordinat: 6°10′S 106°49′E</td></tr></tbody></table>
        <p class="mw-empty-elt"></p>
        <p><b>Indonesia</b>, secara resmi <b>Republik Indonesia</b>, adalah negara kepulauan di Asia Tenggara &amp; Oseania.<sup id="cite_ref-1" class="reference"><a href="#cite_note-1">[1]</a></sup> Negara ini terdiri atas ribuan pulau.</p>
        <p>Koordinat: 6°10′S 106°49′E</p>
        <p>Ibu kota negara ini adalah Jakarta, kota terbesar di Indonesia&#8212;sekaligus pusat pemerintahan dan ekonomi nasional.</p>
        </div></div></body></html>"##;
        let (title, extract) = extract_wiki(html).expect("artikel terbaca");
        assert_eq!(title.as_deref(), Some("Indonesia"));
        assert!(extract.starts_with("Indonesia, secara resmi Republik Indonesia"));
        assert!(extract.contains("Asia Tenggara & Oseania."));
        assert!(!extract.contains("[1]"), "referensi sup harus dibuang: {extract}");
        assert!(!extract.contains("Koordinat"), "koordinat harus dibuang: {extract}");
        assert!(extract.contains("Ibu kota negara ini adalah Jakarta"));
    }

    #[test]
    fn wiki_hasil_pencarian_fixture() {
        let html = r#"<ul class="mw-search-results"><li class="mw-search-result">
        <div class="mw-search-result-heading"><a href="/wiki/Soekarno" title="Soekarno">Soekarno</a></div>
        </li></ul>"#;
        assert_eq!(parse_search_result(html).as_deref(), Some("/wiki/Soekarno"));
        assert_eq!(parse_search_result("<p>tidak ada hasil</p>"), None);
    }

    #[test]
    fn translate_parse_fixture() {
        // Bentuk respons endpoint web Google Translate (client=gtx).
        let v: serde_json::Value = serde_json::from_str(
            r#"[[["Hello, how are you?","halo apa kabar?",null,null,3],[" I am fine."," saya baik.",null,null,3]],null,"id"]"#,
        )
        .unwrap();
        let (text, detected) = parse_translate_response(&v).expect("respons valid");
        assert_eq!(text, "Hello, how are you? I am fine.");
        assert_eq!(detected.as_deref(), Some("id"));
        assert_eq!(parse_translate_response(&serde_json::json!([])), None);
        assert_eq!(
            parse_translate_response(&serde_json::json!([[], null, "id"])),
            None
        );
    }
}
