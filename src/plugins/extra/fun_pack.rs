//! Paket plugin fun/cek/primbon offline (tanpa jaringan, tanpa state, tanpa koin/db).
//!
//! Port dari wa-bot-rust-src `plugins/{fun,cek,primbon,fun_manual}.rs`:
//! - `FUN_SPECS` (12) dan `CEK_SPECS` (43) disalin apa adanya (data template).
//! - `cekjodoh` dari cek.rs ikut dibawa.
//! - Primbon di sumber memanggil api.siputzx.my.id; di sini kedelapan perintahnya
//!   (artinama, zodiak, kecocokannamapasangan, nomerhoki, ramalanjodoh,
//!   sifatusahabisnis, tafsirmimpi, potensipenyakit) diimplementasikan ulang
//!   secara lokal/deterministik (hash nama/tanggal + tabel data), jadi hasilnya
//!   hiburan semata dan tidak sama persis dengan data API.
//! - fun_manual: mimpi/soulmatch/suit/tebakangka tanpa taruhan koin, tanpa db,
//!   tanpa timer; sulap (kick trick) sengaja tidak dibawa.
//! - cekmesum/ceksexy dipertahankan: isinya hanya candaan persentase ringan
//!   seperti di sumber, tidak eksplisit.
//!
//! Cara pasang (di luar file ini): daftarkan `pub mod fun_pack;` lalu panggil
//! `fun_pack::run(ctx).await?` dari dispatch; `COMMANDS` berisi semua
//! nama+alias yang ditangani.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::lib::handle::Ctx;

/// Semua nama perintah + alias yang ditangani `run` (tanpa duplikat;
/// alias "umur" milik ceksisaumur dan cekumur, yang pertama yang menang).
pub const COMMANDS: &[&str] = &[
    "akankah",
    "akan",
    "will",
    "apakah",
    "apa",
    "bagaimana",
    "gimana",
    "how",
    "berapa",
    "howmuch",
    "howmany",
    "bisakah",
    "bisa",
    "coba",
    "try",
    "dimana",
    "where",
    "mana",
    "haruskah",
    "harus",
    "should",
    "kapan",
    "when",
    "mengapa",
    "kenapa",
    "why",
    "motivasiv2",
    "quotesv2",
    "katabijak2",
    "inspirasi",
    "rate",
    "nilai",
    "rating",
    "cekbaik",
    "baik",
    "kind",
    "cekberat",
    "berat",
    "weight",
    "cekbucin",
    "bucin",
    "cekcantik",
    "cantik",
    "beautiful",
    "cekcreative",
    "creative",
    "kreatif",
    "cekcupu",
    "cupu",
    "noob",
    "cekgabut",
    "gabut",
    "bored",
    "cekgacha",
    "gacha",
    "luck",
    "cekgamer",
    "gamer",
    "pro",
    "cekganteng",
    "ganteng",
    "handsome",
    "cekgila",
    "gila",
    "crazy",
    "cekhoki",
    "hoki",
    "lucky",
    "cekimut",
    "imut",
    "cute",
    "cekintrovert",
    "introvert",
    "cekjahat",
    "jahat",
    "evil",
    "cekjomblo",
    "jomblo",
    "single",
    "cekkarma",
    "karma",
    "cekkaya",
    "kaya",
    "rich",
    "cekkece",
    "kece",
    "cool",
    "cekkepribadian",
    "kepribadian",
    "personality",
    "cekkpopers",
    "kpopers",
    "kpop",
    "ceklapar",
    "lapar",
    "hungry",
    "cekmalas",
    "malas",
    "lazy",
    "cekmesum",
    "mesum",
    "cekngantuk",
    "ngantuk",
    "sleepy",
    "cekotaku",
    "otaku",
    "cekoverpower",
    "overpower",
    "op",
    "cekpelit",
    "pelit",
    "kikir",
    "cekpintar",
    "pintar",
    "iq",
    "smart",
    "cekprocastinator",
    "procrastinator",
    "nunda",
    "cekpsikopat",
    "psikopat",
    "psycho",
    "cekrezeki",
    "rezeki",
    "fortune",
    "ceksabar",
    "sabar",
    "patience",
    "ceksetia",
    "setia",
    "loyal",
    "ceksexy",
    "sexy",
    "hot",
    "ceksial",
    "sial",
    "apes",
    "ceksisaumur",
    "sisaumur",
    "umur",
    "ceksocmed",
    "sosmed",
    "medsos",
    "cektinggi",
    "tinggi",
    "tall",
    "cektsundere",
    "tsundere",
    "cekumur",
    "age",
    "cekwibu",
    "wibu",
    "weeb",
    "cekyandere",
    "yandere",
    "cekjodoh",
    "jodoh",
    "match",
    "artinama",
    "namameaning",
    "artinamaku",
    "zodiak",
    "horoscope",
    "ramalan",
    "kecocokannamapasangan",
    "nomerhoki",
    "ramalanjodoh",
    "sifatusahabisnis",
    "tafsirmimpi",
    "potensipenyakit",
    "mimpi",
    "dream",
    "dreamworld",
    "soulmatch",
    "suit",
    "rps",
    "batuguntingkertas",
    "janken",
    "tebakangka",
    "guessnum",
    "angkahoki",
];

// ---------------------------------------------------------------------------
// RNG kecil (xorshift64*) pengganti crate rand yang tidak ada di asuma.
// ---------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next_u64() % n
        }
    }

    /// Inklusif kedua ujung, seperti `random_range(min..=max)` di sumber.
    fn range(&mut self, min: u32, max: u32) -> u32 {
        min + self.below(u64::from(max - min) + 1) as u32
    }

    fn pick<'a>(&mut self, arr: &'a [&'a str]) -> &'a str {
        arr[self.below(arr.len() as u64) as usize]
    }

    /// Ambil `count` elemen unik acak (pengganti pick_multi + shuffle sumber).
    fn pick_multi<'a>(&mut self, arr: &'a [&'a str], count: usize) -> Vec<&'a str> {
        let mut shuffled: Vec<&str> = arr.to_vec();
        for i in (1..shuffled.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            shuffled.swap(i, j);
        }
        shuffled.truncate(count);
        shuffled
    }
}

fn rng() -> Rng {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let tick = COUNTER
        .fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed)
        .wrapping_mul(0xBF58_476D_1CE4_E5B9);
    Rng((nanos ^ tick) | 1)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Hash FNV-1a untuk hasil deterministik dari nama/tanggal (primbon offline).
fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.to_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Pick deterministik: seed sama -> hasil sama (gaya `pick(arr, seed)` sumber).
fn pick_seeded<'a>(arr: &'a [&'a str], seed: u64) -> &'a str {
    arr[(seed as usize) % arr.len()]
}

/// Pick deterministik dari hash + salt, supaya field berbeda tidak seragam.
fn pick_hash<'a>(arr: &'a [&'a str], seed: u64, salt: u64) -> &'a str {
    pick_seeded(arr, seed.wrapping_add(salt.wrapping_mul(0x9E37_79B9)))
}

fn prefix(ctx: &Ctx) -> &str {
    if ctx.used_prefix.is_empty() {
        "."
    } else {
        &ctx.used_prefix
    }
}

/// Nomor polos dari JID ("62812:3@s.whatsapp.net" -> "62812").
fn jid_number(jid: &str) -> &str {
    let user = jid.split('@').next().unwrap_or(jid);
    user.split(':').next().unwrap_or(user)
}

/// Target perintah cek: mention pertama, else nama di teks, else pengirim.
/// Return (label tanpa "@", is_self). Di sumber target hanya mention/sender
/// dan teks nama diabaikan; di sini teks dipakai sebagai nama target supaya
/// `.cekbaik Budi` berperilaku seperti usage-nya.
fn target(ctx: &Ctx) -> (String, bool) {
    if let Some(mentioned) = ctx.m.mentioned_jid.first() {
        let number = jid_number(mentioned).to_owned();
        let is_self = !ctx.m.sender_number.is_empty() && number == ctx.m.sender_number;
        return (number, is_self);
    }
    let text = ctx.text.trim().trim_start_matches('@').trim();
    if !text.is_empty() {
        return (text.to_owned(), false);
    }
    let label = if !ctx.m.sender_number.is_empty() {
        ctx.m.sender_number.clone()
    } else if !ctx.m.push_name.is_empty() {
        ctx.m.push_name.clone()
    } else {
        "kamu".to_owned()
    };
    (label, true)
}

// ---------------------------------------------------------------------------
// fun.rs: 12 perintah template tanya-jawab.
// ---------------------------------------------------------------------------

#[allow(dead_code)]
pub struct Spec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub description: &'static str,
    pub usage: &'static str,
    pub example: &'static str,
    /// Balasan saat input kosong; "" berarti plugin tidak butuh input.
    pub ask: &'static str,
    /// Template balasan dengan {q} = body tanpa prefix, {a} = answers[i], {b} = extras[i].
    pub tpl: &'static str,
    pub answers: &'static [&'static str],
    pub extras: &'static [&'static str],
}

impl Spec {
    pub fn render(&self, q: &str, i: usize) -> String {
        self.tpl
            .replace("{a}", self.answers[i])
            .replace("{b}", self.extras.get(i).copied().unwrap_or(""))
            .replace("{q}", q)
    }
}

