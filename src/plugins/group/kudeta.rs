//! `.kudeta` & `.antikudeta` (grup saja), spek Renzy 2026-12-20.
//!
//! `.kudeta` menurunkan SEMUA admin di grup kecuali bot itu sendiri
//! — pelaksana ikut diturunkan. Pembuat grup/superadmin tetap
//! dicoba diturunkan; WhatsApp yang menolak, hasilnya dilaporkan
//! apa adanya di daftar gagal. Hanya admin grup atau owner bot yang
//! boleh menjalankannya, bot harus admin, dan `.antikudeta` ON
//! memblokirnya.
//!
//! `.antikudeta on/off` (admin grup/owner) adalah mode PENJAGA
//! persisten per grup di `database/kudeta.json`: saat ON, kalau ada
//! yang menurunkan (unadmin) seorang admin, bot otomatis
//! menurunkan pelakunya dan menaikkan lagi korbannya jadi admin,
//! lalu mencatatnya ke `database/kudeta_log.json` + posting log di
//! grup. `.antikudeta log` menampilkan catatan terakhir,
//! `.antikudeta` polos/`status` menampilkan status.
//!
//! Watcher mendengar event `GroupUpdate` whatsapp-rust (aksi
//! `Demote`, pelaku di `update.participant`/`participant_pn`).
//! Aksi bot sendiri diabaikan biar tidak loop (demote balasan bot
//! tidak memicu watcher lagi).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use whatsapp_rust::prelude::*;
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::{GroupMetadata, GroupParticipant};

use crate::lib::handle::Ctx;
use crate::lib::setup;
use crate::state::AppState;

/// Ukuran batch demote/promote per IQ (batas aman WhatsApp).
const BATCH: usize = 10;
/// Maksimal entri log disimpan per grup.
const LOG_CAP: usize = 100;

static LOCK: Mutex<()> = Mutex::const_new(());
static LOG_LOCK: Mutex<()> = Mutex::const_new(());
/// notification_id event demote yang sudah diproses (anti dobel).
static SEEN: Mutex<Option<HashSet<String>>> = Mutex::const_new(None);

// ---------- saklar antikudeta (persisten) ----------

pub type KudetaMap = BTreeMap<String, bool>;

fn kudeta_path(database_dir: &str) -> PathBuf {
    Path::new(database_dir).join("kudeta.json")
}

pub fn load_kudeta(path: &Path) -> KudetaMap {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Simpan JSON (tulis temp lalu rename, pola banned.json).
fn save_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

pub fn save_kudeta(path: &Path, map: &KudetaMap) -> std::io::Result<()> {
    save_json(path, map)
}

pub fn antikudeta_on(database_dir: &str, group_jid: &str) -> bool {
    load_kudeta(&kudeta_path(database_dir))
        .get(group_jid)
        .copied()
        .unwrap_or(false)
}

async fn set_antikudeta(database_dir: &str, group_jid: &str, on: bool) -> std::io::Result<()> {
    let _guard = LOCK.lock().await;
    let path = kudeta_path(database_dir);
    let mut map = load_kudeta(&path);
    if on {
        map.insert(group_jid.to_string(), true);
    } else {
        map.remove(group_jid);
    }
    save_kudeta(&path, &map)
}

// ---------- log antikudeta (persisten) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KudetaLogEntry {
    /// Waktu kejadian, format "2026-12-20 20:52:43 WIB".
    pub time_wib: String,
    /// JID pelaku, atau "tidak diketahui" bila event tanpa pelaku.
    pub offender: String,
    /// JID korban yang diturunkan.
    pub victim: String,
    /// Tindakan bot, mis. "turunkan pelaku + naikkan korban".
    pub action: String,
    /// true bila semua tindakan berhasil.
    pub success: bool,
    /// Detail hasil/gagal per tindakan.
    pub detail: String,
}

/// group_jid -> entri (lama -> baru).
pub type KudetaLogMap = BTreeMap<String, Vec<KudetaLogEntry>>;

fn kudeta_log_path(database_dir: &str) -> PathBuf {
    Path::new(database_dir).join("kudeta_log.json")
}

