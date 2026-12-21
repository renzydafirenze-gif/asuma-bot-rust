//! `.vs <soc1> vs <soc2>` / `.vssoc` (order Renzy 2026-12-21
//! "fitur vs soc jadi perbandingan skor dan kesimpulan siapa
//! unggul").
//!
//! Sumber data: database lokal SoC populer (skor rata-rata
//! AnTuTu v10 + Geekbench 6 dari nanoreview.net/GSMArena,
//! dibulatkan, ditandai ~) sebagai jalur utama karena
//! nanoreview kena Cloudflare dari banyak IP datacenter.
//! Nama di luar database dicoba scrape halaman
//! nanoreview.net/en/soc/<slug> (best-effort, error jujur
//! kalau kena blokir/tidak ketemu).

use crate::lib::handle::Ctx;
use crate::lib::scrape;

pub const COMMANDS: &[&str] = &["vs", "vssoc", "socvs", "bandingsoc"];

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

#[derive(Debug, Clone, PartialEq)]
pub struct Soc {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub antutu: u64,
    pub gb_single: u64,
    pub gb_multi: u64,
    pub gpu: &'static str,
    pub process_nm: f32,
    pub cpu: &'static str,
    pub year: u16,
}

/// Skor rata-rata publik (AnTuTu v10, Geekbench 6), dibulatkan.
pub const SOC_DB: &[Soc] = &[
    Soc { name: "Snapdragon 8 Elite", aliases: &["8 elite", "sd8 elite", "snapdragon 8 elite gen 5"], antutu: 2_617_000, gb_single: 3095, gb_multi: 9850, gpu: "Adreno 830", process_nm: 3.0, cpu: "2x Oryon 4.32 GHz + 6x Oryon 3.53 GHz", year: 2024 },
    Soc { name: "Snapdragon 8 Gen 3", aliases: &["8 gen 3", "8g3", "sd8g3"], antutu: 2_063_000, gb_single: 2220, gb_multi: 7020, gpu: "Adreno 750", process_nm: 4.0, cpu: "1x Cortex-X4 3.3 GHz + 5x A720 + 2x A520", year: 2023 },
    Soc { name: "Snapdragon 8 Gen 2", aliases: &["8 gen 2", "8g2", "sd8g2"], antutu: 1_600_000, gb_single: 2010, gb_multi: 5700, gpu: "Adreno 740", process_nm: 4.0, cpu: "1x Cortex-X3 3.2 GHz + 4x A715/A710 + 3x A510", year: 2022 },
    Soc { name: "Snapdragon 8 Gen 1", aliases: &["8 gen 1", "8g1"], antutu: 1_100_000, gb_single: 1300, gb_multi: 3800, gpu: "Adreno 730", process_nm: 4.0, cpu: "1x Cortex-X2 3.0 GHz + 3x A710 + 4x A510", year: 2021 },
    Soc { name: "Snapdragon 7+ Gen 3", aliases: &["7+ gen 3", "7 plus gen 3", "7+g3"], antutu: 1_450_000, gb_single: 1850, gb_multi: 4950, gpu: "Adreno 732", process_nm: 4.0, cpu: "1x Cortex-X4 2.8 GHz + 4x A720 + 3x A520", year: 2024 },
    Soc { name: "Snapdragon 7 Gen 3", aliases: &["7 gen 3", "7g3"], antutu: 850_000, gb_single: 1170, gb_multi: 3300, gpu: "Adreno 720", process_nm: 4.0, cpu: "1x A715 2.63 GHz + 3x A715 + 4x A510", year: 2023 },
    Soc { name: "Snapdragon 6 Gen 1", aliases: &["6 gen 1", "6g1"], antutu: 560_000, gb_single: 930, gb_multi: 2750, gpu: "Adreno 710", process_nm: 4.0, cpu: "4x Cortex-A78 2.2 GHz + 4x A55", year: 2022 },
    Soc { name: "Snapdragon 695", aliases: &["695", "sd695"], antutu: 420_000, gb_single: 670, gb_multi: 1950, gpu: "Adreno 619", process_nm: 6.0, cpu: "2x Cortex-A78 2.2 GHz + 6x A55", year: 2021 },
    Soc { name: "Snapdragon 778G", aliases: &["778g", "778"], antutu: 570_000, gb_single: 860, gb_multi: 2800, gpu: "Adreno 642L", process_nm: 6.0, cpu: "4x Cortex-A78 2.4 GHz + 4x A55", year: 2021 },
    Soc { name: "Snapdragon 870", aliases: &["870", "sd870"], antutu: 700_000, gb_single: 1000, gb_multi: 3100, gpu: "Adreno 650", process_nm: 7.0, cpu: "1x Cortex-A77 3.2 GHz + 3x A77 + 4x A55", year: 2021 },
    Soc { name: "Dimensity 9400", aliases: &["9400", "d9400"], antutu: 2_650_000, gb_single: 2900, gb_multi: 9200, gpu: "Immortalis-G925", process_nm: 3.0, cpu: "1x Cortex-X925 3.62 GHz + 3x X4 + 4x A720", year: 2024 },
    Soc { name: "Dimensity 9300", aliases: &["9300", "d9300"], antutu: 2_090_000, gb_single: 2220, gb_multi: 7500, gpu: "Immortalis-G720", process_nm: 4.0, cpu: "4x Cortex-X4 3.25 GHz + 4x A720", year: 2023 },
    Soc { name: "Dimensity 8300", aliases: &["8300", "d8300"], antutu: 1_350_000, gb_single: 1450, gb_multi: 4400, gpu: "Mali-G615", process_nm: 4.0, cpu: "4x Cortex-A715 3.35 GHz + 4x A510", year: 2023 },
    Soc { name: "Dimensity 8100", aliases: &["8100", "d8100"], antutu: 820_000, gb_single: 1100, gb_multi: 3800, gpu: "Mali-G610", process_nm: 5.0, cpu: "4x Cortex-A78 2.85 GHz + 4x A55", year: 2022 },
    Soc { name: "Dimensity 7300", aliases: &["7300", "d7300"], antutu: 680_000, gb_single: 1040, gb_multi: 3000, gpu: "Mali-G615", process_nm: 4.0, cpu: "4x Cortex-A78 2.5 GHz + 4x A55", year: 2024 },
    Soc { name: "Dimensity 6080", aliases: &["6080", "d6080"], antutu: 430_000, gb_single: 740, gb_multi: 2100, gpu: "Mali-G57", process_nm: 6.0, cpu: "2x Cortex-A76 2.4 GHz + 6x A55", year: 2023 },
    Soc { name: "Helio G99", aliases: &["g99", "helio g99"], antutu: 420_000, gb_single: 730, gb_multi: 2000, gpu: "Mali-G57 MC2", process_nm: 6.0, cpu: "2x Cortex-A76 2.2 GHz + 6x A55", year: 2022 },
    Soc { name: "Helio G96", aliases: &["g96", "helio g96"], antutu: 360_000, gb_single: 550, gb_multi: 1750, gpu: "Mali-G57 MC2", process_nm: 12.0, cpu: "2x Cortex-A76 2.05 GHz + 6x A55", year: 2021 },
    Soc { name: "Helio G85", aliases: &["g85", "helio g85"], antutu: 270_000, gb_single: 410, gb_multi: 1350, gpu: "Mali-G52 MC2", process_nm: 12.0, cpu: "2x Cortex-A75 2.0 GHz + 6x A55", year: 2020 },
    Soc { name: "Exynos 2400", aliases: &["2400", "exynos 2400"], antutu: 1_770_000, gb_single: 2150, gb_multi: 6700, gpu: "Xclipse 940", process_nm: 4.0, cpu: "1x Cortex-X4 3.21 GHz + 5x A720 + 4x A520", year: 2024 },
    Soc { name: "Exynos 1480", aliases: &["1480", "exynos 1480"], antutu: 720_000, gb_single: 1150, gb_multi: 3450, gpu: "Xclipse 530", process_nm: 4.0, cpu: "4x Cortex-A78 2.75 GHz + 4x A55", year: 2024 },
    Soc { name: "Exynos 1380", aliases: &["1380", "exynos 1380"], antutu: 590_000, gb_single: 1000, gb_multi: 2850, gpu: "Mali-G68", process_nm: 5.0, cpu: "4x Cortex-A78 2.4 GHz + 4x A55", year: 2023 },
    Soc { name: "Tensor G4", aliases: &["g4", "tensor g4", "tensor 4"], antutu: 1_170_000, gb_single: 1900, gb_multi: 4700, gpu: "Mali-G715", process_nm: 4.0, cpu: "1x Cortex-X4 3.1 GHz + 3x A720 + 4x A520", year: 2024 },
    Soc { name: "Tensor G3", aliases: &["g3", "tensor g3", "tensor 3"], antutu: 900_000, gb_single: 1550, gb_multi: 4000, gpu: "Mali-G715", process_nm: 4.0, cpu: "1x Cortex-X3 2.91 GHz + 4x A715 + 4x A510", year: 2023 },
    Soc { name: "Apple A18 Pro", aliases: &["a18 pro"], antutu: 1_900_000, gb_single: 3500, gb_multi: 8700, gpu: "Apple GPU 6-core", process_nm: 3.0, cpu: "2x 4.04 GHz + 4x efficiency", year: 2024 },
    Soc { name: "Apple A18", aliases: &["a18"], antutu: 1_750_000, gb_single: 3400, gb_multi: 8300, gpu: "Apple GPU 5-core", process_nm: 3.0, cpu: "2x 4.04 GHz + 4x efficiency", year: 2024 },
    Soc { name: "Apple A17 Pro", aliases: &["a17 pro", "a17"], antutu: 1_590_000, gb_single: 2900, gb_multi: 7200, gpu: "Apple GPU 6-core", process_nm: 3.0, cpu: "2x 3.78 GHz + 4x efficiency", year: 2023 },
    Soc { name: "Apple A16", aliases: &["a16"], antutu: 1_380_000, gb_single: 2650, gb_multi: 6700, gpu: "Apple GPU 5-core", process_nm: 4.0, cpu: "2x 3.46 GHz + 4x efficiency", year: 2022 },
    Soc { name: "Apple A15", aliases: &["a15"], antutu: 1_100_000, gb_single: 2350, gb_multi: 5600, gpu: "Apple GPU 5-core", process_nm: 5.0, cpu: "2x 3.24 GHz + 4x efficiency", year: 2021 },
    Soc { name: "Unisoc T820", aliases: &["t820", "unisoc t820"], antutu: 450_000, gb_single: 800, gb_multi: 2500, gpu: "Mali-G57", process_nm: 6.0, cpu: "1x Cortex-A76 2.7 GHz + 3x A76 + 4x A55", year: 2023 },
    Soc { name: "Unisoc T606", aliases: &["t606", "unisoc t606"], antutu: 240_000, gb_single: 390, gb_multi: 1300, gpu: "Mali-G57", process_nm: 12.0, cpu: "2x Cortex-A75 1.6 GHz + 6x A55", year: 2021 },
];

