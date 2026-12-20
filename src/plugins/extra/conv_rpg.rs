//! Batch C konversi 788 plugin JS (rpg/user/premium) yang belum ada:
//! job suite, casino, quest/arena/boss/duel, craft/alchemy/cooking/
//! blacksmith/enchant, pet/petshop/breeding, marry/divorce/gift, guild,
//! merchant/shop/sellall/ransel/use/stamina, hourly/weekly/dailyv2,
//! birthday, buyfitur, buykoin (tukar exp), swhd (ffmpeg lokal).
//!
//! Koin/exp/inventory/energi/cooldown memakai database/users.json yang
//! sama lewat helper pub(crate) user_pack + rpg_pack (lock yang sama).
//! Field baru (pasangan, ultah, pet, guild, fitur, quest) disimpan di
//! database/conv_rpg.json agar struct User tidak perlu diubah.
//!
//! Sengaja TIDAK diimplementasikan (API pihak ketiga, melanggar aturan
//! no-API): premium/alight (am.zervida.my.id), premium/amfinder
//! (apiii-xrina.my.id / preset-finder.izzcs.my.id), premium/amfinder2
//! (endpoint komentar TikTok). swhdv2 versi URL juga tidak: hanya media
//! reply (menghindari SSRF fetch URL sembarang).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::lib::handle::Ctx;
use crate::lib::setup;

use super::rpg_pack::{find_item, grant_exp, max_energi, max_health, regen, ITEMS};
use super::user_pack::{key, load, now_secs, save, User, LOCK};

pub const COMMANDS: &[&str] = &[
    // job suite
    "work", "freelance", "kurir", "ngojek", "ngamen", "ngemis", "mulung", "nyapu", "parkir",
    "nambalban", "jualan", "streamer", "nulis", "berladang", "garden", "woodcut", "crime",
    "maling", "rob", "steal", "beg",
    // casino
    "casino", "slot", "dice", "coinflip", "lottery",
    // klaim & aktivitas
    "hourly", "weekly", "dailyv2", "quest", "challenge", "expedition", "arena", "boss", "duel",
    "training", "meditation", "treasure",
    // craft suite
    "alchemy", "cooking", "cook", "craft", "blacksmith", "enchant",
    // pet & sosial
    "breeding", "pet", "petshop", "gift", "marry", "divorce", "guild",
    // ekonomi/item
    "merchant", "shop", "sellall", "ransel", "use", "stamina", "buykoin", "leveluprpg",
    // user
    "bataldaftar", "setbirthday", "setbday", "setultah", "settgl", "birthday", "bday", "ultah",
    "ulangtahun", "birthdaylist", "bdaylist", "listultah", "ultahlist", "listdaftar", "notiflimit",
    "buyfitur", "belifitur", "purchasefeature", "buyfeature", "levelup", "lvlup", "levelnotif",
    // premium lokal
    "swhd", "swhdv2", "swhdv3", "swhd3",
];

pub const MENU: &str = "\
╭─「 💼 *KERJA & RPG* 」
│ .work .freelance .kurir .ngojek .ngamen
│ .ngemis .beg .mulung .nyapu .parkir
│ .nambalban .jualan .streamer .nulis
│ .berladang .garden .woodcut
│ .crime .maling .rob .steal
│ .hourly .weekly .dailyv2 .quest .challenge
│ .expedition .arena .boss .duel .treasure
│ .training .meditation .stamina .leveluprpg
╰─
╭─「 🎰 *CASINO* 」
│ .casino .slot <taruhan> .dice <taruhan> [1-6]
│ .coinflip <taruhan> [heads/tails] .lottery [n1 n2 n3]
╰─
╭─「 🔨 *CRAFT & PET* 」
│ .alchemy .cooking .craft .blacksmith .enchant
│ .petshop .pet .breeding .gift
│ .merchant .shop .sellall .ransel .use <item>
│ .buykoin <exp> .buyfitur [id]
╰─
╭─「 💍 *SOSIAL & USER* 」
│ .marry @user .divorce .guild
│ .setbirthday <dd-mm> .birthday .birthdaylist
│ .listdaftar .bataldaftar .notiflimit .levelup
│ .swhd (premium, reply dokumen/media)
╰─";

const BET_MIN: i64 = 10;
const BET_MAX: i64 = 5_000;
const LOTTERY_TICKET: i64 = 100;
const FEATURE_PRICE: i64 = 3_000;

// ---------- store tambahan (conv_rpg.json) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pet {
    kind: String,
    name: String,
    #[serde(default = "one")]
    level: i64,
    #[serde(default)]
    exp: i64,
}

