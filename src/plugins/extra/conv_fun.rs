//! Batch A konversi 788 plugin JS (fun/cek/game) — lokal semua,
//! tanpa API/endpoint luar. Dataset teks tertanam, sesi game dan
//! status pacaran/gacha di memori modul (OnceLock<Mutex<..>>),
//! jadi reset saat bot restart (plugin JS aslinya memakai db
//! persisten untuk pasangan; di sini sengaja in-memory dulu).
//!
//! WIRING KOORDINATOR:
//! 1. `pub mod conv_fun;` + panggil `conv_fun::run(ctx)` di
//!    extra/mod.rs. CATATAN KONFLIK: alias "bucin" saat ini milik
//!    cekbucin di fun_pack — kalau conv_fun dipanggil SESUDAH
//!    fun_pack, .bucin tetap cek persen dan kata-kata bucin hanya
//!    jalan lewat .gombal/.love/.romantis. Panggil conv_fun
//!    sebelum fun_pack bila .bucin mau jadi kata-kata bucin.
//! 2. handle.rs `needs_meta`: tambah "siapa" | "top" | "top5" |
//!    "toplist" | "tod" | "spin" | "putarbotol" | "todgame" |
//!    "sulap" | "magic" | "magictrick" agar ctx.participants,
//!    ctx.is_admin, ctx.bot_admin terisi di grup.
//! 3. Opsional: panggil `conv_fun::answer_hook(&state, &m)` di
//!    handle.rs sejajar family100_hook agar jawaban kuis bisa
//!    diketik langsung tanpa prefix. Tanpa hook pun .jawab jalan.
//!
//! Dilewati dari daftar A: werewolf + wwkill/wwprotect/wwsee/
//! wwsorcerer (multiplayer kompleks), minecraft/fisch/kyubigame/
//! dino-youhu/ttc-youhu/_youhu-rich (API game eksternal),
//! waifuaction/husbuaction (aksi intim; gacha-nya sendiri jalan
//! sebagai kartu teks karakter dewasa saja).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use whatsapp_rust::prelude::*;

use crate::core::serialize::Msg;
use crate::lib::handle::Ctx;
use crate::lib::setup;
use crate::state::AppState;

pub const COMMANDS: &[&str] = &[
    // cek
    "cekfemboy", "femboy",
    "cekowner", "ownerinfo",
    "cekpartner", "partnerinfo",
    "cekprem", "cekpremium", "preminfo",
    // fun teks
    "bucin", "gombal", "love", "romantis",
    "cekkhodam", "khodam", "cekhodam",
    "cekpacar", "pacar", "pasangan", "gebetan",
    "confess", "confession", "menfess", "anonim",
    "fuckmylife", "fml",
    "gachahusbu", "gachasuami", "husbuku", "suamiku", "tinggalinhusbu",
    "gachawaifu", "gachaistri", "waifuku", "istriku", "tinggalinwaifu",
    "gay", "howgay",
    "puisi", "puisiku", "sajak",
    "renungan", "motivasi", "mutiara",
    "senja", "katacinta", "romanticquotes",
    // fun grup / hubungan
    "siapa",
    "top", "top5", "toplist",
    "tod", "spin", "putarbotol", "todgame",
    "sulap", "magic", "magictrick",
    "tembak", "nembak", "propose",
    "terima", "accept",
    "tolak", "reject",
    "putus", "breakup", "cerai",
    // game kuis
    "asahotak", "asah", "quiz",
    "caklontong", "cak", "lontong",
    "kataacak", "ka", "acakkata",
    "riddle", "rd", "tebaktebak", "riddles",
    "siapakahaku", "whoami",
    "susunkata", "susun", "scramble",
    "tebakbendera", "tbendera", "flag",
    "tebakdrakor", "drakor", "kdrama",
    "tebakepep", "tebakff", "tebakfreefire",
    "tebakfilm", "tf", "guessmovie",
    "tebakgambar", "tg", "guessimage",
    "tebakhewan", "th", "guessanimal",
    "tebakjkt48", "jkt48", "jkt",
    "tebakkalimat", "tkl", "peribahasa",
    "tebakkata", "tk", "guessword",
    "tebakkimia", "kimia", "chemistry", "unsur",
    "tebaklagu", "guesssong",
    "tebaklirik",
    "tebakmakanan", "makanan", "food",
    "tebaknegara", "tn", "guesscountry",
    "tebakprofesi", "tp", "guessjob",
    "tebaktebakan", "tbt", "tebak2an", "receh",
    "tekateki", "teka",
    "jawab", "hintgame", "nyerahgame",
    // game papan vs bot
    "tictactoe", "ttt", "xo",
    "ulartangga", "ut", "snakeladder",
    "dadu",
];

/// Baris menu untuk koordinator: (command, deskripsi).
pub const MENU: &[(&str, &str)] = &[
    (".bucin", "Kata-kata bucin/romantis acak"),
    (".puisi", "Puisi Indonesia acak"),
    (".senja", "Kata-kata senja romantis"),
    (".renungan", "Renungan/motivasi acak"),
    (".fuckmylife", "Cerita FML receh acak"),
    (".cekkhodam", "Cek khodam kamu/orang lain"),
    (".cekpacar", "Cek status hubungan seseorang"),
    (".cekfemboy", "Cek persen femboy (fun)"),
    (".gay", "Cek persen gay (fun, diri sendiri/nama)"),
    (".cekowner", "Cek apakah user owner bot"),
    (".cekprem", "Cek status premium user"),
    (".cekpartner", "Cek detail pasangan user"),
    (".confess", "Kirim pesan anonim: .confess nomor|pesan"),
    (".gachawaifu", "Gacha waifu (kartu teks)"),
    (".gachahusbu", "Gacha husbu (kartu teks)"),
    (".siapa", "Pilih member acak: .siapa <kategori>"),
    (".top", "Top 5 member acak: .top <kategori>"),
    (".tod", "Truth or Dare, botol diputar ke member acak"),
    (".tembak", "Tembak seseorang: .tembak @tag"),
    (".terima", "Terima tembakan yang masuk"),
    (".tolak", "Tolak tembakan yang masuk"),
    (".putus", "Putus dari pasangan"),
    (".sulap", "Sulap menghilangkan member (admin, kick)"),
    (".asahotak", "Game asah otak"),
    (".caklontong", "Game cak lontong receh"),
    (".siapakahaku", "Tebak dari deskripsi"),
    (".susunkata", "Susun kata dari huruf acak"),
    (".kataacak", "Susun huruf acak jadi kata"),
    (".riddle", "Riddle/tebak-tebakan"),
    (".tekateki", "Teka-teki tradisional"),
    (".tebaktebakan", "Tebak-tebakan receh"),
    (".tebakbendera", "Tebak negara dari bendera"),
    (".tebakhewan", "Tebak nama hewan"),
    (".tebaknegara", "Tebak nama negara"),
    (".tebakmakanan", "Tebak nama makanan"),
    (".tebakprofesi", "Tebak nama profesi"),
    (".tebakkimia", "Tebak unsur kimia"),
    (".tebakfilm", "Tebak judul film"),
    (".tebaklagu", "Tebak judul lagu"),
    (".tebaklirik", "Tebak judul lagu dari lirik"),
    (".tebakgambar", "Tebak kata dari emoji"),
    (".tebakkalimat", "Tebak peribahasa rumpang"),
    (".tebakkata", "Tebak kata dari petunjuk"),
    (".tebakjkt48", "Tebak member JKT48"),
    (".tebakdrakor", "Tebak judul drama Korea"),
    (".tebakepep", "Tebak karakter Free Fire"),
    (".jawab", "Jawab kuis yang berjalan: .jawab <jawaban>"),
    (".hintgame", "Petunjuk jawaban kuis"),
    (".nyerahgame", "Menyerah dari kuis"),
    (".tictactoe", "TicTacToe lawan bot: .tictactoe <1-9>"),
    (".ulartangga", "Ular tangga lawan bot, lempar .dadu"),
];

// ---------------------------------------------------------------------------
// Helper acak & persen deterministik
// ---------------------------------------------------------------------------

static RNG_COUNTER: AtomicU64 = AtomicU64::new(0);

fn rand_u64() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let n = RNG_COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut x = nanos ^ n ^ 0xD1B5_4A32_D192_ED03;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

fn pick_idx(len: usize) -> usize {
    (rand_u64() % len.max(1) as u64) as usize
}

fn pick(list: &'static [&'static str]) -> &'static str {
    list[pick_idx(list.len())]
}

/// Hash FNV-1a stabil: nama yang sama selalu dapat persen yang sama.
fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.trim().to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    // Finalizer xorshift agar persen tersebar rata.
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h
}

fn percent_for(seed: &str) -> u32 {
    (hash_str(seed) % 101) as u32
}

fn bar(pct: u32) -> String {
    let filled = (pct / 10) as usize;
    format!("{}{}", "█".repeat(filled), "░".repeat(10 - filled))
}

/// Nama tampilan pengirim.
fn sender_name(ctx: &Ctx) -> String {
    if ctx.m.push_name.trim().is_empty() {
        ctx.m.sender_number.clone()
    } else {
        ctx.m.push_name.clone()
    }
}

/// Target dari mention pertama / quoted / argumen nomor.
/// Balik (jid_string, nomor).
fn target_of(ctx: &Ctx) -> Option<(String, String)> {
    if let Some(m) = ctx.m.mentioned_jid.first() {
        let num = m.split('@').next().unwrap_or("").to_string();
        if !num.is_empty() {
            return Some((m.clone(), num));
        }
    }
    if let Some(q) = &ctx.m.quoted {
        if !q.sender.is_empty() {
            let num = q.sender.split('@').next().unwrap_or("").to_string();
            if !num.is_empty() {
                return Some((q.sender.clone(), num));
            }
        }
    }
    let digits: String = ctx
        .args
        .first()
        .map(|a| a.chars().filter(|c| c.is_ascii_digit()).collect())
        .unwrap_or_default();
    if digits.len() >= 8 {
        return Some((format!("{digits}@s.whatsapp.net"), digits));
    }
    None
}

/// Label target untuk teks cek: nama bebas dari argumen, atau
/// @nomor bila mention/quote, atau nama pengirim sendiri.
fn cek_label(ctx: &Ctx) -> (String, String, Option<String>) {
    // (label, seed_persen, jid_mention)
    if let Some((jid, num)) = target_of(ctx) {
        return (format!("@{num}"), num, Some(jid));
    }
    let text = ctx.text.trim();
    if !text.is_empty() {
        return (text.to_string(), text.to_string(), None);
    }
    let name = sender_name(ctx);
    let seed = if ctx.m.sender_number.is_empty() {
        name.clone()
    } else {
        ctx.m.sender_number.clone()
    };
    (name, seed, None)
}

async fn reply_mentions(ctx: &Ctx, text: String, mentions: Vec<String>) -> anyhow::Result<()> {
    if mentions.is_empty() {
        ctx.reply(text).await
    } else {
        setup::send_text_mentions(ctx.client(), ctx.chat(), &text, mentions).await
    }
}

// ---------------------------------------------------------------------------
// Dataset teks fun (lokal, ditulis ulang; bukan dari API neoxr dsb.)
// ---------------------------------------------------------------------------

const BUCIN: &[&str] = &[
    "Aku bukan pilot, tapi aku bisa buat hatimu terbang tinggi bersamaku 💕",
    "Kamu tau kenapa aku suka hujan? Karena hujan itu seperti kamu, sejuk di hati 🌧️",
    "Kamu adalah alasan kenapa aku senyum tanpa sebab 😊",
    "Kalau kamu bintang, aku mau jadi langit yang selalu nemenin kamu ✨",
    "Aku gak butuh GPS, karena hatiku udah nunjuk ke arahmu 💘",
    "Kamu tau bedanya kamu sama kopi? Kopi bikin melek, kamu bikin aku nggak bisa tidur mikirin kamu ☕",
    "Boleh pinjam hatimu? Janji bakal dijaga selamanya 💖",
    "Kalau cinta itu lagu, kamu adalah melodi terindahnya 🎵",
    "Aku butuh 3 hal: Matahari, Bulan, dan Kamu. Matahari untuk siang, Bulan untuk malam, Kamu untuk selamanya 🌙",
    "Kamu adalah puzzle terakhir yang kubutuhkan untuk melengkapi hidupku 🧩",
    "Capek-capek belajar, ujung-ujungnya yang aku hafal cuma senyummu.",
    "Kalau disuruh milih antara napas dan kamu, aku pilih napas terakhir buat nyebut namamu.",
    "Kamu itu kayak utang, selalu kepikiran dan nggak bisa dilupain.",
    "Aku rela jadi kucing, asal bisa tidur di pangkuanmu tiap hari.",
    "Bumi itu bulat, tapi duniaku cuma kamu.",
    "Jangan jauh-jauh, nanti aku kangen. Dekat-dekat aja, biar aku deg-degan.",
    "Kamu nggak capek lari-lari terus di pikiranku?",
    "Kalau kamu jadi jam, aku mau jadi jarumnya, biar selalu muter di sekelilingmu.",
    "Senyummu itu kayak wifi, bikin aku betah dan nggak mau pindah.",
    "Aku nggak pandai matematika, tapi aku tahu kita itu satu.",
    "Hujan-hujan gini enaknya meluk kamu, bukan meluk guling.",
    "Kamu itu spesial, sampai-sampai aku rela ngantre cuma buat lihat kamu lewat.",
    "Kalau rindu itu dosa, aku udah paling berdosa karena mikirin kamu terus.",
    "Namamu aku simpan di hati, bukan di kontak, biar nggak bisa dihapus siapa pun.",
    "Aku nggak butuh peta, soalnya tujuan hidupku cuma kamu.",
];

const PUISI: &[&str] = &[
    "Di ujung senja kutitip rindu,\nPada angin yang lewat perlahan.\nJika esok kau tak kembali,\nBiarlah doa yang menjagamu diam-diam.",
    "Hujan turun di kota kecil,\nMembasuh jalan yang pernah kita lalui.\nNamamu masih tinggal di sela gerimis,\nMeski langkahmu telah jauh pergi.",
    "Aku belajar dari daun gugur,\nBahwa jatuh bukan berarti kalah.\nKadang kita harus melepaskan,\nAgar musim baru bisa tumbuh.",
    "Malam ini bulan terlihat lelah,\nSeperti matamu yang menahan cerita.\nDuduklah sebentar di sampingku,\nKita diam saja, itu sudah cukup.",
    "Kopi pahit di meja kayu,\nKuteguk sambil menatap jendela.\nHidup memang tak selalu manis,\nTapi selalu ada alasan untuk bertahan.",
    "Jika aku adalah sungai,\nKau adalah muara yang kutuju.\nBerliku jalanku melewati batu,\nNamun akhirnya selalu padamu.",
    "Ibu, di dapur kecil itu,\nKau masak doa bersama nasi hangat.\nAku pergi jauh mengejar mimpi,\nMembawa bekal cintamu yang tak pernah basi.",
    "Pagi datang membawa embun,\nDan harapan yang kemarin tertunda.\nMari mulai lagi dari awal,\nDengan hati yang lebih lapang.",
    "Kita adalah dua garis sejajar,\nDekat tapi tak pernah bertemu.\nNamun dalam diam aku bersyukur,\nPernah berjalan searah denganmu.",
    "Di perpustakaan tua itu,\nKutemukan namamu di halaman terakhir.\nBuku boleh selesai kubaca,\nTapi kisah kita belum ingin kututup.",
    "Angin membawa kabar dari gunung,\nTentang dingin yang mengajari sabar.\nAku di sini menunggumu pulang,\nDengan secangkir teh dan cerita panjang.",
    "Jangan takut pada gelap,\nBintang justru lahir di sana.\nKegagalanmu hari ini,\nAdalah cahaya untuk esok hari.",
    "Seandainya waktu bisa kuputar,\nAku tetap memilih jalan ini.\nSebab semua luka yang kualami,\nMengantarkanku menjadi aku hari ini.",
    "Laut tak pernah menolak sungai,\nMeski airnya keruh dan lelah.\nBegitu pula hatiku padamu,\nSelalu terbuka, selalu menerima.",
    "Di stasiun terakhir itu,\nKita berpisah tanpa kata.\nKereta membawamu pergi,\nDan aku belajar ikhlas dari bunyi peluitnya.",
];