pub static FUN_SPECS: &[Spec] = &[
    Spec {
        name: "akankah",
        aliases: &["akan", "will"],
        description: "Tanya bot akankah sesuatu terjadi",
        usage: ".akankah <pertanyaan>",
        example: ".akankah aku sukses?",
        ask: "🔮 *ᴀᴋᴀɴᴋᴀʜ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .akankah aku sukses?",
        tpl: "{q}?\n*{a}*",
        answers: &["Ya, pasti akan terjadi!", "Tidak, sepertinya tidak akan.", "Mungkin akan, mungkin tidak.", "InsyaAllah akan terjadi!", "Hmm, sulit diprediksi.", "Pasti! Yakin saja!", "Kayaknya nggak deh.", "Akan terjadi kalau kamu mau berusaha.", "Suatu saat nanti, pasti.", "Nggak akan, maaf.", "Tentu akan! Tunggu saja!", "Hmm, aku ragu.", "Akan! Percaya sama proses!", "Kemungkinannya kecil.", "Pasti akan, aku yakin!", "Nggak akan, cari yang lain aja.", "Akan, tapi butuh waktu.", "InsyaAllah!", "Kalau jodoh, pasti akan.", "Akan terjadi di saat yang tepat!"],
        extras: &[],
    },
    Spec {
        name: "apakah",
        aliases: &["apa"],
        description: "Tanya bot apakah sesuatu",
        usage: ".apakah <pertanyaan>",
        example: ".apakah aku bisa kaya?",
        ask: "❓ *ᴀᴘᴀᴋᴀʜ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .apakah aku bisa jadi kaya?",
        tpl: "{q}?\n*{a}*",
        answers: &["Ya, tentu saja!", "Tidak, sepertinya tidak.", "Mungkin saja, coba lagi nanti.", "Hmm... aku rasa iya.", "Aku ragu, tapi bisa jadi.", "Pasti! 100%!", "Tidak mungkin.", "Bisa jadi, siapa yang tau?", "Menurutku sih iya.", "Wah, kayaknya nggak deh.", "Tentu, kenapa tidak?", "Aku nggak tau, coba tanya yang lain.", "Ya ampun, pasti lah!", "Hmm... sepertinya tidak.", "Aku yakin iya!", "Nggak mungkin banget.", "Mungkin, tapi jangan berharap terlalu tinggi.", "Iya dong!", "Nggak, maaf ya.", "Bisa! Semangat!"],
        extras: &[],
    },
    Spec {
        name: "bagaimana",
        aliases: &["gimana", "how"],
        description: "Tanya bot bagaimana sesuatu",
        usage: ".bagaimana <pertanyaan>",
        example: ".bagaimana cara jadi sukses?",
        ask: "📋 *ʙᴀɢᴀɪᴍᴀɴᴀ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .bagaimana cara jadi sukses?",
        tpl: "{q}?\n*{a}*",
        answers: &["Caranya gampang, ya tinggal dilakuin aja!", "Hmm, susah dijelasin sih. Coba aja dulu!", "Dengan usaha dan doa pastinya.", "Ya begitulah caranya.", "Aku kurang tau sih, coba cari referensi lain.", "Pelan-pelan aja, nanti juga bisa.", "Dengan kerja keras dan pantang menyerah!", "Pertama, percaya sama diri sendiri dulu.", "Hmm, tiap orang beda-beda sih caranya.", "Ikutin kata hatimu aja.", "Belajar dari yang sudah berpengalaman.", "Step by step, jangan terburu-buru.", "Dengan tekad yang kuat!", "Mulai dari yang kecil dulu.", "Konsisten aja, nanti juga bisa.", "Jangan overthinking, langsung action!", "Gampang! Tinggal mulai aja!", "Caranya? Ya dicoba dulu!", "Dengan strategi yang tepat.", "Hmm, aku juga masih belajar sih."],
        extras: &[],
    },
    Spec {
        name: "berapa",
        aliases: &["howmuch", "howmany"],
        description: "Tanya bot berapa sesuatu",
        usage: ".berapa <pertanyaan>",
        example: ".berapa umur jodohku?",
        ask: "🔢 *ʙᴇʀᴀᴘᴀ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .berapa umur jodohku?",
        tpl: "{q}?\n*{a}*",
        answers: &["1", "7", "12", "21", "99", "69", "100", "50", "25", "1000", "5", "17", "88", "33", "nothing (jawabannya selalu nothing)", "Banyak banget!", "Cuma sedikit.", "Tak terhitung!", "Hmm, sekitar 10-an.", "Lebih dari yang kamu kira!", "Gak tau ah, males"],
        extras: &[],
    },
    Spec {
        name: "bisakah",
        aliases: &["bisa"],
        description: "Tanya bot bisakah sesuatu",
        usage: ".bisakah <pertanyaan>",
        example: ".bisakah aku lulus ujian?",
        ask: "💪 *ʙɪsᴀᴋᴀʜ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .bisakah aku lulus ujian?",
        tpl: "{q}?\n*{a}*",
        answers: &["Bisa banget! Percaya diri aja!", "Hmm, kayaknya susah deh.", "Tentu bisa! Semangat!", "Nggak bisa, maaf.", "Mungkin bisa, kalau usaha keras.", "Pasti bisa! Jangan menyerah!", "Agak susah sih, tapi bisa dicoba.", "Bisa kok! Yakin deh!", "Kayaknya nggak deh.", "Bisa! Ayo buktikan!", "Hmm... aku ragu.", "Bisa banget! Gas terus!", "Nggak bisa, coba yang lain.", "Bisa! Percaya sama diri sendiri!", "Susah, tapi bukan berarti nggak mungkin.", "Absolutely! Kamu pasti bisa!", "Kayaknya perlu usaha ekstra nih.", "Bisa! Jangan ragukan dirimu!", "Hmm, coba lagi nanti deh.", "Bisa! Aku percaya kamu!"],
        extras: &[],
    },
    Spec {
        name: "coba",
        aliases: &["try"],
        description: "Coba tanyakan sesuatu ke bot",
        usage: ".coba <pertanyaan>",
        example: ".coba tebak apa yang aku pikirkan",
        ask: "🎯 *ᴄᴏʙᴀ*\n\n> Masukkan sesuatu!\n\n*Contoh:*\n> .coba tebak apa yang aku pikirkan",
        tpl: "{q}?\n*{a}*",
        answers: &["Hmm, aku coba ya... Kamu lagi mikirin makanan!", "Aku tebak... Kamu lagi gabut!", "Coba ya... Kayaknya kamu lagi seneng!", "Hmm, aku rasa kamu lagi bingung.", "Aku coba nebak... Kamu lagi kangen seseorang?", "Kayaknya kamu lagi santai deh.", "Aku tebak kamu lagi scroll HP terus.", "Hmm, pasti lagi bosan ya?", "Coba ditebak... Kamu lagi pengen jalan-jalan!", "Aku rasa kamu lagi butuh hiburan.", "Hmm, kayaknya kamu lagi happy!", "Aku coba... Kamu pasti lagi penasaran!", "Tebakan aku: kamu lagi rebahan.", "Hmm, kamu mungkin lagi mikirin seseorang spesial.", "Aku coba: kamu lagi mau curhat?", "Kayaknya kamu lagi pengen main game!", "Hmm, aku tebak kamu lagi dengerin musik.", "Coba aku tebak... Kamu lagi di kamar!", "Aku rasa kamu lagi waiting for something.", "Hmm, tebakan aku: kamu butuh temen ngobrol!"],
        extras: &[],
    },
    Spec {
        name: "dimana",
        aliases: &["where", "mana"],
        description: "Tanya bot dimana sesuatu",
        usage: ".dimana <pertanyaan>",
        example: ".dimana jodohku berada?",
        ask: "📍 *ᴅɪᴍᴀɴᴀ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .dimana jodohku berada?",
        tpl: "{q}?\n*{a}*",
        answers: &["Di dekatmu!", "Jauh di sana.", "Di tempat yang tidak kamu duga.", "Di hatimu.", "Di sekitar sini.", "Hmm, coba cari di kamar.", "Di luar sana, menunggumu.", "Di tempat yang sama denganmu.", "Di suatu tempat yang indah.", "Di balik pintu.", "Di sebelah kirimu.", "Di depan matamu!", "Jauh banget, di luar negeri mungkin?", "Di tempat yang penuh kenangan.", "Di mana-mana!", "Di dunia maya.", "Di alam mimpi.", "Di tempat rahasia.", "Hmm, susah dijelaskan lokasinya.", "Di tempat yang akan membuatmu bahagia."],
        extras: &[],
    },
    Spec {
        name: "haruskah",
        aliases: &["harus", "should"],
        description: "Tanya bot haruskah sesuatu",
        usage: ".haruskah <pertanyaan>",
        example: ".haruskah aku menyatakan cinta?",
        ask: "⚖️ *ʜᴀʀᴜsᴋᴀʜ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .haruskah aku menyatakan cinta?",
        tpl: "{q}?\n*{a}*",
        answers: &["Ya, harus!", "Tidak usah.", "Hmm, terserah kamu sih.", "Harus banget! Jangan ragu!", "Nggak harus juga.", "Kalau menurutmu perlu, lakukan!", "Pikir dulu baik-baik.", "Harus! Sekarang!", "Jangan, mending tunggu dulu.", "Harus, tapi hati-hati.", "Nggak harus, tapi boleh.", "Wajib!", "Hmm, skip aja deh.", "Lakukan kalau sudah yakin.", "Harus, demi masa depanmu!", "Nggak harus, santai aja.", "Go for it!", "Jangan buru-buru, pikir lagi.", "Tentu harus!", "Lihat situasinya dulu."],
        extras: &[],
    },
    Spec {
        name: "kapan",
        aliases: &["when"],
        description: "Tanya bot kapan sesuatu",
        usage: ".kapan <pertanyaan>",
        example: ".kapan aku nikah?",
        ask: "⏰ *ᴋᴀᴘᴀɴ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .kapan aku nikah?",
        tpl: "{q}?\n*{a}*",
        answers: &["Besok mungkin?", "Tahun depan kayaknya.", "3 hari lagi!", "Hmm, masih lama sih.", "Sebentar lagi kok!", "Kalau sudah waktunya, pasti terjadi.", "Bulan depan!", "Entah kapan, yang penting sabar.", "Dalam waktu dekat!", "10 tahun lagi mungkin?", "Nggak lama lagi!", "Kalau jodoh, pasti ketemu.", "Hmm, susah diprediksi.", "Minggu depan!", "Kalau usahanya lebih keras, lebih cepat!", "Pas waktunya tepat.", "Secepatnya, tenang aja.", "Ntar kalo udah siap.", "Dalam hitungan hari!", "Saat kamu sudah siap menerimanya."],
        extras: &[],
    },
    Spec {
        name: "mengapa",
        aliases: &["kenapa", "why"],
        description: "Tanya bot mengapa sesuatu",
        usage: ".mengapa <pertanyaan>",
        example: ".mengapa langit biru?",
        ask: "🤔 *ᴍᴇɴɢᴀᴘᴀ*\n\n> Masukkan pertanyaan!\n\n*Contoh:*\n> .mengapa langit biru?",
        tpl: "{q}?\n*{a}*",
        answers: &["Karena memang sudah takdirnya begitu.", "Hmm, pertanyaan bagus! Aku juga bingung.", "Karena itulah cara kerjanya.", "Karena Tuhan berkehendak demikian.", "Aku nggak tau, cari di Google aja.", "Karena ya gitu aja.", "Mungkin karena kebetulan?", "Karena dunia memang penuh misteri.", "Hmm, sulit dijelaskan sih.", "Karena alam semesta bekerja dengan cara yang misterius.", "Aku juga penasaran, kenapa ya?", "Karena hal tersebut memang seharusnya terjadi.", "Pertanyaan yang bagus! Sayangnya aku nggak punya jawabannya.", "Karena itulah keunikan hidup.", "Karena setiap hal punya alasannya masing-masing.", "Hmm... aku butuh waktu untuk memikirkannya.", "Karena begitulah logikanya.", "Aku rasa karena memang harus begitu.", "Karena segala sesuatu saling berhubungan.", "Nah itu aku juga mikir!"],
        extras: &[],
    },
    Spec {
        name: "motivasiv2",
        aliases: &["quotesv2", "katabijak2", "inspirasi"],
        description: "Kutipan motivasi & penyemangat acak v2",
        usage: ".motivasiv2",
        example: ".motivasiv2",
        ask: "✨ *MOTIVASI HARIAN V2*\n\n_\"Orang sukses melakukan apa yang orang malas enggan lakukan hari ini.\"_",
        tpl: "✨ *MOTIVASI HARIAN V2*\n\n_\"{a}\"_",
        answers: &["Jangan menunggu waktu yang tepat untuk memulai, karena waktu tidak akan pernah benar-benar terasa tepat.", "Disiplin adalah jembatan antara tujuan dan pencapaian.", "Langkah kecil setiap hari jauh lebih baik daripada rencana besar yang tidak pernah dijalankan.", "Kegagalan bukan lawan dari kesuksesan, melainkan bagian dari proses menuju kesuksesan.", "Fokus pada progres, bukan kesempurnaan.", "Orang sukses melakukan apa yang orang malas enggan lakukan hari ini.", "Belajar dari kemarin, hidup untuk hari ini, berharap untuk besok.", "Konsistensi mengalahkan bakat ketika bakat tidak bekerja keras.", "Jangan takut berjalan lambat, takutlah jika hanya berdiri diam.", "Setiap ahli dulunya adalah seorang pemula yang tidak menyerah."],
        extras: &[],
    },
    Spec {
        name: "rate",
        aliases: &["nilai", "rating"],
        description: "Minta bot memberi rating sesuatu",
        usage: ".rate <sesuatu>",
        example: ".rate wajahku",
        ask: "⭐ *ʀᴀᴛᴇ*\n\n> Masukkan sesuatu untuk dinilai!\n\n*Contoh:*\n> .rate wajahku",
        tpl: "Rating dari aku: *{a}*\n{b}",
        answers: &["10/10", "9/10", "8/10", "7/10", "6/10", "5/10", "4/10", "3/10", "2/10", "1/10", "100/10", "11/10", "69/100", "420/10", "∞/10", "7.5/10", "8.5/10", "9.5/10", "-1/10", "???/10"],
        extras: &["Sempurna! Nggak ada duanya!", "Hampir sempurna! Keren banget!", "Bagus banget! Mantap!", "Cukup bagus, di atas rata-rata!", "Lumayan, bisa lebih baik lagi.", "Biasa aja sih, standar.", "Hmm, kurang sedikit.", "Perlu banyak perbaikan.", "Aduh, masih jauh dari bagus.", "Maaf, tapi ini parah.", "LEGEND! Beyond perfect!", "Melebihi ekspektasi!", "Nice...", "BLAZING!", "Gacor kang", "Solid! Good job!", "Impressive!", "Near perfection!", "Aku nggak tau harus ngomong apa...", "Error 404: Rating not found."],
    },
];

async fn run_fun(ctx: &Ctx, spec: &'static Spec) -> anyhow::Result<()> {
    // Logika sumber: ask non-kosong + input kosong -> balas ask.
    // (motivasiv2 ikut aturan ini: tanpa argumen balas kutipan tetapnya,
    // dengan argumen apa pun baru acak — persis perilaku sumber.)
    if !spec.ask.is_empty() && ctx.text.trim().is_empty() {
        ctx.reply(spec.ask).await?;
        return Ok(());
    }
    // {q} = body tanpa prefix, mis. "akankah aku sukses?" (termasuk nama perintah).
    let body = ctx.m.body.trim();
    let q = body
        .strip_prefix(ctx.used_prefix.as_str())
        .unwrap_or(body)
        .trim_start()
        .to_owned();
    let q = if q.is_empty() {
        format!("{} {}", ctx.command, ctx.text.trim())
            .trim()
            .to_owned()
    } else {
        q
    };
    let i = rng().below(spec.answers.len() as u64) as usize;
    ctx.reply(spec.render(&q, i)).await
}

// ---------------------------------------------------------------------------
// cek.rs: 43 perintah template persentase/persona + cekjodoh manual.
// ---------------------------------------------------------------------------

#[allow(dead_code)]
pub struct CheckSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub description: &'static str,
    pub usage: &'static str,
    pub example: &'static str,
    pub roll: Roll,
    pub self_tpl: &'static str,
    pub other_tpl: &'static str,
    /// (nilai minimum, desc) berurutan naik; desc terakhir yang min-nya <= nilai dipakai.
    pub buckets: &'static [(u32, &'static str)],
}

pub enum Roll {
    Int {
        min: u32,
        max: u32,
        unit: &'static str,
    },
    SisaUmur,
    Persona(&'static [(&'static str, &'static str)]),
}

impl CheckSpec {
    fn roll(&self, rng: &mut Rng) -> (u32, [u32; 2]) {
        match self.roll {
            Roll::Int { min, max, .. } => (rng.range(min, max), [0, 0]),
            Roll::SisaUmur => (rng.range(20, 99), [rng.range(0, 11), rng.range(0, 29)]),
            Roll::Persona(list) => (rng.below(list.len() as u64) as u32, [0, 0]),
        }
    }

