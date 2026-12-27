//! Menu biasa: (1) daftar teks lengkap tata letak rapi (sapaan,
//! PROFILE, SYSTEM, box per kategori — kebaca di WA Web), lalu
//! (2) dashboard tombol interaktif header gambar Saber
//! (native-flow `single_select` "≈ MENU" + "👑 OWNER", `quick_reply`
//! "⚡ PING"). `.menu text` teks saja tanpa dashboard.
//! Owner ditampilkan @<nomor> sebagai teks biasa, TANPA mention/tag
//! (tidak ada mentioned_jid, tidak ada notifikasi).
//! Mengetuk baris/tombol mengirim id (teks perintah) sebagai
//! interactive_response_message, diekstrak jadi body oleh
//! src/core/serialize.rs sehingga perintahnya langsung jalan.

use std::sync::OnceLock;
use std::time::Instant;

use chrono::Timelike;
use tokio::sync::Mutex;
use whatsapp_rust::upload::{UploadOptions, UploadResponse};
use whatsapp_rust::wacore::download::MediaType;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use wa::message::interactive_message as im;

use crate::lib::handle::Ctx;
use crate::plugins::extra::{conv_ai, conv_fun, conv_group, conv_owner, conv_rpg, conv_tools};

/// (perintah, label, deskripsi)
type Row = (&'static str, &'static str, &'static str);
/// (slug kategori, judul kategori, baris-barisnya)
type Category = (&'static str, &'static str, &'static [Row]);

const GENERAL: &[Row] = &[
    (".menu", ".menu", "Menu ini (alias: .help)"),
    (".ping", ".ping", "Cek kecepatan bot"),
    (".info", ".info", "Info bot (alias: .botinfo)"),
    (".status", ".status", "Status bot (alias: .botstatus)"),
    (".limit", ".limit", "Cek sisa limit harian (reset 00.00 WIB)"),
    (".lapor", ".lapor <pesan>", "Chat owner lewat bot (laporan bug/premium)"),
];

const MEDIA: &[Row] = &[
    (".sticker", ".sticker", "Gambar/video jadi stiker (alias: .s)"),
    (".toimg", ".toimg", "Reply stiker jadi gambar"),
    (".tovid", ".tovid", "Reply stiker/gambar/GIF jadi video (alias: .tomp4)"),
    (".cfotolive", ".cfotolive", "Video jadi foto live (reply/caption video)"),
    (".brat", ".brat <teks>", "Stiker brat dari teks (alias: .bratt)"),
    (".iqc", ".iqc <teks>", "Stiker quote ala chat iPhone"),
    (".toaudio", ".toaudio", "Reply video jadi audio (alias: .tomp3)"),
    (".readvo", ".readvo", "Reply pesan sekali lihat untuk membukanya"),
    (".stikersuara", ".stikersuara <suara>", "Stiker suara meme jadi voice note (alias: .sound)"),
];

const DOWNLOADER: &[Row] = &[
    (".tt", ".tt <link>", "Download video TikTok (alias: .tiktok)"),
    (".ttmp3", ".ttmp3 <link>", "Download audio TikTok"),
    (".play", ".play <judul>", "Cari & download lagu YouTube"),
    (".ytmp3", ".ytmp3 <link>", "Download audio YouTube"),
    (".ytmp4", ".ytmp4 <link>", "Download video YouTube (maks 720p)"),
    (".igdl", ".igdl <link>", "Download foto/video Instagram"),
];

const TOOLS: &[Row] = &[
    (".get", ".get <url>", "Ambil isi URL (alias: .fetch .curl)"),
    (".ssweb", ".ssweb [phone|tablet|all] <url>", "Screenshot website (alias: .screenshot)"),
    (".scrape", ".scrape <url>", "Metadata + link teratas halaman web"),
    (".headers", ".headers <url>", "Status & header HTTP website"),
    (".cuaca", ".cuaca <kota>", "Info cuaca kota"),
    (".sholat", ".sholat <kota>", "Jadwal sholat kota"),
    (".wiki", ".wiki <topik>", "Ringkasan Wikipedia Indonesia"),
    (".translate", ".translate <kode> <teks>", "Terjemahkan teks (alias: .tr)"),
    (".qr", ".qr <teks>", "Buat QR code lokal (alias: .qrcode)"),
    (".tts", ".tts [id|en] <teks>", "Teks jadi voice note (alias: .speak)"),
    (".kbbi", ".kbbi <kata>", "Arti kata di KBBI (alias: .arti)"),
    (".ocr", ".ocr", "Reply gambar, baca teksnya (alias: .totext)"),
    (".cekexif", ".cekexif", "Reply media, cek metadata EXIF/GPS (alias: .exif .metadata)"),
    (".cekdoc", ".cekdoc", "Reply dokumen, cek isi PDF/DOCX/ZIP/APK + ekstensi vs tipe asli (alias: .cekdokumen .docinfo)"),
    (".hitungumur", ".hitungumur <tgl-lahir>", "Hitung umur, zodiak, shio, weton"),
    (".afk", ".afk <alasan>", "Tandai diri sedang AFK"),
    (".remind", ".remind <menit> <teks>", "Pengingat dalam sekian menit"),
    (".family100", ".family100", "Game tebak jawaban Family 100"),
    (".cekresi", ".cekresi [kurir] <resi>", "Lacak paket JNE/J&T/SiCepat/AnterAja/dll (alias: .resi)"),
    (".hp", ".hp <nama hp>", "Spesifikasi + harga HP (alias: .carihp .spekhp)"),
    (".anime", ".anime <judul>", "Info anime AniList (trending/jadwal)"),
    (".crypto", ".crypto <simbol>", "Harga crypto CoinGecko (alias: .kripto, top)"),
    (".hotnews", ".hotnews", "Headline berita Indonesia terkini"),
    (".saham", ".saham <kode>", "Harga saham IDX Yahoo Finance (alias: .stock .ihsg, top)"),
    (".vs", ".vs <soc1> vs <soc2>", "Banding skor SoC + kesimpulan (alias: .vssoc)"),
    (".mcs", ".mcs [bedrock] <host>[:port]", "Status server Minecraft: player, MOTD, versi (alias: .mcserver .cekserver)"),
];

const GROUP: &[Row] = &[
    (
        ".hidetag",
        ".hidetag <teks>",
        "Tag semua anggota grup (alias: .tagall)",
    ),
    (".antilink", ".antilink on/off", "Hapus link grup dari non-admin"),
    (".welcome", ".welcome on/off", "Sambutan anggota masuk/keluar"),
    (".welcomeimg", ".welcomeimg on/off", "Sambutan pakai foto profil grup (default on)"),
    (".setwelcome", ".setwelcome <teks>", "Set teks welcome, placeholder {user} {group} (admin)"),
    (".setgoodbye", ".setgoodbye <teks>", "Set teks goodbye (admin)"),
    (".antidelete", ".antidelete on/off", "Posting ulang pesan yang dihapus"),
    (".adminonly", ".adminonly on/off", "Hanya admin yang bisa pakai bot di grup ini (admin, alias: .onlyadmin .adminsaja)"),
    (".kick", ".kick @user", "Keluarkan anggota (admin)"),
    (".del", ".del (reply pesan)", "Hapus pesan yang di-reply untuk semua orang (admin, alias: .delete .hapuspesan)"),
    (".promote", ".promote @user", "Jadikan admin (admin)"),
    (".demote", ".demote @user", "Turunkan admin (admin)"),
    (".add", ".add <nomor...>", "Tambah anggota, bisa banyak nomor 08../628.. sekaligus (admin)"),
    (".kudeta", ".kudeta", "Turunkan semua admin kecuali bot (admin/owner)"),
    (".antikudeta", ".antikudeta on/off/log", "Penjaga admin: pelaku unadmin diturunkan, korban dinaikkan lagi (admin/owner)"),
    (".menfess", ".menfess <pesan>", "Pesan anonim di grup (dari DM: .menfess <link grup> <pesan>)"),
    (".cekgroup", ".cekgroup [link grup]", "Info grup + pembuatnya masih di grup/sudah out (alias: .infogrup .groupinfo)"),
    (".outgroup", ".outgroup", "Bot keluar grup, perlu konfirmasi 60 detik (admin/owner, alias: .leftgroup .leavegroup .keluargrup)"),
];


const FUN: &[Row] = &[
    (".akankah", ".akankah <pertanyaan>", "Tanya bot akankah terjadi (alias: .apakah .bisakah .kapan)"),
    (".cekbaik", ".cekbaik @user", "Cek persentase sifat (43 perintah .cek*)"),
    (".cekjodoh", ".cekjodoh @user", "Cek kecocokan jodoh"),
    (".suit", ".suit batu", "Suit batu-gunting-kertas lawan bot"),
    (".tebakangka", ".tebakangka <1-10>", "Tebak angka"),
    (".mimpi", ".mimpi <nama>", "Jelajahi dunia mimpi"),
    (".soulmatch", ".soulmatch <nama>", "Kecocokan jiwa"),
    (".artinama", ".artinama <nama>", "Primbon arti nama"),
    (".zodiak", ".zodiak <tgl-bln>", "Primbon zodiak & weton"),
    (".tafsirmimpi", ".tafsirmimpi <mimpi>", "Primbon tafsir mimpi"),
    (".quote", ".quote", "Kutipan motivasi acak (alias: .katabijak)"),
    (".fakta", ".fakta", "Fakta unik acak"),
    (".pantun", ".pantun", "Pantun acak"),
    (".joke", ".joke", "Lelucon acak (alias: .lucu)"),
    (".truth", ".truth", "Pertanyaan truth acak"),
    (".dare", ".dare", "Tantangan dare acak"),
    (".ship", ".ship @a @b", "Cek kecocokan dua orang"),
    (".shio", ".shio <tahun>", "Shio & unsur tahun lahir"),
    (".weton", ".weton <tgl>", "Hitung weton Jawa & neptu"),
    (".werewolf", ".werewolf", "Game Werewolf grup (min 5 pemain): .wwjoin .wwstart .wwvote, aksi malam via DM"),
];

const RELIGI_INFO: &[Row] = &[
    (".asmaulhusna", ".asmaulhusna <nomor>", "99 Nama Allah"),
    (".doa", ".doa <topik>", "Kumpulan doa harian"),
    (".quran", ".quran <surah> <ayat>", "Baca ayat Al-Quran"),
    (".niatsholat", ".niatsholat", "Niat sholat lima waktu"),
    (".gempa", ".gempa", "Info gempa BMKG"),
    (".berita", ".berita", "Berita terkini"),
    (".harilibur", ".harilibur", "Hari libur nasional"),
    (".kurs", ".kurs <mata uang>", "Kurs mata uang"),
    (".npm", ".npm <paket>", "Cari paket npm"),
    (".lirik", ".lirik <judul>", "Lirik lagu"),
    (".pin", ".pin <kata kunci> [jumlah]", "Album gambar Pinterest maks 10 (alias: .pinterest)"),
    (".pin2", ".pin2 <kata kunci>", "Satu gambar Pinterest acak"),
    (".wallpaper", ".wallpaper <kata kunci>", "Cari wallpaper Wallhaven (alias: .wp)"),
    (".kalkulator", ".kalkulator <rumus>", "Kalkulator (alias: .calc)"),
    (".base64", ".base64 <teks>", "Encode/decode base64"),
    (".styleteks", ".styleteks <teks>", "Gaya teks fancy"),
    (".passgen", ".passgen <panjang>", "Buat password acak"),
];

const USER: &[Row] = &[
    (".daftar", ".daftar <nama>.<umur>", "Daftar akun bot"),
    (".profile", ".profile", "Profil, koin, exp, level"),
    (".daily", ".daily", "Klaim hadiah harian"),
    (".leaderboard", ".leaderboard", "Peringkat pengguna"),
    (".transfer", ".transfer @user <jumlah>", "Transfer koin"),
];

const RPG: &[Row] = &[
    (".adventure", ".adventure", "Petualangan cari harta (alias: .adv)"),
    (".mining", ".mining", "Menambang batu/besi/emas/berlian"),
    (".mancing", ".mancing", "Mancing ikan"),
    (".berburu", ".berburu", "Berburu daging & kulit"),
    (".dungeon", ".dungeon", "Lawan monster dungeon"),
    (".heal", ".heal", "Pulihkan HP (potion/klinik)"),
    (".toko", ".toko", "Toko item (alias: .shop)"),
    (".buy", ".buy <item> <jumlah>", "Beli item"),
    (".sell", ".sell <item> <jumlah>", "Jual item/loot"),
    (".inventory", ".inventory", "Lihat inventory (alias: .inv)"),
    (".bank", ".bank", "Tabungan + bunga 1%/hari"),
    (".deposit", ".deposit <jumlah>", "Setor koin ke bank"),
    (".withdraw", ".withdraw <jumlah>", "Tarik koin dari bank"),
    (".energi", ".energi", "Cek energi & HP"),
    (".buyenergi", ".buyenergi <jumlah>", "Beli energi"),
];

const OWNER: &[Row] = &[
    (".public", ".public", "Aktifkan mode public"),
    (".self", ".self", "Aktifkan mode self"),
    (".restart", ".restart", "Mulai ulang bot"),
    (".setpref", ".setpref <prefix>", "Ganti prefix perintah"),
    (".bc", ".bc <teks>", "Broadcast (alias: .broadcast)"),
    (".backup", ".backup <jenis>", "Backup file, sesi, atau database"),
    (".ban", ".ban @user [alasan]", "Ban pengguna (perintahnya diabaikan)"),
    (".unban", ".unban @user", "Cabut ban pengguna"),
    (".listban", ".listban", "Daftar pengguna terbanned (alias: .banlist)"),
    (".listgrup", ".listgrup", "Daftar grup yang diikuti bot (alias: .listgroup .cekgrupbot)"),
];

const OWNER_PLUGIN: &[Row] = &[
    (".plugin list", ".plugin list", "Daftar plugin"),
    (".listplugin", ".listplugin", "Daftar plugin (alias: .listp)"),
    (".getp", ".getp <nama>", "Ambil plugin"),
    (".delp", ".delp <nama>", "Hapus plugin"),
    (".addp", ".addp <nama>", "Tambah plugin"),
    (".listcase", ".listcase", "Daftar case"),
    (".getcase", ".getcase <nama>", "Ambil case"),
    (".addcase", ".addcase <nama>", "Tambah case"),
    (".delcase", ".delcase <nama>", "Hapus case"),
];

const OSINT: &[Row] = &[
    (".menuosint", ".menuosint", "Menu OSINT sumber publik"),
    (".username", ".username <nama>", "Cek username di 40+ platform"),
    (".cekip", ".cekip <ip>", "Info IP publik (alias: .ipinfo)"),
    (".whois", ".whois <domain>", "Data registrasi domain"),
    (".dns", ".dns <domain>", "Record DNS domain"),
    (".cekemail", ".cekemail <email>", "Format + MX + email sekali pakai"),
    (".subdomain", ".subdomain <domain>", "Subdomain dari log sertifikat"),
    (".cekssl", ".cekssl <domain>", "Sertifikat SSL + masa berlaku"),
    (".wayback", ".wayback <url>", "Arsip web.archive.org"),
    (".cekshort", ".cekshort <url>", "Bongkar link pendek/redirect"),
    (".cekweb", ".cekweb <url>", "Ringkasan website"),
    (".lookup", ".lookup <domain/ip>", "Ringkasan cepat domain/IP"),
    (".dork", ".dork <kata>", "Generator Google dork"),
    (".githubuser", ".githubuser <nama>", "Profil GitHub publik"),
    (".igstalk", ".igstalk <nama>", "Profil Instagram publik"),
    (".ttstalk", ".ttstalk <nama>", "Profil TikTok publik"),
    (".ytstalk", ".ytstalk <@handle>", "Channel YouTube publik"),
    (".robloxstalk", ".robloxstalk <nama>", "Profil Roblox publik"),
    (".ffstalk", ".ffstalk <id>", "Nickname Free Fire"),
    (".genshinstalk", ".genshinstalk <uid>", "Showcase Genshin publik"),
    (".wastalk", ".wastalk <nomor/@tag/reply>", "Profil WhatsApp publik sekali cek (alias: .cekwa)"),
];

const OWNER_JADIBOT: &[Row] = &[
    (".jadibot", ".jadibot <nomor>", "Jadi bot sementara"),
    (".stopjadibot", ".stopjadibot", "Hentikan jadibot"),
    (".listjadibot", ".listjadibot", "Daftar jadibot aktif"),
];


fn categories(is_owner: bool) -> Vec<Category> {
    let mut cats: Vec<Category> = vec![
        ("general", "🎮 GENERAL", GENERAL),
        ("media", "🖼️ MEDIA & STIKER", MEDIA),
        ("downloader", "⬇️ DOWNLOADER", DOWNLOADER),
        ("tools", "🛠️ TOOLS", TOOLS),
        ("group", "👥 GROUP", GROUP),
        ("fun", "🎲 FUN & PRIMBON", FUN),
        ("religi", "🕌 RELIGI & INFO", RELIGI_INFO),
        ("user", "👤 USER", USER),
        ("rpg", "⚔️ RPG", RPG),
        ("osint", "🕵️ OSINT", OSINT),
    ];
    if is_owner {
        cats.push(("owner", "👑 OWNER", OWNER));
        cats.push(("plugin", "🧩 OWNER — PLUGIN & CASE", OWNER_PLUGIN));
        cats.push(("jadibot", "🤖 OWNER — JADIBOT", OWNER_JADIBOT));
    }
    cats
}

fn total_feature(is_owner: bool) -> usize {
    let base: usize = categories(is_owner).iter().map(|(_, _, rows)| rows.len()).sum();
    // Batch konversi 788 plugin: baris MENU tiap modul (rpg/tools
    // berupa teks ringkas, dihitung dari token perintahnya).
    let conv = conv_fun::MENU.len()
        + conv_group::MENU.len()
        + conv_ai::MENU.len()
        + conv_rpg::MENU.matches(" .").count()
        + conv_tools::MENU.matches(" .").count()
        + if is_owner { conv_owner::MENU.len() } else { 0 };
    base + conv
}

/// Label owner: @<nomor owner pertama dari config> sebagai teks biasa
/// (bukan mention); fallback username bila belum ada owner.
fn owner_tag(owner_number: Option<&str>) -> String {
    match owner_number {
        Some(n) if !n.is_empty() => format!("@{n}"),
        _ => "@renzydafirenze".to_string(),
    }
}

static START: OnceLock<Instant> = OnceLock::new();

/// Dipanggil dari main() agar "Active since" akurat sejak proses mulai.
pub fn init_uptime() {
    let _ = START.set(Instant::now());
}

fn uptime_text() -> String {
    let secs = START.get_or_init(Instant::now).elapsed().as_secs();
    let (d, h, m) = (secs / 86400, (secs % 86400) / 3600, (secs % 3600) / 60);
    if d > 0 {
        format!("{d} hari {h} jam {m} menit")
    } else if h > 0 {
        format!("{h} jam {m} menit")
    } else {
        format!("{m} menit")
    }
}

fn greeting(hour: u32) -> &'static str {
    match hour {
        4..=10 => "Pagi",
        11..=14 => "Siang",
        15..=18 => "Sore",
        _ => "Malam",
    }
}

fn now_wib() -> chrono::DateTime<chrono::FixedOffset> {
    let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
    chrono::Utc::now().with_timezone(&offset)
}

/// Teks menu lengkap, tata letak rapi: sapaan, PROFILE, SYSTEM,
/// lalu semua perintah dalam box per kategori.
fn menu_text(pushname: &str, role: &str, is_owner: bool, owner_tag: &str, limit: &str) -> String {
    let now = now_wib();
    let mut text = format!(
        "Selamat {} ✦, {pushname}\n\n\
         I AM ASUMA YOUR PERSONAL AUTOMATED ASSISTANT ON WHATSAPP, HERE TO HELP YOU WITH COMMANDS, TOOLS, AND ALL THE FEATURES AVAILABLE IN THIS BOT.\n\n\
         ───[ PROFILE ]───\n\
         ◇ Username : {pushname}\n\
         ◇ Status : {role}\n\
         ◇ Limit : {limit}\n\n\
         ───[ SYSTEM ]───\n\
         ◇ Bot Name : ASUMA MD\n\
         ◇ Owner : {owner_tag}\n\
         ◇ Version : v1.0.0 Rust\n\
         ◇ Total Feature : {}\n\
         ◇ Time : {} WIB\n\
         ◇ Active since : {}\n\
         ◇ Base : whatsapp-rust\n\
         ◇ Channel : whatsapp.com/channel/0029VbEOVHl4Y9lwrm6tvD2T\n\
         ◇ Script : github.com/renzydafirenze-gif/asuma-bot-rust\n\n\
         ✦ DAFTAR MENU ✦",
        greeting(now.hour()),
        total_feature(is_owner),
        now.format("%H.%M"),
        uptime_text(),
    );
    for (_, title, rows) in categories(is_owner) {
        text += &format!("\n\n╭─『 *{title}* 』");
        for (_, label, desc) in rows {
            let short = desc.split(" (alias:").next().unwrap_or(desc);
            text += &format!("\n│ • `{label}` — {short}");
        }
        if title == "👑 OWNER" {
            // Shell hanya teks (bukan baris tombol): mengetuknya akan
            // mengirim "$ <perintah>" secara harfiah.
            text += "\n│ • `$ <perintah>` — Shell owner";
        }
        text += "\n╰─";
    }
    // Batch konversi 788 plugin JS (tanpa API key): ditampilkan di
    // teks menu saja; dashboard single_select tetap kategori inti
    // agar tidak dipotong WhatsApp.
    fn conv_section(text: &mut String, title: &str, rows: &[(&str, &str, &str)]) {
        *text += &format!("\n\n╭─『 *{title}* 』");
        for (_, label, desc) in rows {
            *text += &format!("\n│ • `{label}` — {desc}");
        }
        *text += "\n╰─";
    }
    let fun_rows: Vec<(&str, &str, &str)> =
        conv_fun::MENU.iter().map(|(c, d)| (*c, *c, *d)).collect();
    conv_section(&mut text, "🎲 FUN & GAME (788)", &fun_rows);
    conv_section(&mut text, "👥 GROUP (788)", conv_group::MENU);
    conv_section(&mut text, "🤖 AI (788)", conv_ai::MENU);
    text += &format!("\n\n{}", conv_rpg::MENU.trim());
    text += &format!("\n\n╭─『 *🛠️ TOOLS & SEARCH (788)* 』\n{}\n╰─", conv_tools::MENU.trim());
    if is_owner {
        conv_section(&mut text, "👑 OWNER (788)", conv_owner::MENU);
    }
    text += "\n\nEnjoy the bot's features";
    text
}

/// button_params_json untuk native-flow `single_select`.
fn single_select_params(title: &str, cats: Vec<Category>) -> String {
    let sections: Vec<serde_json::Value> = cats
        .into_iter()
        .map(|(_, title, rows)| {
            serde_json::json!({
                "title": title,
                "rows": rows.iter().map(|(id, label, desc)| {
                    serde_json::json!({
                        "id": id,
                        "title": label,
                        "description": desc,
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::json!({
        "title": title,
        "sections": sections,
    })
    .to_string()
}

/// Cache hasil upload gambar header agar tidak upload ulang tiap .menu.
static MENU_IMAGE_UPLOAD: OnceLock<Mutex<Option<UploadResponse>>> = OnceLock::new();

async fn menu_image(ctx: &Ctx) -> Option<wa::message::ImageMessage> {
    let cache = MENU_IMAGE_UPLOAD.get_or_init(|| Mutex::new(None));
    let mut guard = cache.lock().await;
    if guard.is_none() {
        let path = std::env::var("MENU_IMAGE").unwrap_or_else(|_| "menu.jpg".to_string());
        let file_bytes = tokio::fs::read(&path).await.ok();
        let bytes = file_bytes.unwrap_or_else(super::menu_image::menu_image_bytes);
        if bytes.is_empty() {
            eprintln!("gambar menu ({path}) tidak terbaca dan bawaan kosong");
        } else {
            match ctx
                .m
                .client
                .upload(bytes, MediaType::Image, UploadOptions::default())
                .await
            {
                Ok(upload) => *guard = Some(upload),
                Err(e) => eprintln!("upload gambar menu ({path}) gagal: {e}"),
            }
        }
    }
    guard.as_ref().map(|upload| {
        let mut img = wa::message::ImageMessage::default();
        img.url = Some(upload.url.clone());
        img.direct_path = Some(upload.direct_path.clone());
        img.media_key = Some(upload.media_key.to_vec());
        img.file_sha256 = Some(upload.file_sha256.to_vec());
        img.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
        img.file_length = Some(upload.file_length);
        img.media_key_timestamp = Some(upload.media_key_timestamp);
        img.mimetype = Some("image/jpeg".to_string());
        img
    })
}

/// Kirim teks menu sebagai reply quote, tanpa mention/tag siapa pun.
async fn send_menu_text(ctx: &Ctx, text: String) -> anyhow::Result<()> {
    let context = ctx.m.quote_context();
    let mut ext = wa::message::ExtendedTextMessage::default();
    ext.text = Some(text);
    ext.context_info = MessageField::some(context);
    let mut msg = wa::Message::default();
    msg.extended_text_message = MessageField::some(ext);
    ctx.m.ctx.send_message(msg).await?;
    Ok(())
}

struct MenuCtx<'a> {
    pushname: &'a str,
    role: &'a str,
    tag: String,
}

fn menu_ctx(ctx: &Ctx) -> MenuCtx<'_> {
    let pushname = if ctx.m.push_name.is_empty() {
        "Kawan"
    } else {
        &ctx.m.push_name
    };
    let owner_number = ctx.state.config.owner.first().map(|s| s.as_str());
    MenuCtx {
        pushname,
        role: if ctx.is_owner { "Owner" } else if ctx.is_prem { "Premium" } else { "User" },
        tag: owner_tag(owner_number),
    }
}

/// Dashboard tombol interaktif: header gambar Saber + judul,
/// tombol ≈ MENU / 👑 OWNER (single_select) + ⚡ PING (quick_reply).
fn menu_message(
    ctx: &Ctx,
    pushname: &str,
    owner_tag: &str,
    image: Option<wa::message::ImageMessage>,
) -> wa::Message {
    let mut header = im::Header::default();
    header.title = Some("🚀 ASUMA MULTI DEVICE".to_string());
    header.subtitle = Some("Dashboard Center".to_string());
    header.has_media_attachment = Some(image.is_some());
    if let Some(img) = image {
        header.media = Some(im::header::Media::ImageMessage(Box::new(img)));
    }

    let mut body = im::Body::default();
    body.text = Some(format!(
        "Halo *{pushname}*!\n👑 *Owner:* {owner_tag}\n✨ Silakan pilih kategori menu di bawah ini."
    ));

    let mut footer = im::Footer::default();
    footer.text = Some("Asuma".to_string());

    // WhatsApp memotong daftar single_select yang terlalu panjang, jadi
    // kategori owner dipisah ke tombol sendiri agar tidak hilang.
    let mut menu_button = im::native_flow_message::NativeFlowButton::default();
    menu_button.name = Some("single_select".to_string());
    menu_button.button_params_json = Some(single_select_params("≈ MENU", categories(false)));

    let mut owner_button = im::native_flow_message::NativeFlowButton::default();
    owner_button.name = Some("single_select".to_string());
    owner_button.button_params_json = Some(single_select_params(
        "👑 OWNER",
        vec![
            ("owner", "👑 OWNER", OWNER),
            ("plugin", "🧩 OWNER — PLUGIN & CASE", OWNER_PLUGIN),
            ("jadibot", "🤖 OWNER — JADIBOT", OWNER_JADIBOT),
        ],
    ));

    let mut ping_button = im::native_flow_message::NativeFlowButton::default();
    ping_button.name = Some("quick_reply".to_string());
    ping_button.button_params_json = Some(
        serde_json::json!({ "display_text": "⚡ PING", "id": ".ping" }).to_string(),
    );

    let mut native_flow = im::NativeFlowMessage::default();
    native_flow.buttons = vec![menu_button, owner_button, ping_button];
    native_flow.message_version = Some(1);

    let mut interactive = wa::message::InteractiveMessage::default();
    interactive.header = MessageField::some(header);
    interactive.body = MessageField::some(body);
    interactive.footer = MessageField::some(footer);
    interactive.context_info = MessageField::some(ctx.m.quote_context());
    interactive.interactive_message =
        Some(im::InteractiveMessage::NativeFlowMessage(Box::new(native_flow)));

    let mut msg = wa::Message::default();
    msg.interactive_message = MessageField::some(interactive);
    msg
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let mc = menu_ctx(ctx);
    let text = menu_text(mc.pushname, mc.role, ctx.is_owner, &mc.tag, &crate::lib::limit::menu_label(ctx));
    // .menu text/teks: daftar teks saja (WA Web tidak bisa dashboard).
    if matches!(ctx.text.trim().to_lowercase().as_str(), "text" | "teks" | "all") {
        return send_menu_text(ctx, text).await;
    }
    // Menu biasa: teks daftar dulu (kebaca di semua klien),
    // lalu dashboard tombolnya.
    send_menu_text(ctx, text).await?;
    let image = menu_image(ctx).await;
    match ctx
        .m
        .ctx
        .send_message(menu_message(ctx, mc.pushname, &mc.tag, image))
        .await
    {
        Ok(_) => Ok(()),
        Err(e) => {
            // Menu teks sudah terkirim, dashboard gagal tidak masalah.
            eprintln!("menu interaktif gagal: {e}");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_text_rapi() {
        let tag = owner_tag(Some("6281234567890"));
        let text = menu_text("Renzy", "Owner", true, &tag, "∞");
        assert!(text.starts_with("Selamat "));
        assert!(text.contains("✦, Renzy"));
        assert!(text.contains("───[ PROFILE ]───"));
        assert!(text.contains("◇ Username : Renzy"));
        assert!(text.contains("◇ Status : Owner"));
        assert!(text.contains("◇ Limit : ∞"));
        assert!(text.contains("───[ SYSTEM ]───"));
        assert!(text.contains("◇ Bot Name : ASUMA MD"));
        assert!(text.contains("◇ Owner : @6281234567890"));
        assert!(text.contains("◇ Version : v1.0.0 Rust"));
        assert!(text.contains(&format!("◇ Total Feature : {}", total_feature(true))));
        assert!(text.contains(" WIB"));
        assert!(text.contains("◇ Active since : "));
        assert!(text.contains("◇ Base : whatsapp-rust"));
        assert!(text.contains("whatsapp.com/channel/0029VbEOVHl4Y9lwrm6tvD2T"));
        assert!(text.contains("github.com/renzydafirenze-gif/asuma-bot-rust"));
        assert!(text.contains("✦ DAFTAR MENU ✦"));
        // Semua perintah tampil, termasuk .ssweb/.scrape hasil porting scrape.
        for (_, _, rows) in categories(true) {
            for (_, label, _) in rows {
                assert!(text.contains(label), "perintah hilang: {label}");
            }
        }
        assert!(text.contains(".ssweb [phone|tablet|all] <url>"));
        assert!(text.contains(".scrape <url>"));
        // Tidak ada menucat/allmenu.
        assert!(!text.contains(".menucat"));
        assert!(!text.contains(".allmenu"));
        // Shell nempel di kategori OWNER, bukan nyasar di akhir menu.
        let shell = text.find("$ <perintah>").unwrap();
        let plugin = text.find("PLUGIN & CASE").unwrap();
        assert!(shell < plugin);
        assert!(text.ends_with("Enjoy the bot's features"));

        let user = menu_text("Tamu", "User", false, &owner_tag(None), "50/50");
        assert!(user.contains("◇ Status : User"));
        assert!(user.contains("@renzydafirenze"));
        // Kategori owner tidak bocor ke user.
        assert!(!user.contains("👑 OWNER"));
        assert!(!user.contains("$ <perintah>"));
        assert!(!user.contains(".ban @user"));
    }

    #[test]
    fn dashboard_tombol() {
        let params = single_select_params("≈ MENU", categories(false));
        let v: serde_json::Value = serde_json::from_str(&params).unwrap();
        assert_eq!(v["title"], "≈ MENU");
        let sections = v["sections"].as_array().unwrap();
        assert_eq!(sections.len(), categories(false).len());
        // Baris pertama id-nya perintah yang bisa dijalankan.
        assert_eq!(sections[0]["rows"][0]["id"], ".menu");
        let all_ids: Vec<&str> = sections
            .iter()
            .flat_map(|s| s["rows"].as_array().unwrap())
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert!(all_ids.contains(&".ssweb"));
        assert!(all_ids.contains(&".scrape"));
        assert!(!all_ids.contains(&".ban"));
    }

    #[test]
    fn greeting_jam() {
        assert_eq!(greeting(5), "Pagi");
        assert_eq!(greeting(12), "Siang");
        assert_eq!(greeting(16), "Sore");
        assert_eq!(greeting(20), "Malam");
        assert_eq!(greeting(0), "Malam");
    }
}