fn one() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Quest {
    kind: String, // "job" | "casino" | "fight"
    desc: String,
    target: i64,
    #[serde(default)]
    progress: i64,
    reward: i64,
    expires: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Extra {
    #[serde(default)]
    partner: Option<String>,
    #[serde(default)]
    love: i64,
    #[serde(default)]
    birthday: Option<String>, // "MM-DD"
    #[serde(default = "yes")]
    notif_levelup: bool,
    #[serde(default = "yes")]
    notif_limit: bool,
    #[serde(default)]
    features: Vec<String>,
    #[serde(default)]
    pet: Option<Pet>,
    #[serde(default)]
    atk_bonus: i64,
    #[serde(default)]
    def_bonus: i64,
    #[serde(default)]
    daily_streak: i64,
    #[serde(default)]
    quest: Option<Quest>,
    #[serde(default)]
    guild: Option<String>,
}

fn yes() -> bool {
    true
}

impl Default for Extra {
    fn default() -> Self {
        Extra {
            partner: None,
            love: 0,
            birthday: None,
            notif_levelup: true,
            notif_limit: true,
            features: Vec::new(),
            pet: None,
            atk_bonus: 0,
            def_bonus: 0,
            daily_streak: 0,
            quest: None,
            guild: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Guild {
    name: String,
    owner: String,
    #[serde(default)]
    members: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Store {
    #[serde(default)]
    users: HashMap<String, Extra>,
    #[serde(default)]
    guilds: HashMap<String, Guild>, // kunci: nama lowercase
}

fn store_path(ctx: &Ctx) -> PathBuf {
    PathBuf::from(&ctx.state.config.database_dir).join("conv_rpg.json")
}

fn load_store(ctx: &Ctx) -> Store {
    std::fs::read_to_string(store_path(ctx))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_store(ctx: &Ctx, store: &Store) {
    let path = store_path(ctx);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(store) {
        let _ = std::fs::write(path, s);
    }
}

// ---------- RNG (xorshift64*, pola rpg_pack) ----------

struct Rng(u64);

impl Rng {
    fn seeded() -> Self {
        let mut seed = now_secs().wrapping_mul(0x9E37_79B9_7F4A_7C15);
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            use std::io::Read;
            let mut buf = [0u8; 8];
            if f.read_exact(&mut buf).is_ok() {
                seed ^= u64::from_le_bytes(buf);
            }
        }
        Rng(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.next() % 100 < pct
    }
    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[(self.next() % list.len().max(1) as u64) as usize]
    }
}

// ---------- helper murni ----------

/// Sisa cooldown (detik), 0 bila boleh jalan.
fn cooldown_left(last: u64, cd: u64, now: u64) -> u64 {
    if last == 0 {
        return 0;
    }
    cd.saturating_sub(now.saturating_sub(last))
}

fn fmt_cd(secs: u64) -> String {
    if secs >= 86_400 {
        format!("{} hari {} jam", secs / 86_400, (secs % 86_400) / 3600)
    } else if secs >= 3600 {
        format!("{} jam {} menit", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{} menit {} detik", secs / 60, secs % 60)
    } else {
        format!("{secs} detik")
    }
}

fn owned(u: &User, id: &str) -> i64 {
    u.inventory.get(id).copied().unwrap_or(0)
}

fn add_item(u: &mut User, id: &str, qty: i64) {
    let e = u.inventory.entry(id.to_string()).or_insert(0);
    *e = e.saturating_add(qty).clamp(0, 100_000);
    if *e == 0 {
        u.inventory.remove(id);
    }
}

/// Item baru batch ini yang tidak ada di katalog rpg_pack.
const EXTRA_ITEMS: &[(&str, &str, i64)] = &[
    // (id, nama, harga jual)
    ("herba", "🌿 Herba", 25),
    ("makanan", "🍱 Makanan (+40 HP, +20 energi)", 45),
    ("padi", "🌾 Padi", 20),
    ("telur", "🥚 Telur Pet", 80),
];

fn item_name(id: &str) -> String {
    if let Some(it) = find_item(id) {
        return it.name.to_string();
    }
    EXTRA_ITEMS
        .iter()
        .find(|(i, _, _)| *i == id)
        .map(|(_, n, _)| n.to_string())
        .unwrap_or_else(|| id.to_string())
}

fn sell_price(id: &str) -> i64 {
    if let Some(it) = find_item(id) {
        return it.sell;
    }
    EXTRA_ITEMS
        .iter()
        .find(|(i, _, _)| *i == id)
        .map(|(_, _, p)| *p)
        .unwrap_or(0)
}

fn best_gear(u: &User) -> (i64, i64) {
    let atk = ITEMS
        .iter()
        .filter(|i| i.atk > 0 && owned(u, i.id) > 0)
        .map(|i| i.atk)
        .max()
        .unwrap_or(0);
    let def = ITEMS
        .iter()
        .filter(|i| i.def > 0 && owned(u, i.id) > 0)
        .map(|i| i.def)
        .max()
        .unwrap_or(0);
    (atk, def)
}

fn power(u: &User, ex: &Extra) -> i64 {
    let (atk, def) = best_gear(u);
    10 + u.level() * 3 + atk + def / 2 + ex.atk_bonus + ex.def_bonus / 2
        + ex.pet.as_ref().map(|p| p.level).unwrap_or(0)
}

/// Cek+set cooldown di u.cooldowns. Err(teks) bila masih cooldown.
fn gate(u: &mut User, act: &str, cd: u64, now: u64) -> Result<(), String> {
    let left = cooldown_left(u.cooldowns.get(act).copied().unwrap_or(0), cd, now);
    if left > 0 {
        return Err(format!("⏳ Sabar dulu, coba lagi dalam {}.", fmt_cd(left)));
    }
    u.cooldowns.insert(act.to_string(), now);
    Ok(())
}

fn spend_energi(u: &mut User, cost: i64) -> Result<(), String> {
    if u.energi < cost {
        return Err(format!(
            "⚡ Energi tidak cukup ({}/{} butuh {cost}). Tunggu regen, .meditation, atau .stamina beli.",
            u.energi,
            max_energi(u)
        ));
    }
    u.energi -= cost;
    Ok(())
}

fn quest_progress(ex: &mut Extra, kind: &str) -> String {
    if let Some(q) = ex.quest.as_mut() {
        if q.kind == kind && q.progress < q.target {
            q.progress += 1;
            if q.progress >= q.target {
                return "\n📜 *Quest selesai!* Klaim hadiahnya pakai .quest".to_string();
            }
        }
    }
    String::new()
}

// ---------- job suite (data-driven) ----------

struct Job {
    cmd: &'static str,
    label: &'static str,
    cd: u64,
    energi: i64,
    koin: (i64, i64),
    exp: (i64, i64),
    risk_pct: u64,  // peluang gagal/kena musibah
    risk_loss: i64, // denda maks saat gagal (dibatasi saldo)
    flavor: &'static str,
    fail: &'static str,
    loot: Option<(&'static str, u64)>, // (item, peluang %)
}

const fn job(
    cmd: &'static str,
    label: &'static str,
    cd: u64,
    energi: i64,
    koin: (i64, i64),
    exp: (i64, i64),
    flavor: &'static str,
) -> Job {
    Job {
        cmd,
        label,
        cd,
        energi,
        koin,
        exp,
        risk_pct: 0,
        risk_loss: 0,
        flavor,
        fail: "",
        loot: None,
    }
}

const JOBS: &[Job] = &[
    job("work", "💼 Kerja kantoran", 3600, 20, (150, 350), (20, 40), "Seharian ngantor, lembur dikit, gaji cair."),
    job("freelance", "💻 Freelance klien bule", 2700, 18, (200, 500), (25, 50), "Project dari klien luar selesai, dibayar dolar."),
    Job { risk_pct: 15, risk_loss: 60, fail: "Dikejar anjing galak, paket jatuh, ganti rugi!", ..job("kurir", "📦 Kurir paket", 900, 12, (80, 200), (10, 25), "Anter paket keliling komplek, semua sampai.") },
    job("ngojek", "🛵 Ngojek", 900, 12, (70, 190), (10, 22), "Nariki penumpang, dapat tip lumayan."),
    job("ngamen", "🎸 Ngamen", 600, 8, (30, 120), (8, 18), "Nyanyi di perempatan, ada yang ngasih receh."),
    Job { loot: Some(("makanan", 25)), ..job("ngemis", "🙏 Ngemis", 600, 5, (10, 70), (3, 10), "Ada orang baik ngasih uang.") },
    Job { loot: Some(("makanan", 25)), ..job("beg", "🙏 Mengemis", 600, 5, (10, 70), (3, 10), "Ada orang baik ngasih uang receh.") },
    Job { loot: Some(("besi", 30)), ..job("mulung", "♻️ Mulung", 900, 10, (40, 130), (8, 20), "Keliling ngumpulin barang bekas, laku dijual.") },
    Job { loot: Some(("permata", 5)), ..job("nyapu", "🧹 Nyapu jalan", 600, 8, (40, 110), (8, 18), "Nyapu jalanan pagi-pagi, upah dari RT cair.") },
    Job { risk_pct: 12, risk_loss: 80, fail: "Satpol PP datang! Kabur, uang parkir disita.", ..job("parkir", "🅿️ Tukang parkir", 900, 10, (60, 180), (10, 20), "Markirin motor di minimarket, priiit priiit.") },
    Job { risk_pct: 15, risk_loss: 100, fail: "Ban meledak pas ditambal! Ganti ban pelanggan.", ..job("nambalban", "🔧 Tambal ban", 1200, 14, (90, 240), (12, 28), "Nambal ban bocor, pelanggan puas.") },
    job("jualan", "🛒 Jualan asongan", 1200, 12, (80, 220), (12, 26), "Dagang asongan keliling, dagangan laris."),
    Job { risk_pct: 10, risk_loss: 150, fail: "Kena strike platform, donasi minggu ini hangus!", ..job("streamer", "🎮 Live streaming", 3600, 20, (250, 700), (30, 60), "Live game rame, donasi masuk deras.") },
    job("nulis", "✍️ Nulis cerpen/artikel", 2700, 15, (120, 400), (30, 60), "Tulisan dimuat, royalti cair."),
    Job { loot: Some(("padi", 80)), ..job("berladang", "🌾 Berladang", 1800, 16, (50, 150), (15, 30), "Panen di ladang, hasilnya dijual sebagian.") },
    Job { loot: Some(("herba", 85)), ..job("garden", "🌱 Berkebun", 1500, 12, (30, 100), (12, 25), "Rawat kebun, panen tanaman obat.") },
    Job { loot: Some(("kayu", 90)), ..job("woodcut", "🪓 Nebang kayu", 1200, 16, (40, 120), (15, 30), "Nebang pohon di hutan, kayu siap dijual.") },
    Job { risk_pct: 35, risk_loss: 300, fail: "Ketahuan satpam! Kabur dan bayar denda.", ..job("crime", "🏧 Bobol ATM", 3600, 25, (300, 900), (20, 45), "Berhasil bobol ATM tanpa ketahuan... kali ini.") },
    Job { risk_pct: 40, risk_loss: 200, fail: "Ketahuan mencopet! Dikejar massa, bayar ganti rugi.", ..job("maling", "👜 Copet pasar", 1800, 15, (150, 500), (15, 35), "Dompet orang lengah berhasil dicopet.") },
    Job { risk_pct: 40, risk_loss: 250, fail: "Target melawan dan lapor polisi! Bayar denda.", ..job("rob", "🔫 Merampok", 3600, 20, (200, 600), (15, 35), "Rampokan berhasil, kabur sebelum polisi datang.") },
    Job { risk_pct: 30, risk_loss: 150, fail: "Ketahuan mencuri! Disuruh bayar dua kali lipat.", ..job("steal", "🥷 Mencuri", 1800, 14, (120, 420), (12, 30), "Berhasil ngutil tanpa ketahuan.") },
];

fn find_job(cmd: &str) -> Option<&'static Job> {
    JOBS.iter().find(|j| j.cmd == cmd)
}

/// Roll hadiah job: selalu di dalam rentang tabel.
fn roll_job(rng: &mut Rng, j: &Job) -> (i64, i64) {
    (rng.range(j.koin.0, j.koin.1), rng.range(j.exp.0, j.exp.1))
}

// ---------- casino (murni, diuji) ----------

const SLOT_SYMBOLS: [&str; 6] = ["🍋", "🍒", "🔔", "⭐", "💎", "7️⃣"];
/// Pengali gross (termasuk taruhan kembali) untuk triple per simbol.
const SLOT_TRIPLE: [i64; 6] = [4, 6, 10, 15, 25, 50];

/// Payout gross slot: triple sesuai tabel, sepasang = taruhan kembali.
fn slot_payout(reels: [usize; 3], bet: i64) -> i64 {
    if bet <= 0 {
        return 0;
    }
    if reels[0] == reels[1] && reels[1] == reels[2] {
        return bet.saturating_mul(SLOT_TRIPLE[reels[0] % 6]);
    }
    if reels[0] == reels[1] || reels[1] == reels[2] || reels[0] == reels[2] {
        return bet;
    }
    0
}

/// Payout gross lottery dari jumlah angka cocok (tiket tetap).
fn lottery_payout(matches: usize) -> i64 {
    match matches {
        3 => LOTTERY_TICKET * 50,
        2 => LOTTERY_TICKET * 5,
        1 => LOTTERY_TICKET,
        _ => 0,
    }
}

fn parse_bet(ctx: &Ctx, balance: i64) -> Result<i64, String> {
    let bet: i64 = ctx
        .args
        .iter()
        .filter_map(|a| a.parse::<i64>().ok())
        .next()
        .unwrap_or(0);
    if !(BET_MIN..=BET_MAX).contains(&bet) {
        return Err(format!(
            "❌ Taruhan harus {BET_MIN}-{BET_MAX} koin. Contoh: .slot 100"
        ));
    }
    if bet > balance {
        return Err(format!("❌ Koin tidak cukup. Koinmu {balance}."));
    }
    Ok(bet)
}

// ---------- resep craft ----------

struct Recipe {
    id: &'static str,
    needs: &'static [(&'static str, i64)],
    koin: i64,
    gives: (&'static str, i64),
}

const ALCHEMY: &[Recipe] = &[
    Recipe { id: "potion", needs: &[("herba", 2)], koin: 0, gives: ("potion", 1) },
    Recipe { id: "potionbesar", needs: &[("herba", 3), ("permata", 1)], koin: 50, gives: ("potionbesar", 1) },
    Recipe { id: "umpan", needs: &[("herba", 1)], koin: 0, gives: ("umpan", 2) },
];
const COOKING: &[Recipe] = &[
    Recipe { id: "makanan", needs: &[("daging", 1)], koin: 0, gives: ("makanan", 1) },
    Recipe { id: "makananikan", needs: &[("ikan", 2)], koin: 0, gives: ("makanan", 1) },
    Recipe { id: "makananpadi", needs: &[("padi", 2), ("herba", 1)], koin: 0, gives: ("makanan", 1) },
];
const CRAFT: &[Recipe] = &[
    Recipe { id: "pedangkayu", needs: &[("kayu", 3)], koin: 0, gives: ("pedangkayu", 1) },
    Recipe { id: "armorkulit", needs: &[("kulit", 3)], koin: 0, gives: ("armorkulit", 1) },
    Recipe { id: "pancingan", needs: &[("kayu", 2), ("besi", 1)], koin: 0, gives: ("pancingan", 1) },
    Recipe { id: "beliung", needs: &[("kayu", 2), ("besi", 2)], koin: 0, gives: ("beliung", 1) },
];
const BLACKSMITH: &[Recipe] = &[
    Recipe { id: "pedangbesi", needs: &[("besi", 3), ("kayu", 1)], koin: 100, gives: ("pedangbesi", 1) },
    Recipe { id: "armorbesi", needs: &[("besi", 4)], koin: 100, gives: ("armorbesi", 1) },
    Recipe { id: "pedangemas", needs: &[("emas", 3), ("besi", 1)], koin: 300, gives: ("pedangemas", 1) },
    Recipe { id: "armoremas", needs: &[("emas", 4)], koin: 300, gives: ("armoremas", 1) },
    Recipe { id: "pedangberlian", needs: &[("berlian", 2), ("emas", 1)], koin: 800, gives: ("pedangberlian", 1) },
    Recipe { id: "armorberlian", needs: &[("berlian", 3)], koin: 800, gives: ("armorberlian", 1) },
];

fn recipe_text(title: &str, table: &[Recipe], cmd: &str) -> String {
    let mut s = format!("{title}\n");
    for r in table {
        let needs: Vec<String> = r
            .needs
            .iter()
            .map(|(id, q)| format!("{q}x {}", item_name(id)))
            .collect();
        s += &format!(
            "\n• .{cmd} {} — bahan: {}{} → {}x {}",
            r.id,
            needs.join(", "),
            if r.koin > 0 { format!(", {} koin", r.koin) } else { String::new() },
            r.gives.1,
            item_name(r.gives.0)
        );
    }
    s
}

fn do_recipe(u: &mut User, table: &[Recipe], id: &str) -> Result<String, String> {
    let r = table
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| "❌ Resep tidak dikenal, lihat daftarnya dulu.".to_string())?;
    for (item, qty) in r.needs {
        if owned(u, item) < *qty {
            return Err(format!(
                "❌ Bahan kurang: butuh {qty}x {} (punya {}).",
                item_name(item),
                owned(u, item)
            ));
        }
    }
    if u.koin < r.koin {
        return Err(format!("❌ Koin kurang, butuh {}.", r.koin));
    }
    for (item, qty) in r.needs {
        add_item(u, item, -*qty);
    }
    u.koin -= r.koin;
    add_item(u, r.gives.0, r.gives.1);
    Ok(format!(
        "✅ Berhasil membuat {}x {}!",
        r.gives.1,
        item_name(r.gives.0)
    ))
}

// ---------- pet & fitur ----------

const PETS: &[(&str, &str, i64)] = &[
    ("kucing", "🐱 Kucing", 1_000),
    ("anjing", "🐶 Anjing", 1_500),
    ("kelinci", "🐰 Kelinci", 800),
    ("burung", "🦜 Burung Beo", 2_000),
    ("serigala", "🐺 Serigala", 5_000),
    ("naga", "🐲 Naga Kecil", 15_000),
];

const FEATURES: &[(&str, &str, &str)] = &[
    ("sticker", "Sticker Unlimited", "Unlimited sticker commands"),
    ("downloader", "Downloader Pro", "Download tanpa limit"),
    ("ai", "AI Access", "Akses fitur AI premium"),
    ("tools", "Advanced Tools", "Tools eksklusif"),
    ("game", "Game Bonus", "2x rewards game"),
];

// ---------- marry/divorce (murni, diuji) ----------

fn try_marry(store: &mut Store, a: &str, b: &str) -> Result<(), String> {
    if a == b {
        return Err("❌ Tidak bisa menikahi diri sendiri.".into());
    }
    if store.users.get(a).and_then(|e| e.partner.clone()).is_some() {
        return Err("❌ Kamu sudah punya pasangan. .divorce dulu.".into());
    }
    if store.users.get(b).and_then(|e| e.partner.clone()).is_some() {
        return Err("❌ Dia sudah punya pasangan.".into());
    }
    store.users.entry(a.to_string()).or_default().partner = Some(b.to_string());
    store.users.entry(b.to_string()).or_default().partner = Some(a.to_string());
    Ok(())
}

fn try_divorce(store: &mut Store, a: &str) -> Result<String, String> {
    let partner = store
        .users
        .get(a)
        .and_then(|e| e.partner.clone())
        .ok_or_else(|| "❌ Kamu belum punya pasangan.".to_string())?;
    if let Some(e) = store.users.get_mut(a) {
        e.partner = None;
        e.love = 0;
    }
    if let Some(e) = store.users.get_mut(&partner) {
        if e.partner.as_deref() == Some(a) {
            e.partner = None;
            e.love = 0;
        }
    }
    Ok(partner)
}

// ---------- handler utama ----------

fn target_number(ctx: &Ctx) -> String {
    ctx.m
        .mentioned_jid
        .first()
        .map(|j| j.split('@').next().unwrap_or("").to_string())
        .unwrap_or_default()
}

fn name_of(users: &HashMap<String, User>, num: &str) -> String {
    users
        .get(num)
        .map(|u| u.name.clone())
        .unwrap_or_else(|| format!("@{num}"))
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    if matches!(cmd, "swhd" | "swhdv2" | "swhdv3" | "swhd3") {
        return swhd(ctx).await.map(|_| true);
    }
    let _guard = LOCK.lock().await;
    let mut users = load(ctx);
    let mut store = load_store(ctx);
    let me = key(ctx);
    let now = now_secs();
    let mut rng = Rng::seeded();
    let registered = users.get(&me).map(|u| u.registered).unwrap_or(false);
    let need_reg = "❌ Kamu belum terdaftar. Ketik .daftar <nama>.<umur>".to_string();

    let text: String = match cmd {
        // ----- info tanpa daftar -----
        "casino" => format!(
            "🎰 *CASINO*\n\n• .slot <taruhan> — triple 💎 x25, 7️⃣ x50, sepasang taruhan kembali\n• .dice <taruhan> [tebakan 1-6] — tebakan benar x5, tanpa tebakan lawan bot x1.9\n• .coinflip <taruhan> [heads/tails] — benar x1.9\n• .lottery [n1 n2 n3] — tiket {LOTTERY_TICKET} koin, 3 cocok x50\n\nTaruhan {BET_MIN}-{BET_MAX} koin. Judi pakai koin game saja, jangan kebablasan!"
        ),
        "shop" => {
            let mut s = "🛒 *SHOP RPG*\n".to_string();
            for it in ITEMS.iter().filter(|i| i.buy > 0) {
                s += &format!("\n{} — {} koin (jual {})", it.name, it.buy, it.sell);
            }
            s += "\n\nBeli: .buy <id> [qty] • Jual: .sell <id> [qty]\nHarga berubah-ubah? Cek .merchant";
            s
        }
        "petshop" if ctx.args.is_empty() => {
            let mut s = "🐾 *PETSHOP*\n".to_string();
            for (id, name, price) in PETS {
                s += &format!("\n{name} — {price} koin (.petshop {id})");
            }
            s += "\n\nPet nambah power tempur. Rawat pakai .pet";
            s
        }
        "listdaftar" => {
            let mut list: Vec<&User> = users.values().filter(|u| u.registered).collect();
            list.sort_by_key(|u| std::cmp::Reverse(u.exp));
            if list.is_empty() {
                "📋 Belum ada pengguna terdaftar.".to_string()
            } else {
                let mut s = format!("📋 *Pengguna Terdaftar* ({})\n", list.len());
                for (i, u) in list.iter().take(30).enumerate() {
                    s += &format!("\n{}. {} — Level {}", i + 1, u.name, u.level());
                }
                if list.len() > 30 {
                    s += &format!("\n…dan {} lainnya", list.len() - 30);
                }
                s
            }
        }
        "birthdaylist" | "bdaylist" | "listultah" | "ultahlist" => {
            let mut rows: Vec<(String, String)> = store
                .users
                .iter()
                .filter_map(|(num, e)| {
                    e.birthday
                        .clone()
                        .map(|b| (b, name_of(&users, num)))
                })
                .collect();
            rows.sort();
            if rows.is_empty() {
                "🎂 Belum ada yang set ulang tahun. Ketik .setbirthday <dd-mm>".to_string()
            } else {
                let mut s = "🎂 *Daftar Ulang Tahun*\n".to_string();
                for (b, name) in rows.iter().take(50) {
                    let (mm, dd) = b.split_once('-').unwrap_or(("", ""));
                    s += &format!("\n• {name} — {dd}-{mm}");
                }
                s
            }
        }
        "guild" if matches!(ctx.args.first().map(|s| s.to_lowercase()).as_deref(), None | Some("list")) => {
            if store.guilds.is_empty() {
                "🛡️ Belum ada guild. Buat pakai .guild create <nama>".to_string()
            } else {
                let mut s = "🛡️ *Daftar Guild*\n".to_string();
                for g in store.guilds.values() {
                    s += &format!(
                        "\n• *{}* — {} anggota (ketua {})",
                        g.name,
                        g.members.len(),
                        name_of(&users, &g.owner)
                    );
                }
                s += "\n\nGabung: .guild join <nama>";
                s
            }
        }
        _ if !registered => need_reg.clone(),

        // ----- job suite -----
        _ if find_job(cmd).is_some() => {
            let j = find_job(cmd).unwrap();
            let target = target_number(ctx);
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, j.cmd, j.cd, now).and_then(|_| spend_energi(u, j.energi)) {
                Err(e) => e,
                Ok(()) => {
                    let ex = store.users.entry(me.clone()).or_default();
                    if j.risk_pct > 0 && rng.chance(j.risk_pct) {
                        let loss = rng.range(j.risk_loss / 3, j.risk_loss).min(u.koin.max(0));
                        u.koin -= loss;
                        let dmg = rng.range(0, 10);
                        u.health = (u.health - dmg).max(1);
                        format!(
                            "{}\n{}\n🪙 -{loss} koin (sisa {}) ❤️ HP {} ⚡ Energi {}",
                            j.label, j.fail, u.koin, u.health, u.energi
                        )
                    } else {
                        let (mut koin, exp) = roll_job(&mut rng, j);
                        let mut extra = String::new();
                        // rob/steal ke player: ambil dari korban, bukan mint.
                        if matches!(cmd, "rob" | "steal") && !target.is_empty() && target != me {
                            if let Some(victim) = users.get(&target).filter(|v| v.registered) {
                                let cap = (victim.koin / 10).clamp(0, 500);
                                koin = koin.min(cap);
                                extra = format!("\n🎯 Korban: {}", victim.name);
                            }
                        }
                        if matches!(cmd, "rob" | "steal") && !target.is_empty() && target != me {
                            if let Some(v) = users.get_mut(&target).filter(|v| v.registered) {
                                v.koin = (v.koin - koin).max(0);
                            }
                        }
                        let u = users.get_mut(&me).unwrap();
                        u.koin = u.koin.saturating_add(koin);
                        if let Some((item, pct)) = j.loot {
                            if rng.chance(pct) {
                                add_item(u, item, 1);
                                extra += &format!("\n🎁 Dapat 1x {}", item_name(item));
                            }
                        }
                        if matches!(cmd, "ngemis" | "beg") && rng.chance(20) {
                            u.energi = (u.energi + 15).min(max_energi(u));
                            extra += "\n🍱 Dikasih nasi bungkus, +15 energi";
                        }
                        let naik = grant_exp(u, exp);
                        let q = quest_progress(ex, "job");
                        format!(
                            "{}\n{}\n🪙 +{koin} koin (total {})\n✨ +{exp} exp{naik}{extra}{q}\n❤️ HP {} ⚡ Energi {}/{}",
                            j.label, j.flavor, u.koin, u.health, u.energi, max_energi(u)
                        )
                    }
                }
            }
        }

        // ----- casino -----
        "slot" | "dice" | "coinflip" | "lottery" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, "casino", 3, now) {
                Err(e) => e,
                Ok(()) => {
                    let bet = if cmd == "lottery" {
                        if u.koin < LOTTERY_TICKET {
                            Err(format!("❌ Koin tidak cukup buat tiket {LOTTERY_TICKET}."))
                        } else {
                            Ok(LOTTERY_TICKET)
                        }
                    } else {
                        parse_bet(ctx, u.koin)
                    };
                    match bet {
                        Err(e) => e,
                        Ok(bet) => {
                            u.koin -= bet;
                            let (gross, desc) = match cmd {
                                "slot" => {
                                    let reels = [
                                        rng.range(0, 5) as usize,
                                        rng.range(0, 5) as usize,
                                        rng.range(0, 5) as usize,
                                    ];
                                    (
                                        slot_payout(reels, bet),
                                        format!(
                                            "🎰 [ {} | {} | {} ]",
                                            SLOT_SYMBOLS[reels[0]],
                                            SLOT_SYMBOLS[reels[1]],
                                            SLOT_SYMBOLS[reels[2]]
                                        ),
                                    )
                                }
                                "dice" => {
                                    let guess: i64 = ctx
                                        .args
                                        .get(1)
                                        .and_then(|a| a.parse().ok())
                                        .unwrap_or(0);
                                    let roll = rng.range(1, 6);
                                    if (1..=6).contains(&guess) {
                                        (
                                            if roll == guess { bet * 5 } else { 0 },
                                            format!("🎲 Dadu keluar *{roll}*, tebakanmu {guess}"),
                                        )
                                    } else {
                                        let bot = rng.range(1, 6);
                                        (
                                            if roll > bot {
                                                bet * 19 / 10
                                            } else if roll == bot {
                                                bet
                                            } else {
                                                0
                                            },
                                            format!("🎲 Kamu *{roll}* vs Bot *{bot}*"),
                                        )
                                    }
                                }
                                "coinflip" => {
                                    let guess = ctx
                                        .args
                                        .get(1)
                                        .map(|s| s.to_lowercase())
                                        .unwrap_or_else(|| "heads".into());
                                    let heads = rng.chance(50);
                                    let win = (guess.starts_with('h') && heads)
                                        || (guess.starts_with('t') && !heads);
                                    (
                                        if win { bet * 19 / 10 } else { 0 },
                                        format!(
                                            "🪙 Koin jatuh: *{}* (tebakanmu {guess})",
                                            if heads { "heads" } else { "tails" }
                                        ),
                                    )
                                }
                                _ => {
                                    // lottery: 3 angka 1-20 unik
                                    let mut draw: Vec<i64> = Vec::new();
                                    while draw.len() < 3 {
                                        let n = rng.range(1, 20);
                                        if !draw.contains(&n) {
                                            draw.push(n);
                                        }
                                    }
                                    let mut mine: Vec<i64> = ctx
                                        .args
                                        .iter()
                                        .filter_map(|a| a.parse::<i64>().ok())
                                        .filter(|n| (1..=20).contains(n))
                                        .collect();
                                    mine.dedup();
                                    if mine.len() != 3 {
                                        mine.clear();
                                        while mine.len() < 3 {
                                            let n = rng.range(1, 20);
                                            if !mine.contains(&n) {
                                                mine.push(n);
                                            }
                                        }
                                    }
                                    let matches =
                                        mine.iter().filter(|n| draw.contains(n)).count();
                                    (
                                        lottery_payout(matches),
                                        format!(
                                            "🎟️ Angka keluar: {} | Punyamu: {} | Cocok {matches}",
                                            draw.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("-"),
                                            mine.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("-")
                                        ),
                                    )
                                }
                            };
                            u.koin = u.koin.saturating_add(gross);
                            let net = gross - bet;
                            let ex = store.users.entry(me.clone()).or_default();
                            let q = if net > 0 { quest_progress(ex, "casino") } else { String::new() };
                            format!(
                                "{desc}\n{}\n🪙 Koin: {}{q}",
                                if net > 0 {
                                    format!("🎉 Menang +{net} koin!")
                                } else if net == 0 {
                                    "🤝 Balik modal.".to_string()
                                } else {
                                    format!("💸 Kalah {bet} koin.")
                                },
                                u.koin
                            )
                        }
                    }
                }
            }
        }

        // ----- klaim berkala -----
        "hourly" | "weekly" | "dailyv2" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            let (act, cd, koin, exp) = match cmd {
                "hourly" => ("hourly", 3600, rng.range(50, 120), 10),
                "weekly" => ("weekly", 7 * 86_400, 1_500, 300),
                _ => ("dailyv2", 20 * 3600, 0, 60), // koin dari streak di bawah
            };
            let last = u.cooldowns.get(act).copied().unwrap_or(0);
            match gate(u, act, cd, now) {
                Err(e) => e,
                Ok(()) => {
                    let mut koin = koin;
                    let mut extra = String::new();
                    if cmd == "dailyv2" {
                        let ex = store.users.entry(me.clone()).or_default();
                        if last > 0 && now.saturating_sub(last) <= 48 * 3600 {
                            ex.daily_streak += 1;
                        } else {
                            ex.daily_streak = 1;
                        }
                        koin = (250 + 50 * ex.daily_streak).min(1_000);
                        extra = format!("\n🔥 Streak {} hari", ex.daily_streak);
                    }
                    u.koin = u.koin.saturating_add(koin);
                    let naik = grant_exp(u, exp);
                    format!(
                        "🎁 *{} diklaim!* +{koin} koin, +{exp} exp{naik}{extra}\n🪙 Koin: {}",
                        cmd, u.koin
                    )
                }
            }
        }

        // ----- quest & challenge -----
        "quest" => {
            let ex = store.users.entry(me.clone()).or_default();
            if ex.quest.as_ref().map(|q| now > q.expires).unwrap_or(false) {
                ex.quest = None;
            }
            match ex.quest.clone() {
                Some(q) if q.progress >= q.target => {
                    ex.quest = None;
                    let u = users.get_mut(&me).unwrap();
                    u.koin = u.koin.saturating_add(q.reward);
                    let naik = grant_exp(u, 50);
                    format!(
                        "📜 *Quest selesai:* {}\n🎁 +{} koin, +50 exp{naik}\n🪙 Koin: {}",
                        q.desc, q.reward, u.koin
                    )
                }
                Some(q) => format!(
                    "📜 *Quest aktif:* {}\nProgress: {}/{} • Hadiah {} koin\nBerakhir dalam {}",
                    q.desc,
                    q.progress,
                    q.target,
                    q.reward,
                    fmt_cd(q.expires.saturating_sub(now))
                ),
                None => {
                    let (kind, desc, target, reward) = *rng.pick(&[
                        ("job", "Selesaikan 3x kerja (job apa saja)", 3, 400),
                        ("job", "Selesaikan 5x kerja (job apa saja)", 5, 700),
                        ("casino", "Menang casino 2x", 2, 500),
                        ("fight", "Menang arena/duel/boss 2x", 2, 600),
                    ]);
                    ex.quest = Some(Quest {
                        kind: kind.to_string(),
                        desc: desc.to_string(),
                        target,
                        progress: 0,
                        reward,
                        expires: now + 86_400,
                    });
                    format!("📜 *Quest baru:* {desc}\n🎁 Hadiah {reward} koin + 50 exp (24 jam)")
                }
            }
        }
        "challenge" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, "challenge", 86_400, now).and_then(|_| spend_energi(u, 25)) {
                Err(e) => e,
                Ok(()) => {
                    let ex = store.users.entry(me.clone()).or_default();
                    let mine = power(u, ex) + rng.range(0, 30);
                    let foe = 25 + u.level() * 4 + rng.range(0, 30);
                    if mine >= foe {
                        let koin = rng.range(400, 800);
                        u.koin = u.koin.saturating_add(koin);
                        let naik = grant_exp(u, 80);
                        format!("🏆 *Daily challenge menang!* Power {mine} vs {foe}\n🪙 +{koin} koin ✨ +80 exp{naik}")
                    } else {
                        let dmg = rng.range(10, 25);
                        u.health = (u.health - dmg).max(1);
                        let naik = grant_exp(u, 20);
                        format!("💀 *Daily challenge kalah.* Power {mine} vs {foe}\n💥 -{dmg} HP ✨ +20 exp{naik}")
                    }
                }
            }
        }
        "expedition" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, "expedition", 7200, now).and_then(|_| spend_energi(u, 20)) {
                Err(e) => e,
                Ok(()) => {
                    let loot = *rng.pick(&[
                        ("kayu", 2), ("besi", 2), ("herba", 3), ("emas", 1),
                        ("permata", 1), ("kulit", 2), ("daging", 2),
                    ]);
                    add_item(u, loot.0, loot.1);
                    let koin = rng.range(50, 250);
                    u.koin = u.koin.saturating_add(koin);
                    let naik = grant_exp(u, 40);
                    format!(
                        "🧭 *Ekspedisi pulang!*\n🎁 {}x {}\n🪙 +{koin} koin ✨ +40 exp{naik}",
                        loot.1,
                        item_name(loot.0)
                    )
                }
            }
        }
        "treasure" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, "treasure", 4 * 3600, now).and_then(|_| spend_energi(u, 10)) {
                Err(e) => e,
                Ok(()) => {
                    if rng.chance(15) {
                        let dmg = rng.range(5, 20);
                        u.health = (u.health - dmg).max(1);
                        format!("🪤 Peti harta ternyata jebakan! 💥 -{dmg} HP (sisa {})", u.health)
                    } else {
                        let koin = rng.range(100, 600);
                        u.koin = u.koin.saturating_add(koin);
                        let mut extra = String::new();
                        if rng.chance(40) {
                            let item = *rng.pick(&["permata", "emas", "berlian", "potion"]);
                            add_item(u, item, 1);
                            extra = format!("\n🎁 Bonus 1x {}", item_name(item));
                        }
                        let naik = grant_exp(u, 30);
                        format!("💰 *Peti harta terbuka!* 🪙 +{koin} koin ✨ +30 exp{naik}{extra}")
                    }
                }
            }
        }

        // ----- combat -----
        "arena" | "boss" | "duel" => {
            let target = target_number(ctx);
            let (cd, energi) = match cmd {
                "arena" => (1800, 15),
                "boss" => (6 * 3600, 30),
                _ => (900, 15),
            };
            // Power lawan dihitung sebelum borrow mutabel.
            let foe_power = if cmd == "duel" && !target.is_empty() && target != me {
                match users.get(&target).filter(|v| v.registered) {
                    Some(v) => {
                        let vex = store.users.get(&target).cloned().unwrap_or_default();
                        Some((power(v, &vex), v.name.clone()))
                    }
                    None => None,
                }
            } else {
                None
            };
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, cmd, cd, now).and_then(|_| spend_energi(u, energi)) {
                Err(e) => e,
                Ok(()) => {
                    let ex = store.users.entry(me.clone()).or_default();
                    let mine = power(u, ex) + rng.range(0, 25);
                    let (foe, foe_name) = match (&foe_power, cmd) {
                        (Some((p, n)), _) => (*p + rng.range(0, 25), n.clone()),
                        (None, "boss") => (
                            45 + u.level() * 6 + rng.range(0, 35),
                            (*rng.pick(&["🐉 Naga Api", "👹 Ogre Raksasa", "💀 Raja Tengkorak", "🕷️ Ratu Laba-laba"])).to_string(),
                        ),
                        (None, "duel") => (15 + u.level() * 3 + rng.range(0, 25), "🤖 Bot Duel".to_string()),
                        _ => (20 + u.level() * 4 + rng.range(0, 25), "⚔️ Gladiator Arena".to_string()),
                    };
                    if mine >= foe {
                        let (koin, exp) = match cmd {
                            "boss" => (rng.range(800, 2000), 150),
                            "arena" => (rng.range(150, 400), 50),
                            _ => (rng.range(50, 200), 40),
                        };
                        let mut koin = koin;
                        // Duel vs player: hadiah diambil dari yang kalah (cap).
                        if foe_power.is_some() {
                            if let Some(v) = users.get_mut(&target) {
                                koin = koin.min((v.koin / 10).clamp(0, 300));
                                v.koin = (v.koin - koin).max(0);
                            }
                        }
                        let u = users.get_mut(&me).unwrap();
                        u.koin = u.koin.saturating_add(koin);
                        let mut extra = String::new();
                        if cmd == "boss" && rng.chance(60) {
                            let item = *rng.pick(&["berlian", "permata", "potionbesar"]);
                            add_item(u, item, 1);
                            extra = format!("\n🎁 Drop boss: 1x {}", item_name(item));
                        }
                        let naik = grant_exp(u, exp);
                        let q = quest_progress(ex, "fight");
                        format!(
                            "🏆 *Menang lawan {foe_name}!* Power {mine} vs {foe}\n🪙 +{koin} koin ✨ +{exp} exp{naik}{extra}{q}\n❤️ HP {} ⚡ Energi {}",
                            u.health, u.energi
                        )
                    } else {
                        let dmg = rng.range(10, if cmd == "boss" { 40 } else { 25 });
                        u.health = (u.health - dmg).max(1);
                        let naik = grant_exp(u, 15);
                        format!(
                            "💀 *Kalah dari {foe_name}.* Power {mine} vs {foe}\n💥 -{dmg} HP (sisa {}) ✨ +15 exp{naik}",
                            u.health
                        )
                    }
                }
            }
        }
        "training" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, "training", 1800, now).and_then(|_| spend_energi(u, 20)) {
                Err(e) => e,
                Ok(()) => {
                    let ex = store.users.entry(me.clone()).or_default();
                    let mut extra = String::new();
                    if ex.atk_bonus < 30 && rng.chance(30) {
                        ex.atk_bonus += 1;
                        extra = format!("\n💪 ATK bonus naik jadi +{}", ex.atk_bonus);
                    }
                    let exp = rng.range(30, 60);
                    let naik = grant_exp(u, exp);
                    format!("🏋️ *Latihan selesai!* ✨ +{exp} exp{naik}{extra}\n⚡ Energi {}", u.energi)
                }
            }
        }
        "meditation" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            match gate(u, "meditation", 3600, now) {
                Err(e) => e,
                Ok(()) => {
                    u.health = (u.health + 40).min(max_health(u));
                    u.energi = (u.energi + 40).min(max_energi(u));
                    let naik = grant_exp(u, 10);
                    format!(
                        "🧘 *Meditasi tenang...* +40 HP, +40 energi ✨ +10 exp{naik}\n❤️ HP {}/{} ⚡ Energi {}/{}",
                        u.health,
                        max_health(u),
                        u.energi,
                        max_energi(u)
                    )
                }
            }
        }

        // ----- craft suite -----
        "alchemy" | "cooking" | "cook" | "craft" | "blacksmith" => {
            let (title, table): (&str, &[Recipe]) = match cmd {
                "alchemy" => ("⚗️ *ALCHEMY* — buat potion dari herba (.garden)", ALCHEMY),
                "cooking" | "cook" => ("🍳 *COOKING* — masak makanan penambah HP/energi", COOKING),
                "craft" => ("🔨 *CRAFT* — buat item dari material", CRAFT),
                _ => ("⚒️ *BLACKSMITH* — tempa senjata & armor", BLACKSMITH),
            };
            let id = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            if id.is_empty() {
                recipe_text(title, table, cmd)
            } else {
                let u = users.get_mut(&me).unwrap();
                match do_recipe(u, table, &id) {
                    Ok(msg) => {
                        let naik = grant_exp(u, 15);
                        format!("{msg}\n✨ +15 exp{naik}")
                    }
                    Err(e) => e,
                }
            }
        }
        "enchant" => {
            let u = users.get_mut(&me).unwrap();
            let ex = store.users.entry(me.clone()).or_default();
            if ex.atk_bonus >= 50 {
                "✨ Enchant sudah maksimal (ATK +50).".to_string()
            } else if owned(u, "permata") < 1 {
                "❌ Butuh 1x 🔮 Permata buat enchant. Dapat dari mining/adventure/boss.".to_string()
            } else if u.koin < 200 {
                "❌ Butuh 200 koin buat biaya enchant.".to_string()
            } else if rng.chance(70) {
                add_item(u, "permata", -1);
                u.koin -= 200;
                ex.atk_bonus = (ex.atk_bonus + 2).min(50);
                format!("✨ *Enchant berhasil!* ATK bonus sekarang +{}", ex.atk_bonus)
            } else {
                add_item(u, "permata", -1);
                u.koin -= 200;
                "💥 Enchant gagal, permata pecah. Coba lagi nanti.".to_string()
            }
        }

        // ----- pet -----
        "petshop" => {
            let id = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            match PETS.iter().find(|(p, _, _)| *p == id) {
                None => "❌ Pet tidak dikenal. Ketik .petshop buat daftar.".to_string(),
                Some((kind, name, price)) => {
                    let ex = store.users.entry(me.clone()).or_default();
                    let u = users.get_mut(&me).unwrap();
                    if ex.pet.is_some() {
                        "❌ Kamu sudah punya pet. Lihat .pet".to_string()
                    } else if u.koin < *price {
                        format!("❌ Koin tidak cukup. {name} harganya {price}, koinmu {}.", u.koin)
                    } else {
                        u.koin -= price;
                        ex.pet = Some(Pet {
                            kind: kind.to_string(),
                            name: name.to_string(),
                            level: 1,
                            exp: 0,
                        });
                        format!("🎉 Kamu mengadopsi {name}! Rawat pakai .pet feed / .pet train")
                    }
                }
            }
        }
        "pet" => {
            let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            let ex = store.users.entry(me.clone()).or_default();
            match ex.pet.clone() {
                None => "🐾 Kamu belum punya pet. Beli di .petshop".to_string(),
                Some(pet) => match sub.as_str() {
                    "feed" => {
                        let u = users.get_mut(&me).unwrap();
                        let food = ["makanan", "daging", "ikan"]
                            .into_iter()
                            .find(|f| owned(u, f) > 0);
                        match food {
                            None => "❌ Tidak ada makanan/daging/ikan di ransel.".to_string(),
                            Some(f) => {
                                add_item(u, f, -1);
                                let p = ex.pet.as_mut().unwrap();
                                p.exp += 30;
                                let mut extra = String::new();
                                if p.exp >= p.level * 100 {
                                    p.exp = 0;
                                    p.level += 1;
                                    extra = format!("\n⭐ Pet naik level {}!", p.level);
                                }
                                format!("🍖 {} makan {} (+30 pet exp){extra}", pet.name, item_name(f))
                            }
                        }
                    }
                    "train" => {
                        let u = users.get_mut(&me).unwrap();
                        regen(u, now);
                        match gate(u, "pettrain", 1800, now).and_then(|_| spend_energi(u, 10)) {
                            Err(e) => e,
                            Ok(()) => {
                                let p = ex.pet.as_mut().unwrap();
                                p.exp += 50;
                                let mut extra = String::new();
                                if p.exp >= p.level * 100 {
                                    p.exp = 0;
                                    p.level += 1;
                                    extra = format!("\n⭐ Pet naik level {}!", p.level);
                                }
                                let naik = grant_exp(u, 20);
                                format!("🏋️ {} latihan keras (+50 pet exp) ✨ +20 exp{naik}{extra}", pet.name)
                            }
                        }
                    }
                    "rename" => {
                        let new_name = ctx.args[1..].join(" ");
                        if new_name.is_empty() || new_name.chars().count() > 24 {
                            "❌ Format: .pet rename <nama maks 24 karakter>".to_string()
                        } else {
                            ex.pet.as_mut().unwrap().name = new_name.clone();
                            format!("✅ Nama pet diganti jadi *{new_name}*")
                        }
                    }
                    _ => format!(
                        "🐾 *Pet kamu*\n\n{} ({})\n⭐ Level {} (exp {}/{})\n💪 Bonus power +{}\n\n.pet feed • .pet train • .pet rename <nama>",
                        pet.name,
                        pet.kind,
                        pet.level,
                        pet.exp,
                        pet.level * 100,
                        pet.level
                    ),
                },
            }
        }
        "breeding" => {
            let ex = store.users.entry(me.clone()).or_default();
            let u = users.get_mut(&me).unwrap();
            match ex.pet.clone() {
                None => "❌ Kamu belum punya pet. Beli di .petshop".to_string(),
                Some(pet) if pet.level < 5 => {
                    format!("❌ Pet harus level 5+ buat breeding (sekarang {}).", pet.level)
                }
                Some(_) if u.koin < 500 => "❌ Biaya breeding 500 koin.".to_string(),
                Some(pet) => match gate(u, "breeding", 24 * 3600, now) {
                    Err(e) => e,
                    Ok(()) => {
                        u.koin -= 500;
                        add_item(u, "telur", 1);
                        format!(
                            "🥚 {} bertelur! Dapat 1x 🥚 Telur Pet (jual .sellall / .merchant jual telur)",
                            pet.name
                        )
                    }
                },
            }
        }
        "gift" => {
            let target = target_number(ctx);
            let ex = store.users.entry(me.clone()).or_default();
            let dest = if !target.is_empty() {
                target
            } else {
                ex.partner.clone().unwrap_or_default()
            };
            if dest.is_empty() || dest == me {
                "❌ Format: .gift @user <koin> (atau gift ke pasangan tanpa mention)".to_string()
            } else if !users.get(&dest).map(|v| v.registered).unwrap_or(false) {
                "❌ Penerima belum terdaftar.".to_string()
            } else {
                let amount: i64 = ctx
                    .args
                    .iter()
                    .filter_map(|a| a.parse::<i64>().ok())
                    .next()
                    .unwrap_or(100);
                let u = users.get_mut(&me).unwrap();
                if !(10..=10_000).contains(&amount) || u.koin < amount {
                    format!("❌ Jumlah gift 10-10000 dan tidak boleh melebihi koinmu ({}).", u.koin)
                } else {
                    u.koin -= amount;
                    let dest_name = name_of(&users, &dest);
                    if let Some(v) = users.get_mut(&dest) {
                        v.koin = v.koin.saturating_add(amount);
                    }
                    let mut extra = String::new();
                    if ex.partner.as_deref() == Some(dest.as_str()) {
                        ex.love += amount / 50 + 1;
                        extra = format!("\n❤️ Love naik jadi {}", ex.love);
                    }
                    format!("🎁 Gift {amount} koin terkirim ke {dest_name}!{extra}")
                }
            }
        }

        // ----- marry / divorce / guild -----
        "marry" => {
            let target = target_number(ctx);
            if target.is_empty() {
                let ex = store.users.entry(me.clone()).or_default();
                match &ex.partner {
                    Some(p) => format!(
                        "💍 Pasanganmu: {} (❤️ love {})\nCerai: .divorce",
                        name_of(&users, p),
                        ex.love
                    ),
                    None => "💍 Kamu masih jomblo. Lamar pakai .marry @user".to_string(),
                }
            } else if !users.get(&target).map(|v| v.registered).unwrap_or(false) {
                "❌ Dia belum terdaftar (.daftar dulu).".to_string()
            } else {
                match try_marry(&mut store, &me, &target) {
                    Ok(()) => format!(
                        "💍🎉 *{} ❤️ {}* resmi menikah! Gift pasangan pakai .gift",
                        name_of(&users, &me),
                        name_of(&users, &target)
                    ),
                    Err(e) => e,
                }
            }
        }
        "divorce" => match try_divorce(&mut store, &me) {
            Ok(p) => format!("💔 Kamu resmi bercerai dari {}.", name_of(&users, &p)),
            Err(e) => e,
        },
        "guild" => {
            let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            let gname = ctx.args[1..].join(" ");
            let gkey = gname.to_lowercase();
            match sub.as_str() {
                "create" => {
                    if gname.is_empty() || gname.chars().count() > 24 {
                        "❌ Format: .guild create <nama maks 24 karakter>".to_string()
                    } else if store.users.get(&me).and_then(|e| e.guild.clone()).is_some() {
                        "❌ Kamu sudah di guild. .guild leave dulu.".to_string()
                    } else if store.guilds.contains_key(&gkey) {
                        "❌ Nama guild sudah dipakai.".to_string()
                    } else {
                        let u = users.get_mut(&me).unwrap();
                        if u.koin < 1_000 {
                            format!("❌ Buat guild butuh 1000 koin (koinmu {}).", u.koin)
                        } else {
                            u.koin -= 1_000;
                            store.guilds.insert(
                                gkey.clone(),
                                Guild {
                                    name: gname.clone(),
                                    owner: me.clone(),
                                    members: vec![me.clone()],
                                },
                            );
                            store.users.entry(me.clone()).or_default().guild = Some(gkey);
                            format!("🛡️ Guild *{gname}* resmi berdiri! Kamu ketuanya.")
                        }
                    }
                }
                "join" => {
                    if store.users.get(&me).and_then(|e| e.guild.clone()).is_some() {
                        "❌ Kamu sudah di guild. .guild leave dulu.".to_string()
                    } else if let Some(g) = store.guilds.get_mut(&gkey) {
                        if g.members.len() >= 50 {
                            "❌ Guild penuh (50 anggota).".to_string()
                        } else {
                            g.members.push(me.clone());
                            let label = g.name.clone();
                            store.users.entry(me.clone()).or_default().guild = Some(gkey);
                            format!("🛡️ Kamu bergabung ke guild *{label}*!")
                        }
                    } else {
                        "❌ Guild tidak ditemukan. Lihat .guild list".to_string()
                    }
                }
                "leave" => {
                    let cur = store.users.get(&me).and_then(|e| e.guild.clone());
                    match cur {
                        None => "❌ Kamu tidak di guild mana pun.".to_string(),
                        Some(gk) => {
                            let mut dissolved = false;
                            if let Some(g) = store.guilds.get_mut(&gk) {
                                g.members.retain(|m| m != &me);
                                if g.owner == me {
                                    if let Some(next) = g.members.first().cloned() {
                                        g.owner = next;
                                    } else {
                                        dissolved = true;
                                    }
                                }
                            }
                            if dissolved {
                                store.guilds.remove(&gk);
                            }
                            store.users.entry(me.clone()).or_default().guild = None;
                            "🛡️ Kamu keluar dari guild.".to_string()
                        }
                    }
                }
                "info" => {
                    let cur = if gkey.is_empty() {
                        store.users.get(&me).and_then(|e| e.guild.clone())
                    } else {
                        Some(gkey)
                    };
                    match cur.and_then(|gk| store.guilds.get(&gk).cloned()) {
                        None => "❌ Guild tidak ditemukan. .guild list".to_string(),
                        Some(g) => {
                            let members: Vec<String> =
                                g.members.iter().map(|m| name_of(&users, m)).collect();
                            format!(
                                "🛡️ *{}*\n👑 Ketua: {}\n👥 Anggota ({}): {}",
                                g.name,
                                name_of(&users, &g.owner),
                                g.members.len(),
                                members.join(", ")
                            )
                        }
                    }
                }
                _ => "🛡️ *GUILD*\n.guild create <nama> (1000 koin)\n.guild join <nama>\n.guild leave\n.guild list\n.guild info [nama]".to_string(),
            }
        }

        // ----- ekonomi & item -----
        "merchant" => {
            // Harga NPC berubah tiap hari (deterministik per hari+item).
            let day = now / 86_400;
            let factor = |id: &str| -> i64 {
                let mut h = day.wrapping_mul(0x9E37_79B9);
                for b in id.bytes() {
                    h = h.wrapping_mul(31).wrapping_add(b as u64);
                }
                70 + (h % 61) as i64 // 70-130%
            };
            let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            let id = ctx.args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
            let qty: i64 = ctx.args.get(2).and_then(|a| a.parse().ok()).unwrap_or(1);
            match sub.as_str() {
                "beli" | "buy" => {
                    let base = find_item(&id).map(|i| i.buy).unwrap_or(0);
                    if base <= 0 {
                        "❌ Merchant tidak menjual item itu. Lihat .merchant".to_string()
                    } else if !(1..=1000).contains(&qty) {
                        "❌ Jumlah 1-1000.".to_string()
                    } else {
                        let price = (base * factor(&id) / 100).max(1);
                        let total = price.saturating_mul(qty);
                        let u = users.get_mut(&me).unwrap();
                        if u.koin < total {
                            format!("❌ Koin tidak cukup. Butuh {total} ({price}/item), koinmu {}.", u.koin)
                        } else {
                            u.koin -= total;
                            add_item(u, &id, qty);
                            format!("🧙 Beli {qty}x {} seharga {total} koin dari merchant.", item_name(&id))
                        }
                    }
                }
                "jual" | "sell" => {
                    let base = sell_price(&id);
                    if base <= 0 {
                        "❌ Item itu tidak bisa dijual.".to_string()
                    } else if !(1..=1000).contains(&qty) {
                        "❌ Jumlah 1-1000.".to_string()
                    } else {
                        let u = users.get_mut(&me).unwrap();
                        if owned(u, &id) < qty {
                            format!("❌ Kamu hanya punya {}x {}.", owned(u, &id), item_name(&id))
                        } else {
                            let price = (base * factor(&id) / 100).max(1);
                            let total = price.saturating_mul(qty);
                            add_item(u, &id, -qty);
                            u.koin = u.koin.saturating_add(total);
                            format!("🧙 Jual {qty}x {} ke merchant, dapat {total} koin.", item_name(&id))
                        }
                    }
                }
                _ => {
                    let mut s = "🧙 *MERCHANT* (harga berubah tiap hari)\n".to_string();
                    for it in ITEMS.iter().filter(|i| i.buy > 0) {
                        s += &format!(
                            "\n{} [{}] — beli {} / jual {}",
                            it.name,
                            it.id,
                            (it.buy * factor(it.id) / 100).max(1),
                            (it.sell * factor(it.id) / 100).max(1)
                        );
                    }
                    s += "\n\n.merchant beli <id> [qty] • .merchant jual <id> [qty]";
                    s
                }
            }
        }
        "sellall" => {
            let u = users.get_mut(&me).unwrap();
            let ids: Vec<String> = u.inventory.keys().cloned().collect();
            let (mut total, mut lines) = (0i64, String::new());
            for id in ids {
                let price = sell_price(&id);
                let qty = owned(u, &id);
                if price > 0 && qty > 0 {
                    total = total.saturating_add(price.saturating_mul(qty));
                    lines += &format!("\n• {qty}x {} = {} koin", item_name(&id), price * qty);
                    add_item(u, &id, -qty);
                }
            }
            if total == 0 {
                "🎒 Tidak ada item yang bisa dijual di ransel.".to_string()
            } else {
                u.koin = u.koin.saturating_add(total);
                format!("💰 *Semua terjual!*{lines}\n🪙 +{total} koin (total {})", u.koin)
            }
        }
        "ransel" => {
            let u = users.get(&me).unwrap();
            if u.inventory.is_empty() {
                "🎒 Ransel kosong. Kerja/berburu/mining dulu buat dapat item.".to_string()
            } else {
                let mut rows: Vec<(&String, &i64)> = u.inventory.iter().collect();
                rows.sort();
                let mut s = "🎒 *RANSEL*\n".to_string();
                let mut value = 0i64;
                for (id, qty) in rows {
                    let v = sell_price(id) * qty;
                    value += v;
                    s += &format!("\n• {qty}x {} (nilai jual {v})", item_name(id));
                }
                s += &format!(
                    "\n\n💰 Total nilai jual: {value} koin (.sellall)\n🪙 Koin: {} 🏦 Bank: {}",
                    u.koin, u.bank
                );
                s
            }
        }
        "use" => {
            let id = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            let qty: i64 = ctx
                .args
                .get(1)
                .and_then(|a| a.parse().ok())
                .unwrap_or(1)
                .clamp(1, 20);
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            if id.is_empty() {
                "❌ Format: .use <item> [qty] — potion, potionbesar, makanan, herba".to_string()
            } else if owned(u, &id) < qty {
                format!("❌ Kamu hanya punya {}x {}.", owned(u, &id), item_name(&id))
            } else {
                match id.as_str() {
                    "potion" => {
                        add_item(u, &id, -qty);
                        u.health = (u.health + 50 * qty).min(max_health(u));
                        format!("🧪 Pakai {qty}x potion. ❤️ HP {}/{}", u.health, max_health(u))
                    }
                    "potionbesar" => {
                        add_item(u, &id, -1);
                        u.health = max_health(u);
                        format!("🧪 HP pulih penuh! ❤️ {}/{}", u.health, max_health(u))
                    }
                    "makanan" => {
                        add_item(u, &id, -qty);
                        u.health = (u.health + 40 * qty).min(max_health(u));
                        u.energi = (u.energi + 20 * qty).min(max_energi(u));
                        format!(
                            "🍱 Makan {qty}x makanan. ❤️ HP {} ⚡ Energi {}",
                            u.health, u.energi
                        )
                    }
                    "herba" => {
                        add_item(u, &id, -qty);
                        u.health = (u.health + 10 * qty).min(max_health(u));
                        format!("🌿 Kunyah {qty}x herba. ❤️ HP {}", u.health)
                    }
                    _ => format!("❌ {} tidak bisa dipakai langsung.", item_name(&id)),
                }
            }
        }
        "stamina" => {
            let u = users.get_mut(&me).unwrap();
            regen(u, now);
            let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            if sub == "beli" || sub == "buy" {
                let want: i64 = ctx.args.get(1).and_then(|a| a.parse().ok()).unwrap_or(50);
                let room = (max_energi(u) - u.energi).max(0);
                let qty = want.clamp(1, 200).min(room);
                let cost = qty * 10;
                if qty <= 0 {
                    "⚡ Stamina sudah penuh.".to_string()
                } else if u.koin < cost {
                    format!("❌ Butuh {cost} koin buat {qty} stamina (10 koin/stamina), koinmu {}.", u.koin)
                } else {
                    u.koin -= cost;
                    u.energi += qty;
                    format!("⚡ +{qty} stamina seharga {cost} koin. Stamina {}/{}", u.energi, max_energi(u))
                }
            } else {
                format!(
                    "⚡ *Stamina* {}/{}\n❤️ HP {}/{}\n\nRegen 1/menit. Beli: .stamina beli <jumlah> (10 koin/stamina)\nPulihkan: .meditation / .use makanan",
                    u.energi,
                    max_energi(u),
                    u.health,
                    max_health(u)
                )
            }
        }
        "buykoin" => {
            // JS: tukar EXP menjadi koin (bukan pembayaran uang asli).
            let amount: i64 = ctx
                .args
                .iter()
                .filter_map(|a| a.parse::<i64>().ok())
                .next()
                .unwrap_or(0);
            let u = users.get_mut(&me).unwrap();
            if amount < 10 {
                format!(
                    "🪙 *Tukar EXP → Koin*\nKurs: 10 exp = 8 koin\nExp kamu: {}\nFormat: .buykoin <jumlah exp>",
                    u.exp
                )
            } else if amount > u.exp {
                format!("❌ Exp tidak cukup. Exp kamu {}.", u.exp)
            } else {
                let koin = amount / 10 * 8;
                u.exp -= amount / 10 * 10;
                u.koin = u.koin.saturating_add(koin);
                format!("🪙 Tukar {} exp → +{koin} koin (total {})", amount / 10 * 10, u.koin)
            }
        }
        "leveluprpg" | "levelup" | "lvlup" | "levelnotif" => {
            let ex = store.users.entry(me.clone()).or_default();
            ex.notif_levelup = !ex.notif_levelup;
            format!(
                "⭐ Notifikasi level up sekarang *{}*.",
                if ex.notif_levelup { "AKTIF" } else { "MATI" }
            )
        }

        // ----- user -----
        "bataldaftar" => {
            let u = users.get_mut(&me).unwrap();
            u.registered = false;
            "🗑️ Pendaftaran dibatalkan, akun dinonaktifkan. Ketik .daftar untuk mengaktifkan lagi (koin & progress tetap tercatat).".to_string()
        }
        "setbirthday" | "setbday" | "setultah" | "settgl" => {
            let raw = ctx.text.trim().replace('/', "-");
            let parts: Vec<&str> = raw.split('-').collect();
            let parsed = if parts.len() >= 2 {
                match (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                    (Ok(d), Ok(m)) if (1..=31).contains(&d) && (1..=12).contains(&m) => {
                        Some((d, m))
                    }
                    _ => None,
                }
            } else {
                None
            };
            match parsed {
                Some((d, m)) => {
                    store.users.entry(me.clone()).or_default().birthday =
                        Some(format!("{m:02}-{d:02}"));
                    format!("🎂 Ulang tahunmu diset ke {d:02}-{m:02}.")
                }
                None => "❌ Format: .setbirthday <dd-mm> contoh .setbirthday 17-08".to_string(),
            }
        }
        "birthday" | "bday" | "ultah" | "ulangtahun" => {
            let target = target_number(ctx);
            let who = if target.is_empty() { me.clone() } else { target };
            match store.users.get(&who).and_then(|e| e.birthday.clone()) {
                Some(b) => {
                    let (mm, dd) = b.split_once('-').unwrap_or(("", ""));
                    format!("🎂 Ulang tahun {}: {dd}-{mm}", name_of(&users, &who))
                }
                None => format!(
                    "🎂 {} belum set ulang tahun.{}",
                    name_of(&users, &who),
                    if who == me { " Ketik .setbirthday <dd-mm>" } else { "" }
                ),
            }
        }
        "notiflimit" => {
            let ex = store.users.entry(me.clone()).or_default();
            ex.notif_limit = !ex.notif_limit;
            format!(
                "🔔 Notifikasi potong limit sekarang *{}*.",
                if ex.notif_limit { "AKTIF" } else { "MATI" }
            )
        }
        "buyfitur" | "belifitur" | "purchasefeature" | "buyfeature" => {
            let id = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            let ex = store.users.entry(me.clone()).or_default();
            if ctx.is_prem {
                "✨ Kamu premium, semua fitur sudah ter-unlock!".to_string()
            } else if id.is_empty() {
                let u = users.get(&me).unwrap();
                let mut s = format!(
                    "🛒 *BUY FITUR* — {FEATURE_PRICE} koin/fitur\n🪙 Koinmu: {}\n",
                    u.koin
                );
                for (fid, name, desc) in FEATURES {
                    s += &format!(
                        "\n{} *{name}* (`{fid}`)\n   _{desc}_",
                        if ex.features.iter().any(|f| f == fid) { "✅" } else { "🔒" }
                    );
                }
                s += "\n\nBeli: .buyfitur <id>";
                s
            } else {
                match FEATURES.iter().find(|(fid, _, _)| *fid == id) {
                    None => "❌ Fitur tidak dikenal. Ketik .buyfitur".to_string(),
                    Some((fid, name, _)) => {
                        if ex.features.iter().any(|f| f == fid) {
                            format!("✅ Fitur *{name}* sudah kamu miliki.")
                        } else {
                            let u = users.get_mut(&me).unwrap();
                            if u.koin < FEATURE_PRICE {
                                format!(
                                    "❌ Koin tidak cukup. Butuh {FEATURE_PRICE}, koinmu {}.",
                                    u.koin
                                )
                            } else {
                                u.koin -= FEATURE_PRICE;
                                ex.features.push(fid.to_string());
                                format!("🎉 Fitur *{name}* berhasil dibeli seharga {FEATURE_PRICE} koin!")
                            }
                        }
                    }
                }
            }
        }
        _ => return Ok(false),
    };
    save(ctx, &users);
    save_store(ctx, &store);
    ctx.reply(text).await?;
    Ok(true)
}

