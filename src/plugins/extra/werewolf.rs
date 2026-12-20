//! Game Werewolf grup (multiplayer) — dulu dilewati di konversi 788
//! plugin karena kompleks, sekarang diimplementasikan penuh lokal.
//!
//! Alur: `.werewolf` buat lobby di grup -> `.wwjoin` -> host
//! `.wwstart` (min 5 pemain). Role dikirim via DM. Malam: werewolf
//! `.wwkill`, seer `.wwsee`, doctor `.wwheal` — semua di DM bot
//! biar rahasia. Siang: diskusi + `.wwvote @user` di grup.
//! Timer fase: malam 90 detik, siang 120 detik (tokio task per fase,
//! resolusi dini bila semua aktor sudah bertindak / semua vote masuk).
//! State in-memory per grup: restart bot = game reset.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use whatsapp_rust::prelude::*;

use crate::lib::handle::Ctx;
use crate::lib::setup;

pub const COMMANDS: &[&str] = &[
    "werewolf", "ww", "wwjoin", "wwleave", "wwstart", "wwstatus", "wwend", "wwvote", "wwkill",
    "wwsee", "wwheal", "wwrole", "wwhelp",
];

const MIN_PLAYERS: usize = 5;
const MAX_PLAYERS: usize = 20;
const NIGHT_SECS: u64 = 90;
const DAY_SECS: u64 = 120;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Werewolf,
    Seer,
    Doctor,
    Villager,
}

impl Role {
    fn label(self) -> &'static str {
        match self {
            Role::Werewolf => "🐺 WEREWOLF",
            Role::Seer => "🔮 SEER (Peramal)",
            Role::Doctor => "💉 DOCTOR (Dokter)",
            Role::Villager => "🧑‍🌾 VILLAGER (Warga)",
        }
    }
    fn desc(self) -> &'static str {
        match self {
            Role::Werewolf => {
                "Tiap malam pilih korban di DM bot: .wwkill <nomor/@user>. Menang bila jumlah werewolf >= warga."
            }
            Role::Seer => {
                "Tiap malam intip role satu pemain di DM bot: .wwsee <nomor/@user>."
            }
            Role::Doctor => {
                "Tiap malam lindungi satu pemain di DM bot: .wwheal <nomor/@user>. Boleh lindungi diri sendiri."
            }
            Role::Villager => "Tidak punya kekuatan malam. Andalkan diskusi siang dan voting .wwvote.",
        }
    }
}

#[derive(Clone)]
struct Player {
    /// Kunci identitas: nomor PN bila ada, selain itu string JID sender.
    id: String,
    name: String,
    /// JID tujuan DM (PN bila nomor diketahui).
    dm: Jid,
    /// String JID untuk mention di grup.
    mention: String,
    role: Option<Role>,
    alive: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Lobby,
    Night,
    Day,
}

struct Game {
    group: Jid,
    host_id: String,
    players: Vec<Player>,
    phase: Phase,
    round: u32,
    /// (wolf_id, target_id) pilihan bunuh malam ini.
    kills: Vec<(String, String)>,
    heal: Option<String>,
    seen: bool,
    /// voter_id -> target_id
    votes: HashMap<String, String>,
    /// Nomor urut fase; timer lama diabaikan bila seq berubah.
    seq: u64,
}

struct Out {
    jid: Jid,
    text: String,
    mentions: Vec<String>,
}

impl Out {
    fn group(game: &Game, text: String) -> Self {
        Self { jid: game.group.clone(), text, mentions: Vec::new() }
    }
    fn group_mentions(game: &Game, text: String, mentions: Vec<String>) -> Self {
        Self { jid: game.group.clone(), text, mentions }
    }
    fn dm(player: &Player, text: String) -> Self {
        Self { jid: player.dm.clone(), text, mentions: Vec::new() }
    }
}

fn games() -> &'static tokio::sync::Mutex<HashMap<String, Game>> {
    static GAMES: OnceLock<tokio::sync::Mutex<HashMap<String, Game>>> = OnceLock::new();
    GAMES.get_or_init(|| tokio::sync::Mutex::new(HashMap::new()))
}

static RNG_COUNTER: AtomicU64 = AtomicU64::new(0);

fn rand_u64() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let n = RNG_COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut x = nanos ^ n ^ 0xA076_1D64_78BD_642F;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

