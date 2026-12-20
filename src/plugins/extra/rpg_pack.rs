//! RPG penuh + toko/bank: adventure, mining, mancing, berburu,
//! dungeon, heal, toko/buy/sell, inventory, bank/deposit/withdraw,
//! energi/buyenergi. Data menyatu di database/users.json (user_pack),
//! lock yang sama agar tidak balapan dengan perintah user lain.

use std::collections::HashMap;

use crate::lib::handle::Ctx;

use super::user_pack::{key, load, now_secs, save, User, LOCK};

pub const COMMANDS: &[&str] = &[
    "adventure", "adv", "mining", "mine", "mancing", "fishing", "berburu", "hunt", "dungeon",
    "heal", "toko", "shop", "buy", "beli", "sell", "jual", "inventory", "inv", "bank", "deposit",
    "withdraw", "tabung", "tarik", "energi", "buyenergi",
];

const MAX_AMOUNT: i64 = 1_000_000_000;

// ---------- katalog item ----------

#[allow(dead_code)]
pub struct Item {
    pub id: &'static str,
    pub name: &'static str,
    pub buy: i64,  // 0 = tidak dijual di toko
    pub sell: i64, // 0 = tidak bisa dijual
    pub atk: i64,
    pub def: i64,
    pub heal: i64,
}

const fn item(id: &'static str, name: &'static str, buy: i64, sell: i64) -> Item {
    Item { id, name, buy, sell, atk: 0, def: 0, heal: 0 }
}

pub const ITEMS: &[Item] = &[
    Item { heal: 50, ..item("potion", "🧪 Potion (+50 HP)", 100, 40) },
    Item { heal: 9999, ..item("potionbesar", "🧪 Potion Besar (HP penuh)", 300, 120) },
    item("umpan", "🪱 Umpan (mancing lebih hoki)", 20, 5),
    item("pancingan", "🎣 Pancingan (hasil mancing +1)", 300, 100),
    item("beliung", "⛏️ Beliung (hasil mining +1)", 300, 100),
    Item { atk: 5, ..item("pedangkayu", "🗡️ Pedang Kayu (ATK +5)", 200, 60) },
    Item { atk: 12, ..item("pedangbesi", "🗡️ Pedang Besi (ATK +12)", 800, 250) },
    Item { atk: 25, ..item("pedangemas", "🗡️ Pedang Emas (ATK +25)", 2500, 800) },
    Item { atk: 45, ..item("pedangberlian", "🗡️ Pedang Berlian (ATK +45)", 8000, 2500) },
    Item { def: 3, ..item("armorkulit", "🛡️ Armor Kulit (DEF +3)", 200, 60) },
    Item { def: 8, ..item("armorbesi", "🛡️ Armor Besi (DEF +8)", 900, 300) },
    Item { def: 16, ..item("armoremas", "🛡️ Armor Emas (DEF +16)", 3000, 1000) },
    Item { def: 28, ..item("armorberlian", "🛡️ Armor Berlian (DEF +28)", 9000, 3000) },
    // loot (hanya bisa dijual)
    item("kayu", "🪵 Kayu", 0, 15),
    item("batu", "🪨 Batu", 0, 10),
    item("besi", "⛓️ Besi", 0, 40),
    item("emas", "🥇 Emas", 0, 150),
    item("berlian", "💎 Berlian", 0, 600),
    item("permata", "🔮 Permata", 0, 400),
    item("ikan", "🐟 Ikan", 0, 30),
    item("ikanlangka", "🐠 Ikan Langka", 0, 200),
    item("daging", "🍖 Daging", 0, 35),
    item("kulit", "🧥 Kulit Hewan", 0, 50),
];

pub fn find_item(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|i| i.id == id)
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

fn best_atk(u: &User) -> i64 {
    ITEMS.iter().filter(|i| i.atk > 0 && owned(u, i.id) > 0).map(|i| i.atk).max().unwrap_or(0)
}

fn best_def(u: &User) -> i64 {
    ITEMS.iter().filter(|i| i.def > 0 && owned(u, i.id) > 0).map(|i| i.def).max().unwrap_or(0)
}

// ---------- stat & regen ----------

pub fn max_health(u: &User) -> i64 {
    100 + (u.level() - 1).max(0) * 10
}

pub fn max_energi(u: &User) -> i64 {
    (100 + (u.level() - 1).max(0) * 5).min(200)
}