pub fn load_kudeta_log(path: &Path) -> KudetaLogMap {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Tambah entri ke map, potong ke LOG_CAP terakhir per grup.
pub fn push_log_entries(map: &mut KudetaLogMap, group: &str, entries: Vec<KudetaLogEntry>) {
    let list = map.entry(group.to_string()).or_default();
    list.extend(entries);
    if list.len() > LOG_CAP {
        let excess = list.len() - LOG_CAP;
        list.drain(..excess);
    }
}

async fn append_log(database_dir: &str, group: &str, entries: Vec<KudetaLogEntry>) {
    let _guard = LOG_LOCK.lock().await;
    let path = kudeta_log_path(database_dir);
    let mut map = load_kudeta_log(&path);
    push_log_entries(&mut map, group, entries);
    if let Err(e) = save_json(&path, &map) {
        eprintln!("gagal menyimpan kudeta_log.json: {e}");
    }
}

fn now_wib_string() -> String {
    let offset = chrono::FixedOffset::east_opt(7 * 3600).expect("offset WIB valid");
    chrono::Utc::now()
        .with_timezone(&offset)
        .format("%Y-%m-%d %H:%M:%S WIB")
        .to_string()
}

// ---------- pemilihan target & keputusan watcher ----------

/// Ringkasan peserta (mudah diuji tanpa GroupParticipant).
#[derive(Debug, Clone)]
pub struct AdminInfo {
    pub jid: Jid,
    /// Semua identitas yang dikenal: user JID, nomor PN, user LID.
    pub ids: Vec<String>,
    pub is_admin: bool,
    pub is_super_admin: bool,
}

/// Target `.kudeta`: SEMUA admin kecuali bot itu sendiri.
/// Pelaksana dan superadmin/pembuat grup ikut jadi target —
/// superadmin akan ditolak WhatsApp dan dilaporkan sebagai gagal.
pub fn select_targets(participants: &[AdminInfo], bot_ids: &HashSet<String>) -> Vec<Jid> {
    participants
        .iter()
        .filter(|p| p.is_admin)
        .filter(|p| !p.ids.iter().any(|id| bot_ids.contains(id)))
        .map(|p| p.jid.clone())
        .collect()
}

/// Korban demote dari event (jid + semua identitas dikenal).
#[derive(Debug, Clone)]
pub struct VictimInfo {
    pub jid: Jid,
    pub ids: Vec<String>,
}

/// Rencana balasan watcher.
#[derive(Debug, PartialEq)]
pub enum WatcherPlan {
    /// Tidak bertindak (alasan untuk debug/log internal).
    Ignore(&'static str),
    Act {
        /// Pelaku yang diturunkan (None bila pelaku tidak diketahui).
        demote_offender: Option<Jid>,
        /// Korban yang dinaikkan lagi jadi admin.
        repromote: Vec<Jid>,
    },
}

/// Keputusan watcher murni:
/// - pelaku = bot sendiri -> abaikan (anti-loop; ini demote
///   balasan bot atau `.kudeta`).
/// - korban bot sendiri dibuang (bot tidak bisa menaikkan diri
///   sendiri; kalau bot sudah bukan admin, tidak ada yang bisa
///   dilakukan).
/// - korban = pelaku sendiri (turun sukarela) dibuang, biar tidak
///   melawan pilihan orangnya.
/// - pelaku tidak diketahui -> tetap naikkan korban, tanpa demote.
pub fn watcher_plan(
    offender: Option<&VictimInfo>,
    victims: &[VictimInfo],
    bot_ids: &HashSet<String>,
) -> WatcherPlan {
    let is_bot = |ids: &[String]| ids.iter().any(|id| bot_ids.contains(id));
    if let Some(off) = offender {
        if is_bot(&off.ids) {
            return WatcherPlan::Ignore("pelaku adalah bot sendiri");
        }
    }
    let repromote: Vec<Jid> = victims
        .iter()
        .filter(|v| !is_bot(&v.ids))
        .filter(|v| match offender {
            Some(off) => !v.ids.iter().any(|id| off.ids.contains(id)),
            None => true,
        })
        .map(|v| v.jid.clone())
        .collect();
    if repromote.is_empty() {
        return WatcherPlan::Ignore("tidak ada korban yang bisa dinaikkan lagi");
    }
    WatcherPlan::Act {
        demote_offender: offender.map(|o| o.jid.clone()),
        repromote,
    }
}

fn participant_info(p: &GroupParticipant) -> AdminInfo {
    let mut ids = vec![p.jid.user.to_string()];
    if let Some(pn) = &p.phone_number {
        ids.push(pn.user.to_string());
    }
    if let Some(lid) = &p.lid {
        ids.push(lid.user.to_string());
    }
    AdminInfo {
        jid: p.jid.clone(),
        ids,
        is_admin: p.is_admin(),
        is_super_admin: p.is_super_admin(),
    }
}

fn ids_match(info: &AdminInfo, wanted: &HashSet<String>) -> bool {
    info.ids.iter().any(|id| wanted.contains(id))
}

fn bot_id_set(client: &Client) -> HashSet<String> {
    let mut ids = HashSet::new();
    if let Some(pn) = client.pn() {
        ids.insert(pn.user.to_string());
    }
    if let Some(lid) = client.lid() {
        ids.insert(lid.user.to_string());
    }
    ids
}

// ---------- eksekusi demote/promote batch ----------

/// Demote/promote batch; hasil per target: Ok atau pesan gagal.
async fn change_admins(
    client: &Client,
    group: &Jid,
    targets: &[Jid],
    promote: bool,
) -> Vec<(Jid, Result<(), String>)> {
    let groups = client.groups();
    let mut results = Vec::new();
    for batch in targets.chunks(BATCH) {
        let outcome = if promote {
            groups.promote_participants(group.clone(), batch).await
        } else {
            groups.demote_participants(group.clone(), batch).await
        };
        match outcome {
            Ok(responses) => {
                for target in batch {
                    let resp = responses.iter().find(|r| {
                        r.jid.user == target.user
                            || r.phone_number
                                .as_ref()
                                .map(|pn| pn.user == target.user)
                                .unwrap_or(false)
                    });
                    let result = match resp {
                        Some(r) if r.is_ok() => Ok(()),
                        Some(r) => Err(r.error.clone().unwrap_or_else(|| "ditolak WA".into())),
                        None => Err("tidak ada respons WA".into()),
                    };
                    results.push((target.clone(), result));
                }
            }
            Err(e) => {
                for target in batch {
                    results.push((target.clone(), Err(e.to_string())));
                }
            }
        }
        if targets.len() > BATCH {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
    }
    results
}

// ---------- watcher antikudeta (event grup) ----------

/// Dipanggil dari main.rs untuk setiap event GroupUpdate, sejajar
/// welcome/goodbye di guard.rs.
pub async fn handle_group_event(state: AppState, event: Arc<Event>, client: Arc<Client>) {
    let Event::GroupUpdate(update) = &*event else {
        return;
    };
    let GroupNotificationAction::Demote { participants, .. } = &*update.action else {
        return;
    };
    let group = update.group_jid.clone();
    let group_str = group.to_string();
    let db_dir = state.config.database_dir.clone();
    if !antikudeta_on(&db_dir, &group_str) {
        return;
    }
    // Anti event dobel (redelivery).
    if let Some(id) = &update.notification_id {
        let mut seen = SEEN.lock().await;
        let set = seen.get_or_insert_with(HashSet::new);
        if set.len() > 512 {
            set.clear();
        }
        if !set.insert(format!("{group_str}:{id}")) {
            return;
        }
    }

    let bot_ids = bot_id_set(&client);
    let offender = update.participant.as_ref().map(|jid| {
        let mut ids = vec![jid.user.to_string()];
        if let Some(pn) = &update.participant_pn {
            ids.push(pn.user.to_string());
        }
        VictimInfo {
            jid: jid.clone(),
            ids,
        }
    });
    let victims: Vec<VictimInfo> = participants
        .iter()
        .map(|p| {
            let mut ids = vec![p.jid.user.to_string()];
            if let Some(pn) = &p.phone_number {
                ids.push(pn.user.to_string());
            }
            if let Some(lid) = &p.lid {
                ids.push(lid.user.to_string());
            }
            VictimInfo {
                jid: p.jid.clone(),
                ids,
            }
        })
        .collect();

    let (demote_offender, repromote) = match watcher_plan(offender.as_ref(), &victims, &bot_ids) {
        WatcherPlan::Ignore(_) => return,
        WatcherPlan::Act {
            demote_offender,
            repromote,
        } => (demote_offender, repromote),
    };

    // Eksekusi: turunkan pelaku dulu, lalu naikkan lagi korban.
    let offender_result = match &demote_offender {
        Some(jid) => Some(
            change_admins(&client, &group, std::slice::from_ref(jid), false)
                .await
                .into_iter()
                .next()
                .map(|(_, r)| r)
                .unwrap_or_else(|| Err("tidak ada hasil".into())),
        ),
        None => None,
    };
    let promote_results = change_admins(&client, &group, &repromote, true).await;

    let offender_label = demote_offender
        .as_ref()
        .map(|j| j.to_string())
        .unwrap_or_else(|| "tidak diketahui".into());
    let time = now_wib_string();
    let mut entries = Vec::new();
    let mut mentions: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    if let Some(jid) = &demote_offender {
        mentions.push(jid.to_string());
    }
    for (victim, promote_result) in &promote_results {
        mentions.push(victim.to_string());
        let (action, success, detail) = match (&offender_result, promote_result) {
            (Some(Ok(())), Ok(())) => (
                "turunkan pelaku + naikkan korban".to_string(),
                true,
                "pelaku diturunkan, korban dinaikkan lagi jadi admin".to_string(),
            ),
            (Some(Err(e)), Ok(())) => (
                "turunkan pelaku + naikkan korban".to_string(),
                false,
                format!("gagal menurunkan pelaku ({e}), korban dinaikkan lagi"),
            ),
            (Some(Ok(())), Err(e)) => (
                "turunkan pelaku + naikkan korban".to_string(),
                false,
                format!("pelaku diturunkan, gagal menaikkan korban ({e})"),
            ),
            (Some(Err(e1)), Err(e2)) => (
                "turunkan pelaku + naikkan korban".to_string(),
                false,
                format!("gagal menurunkan pelaku ({e1}), gagal menaikkan korban ({e2})"),
            ),
            (None, Ok(())) => (
                "naikkan korban (pelaku tidak diketahui)".to_string(),
                true,
                "pelaku tidak diketahui dari event, korban dinaikkan lagi".to_string(),
            ),
            (None, Err(e)) => (
                "naikkan korban (pelaku tidak diketahui)".to_string(),
                false,
                format!("pelaku tidak diketahui, gagal menaikkan korban ({e})"),
            ),
        };
        lines.push(format!(
            "• @{} menurunkan @{} → {}",
            demote_offender
                .as_ref()
                .map(|j| j.user.to_string())
                .unwrap_or_else(|| "?".into()),
            victim.user,
            detail
        ));
        entries.push(KudetaLogEntry {
            time_wib: time.clone(),
            offender: offender_label.clone(),
            victim: victim.to_string(),
            action,
            success,
            detail,
        });
    }
    append_log(&db_dir, &group_str, entries).await;

    let text = format!(
        "🛡️ *ANTIKUDETA*\n{}\nLog tersimpan, lihat dengan .antikudeta log",
        lines.join("\n")
    );
    let _ = setup::send_text_mentions(&client, &group, &text, mentions).await;
}

// ---------- perintah ----------

fn parse_on_off(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "on" | "aktif" | "nyala" | "1" | "true" => Some(true),
        "off" | "mati" | "nonaktif" | "0" | "false" => Some(false),
        _ => None,
    }
}

async fn guard_admin(ctx: &Ctx) -> anyhow::Result<bool> {
    if !ctx.m.is_group {
        ctx.reply("❌ Command ini hanya bisa digunakan di grup!").await?;
        return Ok(false);
    }
    if !(ctx.is_admin || ctx.is_owner) {
        ctx.reply("❌ Hanya admin grup atau owner yang bisa menggunakan command ini!")
            .await?;
        return Ok(false);
    }
    Ok(true)
}

async fn fetch_meta(ctx: &Ctx) -> Option<GroupMetadata> {
    let fetch = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        ctx.client().groups().fetch_metadata(ctx.chat()),
    )
    .await;
    match fetch {
        Ok(Ok(meta)) => Some(meta),
        _ => None,
    }
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "antikudeta" => antikudeta(ctx).await,
        "kudeta" => kudeta(ctx).await,
        _ => Ok(()),
    }
}