const SENJA: &[&str] = &[
    "Senja mengajarkan bahwa yang indah pun harus pamit, tapi selalu berjanji kembali esok hari. 🌇",
    "Di bawah langit jingga, aku belajar ikhlas: melepaskan bukan berarti berhenti mencintai.",
    "Kopi, senja, dan namamu — tiga hal yang selalu membuat soreku terasa pulang.",
    "Langit sore ini berwarna seperti hatiku saat melihatmu: hangat dan sedikit malu-malu.",
    "Senja tak pernah terburu-buru, ia tahu perpisahan yang indah butuh waktu.",
    "Kalau nanti kita berjauhan, tataplah senja. Kita melihat langit yang sama.",
    "Aku menitipkan rinduku pada matahari yang tenggelam, semoga sampai padamu sebelum malam.",
    "Senja adalah bukti bahwa akhir hari pun bisa seindah awalnya.",
    "Di tepi pantai saat senja, ombak berbisik: yang pergi akan kembali dengan cara yang berbeda.",
    "Warnamu seperti senja, tak bisa kugenggam tapi selalu kutunggu.",
    "Sore ini aku duduk sendiri, ditemani langit yang perlahan meredup dan kenangan yang tak ikut padam.",
    "Senja mengingatkan: jangan simpan kata sayang terlalu lama, hari cepat berganti.",
    "Matahari pamit dengan indah, semoga kita pun begitu bila harus berpisah.",
    "Di antara jingga dan ungu, ada namamu yang selalu kusebut dalam doa.",
    "Senja terbaik adalah yang kulihat bersamamu, meski tanpa kata.",
    "Langit sore ini melukis wajahmu di awan, lalu menghapusnya perlahan. Kejam, tapi indah.",
    "Aku suka senja karena ia jujur: datang sebentar, memberi warna, lalu pergi tanpa drama.",
    "Bila rindumu seberat senja, biarlah aku jadi malam yang menampungnya.",
    "Senja di kotamu dan kotaku sama, hanya kita yang belum satu tempat.",
    "Pulanglah sebelum gelap, kata senja. Tapi hatiku selalu pulang padamu.",
];

const RENUNGAN: &[&str] = &[
    "Tidak ada jalan pintas menuju tempat yang layak dituju. Pelan bukan berarti tertinggal. 🌱",
    "Kesabaran bukan soal menunggu, tapi soal sikap selama menunggu.",
    "Hari yang berat bukan tanda hidupmu buruk, itu tanda kamu sedang bertumbuh.",
    "Berhenti membandingkan bab pertama hidupmu dengan bab kesepuluh orang lain.",
    "Yang kamu tanam hari ini dengan air mata, kelak kamu panen dengan syukur.",
    "Istirahat itu bukan menyerah. Bahkan matahari pun terbenam setiap hari.",
    "Jangan takut gagal, takutlah tidak pernah mencoba sama sekali.",
    "Rezeki tidak pernah tertukar, tugasmu hanya berusaha dan berdoa.",
    "Kebaikan kecil yang konsisten lebih berarti daripada niat besar yang tak pernah jalan.",
    "Maafkan dirimu yang kemarin, dia hanya tahu sebatas yang dia bisa saat itu.",
    "Hidup bukan lomba lari, ini perjalanan pulang. Nikmati langkahmu.",
    "Ketika satu pintu tertutup, jangan terus menatapnya sampai melewatkan pintu lain yang terbuka.",
    "Syukur mengubah apa yang kita punya menjadi cukup.",
    "Tidak semua yang hilang adalah kerugian, kadang itu penyelamatan.",
    "Fokus pada proses, hasil akan mengikuti dengan caranya sendiri.",
    "Orang kuat bukan yang tak pernah jatuh, tapi yang selalu bangkit sekali lagi.",
    "Doa yang belum terkabul bukan ditolak, mungkin sedang disiapkan yang lebih baik.",
    "Jaga hatimu dari iri, karena iri mencuri bahagiamu sendiri.",
    "Mulai saja dulu, sempurna itu urusan nanti.",
    "Waktu tidak menyembuhkan segalanya, tapi waktu mengajarkan cara berdamai.",
];

const FML: &[&str] = &[
    "Hari ini aku pede banget presentasi, ternyata mikrofonku mati dari awal. FML.",
    "Udah lari-lari ngejar bus, busnya berhenti... terus jalan lagi pas aku sampai pintu. FML.",
    "Aku kirim stiker ke grup keluarga, ternyata stikernya yang paling absurd. FML.",
    "Baterai HP 1%, charger ketinggalan, dan aku lagi di tengah jalan. FML.",
    "Aku bilang 'otw' padahal masih rebahan. Yang nunggu ternyata udah di depan rumah. FML.",
    "Ujian open book, bukunya ketinggalan. FML.",
    "Aku menabung sebulan buat sepatu impian, besoknya diskon 50%. FML.",
    "Chat panjang lebar ke gebetan, dibalas 'oh'. FML.",
    "Aku bangun pagi buat olahraga, ujung-ujungnya tidur lagi sampai siang. FML.",
    "Mie instan terakhirku dimakan adik tanpa izin. FML.",
    "Aku kira hari ini libur, ternyata masuk dan aku telat dua jam. FML.",
    "Foto profil baru kupasang, yang komen cuma ibuku: 'nak, itu foto kapan?' FML.",
    "Aku hemat-hemat uang jajan, lalu dompetku hilang. FML.",
    "WiFi mati tepat saat boss terakhir tinggal sedikit HP-nya. FML.",
    "Aku latihan nyanyi seminggu, pas tampil yang keluar suara fals. FML.",
    "Payung kubawa tiap hari, pas hujan deras justru ketinggalan. FML.",
    "Aku diet mulai Senin, Seninnya ada traktiran. FML.",
    "Kunci motor kucari ke mana-mana, ternyata di kantong sendiri. FML.",
    "Aku sok jago masak buat teman, nasinya jadi bubur. FML.",
    "Alarm kubikin lima, yang bangun malah tetangga. FML.",
];

const TRUTH: &[&str] = &[
    "Siapa orang terakhir yang kamu chat sebelum pesan ini?",
    "Apa rahasia terbesar yang belum pernah kamu ceritakan pada siapa pun di grup ini?",
    "Kalau wajib menikah dengan salah satu member grup ini, siapa yang kamu pilih? Tag orangnya!",
    "Pernahkah kamu menyukai seseorang di grup ini tapi tidak berani mengungkapkannya?",
    "Apa hal paling memalukan yang pernah terjadi padamu di depan umum?",
    "Sebutkan 3 hal yang paling kamu benci dari dirimu sendiri.",
    "Kalau bisa kembali ke masa lalu, momen memalukan apa yang ingin kamu ubah?",
    "Siapa mantan terindahmu? Kenapa putus?",
    "Pernahkah kamu berbohong ke orang tua demi bolos? Ceritakan!",
    "Apa hal paling konyol yang pernah kamu cari di history pencarianmu?",
    "Siapa member grup ini yang menurutmu paling asik, dan siapa paling ngeselin?",
    "Kapan terakhir kali kamu menangis dan apa alasannya?",
    "Pernah ketahuan stalking sosmed orang? Siapa?",
    "Apa kebohongan terbesar yang pernah kamu ucapkan ke sahabatmu?",
    "Kalau HP-mu dicek sekarang, aplikasi apa yang paling bikin kamu deg-degan?",
    "Siapa crush pertamamu dan bagaimana kabarnya sekarang?",
    "Apa kebiasaan anehmu yang tidak diketahui orang lain?",
    "Pernah pura-pura sakit biar tidak masuk? Kapan terakhir?",
];

const DARE: &[&str] = &[
    "Kirim foto selfie dengan gaya paling jelek sekarang juga ke grup!",
    "Kirim VN nyanyi reff 'Balonku Ada Lima' tapi semua vokal diganti jadi 'O'.",
    "Pakai foto profil wajah jelekmu selama 1 jam penuh!",
    "Kirim VN bilang 'Mewing mewing sigma skibidi' dengan nada serius ke grup.",
    "Spam 5 stiker paling absurd yang kamu punya ke grup ini sekarang.",
    "Ubah bio WhatsApp kamu menjadi 'Saya badut ancol' selama 1 hari.",
    "Kirim gombalan paling maut ke salah satu member grup ini!",
    "Buat puisi alay tentang ayam goreng, bacakan lewat VN!",
    "Ketik 'Aku ini sebenernya alien' dan tag 3 orang secara acak di grup ini.",
    "Sebutkan nama lengkapmu dengan suara berteriak di VN!",
    "Tiru gaya bicara admin grup lewat VN selama 30 detik!",
    "Kirim foto makanan terakhir yang kamu makan, tanpa filter!",
    "Tulis status WhatsApp 'Aku sayang grup ini' dan biarkan 30 menit. SS ke grup!",
    "Nyanyikan lagu anak-anak pilihan grup lewat VN, full satu bait!",
    "Ganti nama tampilanmu jadi 'Anak Hilang' selama 1 jam!",
    "Kirim VN ketawa paling lebay yang kamu bisa, minimal 10 detik!",
];

/// (nama khodam, arti) — sebagian dari dataset plugin JS aslinya.
const KHODAM: &[(&str, &str)] = &[
    ("Harimau Putih", "Kamu kuat dan berani seperti harimau, pendahulumu mewariskan kekuatan besar padamu."),
    ("Lampu Tertidur", "Terlihat ngantuk tapi selalu memberikan cahaya yang hangat."),
    ("Panda Ompong", "Kamu menggemaskan dan selalu membuat orang tersenyum dengan keanehanmu."),
    ("Bebek Karet", "Kamu tenang dan ceria, menghadapi gelombang masalah dengan senyum."),
    ("Kucing Kulkas", "Kamu misterius dan selalu ada di tempat yang tak terduga."),
    ("Sabun Wangi", "Kamu selalu membawa keharuman dan kesegaran di mana pun berada."),
    ("Semut Kecil", "Kamu pekerja keras dan selalu bisa diandalkan."),
    ("Cupcake Pelangi", "Kamu manis dan penuh warna, membawa kebahagiaan ke mana-mana."),
    ("Robot Mini", "Kamu canggih dan siap membantu dengan kecerdasan tinggi."),
    ("Ikan Terbang", "Kamu unik dan penuh kejutan, selalu melampaui batasan."),
    ("Ayam Goreng", "Kamu selalu disukai dan dinanti banyak orang."),
    ("Kecoa Terbang", "Kamu selalu mengagetkan dan bikin heboh seisi ruangan."),
    ("Kambing Ngebor", "Kamu unik dan selalu bikin orang tertawa."),
    ("Kerupuk Renyah", "Kamu selalu bikin suasana jadi lebih seru."),
    ("Celengan Babi", "Kamu selalu menyimpan kejutan di dalam dirimu."),
    ("Lemari Tua", "Kamu penuh cerita dan kenangan masa lalu."),
    ("Kopi Susu", "Kamu manis dan selalu bikin semangat orang di sekitarmu."),
    ("Sapu Lidi", "Kamu kuat dan bisa diandalkan membersihkan masalah."),
    ("Indomie Goreng", "Selalu bikin kenyang dan bahagia."),
    ("Es Krim Meleleh", "Selalu mencairkan suasana dengan rasa manis."),
    ("Lem Super", "Selalu lengket dalam situasi yang rumit."),
    ("Kecap Manis", "Selalu memberikan sentuhan manis dalam hidup."),
    ("Kopi Tumpah", "Selalu bersemangat, tapi kadang berantakan."),
    ("Kucing Kampung", "Selalu mandiri dan penuh petualangan."),
    ("Jamu Pahit", "Selalu memberi kekuatan meski tak enak di awal."),
    ("Teh Celup", "Selalu memberikan rasa hangat di hati."),
    ("Motor Astrea", "Selalu setia dan bandel."),
    ("Tahu Bulat", "Selalu enak di segala suasana."),
    ("Nasi Uduk", "Selalu cocok di segala waktu."),
    ("Singa Bermahkota", "Kamu lahir sebagai pemimpin, penuh kekuatan dan kebijaksanaan."),
    ("Macan Kumbang", "Kamu misterius dan kuat, waspada seperti macan."),
    ("Kuda Emas", "Kamu berharga dan kuat, siap berlari menuju kesuksesan."),
    ("Elang Biru", "Kamu punya visi tajam dan melihat peluang dari jauh."),
    ("Naga Pelangi", "Kamu tangguh dan siap melindungi orang tersayang."),
    ("Gajah Putih", "Kamu bijaksana dan berkeberanian besar."),
    ("Banteng Sakti", "Kamu kuat dan penuh semangat, tak takut rintangan."),
];

/// (nama, tier, bobot) — karakter dewasa saja, kartu teks.
const WAIFU: &[(&str, &str, u32)] = &[
    ("Nami", "Common", 50), ("Nico Robin", "Common", 50),
    ("Chizuru Mizuhara", "Common", 50), ("Lucy Heartfilia", "Common", 50),
    ("Erza Scarlet", "Common", 50), ("Ruka Sarashina", "Common", 50),
    ("Yor Forger", "Epic", 15), ("Makima", "Epic", 15),
    ("Hu Tao", "Epic", 15), ("Raiden Shogun", "Epic", 15),
    ("Furina", "Epic", 15), ("Ganyu", "Epic", 15),
    ("Kafka", "Epic", 15), ("Elaina", "Epic", 15),
    ("Saber (Artoria)", "Legendary", 5), ("Frieren", "Legendary", 5),
    ("Hoshino Ai", "Legendary", 5), ("Eula", "Legendary", 5),
    ("Rias Gremory", "Legendary", 5), ("Akeno Himejima", "Legendary", 5),
    ("Esdeath", "Legendary", 5),
];

const HUSBU: &[(&str, &str, u32)] = &[
    ("Loid Forger", "Common", 50), ("Sanji", "Rare", 30),
    ("Roronoa Zoro", "Rare", 30), ("Diluc", "Rare", 30),
    ("Kamisato Ayato", "Rare", 30), ("Tengen Uzui", "Rare", 30),
    ("Kyojuro Rengoku", "Rare", 30),
    ("Levi Ackerman", "Epic", 15), ("Itachi Uchiha", "Epic", 15),
    ("Kakashi Hatake", "Epic", 15), ("Zhongli", "Epic", 15),
    ("Tartaglia (Childe)", "Epic", 15), ("Neuvillette", "Epic", 15),
    ("Jing Yuan", "Epic", 15), ("Dan Heng", "Epic", 15),
    ("Aventurine", "Epic", 15), ("Kaeya", "Epic", 15),
    ("Gojo Satoru", "Legendary", 5), ("Ryomen Sukuna", "Legendary", 5),
    ("Toji Fushiguro", "Legendary", 5), ("Gilgamesh", "Legendary", 5),
    ("Sesshomaru", "Legendary", 5), ("Alhaitham", "Legendary", 5),
    ("Dazai Osamu", "Legendary", 5),
];

fn gacha_pick(list: &'static [(&'static str, &'static str, u32)]) -> (&'static str, &'static str) {
    let total: u32 = list.iter().map(|e| e.2).sum();
    let mut roll = (rand_u64() % total.max(1) as u64) as u32;
    for e in list {
        if roll < e.2 {
            return (e.0, e.1);
        }
        roll -= e.2;
    }
    (list[0].0, list[0].1)
}