fn shuffle<T>(v: &mut [T]) {
    for i in (1..v.len()).rev() {
        let j = (rand_u64() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

// ---------------------------------------------------------------------------
// Logika murni (diuji unit test)
// ---------------------------------------------------------------------------

/// (werewolf, seer, doctor, villager) untuk n pemain.
fn role_counts(n: usize) -> (usize, usize, usize, usize) {
    let wolves = (n / 4).max(1);
    let seer = 1;
    let doctor = 1;
    let villagers = n.saturating_sub(wolves + seer + doctor);
    (wolves, seer, doctor, villagers)
}

fn assign_roles(n: usize) -> Vec<Role> {
    let (w, s, d, v) = role_counts(n);
    let mut roles = Vec::with_capacity(n);
    roles.extend(std::iter::repeat_n(Role::Werewolf, w));
    roles.extend(std::iter::repeat_n(Role::Seer, s));
    roles.extend(std::iter::repeat_n(Role::Doctor, d));
    roles.extend(std::iter::repeat_n(Role::Villager, v));
    shuffle(&mut roles);
    roles
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Winner {
    Villagers,
    Werewolves,
}

fn win_check(alive_wolves: usize, alive_others: usize) -> Option<Winner> {
    if alive_wolves == 0 {
        Some(Winner::Villagers)
    } else if alive_wolves >= alive_others {
        Some(Winner::Werewolves)
    } else {
        None
    }
}

/// Target dengan suara terbanyak; seri -> None (tidak ada yang tereliminasi).
fn tally_winner<'a>(targets: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for t in targets {
        *counts.entry(t).or_default() += 1;
    }
    let max = counts.values().copied().max()?;
    let mut top = counts.iter().filter(|(_, &c)| c == max);
    let first = top.next()?;
    if top.next().is_some() {
        None
    } else {
        Some(first.0.to_string())
    }
}

/// Korban malam: pilihan werewolf terbanyak (seri -> salah satu yang
/// seri, dipilih dari urutan pilihan), batal bila dilindungi doctor.
fn resolve_night(kills: &[(String, String)], heal: Option<&str>) -> Option<String> {
    if kills.is_empty() {
        return None;
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for (_, t) in kills {
        *counts.entry(t.as_str()).or_default() += 1;
    }
    let max = counts.values().copied().max()?;
    // Seri: ambil target seri yang pertama dipilih.
    let victim = kills
        .iter()
        .map(|(_, t)| t.as_str())
        .find(|t| counts.get(t) == Some(&max))?;
    if heal == Some(victim) {
        None
    } else {
        Some(victim.to_string())
    }
}

// ---------------------------------------------------------------------------
// Helper tampilan / pencarian
// ---------------------------------------------------------------------------

impl Game {
    fn alive(&self) -> Vec<&Player> {
        self.players.iter().filter(|p| p.alive).collect()
    }
    fn player(&self, id: &str) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }
    fn player_mut(&mut self, id: &str) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.id == id)
    }
    fn counts(&self) -> (usize, usize) {
        let wolves = self
            .players
            .iter()
            .filter(|p| p.alive && p.role == Some(Role::Werewolf))
            .count();
        let others = self.alive().len() - wolves;
        (wolves, others)
    }
    fn list_players(&self, numbered_alive: bool) -> String {
        let mut s = String::new();
        if numbered_alive {
            for (i, p) in self.alive().iter().enumerate() {
                s += &format!("{}. {} (@{})\n", i + 1, p.name, mention_num(p));
            }
        } else {
            for p in &self.players {
                let mark = if p.alive { "🟢" } else { "💀" };
                s += &format!("{mark} {} (@{})\n", p.name, mention_num(p));
            }
        }
        s.trim_end().to_string()
    }
    fn mentions_alive(&self) -> Vec<String> {
        self.alive().iter().map(|p| p.mention.clone()).collect()
    }
}

fn mention_num(p: &Player) -> String {
    p.mention.split('@').next().unwrap_or(&p.id).to_string()
}

fn sender_id(ctx: &Ctx) -> String {
    if !ctx.m.sender_number.is_empty() {
        ctx.m.sender_number.clone()
    } else {
        ctx.m.sender.to_string()
    }
}

fn make_player(ctx: &Ctx) -> Player {
    let id = sender_id(ctx);
    let (dm, mention) = if !ctx.m.sender_number.is_empty() {
        let s = format!("{}@s.whatsapp.net", ctx.m.sender_number);
        (s.parse::<Jid>().unwrap_or_else(|_| ctx.m.sender.clone()), s)
    } else {
        (ctx.m.sender.clone(), ctx.m.sender.to_string())
    };
    let name = if ctx.m.push_name.trim().is_empty() {
        format!("@{}", mention.split('@').next().unwrap_or(&id))
    } else {
        ctx.m.push_name.clone()
    };
    Player { id, name, dm, mention, role: None, alive: true }
}

/// Cari target dari argumen: nomor urut pemain hidup, @mention, nomor HP,
/// atau potongan nama.
fn find_target<'a>(game: &'a Game, ctx: &Ctx) -> Option<&'a Player> {
    if let Some(m) = ctx.m.mentioned_jid.first() {
        let num = m.split('@').next().unwrap_or("");
        if let Some(p) = game.alive().into_iter().find(|p| p.id == num || p.mention == *m) {
            return Some(p);
        }
    }
    let arg = ctx.text.trim();
    if arg.is_empty() {
        return None;
    }
    if let Ok(idx) = arg.parse::<usize>() {
        if idx >= 1 {
            if let Some(p) = game.alive().get(idx - 1) {
                return Some(p);
            }
        }
    }
    let digits: String = arg.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 9 {
        if let Some(p) = game.alive().into_iter().find(|p| p.id == digits) {
            return Some(p);
        }
    }
    let lower = arg.to_lowercase();
    game.alive()
        .into_iter()
        .find(|p| p.name.to_lowercase().contains(&lower))
}

