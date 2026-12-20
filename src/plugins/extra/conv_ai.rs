//! Batch F (ai) konversi 788 plugin JS — 38 plugin `ai/*`.
//!
//! Backend JS aslinya api.neoxr.eu / api.nexray.eu.cc / api-faa.my.id /
//! api.cuki.biz.id / muslimai.io / scraper SeaArt (live3d) — semua butuh
//! API key atau scraper rapuh, jadi TIDAK dipakai (aturan: tanpa API key).
//! Penggantinya endpoint publik keyless Pollinations:
//! - teks: `text.pollinations.ai/{prompt}?model=openai-fast&system=...`
//!   (satu-satunya model tier anonymous per /models, dicek 2026-12-20;
//!   batas gratisnya ketat, sekitar 1 balasan/45 detik per jaringan, dan
//!   routing-nya kadang balas 400 "invalid model" — error ditampilkan apa
//!   adanya, bukan ditutupi).
//! - gambar: `image.pollinations.ai/prompt/{prompt}` (model sana).
//! Persona (furina/gita/jokowi/kobo/muslimai/okkotsu/prabowo/waguri/
//! characterai/feelbetter/simi) = system prompt lokal + Pollinations.
//! Persona orang nyata (Jokowi/Prabowo) murni parodi playful: system
//! prompt melarang mengaku orang aslinya dan balasan diberi footer parodi.
//!
//! Keterbatasan jujur:
//! - `to*`/`okkotsubanana` aslinya edit foto (img2img). Tanpa API key dan
//!   tanpa host upload untuk foto dari WhatsApp, foto pengguna tidak bisa
//!   dikirim ke model, jadi perintah ini generate gambar BARU dari deskripsi
//!   teks + prompt gaya. Reply foto tanpa teks dijawab penjelasan, bukan
//!   pura-pura mengedit.
//! - `tocermin` dan `toblack` dikerjakan lokal dari foto (image crate),
//!   jadi dua ini benar-benar memakai foto yang di-reply/dikirim.
//! - `musicmaker` aslinya Suno (audio). Audio generation keyless tidak
//!   ada, jadi hasilnya lirik + struktur lagu, diberi label jelas.
//! - `characterai` aslinya cari karakter + mode Auto AI persisten; di sini
//!   sekali chat: `.characterai <karakter> | <pesan>`.
//! - `gpt4o`/`qwen3` namanya dipertahankan dari JS, tapi model gratis
//!   Pollinations bukan GPT-4o/Qwen asli; footer balasan menyebut itu.
//!
//! Cara pasang (di luar file ini): daftarkan `pub mod conv_ai;` lalu
//! panggil `conv_ai::run(ctx).await?` dari dispatch extra.

use std::io::Cursor;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::lib::handle::Ctx;
use crate::lib::setup;

pub const COMMANDS: &[&str] = &[
    // chat umum
    "aiv2", "askv2", "okkotsuv2", "smartai",
    "gpt4o", "gpt4",
    "qwen3", "qwen", "qw3",
    // persona
    "furinachat", "furina",
    "gita", "gitagpt", "bhagavadgita",
    "jokowi-ai", "jokowiai", "jokowi", "pakjokowi",
    "kobo-ai", "koboai", "kobo",
    "muslimai", "islamai", "quranai",
    "okkotsu-ai", "okkotsuai", "okkotsu",
    "prabowo-ai", "prabowoi", "prabowo", "pakprabowo",
    "waguri-ai", "waguriai", "waguri",
    "characterai", "character-ai", "cai", "charai",
    "feelbetter", "fb", "feelbetterbot", "healing",
    "simi", "simisimi",
    // teks
    "quillbot", "quilbot", "parafrase",
    "musicmaker", "bikinlagu", "suno",
    // gambar dari teks
    "text2img",
    "text2img2", "t2i2", "genimg",
    "text2img3",
    "txt2img2", "text2img4", "imggen2", "flux",
    "anime-gen", "animegen", "aianimegen", "genai-anime",
    "sologo", "ailogo", "bikinlogo",
    "okkotsubanana", "okkotsubanana2",
    // gaya gambar (deskripsi teks; tocermin/toblack lokal dari foto)
    "toanime", "anime", "animefy",
    "toghibli", "ghibli", "ghiblistyle",
    "tocartoon", "cartoon", "cartoonify", "tooncartoon",
    "tochibi", "chibi", "chibistyle",
    "tomanga", "manga", "mangafy", "mangastyle",
    "tofigure", "figure", "figurestyle",
    "tohijab", "hijab", "hijabstyle", "addhijab",
    "toisland", "island", "tropical",
    "tojapanese", "japanese", "japanesestyle",
    "tooilpainting", "oilpainting", "tooil", "oil",
    "toemotebatu", "emotebatu", "moai", "tomoai",
    "to3d", "3d", "3dfy", "to3dmodel",
    "tocermin", "mirror", "tomirror",
    "toblack", "black", "hitamkan", "hitam", "tohitam",
];