// ---------------------------------------------------------------------------
// Bank soal kuis: (soal, jawaban yang diterima)
// ---------------------------------------------------------------------------

type Bank = &'static [(&'static str, &'static [&'static str])];

const BANK_ASAHOTAK: Bank = &[
    ("Ayah Budi punya 5 anak: Nana, Nene, Nini, Nono, dan siapa anak kelimanya?", &["budi"]),
    ("Berapa hasil 8 + 8 ÷ 8 + 8 × 8 - 8?", &["65"]),
    ("Sebuah kereta listrik berjalan ke utara, asapnya ke arah mana?", &["tidak ada asap", "tidak berasap", "ga ada asap", "nggak ada asap"]),
    ("Ada 3 apel di meja, kamu ambil 2. Berapa apel yang kamu punya?", &["2", "dua"]),
    ("Bulan apa yang punya 28 hari?", &["semua bulan", "semuanya", "semua"]),
    ("Kalau 5 mesin membuat 5 barang dalam 5 menit, berapa menit 100 mesin membuat 100 barang?", &["5", "5 menit", "lima menit"]),
    ("Dokter memberi 3 pil, diminum tiap 30 menit. Berapa lama sampai pil habis?", &["60 menit", "1 jam", "satu jam"]),
    ("Apa yang selalu naik tapi tidak pernah turun?", &["umur", "usia"]),
    ("Semakin banyak diambil, semakin besar jadinya. Apa itu?", &["lubang"]),
    ("Kata apa yang selalu salah diucapkan semua orang?", &["salah"]),
    ("Berapa banyak tanah dalam lubang berukuran 2x2x2 meter?", &["tidak ada", "0", "nol", "kosong"]),
    ("Aku punya kota tapi tak ada rumah, punya hutan tapi tak ada pohon. Aku apa?", &["peta"]),
    ("Hari apa yang datang setelah Selasa dan sebelum Kamis?", &["rabu"]),
    ("Berapa sisi yang dimiliki lingkaran?", &["2", "dua", "dalam dan luar"]),
    ("Seekor kucing punya 3 anak: Mimi, Momo, dan siapa nama induknya?", &["kucing", "mama kucing", "induk kucing"]),
    ("Angka 6 kalau dibalik jadi angka berapa?", &["9", "sembilan"]),
];

const BANK_CAKLONTONG: Bank = &[
    ("Kenapa pohon kelapa di depan rumah harus ditebang?", &["karena tidak bisa dicabut", "gabisa dicabut", "tidak bisa dicabut"]),
    ("Kuda apa yang bisa terbang?", &["kuda lumping", "kudalumping"]),
    ("Kenapa burung terbang ke selatan saat musim dingin?", &["karena kalau jalan kaki kejauhan", "kejauhan", "capek jalan"]),
    ("Bebek apa yang jalannya selalu muter ke kiri?", &["bebek dikunci stang", "bebek kunci stang"]),
    ("Kenapa superman bajunya ketat?", &["karena ukurannya s", "ukuran s", "salah ukuran"]),
    ("Ikan apa yang bisa terbang?", &["ikan terbang", "lele lawar", "ikan lele lawar"]),
    ("Kenapa orang botak selalu senang?", &["karena tidak pernah pusing mikirin rambut", "ga pusing", "tidak pusing"]),
    ("Telor apa yang paling sangar?", &["telor asin", "telur asin"]),
    ("Kenapa matahari tenggelam?", &["karena tidak bisa berenang", "gabisa berenang", "tidak bisa berenang"]),
    ("Ayam apa yang paling besar?", &["ayam semesta", "ayamsemesta"]),
    ("Kenapa kucing kalau dikejar anjing selalu berhenti?", &["karena anjingnya capek", "capek", "anjing capek"]),
    ("Sate apa yang bisa terbang?", &["satelit"]),
    ("Kenapa badak kulitnya tebal?", &["karena kalau tipis masuk angin", "masuk angin"]),
    ("Pintu apa yang didorong tidak bisa dibuka?", &["pintu yang tulisannya geser", "pintu geser"]),
    ("Kenapa nyamuk bunyinya nging?", &["karena dia pakai knalpot racing", "knalpot racing"]),
    ("Kopi apa yang tidak bisa diminum?", &["kopi paste", "copypaste", "copy paste"]),
];

const BANK_SIAPAKAH: Bank = &[
    ("Aku adalah presiden pertama Indonesia, dijuluki Bapak Proklamator. Siapakah aku?", &["soekarno", "sukarno", "ir soekarno"]),
    ("Aku ilmuwan yang menemukan teori relativitas, rambutku acak-acakan. Siapakah aku?", &["albert einstein", "einstein"]),
    ("Aku pelukis Mona Lisa dari Italia. Siapakah aku?", &["leonardo da vinci", "da vinci"]),
    ("Aku pahlawan wanita dari Jepara yang memperjuangkan emansipasi. Siapakah aku?", &["kartini", "ra kartini", "raden ajeng kartini"]),
    ("Aku penemu lampu pijar yang praktis dari Amerika. Siapakah aku?", &["thomas edison", "edison", "thomas alva edison"]),
    ("Aku adalah hewan berkantung dari Australia yang melompat. Siapakah aku?", &["kanguru", "kangguru"]),
    ("Aku planet merah tetangga Bumi. Siapakah aku?", &["mars"]),
    ("Aku gunung tertinggi di dunia. Siapakah aku?", &["everest", "gunung everest"]),
    ("Aku sungai terpanjang di dunia yang mengalir di Mesir. Siapakah aku?", &["nil", "sungai nil"]),
    ("Aku penulis novel Laskar Pelangi. Siapakah aku?", &["andrea hirata"]),
    ("Aku adalah ibukota negara Jepang. Siapakah aku?", &["tokyo"]),
    ("Aku alat musik tradisional Jawa dari bambu yang digoyang. Siapakah aku?", &["angklung"]),
    ("Aku adalah raja hutan dengan surai lebat. Siapakah aku?", &["singa"]),
    ("Aku penemu telepon. Siapakah aku?", &["alexander graham bell", "graham bell", "bell"]),
    ("Aku adalah samudra terluas di Bumi. Siapakah aku?", &["pasifik", "samudra pasifik"]),
];

const BANK_RIDDLE: Bank = &[
    ("Aku punya leher tapi tak punya kepala. Aku apa?", &["botol"]),
    ("Semakin kering aku, semakin basah jadinya. Aku apa?", &["handuk"]),
    ("Aku bisa dipegang tapi tak bisa disentuh. Aku apa?", &["napas", "nafas"]),
    ("Apa yang punya mata tapi tidak bisa melihat?", &["jarum"]),
    ("Aku selalu di depanmu tapi tak pernah bisa kamu lihat. Aku apa?", &["masa depan"]),
    ("Apa yang pecah begitu kamu menyebut namanya?", &["keheningan", "kesunyian", "diam"]),
    ("Aku punya tangan tapi tak bisa bertepuk. Aku apa?", &["jam", "jam dinding"]),
    ("Semakin banyak ada aku, semakin sedikit kamu melihat. Aku apa?", &["kegelapan", "gelap"]),
    ("Apa yang berjalan dengan kaki di kepala?", &["kutu"]),
    ("Aku ringan seperti bulu, tapi orang terkuat pun tak bisa menahanku lama. Aku apa?", &["napas", "nafas"]),
    ("Punya gigi tapi tak bisa menggigit. Aku apa?", &["sisir"]),
    ("Apa yang bisa kamu tangkap tapi tak bisa kamu lempar?", &["flu", "pilek", "masuk angin"]),
    ("Aku punya kunci tapi tak bisa membuka pintu. Aku apa?", &["piano"]),
    ("Semakin kamu ambil dariku, semakin besar aku. Aku apa?", &["lubang"]),
    ("Apa yang milikmu tapi lebih sering dipakai orang lain?", &["nama", "namamu"]),
];

const BANK_TEKATEKI: Bank = &[
    ("Buah apa yang durhaka?", &["melon kundang", "melon"]),
    ("Hewan apa yang paling kurang ajar?", &["kutu rambut", "kutu"]),
    ("Kalau gajah jadi ayam, lalu singa jadi ayam, maka ayam jadi apa?", &["jadi banyak", "banyak"]),
    ("Monyet apa yang menyebalkan?", &["monyet yang ga bisa diam", "monyet ribut"]),
    ("Benda apa yang kalau dipotong malah makin tinggi?", &["celana", "celana panjang"]),
    ("Kenapa pohon mangga di depan rumah kalau ditebang pasti robohnya ke mana?", &["ke tanah", "tanah"]),
    ("Apa bahasa Jepangnya tukang jahit?", &["takashimura", "taka shimura"]),
    ("Bahasa Arabnya nenek-nenek naik motor?", &["waswasinah", "was wasinah"]),
    ("Hewan apa yang namanya dua huruf?", &["udang", "u dang"]),
    ("Kalau ada 10 burung di pohon, ditembak 1, sisa berapa?", &["habis", "0", "nol", "tidak ada"]),
    ("Tahu apa yang paling besar?", &["tahu sumedang", "tahu isi dunia"]),
    ("Kenapa anak kodok suka loncat-loncat?", &["karena kakinya panjang", "kaki panjang"]),
    ("Apa bedanya sarung sama kotak?", &["sarung bisa dikotakin kotak tidak bisa disarungin", "kotak gabisa disarungin"]),
    ("Pisang apa yang bisa dimakan kulitnya?", &["pisang goreng", "pisang coklat"]),
    ("Kenapa kucing kalau mandi tidak pakai sabun?", &["karena sudah dijilat", "dijilat"]),
];

const BANK_TEBAKTEBAKAN: Bank = &[
    ("Kecil-kecil jadi kawan, besar jadi lawan. Apa itu?", &["api"]),
    ("Dibeli hitam, dipakai merah, dibuang abu-abu. Apa itu?", &["arang"]),
    ("Punya kaki tapi tak bisa jalan. Apa itu?", &["meja", "kursi"]),
    ("Makin diisi makin ringan. Apa itu?", &["balon"]),
    ("Bisa naik bisa turun, tapi tidak pernah bergerak. Apa itu?", &["tangga"]),
    ("Selalu datang tapi tidak pernah tiba. Apa itu?", &["besok", "hari esok"]),
    ("Apa yang ada di ujung langit?", &["huruf t", "t"]),
    ("Dua kali di pagi hari, sekali di siang, tak pernah di malam. Apa itu?", &["huruf a", "a"]),
    ("Makanan apa yang paling pedas di dunia?", &["merica", "cabe rawit", "cabai"]),
    ("Hewan apa yang selalu salah?", &["kancil", "kancil selalu salah"]),
    ("Benda apa yang lebih berguna setelah pecah?", &["telur", "telor"]),
    ("Apa yang bisa berkeliling dunia sambil tetap di pojok?", &["perangko"]),
    ("Susu apa yang paling enak?", &["susu kental manis", "susukambing"]),
    ("Kenapa donat bolong tengahnya?", &["karena kalau tidak bolong namanya bakpao", "jadi bakpao"]),
    ("Apa yang hitam saat bersih dan putih saat kotor?", &["papan tulis"]),
];

const BANK_BENDERA: Bank = &[
    ("🇮🇩 Bendera negara apa ini?", &["indonesia"]),
    ("🇯🇵 Bendera negara apa ini?", &["jepang"]),
    ("🇰🇷 Bendera negara apa ini?", &["korea selatan", "korea"]),
    ("🇲🇾 Bendera negara apa ini?", &["malaysia"]),
    ("🇸🇬 Bendera negara apa ini?", &["singapura", "singapore"]),
    ("🇹🇭 Bendera negara apa ini?", &["thailand"]),
    ("🇻🇳 Bendera negara apa ini?", &["vietnam"]),
    ("🇵🇭 Bendera negara apa ini?", &["filipina", "philippines"]),
    ("🇺🇸 Bendera negara apa ini?", &["amerika", "amerika serikat", "usa"]),
    ("🇬🇧 Bendera negara apa ini?", &["inggris", "britania raya", "united kingdom"]),
    ("🇫🇷 Bendera negara apa ini?", &["prancis", "perancis"]),
    ("🇩🇪 Bendera negara apa ini?", &["jerman"]),
    ("🇮🇹 Bendera negara apa ini?", &["italia"]),
    ("🇪🇸 Bendera negara apa ini?", &["spanyol"]),
    ("🇧🇷 Bendera negara apa ini?", &["brasil", "brazil"]),
    ("🇦🇺 Bendera negara apa ini?", &["australia"]),
    ("🇨🇳 Bendera negara apa ini?", &["china", "tiongkok", "cina"]),
    ("🇮🇳 Bendera negara apa ini?", &["india"]),
    ("🇷🇺 Bendera negara apa ini?", &["rusia", "russia"]),
    ("🇨🇦 Bendera negara apa ini?", &["kanada", "canada"]),
];

const BANK_HEWAN: Bank = &[
    ("Hewan berkantung yang melompat, dari Australia. Hewan apa?", &["kanguru", "kangguru"]),
    ("Hewan terbesar di dunia yang hidup di laut. Hewan apa?", &["paus biru", "paus"]),
    ("Burung yang tidak bisa terbang, hidup di Antartika, jalannya lucu. Hewan apa?", &["penguin"]),
    ("Hewan berleher sangat panjang pemakan daun akasia. Hewan apa?", &["jerapah"]),
    ("Kucing besar berbelang oranye hitam dari Sumatra. Hewan apa?", &["harimau", "harimau sumatra"]),
    ("Hewan lambat yang membawa rumahnya di punggung. Hewan apa?", &["siput", "bekicot"]),
    ("Hewan bertanduk satu, langka, dari Ujung Kulon. Hewan apa?", &["badak", "badak jawa"]),
    ("Primata besar berbulu oranye dari Kalimantan. Hewan apa?", &["orangutan", "orang utan"]),
    ("Hewan yang berubah warna mengikuti lingkungan. Hewan apa?", &["bunglon"]),
    ("Burung pemangsa bermata tajam, simbol negara. Hewan apa?", &["elang"]),
    ("Hewan berkaki delapan pembuat jaring. Hewan apa?", &["laba laba", "labalaba"]),
    ("Ikan buas bergigi tajam, raja lautan. Hewan apa?", &["hiu"]),
    ("Hewan yang tidur bergelantungan terbalik di gua. Hewan apa?", &["kelelawar"]),
    ("Hewan darat terbesar dengan belalai. Hewan apa?", &["gajah"]),
    ("Reptil terbesar dari Komodo. Hewan apa?", &["komodo", "biawak komodo"]),
    ("Hewan hitam putih pemakan bambu dari China. Hewan apa?", &["panda"]),
];

const BANK_NEGARA: Bank = &[
    ("Negara dengan ibukota Tokyo. Negara apa?", &["jepang"]),
    ("Negara dengan ibukota Seoul. Negara apa?", &["korea selatan", "korea"]),
    ("Negara dengan menara Eiffel. Negara apa?", &["prancis", "perancis"]),
    ("Negara dengan ibukota Canberra. Negara apa?", &["australia"]),
    ("Negara terluas di dunia. Negara apa?", &["rusia", "russia"]),
    ("Negara dengan penduduk terbanyak di dunia saat ini. Negara apa?", &["india"]),
    ("Negara dengan ibukota Bangkok. Negara apa?", &["thailand"]),
    ("Negara kepulauan dengan ibukota Manila. Negara apa?", &["filipina"]),
    ("Negara dengan piramida Giza. Negara apa?", &["mesir"]),
    ("Negara dengan ibukota Ottawa. Negara apa?", &["kanada", "canada"]),
    ("Negara asal pizza dan pasta. Negara apa?", &["italia"]),
    ("Negara dengan ibukota Berlin. Negara apa?", &["jerman"]),
    ("Negara dengan tembok raksasa. Negara apa?", &["china", "tiongkok", "cina"]),
    ("Negara dengan ibukota Kuala Lumpur. Negara apa?", &["malaysia"]),
    ("Negara kota kecil di ujung Semenanjung Malaya. Negara apa?", &["singapura", "singapore"]),
    ("Negara dengan patung Liberty. Negara apa?", &["amerika", "amerika serikat"]),
];