async fn send_all(client: &std::sync::Arc<Client>, outs: Vec<Out>) -> Vec<Jid> {
    let mut failed = Vec::new();
    for out in outs {
        let res = if out.mentions.is_empty() {
            setup::send_text(client, &out.jid, &out.text).await
        } else {
            setup::send_text_mentions(client, &out.jid, &out.text, out.mentions).await
        };
        if res.is_err() {
            failed.push(out.jid);
        }
    }
    failed
}

/// Jadwalkan timeout fase; diabaikan bila seq fase sudah berubah
/// (resolusi dini / game berakhir / game baru).
fn schedule_timeout(client: std::sync::Arc<Client>, group_key: String, seq: u64, secs: u64) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(secs)).await;
        let outs = {
            let mut map = games().lock().await;
            let Some(game) = map.get_mut(&group_key) else { return };
            if game.seq != seq {
                return;
            }
            match game.phase {
                Phase::Night => resolve_night_phase(game, true),
                Phase::Day => resolve_day_phase(game, true),
                Phase::Lobby => Vec::new(),
            }
        };
        // Game bisa berakhir di dalam resolusi; bersihkan bila selesai.
        cleanup_finished(&group_key).await;
        send_all(&client, outs).await;
        maybe_schedule_next(&client, &group_key).await;
    });
}

async fn cleanup_finished(group_key: &str) {
    // Game ditandai selesai dengan phase Lobby + round>0 + semua role
    // terungkap lewat flag host kosong; lebih sederhana: resolusi
    // mengosongkan players saat game berakhir.
    let mut map = games().lock().await;
    if let Some(g) = map.get(group_key) {
        if g.players.is_empty() {
            map.remove(group_key);
        }
    }
}

async fn maybe_schedule_next(client: &std::sync::Arc<Client>, group_key: &str) {
    let next = {
        let map = games().lock().await;
        map.get(group_key).and_then(|g| match g.phase {
            Phase::Night => Some((g.seq, NIGHT_SECS)),
            Phase::Day => Some((g.seq, DAY_SECS)),
            Phase::Lobby => None,
        })
    };
    if let Some((seq, secs)) = next {
        schedule_timeout(client.clone(), group_key.to_string(), seq, secs);
    }
}

/// Setelah aksi pemain: kirim pesan, lalu jadwalkan timer fase baru
/// bila seq berubah sejak sebelum aksi.
async fn after_action(ctx: &Ctx, group_key: &str, prev_seq: u64, outs: Vec<Out>) {
    cleanup_finished(group_key).await;
    send_all(ctx.client(), outs).await;
    let cur_seq = games().lock().await.get(group_key).map(|g| g.seq);
    if cur_seq != Some(prev_seq) {
        maybe_schedule_next(ctx.client(), group_key).await;
    }
}

// ---------------------------------------------------------------------------
// Transisi fase (mutasi state + pesan keluar; tanpa await di dalam lock)
// ---------------------------------------------------------------------------

fn end_game(game: &mut Game, winner: Winner) -> Vec<Out> {
    let mut reveal = String::new();
    for p in &game.players {
        let role = p.role.map(|r| r.label()).unwrap_or("-");
        let mark = if p.alive { "🟢" } else { "💀" };
        reveal += &format!("{mark} {} — {role}\n", p.name);
    }
    let text = match winner {
        Winner::Villagers => format!(
            "🎉 *WARGA MENANG!*\n\nSemua werewolf sudah tereliminasi, desa kembali aman.\n\n*Role semua pemain:*\n{}",
            reveal.trim_end()
        ),
        Winner::Werewolves => format!(
            "🐺 *WEREWOLF MENANG!*\n\nPara werewolf menguasai desa di bawah bulan purnama.\n\n*Role semua pemain:*\n{}",
            reveal.trim_end()
        ),
    };
    let mentions: Vec<String> = game.players.iter().map(|p| p.mention.clone()).collect();
    let out = Out::group_mentions(game, text, mentions);
    game.players.clear(); // tanda selesai; dibersihkan cleanup_finished
    game.phase = Phase::Lobby;
    game.seq += 1;
    vec![out]
}