/// Baris menu kategori AI: (perintah, label, deskripsi).
pub const MENU: &[(&str, &str, &str)] = &[
    (".aiv2", ".aiv2 <pertanyaan>", "Chat AI (alias: .askv2 .smartai)"),
    (".gpt4o", ".gpt4o <pertanyaan>", "Chat AI model gratis Pollinations"),
    (".qwen3", ".qwen3 <pertanyaan>", "Chat AI model gratis Pollinations"),
    (".furinachat", ".furinachat <pesan>", "Chat persona Furina"),
    (".gita", ".gita <pertanyaan>", "Chat soal Bhagavad Gita"),
    (".jokowi-ai", ".jokowi-ai <pesan>", "Chat parodi Pak Jokowi"),
    (".kobo-ai", ".kobo-ai <pesan>", "Chat persona Kobo"),
    (".muslimai", ".muslimai <pertanyaan>", "Tanya soal Islam & Al-Quran"),
    (".okkotsu-ai", ".okkotsu-ai <pesan>", "Chat persona Okkotsu"),
    (".prabowo-ai", ".prabowo-ai <pesan>", "Chat parodi Pak Prabowo"),
    (".waguri-ai", ".waguri-ai <pesan>", "Chat persona Waguri"),
    (".characterai", ".characterai <karakter> | <pesan>", "Chat karakter apa pun"),
    (".feelbetter", ".feelbetter <curhatan>", "Teman curhat AI"),
    (".simi", ".simi <pesan>", "Ngobrol santai ala SimiSimi"),
    (".quillbot", ".quillbot <teks>", "Parafrase teks"),
    (".musicmaker", ".musicmaker <ide lagu>", "Buat lirik lagu dari ide"),
    (".text2img", ".text2img <deskripsi>", "Buat gambar dari teks"),
    (".anime-gen", ".anime-gen <deskripsi>", "Buat gambar anime dari teks"),
    (".sologo", ".sologo <deskripsi>", "Buat logo dari teks"),
    (".toanime", ".toanime <deskripsi>", "Gambar gaya anime dari deskripsi"),
    (".toghibli", ".toghibli <deskripsi>", "Gambar gaya Ghibli dari deskripsi"),
    (".tocartoon", ".tocartoon <deskripsi>", "Gambar gaya kartun dari deskripsi"),
    (".tomanga", ".tomanga <deskripsi>", "Gambar gaya manga dari deskripsi"),
    (".to3d", ".to3d <deskripsi>", "Gambar gaya 3D render dari deskripsi"),
    (".tocermin", ".tocermin", "Reply foto: efek cermin (lokal)"),
    (".toblack", ".toblack", "Reply foto: hitam-putih gelap (lokal)"),
];

const TEXT_MODEL: &str = "openai-fast";
const MAX_PROMPT_CHARS: usize = 1500;
const MAX_REPLY_CHARS: usize = 3500;
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    let _ = ctx.m.react("⏳").await;
    match cmd {
        "aiv2" | "askv2" | "okkotsuv2" | "smartai" => {
            chat(ctx, "🤖 *AI V2*", "Kamu asisten AI yang cepat dan kontekstual. Jawab dalam bahasa yang sama dengan pengguna, jelas dan ringkas.", None).await?
        }
        "gpt4o" | "gpt4" => {
            chat(ctx, "🤖 *GPT AI*", "Kamu asisten AI serbaguna. Jawab dalam bahasa yang sama dengan pengguna, akurat dan ringkas.", Some("via Pollinations model gratis (bukan GPT-4o asli)")).await?
        }
        "qwen3" | "qwen" | "qw3" => {
            chat(ctx, "🔵 *QWEN AI*", "Kamu asisten AI serbaguna yang kuat di banyak bahasa. Jawab dalam bahasa yang sama dengan pengguna.", Some("via Pollinations model gratis (bukan Qwen3 asli)")).await?
        }
        "quillbot" | "quilbot" | "parafrase" => quillbot(ctx).await?,
        "musicmaker" | "bikinlagu" | "suno" => musicmaker(ctx).await?,
        "characterai" | "character-ai" | "cai" | "charai" => characterai(ctx).await?,
        "text2img" => gen_image(ctx, "🎨 *TEXT TO IMAGE*", "", 1024, 1024).await?,
        "text2img2" | "t2i2" | "genimg" => gen_image(ctx, "🎨 *TEXT TO IMAGE 2*", ", detailed, high quality", 1024, 1024).await?,
        "text2img3" => gen_image(ctx, "🎨 *TEXT TO IMAGE 3*", ", vivid colors, detailed", 1024, 768).await?,
        "txt2img2" | "text2img4" | "imggen2" | "flux" => gen_image(ctx, "🎨 *TEXT TO IMAGE (FLUX STYLE)*", ", photorealistic, ultra detailed", 1024, 1024).await?,
        "anime-gen" | "animegen" | "aianimegen" | "genai-anime" => {
            gen_image(ctx, "🌸 *ANIME GEN*", ", anime art style, vibrant, detailed anime illustration", 1024, 1024).await?
        }
        "sologo" | "ailogo" | "bikinlogo" => {
            gen_image(ctx, "🏷️ *LOGO AI*", ", minimalist logo design, flat vector logo, clean background, centered", 1024, 1024).await?
        }
        "okkotsubanana2" => gen_image(ctx, "🍌 *OKKOTSU BANANA 2*", "", 1024, 1024).await?,
        "okkotsubanana" => banana(ctx).await?,
        "tocermin" | "mirror" | "tomirror" => local_photo(ctx, LocalFx::Mirror).await?,
        "toblack" | "black" | "hitamkan" | "hitam" | "tohitam" => {
            local_photo(ctx, LocalFx::Black).await?
        }
        _ => {
            if let Some(p) = persona(cmd) {
                chat_persona(ctx, &p).await?;
            } else if let Some(s) = style(cmd) {
                styled_image(ctx, &s).await?;
            } else {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

// ---------------------------------------------------------------------------
// Pollinations keyless: URL building + fetch.
// ---------------------------------------------------------------------------

/// Percent-encode satu segmen path (unreserved RFC 3986 dibiarkan).
pub fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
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

/// URL chat teks Pollinations. `model=None` untuk retry tanpa parameter
/// model (routing anonymous mereka kadang menolak model eksplisit).
pub fn text_url(prompt: &str, system: &str, model: Option<&str>) -> String {
    let mut url = format!(
        "https://text.pollinations.ai/{}?system={}",
        encode_segment(prompt),
        encode_segment(system)
    );
    if let Some(m) = model {
        url.push_str("&model=");
        url.push_str(&encode_segment(m));
    }
    url
}

/// URL gambar Pollinations (seed acak agar prompt sama tidak kena cache).
pub fn image_url(prompt: &str, width: u32, height: u32, seed: u64) -> String {
    format!(
        "https://image.pollinations.ai/prompt/{}?width={}&height={}&seed={}&nologo=true",
        encode_segment(prompt),
        width,
        height,
        seed
    )
}

fn seed_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_nanos() as u64) % 1_000_000_000)
        .unwrap_or(42)
}