    fn bucket_desc(&self, key: u32) -> &'static str {
        self.buckets
            .iter()
            .rev()
            .find(|(min, _)| key >= *min)
            .map(|(_, desc)| *desc)
            .unwrap_or("")
    }

    /// key = nilai roll (atau tahun untuk sisa umur, indeks untuk persona).
    pub fn reply_for(&self, key: u32, extra: [u32; 2], n: &str, is_self: bool) -> String {
        let (value, desc) = match self.roll {
            Roll::Int { unit, .. } => (format!("{key}{unit}"), self.bucket_desc(key)),
            Roll::SisaUmur => (
                format!("{key} Tahun {} Bulan {} Hari", extra[0], extra[1]),
                self.bucket_desc(key),
            ),
            Roll::Persona(list) => {
                let (label, desc) = list[key as usize];
                (label.to_string(), desc)
            }
        };
        let tpl = if is_self { self.self_tpl } else { self.other_tpl };
        tpl.replace("{n}", n)
            .replace("{v}", &value)
            .replace("{d}", desc)
    }
}

pub static CEK_SPECS: &[CheckSpec] = &[
    CheckSpec {
        name: "cekbaik",
        aliases: &["baik", "kind"],
        description: "Cek seberapa baik kamu",
        usage: ".cekbaik <nama>",
        example: ".cekbaik Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kebaikan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kebaikan @{n} yak? \n    \nTingkat kebaikan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Hmm, perlu introspeksi ?? 🤔"), (30, "Sedikit baik 🙂"), (50, "Lumayan baik 😊"), (70, "Baik hati dan tidak sombong! 💝"), (90, "Mantappp! kamu adalah orang paling Baik di dunia ini! 😇✨")],
    },
    CheckSpec {
        name: "cekberat",
        aliases: &["berat", "weight"],
        description: "Cek berat badan random",
        usage: ".cekberat <nama>",
        example: ".cekberat Budi",
        roll: Roll::Int { min: 40, max: 99, unit: " kg" },
        self_tpl: "Hai @{n}\n    \nBerat badan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek berat badan @{n} yak? \n    \nBerat badan dia sebesar *{v}*\n```{d}```",
        buckets: &[(40, "Kurus banget, makan yang banyak! 🍔"), (45, "Langsing nih~ 🌸"), (55, "Ideal banget! 👍"), (70, "Berisi dan sehat! 😊"), (90, "Big boy/girl! 💪")],
    },
    CheckSpec {
        name: "cekbucin",
        aliases: &["bucin"],
        description: "Cek seberapa bucin kamu",
        usage: ".cekbucin <nama>",
        example: ".cekbucin Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kebucinan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kebucinan @{n} yak? \n    \nTingkat kebucinan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Santai aja, gak bucin 😎"), (30, "Sedikit bucin 😊"), (50, "Lumayan bucin 💕"), (70, "Bucin parah nih~ 🥺"), (90, "BUCIN AKUT! Udah gabisa diselamatkan 😭💔")],
    },
    CheckSpec {
        name: "cekcantik",
        aliases: &["cantik", "beautiful"],
        description: "Cek seberapa cantik kamu",
        usage: ".cekcantik <nama>",
        example: ".cekcantik Ani",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kecantikan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kecantikan @{n} yak? \n    \nTingkat kecantikan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Tetep cantik kok! 💖"), (30, "Lumayan cantik 😊"), (50, "Manis dan cantik~ 🌸"), (70, "Cantik banget! 💕"), (90, "Cantik banget kayak bidadari! 👸✨")],
    },
    CheckSpec {
        name: "cekcreative",
        aliases: &["creative", "kreatif"],
        description: "Cek tingkat kreativitas kamu",
        usage: ".cekcreative <nama>",
        example: ".cekcreative Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kecreativean kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kecreativean @{n} yak? \n    \nTingkat kecreativean dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Kurang imajinasi nih 😅"), (30, "Biasa aja sih 🤔"), (50, "Cukup kreatif 😊"), (70, "Imajinatif banget! 💡"), (90, "SUPER KREATIF! Artis sejati! 🎨✨")],
    },
    CheckSpec {
        name: "cekcupu",
        aliases: &["cupu", "noob"],
        description: "Cek tingkat kecupuan kamu",
        usage: ".cekcupu <nama>",
        example: ".cekcupu Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kecupuan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kecupuan @{n} yak? \n    \nTingkat kecupuan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "PRO PLAYER! GG! 🏆"), (30, "Cukup jago! 💪"), (50, "Biasa aja lah 🤔"), (70, "Masih newbie nih~ 😅"), (90, "CUPU PARAH! NOOB DETECTED! 🤡")],
    },
    CheckSpec {
        name: "cekgabut",
        aliases: &["gabut", "bored"],
        description: "Cek tingkat keGabutan kamu",
        usage: ".cekgabut <nama>",
        example: ".cekgabut Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kegabutan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kegabutan @{n} yak? \n    \nTingkat kegabutan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Sibuk banget! Produktif! 💼"), (30, "Agak sibuk dikit 📝"), (50, "Lumayan gabut 😅"), (70, "Gabut parah nih! 😴"), (90, "GABUT LEVEL MAX! Main bot aja~ 🥱")],
    },
    CheckSpec {
        name: "cekgacha",
        aliases: &["gacha", "luck"],
        description: "Cek hoki gacha kamu",
        usage: ".cekgacha <nama>",
        example: ".cekgacha Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kegachaan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kegachaan @{n} yak? \n    \nTingkat kegachaan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "SIAL! Nanti aja gachanya! 💔"), (30, "Hmm... pray harder! 🙏"), (50, "Hoki-hoki dikit 😊"), (70, "Lucky! Pasti dapet SR keatas! 🍀"), (90, "HOKI PARAH! SSR GUARANTEED! ✨💎")],
    },
    CheckSpec {
        name: "cekgamer",
        aliases: &["gamer", "pro"],
        description: "Cek seberapa pro gamer kamu",
        usage: ".cekgamer <nama>",
        example: ".cekgamer Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kegameran kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kegameran @{n} yak? \n    \nTingkat kegameran dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Mending main masak-masakan 🍳"), (30, "Masih noob nih 😅"), (50, "Lumayan pro 👍"), (70, "Jago banget! 🎮"), (90, "PRO PLAYER! Esports level! 🏆")],
    },
    CheckSpec {
        name: "cekganteng",
        aliases: &["ganteng", "handsome"],
        description: "Cek seberapa ganteng kamu",
        usage: ".cekganteng <nama>",
        example: ".cekganteng Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kegantengan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kegantengan @{n} yak? \n    \nTingkat kegantengan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Mungkin inner beauty? 🤭"), (30, "Biasa aja sih 😅"), (50, "Lumayan ganteng~ 👍"), (70, "Ganteng banget! 😎"), (90, "Ganteng maksimal! 😍🔥")],
    },
    CheckSpec {
        name: "cekgila",
        aliases: &["gila", "crazy"],
        description: "Cek seberapa gila kamu",
        usage: ".cekgila <nama>",
        example: ".cekgila Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kegilaan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kegilaan @{n} yak? \n    \nTingkat kegilaan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Waras banget! 😇"), (30, ""), (50, "Lumayan waras 😅"), (70, "Hampir gila 😵"), (90, "GILA BENERAN! Masuk RSJ! 🤪")],
    },
    CheckSpec {
        name: "cekhoki",
        aliases: &["hoki", "lucky"],
        description: "Cek seberapa hoki kamu",
        usage: ".cekhoki <nama>",
        example: ".cekhoki Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kehokian kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kehokian @{n} yak? \n    \nTingkat kehokian dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Sabar ya, lagi apes 😅"), (30, "Sedikit hoki 😊"), (50, "Lumayan hoki 🍀"), (70, "Hoki banget! 🎰"), (90, "HOKI DEWA! Main gacha pasti menang! 🍀✨")],
    },
    CheckSpec {
        name: "cekimut",
        aliases: &["imut", "cute"],
        description: "Cek seberapa imut kamu",
        usage: ".cekimut <nama>",
        example: ".cekimut Ani",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat keimutan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat keimutan @{n} yak? \n    \nTingkat keimutan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Mungkin cool bukan imut? 😎"), (30, "Ada imutnya dikit 😊"), (50, "Lumayan imut~ 🌸"), (70, "Imutnya kebangetan! 😍"), (90, "IMUT BANGET! Kawaii~~ 🥺💕")],
    },
    CheckSpec {
        name: "cekintrovert",
        aliases: &["introvert"],
        description: "Cek tingkat introvert kamu",
        usage: ".cekintrovert <nama>",
        example: ".cekintrovert Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat keintrovertan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat keintrovertan @{n} yak? \n    \nTingkat keintrovertan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Extrovert mode ON! 🎉"), (30, "Cukup social butterfly 🦋"), (50, "Ambivert, balance~ ⚖️"), (70, "Social battery terbatas 🔋"), (90, "Rumah adalah surga! Stay home~ 🏠")],
    },
    CheckSpec {
        name: "cekjahat",
        aliases: &["jahat", "evil"],
        description: "Cek seberapa jahat kamu",
        usage: ".cekjahat <nama>",
        example: ".cekjahat Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kejahatan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kejahatan @{n} yak? \n    \nTingkat kejahatan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Baik kok, gak jahat! 😇"), (30, "Sedikit nakal 😊"), (50, "Lumayan jahat 😏"), (70, "Jahat banget! 💀"), (90, "VILLAIN LEVEL! 😈👿")],
    },
    CheckSpec {
        name: "cekjomblo",
        aliases: &["jomblo", "single"],
        description: "Cek tingkat kejombloan kamu",
        usage: ".cekjomblo <nama>",
        example: ".cekjomblo Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kejombloan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kejombloan @{n} yak? \n    \nTingkat kejombloan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Soon taken! 💕"), (30, "Ada yang naksir kayaknya~ 👀"), (50, "MasihPDKT mode ON 😍"), (70, "Strong independent person! 💪"), (90, "Jomblo abadi! Single is happiness~ 💔😎")],
    },
    CheckSpec {
        name: "cekkarma",
        aliases: &["karma"],
        description: "Cek tingkat karma kamu",
        usage: ".cekkarma <nama>",
        example: ".cekkarma Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kekarmaan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kekarmaan @{n} yak? \n    \nTingkat kekarmaan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Wah perlu banyak tobat nih... 😱"), (20, "Hati-hati dengan karma buruk! ⚠️"), (40, "Netral, perbanyak kebaikan~ ⚖️"), (60, "Cukup baik, terus tingkatkan! 🙏"), (80, "Karma baik! Surga menantimu~ ✨")],
    },
    CheckSpec {
        name: "cekkaya",
        aliases: &["kaya", "rich"],
        description: "Cek seberapa kaya kamu",
        usage: ".cekkaya <nama>",
        example: ".cekkaya Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kekayaan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kekayaan @{n} yak? \n    \nTingkat kekayaan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Semangat nabung! 🙏"), (30, "Cukup lah buat hidup 😊"), (50, "Lumayan berada 💵"), (70, "Tajir melintir! 💰"), (90, "Sultan! Crazy rich! 💎")],
    },
    CheckSpec {
        name: "cekkece",
        aliases: &["kece", "cool"],
        description: "Cek seberapa kece kamu",
        usage: ".cekkece <nama>",
        example: ".cekkece Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kekecean kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kekecean @{n} yak? \n    \nTingkat kekecean dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Biasa aja, tapi tetep keren! 🙂"), (30, "Sedikit kece 😊"), (50, "Lumayan kece~ 👍"), (70, "Kece banget! ✨"), (90, "KECE BADAI! 😎🔥")],
    },
    CheckSpec {
        name: "cekkepribadian",
        aliases: &["kepribadian", "personality"],
        description: "Cek kepribadian kamu",
        usage: ".cekkepribadian <nama>",
        example: ".cekkepribadian Budi",
        roll: Roll::Persona(&[("INTJ - The Architect", "Visioner, strategis, dan independen"), ("INTP - The Logician", "Analitis, inovatif, dan ingin tahu"), ("ENTJ - The Commander", "Tegas, ambisius, dan pemimpin alami"), ("ENTP - The Debater", "Cerdas, penasaran, dan suka tantangan"), ("INFJ - The Advocate", "Idealis, bijaksana, dan penuh empati"), ("INFP - The Mediator", "Kreatif, idealis, dan setia"), ("ENFJ - The Protagonist", "Karismatik, inspiratif, dan peduli"), ("ENFP - The Campaigner", "Antusias, kreatif, dan sosial"), ("ISTJ - The Logistician", "Bertanggung jawab, praktis, dan teliti"), ("ISFJ - The Defender", "Setia, suportif, dan reliable"), ("ESTJ - The Executive", "Terorganisir, tegas, dan tradisional"), ("ESFJ - The Consul", "Peduli, sosial, dan loyal"), ("ISTP - The Virtuoso", "Fleksibel, observan, dan praktis"), ("ISFP - The Adventurer", "Artistik, sensitif, dan spontan"), ("ESTP - The Entrepreneur", "Energik, perceptive, dan berani"), ("ESFP - The Entertainer", "Spontan, energik, dan fun")]),
        self_tpl: "Hai @{n}\n    \nTingkat kepribadian kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek kepribadian @{n} yak? \n    \nKepribadian dia adalah *{v}*\n```{d}```",
        buckets: &[],
    },
    CheckSpec {
        name: "cekkpopers",
        aliases: &["kpopers", "kpop"],
        description: "Cek tingkat kpopers kamu",
        usage: ".cekkpopers <nama>",
        example: ".cekkpopers Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kekpopersan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kekpopersan @{n} yak? \n    \nTingkat kekpopersan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Bukan kpopers 🤷"), (30, "Tau dikit-dikit aja 😅"), (50, "Casual listener~ 🎵"), (70, "Stan berat nih! 🎤"), (90, "ARMY/BLINK level max! 💜💗")],
    },
    CheckSpec {
        name: "ceklapar",
        aliases: &["lapar", "hungry"],
        description: "Cek tingkat kelaparan kamu",
        usage: ".ceklapar <nama>",
        example: ".ceklapar Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kelaparan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kelaparan @{n} yak? \n    \nTingkat kelaparan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Kekenyangan! 🤰"), (30, "Masih kenyang 😊"), (50, "Bisa lah ngemil 🍿"), (70, "Perut keroncongan~ 😋"), (90, "LAPARRR! Makan sekarang! 🍔🍕🍜")],
    },
    CheckSpec {
        name: "cekmalas",
        aliases: &["malas", "lazy"],
        description: "Cek seberapa malas kamu",
        usage: ".cekmalas <nama>",
        example: ".cekmalas Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kemalasan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kemalasan @{n} yak? \n    \nTingkat kemalasan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Rajin banget! 💪"), (30, "Sedikit malas 😊"), (50, "Lumayan malas 🥱"), (70, "Malas banget! 😴"), (90, "SUPER MALAS! Raja rebahan! 🛏️")],
    },
    CheckSpec {
        name: "cekmesum",
        aliases: &["mesum"],
        description: "Cek seberapa mesum kamu",
        usage: ".cekmesum <nama>",
        example: ".cekmesum Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kemesuman kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kemesuman @{n} yak? \n    \nTingkat kemesuman dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Polos dan suci! 😇"), (30, "Sedikit mesum 🙈"), (50, "Lumayan mesum 😏"), (70, "Mesum banget! 👀"), (90, "MESUM AKUT! Tobat mas! 😳🔞")],
    },
    CheckSpec {
        name: "cekngantuk",
        aliases: &["ngantuk", "sleepy"],
        description: "Cek tingkat ngantuk kamu",
        usage: ".cekngantuk <nama>",
        example: ".cekngantuk Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kengantukan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kengantukan @{n} yak? \n    \nTingkat kengantukan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Melek banget! Insomnia? 👀"), (30, "Masih fresh! ☕"), (50, "Agak ngantuk dikit 🥱"), (70, "Mata 5 watt nih~ 😪"), (90, "ZZZZZ... Tidur sana! 😴💤")],
    },
    CheckSpec {
        name: "cekotaku",
        aliases: &["otaku"],
        description: "Cek tingkat otaku kamu",
        usage: ".cekotaku <nama>",
        example: ".cekotaku Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat keotakuan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat keotakuan @{n} yak? \n    \nTingkat keotakuan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Normie detected! 😂"), (30, "Tau anime dikit-dikit 🤔"), (50, "Casual anime enjoyer 📺"), (70, "Weeb level tinggi~ 🇯🇵"), (90, "SUGOI! True otaku desu! 🎌✨")],
    },
    CheckSpec {
        name: "cekoverpower",
        aliases: &["overpower", "op"],
        description: "Cek tingkat overpower kamu",
        usage: ".cekoverpower <nama>",
        example: ".cekoverpower Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat keoverpoweran kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat keoverpoweran @{n} yak? \n    \nTingkat keoverpoweran dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Masih perlu latihan 📝"), (30, "Biasa aja sih 🤔"), (50, "Lumayan strong~ 😎"), (70, "Kuat banget nih! 💪"), (90, "OVERPOWER BANGET! LEGEND! 👑🔥")],
    },
    CheckSpec {
        name: "cekpelit",
        aliases: &["pelit", "kikir"],
        description: "Cek seberapa pelit kamu",
        usage: ".cekpelit <nama>",
        example: ".cekpelit Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kepelitan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kepelitan @{n} yak? \n    \nTingkat kepelitan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Dermawan banget! 🎁"), (30, ""), (50, "Lumayan pelit 😅"), (70, "Pelit banget! 🙊"), (90, "SUPER PELIT! Duit dijaga mati-matian! 💸")],
    },
    CheckSpec {
        name: "cekpintar",
        aliases: &["pintar", "iq", "smart"],
        description: "Cek seberapa pintar kamu",
        usage: ".cekpintar <nama>",
        example: ".cekpintar Budi",
        roll: Roll::Int { min: 70, max: 169, unit: "" },
        self_tpl: "Hai @{n}\n    \nKepintaran (IQ) kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek kepintaran @{n} yak? \n    \nKepintaran (IQ) dia sebesar *{v}*\n```{d}```",
        buckets: &[(70, "Tetap semangat belajar! 📚"), (90, "Normal, rata-rata 😊"), (110, "Di atas rata-rata! 👍"), (130, "Sangat cerdas! 🎓"), (150, "JENIUS! Einstein level! 🧠✨")],
    },
    CheckSpec {
        name: "cekprocastinator",
        aliases: &["procrastinator", "nunda"],
        description: "Cek tingkat suka menunda",
        usage: ".cekprocastinator <nama>",
        example: ".cekprocastinator Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat keprocastinatoran kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat keprocastinatoran @{n} yak? \n    \nTingkat keprocastinatoran dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Disiplin tinggi! Salut! 🏆"), (30, "Cukup produktif! 💪"), (50, "Kadang nunda, kadang rajin 😅"), (70, "Master procrastination! 🦥"), (90, "Deadline? Besok aja deh~ 😴")],
    },
    CheckSpec {
        name: "cekpsikopat",
        aliases: &["psikopat", "psycho"],
        description: "Cek seberapa psikopat kamu",
        usage: ".cekpsikopat <nama>",
        example: ".cekpsikopat Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kepsikopatan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kepsikopatan @{n} yak? \n    \nTingkat kepsikopatan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Normal dan baik hati 😇"), (30, "Sedikit misterius 🤔"), (50, "Ada sisi gelapnya 🌑"), (70, "Hati-hati sama orang ini 👀"), (90, "PSIKOPAT AKUT! Jauhi! 😈")],
    },
    CheckSpec {
        name: "cekrezeki",
        aliases: &["rezeki", "fortune"],
        description: "Cek tingkat rezeki kamu hari ini",
        usage: ".cekrezeki <nama>",
        example: ".cekrezeki Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kerezekian kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kerezekian @{n} yak? \n    \nTingkat kerezekian dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Sabar ya, rezeki akan datang~ 🫂"), (30, "Rezeki pas-pasan 😅"), (50, "Rezeki cukup, bersyukurlah 🙏"), (70, "Rezeki lancar hari ini~ 💵"), (90, "Rezeki melimpah! Jackpot! 💰🎉")],
    },
    CheckSpec {
        name: "ceksabar",
        aliases: &["sabar", "patience"],
        description: "Cek tingkat kesabaran kamu",
        usage: ".ceksabar <nama>",
        example: ".ceksabar Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kesabaran kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kesabaran @{n} yak? \n    \nTingkat kesabaran dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Gampang marah nih... 😤"), (30, "Kadang emosian dikit 😅"), (50, "Cukup sabar 😊"), (70, "Sangat sabar! Terpuji 👏"), (90, "Sabar level dewa! Zen master~ 🧘")],
    },
    CheckSpec {
        name: "ceksetia",
        aliases: &["setia", "loyal"],
        description: "Cek tingkat kesetiaan kamu",
        usage: ".ceksetia <nama>",
        example: ".ceksetia Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kesetiaan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kesetiaan @{n} yak? \n    \nTingkat kesetiaan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Playboy/Playgirl mode? 😏"), (30, "Hmm... kadang goyah 😅"), (50, "Cukup setia~ 😊"), (70, "Sangat setia dan tulus! ❤️"), (90, "Setia sampai mati! 💍💕")],
    },
    CheckSpec {
        name: "ceksexy",
        aliases: &["sexy", "hot"],
        description: "Cek seberapa sexy kamu",
        usage: ".ceksexy <nama>",
        example: ".ceksexy Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kesexyan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kesexyan @{n} yak? \n    \nTingkat kesexyan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Mungkin cute bukan sexy 😅"), (30, "Biasa aja sih 🙂"), (50, "Lumayan menggoda~ 😊"), (70, "Hot banget! 😏"), (90, "SEXY ABIS! 🔥🔥🔥")],
    },
    CheckSpec {
        name: "ceksial",
        aliases: &["sial", "apes"],
        description: "Cek seberapa sial kamu",
        usage: ".ceksial <nama>",
        example: ".ceksial Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kesialan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kesialan @{n} yak? \n    \nTingkat kesialan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Gak sial, hoki dong! 🍀"), (30, "Sedikit sial 😕"), (50, "Lumayan sial 😓"), (70, "Lagi apes nih~ 😢"), (90, "SIAL BANGET! Mending di rumah aja! 😭")],
    },
    CheckSpec {
        name: "ceksisaumur",
        aliases: &["sisaumur", "umur"],
        description: "Cek sisa umur kamu",
        usage: ".ceksisaumur <nama>",
        example: ".ceksisaumur Budi",
        roll: Roll::SisaUmur,
        self_tpl: "Hai @{n}\n    \nSisa umur kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kesisaumuran @{n} yak? \n    \nSisa umur dia sebesar *{v}*\n```{d}```",
        buckets: &[(20, "Jaga kesehatan ya! 🙏"), (41, "Cukup lah ya 😊"), (61, "Lumayan panjang~ ✨"), (81, "Panjang umur banget! 🎉")],
    },
    CheckSpec {
        name: "ceksocmed",
        aliases: &["sosmed", "medsos"],
        description: "Cek tingkat kecanduan sosmed",
        usage: ".ceksocmed <nama>",
        example: ".ceksocmed Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kesocmedan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kesocmedan @{n} yak? \n    \nTingkat kesocmedan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Digital detox master! 🧘"), (30, "Cukup sehat nih 🌿"), (50, "Normal usage 👍"), (70, "Scroll terus tanpa henti~ 📲"), (90, "Kecanduan parah! Detox needed! 📱💀")],
    },
    CheckSpec {
        name: "cektinggi",
        aliases: &["tinggi", "tall"],
        description: "Cek tinggi badan random",
        usage: ".cektinggi <nama>",
        example: ".cektinggi Budi",
        roll: Roll::Int { min: 150, max: 199, unit: " cm" },
        self_tpl: "Hai @{n}\n    \nTinggi badan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat ketinggian @{n} yak? \n    \nTinggi badan dia sebesar *{v}*\n```{d}```",
        buckets: &[(150, "Imut dan mungil! 🥺"), (155, "Standard kok 🙂"), (165, "Lumayan tinggi 👍"), (175, "Tinggi ideal! 😎"), (190, "TINGGI BANGET! Model basketball! 🏀")],
    },
    CheckSpec {
        name: "cektsundere",
        aliases: &["tsundere"],
        description: "Cek tingkat tsundere kamu",
        usage: ".cektsundere <nama>",
        example: ".cektsundere Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat ketsunderean kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat ketsunderean @{n} yak? \n    \nTingkat ketsunderean dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Bukan tsundere, jujur aja kok 💕"), (30, "Agak tsundere dikit~ 😊"), (50, "Y-yah terserah kamu deh... 👉👈"), (70, "Hmph! Jangan salah paham ya! 😳"), (90, "BAKA! B-BUKAN BERARTI AKU SUKA! 😤💢")],
    },
    CheckSpec {
        name: "cekumur",
        aliases: &["umur", "age"],
        description: "Cek umur mental kamu",
        usage: ".cekumur <nama>",
        example: ".cekumur Budi",
        roll: Roll::Int { min: 5, max: 84, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat keumuran kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat keumuran @{n} yak? \n    \nTingkat keumuran dia sebesar *{v}*\n```{d}```",
        buckets: &[(5, "Masih seperti anak kecil~ 👶"), (20, "Jiwa muda! 🧒"), (40, "Dewasa dan matang~ 🧑"), (60, "Bijaksana seperti orang tua! 🧓")],
    },
    CheckSpec {
        name: "cekwibu",
        aliases: &["wibu", "weeb"],
        description: "Cek seberapa wibu kamu",
        usage: ".cekwibu <nama>",
        example: ".cekwibu Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat kewibuan kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat kewibuan @{n} yak? \n    \nTingkat kewibuan dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Bukan wibu, normal! 😎"), (30, "Sedikit wibu 😊"), (50, "Lumayan wibu 🌸"), (70, "Wibu parah! Kimochi~ 😍"), (90, "WIBU SEJATI! Ara ara~ 🎌")],
    },
    CheckSpec {
        name: "cekyandere",
        aliases: &["yandere"],
        description: "Cek tingkat yandere kamu",
        usage: ".cekyandere <nama>",
        example: ".cekyandere Budi",
        roll: Roll::Int { min: 0, max: 100, unit: "%" },
        self_tpl: "Hai @{n}\n    \nTingkat keyanderean kamu *{v}*\n```{d}```",
        other_tpl: "Kamu ingin ngecek tingkat keyanderean @{n} yak? \n    \nTingkat keyanderean dia sebesar *{v}*\n```{d}```",
        buckets: &[(0, "Normal kok, santai~ 😊"), (30, "Agak posesif 😅"), (50, "Overprotective sedikit~ 🫂"), (70, "Jangan dekati dia ya... 👁️"), (90, "Kamu milikku selamanya~ 🔪💕")],
    },
];