fn start_night(game: &mut Game) -> Vec<Out> {
    game.phase = Phase::Night;
    game.seq += 1;
    game.kills.clear();
    game.heal = None;
    game.seen = false;
    game.votes.clear();
    let list = game.list_players(true);
    let mut outs = vec![Out::group_mentions(
        game,
        format!(
            "🌙 *MALAM {}* — desa tertidur...\n\nWerewolf, seer, dan doctor: cek DM bot dan lakukan aksimu diam-diam. Warga lain, tidur yang nyenyak (jangan bocorkan role!).\n\n⏳ Malam berakhir dalam {} detik.\n\n*Pemain hidup:*\n{}",
            game.round, NIGHT_SECS, list
        ),
        game.mentions_alive(),
    )];
    for p in game.alive() {
        let prompt = match p.role {
            Some(Role::Werewolf) => Some(format!(
                "🐺 Malam {} — pilih korban: *.wwkill <nomor>*\n\n*Pemain hidup:*\n{}",
                game.round, list
            )),
            Some(Role::Seer) => Some(format!(
                "🔮 Malam {} — intip role siapa? *.wwsee <nomor>*\n\n*Pemain hidup:*\n{}",
                game.round, list
            )),
            Some(Role::Doctor) => Some(format!(
                "💉 Malam {} — lindungi siapa? *.wwheal <nomor>*\n\n*Pemain hidup:*\n{}",
                game.round, list
            )),
            _ => None,
        };
        if let Some(text) = prompt {
            outs.push(Out::dm(p, text));
        }
    }
    outs
}

fn start_day(game: &mut Game, night_news: String) -> Vec<Out> {
    game.phase = Phase::Day;
    game.seq += 1;
    game.votes.clear();
    vec![Out::group_mentions(
        game,
        format!(
            "☀️ *SIANG {}*\n\n{}\n\nDiskusikan siapa werewolf-nya, lalu vote: *.wwvote @user* (atau nomor).\n⏳ Voting berakhir dalam {} detik.\n\n*Pemain hidup:*\n{}",
            game.round,
            night_news,
            DAY_SECS,
            game.list_players(true)
        ),
        game.mentions_alive(),
    )]
}

fn resolve_night_phase(game: &mut Game, _timeout: bool) -> Vec<Out> {
    let victim_id = resolve_night(&game.kills, game.heal.as_deref());
    let news = match victim_id {
        Some(id) => {
            let (name, role) = {
                let p = game.player_mut(&id).unwrap();
                p.alive = false;
                (p.name.clone(), p.role.map(|r| r.label()).unwrap_or("-"))
            };
            format!("😱 Pagi ini warga menemukan *{name}* tewas diterkam! Role-nya: *{role}*.")
        }
        None => {
            if game.kills.is_empty() {
                "😌 Malam berlalu tenang... tidak ada korban. Werewolf ketiduran?".to_string()
            } else {
                "🛡️ Werewolf menyerang, tapi doctor berhasil menyelamatkan korbannya! Tidak ada yang tewas.".to_string()
            }
        }
    };
    let (wolves, others) = game.counts();
    if let Some(winner) = win_check(wolves, others) {
        let mut outs = vec![Out::group(game, news)];
        outs.extend(end_game(game, winner));
        return outs;
    }
    start_day(game, news)
}

fn resolve_day_phase(game: &mut Game, _timeout: bool) -> Vec<Out> {
    let winner_id = tally_winner(game.votes.values().map(|s| s.as_str()));
    let mut outs = Vec::new();
    match winner_id {
        Some(id) => {
            let mut tally = String::new();
            let mut counts: HashMap<&str, usize> = HashMap::new();
            for t in game.votes.values() {
                *counts.entry(t.as_str()).or_default() += 1;
            }
            let mut rows: Vec<_> = counts.into_iter().collect();
            rows.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
            for (tid, c) in rows {
                if let Some(p) = game.player(tid) {
                    tally += &format!("• {}: {c} suara\n", p.name);
                }
            }
            let (name, role) = {
                let p = game.player_mut(&id).unwrap();
                p.alive = false;
                (p.name.clone(), p.role.map(|r| r.label()).unwrap_or("-"))
            };
            outs.push(Out::group(
                game,
                format!(
                    "🗳️ *Hasil voting:*\n{}\nWarga menggantung *{name}*! Role-nya ternyata: *{role}*.",
                    tally.trim_end()
                ),
            ));
        }
        None => {
            outs.push(Out::group(
                game,
                if game.votes.is_empty() {
                    "🗳️ Tidak ada yang vote. Warga terlalu takut menuduh, tidak ada yang digantung.".to_string()
                } else {
                    "🗳️ Voting seri! Warga bingung, tidak ada yang digantung hari ini.".to_string()
                },
            ));
        }
    }
    let (wolves, others) = game.counts();
    if let Some(winner) = win_check(wolves, others) {
        outs.extend(end_game(game, winner));
        return outs;
    }
    game.round += 1;
    outs.extend(start_night(game));
    outs
}

/// Semua aktor malam yang hidup sudah bertindak?
fn night_complete(game: &Game) -> bool {
    let wolves_alive: Vec<&Player> = game
        .alive()
        .into_iter()
        .filter(|p| p.role == Some(Role::Werewolf))
        .collect();
    let wolves_done = wolves_alive
        .iter()
        .all(|w| game.kills.iter().any(|(wid, _)| wid == &w.id));
    let seer_done = game.seen
        || !game
            .alive()
            .iter()
            .any(|p| p.role == Some(Role::Seer));
    let doctor_done = game.heal.is_some()
        || !game
            .alive()
            .iter()
            .any(|p| p.role == Some(Role::Doctor));
    wolves_done && seer_done && doctor_done
}