// ---------- swhd: dokumen/media -> media HD (ffmpeg lokal, premium) ----------

async fn swhd(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.is_prem {
        return ctx
            .reply("🔒 Fitur premium. Reply dokumen video/gambar dengan .swhd setelah jadi premium.")
            .await;
    }
    let (msg, mime) = match &ctx.m.quoted {
        Some(q) => (q.message.clone(), setup::media_mimetype(&q.message)),
        None => ((*ctx.m.message).clone(), setup::media_mimetype(&ctx.m.message)),
    };
    if mime.is_empty() {
        return ctx
            .reply("🎬 *SWHD*\nReply dokumen video/gambar dengan .swhd [caption] biar jadi media HD tanpa buffering.")
            .await;
    }
    let _ = ctx.m.react("⏳").await;
    let bytes = match setup::download_media(ctx.client(), &msg).await {
        Ok(b) => b,
        Err(e) => return ctx.reply(format!("❌ Gagal unduh media: {e}")).await,
    };
    if bytes.len() > 50 * 1024 * 1024 {
        return ctx.reply("❌ Media terlalu besar (maks 50 MB).").await;
    }
    let caption = if ctx.text.trim().is_empty() {
        None
    } else {
        Some(ctx.text.trim())
    };
    let is_video = mime.starts_with("video/")
        || mime == "application/octet-stream" && bytes.get(4..8) == Some(b"ftyp");
    let result = if is_video {
        ffmpeg_faststart(&bytes).await
    } else if mime.starts_with("image/") {
        ffmpeg_image_hd(&bytes).await
    } else {
        return ctx.reply("❌ Hanya video/gambar yang bisa di-HD-kan.").await;
    };
    match result {
        Ok(out) if is_video => {
            setup::send_video(ctx.client(), ctx.chat(), out, caption, false).await
        }
        Ok(out) => setup::send_image(ctx.client(), ctx.chat(), out, caption).await,
        Err(e) => ctx.reply(format!("❌ Gagal proses HD: {e}")).await,
    }
}