async fn run_cek(ctx: &Ctx, spec: &'static CheckSpec) -> anyhow::Result<()> {
    let (n, is_self) = target(ctx);
    let (key, extra) = spec.roll(&mut rng());
    // Catatan: reply biasa, jadi "@nomor" tampil sebagai teks mention
    // (tidak memicu notifikasi mention seperti reply_mentions di sumber).
    ctx.reply(spec.reply_for(key, extra, &n, is_self)).await
}

/// cekjodoh dari cek.rs: validasi dua nama dulu, baru roll.
async fn cekjodoh(ctx: &Ctx) -> anyhow::Result<()> {
    let parts: Vec<&str> = ctx
        .text
        .split(['&', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 2 {
        ctx.reply(format!(
            "💕 *ᴄᴇᴋ ᴊᴏᴅᴏʜ*\n\n> Masukkan 2 nama!\n\n> Contoh: {}cekjodoh Budi & Ani",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let percent = rng().range(0, 100);
    let desc = match percent {
        90..=100 => "Jodoh banget! Langsung nikah aja! 💍",
        70..=89 => "Cocok banget! 💕",
        50..=69 => "Lumayan cocok~ 😊",
        30..=49 => "Hmm, perlu usaha lebih 🤔",
        _ => "Mungkin cari yang lain? 😅",
    };
    // Sumber memakai mention/sender sebagai label; nama pasangan hanya
    // divalidasi. Di sini labelnya dua nama yang dimasukkan, lebih masuk akal.
    ctx.reply(format!(
        "Hai @{} & @{}\n    \nTingkat kejodohan kalian *{percent}%*\n```{desc}```",
        parts[0], parts[1]
    ))
    .await
}

// ---------------------------------------------------------------------------
// Tanggal & weton (primbon offline).
// ---------------------------------------------------------------------------

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(month: u32, year: i64) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Parse (tgl, bln, thn) dari tiga argumen; None bila tidak valid.
fn parse_date(args: &[String]) -> Option<(u32, u32, i64)> {
    if args.len() < 3 {
        return None;
    }
    let day: u32 = args[0].parse().ok()?;
    let month: u32 = args[1].parse().ok()?;
    let year: i64 = args[2].parse().ok()?;
    if !(1..=12).contains(&month) || !(1900..=2100).contains(&year) {
        return None;
    }
    if day == 0 || day > days_in_month(month, year) {
        return None;
    }
    Some((day, month, year))
}

/// Hari sejak 1970-01-01 (algoritma days_from_civil Howard Hinnant).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

const HARI: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];
const NEPTU_HARI: [u32; 7] = [5, 4, 3, 7, 8, 6, 9];
const PASARAN: [&str; 5] = ["Legi", "Pahing", "Pon", "Wage", "Kliwon"];
const NEPTU_PASARAN: [u32; 5] = [5, 9, 7, 4, 8];

/// (nama hari, pasaran, total neptu). Jangkar: 17-08-1945 = Jumat Legi.
fn weton(day: u32, month: u32, year: i64) -> (&'static str, &'static str, u32) {
    let days = days_from_civil(year, month, day);
    // 1970-01-01 = Kamis (indeks 4).
    let hari_idx = (days + 4).rem_euclid(7) as usize;
    let anchor = days_from_civil(1945, 8, 17);
    let pasaran_idx = (days - anchor).rem_euclid(5) as usize;
    (
        HARI[hari_idx],
        PASARAN[pasaran_idx],
        NEPTU_HARI[hari_idx] + NEPTU_PASARAN[pasaran_idx],
    )
}

/// Nama zodiak dari tanggal lahir (batas tropis umum).
fn zodiac_of(day: u32, month: u32) -> &'static str {
    // (bulan, hari mulai, zodiak yang mulai pada tanggal itu)
    const STARTS: [(u32, u32, &str); 12] = [
        (1, 20, "aquarius"),
        (2, 19, "pisces"),
        (3, 21, "aries"),
        (4, 20, "taurus"),
        (5, 21, "gemini"),
        (6, 21, "cancer"),
        (7, 23, "leo"),
        (8, 23, "virgo"),
        (9, 23, "libra"),
        (10, 23, "scorpio"),
        (11, 22, "sagitarius"),
        (12, 22, "capricorn"),
    ];
    let mut current = "capricorn";
    for (m, d, name) in STARTS {
        if (month, day) >= (m, d) {
            current = name;
        }
    }
    current
}

// ---------------------------------------------------------------------------
// primbon.rs versi offline. Format balasan mengikuti sumber; isinya lokal.
// ---------------------------------------------------------------------------

const ARTI_PEMBUKA: &[&str] = &[
    "Nama yang membawa kesan hangat dan mudah diterima di lingkungan baru.",
    "Nama dengan energi tenang, tapi tekadnya kuat kalau sudah punya tujuan.",
    "Nama yang memancarkan aura percaya diri dan jiwa pemimpin.",
    "Nama yang lembut didengar, namun menyimpan keteguhan hati yang besar.",
    "Nama pembawa keberuntungan dalam pertemanan dan rezeki.",
    "Nama dengan karakter mandiri, kreatif, dan tidak suka diatur-atur.",
    "Nama yang identik dengan kesabaran dan kebijaksanaan sejak muda.",
    "Nama yang ceria, supel, dan gampang membuat orang lain nyaman.",
];
const ARTI_SIFAT: &[&str] = &[
    "Sifat menonjolnya: setia kawan dan pantang menyerah.",
    "Sifat menonjolnya: teliti, rapi, dan suka merencanakan segalanya.",
    "Sifat menonjolnya: berani mengambil risiko demi orang tersayang.",
    "Sifat menonjolnya: pendengar yang baik dan penengah saat ada masalah.",
    "Sifat menonjolnya: pekerja keras yang diam-diam ambisius.",
    "Sifat menonjolnya: humoris, tapi serius kalau sudah soal tanggung jawab.",
    "Sifat menonjolnya: intuisi tajam, sering firasatnya tepat.",
    "Sifat menonjolnya: dermawan dan tidak pelit ilmu.",
];
const ARTI_CATATAN: &[&str] = &[
    "Catatan primbon: jaga konsistensi, rezeki datang dari ketekunan.",
    "Catatan primbon: hindari keputusan saat emosi, hasilnya lebih baik.",
    "Catatan primbon: tahun ini cocok memulai hal baru yang lama tertunda.",
    "Catatan primbon: perbanyak silaturahmi, peluang datang dari relasi.",
    "Catatan primbon: nama ini baik dipadukan dengan sikap rendah hati.",
    "Catatan primbon: fokus satu tujuan dulu, jangan mudah terdistraksi.",
];

async fn artinama(ctx: &Ctx) -> anyhow::Result<()> {
    let nama = ctx.text.trim();
    if nama.is_empty() {
        ctx.reply(format!(
            "📛 *ᴀʀᴛɪ ɴᴀᴍᴀ*\n\n> Masukkan nama\n\n`Contoh: {}artinama putu`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let seed = hash_str(nama);
    ctx.reply(format!(
        "📛 *ᴀʀᴛɪ ɴᴀᴍᴀ*\n\n> Nama: *{nama}*\n\n{} {}\n\n> _{}_",
        pick_hash(ARTI_PEMBUKA, seed, 1),
        pick_hash(ARTI_SIFAT, seed, 2),
        pick_hash(ARTI_CATATAN, seed, 3),
    ))
    .await
}

struct ZodiacInfo {
    name: &'static str,
    elemen: &'static str,
    planet: &'static str,
    warna: &'static str,
    batu: &'static str,
    bunga: &'static str,
    nomor: u32,
    pasangan: &'static str,
}

const ZODIACS: &[ZodiacInfo] = &[
    ZodiacInfo { name: "aries", elemen: "Api", planet: "Mars", warna: "Merah", batu: "Berlian", bunga: "Honeysuckle", nomor: 9, pasangan: "Leo, Sagitarius" },
    ZodiacInfo { name: "taurus", elemen: "Tanah", planet: "Venus", warna: "Hijau", batu: "Zamrud", bunga: "Mawar", nomor: 6, pasangan: "Virgo, Capricorn" },
    ZodiacInfo { name: "gemini", elemen: "Udara", planet: "Merkurius", warna: "Kuning", batu: "Agate", bunga: "Lavender", nomor: 5, pasangan: "Libra, Aquarius" },
    ZodiacInfo { name: "cancer", elemen: "Air", planet: "Bulan", warna: "Putih perak", batu: "Mutiara", bunga: "Melati", nomor: 2, pasangan: "Scorpio, Pisces" },
    ZodiacInfo { name: "leo", elemen: "Api", planet: "Matahari", warna: "Emas", batu: "Ruby", bunga: "Bunga matahari", nomor: 1, pasangan: "Aries, Sagitarius" },
    ZodiacInfo { name: "virgo", elemen: "Tanah", planet: "Merkurius", warna: "Cokelat muda", batu: "Safir", bunga: "Krisan", nomor: 5, pasangan: "Taurus, Capricorn" },
    ZodiacInfo { name: "libra", elemen: "Udara", planet: "Venus", warna: "Biru muda", batu: "Opal", bunga: "Mawar", nomor: 7, pasangan: "Gemini, Aquarius" },
    ZodiacInfo { name: "scorpio", elemen: "Air", planet: "Pluto", warna: "Merah marun", batu: "Topaz", bunga: "Geranium", nomor: 8, pasangan: "Cancer, Pisces" },
    ZodiacInfo { name: "sagitarius", elemen: "Api", planet: "Jupiter", warna: "Ungu", batu: "Turquoise", bunga: "Anyelir", nomor: 3, pasangan: "Aries, Leo" },
    ZodiacInfo { name: "capricorn", elemen: "Tanah", planet: "Saturnus", warna: "Abu-abu", batu: "Garnet", bunga: "Pansy", nomor: 8, pasangan: "Taurus, Virgo" },
    ZodiacInfo { name: "aquarius", elemen: "Udara", planet: "Uranus", warna: "Biru elektrik", batu: "Amethyst", bunga: "Anggrek", nomor: 4, pasangan: "Gemini, Libra" },
    ZodiacInfo { name: "pisces", elemen: "Air", planet: "Neptunus", warna: "Hijau laut", batu: "Aquamarine", bunga: "Teratai", nomor: 7, pasangan: "Cancer, Scorpio" },
];

const ZODIAK_RAMALAN: &[&str] = &[
    "Hari ini energi kamu stabil. Fokus selesaikan satu hal penting, jangan semua dikejar sekaligus.",
    "Ada peluang kecil yang datang dari obrolan santai. Dengarkan baik-baik sebelum menolak.",
    "Keuangan perlu rem sedikit, tapi kabar baik soal rezeki sedang di jalan.",
    "Hubungan dengan orang terdekat menghangat. Sempatkan waktu berkualitas, bukan cuma chat.",
    "Ide lamamu layak dicoba lagi dengan cara baru. Keberanian kecil hari ini berdampak besar.",
    "Badan minta istirahat. Turunkan tempo, hasil kerja justru lebih rapi.",
    "Hari baik untuk belajar hal baru atau mulai rutinitas sehat.",
    "Hati-hati salah paham lewat teks. Jelaskan maksudmu dengan tenang dan jelas.",
    "Keberuntungan berpihak pada yang berani tampil. Jangan sembunyikan kemampuanmu.",
    "Selesaikan urusan tertunda, beban pikiranmu langsung berkurang banyak.",
    "Ada kejutan menyenangkan dari orang yang tidak kamu duga.",
    "Intuisimu tajam hari ini. Percaya firasat pertama, tapi tetap cek fakta.",
];

async fn zodiak(ctx: &Ctx) -> anyhow::Result<()> {
    let arg = ctx.args.first().map(|a| a.to_lowercase()).unwrap_or_default();
    // Selain nama zodiak, terima tanggal lahir "tgl-bln" / "tgl/bln(-thn)".
    let name = if arg == "sagittarius" {
        "sagitarius".to_owned()
    } else if ZODIACS.iter().any(|z| z.name == arg) {
        arg.clone()
    } else {
        let parts: Vec<&str> = arg.split(['-', '/']).collect();
        match parts.as_slice() {
            [d, m, ..] => match (d.parse::<u32>(), m.parse::<u32>()) {
                (Ok(day), Ok(month))
                    if (1..=12).contains(&month) && day >= 1 && day <= days_in_month(month, 2000) =>
                {
                    zodiac_of(day, month).to_owned()
                }
                _ => String::new(),
            },
            _ => String::new(),
        }
    };
    let Some(info) = ZODIACS.iter().find(|z| z.name == name) else {
        let list = ZODIACS
            .iter()
            .map(|z| format!("• {}", z.name))
            .collect::<Vec<_>>()
            .join("\n");
        ctx.reply(format!(
            "⭐ *ᴢᴏᴅɪᴀᴋ*\n\n> Masukkan nama zodiak:\n\n{list}\n\n`Contoh: {}zodiak aries`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    };
    // Ramalan berganti tiap hari, deterministik per zodiak+tanggal (UTC).
    let today = (now_ms() / 86_400_000) as i64;
    let seed = hash_str(info.name) ^ (today as u64).wrapping_mul(0x9E37_79B9);
    ctx.reply(format!(
        "⭐ *ᴢᴏᴅɪᴀᴋ {}*\n\n{}\n\n🔢 *ɴᴏᴍᴏʀ:* {}\n🌸 *ʙᴜɴɢᴀ:* {}\n🎨 *ᴡᴀʀɴᴀ:* {}\n💎 *ʙᴀᴛᴜ:* {}\n🔥 *ᴇʟᴇᴍᴇɴ:* {}\n🪐 *ᴘʟᴀɴᴇᴛ:* {}\n💕 *ᴘᴀsᴀɴɢᴀɴ:* {}",
        info.name.to_uppercase(),
        pick_seeded(ZODIAK_RAMALAN, seed),
        info.nomor,
        info.bunga,
        info.warna,
        info.batu,
        info.elemen,
        info.planet,
        info.pasangan,
    ))
    .await
}

const COCOK_POSITIF: &[&str] = &[
    "Saling melengkapi: yang satu tenang, yang satu membawa semangat.",
    "Komunikasi kalian nyambung, obrolan tidak pernah kering.",
    "Nilai dan tujuan hidup sejalan, gampang kompromi.",
    "Sama-sama setia dan menghargai waktu bersama.",
    "Humor kalian satu frekuensi, jarang tegang lama-lama.",
    "Saling mendukung karier dan mimpi masing-masing.",
];
const COCOK_NEGATIF: &[&str] = &[
    "Sama-sama keras kepala kalau sudah yakin, perlu belajar mengalah.",
    "Cara mengatur uang berbeda, rawan debat kecil.",
    "Yang satu butuh ruang sendiri, yang satu maunya ditemani terus.",
    "Gampang cemburu kalau komunikasi lagi jarang.",
    "Ritme hidup beda: satu pagi banget, satu tim begadang.",
    "Kalau marah sama-sama diam, masalah jadi lama selesai.",
];

/// Skor kecocokan deterministik 35..=100, urutan nama tidak berpengaruh.
fn cocok_score(a: &str, b: &str) -> u64 {
    let (x, y) = if a.to_lowercase() <= b.to_lowercase() {
        (a, b)
    } else {
        (b, a)
    };
    35 + hash_str(&format!("{x}&{y}")) % 66
}

async fn kecocokannamapasangan(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.args.len() < 2 {
        ctx.reply(format!(
            "💕 *ᴋᴇᴄᴏᴄᴏᴋᴀɴ ɴᴀᴍᴀ*\n\n> Format: nama1 nama2\n\n`Contoh: {}kecocokannamapasangan putu keyla`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let (nama1, nama2) = (&ctx.args[0], &ctx.args[1]);
    let score = cocok_score(nama1, nama2);
    let seed = hash_str(&format!("{nama1}&{nama2}"));
    let catatan = match score {
        85..=100 => "Catatan: pasangan serasi, tinggal dijaga komunikasinya.",
        70..=84 => "Catatan: cocok, perbedaan kecil justru jadi bumbu.",
        55..=69 => "Catatan: lumayan cocok, butuh saling pengertian ekstra.",
        _ => "Catatan: tantangan cukup besar, tapi bukan berarti tidak bisa.",
    };
    ctx.reply(format!(
        "💕 *ᴋᴇᴄᴏᴄᴏᴋᴀɴ ɴᴀᴍᴀ ᴘᴀsᴀɴɢᴀɴ*\n\n> 👤 {nama1}\n> 💑 {nama2}\n> 📊 Kecocokan: *{score}%*\n\n✅ *ꜱɪꜱɪ ᴘᴏꜱɪᴛɪꜰ:*\n{}\n\n❌ *ꜱɪꜱɪ ɴᴇɢᴀᴛɪꜰ:*\n{}\n\n> _{catatan}_",
        pick_hash(COCOK_POSITIF, seed, 1),
        pick_hash(COCOK_NEGATIF, seed, 2),
    ))
    .await
}

async fn nomerhoki(ctx: &Ctx) -> anyhow::Result<()> {
    let nomor: String = ctx
        .args
        .join("")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    if nomor.is_empty() {
        ctx.reply(format!(
            "🍀 *ɴᴏᴍᴏʀ ʜᴏᴋɪ*\n\n> Masukkan nomor HP\n\n`Contoh: {}nomerhoki 6281234567890`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let seed = hash_str(&nomor);
    let digit_sum: u64 = nomor.bytes().map(|b| u64::from(b - b'0')).sum();
    let bagua = 30 + (digit_sum * 7 + seed % 41) % 71;
    let positif = 25 + seed % 71;
    let negatif = 100 - positif;
    let part = |salt: u64| 20 + (seed >> (salt * 8 % 56)) % 81;
    ctx.reply(format!(
        "🍀 *ɴᴏᴍᴏʀ ʜᴏᴋɪ*\n\n> Nomor: *{nomor}*\n\n📊 *ᴀɴɢᴋᴀ ʙᴀɢᴜᴀ:* {bagua}%\n\n✅ *ᴇɴᴇʀɢɪ ᴘᴏꜱɪᴛɪꜰ:* {positif}%\n├ Kekayaan: {}%\n├ Kesehatan: {}%\n├ Cinta: {}%\n└ Kestabilan: {}%\n\n❌ *ᴇɴᴇʀɢɪ ɴᴇɢᴀᴛɪꜰ:* {negatif}%\n├ Perselisihan: {}%\n├ Kehilangan: {}%\n├ Malapetaka: {}%\n└ Kehancuran: {}%\n\n> Status: {}",
        part(1),
        part(2),
        part(3),
        part(4),
        part(5),
        part(6),
        part(7),
        part(8),
        if positif >= 50 { "✅ HOKI" } else { "❌ TIDAK HOKI" },
    ))
    .await
}

const JODOH_HASIL: &[&str] = &[
    "Pertemuan kalian membawa rezeki dan ketenangan dalam rumah tangga.",
    "Sifat kalian saling menutupi kekurangan, cocok untuk jangka panjang.",
    "Awal hubungan mungkin penuh penyesuaian, tapi ujungnya harmonis.",
    "Keluarga besar cenderung merestui dan mendukung hubungan ini.",
    "Komunikasi adalah kunci kalian; rajin ngobrol, jauh dari salah paham.",
    "Ada potensi usaha bersama yang berkembang baik di masa depan.",
    "Kalian sama-sama pekerja keras, cita-cita besar bisa tercapai berdua.",
    "Perbedaan watak membuat hubungan tidak membosankan, asal saling menghargai.",
];

async fn ramalanjodoh(ctx: &Ctx) -> anyhow::Result<()> {
    let a = &ctx.args;
    let parsed = if a.len() >= 8 {
        match (parse_date(&a[1..4]), parse_date(&a[5..8])) {
            (Some(d1), Some(d2)) => Some((d1, d2)),
            _ => None,
        }
    } else {
        None
    };
    let Some(((t1, b1, y1), (t2, b2, y2))) = parsed else {
        ctx.reply(format!(
            "💑 *ʀᴀᴍᴀʟᴀɴ ᴊᴏᴅᴏʜ*\n\n> Format:\nnama1 tgl1 bln1 thn1 nama2 tgl2 bln2 thn2\n\n`Contoh:\n{}ramalanjodoh putu 16 11 2007 keyla 1 1 2008`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    };
    let (hari1, pas1, nep1) = weton(t1, b1, y1);
    let (hari2, pas2, nep2) = weton(t2, b2, y2);
    let seed = hash_str(&format!("{}&{}", a[0], a[4])) ^ u64::from(nep1 + nep2);
    let mut txt = String::from("💑 *ʀᴀᴍᴀʟᴀɴ ᴊᴏᴅᴏʜ*\n\n");
    txt += &format!(
        "👤 *{}*\n> {t1}-{b1}-{y1} ({hari1} {pas1}, neptu {nep1})\n\n",
        a[0]
    );
    txt += &format!(
        "👤 *{}*\n> {t2}-{b2}-{y2} ({hari2} {pas2}, neptu {nep2})\n\n",
        a[4]
    );
    txt += "📜 *ʜᴀꜱɪʟ ʀᴀᴍᴀʟᴀɴ:*\n";
    for i in 0..3u64 {
        txt += &format!("{}. {}\n\n", i + 1, pick_hash(JODOH_HASIL, seed, i + 1));
    }
    txt += "> ⚠️ _Ramalan hiburan semata, bukan penentu masa depan._";
    ctx.reply(txt).await
}

const USAHA_SIFAT: &[&str] = &[
    "Cocok usaha dagang/jualan: perputaran cepat dan pandai membaca pasar.",
    "Cocok usaha jasa: kepercayaan pelanggan jadi modal utama.",
    "Cocok usaha kreatif/konten: ide segar adalah keunggulanmu.",
    "Cocok usaha kuliner: tanganmu membawa rasa yang disukai orang.",
    "Cocok usaha teknologi/digital: cepat adaptasi dengan tren baru.",
    "Cocok usaha kemitraan: rezeki datang lewat kerja sama yang solid.",
    "Cocok usaha produksi/kerajinan: teliti dan kualitas terjaga.",
    "Cocok usaha investasi jangka panjang: sabar dan perhitungan matang.",
];

async fn sifatusahabisnis(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((tgl, bln, thn)) = parse_date(&ctx.args) else {
        ctx.reply(format!(
            "💼 *sɪꜰᴀᴛ ᴜsᴀʜᴀ/ʙɪsɴɪs*\n\n> Format: tgl bln thn\n\n`Contoh: {}sifatusahabisnis 1 1 2000`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    };
    let (hari, pasaran, neptu) = weton(tgl, bln, thn);
    let seed = hash_str(&format!("{tgl}-{bln}-{thn}"));
    ctx.reply(format!(
        "💼 *sɪꜰᴀᴛ ᴜsᴀʜᴀ/ʙɪsɴɪs*\n\n> Lahir: *{hari} {pasaran}* ({tgl}-{bln}-{thn}, neptu {neptu})\n\n📊 *ᴀɴᴀʟɪsᴀ:*\n{}\n\n> _Kunci suksesmu: konsistensi dan berani mulai dari kecil._",
        pick_hash(USAHA_SIFAT, seed, 1),
    ))
    .await
}

/// (kata kunci, label mimpi, tafsir)
const TAFSIR_MIMPI: &[(&str, &str, &str)] = &[
    ("ular", "Bermimpi ular", "Pertanda ada orang yang diam-diam memperhatikanmu; waspada tapi jangan parno. Dalam primbon juga dikaitkan dengan datangnya jodoh atau rezeki."),
    ("air", "Bermimpi air jernih", "Pertanda hati sedang tenang dan rezeki mengalir lancar. Air keruh menandakan pikiran sedang ruwet."),
    ("banjir", "Bermimpi banjir", "Emosi atau masalah yang lama dipendam mulai meluap; selesaikan satu per satu."),
    ("api", "Bermimpi api", "Semangat dan ambisi sedang membara. Api besar yang tak terkendali: jaga emosi agar tidak merugikan."),
    ("jatuh", "Bermimpi jatuh", "Rasa cemas soal kegagalan atau kehilangan kontrol. Istirahat cukup, jangan memaksakan diri."),
    ("gigi", "Bermimpi gigi copot", "Kekhawatiran soal penampilan atau kabar kurang baik dari keluarga; jadikan pengingat untuk peduli."),
    ("meninggal", "Bermimpi orang meninggal", "Sering ditafsirkan sebagai umur panjang bagi yang dimimpikan, dan pengingat untuk bersilaturahmi."),
    ("menikah", "Bermimpi menikah", "Pertanda perubahan fase hidup dan tanggung jawab baru yang mendekat."),
    ("hamil", "Bermimpi hamil", "Ada ide atau rencana besar yang sedang 'dikandung' dan siap lahir."),
    ("uang", "Bermimpi uang", "Harapan soal rezeki dan keamanan finansial; primbon mengaitkannya dengan peluang usaha."),
    ("emas", "Bermimpi emas", "Pertanda keberuntungan dan hasil kerja keras yang mulai terlihat."),
    ("terbang", "Bermimpi terbang", "Keinginan bebas dari beban; tanda kepercayaan diri sedang naik."),
    ("dikejar", "Bermimpi dikejar", "Ada masalah atau tanggung jawab yang sedang kamu hindari; hadapi pelan-pelan."),
    ("gunung", "Bermimpi gunung", "Cita-cita besar menanti; pendakianmu berat tapi puncaknya sepadan."),
    ("laut", "Bermimpi laut", "Perasaan dalam dan peluang luas. Laut tenang: hati damai; ombak besar: emosi naik turun."),
    ("bayi", "Bermimpi bayi", "Awal baru, kabar gembira, atau tanggung jawab kecil yang membawa berkah."),
    ("kucing", "Bermimpi kucing", "Ada sosok manja tapi licik di sekitarmu, atau pertanda rezeki kecil datang."),
    ("anjing", "Bermimpi anjing", "Kesetiaan sahabat dan perlindungan; anjing menggonggong: ada yang iri."),
    ("burung", "Bermimpi burung", "Kabar baik sedang terbang mendekat, sering dikaitkan dengan jodoh."),
    ("rumah", "Bermimpi rumah", "Kebutuhan rasa aman dan kenyamanan; rumah baru menandakan fase hidup baru."),
    ("ujian", "Bermimpi ujian/sekolah", "Kecemasan dinilai orang lain atau merasa belum siap menghadapi tantangan."),
    ("mantan", "Bermimpi mantan", "Bukan tanda balikan; lebih ke pelajaran lama yang belum tuntas di pikiran."),
    ("bertemu", "Bermimpi bertemu seseorang", "Ada urusan atau perasaan yang belum selesai dengan orang tersebut."),
    ("hujan", "Bermimpi hujan", "Berkah dan pembersihan; hujan deras menandakan rezeki atau emosi yang meluap."),
    ("darah", "Bermimpi darah", "Pengingat menjaga kesehatan dan menghindari konflik yang tidak perlu."),
];

async fn tafsirmimpi(ctx: &Ctx) -> anyhow::Result<()> {
    let keyword = ctx.text.trim();
    if keyword.is_empty() {
        ctx.reply(format!(
            "🌙 *ᴛᴀꜰsɪʀ ᴍɪᴍᴘɪ*\n\n> Masukkan kata kunci mimpi\n\n`Contoh: {}tafsirmimpi bertemu`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let lower = keyword.to_lowercase();
    let hasil: Vec<&(&str, &str, &str)> = TAFSIR_MIMPI
        .iter()
        .filter(|(k, _, _)| lower.contains(k))
        .collect();
    let mut txt = String::from("🌙 *ᴛᴀꜰsɪʀ ᴍɪᴍᴘɪ*\n\n");
    txt += &format!("> Kata kunci: *{keyword}*\n");
    if hasil.is_empty() {
        // Sumber membalas gagal bila API tidak menemukan; offline diberi
        // tafsir umum deterministik supaya tetap ada jawaban.
        const UMUM: &[&str] = &[
            "Mimpi ini mencerminkan pikiran bawah sadarmu yang sedang memproses kejadian akhir-akhir ini. Ambil hikmahnya, jangan dijadikan beban.",
            "Primbon menafsirkannya sebagai pertanda perubahan kecil yang membawa kebaikan bila disikapi dengan tenang.",
            "Mimpi ini berkaitan dengan harapan yang sedang kamu pendam. Waktunya berusaha lebih nyata di dunia sadar.",
            "Tanda untuk lebih memperhatikan kesehatan dan istirahat; pikiran lelah sering muncul sebagai mimpi aneh.",
        ];
        txt += &format!(
            "> Ditemukan: *1 hasil*\n\n*1. Bermimpi {keyword}*\n> {}\n",
            pick_hash(UMUM, hash_str(keyword), 1)
        );
    } else {
        txt += &format!("> Ditemukan: *{} hasil*\n\n", hasil.len());
        for (i, (_, label, tafsir)) in hasil.iter().take(10).enumerate() {
            txt += &format!("*{}. {label}*\n> {tafsir}\n\n", i + 1);
        }
        if hasil.len() > 10 {
            txt += &format!("_...dan {} hasil lainnya_", hasil.len() - 10);
        }
    }
    ctx.reply(txt).await
}

async fn potensipenyakit(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((tgl, bln, thn)) = parse_date(&ctx.args) else {
        ctx.reply(format!(
            "🏥 *ᴘᴏᴛᴇɴsɪ ᴘᴇɴʏᴀᴋɪᴛ*\n\n> Format: tgl bln thn\n\n`Contoh: {}potensipenyakit 12 05 1998`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    };
    // Elemen wu xing dari tahun lahir (siklus batang langit).
    let elemen = ["Logam", "Logam", "Air", "Air", "Kayu", "Kayu", "Api", "Api", "Tanah", "Tanah"]
        [((thn - 4).rem_euclid(10)) as usize];
    const AREA_JAGA: &[&str] = &[
        "Pencernaan dan pola makan: hindari makan terlalu larut dan pedas berlebihan.",
        "Kualitas tidur dan stres: atur jam tidur, kurangi begadang.",
        "Punggung dan postur: rajin gerak, jangan duduk terlalu lama.",
        "Mata dan kepala: istirahatkan mata dari layar secara berkala.",
        "Sendi dan otot: pemanasan sebelum olahraga berat.",
        "Tekanan darah dan jantung: kurangi garam, rutin jalan kaki.",
        "Kulit dan alergi: cukup minum air dan jaga kebersihan.",
        "Pernafasan: hindari asap rokok dan udara kotor.",
    ];
    let seed = hash_str(&format!("{tgl}-{bln}-{thn}"));
    ctx.reply(format!(
        "🏥 *ᴘᴏᴛᴇɴsɪ ᴘᴇɴʏᴀᴋɪᴛ*\n\n> Tanggal: *{tgl}-{bln}-{thn}*\n\n📊 *ᴇʟᴇᴍᴇɴ:*\n{elemen}\n\n⚠️ *ᴀʀᴇᴀ ʏᴀɴɢ ᴘᴇʀʟᴜ ᴅɪᴊᴀɢᴀ:*\n{}\n\n> _Hiburan semata, bukan diagnosa medis. Keluhan kesehatan periksakan ke dokter._",
        pick_hash(AREA_JAGA, seed, 1),
    ))
    .await
}

// ---------------------------------------------------------------------------
// fun_manual.rs: mimpi, soulmatch, suit, tebakangka (tanpa koin/db/timer).
// sulap tidak dibawa (trik kick member).
// ---------------------------------------------------------------------------

const DREAM_LEVELS: &[&str] = &["Lucid ✨", "Mystic 🌟", "Ethereal 💫", "Divine 🌙", "Legendary 🎇"];
const DREAM_QUALITIES: &[&str] = &["Peaceful 😌", "Adventure 🚀", "Mystical 🔮", "Prophecy 📖", "Epic 🗺️"];
const DREAM_ELEMENTS: &[&str] = &[
    "🌊 Lautan Kristal Bercahaya",
    "🌈 Pelangi Mengambang",
    "🌺 Taman Melayang",
    "⭐ Konstelasi Hidup",
    "🌙 Bulan Kembar",
    "🏰 Kastil Awan",
    "🌋 Gunung Prisma",
    "🎭 Theater Bayangan",
];
const DREAM_EVENTS: &[&str] = &[
    "🦋 Kupu-kupu membawa pesan rahasia",
    "🎭 Topeng menari sendiri",
    "🌊 Hujan bintang jatuh ke laut",
    "🎪 Parade makhluk ajaib",
    "🌺 Bunga bernyanyi lagu kuno",
    "🎨 Lukisan menjadi hidup",
    "🎵 Musik terlihat sebagai warna",
    "⚡ Petir membentuk tangga ke langit",
];
const DREAM_ENCOUNTERS: &[&str] = &[
    "🐉 Naga Pelangi Bijaksana",
    "🧙‍♂️ Penyihir Bintang",
    "🦊 Rubah Spirit Sembilan Ekor",
    "🧝‍♀️ Peri Pembawa Mimpi",
    "🦁 Singa Kristal",
    "🐋 Paus Terbang Mistis",
    "🦅 Burung Phoenix Waktu",
    "🐢 Kura-kura Pembawa Dunia",
    "🦄 Unicorn Dimensi",
];
const DREAM_POWERS: &[&str] = &[
    "✨ Mengendalikan Waktu",
    "🌊 Berbicara dengan Elemen",
    "🎭 Shapeshifting",
    "🌈 Manipulasi Realitas",
    "👁️ Penglihatan Masa Depan",
    "🎪 Teleportasi Dimensi",
    "🌙 Penyembuhan Spiritual",
    "⚡ Energi Kosmik",
];
const DREAM_MESSAGES: &[&str] = &[
    "Perjalananmu akan membawa perubahan besar",
    "Rahasia kuno akan terungkap dalam waktu dekat",
    "Kekuatan tersembunyi akan segera bangkit",
    "Takdir baru menanti di horizon",
    "Koneksi spiritual akan menguat",
    "Transformasi besar akan terjadi",
    "Pencerahan akan datang dari arah tak terduga",
    "Misi penting akan segera dimulai",
];

/// Seed = jumlah charCode nama, sama seperti sumber.
fn name_seed(name: &str) -> u64 {
    name.chars().map(|c| c as u64).sum()
}

async fn mimpi(ctx: &Ctx) -> anyhow::Result<()> {
    let name = if ctx.text.trim().is_empty() {
        if !ctx.m.push_name.is_empty() {
            ctx.m.push_name.clone()
        } else if !ctx.m.sender_number.is_empty() {
            ctx.m.sender_number.clone()
        } else {
            "Penjelajah".to_owned()
        }
    } else {
        ctx.text.trim().to_owned()
    };
    let _ = ctx.m.react("🌙").await;
    // Sumber mengirim pesan pembuka lalu sleep 1,5 detik; di sini langsung hasil.
    let seed = name_seed(&name);
    let mut r = rng();
    let mut txt = String::from("╭═══❯ *🌙 DREAM WORLD* ❮═══\n");
    txt += &format!("│ 👤 *Explorer:* {name}\n");
    txt += &format!("│ ⭐ *Level:* {}\n", pick_seeded(DREAM_LEVELS, seed));
    txt += &format!("│ 💫 *Quality:* {}\n", pick_seeded(DREAM_QUALITIES, seed));
    txt += "│ 🌈 *Elements:*\n";
    for el in r.pick_multi(DREAM_ELEMENTS, 3) {
        txt += &format!("│ ├ {el}\n");
    }
    txt += "│ 🎪 *Events:*\n";
    for ev in r.pick_multi(DREAM_EVENTS, 2) {
        txt += &format!("│ ├ {ev}\n");
    }
    txt += "│ 🌟 *Encounters:*\n";
    for enc in r.pick_multi(DREAM_ENCOUNTERS, 2) {
        txt += &format!("│ ├ {enc}\n");
    }
    txt += "│ 💫 *Powers:*\n";
    for pow in r.pick_multi(DREAM_POWERS, 2) {
        txt += &format!("│ ├ {pow}\n");
    }
    txt += "│ 🔮 *Message:*\n";
    txt += &format!("│ {}\n", pick_seeded(DREAM_MESSAGES, seed));
    txt += "╰════════════════════";
    ctx.reply(txt).await
}

const SOUL_ELEMENTS: &[&str] =
    &["Api 🔥", "Air 💧", "Tanah 🌍", "Angin 🌪️", "Petir ⚡", "Es ❄️", "Cahaya ✨", "Bayangan 🌑"];
const SOUL_ZODIAC: &[&str] = &[
    "♈ Aries", "♉ Taurus", "♊ Gemini", "♋ Cancer", "♌ Leo", "♍ Virgo", "♎ Libra", "♏ Scorpio",
    "♐ Sagittarius", "♑ Capricorn", "♒ Aquarius", "♓ Pisces",
];
const SOUL_TYPES: &[&str] = &[
    "Pemimpin Yang Berani", "Penyeimbang Bijaksana", "Kreator Ekspresif", "Pembangun Solid",
    "Petualang Bebas", "Pelindung Setia", "Pemikir Mistis", "Penakluk Kuat", "Humanitarian Murni",
];

fn soul_data(name: &str, seed: u64) -> (&'static str, &'static str, &'static str) {
    let name_val: u64 = name.to_lowercase().chars().map(|c| c as u64).sum();
    (
        SOUL_ELEMENTS[((name_val + seed) % SOUL_ELEMENTS.len() as u64) as usize],
        SOUL_ZODIAC[((name_val + seed * 2) % SOUL_ZODIAC.len() as u64) as usize],
        SOUL_TYPES[((name_val + seed * 3) % SOUL_TYPES.len() as u64) as usize],
    )
}

fn match_description(score: u64) -> &'static str {
    match score {
        90..=u64::MAX => "💫 Takdir Sejati",
        80..=89 => "✨ Harmoni Sempurna",
        70..=79 => "🌟 Koneksi Kuat",
        60..=69 => "⭐ Potensi Bagus",
        50..=59 => "🌙 Perlu Perjuangan",
        _ => "🌑 Tantangan Berat",
    }
}

fn reading(score: u64) -> &'static str {
    if score >= 80 {
        "Jiwa kalian memiliki koneksi yang sangat istimewa dan langka. Takdir telah merencanakan pertemuan ini."
    } else if score >= 60 {
        "Ada chemistry yang kuat di antara kalian. Perbedaan kalian justru menciptakan harmoni."
    } else if score >= 40 {
        "Butuh waktu untuk saling memahami. Setiap tantangan akan memperkuat ikatan kalian."
    } else {
        "Perbedaan signifikan dalam energi jiwa. Butuh banyak adaptasi dan pengertian."
    }
}

/// Skor soulmatch sumber: (jumlah charCode dua nama % 51) + 50.
fn soul_score(nama1: &str, nama2: &str) -> u64 {
    let combined = format!("{}{}", nama1.to_lowercase(), nama2.to_lowercase());
    let base: u64 = combined.chars().map(|c| c as u64).sum();
    (base % 51) + 50
}

async fn soulmatch(ctx: &Ctx) -> anyhow::Result<()> {
    let text = ctx.text.trim();
    if text.is_empty() || !text.contains('|') {
        ctx.reply(
            "💫 *sᴏᴜʟ ᴍᴀᴛᴄʜ*\n\n> Cek kecocokan jiwa 2 orang!\n\n*Format:*\n> `.soulmatch nama1|nama2`\n\n*Contoh:*\n> `.soulmatch Raiden|Mei`",
        )
        .await?;
        return Ok(());
    }
    let parts: Vec<&str> = text.split('|').map(str::trim).collect();
    let nama1 = parts[0];
    let nama2_owned = parts[1..].join("|");
    let nama2 = nama2_owned.trim();
    if nama1.is_empty() || nama2.is_empty() {
        ctx.reply(format!(
            "❌ Masukkan 2 nama dengan format: `{}soulmatch nama1|nama2`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let _ = ctx.m.react("🕕").await;
    let now = now_ms();
    let soul1 = soul_data(nama1, now % 100);
    let soul2 = soul_data(nama2, (now + 50) % 100);
    let compatibility = soul_score(nama1, nama2);

    let mut txt = String::from("╭═══❯ *💫 SOUL MATCH* ❮═══\n│\n");
    txt += &format!("│ 👤 *{nama1}*\n");
    txt += &format!("│ ├ 🔮 Soul: {}\n", soul1.2);
    txt += &format!("│ ├ 🌟 Element: {}\n", soul1.0);
    txt += &format!("│ └ 🎯 Zodiac: {}\n", soul1.1);
    txt += "│\n";
    txt += &format!("│ 👤 *{nama2}*\n");
    txt += &format!("│ ├ 🔮 Soul: {}\n", soul2.2);
    txt += &format!("│ ├ 🌟 Element: {}\n", soul2.0);
    txt += &format!("│ └ 🎯 Zodiac: {}\n", soul2.1);
    txt += "│\n";
    txt += "│ 💕 *COMPATIBILITY*\n";
    txt += &format!("│ ├ 📊 Score: *{compatibility}%*\n");
    txt += &format!("│ └ 🎭 Status: {}\n", match_description(compatibility));
    txt += "│\n";
    txt += "│ 🔮 *Reading:*\n";
    txt += &format!("│ {}\n", reading(compatibility));
    txt += "│\n╰════════════════════";
    ctx.reply(txt).await?;
    let _ = ctx.m.react("✅").await;
    Ok(())
}

const SUIT_CHOICES: &[&str] = &["batu", "gunting", "kertas"];

fn suit_emoji(c: &str) -> &'static str {
    match c {
        "batu" => "🪨 Batu",
        "gunting" => "✂️ Gunting",
        _ => "📄 Kertas",
    }
}

/// Hasil suit dari sudut pandang pemain.
fn suit_status(pick: &str, bot_pick: &str) -> &'static str {
    if bot_pick == pick {
        "SERI 🤝"
    } else if matches!(
        (pick, bot_pick),
        ("batu", "gunting") | ("gunting", "kertas") | ("kertas", "batu")
    ) {
        "MENANG 🎉"
    } else {
        "KALAH 😢"
    }
}

async fn suit(ctx: &Ctx) -> anyhow::Result<()> {
    // Taruhan koin sumber dibuang; argumen kedua (taruhan) diabaikan.
    let pick = ctx
        .args
        .first()
        .map(|a| a.to_lowercase())
        .unwrap_or_default();
    if !SUIT_CHOICES.contains(&pick.as_str()) {
        ctx.reply(format!(
            "✌️ *SUIT BATU GUNTING KERTAS*\n\n> Format: `{}suit <batu/gunting/kertas>`\n> Contoh: `{}suit gunting`",
            prefix(ctx),
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let bot_pick = rng().pick(SUIT_CHOICES);
    ctx.reply(format!(
        "✌️ *HASIL SUIT*\n\n• *Kamu*: {}\n• *Bot*: {}\n• *Status*: {}",
        suit_emoji(&pick),
        suit_emoji(bot_pick),
        suit_status(&pick, bot_pick)
    ))
    .await
}

async fn tebakangka(ctx: &Ctx) -> anyhow::Result<()> {
    // Hadiah koin sumber dibuang.
    let guess = ctx
        .args
        .first()
        .and_then(|a| a.parse::<i64>().ok())
        .unwrap_or(0);
    if !(1..=10).contains(&guess) {
        ctx.reply(format!(
            "🎲 *TEBAK ANGKA (1 - 10)*\n\n> Pilih angka antara 1 sampai 10.\n> Contoh: `{}tebakangka 5`",
            prefix(ctx)
        ))
        .await?;
        return Ok(());
    }
    let secret = i64::from(rng().range(1, 10));
    if guess == secret {
        ctx.reply(format!(
            "🎉 *TEBAKAN TEPAT!*\n\n• *Tebakanmu*: {guess}\n• *Angka Bot*: {secret}\n> Gacor! 🔥"
        ))
        .await
    } else {
        ctx.reply(format!(
            "❌ *BELUM TEPAT!*\n\n• *Tebakanmu*: {guess}\n• *Angka Bot*: {secret}\n> Coba lagi di putaran berikutnya!"
        ))
        .await
    }
}

// ---------------------------------------------------------------------------
// Entry point.
// ---------------------------------------------------------------------------

/// Tangani perintah bila termasuk paket ini. Ok(true) = ditangani.
pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if let Some(spec) = FUN_SPECS
        .iter()
        .find(|s| s.name == cmd || s.aliases.contains(&cmd))
    {
        run_fun(ctx, spec).await?;
        return Ok(true);
    }
    if let Some(spec) = CEK_SPECS
        .iter()
        .find(|s| s.name == cmd || s.aliases.contains(&cmd))
    {
        run_cek(ctx, spec).await?;
        return Ok(true);
    }
    match cmd {
        "cekjodoh" | "jodoh" | "match" => cekjodoh(ctx).await?,
        "artinama" | "namameaning" | "artinamaku" => artinama(ctx).await?,
        "zodiak" | "horoscope" | "ramalan" => zodiak(ctx).await?,
        "kecocokannamapasangan" => kecocokannamapasangan(ctx).await?,
        "nomerhoki" => nomerhoki(ctx).await?,
        "ramalanjodoh" => ramalanjodoh(ctx).await?,
        "sifatusahabisnis" => sifatusahabisnis(ctx).await?,
        "tafsirmimpi" => tafsirmimpi(ctx).await?,
        "potensipenyakit" => potensipenyakit(ctx).await?,
        "mimpi" | "dream" | "dreamworld" => mimpi(ctx).await?,
        "soulmatch" => soulmatch(ctx).await?,
        "suit" | "rps" | "batuguntingkertas" | "janken" => suit(ctx).await?,
        "tebakangka" | "guessnum" | "angkahoki" => tebakangka(ctx).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_counts_and_commands_unique() {
        assert_eq!(FUN_SPECS.len(), 12);
        assert_eq!(CEK_SPECS.len(), 43);
        let mut sorted = COMMANDS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), COMMANDS.len(), "COMMANDS ada duplikat");
        for spec in FUN_SPECS {
            assert!(COMMANDS.contains(&spec.name));
            for alias in spec.aliases {
                assert!(COMMANDS.contains(alias), "alias {alias} hilang");
            }
        }
        for spec in CEK_SPECS {
            assert!(COMMANDS.contains(&spec.name));
            for alias in spec.aliases {
                assert!(COMMANDS.contains(alias), "alias {alias} hilang");
            }
        }
    }

    #[test]
    fn fun_render_q_a_b() {
        let akankah = FUN_SPECS.iter().find(|s| s.name == "akankah").unwrap();
        assert_eq!(
            akankah.render("akankah aku sukses?", 0),
            "akankah aku sukses??\n*Ya, pasti akan terjadi!*"
        );
        let rate = FUN_SPECS.iter().find(|s| s.name == "rate").unwrap();
        assert_eq!(
            rate.render("rate wajahku", 0),
            "Rating dari aku: *10/10*\nSempurna! Nggak ada duanya!"
        );
        // extras kosong -> {b} jadi string kosong, bukan panik.
        assert!(!akankah.render("akankah x", 3).contains("{b}"));
    }

    #[test]
    fn cek_reply_buckets_and_persona() {
        let baik = CEK_SPECS.iter().find(|s| s.name == "cekbaik").unwrap();
        assert_eq!(
            baik.reply_for(90, [0, 0], "628111", true),
            "Hai @628111\n    \nTingkat kebaikan kamu *90%*\n```Mantappp! kamu adalah orang paling Baik di dunia ini! 😇✨```"
        );
        assert!(baik.reply_for(29, [0, 0], "628222", false).contains("*29%*"));
        let sisa = CEK_SPECS.iter().find(|s| s.name == "ceksisaumur").unwrap();
        assert!(sisa
            .reply_for(41, [5, 7], "628111", true)
            .contains("*41 Tahun 5 Bulan 7 Hari*"));
        let persona = CEK_SPECS
            .iter()
            .find(|s| s.name == "cekkepribadian")
            .unwrap();
        assert!(persona
            .reply_for(0, [0, 0], "628111", true)
            .contains("INTJ - The Architect"));
    }

    #[test]
    fn rng_bounds_and_pick_multi_unique() {
        let mut r = Rng(0x1234_5678_9abc_def1);
        for _ in 0..1000 {
            assert!(r.below(10) < 10);
            assert!((20..=99).contains(&r.range(20, 99)));
        }
        assert_eq!(r.below(0), 0);
        let picked = r.pick_multi(DREAM_ELEMENTS, 3);
        assert_eq!(picked.len(), 3);
        let mut dedup = picked.clone();
        dedup.sort_unstable();
        dedup.dedup();
        assert_eq!(dedup.len(), 3);
        // pick_seeded deterministik.
        assert_eq!(pick_seeded(DREAM_LEVELS, 42), pick_seeded(DREAM_LEVELS, 42));
    }

    #[test]
    fn zodiac_boundaries() {
        assert_eq!(zodiac_of(21, 3), "aries");
        assert_eq!(zodiac_of(20, 3), "pisces");
        assert_eq!(zodiac_of(19, 4), "aries");
        assert_eq!(zodiac_of(20, 4), "taurus");
        assert_eq!(zodiac_of(22, 12), "capricorn");
        assert_eq!(zodiac_of(19, 1), "capricorn");
        assert_eq!(zodiac_of(20, 1), "aquarius");
        assert_eq!(zodiac_of(1, 1), "capricorn");
        for z in ZODIACS {
            assert!(COMMANDS.contains(&"zodiak"));
            assert!(!z.name.is_empty());
        }
    }

    #[test]
    fn parse_date_validation() {
        let ok = vec!["29".into(), "2".into(), "2000".into()];
        assert_eq!(parse_date(&ok), Some((29, 2, 2000)));
        // 1900 bukan tahun kabisat, 29 Feb invalid.
        let bad_leap = vec!["29".into(), "2".into(), "1900".into()];
        assert_eq!(parse_date(&bad_leap), None);
        let bad_day = vec!["31".into(), "4".into(), "2000".into()];
        assert_eq!(parse_date(&bad_day), None);
        let bad_month = vec!["1".into(), "13".into(), "2000".into()];
        assert_eq!(parse_date(&bad_month), None);
        let short = vec!["1".into(), "1".into()];
        assert_eq!(parse_date(&short), None);
        let junk = vec!["a".into(), "b".into(), "c".into()];
        assert_eq!(parse_date(&junk), None);
    }

    #[test]
    fn weton_anchor_and_known_day() {
        // Jangkar proklamasi: Jumat Legi, neptu 6+5=11.
        assert_eq!(weton(17, 8, 1945), ("Jumat", "Legi", 11));
        // 20-12-2026 hari Minggu.
        assert_eq!(weton(20, 12, 2026).0, "Minggu");
        // Pasaran berputar tiap 5 hari.
        assert_eq!(weton(22, 8, 1945).1, "Legi");
    }

    #[test]
    fn deterministic_scores_in_range() {
        assert_eq!(cocok_score("Putu", "Keyla"), cocok_score("Keyla", "Putu"));
        assert!((35..=100).contains(&cocok_score("Putu", "Keyla")));
        assert!((50..=100).contains(&soul_score("Raiden", "Mei")));
        assert_eq!(hash_str("Budi"), hash_str("budi"));
    }

    #[test]
    fn suit_and_jid_helpers() {
        assert_eq!(suit_status("batu", "gunting"), "MENANG 🎉");
        assert_eq!(suit_status("batu", "kertas"), "KALAH 😢");
        assert_eq!(suit_status("kertas", "kertas"), "SERI 🤝");
        assert_eq!(jid_number("628123:4@s.whatsapp.net"), "628123");
        assert_eq!(jid_number("628123@s.whatsapp.net"), "628123");
    }
}