/// Regen energi 1/60 dtk, HP 1/120 dtk sejak last_regen.
pub fn regen(u: &mut User, now: u64) {
    if u.last_regen == 0 {
        u.last_regen = now;
        return;
    }
    let elapsed = now.saturating_sub(u.last_regen);
    if elapsed == 0 {
        return;
    }
    u.energi = (u.energi + (elapsed / 60) as i64).min(max_energi(u));
    u.health = (u.health + (elapsed / 120) as i64).min(max_health(u));
    // Sisa detik di bawah 60 dipertahankan agar regen tidak hilang.
    u.last_regen = now - (elapsed % 60);
}

/// Tambah exp; beri hadiah tiap level naik. Return teks level-up.
pub fn grant_exp(u: &mut User, amount: i64) -> String {
    u.exp = u.exp.saturating_add(amount.max(0));
    let level = u.level();
    if level <= u.rewarded_level {
        return String::new();
    }
    let mut bonus = 0i64;
    for lv in (u.rewarded_level + 1)..=level {
        bonus = bonus.saturating_add(100 * lv);
    }
    u.rewarded_level = level;
    u.koin = u.koin.saturating_add(bonus);
    add_item(u, "potion", 1);
    u.health = max_health(u);
    u.energi = max_energi(u);
    format!("\n⭐ *LEVEL UP!* Sekarang level {level} — bonus {bonus} koin + 1 potion, HP & energi penuh!")
}

// ---------- RNG kecil (xorshift64*, pola info_pack) ----------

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
    /// Nilai inklusif lo..=hi (lo<=hi).
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.next() % 100 < pct
    }
}

// ---------- ekonomi murni (diuji unit) ----------

pub fn buy_item(u: &mut User, id: &str, qty: i64) -> Result<i64, String> {
    let it = find_item(id).ok_or("Item tidak dikenal. Ketik .toko")?;
    if it.buy <= 0 {
        return Err(format!("{} tidak dijual di toko.", it.name));
    }
    if qty <= 0 || qty > 1000 {
        return Err("Jumlah harus 1-1000.".into());
    }
    let total = it.buy.checked_mul(qty).ok_or("Jumlah terlalu besar.")?;
    if u.koin < total {
        return Err(format!("Koin tidak cukup. Butuh {total}, koinmu {}.", u.koin));
    }
    u.koin -= total;
    add_item(u, id, qty);
    Ok(total)
}

pub fn sell_item(u: &mut User, id: &str, qty: i64) -> Result<i64, String> {
    let it = find_item(id).ok_or("Item tidak dikenal. Ketik .inventory")?;
    if it.sell <= 0 {
        return Err(format!("{} tidak bisa dijual.", it.name));
    }
    if qty <= 0 || qty > 1000 {
        return Err("Jumlah harus 1-1000.".into());
    }
    if owned(u, id) < qty {
        return Err(format!("Kamu hanya punya {} {}.", owned(u, id), it.name));
    }
    let total = it.sell.checked_mul(qty).ok_or("Jumlah terlalu besar.")?;
    add_item(u, id, -qty);
    u.koin = u.koin.saturating_add(total);
    Ok(total)
}

pub fn deposit(u: &mut User, amount: i64) -> Result<(), String> {
    if amount <= 0 || amount > MAX_AMOUNT {
        return Err("Jumlah tidak valid.".into());
    }
    if u.koin < amount {
        return Err(format!("Koin tidak cukup. Koinmu {}.", u.koin));
    }
    u.koin -= amount;
    u.bank = u.bank.checked_add(amount).ok_or("Bank penuh.")?;
    Ok(())
}

pub fn withdraw(u: &mut User, amount: i64) -> Result<(), String> {
    if amount <= 0 || amount > MAX_AMOUNT {
        return Err("Jumlah tidak valid.".into());
    }
    if u.bank < amount {
        return Err(format!("Tabungan tidak cukup. Tabunganmu {}.", u.bank));
    }
    u.bank -= amount;
    u.koin = u.koin.saturating_add(amount);
    Ok(())
}

/// Bunga bank 1%/hari, klaim maks 30 hari & maks 5000 koin per klaim.
pub fn apply_interest(u: &mut User, now: u64) -> i64 {
    if u.last_interest == 0 {
        u.last_interest = now;
        return 0;
    }
    let days = (now.saturating_sub(u.last_interest) / 86_400).min(30);
    if days == 0 || u.bank <= 0 {
        if days > 0 {
            u.last_interest = now;
        }
        return 0;
    }
    let interest = ((u.bank as i128 * days as i128) / 100).min(5000) as i64;
    u.bank = u.bank.saturating_add(interest);
    u.last_interest = now;
    interest
}

