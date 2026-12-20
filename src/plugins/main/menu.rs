//! Menu dashboard interaktif: header gambar + judul, dua tombol
//! (native-flow `single_select` "≈ MENU" berisi semua kategori perintah,
//! dan `quick_reply` "⚡ PING" id ".ping").
//!
//! Gambar header dari env MENU_IMAGE (default "menu.jpg" di working dir,
//! /app/menu.jpg di Docker); bila file tidak ada/upload gagal, menu tetap
//! dikirim tanpa gambar. Hasil upload di-cache di memori.
//! Mengetuk baris/tombol mengirim id (teks perintah) sebagai
//! interactive_response_message, diekstrak jadi body oleh
//! src/core/serialize.rs sehingga perintahnya langsung jalan.
//! Bila kirim interaktif gagal, fallback ke menu teks biasa.

use std::sync::OnceLock;

use tokio::sync::Mutex;
use whatsapp_rust::upload::{UploadOptions, UploadResponse};
use whatsapp_rust::wacore::download::MediaType;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use wa::message::interactive_message as im;

use crate::lib::handle::Ctx;

/// (perintah yang dijalankan saat baris diketuk, judul baris, deskripsi)
type Row = (&'static str, &'static str, &'static str);
/// (judul kategori, baris-barisnya)
type Category = (&'static str, &'static [Row]);

const GENERAL: &[Row] = &[
    (".menu", ".menu", "Menu ini (alias: .help)"),
    (".ping", ".ping", "Cek kecepatan bot"),
    (".info", ".info", "Info bot (alias: .botinfo)"),
    (".status", ".status", "Status bot (alias: .botstatus)"),
];

const MEDIA: &[Row] = &[
    (".sticker", ".sticker", "Gambar/video jadi stiker (alias: .s)"),
    (".toimg", ".toimg", "Reply stiker jadi gambar"),
    (".tomp4", ".tomp4", "Reply stiker animasi jadi video"),
    (".brat", ".brat <teks>", "Stiker brat dari teks (alias: .bratt)"),
    (".iqc", ".iqc <teks>", "Stiker quote ala chat iPhone"),
    (".toaudio", ".toaudio", "Reply video jadi audio (alias: .tomp3)"),
    (".readvo", ".readvo", "Reply pesan sekali lihat untuk membukanya"),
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
    (".cuaca", ".cuaca <kota>", "Info cuaca kota"),
    (".sholat", ".sholat <kota>", "Jadwal sholat kota"),
    (".wiki", ".wiki <topik>", "Ringkasan Wikipedia Indonesia"),
    (".translate", ".translate <kode> <teks>", "Terjemahkan teks (alias: .tr)"),
    (".afk", ".afk <alasan>", "Tandai diri sedang AFK"),
    (".remind", ".remind <menit> <teks>", "Pengingat dalam sekian menit"),
    (".family100", ".family100", "Game tebak jawaban Family 100"),
];

const GROUP: &[Row] = &[
    (
        ".hidetag",
        ".hidetag <teks>",
        "Tag semua anggota grup (alias: .tagall)",
    ),
    (".antilink", ".antilink on/off", "Hapus link grup dari non-admin"),
    (".welcome", ".welcome on/off", "Sambutan anggota masuk/keluar"),
    (".antidelete", ".antidelete on/off", "Posting ulang pesan yang dihapus"),
    (".kick", ".kick @user", "Keluarkan anggota (admin)"),
    (".promote", ".promote @user", "Jadikan admin (admin)"),
    (".demote", ".demote @user", "Turunkan admin (admin)"),
    (".add", ".add <nomor>", "Tambah anggota (admin)"),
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
    (".pin", ".pin <kata kunci>", "Cari gambar Pinterest"),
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

const OWNER_JADIBOT: &[Row] = &[
    (".jadibot", ".jadibot <nomor>", "Jadi bot sementara"),
    (".stopjadibot", ".stopjadibot", "Hentikan jadibot"),
    (".listjadibot", ".listjadibot", "Daftar jadibot aktif"),
];

fn categories(is_owner: bool) -> Vec<Category> {
    let mut cats: Vec<Category> = vec![
        ("🎮 GENERAL", GENERAL),
        ("🖼️ MEDIA & STIKER", MEDIA),
        ("⬇️ DOWNLOADER", DOWNLOADER),
        ("🛠️ TOOLS", TOOLS),
        ("👥 GROUP", GROUP),
        ("🎲 FUN & PRIMBON", FUN),
        ("🕌 RELIGI & INFO", RELIGI_INFO),
        ("👤 USER", USER),
        ("⚔️ RPG", RPG),
    ];
    if is_owner {
        cats.push(("👑 OWNER", OWNER));
        cats.push(("🧩 OWNER — PLUGIN & CASE", OWNER_PLUGIN));
        cats.push(("🤖 OWNER — JADIBOT", OWNER_JADIBOT));
    }
    cats
}

/// Tag owner untuk ditampilkan: @<nomor owner pertama dari config>
/// agar bisa di-mention beneran di WhatsApp; fallback username bila
/// belum ada owner terkonfigurasi.
fn owner_tag(owner_number: Option<&str>) -> String {
    match owner_number {
        Some(n) if !n.is_empty() => format!("@{n}"),
        _ => "@renzydafirenze".to_string(),
    }
}

fn menu_text(pushname: &str, role: &str, is_owner: bool, owner_tag: &str) -> String {
    let mut text = format!(
        "╭━━━『 🚀 *ASUMA MULTI DEVICE* 』━━━╮\n\
         ┃ 👋 Halo, *{pushname}*!\n\
         ┃ 🤖 *Bot:* Asuma Base v1.0.0 🦀\n\
         ┃ 👑 *Owner:* {owner_tag}\n\
         ┃ 🎖️ *Role:* {role}\n\
         ╰━━━━━━━━━━━━━━━━━━━━━━╯"
    );
    for (title, rows) in categories(is_owner) {
        text += &format!("\n\n╭─『 *{title}* 』");
        for (_, label, desc) in rows {
            // Teks menu dibuat pendek: alias hanya tampil di tombol list.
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
    text += "\n\n╭━━━『 ✨ *INFO* 』━━━╮\n\
             ┃ 📢 *Channel:* whatsapp.com/channel/0029VbEOVHl4Y9lwrm6tvD2T\n\
             ┃ 🌐 *Script:* github.com/renzydafirenze-gif/asuma-bot-rust\n\
             ┃ 👑 *Owner:* {owner_tag}\n\
             ╰━━━━━━━━━━━━━━━━━━━━━━╯\n\
             _Ketik perintahnya langsung, atau tap tombol dashboard di bawah_ 👇";
    text
}

/// button_params_json untuk native-flow `single_select`.
fn single_select_params(title: &str, cats: Vec<Category>) -> String {
    let sections: Vec<serde_json::Value> = cats
        .into_iter()
        .map(|(title, rows)| {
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
        // File menu.jpg bila ada; kalau tidak, gambar bawaan ter-embed.
        let file_bytes = tokio::fs::read(&path).await.ok();
        match Some(file_bytes.unwrap_or_else(super::menu_image::menu_image_bytes)) {
            Some(bytes) if !bytes.is_empty() => {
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
            _ => eprintln!("gambar menu ({path}) tidak terbaca dan bawaan kosong"),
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

fn menu_message(ctx: &Ctx, body_text: &str, image: Option<wa::message::ImageMessage>, owner_tag: &str, mentions: Vec<String>) -> wa::Message {
    let mut header = im::Header::default();
    header.title = Some("🚀 ASUMA MULTI DEVICE".to_string());
    header.subtitle = Some("Dashboard Center".to_string());
    header.has_media_attachment = Some(image.is_some());
    if let Some(img) = image {
        header.media = Some(im::header::Media::ImageMessage(Box::new(img)));
    }

    let mut body = im::Body::default();
    body.text = Some(body_text.to_string());

    let mut footer = im::Footer::default();
    footer.text = Some(format!("Asuma • Owner {owner_tag}"));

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
            ("👑 OWNER", OWNER),
            ("🧩 OWNER — PLUGIN & CASE", OWNER_PLUGIN),
            ("🤖 OWNER — JADIBOT", OWNER_JADIBOT),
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
    let mut context = ctx.m.ctx.build_quote_context();
    context.mentioned_jid = mentions;
    interactive.context_info = MessageField::some(context);
    interactive.interactive_message =
        Some(im::InteractiveMessage::NativeFlowMessage(Box::new(native_flow)));

    let mut msg = wa::Message::default();
    msg.interactive_message = MessageField::some(interactive);
    msg
}

/// Kirim menu teks sebagai reply yang men-tag owner (mentioned_jid),
/// supaya @<nomor> di teks jadi mention WhatsApp beneran.
async fn send_menu_text(ctx: &Ctx, text: String, mentions: Vec<String>) -> anyhow::Result<()> {
    let mut context = ctx.m.ctx.build_quote_context();
    context.mentioned_jid = mentions;
    let mut ext = wa::message::ExtendedTextMessage::default();
    ext.text = Some(text);
    ext.context_info = MessageField::some(context);
    let mut msg = wa::Message::default();
    msg.extended_text_message = MessageField::some(ext);
    ctx.m.ctx.send_message(msg).await?;
    Ok(())
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let pushname = if ctx.m.push_name.is_empty() {
        "Kawan"
    } else {
        &ctx.m.push_name
    };
    // Owner ditampilkan sebagai tag nomor (owner pertama di config)
    // dan di-mention beneran lewat mentioned_jid.
    let owner_number = ctx.state.config.owner.first().map(|s| s.as_str());
    let tag = owner_tag(owner_number);
    let mentions: Vec<String> = owner_number
        .filter(|n| !n.is_empty())
        .map(|n| vec![format!("{n}@s.whatsapp.net")])
        .unwrap_or_default();
    // WA Web tidak merender tombol native-flow ("pesan ini tidak
    // didukung"), jadi .menu text/all mengirim daftar teks biasa.
    if matches!(ctx.text.trim().to_lowercase().as_str(), "text" | "teks" | "all") {
        let role = if ctx.is_owner { "Owner" } else { "User" };
        let text = menu_text(pushname, role, ctx.is_owner, &tag);
        return send_menu_text(ctx, text, mentions).await;
    }
    // WA Web tidak bisa merender dashboard, jadi menu teks dikirim
    // dulu (kebaca di semua klien), lalu dashboard tombolnya.
    let role = if ctx.is_owner { "Owner" } else { "User" };
    let text = menu_text(pushname, role, ctx.is_owner, &tag);
    send_menu_text(ctx, text, mentions.clone()).await?;
    let body_text = format!(
        "👋 Halo *{pushname}*!\n👑 *Owner:* {tag}\n✨ Silakan pilih kategori menu di bawah ini."
    );
    let image = menu_image(ctx).await;

    match ctx
        .m
        .ctx
        .send_message(menu_message(ctx, &body_text, image, &tag, mentions))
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
        let owner = menu_text("Renzy", "Owner", true, &owner_tag(Some("6281234567890")));
        assert!(owner.contains("ASUMA MULTI DEVICE"));
        assert!(owner.contains("👋 Halo, *Renzy*!"));
        assert!(owner.contains("👑 *Owner:* @6281234567890"));
        assert!(owner.contains("🎖️ *Role:* Owner"));
        // Semua perintah tampil, tidak ada yang hilang.
        for (_, rows) in categories(true) {
            for (_, label, _) in rows {
                assert!(owner.contains(label), "perintah hilang: {label}");
            }
        }
        // Shell nempel di kategori OWNER, bukan nyasar di akhir menu.
        let shell = owner.find("$ <perintah>").unwrap();
        let plugin = owner.find("PLUGIN & CASE").unwrap();
        assert!(shell < plugin);
        // Label yang butuh argumen menampilkannya.
        assert!(owner.contains(".setpref <prefix>"));
        assert!(owner.contains(".backup <jenis>"));

        let user = menu_text("Tamu", "User", false, &owner_tag(None));
        assert!(user.contains("🎖️ *Role:* User"));
        assert!(user.contains("@renzydafirenze"));
        assert!(!user.contains("👑 OWNER"));
        assert!(!user.contains("$ <perintah>"));
        for (_, rows) in categories(false) {
            for (_, label, _) in rows {
                assert!(user.contains(label), "perintah hilang: {label}");
            }
        }
    }
}