fn day_complete(game: &Game) -> bool {
    game.votes.len() >= game.alive().len()
}

// ---------------------------------------------------------------------------
// Perintah
// ---------------------------------------------------------------------------

const HELP: &str = "🐺 *WEREWOLF*\n\n\
Di grup:\n\
• *.werewolf* — buat lobby\n\
• *.wwjoin* — ikut main\n\
• *.wwleave* — keluar lobby\n\
• *.wwstart* — mulai (host/admin, min 5 pemain)\n\
• *.wwvote @user* — vote siang hari\n\
• *.wwstatus* — status game\n\
• *.wwend* — akhiri game (host/admin/owner)\n\n\
Di DM bot (rahasia):\n\
• *.wwkill <nomor>* — werewolf pilih korban\n\
• *.wwsee <nomor>* — seer intip role\n\
• *.wwheal <nomor>* — doctor lindungi pemain\n\
• *.wwrole* — ingatkan role kamu\n\n\
Role: werewolf, seer, doctor, villager. Warga menang bila semua werewolf mati; werewolf menang bila jumlahnya >= warga.";

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    let cmd = ctx.command.as_str();
    if !COMMANDS.contains(&cmd) {
        return Ok(false);
    }
    match cmd {
        "wwhelp" => ctx.reply(HELP).await?,
        "werewolf" | "ww" => {
            let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
            match sub.as_str() {
                "join" => join(ctx).await?,
                "leave" => leave(ctx).await?,
                "start" => start(ctx).await?,
                "status" => status(ctx).await?,
                "end" | "stop" => end(ctx).await?,
                "help" => ctx.reply(HELP).await?,
                _ => create(ctx).await?,
            }
        }
        "wwjoin" => join(ctx).await?,
        "wwleave" => leave(ctx).await?,
        "wwstart" => start(ctx).await?,
        "wwstatus" => status(ctx).await?,
        "wwend" => end(ctx).await?,
        "wwvote" => vote(ctx).await?,
        "wwkill" => night_action(ctx, Role::Werewolf).await?,
        "wwsee" => night_action(ctx, Role::Seer).await?,
        "wwheal" => night_action(ctx, Role::Doctor).await?,
        "wwrole" => role_reminder(ctx).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn group_key(ctx: &Ctx) -> String {
    ctx.m.chat.to_string()
}

async fn need_group(ctx: &Ctx) -> anyhow::Result<bool> {
    if ctx.m.is_group {
        Ok(true)
    } else {
        ctx.reply("❌ Werewolf mainnya di grup! Buat lobby pakai .werewolf di grup.").await?;
        Ok(false)
    }
}

async fn create(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let key = group_key(ctx);
    let host = make_player(ctx);
    let outs = {
        let mut map = games().lock().await;
        if let Some(game) = map.get(&key) {
            if !game.players.is_empty() {
                return ctx
                    .reply(format!(
                        "🐺 Sudah ada game Werewolf di grup ini ({} pemain, fase {:?}). Ikut: .wwjoin · Status: .wwstatus",
                        game.players.len(),
                        game.phase
                    ))
                    .await;
            }
        }
        let mut game = Game {
            group: ctx.m.chat.clone(),
            host_id: host.id.clone(),
            players: vec![host],
            phase: Phase::Lobby,
            round: 1,
            kills: Vec::new(),
            heal: None,
            seen: false,
            votes: HashMap::new(),
            seq: 0,
        };
        let text = format!(
            "🐺 *LOBBY WEREWOLF DIBUKA!*\n\nHost: {}\n\nKetik *.wwjoin* buat ikut (min {} pemain, maks {}). Host mulai dengan *.wwstart*.\n\n⚠️ Pastikan kamu pernah chat bot secara pribadi, karena role dikirim via DM!",
            game.players[0].name, MIN_PLAYERS, MAX_PLAYERS
        );
        let out = Out::group_mentions(&game, text, game.mentions_alive());
        game.seq = 1;
        map.insert(key.clone(), game);
        vec![out]
    };
    send_all(ctx.client(), outs).await;
    Ok(())
}

async fn join(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let key = group_key(ctx);
    let player = make_player(ctx);
    let outs = {
        let mut map = games().lock().await;
        let Some(game) = map.get_mut(&key).filter(|g| !g.players.is_empty()) else {
            return ctx.reply("❌ Belum ada lobby. Buat dulu: .werewolf").await;
        };
        if game.phase != Phase::Lobby {
            return ctx.reply("❌ Game sudah berjalan, tunggu ronde berikutnya ya.").await;
        }
        if game.player(&player.id).is_some() {
            return ctx.reply("🐺 Kamu sudah di lobby.").await;
        }
        if game.players.len() >= MAX_PLAYERS {
            return ctx.reply(format!("❌ Lobby penuh ({MAX_PLAYERS} pemain).")).await;
        }
        game.players.push(player);
        vec![Out::group_mentions(
            game,
            format!(
                "✅ *{}* ikut Werewolf! ({}/{} pemain)\n\n{}",
                game.players.last().unwrap().name,
                game.players.len(),
                MAX_PLAYERS,
                game.list_players(false)
            ),
            game.mentions_alive(),
        )]
    };
    send_all(ctx.client(), outs).await;
    Ok(())
}

async fn leave(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let key = group_key(ctx);
    let id = sender_id(ctx);
    let outs = {
        let mut map = games().lock().await;
        let Some(game) = map.get_mut(&key).filter(|g| !g.players.is_empty()) else {
            return ctx.reply("❌ Tidak ada game di grup ini.").await;
        };
        if game.phase != Phase::Lobby {
            return ctx.reply("❌ Game sudah berjalan, tidak bisa keluar.").await;
        }
        let Some(pos) = game.players.iter().position(|p| p.id == id) else {
            return ctx.reply("❌ Kamu tidak ada di lobby.").await;
        };
        let removed = game.players.remove(pos);
        if game.players.is_empty() {
            map.remove(&key);
            return ctx.reply("🐺 Lobby kosong, game dibatalkan.").await;
        }
        if game.host_id == id {
            game.host_id = game.players[0].id.clone();
        }
        vec![Out::group(
            game,
            format!(
                "👋 *{}* keluar dari lobby. Sisa {} pemain. Host: {}",
                removed.name,
                game.players.len(),
                game.players[0].name
            ),
        )]
    };
    send_all(ctx.client(), outs).await;
    Ok(())
}

async fn start(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let key = group_key(ctx);
    let id = sender_id(ctx);
    let (outs, prev_seq, dm_targets) = {
        let mut map = games().lock().await;
        let Some(game) = map.get_mut(&key).filter(|g| !g.players.is_empty()) else {
            return ctx.reply("❌ Belum ada lobby. Buat dulu: .werewolf").await;
        };
        if game.phase != Phase::Lobby {
            return ctx.reply("❌ Game sudah berjalan.").await;
        }
        if game.host_id != id && !ctx.is_admin && !ctx.is_owner {
            return ctx.reply("❌ Hanya host/admin yang bisa memulai.").await;
        }
        if game.players.len() < MIN_PLAYERS {
            return ctx
                .reply(format!(
                    "❌ Pemain kurang: {}/{} minimal. Ajak yang lain .wwjoin!",
                    game.players.len(),
                    MIN_PLAYERS
                ))
                .await;
        }
        let prev_seq = game.seq;
        let roles = assign_roles(game.players.len());
        for (p, role) in game.players.iter_mut().zip(roles) {
            p.role = Some(role);
            p.alive = true;
        }
        let (w, s, d, v) = role_counts(game.players.len());
        let mut outs = vec![Out::group_mentions(
            game,
            format!(
                "🐺 *GAME WEREWOLF DIMULAI!* {} pemain\nKomposisi: {w} werewolf, {s} seer, {d} doctor, {v} villager.\n\nRole dikirim via DM — cek chat pribadi bot!",
                game.players.len()
            ),
            game.mentions_alive(),
        )];
        let wolves: Vec<String> = game
            .players
            .iter()
            .filter(|p| p.role == Some(Role::Werewolf))
            .map(|p| p.name.clone())
            .collect();
        let mut dm_targets = Vec::new();
        for p in &game.players {
            let role = p.role.unwrap();
            let mut text = format!(
                "🎭 Role kamu: *{}*\n\n{}",
                role.label(),
                role.desc()
            );
            if role == Role::Werewolf && wolves.len() > 1 {
                text += &format!("\n\n🐺 Teman werewolf-mu: {}", wolves.join(", "));
            }
            dm_targets.push(p.dm.clone());
            outs.push(Out::dm(p, text));
        }
        outs.extend(start_night(game));
        (outs, prev_seq, dm_targets)
    };
    let failed = send_all(ctx.client(), outs).await;
    let failed_dm: Vec<&Jid> = failed.iter().filter(|j| dm_targets.contains(j)).collect();
    if !failed_dm.is_empty() {
        let _ = ctx
            .reply("⚠️ Ada role yang gagal terkirim via DM. Pemain yang belum dapat role: chat bot dulu secara pribadi (kirim .wwrole), lalu role-mu akan dikirim.")
            .await;
    }
    // Timer malam pertama.
    let cur_seq = games().lock().await.get(&key).map(|g| g.seq);
    if cur_seq != Some(prev_seq) {
        maybe_schedule_next(ctx.client(), &key).await;
    }
    Ok(())
}

async fn status(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let key = group_key(ctx);
    let text = {
        let map = games().lock().await;
        let Some(game) = map.get(&key).filter(|g| !g.players.is_empty()) else {
            return ctx.reply("🐺 Tidak ada game Werewolf di grup ini. Buat: .werewolf").await;
        };
        let phase = match game.phase {
            Phase::Lobby => "Lobby (menunggu pemain)".to_string(),
            Phase::Night => format!("🌙 Malam {}", game.round),
            Phase::Day => format!("☀️ Siang {} (voting {}/{})", game.round, game.votes.len(), game.alive().len()),
        };
        format!(
            "🐺 *STATUS WEREWOLF*\nFase: {phase}\nPemain: {} (hidup {})\n\n{}",
            game.players.len(),
            game.alive().len(),
            game.list_players(false)
        )
    };
    ctx.reply(text).await
}

async fn end(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let key = group_key(ctx);
    let id = sender_id(ctx);
    let outs = {
        let mut map = games().lock().await;
        let Some(game) = map.get_mut(&key).filter(|g| !g.players.is_empty()) else {
            return ctx.reply("❌ Tidak ada game di grup ini.").await;
        };
        if game.host_id != id && !ctx.is_admin && !ctx.is_owner {
            return ctx.reply("❌ Hanya host/admin/owner yang bisa mengakhiri game.").await;
        }
        let mut reveal = String::new();
        for p in &game.players {
            if let Some(r) = p.role {
                reveal += &format!("• {} — {}\n", p.name, r.label());
            }
        }
        let text = if reveal.is_empty() {
            "🛑 Game Werewolf diakhiri.".to_string()
        } else {
            format!("🛑 Game Werewolf diakhiri.\n\n*Role pemain:*\n{}", reveal.trim_end())
        };
        let out = Out::group(game, text);
        map.remove(&key);
        vec![out]
    };
    send_all(ctx.client(), outs).await;
    Ok(())
}

async fn vote(ctx: &Ctx) -> anyhow::Result<()> {
    if !need_group(ctx).await? {
        return Ok(());
    }
    let key = group_key(ctx);
    let id = sender_id(ctx);
    let (outs, prev_seq) = {
        let mut map = games().lock().await;
        let Some(game) = map.get_mut(&key).filter(|g| !g.players.is_empty()) else {
            return ctx.reply("❌ Tidak ada game di grup ini.").await;
        };
        if game.phase != Phase::Day {
            return ctx.reply("❌ Voting hanya siang hari.").await;
        }
        let Some(voter) = game.player(&id).filter(|p| p.alive) else {
            return ctx.reply("❌ Kamu bukan pemain hidup di game ini.").await;
        };
        let voter_name = voter.name.clone();
        let Some(target) = find_target(game, ctx) else {
            return ctx
                .reply(format!(
                    "🗳️ Vote siapa? .wwvote @user atau nomor:\n{}",
                    game.list_players(true)
                ))
                .await;
        };
        if target.id == id {
            return ctx.reply("❌ Tidak bisa vote diri sendiri.").await;
        }
        let (target_id, target_name) = (target.id.clone(), target.name.clone());
        let prev_seq = game.seq;
        game.votes.insert(id, target_id);
        let mut outs = vec![Out::group(
            game,
            format!(
                "🗳️ *{voter_name}* vote *{target_name}*. ({}/{} suara)",
                game.votes.len(),
                game.alive().len()
            ),
        )];
        if day_complete(game) {
            outs.extend(resolve_day_phase(game, false));
        }
        (outs, prev_seq)
    };
    after_action(ctx, &key, prev_seq, outs).await;
    Ok(())
}

/// Aksi malam di DM: cari game (grup mana pun) tempat pengirim adalah
/// aktor role ini yang hidup dan sedang fase malam.
async fn night_action(ctx: &Ctx, role: Role) -> anyhow::Result<()> {
    if ctx.m.is_group {
        return ctx
            .reply("🤫 Aksi malam rahasia — lakukan di DM/chat pribadi bot, jangan di grup!")
            .await;
    }
    let id = sender_id(ctx);
    let (outs, key, prev_seq) = {
        let mut map = games().lock().await;
        // Kumpulkan kunci game yang cocok; ambil yang pertama.
        let key = map
            .iter()
            .find(|(_, g)| {
                g.phase == Phase::Night
                    && g.player(&id)
                        .map(|p| p.alive && p.role == Some(role))
                        .unwrap_or(false)
            })
            .map(|(k, _)| k.clone());
        let Some(key) = key else {
            return ctx
                .reply(format!(
                    "❌ Kamu bukan {} yang hidup di game yang sedang malam, atau game belum mulai.",
                    role.label()
                ))
                .await;
        };
        let game = map.get_mut(&key).unwrap();
        let Some(target) = find_target(game, ctx) else {
            return ctx
                .reply(format!(
                    "Pilih target pakai nomor:\n{}",
                    game.list_players(true)
                ))
                .await;
        };
        let (target_id, target_name, target_role) =
            (target.id.clone(), target.name.clone(), target.role);
        if role == Role::Werewolf && target_role == Some(Role::Werewolf) {
            return ctx.reply("🐺 Jangan makan teman sendiri! Pilih warga.").await;
        }
        if role == Role::Seer && target_id == id {
            return ctx.reply("🔮 Kamu sudah tahu role-mu sendiri. Intip orang lain.").await;
        }
        let prev_seq = game.seq;
        let mut outs = Vec::new();
        match role {
            Role::Werewolf => {
                game.kills.retain(|(wid, _)| wid != &id);
                game.kills.push((id.clone(), target_id));
                outs.push(Out {
                    jid: ctx.m.chat.clone(),
                    text: format!("🐺 Target dikunci: *{target_name}*. Menunggu malam berakhir..."),
                    mentions: Vec::new(),
                });
            }
            Role::Seer => {
                game.seen = true;
                let verdict = if target_role == Some(Role::Werewolf) {
                    "🐺 *WEREWOLF!*"
                } else {
                    "🧑‍🌾 bukan werewolf"
                };
                outs.push(Out {
                    jid: ctx.m.chat.clone(),
                    text: format!("🔮 Hasil intipan: *{target_name}* adalah {verdict}."),
                    mentions: Vec::new(),
                });
            }
            Role::Doctor => {
                game.heal = Some(target_id);
                outs.push(Out {
                    jid: ctx.m.chat.clone(),
                    text: format!("💉 Kamu melindungi *{target_name}* malam ini."),
                    mentions: Vec::new(),
                });
            }
            Role::Villager => unreachable!(),
        }
        if night_complete(game) {
            outs.extend(resolve_night_phase(game, false));
        }
        (outs, key, prev_seq)
    };
    after_action(ctx, &key, prev_seq, outs).await;
    Ok(())
}

async fn role_reminder(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.m.is_group {
        return ctx.reply("🤫 Role itu rahasia — tanya di DM bot: .wwrole").await;
    }
    let id = sender_id(ctx);
    let text = {
        let map = games().lock().await;
        let found = map.values().find_map(|g| {
            g.player(&id).and_then(|p| p.role.map(|r| (p, r, g.phase)))
        });
        match found {
            Some((p, role, phase)) => format!(
                "🎭 Role kamu: *{}*{}\n\n{}",
                role.label(),
                if p.alive { "" } else { " (sudah mati 💀)" },
                role.desc()
            ) + &format!("\n\nFase sekarang: {:?}", phase),
            None => "❌ Kamu tidak sedang main Werewolf, atau game belum dimulai.".to_string(),
        }
    };
    ctx.reply(text).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribusi_role() {
        assert_eq!(role_counts(5), (1, 1, 1, 2));
        assert_eq!(role_counts(6), (1, 1, 1, 3));
        assert_eq!(role_counts(8), (2, 1, 1, 4));
        assert_eq!(role_counts(12), (3, 1, 1, 7));
        assert_eq!(role_counts(20), (5, 1, 1, 13));
        for n in MIN_PLAYERS..=MAX_PLAYERS {
            let roles = assign_roles(n);
            assert_eq!(roles.len(), n);
            let (w, s, d, v) = role_counts(n);
            assert_eq!(roles.iter().filter(|r| **r == Role::Werewolf).count(), w);
            assert_eq!(roles.iter().filter(|r| **r == Role::Seer).count(), s);
            assert_eq!(roles.iter().filter(|r| **r == Role::Doctor).count(), d);
            assert_eq!(roles.iter().filter(|r| **r == Role::Villager).count(), v);
        }
    }

    #[test]
    fn kondisi_menang() {
        assert_eq!(win_check(0, 5), Some(Winner::Villagers));
        assert_eq!(win_check(2, 2), Some(Winner::Werewolves));
        assert_eq!(win_check(3, 2), Some(Winner::Werewolves));
        assert_eq!(win_check(1, 4), None);
        assert_eq!(win_check(2, 3), None);
    }

    #[test]
    fn tally_vote() {
        assert_eq!(tally_winner(["a", "b", "a"].into_iter()), Some("a".into()));
        assert_eq!(tally_winner(["a", "b"].into_iter()), None); // seri
        assert_eq!(tally_winner(["a", "a", "b", "b"].into_iter()), None);
        assert_eq!(tally_winner(std::iter::empty()), None);
        assert_eq!(tally_winner(["x"].into_iter()), Some("x".into()));
    }

    #[test]
    fn resolusi_malam() {
        let kills = vec![
            ("w1".into(), "a".into()),
            ("w2".into(), "a".into()),
            ("w3".into(), "b".into()),
        ];
        assert_eq!(resolve_night(&kills, None), Some("a".into()));
        assert_eq!(resolve_night(&kills, Some("a")), None); // dilindungi doctor
        assert_eq!(resolve_night(&kills, Some("b")), Some("a".into()));
        assert_eq!(resolve_night(&[], None), None);
        // Seri antar werewolf: target pertama yang dipilih.
        let tie = vec![("w1".into(), "b".into()), ("w2".into(), "a".into())];
        assert_eq!(resolve_night(&tie, None), Some("b".into()));
    }
}