fn cooldown_left(u: &User, act: &str, cd: u64, now: u64) -> u64 {
    match u.cooldowns.get(act) {
        Some(&last) => cd.saturating_sub(now.saturating_sub(last)),
        None => 0,
    }
}

fn fmt_cd(secs: u64) -> String {
    if secs >= 60 {
        format!("{} menit {} detik", secs / 60, secs % 60)
    } else {
        format!("{secs} detik")
    }
}

fn parse_amount(ctx: &Ctx, all_value: i64) -> i64 {
    let t = ctx.text.trim().to_lowercase();
    if t == "all" || t == "semua" {
        return all_value;
    }
    ctx.args.iter().filter_map(|a| a.parse::<i64>().ok()).next().unwrap_or(0)
}

fn parse_item_qty(ctx: &Ctx) -> (String, i64) {
    let id = ctx.args.first().map(|a| a.to_lowercase()).unwrap_or_default();
    let qty = ctx.args.get(1).and_then(|a| a.parse::<i64>().ok()).unwrap_or(1);
    (id, qty)
}

// ---------- aktivitas ----------

struct Activity {
    name: &'static str,
    energi: i64,
    cooldown: u64,
}

fn activity(cmd: &str) -> Option<Activity> {
    Some(match cmd {
        "adventure" | "adv" => Activity { name: "adventure", energi: 20, cooldown: 300 },
        "mining" | "mine" => Activity { name: "mining", energi: 15, cooldown: 240 },
        "mancing" | "fishing" => Activity { name: "mancing", energi: 10, cooldown: 180 },
        "berburu" | "hunt" => Activity { name: "berburu", energi: 15, cooldown: 240 },
        "dungeon" => Activity { name: "dungeon", energi: 30, cooldown: 600 },
        _ => return None,
    })
}

fn loot_roll(rng: &mut Rng, table: &[(&str, u64)]) -> Option<&'static str> {
    let total: u64 = table.iter().map(|(_, w)| w).sum();
    let mut roll = rng.next() % total.max(1);
    for (id, w) in table {
        if roll < *w {
            return find_item(id).map(|i| i.id);
        }
        roll -= w;
    }
    None
}