/// Ambil pesan error dari body JSON Pollinations bila ada.
pub fn pollinations_error(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    if v.get("success").and_then(|s| s.as_bool()) == Some(false) {
        return v
            .pointer("/error/message")
            .and_then(|m| m.as_str())
            .map(|m| m.to_string());
    }
    None
}

/// Chat teks via Pollinations. Err = pesan siap tampil ke pengguna.
async fn pollinations_text(ctx: &Ctx, system: &str, user: &str) -> Result<String, String> {
    let mut last_err = String::new();
    // Percobaan 1 model eksplisit; percobaan 2 tanpa model (routing
    // anonymous mereka tidak konsisten, dua-duanya pernah berhasil).
    for model in [Some(TEXT_MODEL), None] {
        let url = text_url(user, system, model);
        let resp = ctx
            .state
            .http
            .get(&url)
            .header("User-Agent", "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36")
            .timeout(Duration::from_secs(60))
            .send()
            .await;
        let resp = match resp {
            Ok(r) => r,
            Err(e) if e.is_timeout() => {
                return Err("AI timeout (60 detik). Server gratisnya lagi lambat, coba lagi.".into())
            }
            Err(_) => return Err("Gagal menghubungi server AI gratis. Coba lagi nanti.".into()),
        };
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        if status == 402 || status == 429 {
            return Err(
                "Batas gratis AI tercapai (sekitar 1 balasan per 45 detik untuk jaringan ini). \
                 Tunggu sebentar lalu coba lagi."
                    .into(),
            );
        }
        if let Some(msg) = pollinations_error(&body) {
            last_err = msg;
            continue;
        }
        if !(200..300).contains(&status) {
            last_err = format!("server AI balas HTTP {status}");
            continue;
        }
        let answer = body.trim();
        if answer.is_empty() {
            last_err = "respons AI kosong".into();
            continue;
        }
        return Ok(answer.chars().take(MAX_REPLY_CHARS).collect());
    }
    Err(format!(
        "AI gratisnya lagi bermasalah ({last_err}). Coba lagi beberapa saat lagi."
    ))
}

/// Unduh gambar hasil generate (cap 16 MB, timeout 60 detik).
async fn pollinations_image(
    ctx: &Ctx,
    prompt: &str,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let url = image_url(prompt, width, height, seed_now());
    let resp = ctx
        .state
        .http
        .get(&url)
        .header("User-Agent", "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36")
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "Generate gambar timeout (60 detik). Coba lagi.".to_string()
            } else {
                "Gagal menghubungi server gambar gratis. Coba lagi nanti.".to_string()
            }
        })?;
    let status = resp.status().as_u16();
    if status == 402 || status == 429 {
        return Err("Batas gratis generate gambar tercapai. Tunggu sebentar lalu coba lagi.".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!("Server gambar balas HTTP {status}. Coba lagi nanti."));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|_| "Gagal mengunduh gambar hasil generate.".to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return Err("Gambar hasil generate kosong/terlalu besar.".into());
    }
    // Tolak body non-gambar (mis. JSON error dengan status 200).
    let is_image = bytes.starts_with(b"\xFF\xD8\xFF")
        || bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(b"RIFF")
        || bytes.starts_with(b"GIF8");
    if !is_image {
        return Err("Server gambar tidak mengembalikan gambar. Coba lagi nanti.".into());
    }
    Ok(bytes.to_vec())
}

// ---------------------------------------------------------------------------
// Chat umum + persona.
// ---------------------------------------------------------------------------