const BANK_MAKANAN: Bank = &[
    ("Makanan khas Padang, daging dimasak santan sampai kering dan hitam. Makanan apa?", &["rendang"]),
    ("Makanan dari beras ketan berisi ayam, dibungkus daun pisang. Makanan apa?", &["lemper"]),
    ("Makanan Jepang berupa nasi gulung dengan nori. Makanan apa?", &["sushi"]),
    ("Makanan Italia berupa adonan pipih dengan topping keju dan saus tomat. Makanan apa?", &["pizza"]),
    ("Sup daging berkuah bening khas Jawa Timur dengan kluwek hitam. Makanan apa?", &["rawon"]),
    ("Makanan khas Palembang dari ikan dan sagu, kuah cuko asam pedas. Makanan apa?", &["pempek", "empek empek"]),
    ("Gorengan dari kedelai fermentasi, lauk sejuta umat. Makanan apa?", &["tempe"]),
    ("Makanan berkuah santan kuning dengan ayam dan bihun. Makanan apa?", &["soto", "soto ayam"]),
    ("Bola-bola daging dalam kuah kaldu, favorit anak kos. Makanan apa?", &["bakso"]),
    ("Makanan khas Sunda dari sayuran mentah dan sambal. Makanan apa?", &["lalapan", "karedok", "lotek"]),
    ("Roti pipih khas India yang dimakan dengan kari. Makanan apa?", &["naan", "roti naan", "prata", "roti prata"]),
    ("Makanan Korea berupa kubis fermentasi pedas. Makanan apa?", &["kimchi"]),
    ("Jajanan pasar dari tepung beras dan gula merah cair, dibungkus daun pisang. Makanan apa?", &["klepon"]),
    ("Makanan khas Betawi dari nasi yang dimasak dengan santan dan rempah, lauk semur. Makanan apa?", &["nasi uduk"]),
    ("Mie kuah pedas khas Korea yang viral. Makanan apa?", &["ramyeon", "ramen", "samyang"]),
    ("Daging tusuk dibakar, saus kacang, khas Madura. Makanan apa?", &["sate", "sate ayam", "sate madura"]),
];

const BANK_PROFESI: Bank = &[
    ("Orang yang mengobati orang sakit di rumah sakit. Profesi apa?", &["dokter"]),
    ("Orang yang mengajar murid di sekolah. Profesi apa?", &["guru"]),
    ("Orang yang menerbangkan pesawat. Profesi apa?", &["pilot"]),
    ("Orang yang memadamkan kebakaran. Profesi apa?", &["pemadam kebakaran", "damkar"]),
    ("Orang yang membuat roti dan kue. Profesi apa?", &["baker", "tukang roti", "pembuat roti"]),
    ("Orang yang menangkap penjahat dan menjaga keamanan. Profesi apa?", &["polisi"]),
    ("Orang yang merancang bangunan. Profesi apa?", &["arsitek"]),
    ("Orang yang memotong dan menata rambut. Profesi apa?", &["barber", "tukang cukur", "kapster"]),
    ("Orang yang menulis berita untuk media. Profesi apa?", &["wartawan", "jurnalis", "reporter"]),
    ("Orang yang membela klien di pengadilan. Profesi apa?", &["pengacara", "advokat", "lawyer"]),
    ("Orang yang mengemudikan kapal laut. Profesi apa?", &["nahkoda", "kapten kapal"]),
    ("Orang yang menanam padi di sawah. Profesi apa?", &["petani"]),
    ("Orang yang menangkap ikan di laut. Profesi apa?", &["nelayan"]),
    ("Orang yang membuat program komputer. Profesi apa?", &["programmer", "developer"]),
    ("Orang yang memotret untuk pekerjaan. Profesi apa?", &["fotografer"]),
    ("Orang yang menjaga gawang dalam sepak bola. Profesi apa?", &["kiper", "penjaga gawang"]),
];

const BANK_KIMIA: Bank = &[
    ("Unsur dengan simbol H. Unsur apa?", &["hidrogen", "hydrogen"]),
    ("Unsur dengan simbol O, yang kita hirup untuk bernapas. Unsur apa?", &["oksigen", "oxygen"]),
    ("Unsur dengan simbol Au, logam mulia kuning. Unsur apa?", &["emas", "aurum"]),
    ("Unsur dengan simbol Ag, logam mulia putih. Unsur apa?", &["perak", "argentum"]),
    ("Unsur dengan simbol Fe, bahan utama baja. Unsur apa?", &["besi", "ferum"]),
    ("Unsur dengan simbol Na, ada di garam dapur. Unsur apa?", &["natrium", "sodium"]),
    ("Unsur dengan simbol Ca, penting untuk tulang. Unsur apa?", &["kalsium", "calcium"]),
    ("Unsur dengan simbol C, dasar semua kehidupan. Unsur apa?", &["karbon", "carbon"]),
    ("Unsur dengan simbol He, gas untuk balon terbang. Unsur apa?", &["helium"]),
    ("Unsur dengan simbol Cu, bahan kabel listrik. Unsur apa?", &["tembaga", "cuprum"]),
    ("Unsur dengan simbol Zn, pelapis anti karat. Unsur apa?", &["seng", "zink", "zinc"]),
    ("Unsur dengan simbol K, penting untuk pisang. Unsur apa?", &["kalium", "potassium"]),
    ("Unsur dengan simbol Pb, logam berat beracun. Unsur apa?", &["timbal", "plumbum"]),
    ("Unsur dengan simbol Al, logam ringan untuk kaleng. Unsur apa?", &["aluminium", "aluminum"]),
    ("Unsur dengan simbol N, gas terbanyak di udara. Unsur apa?", &["nitrogen"]),
    ("Unsur dengan simbol Cl, untuk membunuh kuman di kolam renang. Unsur apa?", &["klorin", "chlorine"]),
];

const BANK_FILM: Bank = &[
    ("Film tentang kapal mewah yang menabrak gunung es, kisah Jack dan Rose. Film apa?", &["titanic"]),
    ("Film Indonesia tentang geng motor Dilan dan Milea di Bandung. Film apa?", &["dilan", "dilan 1990"]),
    ("Film animasi tentang ikan badut yang mencari anaknya. Film apa?", &["finding nemo", "nemo"]),
    ("Film tentang penyihir muda berkacamata di sekolah Hogwarts. Film apa?", &["harry potter"]),
    ("Film superhero Marvel, tim Avengers melawan Thanos. Film apa?", &["avengers", "avengers endgame", "endgame"]),
    ("Film Korea tentang keluarga miskin yang menyusup ke rumah keluarga kaya. Film apa?", &["parasite", "parasit"]),
    ("Film tentang dinosaurus yang dihidupkan kembali di taman. Film apa?", &["jurassic park", "jurassic world"]),
    ("Film animasi tentang mainan koboi Woody dan Buzz. Film apa?", &["toy story"]),
    ("Film horor Indonesia tentang keluarga yang diteror setelah ibunya meninggal, judulnya diawali kata Pengabdi. Film apa?", &["pengabdi setan"]),
    ("Film tentang pencuri yang masuk ke mimpi orang. Film apa?", &["inception"]),
    ("Film animasi Jepang tentang gadis dan roh di pemandian. Film apa?", &["spirited away"]),
    ("Film tentang manusia laba-laba remaja dari Queens. Film apa?", &["spider man", "spiderman"]),
    ("Film Indonesia tentang 5 sahabat naik gunung Semeru. Film apa?", &["5 cm", "5cm"]),
    ("Film tentang raja singa kecil bernama Simba. Film apa?", &["the lion king", "lion king"]),
    ("Film tentang robot WALL·E dan EVE di luar angkasa. Film apa?", &["wall e", "walle"]),
    ("Film tentang agen rahasia Inggris berkode 007. Film apa?", &["james bond", "bond", "007"]),
];

const BANK_LAGU: Bank = &[
    ("Lagu anak-anak tentang hewan berkaki empat yang bunyinya 'meong'. Lagu apa?", &["kucingku belang tiga", "kucingku"]),
    ("Lagu kebangsaan Indonesia. Lagu apa?", &["indonesia raya"]),
    ("Lagu daerah Jawa Barat tentang... 'Manuk Dadali' itu tentang burung apa? Judul lagunya?", &["manuk dadali"]),
    ("Lagu Tulus tentang hati-hati di jalan. Lagu apa?", &["hati hati di jalan"]),
    ("Lagu Hindia yang viral, judulnya nama bulan... 'Secukupnya' atau 'Evaluasi'? Yang liriknya 'kapan terakhir kali kamu dapat tertidur tenang'. Lagu apa?", &["secukupnya"]),
    ("Lagu nasional tentang Garuda Pancasila. Lagu apa?", &["garuda pancasila"]),
    ("Lagu anak tentang bintang kecil di langit yang biru. Lagu apa?", &["bintang kecil"]),
    ("Lagu Sheila On 7 tentang 'dan bila esok datang kembali'. Lagu apa?", &["dan"]),
    ("Lagu Dewa 19 tentang 'aku bisa membuatmu jatuh cinta'. Lagu apa?", &["risalah hati"]),
    ("Lagu daerah Sumatera Utara tentang danau... 'Butet' atau 'Sigulempong'? Yang tentang anak perempuan. Lagu apa?", &["butet"]),
    ("Lagu anak tentang balon warna-warni yang meletus. Lagu apa?", &["balonku", "balonku ada lima"]),
    ("Lagu Noah/Ariel tentang 'dan terjadi lagi kisah lama yang terulang kembali'. Lagu apa?", &["menghapus jejakmu"]),
    ("Lagu nasional ciptaan Ibu Sud tentang tanah airku. Lagu apa?", &["tanah airku"]),
    ("Lagu Fiersa Besari tentang menabung rindu untuk seseorang yang jauh. Lagu apa?", &["celengan rindu"]),
    ("Lagu anak tentang cicak di dinding yang diam-diam merayap. Lagu apa?", &["cicak cicak di dinding", "cicak di dinding"]),
];

const BANK_LIRIK: Bank = &[
    ("'Hati-hati di jalan...' — judul lagunya apa?", &["hati hati di jalan"]),
    ("'Kau adalah darahku, kau adalah jantungku...' — judul lagunya apa?", &["separuh aku"]),
    ("'Bintang kecil di langit yang biru, amat banyak menghias angkasa...' — judul lagunya apa?", &["bintang kecil"]),
    ("'Indonesia tanah airku, tanah tumpah darahku...' — judul lagunya apa?", &["indonesia raya"]),
    ("'Dan bila esok datang kembali, seperti sedia kala...' — judul lagunya apa?", &["dan"]),
    ("'Aku bisa membuatmu jatuh cinta kepadaku meski kau tak cinta...' — judul lagunya apa?", &["risalah hati"]),
    ("'Balonku ada lima, rupa-rupa warnanya...' — judul lagunya apa?", &["balonku", "balonku ada lima"]),
    ("'Cicak-cicak di dinding, diam-diam merayap...' — judul lagunya apa?", &["cicak cicak di dinding", "cicak di dinding"]),
    ("'Tanah airku tidak kulupakan, kan terkenang selama hidupku...' — judul lagunya apa?", &["tanah airku"]),
    ("'Garuda Pancasila, akulah pendukungmu...' — judul lagunya apa?", &["garuda pancasila"]),
    ("'Kasih ibu kepada beta, tak terhingga sepanjang masa...' — judul lagunya apa?", &["kasih ibu"]),
    ("'Pelangi-pelangi alangkah indahmu, merah kuning hijau...' — judul lagunya apa?", &["pelangi pelangi", "pelangi"]),
    ("'Naik-naik ke puncak gunung, tinggi-tinggi sekali...' — judul lagunya apa?", &["naik naik ke puncak gunung", "naik ke puncak gunung"]),
    ("'Dua mata saya, hidung saya satu...' — judul lagunya apa?", &["dua mata saya"]),
    ("'Lihat kebunku penuh dengan bunga...' — judul lagunya apa?", &["lihat kebunku", "kebunku"]),
];

const BANK_GAMBAR: Bank = &[
    ("🍎📱 Tebak kata/frasa dari emoji ini!", &["apple", "iphone", "apel"]),
    ("🌙⭐ Tebak kata dari emoji ini!", &["bulan bintang", "malam berbintang", "bulan dan bintang"]),
    ("🐱🐶 Tebak frasa dari emoji ini!", &["kucing dan anjing", "anjing kucing", "tom and jerry"]),
    ("🔥💧 Tebak frasa dari emoji ini!", &["api dan air", "air api"]),
    ("🍚🍗 Tebak makanan dari emoji ini!", &["nasi ayam", "ayam goreng", "nasi ayam goreng"]),
    ("☕🍰 Tebak frasa dari emoji ini!", &["kopi dan kue", "ngopi", "coffee cake"]),
    ("🏠🌳 Tebak kata dari emoji ini!", &["rumah pohon", "pekarangan", "halaman rumah"]),
    ("🚗💨 Tebak kata dari emoji ini!", &["mobil ngebut", "ngebut", "balapan"]),
    ("📚✏️ Tebak kata dari emoji ini!", &["belajar", "sekolah", "menulis"]),
    ("🎂🎉 Tebak acara dari emoji ini!", &["ulang tahun", "pesta ulang tahun"]),
    ("🌧️☂️ Tebak kata dari emoji ini!", &["hujan", "musim hujan"]),
    ("🐟🌊 Tebak frasa dari emoji ini!", &["ikan di laut", "ikan laut"]),
    ("👑🦁 Tebak frasa dari emoji ini!", &["raja singa", "lion king"]),
    ("🍜🥢 Tebak makanan dari emoji ini!", &["mie", "ramen", "mie ayam"]),
    ("⚽🏆 Tebak acara dari emoji ini!", &["piala dunia", "sepak bola", "juara bola"]),
    ("❤️💔 Tebak kata dari emoji ini!", &["patah hati", "galau", "putus cinta"]),
];

const BANK_KALIMAT: Bank = &[
    ("Lengkapi peribahasa: 'Air beriak tanda tak ___'", &["dalam"]),
    ("Lengkapi peribahasa: 'Bagai pinang dibelah ___'", &["dua"]),
    ("Lengkapi peribahasa: 'Sambil menyelam minum ___'", &["air"]),
    ("Lengkapi peribahasa: 'Berat sama dipikul, ringan sama ___'", &["dijinjing"]),
    ("Lengkapi peribahasa: 'Ada udang di balik ___'", &["batu"]),
    ("Lengkapi peribahasa: 'Besar pasak daripada ___'", &["tiang"]),
    ("Lengkapi peribahasa: 'Kacang lupa kulitnya' artinya orang yang lupa... apa?", &["asal usul", "asal", "jasa orang"]),
    ("Lengkapi peribahasa: 'Seperti katak dalam ___'", &["tempurung"]),
    ("Lengkapi peribahasa: 'Sekali mendayung, dua tiga pulau ___'", &["terlampaui"]),
    ("Lengkapi peribahasa: 'Nasi sudah menjadi ___'", &["bubur"]),
    ("Lengkapi peribahasa: 'Tong kosong nyaring ___'", &["bunyinya", "bunyi"]),
    ("Lengkapi peribahasa: 'Bagai air di daun ___'", &["talas"]),
    ("Lengkapi peribahasa: 'Malu bertanya sesat di ___'", &["jalan"]),
    ("Lengkapi peribahasa: 'Hemat pangkal ___'", &["kaya"]),
    ("Lengkapi peribahasa: 'Rajin pangkal ___'", &["pandai"]),
    ("Lengkapi peribahasa: 'Bersatu kita teguh, bercerai kita ___'", &["runtuh"]),
];