fn run_activity(u: &mut User, act: &Activity, rng: &mut Rng) -> String {
    let def = best_def(u);
    let dmg = |rng: &mut Rng, lo: i64, hi: i64| (rng.range(lo, hi) - def).max(0);
    let mut lines = String::new();
    let (mut koin, mut exp) = (0i64, 0i64);
    match act.name {
        "adventure" => {
            koin = rng.range(50, 200);
            exp = rng.range(30, 70);
            let d = dmg(rng, 5, 25);
            u.health = (u.health - d).max(1);
            lines += &format!("🗺️ Kamu menjelajah hutan dan menemukan peti harta!\n💥 Kena serangan monster: -{d} HP");
            if rng.chance(40) {
                if let Some(id) = loot_roll(rng, &[("kayu", 50), ("permata", 20), ("potion", 30)]) {
                    add_item(u, id, 1);
                    lines += &format!("\n🎁 Dapat {}", find_item(id).unwrap().name);
                }
            }
        }
        "mining" => {
            exp = rng.range(20, 40);
            let bonus = if owned(u, "beliung") > 0 { 1 } else { 0 };
            let qty = rng.range(1, 3) + bonus;
            let id = loot_roll(rng, &[("batu", 55), ("besi", 30), ("emas", 12), ("berlian", 3)])
                .unwrap_or("batu");
            add_item(u, id, qty);
            let d = dmg(rng, 0, 8);
            u.health = (u.health - d).max(1);
            lines += &format!("⛏️ Menambang dapat {qty}x {}\n💥 -{d} HP", find_item(id).unwrap().name);
        }
        "mancing" => {
            exp = rng.range(15, 35);
            let umpan = owned(u, "umpan") > 0;
            if umpan {
                add_item(u, "umpan", -1);
            }
            let bonus = if owned(u, "pancingan") > 0 { 1 } else { 0 };
            let qty = rng.range(1, 3) + bonus;
            let rare = if umpan { 25 } else { 10 };
            let id = if rng.chance(rare) { "ikanlangka" } else { "ikan" };
            add_item(u, id, qty);
            lines += &format!(
                "🎣 Mancing dapat {qty}x {}{}",
                find_item(id).unwrap().name,
                if umpan { " (umpan terpakai)" } else { "" }
            );
        }
        "berburu" => {
            exp = rng.range(20, 45);
            koin = rng.range(20, 80);
            let qty = rng.range(1, 3);
            let id = if rng.chance(40) { "kulit" } else { "daging" };
            add_item(u, id, qty);
            let d = dmg(rng, 5, 20);
            u.health = (u.health - d).max(1);
            lines += &format!("🏹 Berburu dapat {qty}x {}\n💥 Hewan melawan: -{d} HP", find_item(id).unwrap().name);
        }
        "dungeon" => {
            let level = u.level();
            let atk = 10 + best_atk(u) + level * 2;
            let mut monster_hp = 60 + level * 25 + rng.range(0, 40);
            let monster_atk = 8 + level * 3;
            let start_hp = u.health;
            let mut rounds = 0;
            while monster_hp > 0 && u.health > 1 && rounds < 20 {
                rounds += 1;
                monster_hp -= rng.range(atk / 2, atk).max(1);
                if monster_hp > 0 {
                    u.health -= (rng.range(monster_atk / 2, monster_atk) - def).max(1);
                }
            }
            if monster_hp <= 0 {
                koin = rng.range(200, 500) + level * 20;
                exp = rng.range(60, 120);
                u.health = u.health.max(1);
                lines += &format!("🏰 *Dungeon menang!* Monster tumbang dalam {rounds} ronde.\n💥 HP {start_hp} → {}", u.health);
                if rng.chance(50) {
                    if let Some(id) = loot_roll(rng, &[("permata", 40), ("emas", 40), ("berlian", 20)]) {
                        add_item(u, id, 1);
                        lines += &format!("\n🎁 Loot: {}", find_item(id).unwrap().name);
                    }
                }
            } else {
                exp = rng.range(10, 25);
                u.health = 1;
                lines += &format!("🏰 *Dungeon kalah...* Kamu kabur dengan HP 1 setelah {rounds} ronde. Heal dulu pakai .heal");
            }
        }
        _ => {}
    }
    u.koin = u.koin.saturating_add(koin);
    let naik = grant_exp(u, exp);
    format!(
        "{lines}\n🪙 +{koin} koin (total {})\n✨ +{exp} exp{naik}\n❤️ HP {}/{} ⚡ Energi {}/{}",
        u.koin,
        u.health,
        max_health(u),
        u.energi,
        max_energi(u)
    )
}