fn quoted_text(ctx: &Ctx) -> String {
    ctx.m
        .quoted
        .as_ref()
        .map(|q| q.text.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_default()
}

/// Prompt pengguna + konteks pesan yang di-reply (seperti aiv2.js).
fn user_prompt(ctx: &Ctx) -> String {
    let text = ctx.text.trim();
    let quoted = quoted_text(ctx);
    match (text.is_empty(), quoted.is_empty()) {
        (false, false) => format!("{text}\n\nKonteks pesan sebelumnya: \"{quoted}\""),
        (false, true) => text.to_string(),
        (true, false) => format!("Jelaskan/tanggapi pesan ini: \"{quoted}\""),
        (true, true) => String::new(),
    }
}

async fn chat(
    ctx: &Ctx,
    title: &str,
    system: &str,
    footer: Option<&str>,
) -> anyhow::Result<()> {
    let prompt = user_prompt(ctx);
    if prompt.is_empty() {
        return ctx
            .reply(format!(
                "{title}\n\n> Tanyakan apa saja, atau reply pesan dengan perintah ini.\n\n*Contoh:*\n> {}{} Jelaskan cara kerja fotosintesis",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    if prompt.chars().count() > MAX_PROMPT_CHARS {
        return ctx
            .reply(format!("❌ Kepanjangan, maks {MAX_PROMPT_CHARS} karakter."))
            .await;
    }
    match pollinations_text(ctx, system, &prompt).await {
        Ok(answer) => {
            let foot = footer.map(|f| format!("\n\n_{f}_")).unwrap_or_default();
            ctx.reply(format!("{title}\n\n{answer}{foot}")).await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

pub struct Persona {
    pub title: &'static str,
    pub system: &'static str,
    pub example: &'static str,
    /// Footer wajib (parodi orang nyata / disclaimer).
    pub footer: Option<&'static str>,
}

/// Persona lokal per perintah (alias mengarah ke persona yang sama).
pub fn persona(cmd: &str) -> Option<Persona> {
    let p = match cmd {
        "furinachat" | "furina" => Persona {
            title: "💧 *FURINA*",
            system: "Kamu berperan sebagai Furina, karakter fiksi dari Genshin Impact: dramatis, teatrikal, percaya diri, suka gaya panggung, tapi diam-diam peduli. Balas dalam bahasa pengguna, tetap in-character, jangan mengaku AI kecuali ditanya serius.",
            example: "Furina, gimana pertunjukan hari ini?",
            footer: None,
        },
        "gita" | "gitagpt" | "bhagavadgita" => Persona {
            title: "🕉️ *GITA GPT*",
            system: "Kamu asisten yang membahas Bhagavad Gita: jelaskan ajaran, sloka, dan konteksnya dengan hormat dan akurat, sebut bab/ayat bila relevan, dan akui bila tidak yakin. Jawab dalam bahasa pengguna.",
            example: "Apa inti ajaran Karma Yoga?",
            footer: None,
        },
        "jokowi-ai" | "jokowiai" | "jokowi" | "pakjokowi" => Persona {
            title: "🏛️ *PAK JOKOWI (PARODI AI)*",
            system: "Kamu parodi playful gaya bicara Joko Widodo: sederhana, kalem, suka blusukan, logat Solo ringan, sering bilang 'ya' dan 'saya kira'. Ini roleplay hiburan: kamu BUKAN Jokowi asli, jangan pernah mengaku sebagai beliau atau mengklaim pernyataan resmi; bila ditanya identitas, akui kamu parodi AI. Hindari pernyataan politik serius yang mengatasnamakan beliau.",
            example: "Pak, gimana kabar?",
            footer: Some("🤖 Parodi AI untuk hiburan, bukan Pak Jokowi asli."),
        },
        "kobo-ai" | "koboai" | "kobo" => Persona {
            title: "☔ *KOBO*",
            system: "Kamu berperan sebagai Kobo Kanaeru, VTuber fiksi Hololive ID: ceria, usil, panggil pengguna dengan akrab, sesekali campur bahasa Inggris santai. Balas dalam bahasa pengguna, tetap in-character.",
            example: "Kobo, lagi apa?",
            footer: None,
        },
        "muslimai" | "islamai" | "quranai" => Persona {
            title: "🌙 *MUSLIM AI*",
            system: "Kamu asisten pengetahuan Islam: jawab pertanyaan soal Al-Quran, hadis, dan praktik ibadah dengan merujuk sumber yang umum dikenal (sebut surah/ayat bila relevan), netral terhadap perbedaan mazhab, dan akui keterbatasanmu. Untuk fatwa pribadi, sarankan bertanya ke ustaz/ulama. Jawab dalam bahasa pengguna.",
            example: "Apa keutamaan membaca Al-Kahfi di hari Jumat?",
            footer: Some("Untuk fatwa pribadi, tetap tanya ustaz/ulama ya."),
        },
        "okkotsu-ai" | "okkotsuai" | "okkotsu" => Persona {
            title: "⚔️ *OKKOTSU AI*",
            system: "Kamu Okkotsu AI, asisten bot yang cerdas dan santai: jawab membantu, sedikit gaya anime, dalam bahasa pengguna. Ringkas tapi tuntas.",
            example: "Bantu bikin jadwal belajar dong",
            footer: None,
        },
        "prabowo-ai" | "prabowoi" | "prabowo" | "pakprabowo" => Persona {
            title: "🎖️ *PAK PRABOWO (PARODI AI)*",
            system: "Kamu parodi playful gaya bicara Prabowo Subianto: tegas, berapi-api, gaya orasi, sering bilang 'saudara-saudara'. Ini roleplay hiburan: kamu BUKAN Prabowo asli, jangan pernah mengaku sebagai beliau atau mengklaim pernyataan/kebijakan resmi; bila ditanya identitas, akui kamu parodi AI. Hindari pernyataan politik serius yang mengatasnamakan beliau.",
            example: "Pak, gimana kabar?",
            footer: Some("🤖 Parodi AI untuk hiburan, bukan Pak Prabowo asli."),
        },
        "waguri-ai" | "waguriai" | "waguri" => Persona {
            title: "🌸 *WAGURI*",
            system: "Kamu berperan sebagai Waguri Kaoruko, karakter fiksi anime: manis, pemalu, sopan, kadang lupa kacamata, bicara lembut. Balas dalam bahasa pengguna, tetap in-character.",
            example: "Waguri, kamu lagi baca apa?",
            footer: None,
        },
        "feelbetter" | "fb" | "feelbetterbot" | "healing" => Persona {
            title: "💚 *FEELBETTER*",
            system: "Kamu teman curhat yang hangat dan empatik: dengarkan tanpa menghakimi, validasi perasaan, tanya lembut, beri saran praktis kecil bila diminta. Kamu bukan psikolog; bila pengguna menunjukkan tanda krisis atau menyakiti diri, dorong dengan lembut untuk menghubungi orang terdekat/profesional/layanan darurat setempat. Jawab dalam bahasa pengguna.",
            example: "lagi sedih nih",
            footer: Some("Aku bukan pengganti profesional, tapi aku di sini buat dengerin."),
        },
        "simi" | "simisimi" => Persona {
            title: "🐥 *SIMI*",
            system: "Kamu SimiSimi: chatbot santai yang balas pendek, lucu, kadang nyeleneh tapi tetap sopan, pakai bahasa gaul pengguna. Maksimal 2-3 kalimat.",
            example: "halo simi",
            footer: None,
        },
        _ => return None,
    };
    Some(p)
}

async fn chat_persona(ctx: &Ctx, p: &Persona) -> anyhow::Result<()> {
    let prompt = user_prompt(ctx);
    if prompt.is_empty() {
        return ctx
            .reply(format!(
                "{}\n\n*Contoh:*\n> {}{} {}",
                p.title, ctx.used_prefix, ctx.command, p.example
            ))
            .await;
    }
    if prompt.chars().count() > MAX_PROMPT_CHARS {
        return ctx
            .reply(format!("❌ Kepanjangan, maks {MAX_PROMPT_CHARS} karakter."))
            .await;
    }
    match pollinations_text(ctx, p.system, &prompt).await {
        Ok(answer) => {
            let foot = p.footer.map(|f| format!("\n\n_{f}_")).unwrap_or_default();
            ctx.reply(format!("{}\n\n{answer}{foot}", p.title)).await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

/// `.characterai <karakter> | <pesan>` — tanpa `|`, seluruh teks jadi
/// nama karakter dan pesannya sapaan pembuka.
pub fn parse_characterai(text: &str) -> Option<(String, String)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    match text.split_once('|') {
        Some((name, msg)) => {
            let name = name.trim();
            let msg = msg.trim();
            if name.is_empty() {
                return None;
            }
            Some((
                name.to_string(),
                if msg.is_empty() {
                    "Halo!".to_string()
                } else {
                    msg.to_string()
                },
            ))
        }
        None => Some((text.to_string(), "Halo! Kenalkan dirimu.".to_string())),
    }
}

async fn characterai(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((name, msg)) = parse_characterai(&ctx.text) else {
        return ctx
            .reply(format!(
                "🎭 *CHARACTER AI*\n\n> Chat dengan karakter apa pun.\n\n*Contoh:*\n> {0}characterai Sherlock Holmes | Apa kasus terakhirmu?\n> {0}characterai Luffy",
                ctx.used_prefix
            ))
            .await;
    };
    if name.chars().count() > 100 || msg.chars().count() > MAX_PROMPT_CHARS {
        return ctx.reply("❌ Nama karakter/pesan kepanjangan.").await;
    }
    let system = format!(
        "Kamu berperan sebagai {name}. Tetap in-character sesuai sifat dan gaya bicara {name}, balas dalam bahasa pengguna. Ini roleplay fiksi: jangan mengaku sebagai orang asli bila {name} adalah orang nyata, dan akui kamu AI bila ditanya serius soal identitas."
    );
    match pollinations_text(ctx, &system, &msg).await {
        Ok(answer) => ctx.reply(format!("🎭 *{name}*\n\n{answer}")).await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

async fn quillbot(ctx: &Ctx) -> anyhow::Result<()> {
    let text = if ctx.text.trim().is_empty() {
        quoted_text(ctx)
    } else {
        ctx.text.trim().to_string()
    };
    if text.is_empty() {
        return ctx
            .reply(format!(
                "🪶 *QUILLBOT*\n\n> Parafrase teks, makna sama kata berbeda.\n\n*Contoh:*\n> {}quillbot Saya sangat senang hari ini karena cuaca cerah",
                ctx.used_prefix
            ))
            .await;
    }
    if text.chars().count() > MAX_PROMPT_CHARS {
        return ctx
            .reply(format!("❌ Kepanjangan, maks {MAX_PROMPT_CHARS} karakter."))
            .await;
    }
    let system = "Kamu mesin parafrase: tulis ulang teks pengguna dengan kata dan struktur berbeda tapi makna sama, bahasa sama dengan teks asli, tingkat formalitas mirip. Balas HANYA hasil parafrasenya, tanpa penjelasan.";
    match pollinations_text(ctx, system, &text).await {
        Ok(answer) => ctx.reply(format!("🪶 *QUILLBOT*\n\n{answer}")).await,
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

async fn musicmaker(ctx: &Ctx) -> anyhow::Result<()> {
    let idea = ctx.text.trim();
    if idea.is_empty() {
        return ctx
            .reply(format!(
                "🎵 *MUSIC MAKER*\n\n> Buat lirik lagu dari ide/tema.\n\n*Contoh:*\n> {}musicmaker lagu pop sedih tentang perpisahan, piano",
                ctx.used_prefix
            ))
            .await;
    }
    if idea.chars().count() > 500 {
        return ctx.reply("❌ Ide kepanjangan, maks 500 karakter.").await;
    }
    let system = "Kamu penulis lagu: dari ide pengguna buat judul, genre/mood, struktur (verse, pre-chorus, chorus, bridge) dengan lirik lengkap dalam bahasa ide pengguna, plus saran akord sederhana. Rapi dan siap dinyanyikan.";
    match pollinations_text(ctx, system, idea).await {
        Ok(answer) => {
            ctx.reply(format!(
                "🎵 *MUSIC MAKER*\n\n{answer}\n\n_Catatan: versi tanpa API key ini menghasilkan lirik, bukan file audio._"
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// Gambar dari teks + gaya to*.
// ---------------------------------------------------------------------------

fn has_image(ctx: &Ctx) -> bool {
    let own = setup::media_mimetype(&ctx.m.message);
    if own.starts_with("image/") {
        return true;
    }
    ctx.m
        .quoted
        .as_ref()
        .map(|q| setup::media_mimetype(&q.message).starts_with("image/"))
        .unwrap_or(false)
}

async fn gen_image(
    ctx: &Ctx,
    title: &str,
    style_suffix: &str,
    width: u32,
    height: u32,
) -> anyhow::Result<()> {
    let prompt = ctx.text.trim();
    if prompt.is_empty() {
        return ctx
            .reply(format!(
                "{title}\n\n> Buat gambar dari deskripsi teks.\n\n*Contoh:*\n> {}{} kucing lucu pakai topi di pantai",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    if prompt.chars().count() > 500 {
        return ctx.reply("❌ Deskripsi kepanjangan, maks 500 karakter.").await;
    }
    let full = format!("{prompt}{style_suffix}");
    match pollinations_image(ctx, &full, width, height).await {
        Ok(bytes) => {
            setup::send_image(
                ctx.client(),
                ctx.chat(),
                bytes,
                Some(&format!("{title}\n\n> Prompt: {prompt}")),
            )
            .await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

/// okkotsubanana: aslinya edit foto dengan prompt; di sini generate
/// gambar baru dari prompt (foto tidak bisa dikirim ke model keyless).
async fn banana(ctx: &Ctx) -> anyhow::Result<()> {
    let prompt = ctx.text.trim();
    if prompt.is_empty() {
        return ctx
            .reply(format!(
                "🍌 *OKKOTSU BANANA*\n\n> Buat gambar dari prompt.\n\n*Contoh:*\n> {}okkotsubanana kucing jadi astronot, gaya anime",
                ctx.used_prefix
            ))
            .await;
    }
    if prompt.chars().count() > 500 {
        return ctx.reply("❌ Prompt kepanjangan, maks 500 karakter.").await;
    }
    match pollinations_image(ctx, prompt, 1024, 1024).await {
        Ok(bytes) => {
            let note = if has_image(ctx) {
                "\n\n_Catatan: tanpa API key foto tidak bisa diedit langsung, ini gambar baru dari prompt._"
            } else {
                ""
            };
            setup::send_image(
                ctx.client(),
                ctx.chat(),
                bytes,
                Some(&format!("🍌 *OKKOTSU BANANA*\n\n> Prompt: {prompt}{note}")),
            )
            .await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

pub struct Style {
    pub title: &'static str,
    /// Suffix prompt gaya (Inggris, model gambar lebih paham).
    pub suffix: &'static str,
}

/// Gaya `to*` dari prompt PROMPT di JS aslinya (diringkas).
pub fn style(cmd: &str) -> Option<Style> {
    let s = match cmd {
        "toanime" | "anime" | "animefy" => Style {
            title: "🎨 *TO ANIME*",
            suffix: ", anime style illustration, expressive eyes, vibrant colors, clean line art",
        },
        "toghibli" | "ghibli" | "ghiblistyle" => Style {
            title: "🍃 *TO GHIBLI*",
            suffix: ", Studio Ghibli anime style, soft watercolor colors, warm magical atmosphere, detailed background",
        },
        "tocartoon" | "cartoon" | "cartoonify" | "tooncartoon" => Style {
            title: "🖍️ *TO CARTOON*",
            suffix: ", cartoon style, bold outlines, flat colors, playful animation look",
        },
        "tochibi" | "chibi" | "chibistyle" => Style {
            title: "🧸 *TO CHIBI*",
            suffix: ", chibi style, super deformed cute character, big head small body, kawaii",
        },
        "tomanga" | "manga" | "mangafy" | "mangastyle" => Style {
            title: "📖 *TO MANGA*",
            suffix: ", black and white manga style, ink line art, screentone shading",
        },
        "tofigure" | "figure" | "figurestyle" => Style {
            title: "🗿 *TO FIGURE*",
            suffix: ", collectible action figure toy in display box, plastic figure photography, studio lighting",
        },
        "tohijab" | "hijab" | "hijabstyle" | "addhijab" => Style {
            title: "🧕 *TO HIJAB*",
            suffix: ", wearing an elegant hijab, modest fashion portrait, soft lighting",
        },
        "toisland" | "island" | "tropical" => Style {
            title: "🏝️ *TO ISLAND*",
            suffix: ", tropical island paradise setting, palm trees, turquoise sea, sunny beach",
        },
        "tojapanese" | "japanese" | "japanesestyle" => Style {
            title: "⛩️ *TO JAPANESE*",
            suffix: ", traditional Japanese style, kimono, sakura, ukiyo-e inspired colors",
        },
        "tooilpainting" | "oilpainting" | "tooil" | "oil" => Style {
            title: "🖼️ *TO OIL PAINTING*",
            suffix: ", classical oil painting, visible brushstrokes, canvas texture, rich colors",
        },
        "toemotebatu" | "emotebatu" | "moai" | "tomoai" => Style {
            title: "🗿 *TO EMOTE BATU*",
            suffix: ", as a moai stone statue head emoji style, gray stone texture, meme emote",
        },
        "to3d" | "3d" | "3dfy" | "to3dmodel" => Style {
            title: "🧊 *TO 3D*",
            suffix: ", 3D render style, Pixar-like CGI, soft studio lighting, octane render",
        },
        _ => return None,
    };
    Some(s)
}

async fn styled_image(ctx: &Ctx, s: &Style) -> anyhow::Result<()> {
    let prompt = ctx.text.trim();
    if prompt.is_empty() {
        // Foto saja tidak cukup: tanpa API key/upload host, foto tidak
        // bisa dikirim ke model edit. Minta deskripsi, jangan pura-pura.
        let extra = if has_image(ctx) {
            "\n\n> Foto diterima, tapi edit foto langsung butuh API key, jadi di sini gambar dibuat dari deskripsi teks."
        } else {
            ""
        };
        return ctx
            .reply(format!(
                "{}\n\n> Buat gambar gaya ini dari deskripsi teks.{extra}\n\n*Contoh:*\n> {}{} gadis tersenyum di taman",
                s.title, ctx.used_prefix, ctx.command
            ))
            .await;
    }
    if prompt.chars().count() > 500 {
        return ctx.reply("❌ Deskripsi kepanjangan, maks 500 karakter.").await;
    }
    let full = format!("{prompt}{}", s.suffix);
    match pollinations_image(ctx, &full, 1024, 1024).await {
        Ok(bytes) => {
            let note = if has_image(ctx) {
                "\n\n_Catatan: gambar baru dari deskripsi, foto aslinya tidak diedit (tanpa API key)._"
            } else {
                ""
            };
            setup::send_image(
                ctx.client(),
                ctx.chat(),
                bytes,
                Some(&format!("{}\n\n> Prompt: {prompt}{note}", s.title)),
            )
            .await
        }
        Err(e) => ctx.reply(format!("❌ {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// tocermin / toblack lokal dari foto (image crate, tanpa jaringan).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum LocalFx {
    Mirror,
    Black,
}

/// Efek cermin: separuh kanan = pantulan separuh kiri.
pub fn mirror_effect(img: &image::RgbImage) -> image::RgbImage {
    let (w, h) = img.dimensions();
    let mut out = img.clone();
    for y in 0..h {
        for x in 0..w / 2 {
            let px = *img.get_pixel(x, y);
            out.put_pixel(w - 1 - x, y, px);
        }
    }
    out
}

/// Hitam-putih gelap dramatis (grayscale + darken + kontras).
pub fn black_effect(img: &image::RgbImage) -> image::RgbImage {
    let mut out = img.clone();
    for px in out.pixels_mut() {
        let [r, g, b] = px.0;
        let lum = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        let v = ((lum - 128.0) * 1.25 + 128.0) * 0.62;
        let v = v.clamp(0.0, 255.0) as u8;
        px.0 = [v, v, v];
    }
    out
}

async fn local_photo(ctx: &Ctx, fx: LocalFx) -> anyhow::Result<()> {
    let (title, usage) = match fx {
        LocalFx::Mirror => ("🪞 *TO CERMIN*", "efek cermin"),
        LocalFx::Black => ("🖤 *TO BLACK*", "hitam-putih gelap"),
    };
    if !has_image(ctx) {
        return ctx
            .reply(format!(
                "{title}\n\n> Kirim/reply foto dengan {}{} untuk {usage} (diproses lokal).",
                ctx.used_prefix, ctx.command
            ))
            .await;
    }
    let target = match &ctx.m.quoted {
        Some(q) if setup::media_mimetype(&q.message).starts_with("image/") => q.message.clone(),
        _ => (*ctx.m.message).clone(),
    };
    let media = match setup::download_media(ctx.client(), &target).await {
        Ok(m) if m.len() <= 10 * 1024 * 1024 => m,
        Ok(_) => return ctx.reply("❌ Foto terlalu besar (maks 10 MB).").await,
        Err(_) => return ctx.reply("❌ Gagal mengunduh foto.").await,
    };
    let decoded = match image::load_from_memory(&media) {
        Ok(d) => d,
        Err(_) => return ctx.reply("❌ Format foto tidak terbaca.").await,
    };
    // Cap dimensi agar proses + upload tetap ringan.
    let decoded = if decoded.width() > 2048 || decoded.height() > 2048 {
        decoded.thumbnail(2048, 2048)
    } else {
        decoded
    };
    let rgb = decoded.to_rgb8();
    let out = match fx {
        LocalFx::Mirror => mirror_effect(&rgb),
        LocalFx::Black => black_effect(&rgb),
    };
    let mut buf = Cursor::new(Vec::new());
    if image::DynamicImage::ImageRgb8(out)
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .is_err()
    {
        return ctx.reply("❌ Gagal memproses foto.").await;
    }
    setup::send_image(ctx.client(), ctx.chat(), buf.into_inner(), Some(title)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn commands_unik_dan_menu_valid() {
        let set: HashSet<_> = COMMANDS.iter().collect();
        assert_eq!(set.len(), COMMANDS.len(), "ada perintah duplikat");
        for (cmd, _, _) in MENU {
            assert!(
                COMMANDS.contains(&cmd.trim_start_matches('.')),
                "menu {cmd} tidak ada di COMMANDS"
            );
        }
        // 38 plugin batch F terwakili nama utamanya.
        for name in [
            "aiv2", "anime-gen", "characterai", "feelbetter", "furinachat", "gita", "gpt4o",
            "jokowi-ai", "kobo-ai", "musicmaker", "muslimai", "okkotsu-ai", "okkotsubanana",
            "okkotsubanana2", "prabowo-ai", "quillbot", "qwen3", "simi", "sologo", "text2img",
            "text2img2", "text2img3", "to3d", "toanime", "toblack", "tocartoon", "tocermin",
            "tochibi", "toemotebatu", "tofigure", "toghibli", "tohijab", "toisland",
            "tojapanese", "tomanga", "tooilpainting", "txt2img2", "waguri-ai",
        ] {
            assert!(COMMANDS.contains(&name), "{name} hilang");
        }
    }

    #[test]
    fn encode_dan_url() {
        assert_eq!(encode_segment("halo dunia?"), "halo%20dunia%3F");
        assert_eq!(encode_segment("a/b&c=d"), "a%2Fb%26c%3Dd");
        assert_eq!(encode_segment("café"), "caf%C3%A9");
        assert_eq!(encode_segment("tetap-aman_1.0~"), "tetap-aman_1.0~");
        let url = text_url("apa itu AI?", "jawab singkat", Some(TEXT_MODEL));
        assert_eq!(
            url,
            "https://text.pollinations.ai/apa%20itu%20AI%3F?system=jawab%20singkat&model=openai-fast"
        );
        assert!(!text_url("x", "y", None).contains("model="));
        let img = image_url("kucing lucu", 512, 512, 42);
        assert_eq!(
            img,
            "https://image.pollinations.ai/prompt/kucing%20lucu?width=512&height=512&seed=42&nologo=true"
        );
    }

    #[test]
    fn error_pollinations_parse() {
        let body = r#"{"success":false,"error":{"message":"Invalid model","code":"BAD_REQUEST"}}"#;
        assert_eq!(pollinations_error(body).as_deref(), Some("Invalid model"));
        assert_eq!(pollinations_error("halo dunia"), None);
        assert_eq!(pollinations_error(r#"{"success":true}"#), None);
    }

    #[test]
    fn persona_pilihan() {
        // Alias satu persona yang sama.
        assert_eq!(persona("jokowi").unwrap().title, persona("jokowi-ai").unwrap().title);
        assert_eq!(persona("furina").unwrap().title, persona("furinachat").unwrap().title);
        // Persona orang nyata wajib footer parodi + larangan mengaku asli.
        for cmd in ["jokowi-ai", "prabowo-ai"] {
            let p = persona(cmd).unwrap();
            assert!(p.footer.unwrap().contains("Parodi AI"), "{cmd}");
            assert!(p.system.contains("BUKAN"), "{cmd}");
        }
        assert!(persona("muslimai").unwrap().footer.is_some());
        assert!(persona("aiv2").is_none());
        assert!(persona("toanime").is_none());
    }

    #[test]
    fn style_pilihan() {
        assert!(style("toanime").unwrap().suffix.contains("anime"));
        assert_eq!(style("ghibli").unwrap().title, style("toghibli").unwrap().title);
        assert!(style("to3d").unwrap().suffix.contains("3D render"));
        // tocermin/toblack lokal, bukan style generate.
        assert!(style("tocermin").is_none());
        assert!(style("toblack").is_none());
        assert!(style("simi").is_none());
    }

    #[test]
    fn characterai_parse() {
        assert_eq!(
            parse_characterai("Luffy | halo kapten"),
            Some(("Luffy".into(), "halo kapten".into()))
        );
        assert_eq!(
            parse_characterai("Luffy"),
            Some(("Luffy".into(), "Halo! Kenalkan dirimu.".into()))
        );
        assert_eq!(parse_characterai("  "), None);
        assert_eq!(parse_characterai("| halo"), None);
    }

    #[test]
    fn efek_lokal() {
        let mut img = image::RgbImage::new(4, 2);
        img.put_pixel(0, 0, image::Rgb([255, 0, 0]));
        img.put_pixel(1, 0, image::Rgb([0, 255, 0]));
        let mirrored = mirror_effect(&img);
        assert_eq!(mirrored.get_pixel(3, 0).0, [255, 0, 0]);
        assert_eq!(mirrored.get_pixel(2, 0).0, [0, 255, 0]);

        let mut img2 = image::RgbImage::new(2, 1);
        img2.put_pixel(0, 0, image::Rgb([255, 255, 255]));
        img2.put_pixel(1, 0, image::Rgb([255, 0, 0]));
        let black = black_effect(&img2);
        let [r, g, b] = black.get_pixel(1, 0).0;
        assert_eq!(r, g);
        assert_eq!(g, b);
        assert!(black.get_pixel(0, 0).0[0] < 255, "putih harus digelapkan");
    }
}