const BANK_KATA: Bank = &[
    ("Petunjuk: benda untuk menulis di papan tulis, warnanya putih. Kata apa?", &["kapur"]),
    ("Petunjuk: alat kecil dari logam untuk membuka pintu. Kata apa?", &["kunci"]),
    ("Petunjuk: hewan peliharaan yang menggonggong. Kata apa?", &["anjing"]),
    ("Petunjuk: alat untuk melihat waktu di pergelangan tangan. Kata apa?", &["jam tangan", "arloji", "jam"]),
    ("Petunjuk: buah berwarna kuning, monyet suka. Kata apa?", &["pisang"]),
    ("Petunjuk: kendaraan roda dua bermesin. Kata apa?", &["motor", "sepeda motor"]),
    ("Petunjuk: tempat belajar anak-anak. Kata apa?", &["sekolah"]),
    ("Petunjuk: benda untuk melindungi dari hujan. Kata apa?", &["payung", "jas hujan"]),
    ("Petunjuk: alat musik petik berdawai enam. Kata apa?", &["gitar"]),
    ("Petunjuk: minuman hitam pahit penghilang kantuk. Kata apa?", &["kopi"]),
    ("Petunjuk: bagian tubuh untuk berpikir. Kata apa?", &["otak", "kepala"]),
    ("Petunjuk: benda bercahaya di langit malam selain bintang. Kata apa?", &["bulan"]),
    ("Petunjuk: alat untuk memotong kertas. Kata apa?", &["gunting"]),
    ("Petunjuk: tempat tinggal raja. Kata apa?", &["istana", "keraton"]),
    ("Petunjuk: hewan berkaki empat penghasil susu. Kata apa?", &["sapi"]),
    ("Petunjuk: benda untuk bercermin. Kata apa?", &["cermin", "kaca"]),
];

const BANK_JKT48: Bank = &[
    ("Member JKT48 dengan nama panggilan 'Zee'. Nama lengkapnya siapa?", &["azizi asadel", "azizi shafaa asadel"]),
    ("Member JKT48 dengan nama panggilan 'Freya'. Nama lengkapnya siapa?", &["freya jayawardana", "raisha syifa", "freyanashifa jayawardana"]),
    ("Member JKT48 dengan nama panggilan 'Shani'. Nama lengkapnya siapa?", &["shani indira natio", "shani indira"]),
    ("Member JKT48 dengan nama panggilan 'Gracia'. Nama lengkapnya siapa?", &["shania gracia", "gracia"]),
    ("Member JKT48 dengan nama panggilan 'Fiony'. Nama lengkapnya siapa?", &["fiony alveria tantri", "fiony alveria"]),
    ("Member JKT48 dengan nama panggilan 'Christy'. Nama lengkapnya siapa?", &["angelina christy", "christy"]),
    ("Member JKT48 dengan nama panggilan 'Marsha'. Nama lengkapnya siapa?", &["marsha lenathea lapian", "marsha lenathea"]),
    ("Member JKT48 dengan nama panggilan 'Indah'. Nama lengkapnya siapa?", &["indah cahya nabilla", "indah cahya"]),
    ("Member JKT48 dengan nama panggilan 'Muthe'. Nama lengkapnya siapa?", &["muthia azzahra", "muthe"]),
    ("Member JKT48 dengan nama panggilan 'Oniel'. Nama lengkapnya siapa?", &["cornelia vanisa", "oniel"]),
    ("Member JKT48 dengan nama panggilan 'Eli'. Nama lengkapnya siapa?", &["helisma putri", "helisma mauludzunia putri kurnia"]),
    ("Member JKT48 dengan nama panggilan 'Kathrina'. Nama lengkapnya siapa?", &["kathrina irene indarto putri", "kathrina irene"]),
    ("Member JKT48 dengan nama panggilan 'Jessi'. Nama lengkapnya siapa?", &["jessica chandra", "jessi"]),
    ("Member JKT48 dengan nama panggilan 'Flora'. Nama lengkapnya siapa?", &["flora shafiq", "flora"]),
    ("Member JKT48 dengan nama panggilan 'Lulu'. Nama lengkapnya siapa?", &["lulu salsabila", "lulu"]),
];

const BANK_DRAKOR: Bank = &[
    ("Drama Korea tentang permainan anak-anak mematikan demi hadiah uang. Judulnya apa?", &["squid game"]),
    ("Drama tentang kapten Korea Utara dan pewaris Korea Selatan yang jatuh cinta. Judulnya apa?", &["crash landing on you", "cloy"]),
    ("Drama tentang goblin abadi yang mencari pengantinnya. Judulnya apa?", &["goblin", "guardian the lonely and great god"]),
    ("Drama tentang tentara dan dokter di daerah konflik. Judulnya apa?", &["descendants of the sun", "dots"]),
    ("Drama tentang pemuda yang membuka bar di Itaewon. Judulnya apa?", &["itaewon class"]),
    ("Drama tentang pengacara mafia Italia di Korea. Judulnya apa?", &["vincenzo"]),
    ("Drama tentang hotel untuk para hantu. Judulnya apa?", &["hotel del luna"]),
    ("Drama tentang alien yang hidup 400 tahun dan aktris terkenal. Judulnya apa?", &["my love from the star"]),
    ("Drama nostalgia tentang lima sahabat di lingkungan Ssangmun-dong tahun 1988. Judulnya apa?", &["reply 1988"]),
    ("Drama tentang kencan buta dengan CEO perusahaan makanan. Judulnya apa?", &["business proposal", "a business proposal"]),
    ("Drama tentang pewaris konglomerat dan suaminya yang hampir bercerai. Judulnya apa?", &["queen of tears"]),
    ("Drama tentang gadis yang bisa kembali ke masa lalu dengan jam tangan. Judulnya apa?", &["lovely runner"]),
    ("Drama tentang zombie di era Joseon. Judulnya apa?", &["kingdom"]),
    ("Drama tentang lima dokter bersahabat di rumah sakit. Judulnya apa?", &["hospital playlist"]),
    ("Drama tentang pengacara autis yang jenius. Judulnya apa?", &["extraordinary attorney woo", "attorney woo"]),
];

const BANK_EPEP: Bank = &[
    ("Karakter Free Fire DJ terkenal dengan aura penyembuh. Siapa dia?", &["alok", "dj alok"]),
    ("Karakter Free Fire gadis sprinter yang larinya kencang. Siapa dia?", &["kelly"]),
    ("Karakter Free Fire samurai dengan armor menembus. Siapa dia?", &["hayato"]),
    ("Karakter Free Fire yang bisa membuat perisai gaya... kolaborasi dengan pesepak bola. Siapa dia?", &["chrono"]),
    ("Karakter Free Fire raja kera yang bisa menyamar jadi semak. Siapa dia?", &["wukong"]),
    ("Karakter Free Fire hacker yang bisa menandai musuh. Siapa dia?", &["moco"]),
    ("Karakter Free Fire gangster dengan HP tambahan saat mulai. Siapa dia?", &["antonio"]),
    ("Karakter Free Fire agen yang akurasinya meningkat saat scoped. Siapa dia?", &["laura"]),
    ("Karakter Free Fire yang membuat musuh tidak sadar saat ditembak. Siapa dia?", &["rafael"]),
    ("Karakter Free Fire pemain parkour dengan shotgun. Siapa dia?", &["jota"]),
    ("Karakter Free Fire pendekar pedang yang bisa membuat perisai. Siapa dia?", &["kenta"]),
    ("Karakter Free Fire penyanyi yang membuat dinding gloo hancur dengan gelombang suara. Siapa dia?", &["skyler"]),
    ("Karakter Free Fire yang bisa menghidupkan diri sendiri. Siapa dia?", &["dimitri"]),
    ("Karakter Free Fire gadis dengan mode ekstrem menambah HP dan damage. Siapa dia?", &["xayne"]),
    ("Karakter Free Fire yang menandai musuh dengan drone. Siapa dia?", &["homer"]),
    ("Karakter Free Fire pertama yang jadi ikon game ini, pria biasa. Siapa dia?", &["adam"]),
];

/// Kata untuk susunkata/kataacak.
const KATA_ACAK: &[&str] = &[
    "komputer", "sekolah", "jembatan", "matahari", "perpustakaan",
    "kebahagiaan", "persahabatan", "lingkungan", "pekerjaan", "makanan",
    "minuman", "kendaraan", "perjalanan", "pengalaman", "keberanian",
    "kesehatan", "pendidikan", "kecantikan", "keindahan", "kebenaran",
    "kucing", "anjing", "burung", "bunga", "pohon", "sungai", "gunung",
    "pantai", "hujan", "bintang", "bulan", "awan", "angin", "api",
    "air", "tanah", "batu", "kayu", "besi", "emas", "perak", "kaca",
    "kertas", "pensil", "buku", "meja", "kursi", "pintu", "jendela",
    "rumah", "jalan", "kota", "desa", "pasar", "taman", "kantor",
];

fn scramble(word: &str) -> String {
    let mut chars: Vec<char> = word.chars().collect();
    for _ in 0..10 {
        for i in (1..chars.len()).rev() {
            let j = pick_idx(i + 1);
            chars.swap(i, j);
        }
        let s: String = chars.iter().collect();
        if s != word {
            return s;
        }
    }
    chars.iter().rev().collect()
}

// ---------------------------------------------------------------------------
// State in-memory modul
// ---------------------------------------------------------------------------

#[derive(Default)]
struct RelState {
    /// nomor -> nomor pasangan (dua arah)
    pasangan: HashMap<String, String>,
    /// nomor target -> nomor penembak yang menunggu jawaban
    pending: HashMap<String, String>,
    /// nomor -> (nama, tier, "waifu"/"husbu")
    gacha: HashMap<String, (String, String, String)>,
    /// nomor -> waktu confess terakhir (cooldown anti-spam)
    confess_cd: HashMap<String, Instant>,
}

fn rel() -> &'static tokio::sync::Mutex<RelState> {
    static S: OnceLock<tokio::sync::Mutex<RelState>> = OnceLock::new();
    S.get_or_init(|| tokio::sync::Mutex::new(RelState::default()))
}

struct QuizSession {
    title: String,
    question: String,
    answers: Vec<String>,
    deadline: Instant,
    attempts: u32,
}

fn quizzes() -> &'static tokio::sync::Mutex<HashMap<String, QuizSession>> {
    static S: OnceLock<tokio::sync::Mutex<HashMap<String, QuizSession>>> = OnceLock::new();
    S.get_or_init(|| tokio::sync::Mutex::new(HashMap::new()))
}

const QUIZ_TIMEOUT: Duration = Duration::from_secs(120);