#[derive(Debug, Clone, PartialEq)]
pub struct SocData {
    pub name: String,
    pub antutu: Option<u64>,
    pub gb_single: Option<u64>,
    pub gb_multi: Option<u64>,
    pub gpu: String,
    pub process_nm: Option<f32>,
    pub cpu: String,
    pub year: Option<u16>,
    pub source: String,
}

impl From<&Soc> for SocData {
    fn from(s: &Soc) -> Self {
        Self {
            name: s.name.to_string(),
            antutu: Some(s.antutu),
            gb_single: Some(s.gb_single),
            gb_multi: Some(s.gb_multi),
            gpu: s.gpu.to_string(),
            process_nm: Some(s.process_nm),
            cpu: s.cpu.to_string(),
            year: Some(s.year),
            source: "database lokal (rata-rata nanoreview/GSMArena)".into(),
        }
    }
}

/// Normalisasi query: lowercase, rapikan spasi, buang kata brand
/// opsional yang sering diketik (qualcomm/mediatek/samsung/google).
pub fn normalize(q: &str) -> String {
    let mut s = q.to_lowercase();
    for brand in ["qualcomm ", "mediatek ", "samsung ", "google ", "chipset ", "soc "] {
        s = s.replace(brand, "");
    }
    s = s.replace("snapdragon", "snapdragon ").replace("dimensity", "dimensity ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn find_local(q: &str) -> Option<&'static Soc> {
    let n = normalize(q);
    if n.is_empty() {
        return None;
    }
    // Cocok persis nama/alias dulu, baru substring terpanjang.
    for soc in SOC_DB {
        if normalize(soc.name) == n || soc.aliases.iter().any(|a| normalize(a) == n) {
            return Some(soc);
        }
    }
    let mut best: Option<(&Soc, usize)> = None;
    for soc in SOC_DB {
        let name = normalize(soc.name);
        let hit = name.contains(&n) || n.contains(&name)
            || soc.aliases.iter().any(|a| {
                let a = normalize(a);
                a.len() >= 3 && (a.contains(&n) || n.contains(&a))
            });
        if hit && best.map(|(_, l)| name.len() > l).unwrap_or(true) {
            best = Some((soc, name.len()));
        }
    }
    best.map(|(s, _)| s)
}

/// Pisah "<soc1> vs <soc2>" (juga "lawan"/"versus").
pub fn parse_vs(text: &str) -> Option<(String, String)> {
    let lower = text.to_lowercase();
    for sep in [" vs ", " versus ", " lawan ", " vs. "] {
        if let Some(i) = lower.find(sep) {
            let a = text[..i].trim().to_string();
            let b = text[i + sep.len()..].trim().to_string();
            if !a.is_empty() && !b.is_empty() {
                return Some((a, b));
            }
        }
    }
    None
}

/// Slug nanoreview dari nama bebas.
pub fn nanoreview_slugs(q: &str) -> Vec<String> {
    let n = normalize(q);
    let base = n.replace(' ', "-").replace('+', "-plus");
    let mut out = vec![base.clone()];
    for prefix in ["qualcomm-", "mediatek-", "samsung-", "google-", "apple-", "unisoc-"] {
        out.push(format!("{prefix}{base}"));
    }
    out
}

fn parse_num(s: &str) -> Option<u64> {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().ok().filter(|v| *v > 0)
}

/// Parse halaman SoC nanoreview (HTML) -> data. Best-effort:
/// cari pola "AnTuTu ... 2,063,000", "Geekbench 6 ... single/multi".
pub fn parse_nanoreview(html: &str, fallback_name: &str) -> Option<SocData> {
    let lines = super::resi_hp_pack::html_lines(html);
    let joined = lines.join("\n");
    if joined.to_lowercase().contains("just a moment") || lines.len() < 4 {
        return None;
    }
    let find_after = |keys: &[&str]| -> Option<u64> {
        for (i, line) in lines.iter().enumerate() {
            let l = line.to_lowercase();
            if keys.iter().any(|k| l.contains(k)) {
                for cand in lines.iter().skip(i).take(4) {
                    if let Some(v) = parse_num(cand) {
                        if v >= 100 {
                            return Some(v);
                        }
                    }
                }
            }
        }
        None
    };
    let antutu = find_after(&["antutu"]).filter(|v| *v > 50_000);
    let gb_single = find_after(&["geekbench 6, single", "single-core", "single core"]);
    let gb_multi = find_after(&["geekbench 6, multi", "multi-core", "multi core"]);
    if antutu.is_none() && gb_single.is_none() && gb_multi.is_none() {
        return None;
    }
    Some(SocData {
        name: fallback_name.to_string(),
        antutu,
        gb_single,
        gb_multi,
        gpu: "-".into(),
        process_nm: None,
        cpu: "-".into(),
        year: None,
        source: "nanoreview.net (scrape)".into(),
    })
}

async fn resolve(q: &str) -> Option<SocData> {
    if let Some(soc) = find_local(q) {
        return Some(SocData::from(soc));
    }
    // Di luar database: coba scrape nanoreview.
    let client = scrape::http_client(20).ok()?;
    for slug in nanoreview_slugs(q) {
        let url = format!("https://nanoreview.net/en/soc/{slug}");
        if let Ok(resp) = client.get(&url).header("User-Agent", UA).send().await {
            if resp.status().is_success() {
                let html = resp.text().await.unwrap_or_default();
                if let Some(data) = parse_nanoreview(&html, q) {
                    return Some(data);
                }
            }
        }
    }
    None
}

fn fmt_num(v: u64) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Baris kategori skor: pemenang + % selisih. Return (teks, poin_a, poin_b).
pub fn score_row(label: &str, a: Option<u64>, b: Option<u64>, name_a: &str, name_b: &str) -> (String, u8, u8) {
    match (a, b) {
        (Some(x), Some(y)) if x == y => (
            format!("• {label}: ~{} vs ~{} — 🤝 seri", fmt_num(x), fmt_num(y)),
            0,
            0,
        ),
        (Some(x), Some(y)) => {
            let (winner, pct) = if x > y {
                (name_a, (x - y) as f64 / y as f64 * 100.0)
            } else {
                (name_b, (y - x) as f64 / x as f64 * 100.0)
            };
            (
                format!(
                    "• {label}: ~{} vs ~{} — 🏆 {winner} (+{pct:.0}%)",
                    fmt_num(x),
                    fmt_num(y)
                ),
                u8::from(x > y),
                u8::from(y > x),
            )
        }
        _ => (format!("• {label}: data tidak lengkap"), 0, 0),
    }
}

pub fn compare(a: &SocData, b: &SocData) -> String {
    let mut pa = 0u8;
    let mut pb = 0u8;
    let mut rows = Vec::new();
    for (label, x, y) in [
        ("AnTuTu v10", a.antutu, b.antutu),
        ("Geekbench 6 single-core", a.gb_single, b.gb_single),
        ("Geekbench 6 multi-core", a.gb_multi, b.gb_multi),
    ] {
        let (row, da, db) = score_row(label, x, y, &a.name, &b.name);
        pa += da;
        pb += db;
        rows.push(row);
    }
    // Fabrikasi lebih kecil = lebih efisien.
    if let (Some(x), Some(y)) = (a.process_nm, b.process_nm) {
        if (x - y).abs() < f32::EPSILON {
            rows.push(format!("• Fabrikasi: {x} nm vs {y} nm — 🤝 seri"));
        } else {
            let winner = if x < y { &a.name } else { &b.name };
            pa += u8::from(x < y);
            pb += u8::from(y < x);
            rows.push(format!("• Fabrikasi: {x} nm vs {y} nm — 🏆 {winner} (lebih efisien)"));
        }
    }
    let conclusion = if pa == pb {
        format!("🤝 *Kesimpulan: imbang {pa}-{pb}* — performa keseluruhan setara, pilih dari harga/fitur HP-nya.")
    } else {
        let (winner, loser, w, l) = if pa > pb {
            (&a.name, &b.name, pa, pb)
        } else {
            (&b.name, &a.name, pb, pa)
        };
        format!("🏆 *Kesimpulan: {winner} unggul {w}-{l}* atas {loser} dari kategori skor di atas.")
    };
    format!(
        "⚔️ *{} vs {}*\n\n{}\n\n🖥️ GPU: {} vs {}\n🧠 CPU: {}\n      vs {}\n📅 Rilis: {} vs {}\n\n{}\n\n_Skor ~rata-rata publik, hasil nyata tergantung HP & pendingin. Sumber: {} / {}._",
        a.name,
        b.name,
        rows.join("\n"),
        a.gpu,
        b.gpu,
        a.cpu,
        b.cpu,
        a.year.map(|y| y.to_string()).unwrap_or_else(|| "-".into()),
        b.year.map(|y| y.to_string()).unwrap_or_else(|| "-".into()),
        conclusion,
        a.source,
        b.source,
    )
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    if !COMMANDS.contains(&ctx.command.as_str()) {
        return Ok(false);
    }
    let Some((qa, qb)) = parse_vs(&ctx.text) else {
        ctx.reply(
            "⚔️ Format: .vs <soc1> vs <soc2>\nContoh: .vs snapdragon 8 gen 3 vs dimensity 9300\nDatabase lokal: Snapdragon 8 Elite/Gen3/Gen2, 7+ Gen3, Dimensity 9400/9300/8300, Helio G99, Exynos 2400, Tensor G4, Apple A18, dll.",
        )
        .await?;
        return Ok(true);
    };
    let _ = ctx.m.react("⏳").await;
    let (a, b) = tokio::join!(resolve(&qa), resolve(&qb));
    match (a, b) {
        (Some(a), Some(b)) => ctx.reply(compare(&a, &b)).await?,
        (None, _) => {
            ctx.reply(format!(
                "❌ SoC \"{qa}\" tidak ketemu di database lokal dan scrape nanoreview gagal (mungkin kena blokir Cloudflare). Coba nama lengkap, mis. \"snapdragon 8 gen 3\"."
            ))
            .await?
        }
        (_, None) => {
            ctx.reply(format!(
                "❌ SoC \"{qb}\" tidak ketemu di database lokal dan scrape nanoreview gagal (mungkin kena blokir Cloudflare). Coba nama lengkap, mis. \"dimensity 9300\"."
            ))
            .await?
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_vs_ok() {
        assert_eq!(
            parse_vs("snapdragon 8 gen 3 vs dimensity 9300"),
            Some(("snapdragon 8 gen 3".into(), "dimensity 9300".into()))
        );
        assert_eq!(
            parse_vs("g99 lawan t606"),
            Some(("g99".into(), "t606".into()))
        );
        assert_eq!(parse_vs("snapdragon 8 gen 3"), None);
    }

    #[test]
    fn find_local_aliases() {
        assert_eq!(find_local("snapdragon 8 gen 3").unwrap().name, "Snapdragon 8 Gen 3");
        assert_eq!(find_local("d9300").unwrap().name, "Dimensity 9300");
        assert_eq!(find_local("g99").unwrap().name, "Helio G99");
        assert_eq!(find_local("a18").unwrap().name, "Apple A18");
        assert_eq!(find_local("a18 pro").unwrap().name, "Apple A18 Pro");
        assert_eq!(find_local("qualcomm snapdragon 8 elite").unwrap().name, "Snapdragon 8 Elite");
        assert!(find_local("mediatek helio p35").is_none() || find_local("xyz123").is_none());
    }

    #[test]
    fn winner_logic() {
        let a = SocData::from(find_local("snapdragon 8 elite").unwrap());
        let b = SocData::from(find_local("helio g85").unwrap());
        let out = compare(&a, &b);
        assert!(out.contains("Snapdragon 8 Elite unggul 4-0"), "{out}");
        let (row, pa, pb) = score_row("AnTuTu", Some(100), Some(100), "A", "B");
        assert!(row.contains("seri") && pa == 0 && pb == 0);
    }

    #[test]
    fn parse_nanoreview_fixture() {
        let html = "<html><body><h1>Test SoC</h1><table>\
            <tr><td>AnTuTu Benchmark</td><td>2,063,000</td></tr>\
            <tr><td>Geekbench 6, single-core</td><td>2220</td></tr>\
            <tr><td>Geekbench 6, multi-core</td><td>7020</td></tr></table>\
            <p>extra lines here to pass length check one two three</p></body></html>";
        let d = parse_nanoreview(html, "Test SoC").expect("parsed");
        assert_eq!(d.antutu, Some(2_063_000));
        assert_eq!(d.gb_single, Some(2220));
        assert_eq!(d.gb_multi, Some(7020));
        assert!(parse_nanoreview("<title>Just a moment...</title>", "X").is_none());
    }
}