// ---------- handler ----------

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    let _guard = LOCK.lock().await;
    let mut users: HashMap<String, User> = load(ctx);
    let me = key(ctx);
    let now = now_secs();

    // Toko bisa dilihat tanpa daftar.
    if matches!(cmd, "toko" | "shop") {
        let mut text = "🏪 *Toko*\nBeli: .buy <item> <jumlah> • Jual: .sell <item> <jumlah>\n".to_string();
        for it in ITEMS.iter().filter(|i| i.buy > 0) {
            text += &format!("\n• `{}` {} — 🪙{}", it.id, it.name, it.buy);
        }
        text += "\n\nLoot (batu/besi/emas/berlian/ikan/daging/dll.) dijual pakai .sell";
        ctx.reply(text).await?;
        return Ok(true);
    }

    let Some(u) = users.get_mut(&me).filter(|u| u.registered) else {
        ctx.reply("❌ Kamu belum terdaftar. Ketik .daftar <nama>.<umur>").await?;
        return Ok(true);
    };
    regen(u, now);

    if let Some(act) = activity(cmd) {
        let left = cooldown_left(u, act.name, act.cooldown, now);
        if left > 0 {
            ctx.reply(format!("⏳ {} masih cooldown, coba lagi {}.", act.name, fmt_cd(left))).await?;
            return Ok(true);
        }
        if u.energi < act.energi {
            ctx.reply(format!(
                "⚡ Energi tidak cukup ({}/{} butuh {}). Tunggu regen 1/menit atau .buyenergi",
                u.energi,
                max_energi(u),
                act.energi
            ))
            .await?;
            return Ok(true);
        }
        if u.health <= 1 && act.name != "mancing" {
            ctx.reply("❤️ HP-mu kritis! Heal dulu pakai .heal").await?;
            return Ok(true);
        }
        u.energi -= act.energi;
        u.cooldowns.insert(act.name.to_string(), now);
        let mut rng = Rng::seeded();
        let text = run_activity(u, &act, &mut rng);
        save(ctx, &users);
        ctx.reply(text).await?;
        return Ok(true);
    }

    let text = match cmd {
        "heal" => {
            let max = max_health(u);
            if u.health >= max {
                "❤️ HP sudah penuh.".to_string()
            } else if owned(u, "potion") > 0 {
                add_item(u, "potion", -1);
                u.health = (u.health + 50).min(max);
                format!("🧪 Potion dipakai. HP {}/{}", u.health, max)
            } else if owned(u, "potionbesar") > 0 {
                add_item(u, "potionbesar", -1);
                u.health = max;
                format!("🧪 Potion Besar dipakai. HP penuh {}/{}", u.health, max)
            } else {
                let cost = (max - u.health) * 2;
                if u.koin < cost {
                    format!("❌ Tidak punya potion dan koin kurang (butuh {cost}). Beli di .toko")
                } else {
                    u.koin -= cost;
                    u.health = max;
                    format!("🏥 Heal di klinik -{cost} koin. HP penuh {}/{}", u.health, max)
                }
            }
        }
        "buy" | "beli" => {
            let (id, qty) = parse_item_qty(ctx);
            match buy_item(u, &id, qty) {
                Ok(total) => format!(
                    "✅ Beli {qty}x {} seharga {total} koin. Sisa koin {}",
                    find_item(&id).unwrap().name,
                    u.koin
                ),
                Err(e) => format!("❌ {e}"),
            }
        }
        "sell" | "jual" => {
            let (id, qty) = parse_item_qty(ctx);
            match sell_item(u, &id, qty) {
                Ok(total) => format!(
                    "✅ Jual {qty}x {} dapat {total} koin. Koin {}",
                    find_item(&id).unwrap().name,
                    u.koin
                ),
                Err(e) => format!("❌ {e}"),
            }
        }
        "inventory" | "inv" => {
            if u.inventory.is_empty() {
                "🎒 Inventory kosong. Mulai .adventure / .mining / .mancing / .berburu".to_string()
            } else {
                let mut t = format!(
                    "🎒 *Inventory {}*\n❤️ HP {}/{} ⚡ Energi {}/{} 🪙 {} 🏦 {}\n",
                    u.name,
                    u.health,
                    max_health(u),
                    u.energi,
                    max_energi(u),
                    u.koin,
                    u.bank
                );
                let mut ids: Vec<&String> = u.inventory.keys().collect();
                ids.sort();
                for id in ids {
                    let name = find_item(id).map(|i| i.name).unwrap_or(id.as_str());
                    t += &format!("\n• {name} x{}", u.inventory[id]);
                }
                t
            }
        }
        "bank" => {
            let bunga = apply_interest(u, now);
            format!(
                "🏦 *Bank*\nTabungan: {} koin{}\nKoin di tangan: {}\nBunga 1%/hari (maks 5000/klaim)\n.deposit <jumlah|all> • .withdraw <jumlah|all>",
                u.bank,
                if bunga > 0 { format!("\n🎁 Bunga masuk +{bunga}") } else { String::new() },
                u.koin
            )
        }
        "deposit" | "tabung" => {
            apply_interest(u, now);
            let amount = parse_amount(ctx, u.koin);
            match deposit(u, amount) {
                Ok(()) => format!("🏦 Deposit {amount} koin. Tabungan {} • koin {}", u.bank, u.koin),
                Err(e) => format!("❌ {e} Format: .deposit <jumlah|all>"),
            }
        }
        "withdraw" | "tarik" => {
            apply_interest(u, now);
            let amount = parse_amount(ctx, u.bank);
            match withdraw(u, amount) {
                Ok(()) => format!("🏦 Tarik {amount} koin. Tabungan {} • koin {}", u.bank, u.koin),
                Err(e) => format!("❌ {e} Format: .withdraw <jumlah|all>"),
            }
        }
        "energi" => format!(
            "⚡ Energi {}/{} (regen 1/menit)\n❤️ HP {}/{} (regen 1/2 menit)\nBeli energi: .buyenergi <jumlah> (5 koin/energi)",
            u.energi,
            max_energi(u),
            u.health,
            max_health(u)
        ),
        "buyenergi" => {
            let want = parse_amount(ctx, max_energi(u) - u.energi);
            let room = max_energi(u) - u.energi;
            if room <= 0 {
                "⚡ Energi sudah penuh.".to_string()
            } else if want <= 0 {
                "❌ Format: .buyenergi <jumlah|all>".to_string()
            } else {
                let qty = want.min(room);
                let cost = qty * 5;
                if u.koin < cost {
                    format!("❌ Koin tidak cukup. Butuh {cost}, koinmu {}", u.koin)
                } else {
                    u.koin -= cost;
                    u.energi += qty;
                    format!("⚡ +{qty} energi (-{cost} koin). Energi {}/{}", u.energi, max_energi(u))
                }
            }
        }
        _ => return Ok(false),
    };
    save(ctx, &users);
    ctx.reply(text).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(koin: i64) -> User {
        serde_json::from_value(serde_json::json!({"name":"Tes","koin":koin})).unwrap()
    }

    #[test]
    fn record_lama_termua_dengan_default_rpg() {
        let u = user(100);
        assert_eq!(u.health, 100);
        assert_eq!(u.energi, 100);
        assert_eq!(u.bank, 0);
        assert!(u.inventory.is_empty());
        assert!(u.registered);
    }

    #[test]
    fn buy_sell_dan_dana_kurang() {
        let mut u = user(150);
        assert!(buy_item(&mut u, "potion", 2).is_err()); // 200 > 150
        assert_eq!(buy_item(&mut u, "potion", 1).unwrap(), 100);
        assert_eq!(u.koin, 50);
        assert_eq!(owned(&u, "potion"), 1);
        assert!(buy_item(&mut u, "potion", -1).is_err());
        assert!(buy_item(&mut u, "berlian", 1).is_err()); // loot tidak dijual
        assert_eq!(sell_item(&mut u, "potion", 1).unwrap(), 40);
        assert_eq!(u.koin, 90);
        assert!(sell_item(&mut u, "potion", 1).is_err()); // sudah habis
    }

    #[test]
    fn deposit_withdraw_dan_bunga() {
        let mut u = user(1000);
        assert!(deposit(&mut u, -5).is_err());
        assert!(deposit(&mut u, 2000).is_err());
        deposit(&mut u, 1000).unwrap();
        assert_eq!((u.koin, u.bank), (0, 1000));
        assert!(withdraw(&mut u, 1001).is_err());
        // bunga 10 hari = 10% dari 1000
        u.last_interest = 1_000_000;
        assert_eq!(apply_interest(&mut u, 1_000_000 + 10 * 86_400), 100);
        assert_eq!(u.bank, 1100);
        withdraw(&mut u, 1100).unwrap();
        assert_eq!((u.koin, u.bank), (1100, 0));
    }

    #[test]
    fn cooldown_dan_regen() {
        let mut u = user(0);
        u.cooldowns.insert("mining".into(), 1000);
        assert_eq!(cooldown_left(&u, "mining", 240, 1100), 140);
        assert_eq!(cooldown_left(&u, "mining", 240, 2000), 0);
        u.energi = 10;
        u.health = 10;
        u.last_regen = 1000;
        regen(&mut u, 1000 + 3600);
        assert_eq!(u.energi, 70); // +60
        assert_eq!(u.health, 40); // +30
    }

    #[test]
    fn aktivitas_dalam_batas() {
        for name in ["adventure", "mining", "mancing", "berburu", "dungeon"] {
            let mut u = user(0);
            let act = activity(name).unwrap();
            let mut rng = Rng(0x1234_5678_9abc_def1);
            for _ in 0..50 {
                u.health = max_health(&u);
                u.energi = max_energi(&u);
                let _ = run_activity(&mut u, &act, &mut rng);
                assert!(u.health >= 1 && u.health <= max_health(&u));
                assert!(u.koin >= 0);
                assert!(u.inventory.values().all(|&q| q > 0));
            }
        }
    }

    #[test]
    fn level_up_beri_hadiah_sekali() {
        let mut u = user(0);
        let teks = grant_exp(&mut u, 100); // level 2
        assert!(teks.contains("LEVEL UP"));
        assert_eq!(u.koin, 200);
        assert_eq!(owned(&u, "potion"), 1);
        assert!(grant_exp(&mut u, 10).is_empty()); // tidak dobel
        assert_eq!(u.koin, 200);
    }
}