fn normalize_answer(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn answer_matches(guess: &str, answers: &[String]) -> bool {
    let g = normalize_answer(guess);
    if g.is_empty() {
        return false;
    }
    let g_nospace = g.replace(' ', "");
    answers.iter().any(|a| {
        let a = normalize_answer(a);
        a == g || a.replace(' ', "") == g_nospace
    })
}

fn hint_of(answers: &[String]) -> String {
    let a = answers.first().map(|s| s.as_str()).unwrap_or("");
    a.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first, "_".repeat(chars.count())),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Mulai kuis dari bank; bila sesi masih jalan, tampilkan soal berjalan.
async fn start_quiz(ctx: &Ctx, title: &str, emoji: &str, bank: Bank) -> anyhow::Result<()> {
    let (question, answers) = bank[pick_idx(bank.len())];
    start_quiz_q(ctx, title, emoji, question.to_string(), answers.iter().map(|s| s.to_string()).collect()).await
}

async fn start_quiz_q(
    ctx: &Ctx,
    title: &str,
    emoji: &str,
    question: String,
    answers: Vec<String>,
) -> anyhow::Result<()> {
    let chat = ctx.chat().to_string();
    let running: Option<String> = {
        let mut map = quizzes().lock().await;
        if let Some(s) = map.get(&chat) {
            if s.deadline > Instant::now() {
                Some(format!(
                    "🎮 Kuis *{}* masih berjalan!\n\n❓ {}\n\nJawab: ketik langsung atau {p}jawab <jawaban>\nPetunjuk: {p}hintgame · Menyerah: {p}nyerahgame",
                    s.title,
                    s.question,
                    p = ctx.used_prefix
                ))
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some(msg) = running {
        return ctx.reply(msg).await;
    }
    {
        let mut map = quizzes().lock().await;
        map.insert(
            chat,
            QuizSession {
                title: title.to_string(),
                question: question.clone(),
                answers,
                deadline: Instant::now() + QUIZ_TIMEOUT,
                attempts: 0,
            },
        );
    }
    ctx.reply(format!(
        "{emoji} *{title}*\n\n❓ {question}\n\n⏰ Waktu {} detik. Jawab: ketik langsung atau {p}jawab <jawaban>\nPetunjuk: {p}hintgame · Menyerah: {p}nyerahgame",
        QUIZ_TIMEOUT.as_secs(),
        p = ctx.used_prefix
    ))
    .await
}

async fn jawab(ctx: &Ctx) -> anyhow::Result<()> {
    let guess = ctx.text.trim();
    if guess.is_empty() {
        return ctx
            .reply(format!("✏️ Contoh: {}jawab <jawabanmu>", ctx.used_prefix))
            .await;
    }
    let chat = ctx.chat().to_string();
    let outcome = {
        let mut map = quizzes().lock().await;
        let Some(s) = map.get_mut(&chat) else {
            return ctx
                .reply("🎮 Tidak ada kuis yang berjalan di chat ini. Mulai dengan .asahotak, .tebakgambar, dll.")
                .await;
        };
        if s.deadline <= Instant::now() {
            let ans = s.answers.first().cloned().unwrap_or_default();
            map.remove(&chat);
            return ctx
                .reply(format!("⏰ Waktu habis! Jawabannya: *{ans}*"))
                .await;
        }
        s.attempts += 1;
        if answer_matches(guess, &s.answers) {
            let ans = s.answers.first().cloned().unwrap_or_default();
            let title = s.title.clone();
            let attempts = s.attempts;
            map.remove(&chat);
            Some((ans, title, attempts))
        } else {
            None
        }
    };
    match outcome {
        Some((ans, title, attempts)) => {
            let _ = ctx.m.react("🎉").await;
            ctx.reply(format!(
                "🎉 *BENAR!* Jawabannya *{ans}*\n🏆 {} menang kuis {title} dalam {attempts} percobaan!",
                sender_name(ctx)
            ))
            .await
        }
        None => ctx.reply("❌ Salah, coba lagi! Petunjuk: .hintgame").await,
    }
}

async fn hintgame(ctx: &Ctx) -> anyhow::Result<()> {
    let chat = ctx.chat().to_string();
    let hint = {
        let map = quizzes().lock().await;
        match map.get(&chat) {
            Some(s) if s.deadline > Instant::now() => Some(hint_of(&s.answers)),
            _ => None,
        }
    };
    match hint {
        Some(h) => ctx.reply(format!("💡 Petunjuk: *{h}*")).await,
        None => ctx.reply("🎮 Tidak ada kuis yang berjalan di chat ini.").await,
    }
}

async fn nyerahgame(ctx: &Ctx) -> anyhow::Result<()> {
    let chat = ctx.chat().to_string();
    let session = quizzes().lock().await.remove(&chat);
    match session {
        Some(s) => {
            let ans = s.answers.first().cloned().unwrap_or_default();
            ctx.reply(format!(
                "🏳️ Menyerah! Jawaban kuis {} adalah: *{ans}*",
                s.title
            ))
            .await
        }
        None => ctx.reply("🎮 Tidak ada kuis yang berjalan di chat ini.").await,
    }
}

/// Hook jawaban polos (tanpa prefix), sejajar family100_hook.
/// Return true bila pesan adalah jawaban benar kuis yang berjalan.
/// Koordinator: panggil dari handle.rs bila mau jawaban langsung.
pub async fn answer_hook(_state: &AppState, m: &Msg) -> bool {
    if m.from_me || m.body.trim().is_empty() {
        return false;
    }
    let chat = m.chat.to_string();
    let outcome = {
        let mut map = quizzes().lock().await;
        let Some(s) = map.get_mut(&chat) else {
            return false;
        };
        if s.deadline <= Instant::now() {
            map.remove(&chat);
            return false;
        }
        if !answer_matches(&m.body, &s.answers) {
            return false;
        }
        let ans = s.answers.first().cloned().unwrap_or_default();
        let title = s.title.clone();
        map.remove(&chat);
        (ans, title)
    };
    let name = if m.push_name.trim().is_empty() {
        m.sender_number.clone()
    } else {
        m.push_name.clone()
    };
    let _ = m
        .reply(format!(
            "🎉 *BENAR!* Jawabannya *{}*\n🏆 {name} menang kuis {}!",
            outcome.0, outcome.1
        ))
        .await;
    true
}

// ---------------------------------------------------------------------------
// TicTacToe vs bot (pemain X, bot O)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    X,
    O,
}

#[allow(dead_code)]
struct TttSession {
    board: [Option<Mark>; 9],
    player: String,
}

fn ttt_sessions() -> &'static tokio::sync::Mutex<HashMap<String, TttSession>> {
    static S: OnceLock<tokio::sync::Mutex<HashMap<String, TttSession>>> = OnceLock::new();
    S.get_or_init(|| tokio::sync::Mutex::new(HashMap::new()))
}

const TTT_LINES: [[usize; 3]; 8] = [
    [0, 1, 2], [3, 4, 5], [6, 7, 8],
    [0, 3, 6], [1, 4, 7], [2, 5, 8],
    [0, 4, 8], [2, 4, 6],
];

fn ttt_winner(board: &[Option<Mark>; 9]) -> Option<Mark> {
    for line in TTT_LINES {
        let [a, b, c] = line;
        if board[a].is_some() && board[a] == board[b] && board[b] == board[c] {
            return board[a];
        }
    }
    None
}

fn ttt_full(board: &[Option<Mark>; 9]) -> bool {
    board.iter().all(|c| c.is_some())
}

/// Langkah bot: menang > blokir > tengah > sudut > acak.
fn ttt_bot_move(board: &mut [Option<Mark>; 9]) {
    let empties: Vec<usize> = (0..9).filter(|&i| board[i].is_none()).collect();
    if empties.is_empty() {
        return;
    }
    for mark in [Mark::O, Mark::X] {
        for &i in &empties {
            board[i] = Some(mark);
            let wins = ttt_winner(board) == Some(mark);
            board[i] = None;
            if wins {
                board[i] = Some(Mark::O);
                return;
            }
        }
    }
    if board[4].is_none() {
        board[4] = Some(Mark::O);
        return;
    }
    let corners: Vec<usize> = [0, 2, 6, 8].into_iter().filter(|&i| board[i].is_none()).collect();
    let pool = if corners.is_empty() { &empties } else { &corners };
    board[pool[pick_idx(pool.len())]] = Some(Mark::O);
}

fn ttt_render(board: &[Option<Mark>; 9]) -> String {
    let cell = |i: usize| match board[i] {
        Some(Mark::X) => "❌".to_string(),
        Some(Mark::O) => "⭕".to_string(),
        None => format!("{}️⃣", i + 1),
    };
    format!(
        "{} {} {}\n{} {} {}\n{} {} {}",
        cell(0), cell(1), cell(2),
        cell(3), cell(4), cell(5),
        cell(6), cell(7), cell(8)
    )
}

async fn tictactoe(ctx: &Ctx) -> anyhow::Result<()> {
    let chat = ctx.chat().to_string();
    let arg = ctx.text.trim().to_lowercase();
    if arg == "nyerah" || arg == "stop" {
        let had = ttt_sessions().lock().await.remove(&chat).is_some();
        return ctx
            .reply(if had {
                "🏳️ Game TicTacToe dihentikan."
            } else {
                "🎮 Tidak ada game TicTacToe yang berjalan."
            })
            .await;
    }
    let pos: Option<usize> = arg.parse::<usize>().ok().filter(|n| (1..=9).contains(n));
    let mut map = ttt_sessions().lock().await;
    if pos.is_none() {
        // Mulai baru (atau tampilkan papan berjalan).
        if let Some(s) = map.get(&chat) {
            let board = ttt_render(&s.board);
            drop(map);
            return ctx
                .reply(format!(
                    "🎮 *TICTACTOE* masih berjalan!\n\n{board}\n\nKamu ❌, bot ⭕. Jalan: {p}tictactoe <1-9> · Berhenti: {p}tictactoe nyerah",
                    p = ctx.used_prefix
                ))
                .await;
        }
        let board = [None; 9];
        map.insert(
            chat,
            TttSession { board, player: ctx.m.sender_number.clone() },
        );
        drop(map);
        return ctx
            .reply(format!(
                "🎮 *TICTACTOE vs BOT*\n\n{}\n\nKamu ❌ jalan duluan. Pilih kotak: {p}tictactoe <1-9>",
                ttt_render(&board),
                p = ctx.used_prefix
            ))
            .await;
    }
    let pos = pos.unwrap() - 1;
    let Some(s) = map.get_mut(&chat) else {
        drop(map);
        return ctx
            .reply(format!(
                "🎮 Belum ada game. Mulai dulu: {}tictactoe",
                ctx.used_prefix
            ))
            .await;
    };
    if s.board[pos].is_some() {
        let board = ttt_render(&s.board);
        drop(map);
        return ctx
            .reply(format!("❌ Kotak itu sudah terisi!\n\n{board}"))
            .await;
    }
    s.board[pos] = Some(Mark::X);
    let mut result: Option<String> = None;
    if ttt_winner(&s.board) == Some(Mark::X) {
        result = Some("🎉 *KAMU MENANG!* Bot kalah, GG!".to_string());
    } else if ttt_full(&s.board) {
        result = Some("🤝 *SERI!* Papan penuh.".to_string());
    } else {
        ttt_bot_move(&mut s.board);
        if ttt_winner(&s.board) == Some(Mark::O) {
            result = Some("🤖 *BOT MENANG!* Coba lagi ya.".to_string());
        } else if ttt_full(&s.board) {
            result = Some("🤝 *SERI!* Papan penuh.".to_string());
        }
    }
    let board = ttt_render(&s.board);
    if result.is_some() {
        map.remove(&chat);
    }
    drop(map);
    match result {
        Some(r) => ctx.reply(format!("{board}\n\n{r}")).await,
        None => ctx
            .reply(format!(
                "{board}\n\nGiliranmu ❌: {}tictactoe <1-9>",
                ctx.used_prefix
            ))
            .await,
    }
}

// ---------------------------------------------------------------------------
// Ular tangga vs bot (sederhana, teks)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
struct UtSession {
    player_pos: u32,
    bot_pos: u32,
    player: String,
}

fn ut_sessions() -> &'static tokio::sync::Mutex<HashMap<String, UtSession>> {
    static S: OnceLock<tokio::sync::Mutex<HashMap<String, UtSession>>> = OnceLock::new();
    S.get_or_init(|| tokio::sync::Mutex::new(HashMap::new()))
}

fn ut_jump(pos: u32) -> (u32, Option<&'static str>) {
    match pos {
        // tangga
        4 => (25, Some("🪜 Naik tangga ke 25!")),
        11 => (28, Some("🪜 Naik tangga ke 28!")),
        21 => (42, Some("🪜 Naik tangga ke 42!")),
        46 => (67, Some("🪜 Naik tangga ke 67!")),
        60 => (81, Some("🪜 Naik tangga ke 81!")),
        71 => (92, Some("🪜 Naik tangga ke 92!")),
        // ular
        17 => (7, Some("🐍 Kena ular, turun ke 7!")),
        54 => (34, Some("🐍 Kena ular, turun ke 34!")),
        62 => (19, Some("🐍 Kena ular, turun ke 19!")),
        87 => (36, Some("🐍 Kena ular, turun ke 36!")),
        95 => (75, Some("🐍 Kena ular, turun ke 75!")),
        99 => (80, Some("🐍 Kena ular, turun ke 80!")),
        _ => (pos, None),
    }
}

fn ut_move(pos: u32, dice: u32) -> (u32, Option<&'static str>) {
    let mut next = pos + dice;
    if next > 100 {
        next = 100 - (next - 100);
    }
    ut_jump(next)
}

async fn ulartangga(ctx: &Ctx, roll: bool) -> anyhow::Result<()> {
    let chat = ctx.chat().to_string();
    let arg = ctx.text.trim().to_lowercase();
    if arg == "nyerah" || arg == "stop" || arg == "exit" {
        let had = ut_sessions().lock().await.remove(&chat).is_some();
        return ctx
            .reply(if had {
                "🏳️ Game ular tangga dihentikan."
            } else {
                "🎮 Tidak ada game ular tangga yang berjalan."
            })
            .await;
    }
    let mut map = ut_sessions().lock().await;
    if !roll {
        if let Some(s) = map.get(&chat) {
            let (p, b) = (s.player_pos, s.bot_pos);
            drop(map);
            return ctx
                .reply(format!(
                    "🎲 *ULAR TANGGA* masih berjalan!\n👤 Kamu: kotak {p}\n🤖 Bot: kotak {b}\n\nLempar dadu: {pre}dadu · Berhenti: {pre}ulartangga nyerah",
                    pre = ctx.used_prefix
                ))
                .await;
        }
        map.insert(
            chat,
            UtSession { player_pos: 0, bot_pos: 0, player: ctx.m.sender_number.clone() },
        );
        drop(map);
        return ctx
            .reply(format!(
                "🎲 *ULAR TANGGA vs BOT*\n\nKamu dan bot mulai dari kotak 0, yang sampai 100 duluan menang. Awas ular 🐍, cari tangga 🪜!\n\nLempar dadu: {}dadu",
                ctx.used_prefix
            ))
            .await;
    }
    let Some(s) = map.get_mut(&chat) else {
        drop(map);
        return ctx
            .reply(format!(
                "🎲 Belum ada game ular tangga. Mulai: {}ulartangga",
                ctx.used_prefix
            ))
            .await;
    };
    let dice = pick_idx(6) as u32 + 1;
    let (new_pos, note) = ut_move(s.player_pos, dice);
    s.player_pos = new_pos;
    let mut lines = vec![format!("🎲 Kamu lempar *{dice}* → kotak *{new_pos}*")];
    if let Some(n) = note {
        lines.push(n.to_string());
    }
    let mut finished: Option<String> = None;
    if new_pos == 100 {
        finished = Some("🎉 *KAMU MENANG!* Sampai kotak 100 duluan!".to_string());
    } else {
        let bot_dice = pick_idx(6) as u32 + 1;
        let (bot_new, bot_note) = ut_move(s.bot_pos, bot_dice);
        s.bot_pos = bot_new;
        lines.push(format!("🤖 Bot lempar *{bot_dice}* → kotak *{bot_new}*"));
        if let Some(n) = bot_note {
            lines.push(format!("Bot: {n}"));
        }
        if bot_new == 100 {
            finished = Some("🤖 *BOT MENANG!* Bot sampai 100 duluan.".to_string());
        }
    }
    let (p, b) = (s.player_pos, s.bot_pos);
    if finished.is_some() {
        map.remove(&chat);
    }
    drop(map);
    let mut text = lines.join("\n");
    text.push_str(&format!("\n\n👤 Kamu: {p} · 🤖 Bot: {b}"));
    match finished {
        Some(f) => text.push_str(&format!("\n\n{f}")),
        None => text.push_str(&format!("\nLempar lagi: {}dadu", ctx.used_prefix)),
    }
    ctx.reply(text).await
}

// ---------------------------------------------------------------------------
// Handler fun / cek
// ---------------------------------------------------------------------------

fn is_owner_number(ctx: &Ctx, num: &str) -> bool {
    ctx.state.config.is_owner_number(num)
        || crate::auth::sqlite::owner_numbers(&ctx.state.config.database_dir)
            .iter()
            .any(|n| n == num)
}

fn is_prem_number(ctx: &Ctx, num: &str) -> bool {
    is_owner_number(ctx, num)
        || crate::auth::sqlite::premium_numbers(&ctx.state.config.database_dir)
            .iter()
            .any(|n| n == num)
}

async fn cek_percent(
    ctx: &Ctx,
    title: &str,
    emoji: &str,
    seed_prefix: &str,
    buckets: &[(u32, &str)],
) -> anyhow::Result<()> {
    let (label, seed, mention) = cek_label(ctx);
    let pct = percent_for(&format!("{seed_prefix}:{seed}"));
    let desc = buckets
        .iter()
        .rev()
        .find(|(min, _)| pct >= *min)
        .map(|(_, d)| *d)
        .unwrap_or("");
    let text = format!(
        "{emoji} *{title}*\n\n👤 {label}\n📊 *{pct}%*\n{}\n💬 {desc}",
        bar(pct)
    );
    reply_mentions(ctx, text, mention.into_iter().collect()).await
}

async fn cekkhodam(ctx: &Ctx) -> anyhow::Result<()> {
    let (label, seed, mention) = cek_label(ctx);
    let idx = (hash_str(&format!("khodam:{seed}")) % KHODAM.len() as u64) as usize;
    let (name, meaning) = KHODAM[idx];
    let power = percent_for(&format!("khodam-power:{seed}"));
    let text = format!(
        "🔮 *CEK KHODAM*\n\n👤 {label}\n🐾 Khodam: *{name}*\n⚡ Kekuatan: *{power}%*\n{}\n💬 _{meaning}_",
        bar(power)
    );
    reply_mentions(ctx, text, mention.into_iter().collect()).await
}

async fn cekpacar(ctx: &Ctx) -> anyhow::Result<()> {
    let (label, seed, mention) = cek_label(ctx);
    // Bila target nomor dikenal, cek status aslinya di state pacaran.
    let num = mention
        .as_ref()
        .map(|j| j.split('@').next().unwrap_or("").to_string())
        .unwrap_or_else(|| ctx.m.sender_number.clone());
    let partner = rel().lock().await.pasangan.get(&num).cloned();
    if let Some(p) = partner {
        let text = format!(
            "💕 *CEK PACAR*\n\n👤 {label}\n💘 Status: *Pacaran* dengan @{p}\nSemoga langgeng! 💍"
        );
        let mut mentions: Vec<String> = mention.into_iter().collect();
        mentions.push(format!("{p}@s.whatsapp.net"));
        return reply_mentions(ctx, text, mentions).await;
    }
    let pct = percent_for(&format!("pacar:{seed}"));
    let status = if pct >= 80 {
        "Lagi dekat sama seseorang, tinggal nunggu jadian 👀"
    } else if pct >= 50 {
        "Ada gebetan, tapi masih malu-malu 😳"
    } else if pct >= 25 {
        "Jomblo tapi santai, fokus self-improvement 💪"
    } else {
        "Jomblo akut, pacarnya cuma WiFi 📶"
    };
    let text = format!(
        "💕 *CEK PACAR*\n\n👤 {label}\n💘 Status: *Jomblo*\n📊 Peluang dapat pacar: *{pct}%*\n{}\n💬 {status}\n\n_Tembak seseorang: {p}tembak @tag_",
        bar(pct),
        p = ctx.used_prefix
    );
    reply_mentions(ctx, text, mention.into_iter().collect()).await
}

async fn cek_status(ctx: &Ctx, kind: &str) -> anyhow::Result<()> {
    let (label, _seed, mention) = cek_label(ctx);
    let num = mention
        .as_ref()
        .map(|j| j.split('@').next().unwrap_or("").to_string())
        .unwrap_or_else(|| ctx.m.sender_number.clone());
    let is_self = mention.is_none() && ctx.text.trim().is_empty();
    let text = match kind {
        "owner" => {
            let yes = if is_self { ctx.is_owner } else { is_owner_number(ctx, &num) };
            format!(
                "👑 *CEK OWNER*\n\n👤 {label}\n📱 Nomor: {num}\n🔰 Status: *{}*",
                if yes { "OWNER BOT 👑" } else { "Bukan owner" }
            )
        }
        "prem" => {
            let yes = if is_self { ctx.is_prem } else { is_prem_number(ctx, &num) };
            let owner = if is_self { ctx.is_owner } else { is_owner_number(ctx, &num) };
            format!(
                "💎 *CEK PREMIUM*\n\n👤 {label}\n📱 Nomor: {num}\n🔰 Status: *{}*",
                if owner {
                    "OWNER (otomatis premium) 👑"
                } else if yes {
                    "PREMIUM 💎"
                } else {
                    "User biasa (belum premium)"
                }
            )
        }
        _ => {
            // partner
            let partner = rel().lock().await.pasangan.get(&num).cloned();
            match partner {
                Some(p) => format!(
                    "💞 *CEK PARTNER*\n\n👤 {label}\n📱 Nomor: {num}\n💘 Pasangan: @{p}\n🔰 Status: *Pacaran* 💕"
                ),
                None => format!(
                    "💞 *CEK PARTNER*\n\n👤 {label}\n📱 Nomor: {num}\n💘 Pasangan: -\n🔰 Status: *Jomblo*"
                ),
            }
        }
    };
    let mut mentions: Vec<String> = mention.into_iter().collect();
    if kind == "partner" {
        let partner = rel().lock().await.pasangan.get(&num).cloned();
        if let Some(p) = partner {
            mentions.push(format!("{p}@s.whatsapp.net"));
        }
    }
    reply_mentions(ctx, text, mentions).await
}

async fn confess(ctx: &Ctx) -> anyhow::Result<()> {
    let input = ctx.text.trim();
    let Some((raw_number, message)) = input.split_once('|') else {
        return ctx
            .reply(format!(
                "💌 *LAYANAN MENFESS ANONIM* 💌\n\nMau ngirim pesan rahasia ke gebetan atau teman tanpa ketahuan?\n\n*Cara Pakai:*\n👉 {p}confess nomor|pesan\n\n*Contoh:*\n> {p}confess 6281234567890|Hai kak, aku suka deh liat senyum kamu!\n\n> 🤫 _Identitas kamu dirahasiakan._",
                p = ctx.used_prefix
            ))
            .await;
    };
    let message = message.trim();
    let mut number: String = raw_number.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(rest) = number.strip_prefix('0') {
        number = format!("62{rest}");
    }
    if number.len() < 10 || number.len() > 15 {
        return ctx.reply("❌ Nomor tujuan nggak valid. Contoh: .confess 6281234567890|pesan").await;
    }
    if number == ctx.m.sender_number {
        return ctx.reply("😂 Masa ngirim menfess buat diri sendiri? Kasih buat orang lain dong!").await;
    }
    if message.chars().count() < 5 {
        return ctx.reply("❌ Pesannya kependekan, minimal 5 karakter.").await;
    }
    if message.chars().count() > 1000 {
        return ctx.reply("❌ Pesannya kepanjangan, maksimal 1000 karakter.").await;
    }
    // Cooldown anti-spam 30 detik per pengirim.
    let on_cooldown = {
        let mut st = rel().lock().await;
        let cd = st
            .confess_cd
            .get(&ctx.m.sender_number)
            .is_some_and(|last| last.elapsed() < Duration::from_secs(30));
        if !cd {
            st.confess_cd
                .insert(ctx.m.sender_number.clone(), Instant::now());
        }
        cd
    };
    if on_cooldown {
        return ctx
            .reply("⏳ Tunggu sebentar sebelum kirim menfess lagi (cooldown 30 detik).")
            .await;
    }
    let target_jid: Jid = match format!("{number}@s.whatsapp.net").parse() {
        Ok(j) => j,
        Err(_) => return ctx.reply("❌ Nomor tujuan nggak valid.").await,
    };
    let text = format!(
        "💌 *ADA PESAN RAHASIA BUAT KAMU!* 💌\n\nSeseorang diam-diam ngirim pesan buat kamu:\n\n💬 *Isi Pesan:*\n```{message}```\n\n> 🔒 _Pesan ini anonim, identitas pengirim dirahasiakan._"
    );
    match setup::send_text(ctx.client(), &target_jid, &text).await {
        Ok(()) => ctx
            .reply(format!(
                "✅ Menfess terkirim ke {number} secara anonim. 🤫"
            ))
            .await,
        Err(e) => ctx.reply(format!("❌ Gagal kirim menfess: {e}")).await,
    }
}

async fn gacha(ctx: &Ctx, kind: &str) -> anyhow::Result<()> {
    let cmd = ctx.command.as_str();
    let sender = ctx.m.sender_number.clone();
    if cmd.starts_with("tinggalin") {
        let removed = {
            let mut st = rel().lock().await;
            match st.gacha.get(&sender) {
                Some((_, _, k)) if k == kind => st.gacha.remove(&sender),
                _ => None,
            }
        };
        return match removed {
            Some((name, _, _)) => {
                ctx.reply(format!("💔 Kamu meninggalkan *{name}*. Selamat tinggal..."))
                    .await
            }
            None => {
                ctx.reply(format!(
                    "Kamu belum punya {kind}. Gacha dulu: {}gacha{kind}",
                    ctx.used_prefix
                ))
                .await
            }
        };
    }
    if matches!(cmd, "waifuku" | "istriku" | "husbuku" | "suamiku") {
        let current = rel().lock().await.gacha.get(&sender).cloned();
        return match current {
            Some((name, tier, k)) if k == kind => {
                ctx.reply(format!(
                    "💖 *{kind} KAMU*\n\n👤 Nama: *{name}*\n⭐ Tier: *{tier}*\n\nJaga dia baik-baik ya! Tinggalkan: {p}tinggalin{kind}",
                    p = ctx.used_prefix
                ))
                .await
            }
            _ => {
                ctx.reply(format!(
                    "Kamu belum punya {kind}. Gacha dulu: {}gacha{kind}",
                    ctx.used_prefix
                ))
                .await
            }
        };
    }
    let list = if kind == "waifu" { WAIFU } else { HUSBU };
    let (name, tier) = gacha_pick(list);
    let stars = match tier {
        "Legendary" => "⭐⭐⭐⭐⭐",
        "Epic" => "⭐⭐⭐⭐",
        "Rare" => "⭐⭐⭐",
        _ => "⭐⭐",
    };
    rel().lock().await.gacha.insert(
        sender,
        (name.to_string(), tier.to_string(), kind.to_string()),
    );
    ctx.reply(format!(
        "🎰 *GACHA {}*\n\n🎉 Kamu mendapatkan:\n👤 *{name}*\n🏆 Tier: *{tier}* {stars}\n\nDia sekarang {kind}mu! Cek: {p}{kind}ku · Gacha lagi: {p}gacha{kind}",
        kind.to_uppercase(),
        p = ctx.used_prefix
    ))
    .await
}

fn group_members(ctx: &Ctx) -> Vec<String> {
    ctx.participants
        .iter()
        .filter(|j| j.ends_with("@s.whatsapp.net"))
        .cloned()
        .collect()
}

async fn siapa(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx.reply("❌ Command ini hanya bisa di grup!").await;
    }
    let kategori = ctx.text.trim();
    if kategori.is_empty() {
        return ctx
            .reply(format!(
                "🎯 *SIAPA*\n\nPilih member acak untuk kategori tertentu.\nContoh: {p}siapa yang paling ganteng\nContoh: {p}siapa yang paling rajin",
                p = ctx.used_prefix
            ))
            .await;
    }
    let members = group_members(ctx);
    if members.is_empty() {
        return ctx
            .reply("❌ Daftar member grup tidak tersedia. Coba lagi sebentar.")
            .await;
    }
    let chosen = &members[pick_idx(members.len())];
    let num = chosen.split('@').next().unwrap_or("");
    let text = format!("🎯 *{kategori}* di sini adalah @{num} ✨");
    setup::send_text_mentions(ctx.client(), ctx.chat(), &text, vec![chosen.clone()]).await
}