/// Remux MP4 +faststart (moov di depan = zero buffering), fallback
/// re-encode H.264 bila stream copy gagal. File temp karena faststart
/// butuh output seekable.
async fn ffmpeg_faststart(input: &[u8]) -> anyhow::Result<Vec<u8>> {
    let dir = std::env::temp_dir();
    let stamp = format!(
        "swhd-{}-{}",
        std::process::id(),
        now_secs() * 1_000_000 + (input.len() as u64 % 1_000_000)
    );
    let in_path = dir.join(format!("{stamp}-in.mp4"));
    let out_path = dir.join(format!("{stamp}-out.mp4"));
    tokio::fs::write(&in_path, input).await?;
    let run = |args: Vec<String>| {
        let out_path = out_path.clone();
        async move {
            let status = tokio::process::Command::new("ffmpeg")
                .args(&args)
                .arg(&out_path)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await?;
            anyhow::Ok(status.success())
        }
    };
    let inp = in_path.to_string_lossy().to_string();
    let mut ok = run(vec![
        "-y".into(), "-i".into(), inp.clone(),
        "-c".into(), "copy".into(),
        "-movflags".into(), "+faststart".into(),
        "-map_metadata".into(), "-1".into(),
    ])
    .await
    .unwrap_or(false);
    if !ok {
        ok = run(vec![
            "-y".into(), "-i".into(), inp,
            "-vcodec".into(), "libx264".into(),
            "-preset".into(), "veryfast".into(),
            "-pix_fmt".into(), "yuv420p".into(),
            "-acodec".into(), "aac".into(),
            "-movflags".into(), "+faststart".into(),
            "-map_metadata".into(), "-1".into(),
        ])
        .await
        .unwrap_or(false);
    }
    let out = if ok {
        tokio::fs::read(&out_path).await.ok()
    } else {
        None
    };
    let _ = tokio::fs::remove_file(&in_path).await;
    let _ = tokio::fs::remove_file(&out_path).await;
    out.ok_or_else(|| anyhow::anyhow!("ffmpeg gagal memproses video"))
}