const WATCHER_NOTE: &str = "Saat ON: siapa pun yang menurunkan admin akan diturunkan \
    balik dan korbannya dinaikkan lagi jadi admin (tercatat di log). \
    Perintah .kudeta juga diblokir.";

async fn antikudeta(ctx: &Ctx) -> anyhow::Result<()> {
    if !guard_admin(ctx).await? {
        return Ok(());
    }
    let db_dir = &ctx.state.config.database_dir;
    let group = ctx.chat().to_string();
    let arg = ctx.text.trim().to_lowercase();
    if arg == "log" {
        let map = load_kudeta_log(&kudeta_log_path(db_dir));
        let entries = map.get(&group).cloned().unwrap_or_default();
        if entries.is_empty() {
            return ctx
                .reply("🛡️ Belum ada log antikudeta di grup ini.")
                .await;
        }
        let mut mentions: Vec<String> = Vec::new();
        let mut text = String::from("🛡️ *Log Antikudeta* (terbaru di bawah)\n");
        for e in entries.iter().rev().take(10).collect::<Vec<_>>().into_iter().rev() {
            let offender_user = e.offender.split('@').next().unwrap_or("?");
            let victim_user = e.victim.split('@').next().unwrap_or("?");
            if e.offender.contains('@') {
                mentions.push(e.offender.clone());
            }
            mentions.push(e.victim.clone());
            text += &format!(
                "\n{} {}\n@{} menurunkan @{} → {}",
                if e.success { "✅" } else { "⚠️" },
                e.time_wib,
                offender_user,
                victim_user,
                e.detail
            );
        }
        return setup::send_text_mentions(ctx.client(), ctx.chat(), &text, mentions).await;
    }
    if arg.is_empty() || arg == "status" {
        let on = antikudeta_on(db_dir, &group);
        return ctx
            .reply(format!(
                "🛡️ *Antikudeta* di grup ini: *{}*\n{}\nGunakan: {}antikudeta on/off/log",
                if on { "ON" } else { "OFF" },
                if on { WATCHER_NOTE } else { "Penjaga admin mati." },
                ctx.used_prefix
            ))
            .await;
    }
    let Some(value) = parse_on_off(&arg) else {
        return ctx
            .reply(format!(
                "📌 Gunakan: {}antikudeta on/off/log (atau {}antikudeta status)",
                ctx.used_prefix, ctx.used_prefix
            ))
            .await;
    };
    match set_antikudeta(db_dir, &group, value).await {
        Ok(()) => {
            ctx.reply(format!(
                "🛡️ *Antikudeta* di grup ini sekarang *{}*.{}",
                if value { "ON" } else { "OFF" },
                if value {
                    format!("\n{WATCHER_NOTE}")
                } else {
                    String::new()
                }
            ))
            .await
        }
        Err(e) => ctx.reply(format!("❌ Gagal menyimpan pengaturan: {e}")).await,
    }
}