async fn top(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx.reply("❌ Command ini hanya bisa di grup!").await;
    }
    let kategori = ctx.text.trim();
    if kategori.is_empty() {
        return ctx
            .reply(format!(
                "🏆 Contoh: {}top orang pintar",
                ctx.used_prefix
            ))
            .await;
    }
    let mut members = group_members(ctx);
    if members.len() < 2 {
        return ctx
            .reply("❌ Daftar member grup tidak tersedia/kurang. Coba lagi sebentar.")
            .await;
    }
    // Fisher-Yates.
    for i in (1..members.len()).rev() {
        let j = pick_idx(i + 1);
        members.swap(i, j);
    }
    let top5: Vec<String> = members.into_iter().take(5).collect();
    let medals = ["🥇", "🥈", "🥉", "4️⃣", "5️⃣"];
    let mut text = format!("🏆 *TOP {} {}*\n", top5.len(), kategori.to_uppercase());
    for (i, jid) in top5.iter().enumerate() {
        text.push_str(&format!(
            "*{}* {} @{}\n",
            i + 1,
            medals[i],
            jid.split('@').next().unwrap_or("")
        ));
    }
    setup::send_text_mentions(ctx.client(), ctx.chat(), &text, top5).await
}

async fn tod(ctx: &Ctx) -> anyhow::Result<()> {
    let is_truth = rand_u64() % 2 == 0;
    let (label, challenge) = if is_truth {
        ("🗣️ *TRUTH* 🗣️\n_(Harus dijawab dengan sangat jujur!)_", pick(TRUTH))
    } else {
        ("🔥 *DARE* 🔥\n_(Harus dilakukan, buktikan ke grup!)_", pick(DARE))
    };
    if ctx.m.is_group {
        let members = group_members(ctx);
        if !members.is_empty() {
            let chosen = &members[pick_idx(members.len())];
            let num = chosen.split('@').next().unwrap_or("");
            let text = format!(
                "🍾 *BOTOL DIPUTAR!* 🍾\n\nBotol berputar kencang... perlahan melambat, dan berhenti menunjuk kepada...\n\n👉 @{num} 👈\n\n{label}\n\n*Tantangan/Pertanyaan:*\n👉 {challenge}"
            );
            return setup::send_text_mentions(
                ctx.client(),
                ctx.chat(),
                &text,
                vec![chosen.clone()],
            )
            .await;
        }
    }
    ctx.reply(format!(
        "🍾 *TRUTH OR DARE*\n\n👉 {} 👈\n\n{label}\n\n*Tantangan/Pertanyaan:*\n👉 {challenge}",
        sender_name(ctx)
    ))
    .await
}

// ---------------------------------------------------------------------------
// Hubungan: tembak / terima / tolak / putus (state in-memory)
// ---------------------------------------------------------------------------

async fn tembak(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((target_jid, target_num)) = target_of(ctx) else {
        return ctx
            .reply(format!(
                "💘 *TEMBAK*\n\n> {p}tembak @tag\n> Reply pesan orangnya + {p}tembak",
                p = ctx.used_prefix
            ))
            .await;
    };
    let sender = ctx.m.sender_number.clone();
    if target_num == sender {
        return ctx.reply("😂 Tidak bisa menembak diri sendiri!").await;
    }
    let mut st = rel().lock().await;
    if let Some(partner) = st.pasangan.get(&sender).cloned() {
        drop(st);
        let text = format!(
            "❌ *SUDAH PUNYA PASANGAN*\n\nPasanganmu: @{partner}\nPutus dulu: {}putus",
            ctx.used_prefix
        );
        return setup::send_text_mentions(
            ctx.client(),
            ctx.chat(),
            &text,
            vec![format!("{partner}@s.whatsapp.net")],
        )
        .await;
    }
    if let Some(partner) = st.pasangan.get(&target_num).cloned() {
        if partner != sender {
            drop(st);
            let text = format!("💔 *DIA SUDAH PACARAN*\n\nPasangannya: @{partner}");
            return setup::send_text_mentions(
                ctx.client(),
                ctx.chat(),
                &text,
                vec![format!("{partner}@s.whatsapp.net")],
            )
            .await;
        }
    }
    // Target sebelumnya menembak pengirim -> langsung jadian.
    if st.pending.get(&sender).map(|s| s.as_str()) == Some(target_num.as_str()) {
        st.pending.remove(&sender);
        st.pasangan.insert(sender.clone(), target_num.clone());
        st.pasangan.insert(target_num.clone(), sender.clone());
        drop(st);
        let _ = ctx.m.react("💕").await;
        let text = format!(
            "💕 *CIE CIEE :3*\n\n@{sender} dan @{target_num} resmi pacaran!\nSemoga langgeng yak! 💍"
        );
        return setup::send_text_mentions(
            ctx.client(),
            ctx.chat(),
            &text,
            vec![format!("{sender}@s.whatsapp.net"), target_jid],
        )
        .await;
    }
    st.pending.insert(target_num.clone(), sender.clone());
    drop(st);
    let _ = ctx.m.react("💘").await;
    let text = format!(
        "💘 *TEMBAKAN CINTA*\n\n@{sender} menembak @{target_num}!\n\n_\"{}\"_\n\n@{target_num}, jawab dengan:\n💕 {p}terima — menerima\n💔 {p}tolak — menolak",
        pick(BUCIN),
        p = ctx.used_prefix
    );
    setup::send_text_mentions(
        ctx.client(),
        ctx.chat(),
        &text,
        vec![format!("{sender}@s.whatsapp.net"), target_jid],
    )
    .await
}

async fn terima_tolak(ctx: &Ctx, accept: bool) -> anyhow::Result<()> {
    let sender = ctx.m.sender_number.clone();
    let mut st = rel().lock().await;
    let Some(proposer) = st.pending.remove(&sender) else {
        drop(st);
        return ctx
            .reply("💔 Tidak ada tembakan yang masuk buat kamu. Sabar ya...")
            .await;
    };
    if accept {
        if st.pasangan.contains_key(&sender) || st.pasangan.contains_key(&proposer) {
            drop(st);
            return ctx
                .reply("❌ Salah satu dari kalian sudah punya pasangan.")
                .await;
        }
        st.pasangan.insert(sender.clone(), proposer.clone());
        st.pasangan.insert(proposer.clone(), sender.clone());
        drop(st);
        let _ = ctx.m.react("💕").await;
        let text = format!(
            "💕 *DITERIMA!*\n\n@{sender} menerima tembakan @{proposer}!\nKalian resmi pacaran, semoga langgeng! 💍"
        );
        setup::send_text_mentions(
            ctx.client(),
            ctx.chat(),
            &text,
            vec![
                format!("{sender}@s.whatsapp.net"),
                format!("{proposer}@s.whatsapp.net"),
            ],
        )
        .await
    } else {
        drop(st);
        let _ = ctx.m.react("💔").await;
        let text = format!(
            "💔 *DITOLAK*\n\n@{sender} menolak tembakan @{proposer}.\nSabar ya @{proposer}, masih banyak ikan di laut 🐟"
        );
        setup::send_text_mentions(
            ctx.client(),
            ctx.chat(),
            &text,
            vec![
                format!("{sender}@s.whatsapp.net"),
                format!("{proposer}@s.whatsapp.net"),
            ],
        )
        .await
    }
}