/// Gambar -> JPEG kualitas tinggi (skala maks lebar 1920, tanpa upscale).
async fn ffmpeg_image_hd(input: &[u8]) -> anyhow::Result<Vec<u8>> {
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new("ffmpeg")
        .args([
            "-y", "-i", "pipe:0",
            "-vf", "scale='min(1920,iw)':-2",
            "-q:v", "2",
            "-f", "mjpeg", "pipe:1",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("ffmpeg tidak tersedia: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // Tulis di task terpisah agar pipe stdout tidak deadlock
        // pada gambar besar.
        let data = input.to_vec();
        tokio::spawn(async move {
            let _ = stdin.write_all(&data).await;
        });
    }
    let out = child.wait_with_output().await?;
    if !out.status.success() || out.stdout.is_empty() {
        anyhow::bail!("ffmpeg gagal memproses gambar");
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_math() {
        assert_eq!(cooldown_left(0, 3600, 10_000), 0);
        assert_eq!(cooldown_left(10_000, 3600, 10_000), 3600);
        assert_eq!(cooldown_left(10_000, 3600, 11_800), 1800);
        assert_eq!(cooldown_left(10_000, 3600, 99_000), 0);
        // jam mundur tidak meledak
        assert_eq!(cooldown_left(10_000, 3600, 5_000), 3600);
    }

    #[test]
    fn slot_payout_table() {
        for (sym, mult) in SLOT_TRIPLE.iter().enumerate() {
            assert_eq!(slot_payout([sym, sym, sym], 100), 100 * mult);
        }
        assert_eq!(slot_payout([0, 0, 1], 100), 100); // sepasang balik modal
        assert_eq!(slot_payout([0, 1, 0], 100), 100);
        assert_eq!(slot_payout([0, 1, 2], 100), 0);
        assert_eq!(slot_payout([5, 5, 5], 0), 0);
        assert_eq!(lottery_payout(3), 5_000);
        assert_eq!(lottery_payout(2), 500);
        assert_eq!(lottery_payout(1), 100);
        assert_eq!(lottery_payout(0), 0);
    }

    #[test]
    fn job_rewards_within_bounds() {
        let mut rng = Rng(0x1234_5678_9ABC_DEF1);
        for j in JOBS {
            for _ in 0..200 {
                let (koin, exp) = roll_job(&mut rng, j);
                assert!((j.koin.0..=j.koin.1).contains(&koin), "{} koin {koin}", j.cmd);
                assert!((j.exp.0..=j.exp.1).contains(&exp), "{} exp {exp}", j.cmd);
            }
        }
        assert_eq!(JOBS.len(), 21);
    }

    #[test]
    fn marry_divorce_state() {
        let mut store = Store::default();
        assert!(try_marry(&mut store, "111", "111").is_err());
        try_marry(&mut store, "111", "222").unwrap();
        assert_eq!(
            store.users["111"].partner.as_deref(),
            Some("222")
        );
        assert_eq!(
            store.users["222"].partner.as_deref(),
            Some("111")
        );
        // tidak bisa poligami dari dua sisi
        assert!(try_marry(&mut store, "111", "333").is_err());
        assert!(try_marry(&mut store, "333", "222").is_err());
        let ex = try_divorce(&mut store, "222").unwrap();
        assert_eq!(ex, "111");
        assert!(store.users["111"].partner.is_none());
        assert!(store.users["222"].partner.is_none());
        assert!(try_divorce(&mut store, "111").is_err());
        // setelah cerai bisa nikah lagi
        try_marry(&mut store, "111", "333").unwrap();
    }
}