async fn kudeta(ctx: &Ctx) -> anyhow::Result<()> {
    if !guard_admin(ctx).await? {
        return Ok(());
    }
    if antikudeta_on(&ctx.state.config.database_dir, &ctx.chat().to_string()) {
        return ctx
            .reply(
                "🛡️ Kudeta diblokir: *antikudeta* sedang ON di grup ini.\n\
                 Matikan dulu dengan .antikudeta off (admin/owner).",
            )
            .await;
    }
    let Some(meta) = fetch_meta(ctx).await else {
        return ctx
            .reply("❌ Gagal mengambil info grup. Coba lagi sebentar lagi.")
            .await;
    };
    let infos: Vec<AdminInfo> = meta.participants.iter().map(participant_info).collect();

    // Bot (PN+LID) satu-satunya yang tidak diturunkan.
    let mut bot_ids = bot_id_set(ctx.client());
    if ctx.m.from_me {
        bot_ids.insert(ctx.m.sender.user.to_string());
        bot_ids.insert(ctx.m.sender_number.clone());
    }
    let mut executor_ids: HashSet<String> = HashSet::new();
    executor_ids.insert(ctx.m.sender.user.to_string());
    if !ctx.m.sender_number.is_empty() {
        executor_ids.insert(ctx.m.sender_number.clone());
    }

    // Verifikasi ulang dari metadata segar (ctx bisa basi).
    let bot_admin = infos.iter().any(|p| p.is_admin && ids_match(p, &bot_ids));
    if !bot_admin {
        return ctx
            .reply("❌ Bot harus jadi admin grup dulu untuk perintah ini!")
            .await;
    }
    if !ctx.is_owner {
        let executor = infos.iter().find(|p| ids_match(p, &executor_ids));
        match executor {
            Some(p) if p.is_admin => {}
            _ => {
                return ctx
                    .reply("❌ Hanya admin grup atau owner yang bisa menggunakan command ini!")
                    .await;
            }
        }
    }

    // Semua admin kecuali bot — pelaksana & superadmin ikut.
    let targets = select_targets(&infos, &bot_ids);
    if targets.is_empty() {
        return ctx
            .reply("👑 Tidak ada admin lain selain bot. Grup sudah aman.")
            .await;
    }
    let results = change_admins(ctx.client(), ctx.chat(), &targets, false).await;
    let demoted: Vec<&Jid> = results
        .iter()
        .filter(|(_, r)| r.is_ok())
        .map(|(j, _)| j)
        .collect();
    let failed: Vec<(&Jid, &String)> = results
        .iter()
        .filter_map(|(j, r)| r.as_ref().err().map(|e| (j, e)))
        .collect();

    let mut mentions: Vec<String> = Vec::new();
    let mut text = String::from("👑 *KUDETA*\nSemua admin diturunkan, kecuali bot.\n");
    if !demoted.is_empty() {
        text += &format!("\nAdmin diturunkan ({}):\n", demoted.len());
        for jid in &demoted {
            text += &format!("• @{}\n", jid.user);
            mentions.push(jid.to_string());
        }
    }
    if !failed.is_empty() {
        text += &format!("\nGagal diturunkan ({}):\n", failed.len());
        for (jid, err) in &failed {
            text += &format!("• @{} ({err})\n", jid.user);
            mentions.push(jid.to_string());
        }
        text += "\n(Pembuat grup/superadmin memang tidak bisa diturunkan WhatsApp.)\n";
    }
    text += &format!(
        "\nTotal: {} berhasil, {} gagal.",
        demoted.len(),
        failed.len()
    );
    setup::send_text_mentions(ctx.client(), ctx.chat(), &text, mentions).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(user: &str, ids: &[&str], is_admin: bool, is_super: bool) -> AdminInfo {
        AdminInfo {
            jid: format!("{user}@s.whatsapp.net").parse().unwrap(),
            ids: ids.iter().map(|s| s.to_string()).collect(),
            is_admin,
            is_super_admin: is_super,
        }
    }

    fn victim(user: &str, ids: &[&str]) -> VictimInfo {
        VictimInfo {
            jid: format!("{user}@s.whatsapp.net").parse().unwrap(),
            ids: ids.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn bot_ids() -> HashSet<String> {
        ["628111", "111lid"].iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn kudeta_menurunkan_semua_kecuali_bot() {
        let participants = vec![
            info("628111", &["628111", "111lid"], true, false), // bot (PN)
            info("111lid", &["111lid", "628111"], true, false), // bot (LID jid)
            info("628222", &["222lid", "628222"], true, false), // pelaksana -> ikut turun
            info("628333", &["628333"], true, true),            // superadmin -> dicoba
            info("628444", &["628444"], true, false),           // admin biasa
            info("555lid", &["555lid", "628555"], true, false), // admin LID
            info("628666", &["628666"], false, false),          // member -> bukan
        ];
        let targets = select_targets(&participants, &bot_ids());
        let users: Vec<String> = targets.iter().map(|j| j.user.to_string()).collect();
        assert_eq!(
            users,
            vec![
                "628222".to_string(),
                "628333".to_string(),
                "628444".to_string(),
                "555lid".to_string()
            ]
        );
    }

    #[test]
    fn watcher_menurunkan_pelaku_dan_menaikkan_korban() {
        let offender = victim("628222", &["628222"]);
        let victims = vec![victim("628444", &["628444"]), victim("628555", &["628555"])];
        match watcher_plan(Some(&offender), &victims, &bot_ids()) {
            WatcherPlan::Act {
                demote_offender,
                repromote,
            } => {
                assert_eq!(demote_offender.unwrap().user.to_string(), "628222");
                assert_eq!(repromote.len(), 2);
            }
            other => panic!("harusnya Act, dapat {other:?}"),
        }
    }

    #[test]
    fn watcher_mengabaikan_aksi_bot_sendiri() {
        // Demote balasan bot / .kudeta: pelaku = bot (PN maupun LID).
        let victims = vec![victim("628444", &["628444"])];
        let bot_pn = victim("628111", &["628111"]);
        let bot_lid = victim("111lid", &["111lid", "628111"]);
        assert!(matches!(
            watcher_plan(Some(&bot_pn), &victims, &bot_ids()),
            WatcherPlan::Ignore(_)
        ));
        assert!(matches!(
            watcher_plan(Some(&bot_lid), &victims, &bot_ids()),
            WatcherPlan::Ignore(_)
        ));
    }

    #[test]
    fn watcher_pelaku_tidak_diketahui_tetap_naikkan_korban() {
        let victims = vec![victim("628444", &["628444"])];
        match watcher_plan(None, &victims, &bot_ids()) {
            WatcherPlan::Act {
                demote_offender,
                repromote,
            } => {
                assert!(demote_offender.is_none());
                assert_eq!(repromote.len(), 1);
            }
            other => panic!("harusnya Act, dapat {other:?}"),
        }
    }

    #[test]
    fn watcher_abaikan_korban_bot_dan_turun_sukarela() {
        let offender = victim("628222", &["628222"]);
        // Korban hanya bot -> tidak ada yang bisa dilakukan.
        let only_bot = vec![victim("628111", &["628111", "111lid"])];
        assert!(matches!(
            watcher_plan(Some(&offender), &only_bot, &bot_ids()),
            WatcherPlan::Ignore(_)
        ));
        // Turun sukarela: pelaku = korban.
        let self_demote = vec![victim("628222", &["628222"])];
        assert!(matches!(
            watcher_plan(Some(&offender), &self_demote, &bot_ids()),
            WatcherPlan::Ignore(_)
        ));
        // Campuran: bot dibuang, korban lain tetap dinaikkan.
        let mixed = vec![
            victim("628111", &["628111"]),
            victim("628444", &["628444"]),
        ];
        match watcher_plan(Some(&offender), &mixed, &bot_ids()) {
            WatcherPlan::Act { repromote, .. } => {
                assert_eq!(repromote.len(), 1);
                assert_eq!(repromote[0].user.to_string(), "628444");
            }
            other => panic!("harusnya Act, dapat {other:?}"),
        }
    }

    #[test]
    fn toggle_persisten_per_grup() {
        let dir = std::env::temp_dir().join(format!("kudeta-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("kudeta.json");

        assert!(!load_kudeta(&path).get("111@g.us").copied().unwrap_or(false));
        let mut map = KudetaMap::new();
        map.insert("111@g.us".into(), true);
        save_kudeta(&path, &map).unwrap();
        let loaded = load_kudeta(&path);
        assert_eq!(loaded.get("111@g.us"), Some(&true));
        assert_eq!(loaded.get("222@g.us"), None);

        let mut map = loaded;
        map.remove("111@g.us");
        save_kudeta(&path, &map).unwrap();
        assert!(load_kudeta(&path).is_empty());

        std::fs::write(&path, "{rusak").unwrap();
        assert!(load_kudeta(&path).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_persisten_dan_terpotong() {
        let dir = std::env::temp_dir().join(format!("kudeta-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("kudeta_log.json");
        let entry = |n: usize| KudetaLogEntry {
            time_wib: "2026-12-20 20:52:43 WIB".into(),
            offender: "628222@s.whatsapp.net".into(),
            victim: format!("62844{n}@s.whatsapp.net"),
            action: "turunkan pelaku + naikkan korban".into(),
            success: true,
            detail: "pelaku diturunkan, korban dinaikkan lagi jadi admin".into(),
        };

        let mut map = KudetaLogMap::new();
        push_log_entries(&mut map, "111@g.us", vec![entry(1), entry(2)]);
        push_log_entries(&mut map, "222@g.us", vec![entry(3)]);
        save_json(&path, &map).unwrap();
        let loaded = load_kudeta_log(&path);
        assert_eq!(loaded["111@g.us"].len(), 2);
        assert_eq!(loaded["222@g.us"].len(), 1);
        assert_eq!(loaded["111@g.us"][0].offender, "628222@s.whatsapp.net");
        assert!(loaded["111@g.us"][0].time_wib.ends_with("WIB"));

        // Melebihi cap -> yang tertua dibuang.
        let mut map = loaded;
        let many: Vec<_> = (0..LOG_CAP + 5).map(entry).collect();
        push_log_entries(&mut map, "111@g.us", many);
        assert_eq!(map["111@g.us"].len(), LOG_CAP);

        std::fs::write(&path, "{rusak").unwrap();
        assert!(load_kudeta_log(&path).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_toggle_kudeta() {
        assert_eq!(parse_on_off("on"), Some(true));
        assert_eq!(parse_on_off(" OFF "), Some(false));
        assert_eq!(parse_on_off("status"), None);
        assert_eq!(parse_on_off("log"), None);
        assert_eq!(parse_on_off(""), None);
    }
}