async fn putus(ctx: &Ctx) -> anyhow::Result<()> {
    let sender = ctx.m.sender_number.clone();
    let ex = {
        let mut st = rel().lock().await;
        let ex = st.pasangan.remove(&sender);
        if let Some(ex_num) = &ex {
            if st.pasangan.get(ex_num).map(|s| s.as_str()) == Some(sender.as_str()) {
                st.pasangan.remove(ex_num);
            }
        }
        ex
    };
    match ex {
        Some(ex_num) => {
            let _ = ctx.m.react("💔").await;
            let text = format!(
                "💔 *PUTUS!*\n\n@{sender} dan @{ex_num} resmi putus!!\nSemoga mendapat yang lebih baik! 🙏"
            );
            setup::send_text_mentions(
                ctx.client(),
                ctx.chat(),
                &text,
                vec![
                    format!("{sender}@s.whatsapp.net"),
                    format!("{ex_num}@s.whatsapp.net"),
                ],
            )
            .await
        }
        None => {
            ctx.reply(format!(
                "❌ *Kamu gak ada pacar wehh*\n\nCari dulu dengan {}tembak @tag",
                ctx.used_prefix
            ))
            .await
        }
    }
}

/// Sulap: pertunjukan menghilangkan member (kick dramatis).
/// Sama seperti plugin JS: pengirim harus admin/owner, bot admin.
async fn sulap(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx.reply("❌ Sulap hanya bisa di grup!").await;
    }
    if !(ctx.is_admin || ctx.is_owner) {
        return ctx
            .reply("❌ Hanya admin grup atau owner yang bisa jadi pesulap!")
            .await;
    }
    if !ctx.bot_admin {
        return ctx
            .reply("❌ Bot harus jadi admin grup dulu untuk sulap ini!")
            .await;
    }
    let Some((target_jid_str, target_num)) = target_of(ctx) else {
        return ctx
            .reply(format!(
                "🎩✨ *PERTUNJUKAN SULAP*\n\nSiapa yang ingin dihilangkan?\n> {p}sulap @tag\n> Reply pesan orangnya + {p}sulap",
                p = ctx.used_prefix
            ))
            .await;
    };
    if target_num == ctx.m.sender_number {
        return ctx.reply("🎭 Tidak bisa menghilangkan diri sendiri!").await;
    }
    if is_owner_number(ctx, &target_num) {
        return ctx.reply("🛡️ Owner kebal terhadap sihir!").await;
    }
    let target: Jid = match target_jid_str.parse() {
        Ok(j) => j,
        Err(_) => return ctx.reply("❌ Target tidak valid.").await,
    };
    let _ = ctx.m.react("🎩").await;
    let text = format!("🪄 *Bersiaplah @{target_num}...* ✨");
    setup::send_text_mentions(ctx.client(), ctx.chat(), &text, vec![target_jid_str.clone()])
        .await?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let groups = ctx.client().groups();
    match groups
        .remove_participants(ctx.chat().clone(), &[target.clone()])
        .await
    {
        Ok(responses) if responses.iter().any(|r| r.is_ok()) => {
            const LINES: &[&str] = &[
                "💨 *POOF!* Dan... dia menghilang!",
                "🌟 Sulap berhasil! Sampai jumpa lagi~",
                "✨ Absen dulu ya, ditunggu berikutnya!",
                "🎪 Pertunjukan selesai! 👏",
            ];
            let line = pick(LINES);
            let text = format!(
                "{line}\n\n🎯 @{target_num} telah menghilang!\n🎩 Pesulap: @{}\n\n> _Pertunjukan selesai~_ ✨",
                ctx.m.sender_number
            );
            setup::send_text_mentions(
                ctx.client(),
                ctx.chat(),
                &text,
                vec![
                    target_jid_str,
                    format!("{}@s.whatsapp.net", ctx.m.sender_number),
                ],
            )
            .await
        }
        Ok(_) => {
            ctx.reply("😅 Sulapnya gagal... dia mungkin admin atau sudah keluar.")
                .await
        }
        Err(e) => ctx.reply(format!("😅 Sulapnya gagal... {e}")).await,
    }
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    match cmd {
        // fun teks
        "bucin" | "gombal" | "love" | "romantis" => {
            ctx.reply(format!("💕 *BUCIN*\n\n{}", pick(BUCIN))).await?
        }
        "puisi" | "puisiku" | "sajak" => {
            ctx.reply(format!("📜 *PUISI*\n\n{}", pick(PUISI))).await?
        }
        "senja" | "katacinta" | "romanticquotes" => {
            ctx.reply(format!("🌇 *SENJA*\n\n{}", pick(SENJA))).await?
        }
        "renungan" | "motivasi" | "mutiara" => {
            ctx.reply(format!("🌱 *RENUNGAN*\n\n{}", pick(RENUNGAN))).await?
        }
        "fuckmylife" | "fml" => {
            ctx.reply(format!("😩 *FML*\n\n{}", pick(FML))).await?
        }
        "cekkhodam" | "khodam" | "cekhodam" => cekkhodam(ctx).await?,
        "cekpacar" | "pacar" | "pasangan" | "gebetan" => cekpacar(ctx).await?,
        "cekfemboy" | "femboy" => {
            cek_percent(ctx, "CEK FEMBOY", "🌸", "femboy", &[
                (0, "Maskulin banget, jauh dari femboy 💪"),
                (25, "Sedikit lembut, masih aman 😊"),
                (50, "Setengah-setengah, mulai kelihatan 🌸"),
                (75, "Femboy vibes-nya kuat banget ✨"),
                (90, "FEMBOY AKUT! Pita dan rok sudah menunggu 🎀"),
            ])
            .await?
        }
        "gay" | "howgay" => {
            cek_percent(ctx, "CEK GAY", "🏳️‍🌈", "gay", &[
                (0, "Lurus banget kayak penggaris 📏"),
                (25, "Sedikit belok, masih wajar 😊"),
                (50, "Setengah-setengah, bingung sendiri 🤔"),
                (75, "Beloknya lumayan tajam 🌈"),
                (90, "FULL RAINBOW! Bangga jadi diri sendiri 🏳️‍🌈"),
            ])
            .await?
        }
        "cekowner" | "ownerinfo" => cek_status(ctx, "owner").await?,
        "cekprem" | "cekpremium" | "preminfo" => cek_status(ctx, "prem").await?,
        "cekpartner" | "partnerinfo" => cek_status(ctx, "partner").await?,
        "confess" | "confession" | "menfess" | "anonim" => confess(ctx).await?,
        "gachawaifu" | "gachaistri" | "waifuku" | "istriku" | "tinggalinwaifu" => {
            gacha(ctx, "waifu").await?
        }
        "gachahusbu" | "gachasuami" | "husbuku" | "suamiku" | "tinggalinhusbu" => {
            gacha(ctx, "husbu").await?
        }
        // fun grup / hubungan
        "siapa" => siapa(ctx).await?,
        "top" | "top5" | "toplist" => top(ctx).await?,
        "tod" | "spin" | "putarbotol" | "todgame" => tod(ctx).await?,
        "sulap" | "magic" | "magictrick" => sulap(ctx).await?,
        "tembak" | "nembak" | "propose" => tembak(ctx).await?,
        "terima" | "accept" => terima_tolak(ctx, true).await?,
        "tolak" | "reject" => terima_tolak(ctx, false).await?,
        "putus" | "breakup" | "cerai" => putus(ctx).await?,
        // game kuis
        "asahotak" | "asah" | "quiz" => start_quiz(ctx, "ASAH OTAK", "🧠", BANK_ASAHOTAK).await?,
        "caklontong" | "cak" | "lontong" => {
            start_quiz(ctx, "CAK LONTONG", "🤣", BANK_CAKLONTONG).await?
        }
        "siapakahaku" | "whoami" => {
            start_quiz(ctx, "SIAPAKAH AKU", "🕵️", BANK_SIAPAKAH).await?
        }
        "riddle" | "rd" | "tebaktebak" | "riddles" => {
            start_quiz(ctx, "RIDDLE", "🧩", BANK_RIDDLE).await?
        }
        "tekateki" | "teka" => start_quiz(ctx, "TEKA-TEKI", "❓", BANK_TEKATEKI).await?,
        "tebaktebakan" | "tbt" | "tebak2an" | "receh" => {
            start_quiz(ctx, "TEBAK-TEBAKAN", "😜", BANK_TEBAKTEBAKAN).await?
        }
        "tebakbendera" | "tbendera" | "flag" => {
            start_quiz(ctx, "TEBAK BENDERA", "🏳️", BANK_BENDERA).await?
        }
        "tebakhewan" | "th" | "guessanimal" => {
            start_quiz(ctx, "TEBAK HEWAN", "🦁", BANK_HEWAN).await?
        }
        "tebaknegara" | "tn" | "guesscountry" => {
            start_quiz(ctx, "TEBAK NEGARA", "🌍", BANK_NEGARA).await?
        }
        "tebakmakanan" | "makanan" | "food" => {
            start_quiz(ctx, "TEBAK MAKANAN", "🍜", BANK_MAKANAN).await?
        }
        "tebakprofesi" | "tp" | "guessjob" => {
            start_quiz(ctx, "TEBAK PROFESI", "👷", BANK_PROFESI).await?
        }
        "tebakkimia" | "kimia" | "chemistry" | "unsur" => {
            start_quiz(ctx, "TEBAK KIMIA", "🧪", BANK_KIMIA).await?
        }
        "tebakfilm" | "tf" | "guessmovie" => {
            start_quiz(ctx, "TEBAK FILM", "🎬", BANK_FILM).await?
        }
        "tebaklagu" | "guesssong" => start_quiz(ctx, "TEBAK LAGU", "🎵", BANK_LAGU).await?,
        "tebaklirik" => start_quiz(ctx, "TEBAK LIRIK", "🎤", BANK_LIRIK).await?,
        "tebakgambar" | "tg" | "guessimage" => {
            start_quiz(ctx, "TEBAK GAMBAR", "🖼️", BANK_GAMBAR).await?
        }
        "tebakkalimat" | "tkl" | "peribahasa" => {
            start_quiz(ctx, "TEBAK KALIMAT", "📖", BANK_KALIMAT).await?
        }
        "tebakkata" | "tk" | "guessword" => {
            start_quiz(ctx, "TEBAK KATA", "🔤", BANK_KATA).await?
        }
        "tebakjkt48" | "jkt48" | "jkt" => {
            start_quiz(ctx, "TEBAK JKT48", "🎀", BANK_JKT48).await?
        }
        "tebakdrakor" | "drakor" | "kdrama" => {
            start_quiz(ctx, "TEBAK DRAKOR", "🇰🇷", BANK_DRAKOR).await?
        }
        "tebakepep" | "tebakff" | "tebakfreefire" => {
            start_quiz(ctx, "TEBAK EPEP", "🔫", BANK_EPEP).await?
        }
        "susunkata" | "susun" | "scramble" | "kataacak" | "ka" | "acakkata" => {
            let word = KATA_ACAK[pick_idx(KATA_ACAK.len())];
            let title = if matches!(cmd, "susunkata" | "susun" | "scramble") {
                "SUSUN KATA"
            } else {
                "KATA ACAK"
            };
            start_quiz_q(
                ctx,
                title,
                "🔀",
                format!(
                    "Susun huruf acak ini menjadi kata yang benar:\n\n*{}*",
                    scramble(word).to_uppercase()
                ),
                vec![word.to_string()],
            )
            .await?
        }
        "jawab" => jawab(ctx).await?,
        "hintgame" => hintgame(ctx).await?,
        "nyerahgame" => nyerahgame(ctx).await?,
        // game papan vs bot
        "tictactoe" | "ttt" | "xo" => tictactoe(ctx).await?,
        "ulartangga" | "ut" | "snakeladder" => ulartangga(ctx, false).await?,
        "dadu" => ulartangga(ctx, true).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_unik() {
        let mut sorted = COMMANDS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), COMMANDS.len());
    }

    #[test]
    fn dataset_cukup() {
        assert!(BUCIN.len() >= 20);
        assert!(PUISI.len() >= 10);
        assert!(SENJA.len() >= 15);
        assert!(RENUNGAN.len() >= 15);
        assert!(FML.len() >= 15);
        assert!(TRUTH.len() >= 10 && DARE.len() >= 10);
        assert!(KHODAM.len() >= 30);
        assert!(WAIFU.len() >= 15 && HUSBU.len() >= 15);
        assert!(KATA_ACAK.len() >= 40);
    }

    #[test]
    fn bank_soal_cukup_dan_valid() {
        let banks: &[Bank] = &[
            BANK_ASAHOTAK, BANK_CAKLONTONG, BANK_SIAPAKAH, BANK_RIDDLE,
            BANK_TEKATEKI, BANK_TEBAKTEBAKAN, BANK_BENDERA, BANK_HEWAN,
            BANK_NEGARA, BANK_MAKANAN, BANK_PROFESI, BANK_KIMIA,
            BANK_FILM, BANK_LAGU, BANK_LIRIK, BANK_GAMBAR, BANK_KALIMAT,
            BANK_KATA, BANK_JKT48, BANK_DRAKOR, BANK_EPEP,
        ];
        assert_eq!(banks.len(), 21);
        for bank in banks {
            assert!(bank.len() >= 10, "bank soal kurang dari 10");
            for (q, answers) in *bank {
                assert!(!q.trim().is_empty());
                assert!(!answers.is_empty());
                for a in *answers {
                    assert!(!a.trim().is_empty());
                }
            }
        }
    }

    #[test]
    fn cek_jawaban_kuis() {
        let answers = vec!["korea selatan".to_string(), "korea".to_string()];
        assert!(answer_matches("Korea Selatan!", &answers));
        assert!(answer_matches("  korea  ", &answers));
        assert!(answer_matches("koreaselatan", &answers));
        assert!(!answer_matches("jepang", &answers));
        assert!(!answer_matches("", &answers));
        assert_eq!(normalize_answer("  Burung! "), "burung");
        assert_eq!(hint_of(&answers), "k____ s______");
    }

    #[test]
    fn persen_deterministik() {
        assert_eq!(percent_for("femboy:budi"), percent_for("femboy:budi"));
        assert!(percent_for("femboy:budi") <= 100);
        // Seed berbeda (hampir pasti) memberi hasil tersebar.
        let values: std::collections::HashSet<u32> =
            (0..50).map(|i| percent_for(&format!("gay:user{i}"))).collect();
        assert!(values.len() > 20);
    }

    #[test]
    fn tictactoe_menang_dan_blokir() {
        let mut board = [None; 9];
        board[0] = Some(Mark::X);
        board[1] = Some(Mark::X);
        board[2] = Some(Mark::X);
        assert_eq!(ttt_winner(&board), Some(Mark::X));

        // Bot harus memblokir X yang hampir menang.
        let mut board = [None; 9];
        board[0] = Some(Mark::X);
        board[1] = Some(Mark::X);
        board[4] = Some(Mark::O);
        ttt_bot_move(&mut board);
        assert_eq!(board[2], Some(Mark::O));

        // Bot mengambil kemenangan sendiri.
        let mut board = [None; 9];
        board[3] = Some(Mark::O);
        board[4] = Some(Mark::O);
        board[0] = Some(Mark::X);
        board[8] = Some(Mark::X);
        ttt_bot_move(&mut board);
        assert_eq!(board[5], Some(Mark::O));
        assert_eq!(ttt_winner(&board), Some(Mark::O));
    }

    #[test]
    fn ular_tangga_gerak() {
        assert_eq!(ut_move(0, 4).0, 25); // tangga
        assert_eq!(ut_move(10, 7).0, 7); // ular 17 -> 7
        assert_eq!(ut_move(98, 2).0, 100); // menang pas
        assert_eq!(ut_move(98, 5).0, 97); // pantul balik
    }

    #[test]
    fn scramble_beda_dari_asli() {
        for word in ["komputer", "sekolah", "matahari"] {
            let s = scramble(word);
            assert_ne!(s, word);
            let mut a: Vec<char> = s.chars().collect();
            let mut b: Vec<char> = word.chars().collect();
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a, b);
        }
    }
}
