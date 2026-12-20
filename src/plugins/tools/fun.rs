//! AFK, remind, dan game Family 100.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::core::serialize::Msg;
use crate::lib::handle::Ctx;
use crate::lib::setup;
use crate::state::{AfkInfo, AppState, Family100Session};

// ---------------------------------------------------------------- AFK

pub async fn afk(ctx: &Ctx) -> anyhow::Result<()> {
    if ctx.m.sender_number.is_empty() {
        return ctx.reply("❌ Nomor pengirim tidak terbaca.").await;
    }
    let reason = if ctx.text.trim().is_empty() {
        "tanpa alasan".to_string()
    } else {
        ctx.text.trim().to_string()
    };
    ctx.state.afk.lock().unwrap().insert(
        ctx.m.sender_number.clone(),
        AfkInfo {
            reason: reason.clone(),
            push_name: ctx.m.push_name.clone(),
            since: Instant::now(),
        },
    );
    ctx.reply(format!(
        "💤 *{}* sekarang AFK: {reason}",
        if ctx.m.push_name.is_empty() {
            "Kamu"
        } else {
            &ctx.m.push_name
        }
    ))
    .await
}

fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    if secs < 60 {
        format!("{secs} detik")
    } else if secs < 3600 {
        format!("{} menit", secs / 60)
    } else {
        format!("{} jam {} menit", secs / 3600, (secs % 3600) / 60)
    }
}

/// Hook pesan masuk: bersihkan AFK pengirim, dan beri tahu bila pengguna
/// AFK di-mention. `is_afk_command` agar perintah .afk sendiri tidak
/// langsung membersihkan status yang baru dipasang.
pub async fn afk_hook(state: &AppState, m: &Msg, is_afk_command: bool) {
    if m.from_me {
        return;
    }
    // Pengirim kembali aktif.
    if !is_afk_command && !m.sender_number.is_empty() {
        let removed = state.afk.lock().unwrap().remove(&m.sender_number);
        if let Some(info) = removed {
            let _ = m
                .reply(format!(
                    "👋 Selamat datang kembali! Kamu AFK selama {} ({})",
                    format_duration(info.since.elapsed()),
                    info.reason
                ))
                .await;
        }
    }
    // Pengguna AFK di-mention.
    for mentioned in &m.mentioned_jid {
        let number = mentioned.split('@').next().unwrap_or("");
        if number == m.sender_number {
            continue;
        }
        let info = state.afk.lock().unwrap().get(number).cloned();
        if let Some(info) = info {
            let name = if info.push_name.is_empty() {
                number.to_string()
            } else {
                info.push_name.clone()
            };
            let _ = m
                .reply(format!(
                    "💤 *{name}* sedang AFK sejak {} lalu: {}",
                    format_duration(info.since.elapsed()),
                    info.reason
                ))
                .await;
        }
    }
}

// ---------------------------------------------------------------- remind

/// Parse "<menit> <teks>".
pub fn parse_remind(text: &str) -> Option<(u64, String)> {
    let mut parts = text.trim().splitn(2, char::is_whitespace);
    let minutes: u64 = parts.next()?.trim().parse().ok()?;
    let body = parts.next()?.trim().to_string();
    if minutes == 0 || minutes > 10_080 || body.is_empty() {
        return None;
    }
    Some((minutes, body))
}

pub async fn remind(ctx: &Ctx) -> anyhow::Result<()> {
    let Some((minutes, body)) = parse_remind(&ctx.text) else {
        return ctx
            .reply(format!(
                "📌 Contoh: {}remind 10 angkat jemuran\n(menit: 1-10080)",
                ctx.used_prefix
            ))
            .await;
    };
    ctx.reply(format!(
        "⏰ Siap, kuingatkan dalam {minutes} menit: {body}"
    ))
    .await?;
    let client = ctx.client().clone();
    let chat = ctx.chat().clone();
    let number = ctx.m.sender_number.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(minutes * 60)).await;
        let text = format!("⏰ *Pengingat* untuk @{number}:\n{body}");
        let mentions = if number.is_empty() {
            Vec::new()
        } else {
            vec![format!("{number}@s.whatsapp.net")]
        };
        let _ = setup::send_text_mentions(&client, &chat, &text, mentions).await;
    });
    Ok(())
}

// ---------------------------------------------------------------- Family 100

/// Bank soal: (pertanyaan, [(jawaban, poin)]).
pub const FAMILY100_QUESTIONS: &[(&str, &[(&str, u32)])] = &[
    (
        "Sebutkan hewan yang bisa terbang",
        &[("burung", 35), ("kelelawar", 25), ("kupu-kupu", 20), ("lebah", 12), ("capung", 8)],
    ),
    (
        "Sebutkan benda yang ada di dapur",
        &[("kompor", 30), ("panci", 25), ("pisau", 20), ("sendok", 15), ("kulkas", 10)],
    ),
    (
        "Sebutkan buah berwarna merah",
        &[("apel", 35), ("stroberi", 25), ("semangka", 20), ("ceri", 12), ("delima", 8)],
    ),
    (
        "Sebutkan kendaraan roda dua",
        &[("motor", 40), ("sepeda", 35), ("becak", 15), ("skuter", 10)],
    ),
    (
        "Sebutkan warna pelangi",
        &[("merah", 30), ("kuning", 25), ("hijau", 20), ("biru", 15), ("ungu", 10)],
    ),
    (
        "Sebutkan alat tulis sekolah",
        &[("pensil", 35), ("pulpen", 30), ("penghapus", 20), ("penggaris", 15)],
    ),
    (
        "Sebutkan minuman yang menyegarkan",
        &[("es teh", 35), ("air putih", 25), ("jus", 20), ("soda", 12), ("es jeruk", 8)],
    ),
    (
        "Sebutkan hewan berkaki empat",
        &[("kucing", 35), ("anjing", 30), ("kuda", 20), ("sapi", 15)],
    ),
    (
        "Sebutkan benda yang dibawa ke sekolah",
        &[("tas", 35), ("buku", 30), ("pensil", 20), ("penghapus", 15)],
    ),
    (
        "Sebutkan hari dalam seminggu",
        &[("senin", 30), ("minggu", 25), ("sabtu", 20), ("jumat", 15), ("rabu", 10)],
    ),
    (
        "Sebutkan olahraga yang memakai bola",
        &[("sepak bola", 40), ("basket", 30), ("voli", 20), ("tenis", 10)],
    ),
    (
        "Sebutkan benda elektronik di rumah",
        &[("televisi", 30), ("kulkas", 25), ("kipas angin", 20), ("lampu", 15), ("mesin cuci", 10)],
    ),
];

pub fn normalize_answer(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '-')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

const FAMILY100_TIMEOUT_SECS: u64 = 300;

fn scoreboard(scores: &HashMap<String, (String, u32)>) -> String {
    if scores.is_empty() {
        return "Belum ada skor.".to_string();
    }
    let mut rows: Vec<_> = scores.values().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    rows.iter()
        .enumerate()
        .map(|(i, (name, score))| format!("{}. {name} — {score} poin", i + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

pub async fn family100(ctx: &Ctx) -> anyhow::Result<()> {
    let chat_str = ctx.chat().to_string();
    let arg = ctx.text.trim().to_lowercase();
    if arg == "nyerah" || arg == "stop" {
        let session = ctx.state.family100.lock().unwrap().remove(&chat_str);
        return match session {
            Some(s) => {
                let (question, _) = FAMILY100_QUESTIONS[s.question_idx];
                let remaining = s
                    .remaining
                    .iter()
                    .map(|(a, p)| format!("• {a} ({p})"))
                    .collect::<Vec<_>>()
                    .join("\n");
                ctx.reply(format!(
                    "🏳️ Game dihentikan.\n❓ {question}\nJawaban tersisa:\n{remaining}\n\n🏆 *Skor:*\n{}",
                    scoreboard(&s.scores)
                ))
                .await
            }
            None => ctx.reply("Tidak ada game Family 100 yang berjalan di chat ini.").await,
        };
    }
    let running = {
        let map = ctx.state.family100.lock().unwrap();
        map.get(&chat_str).and_then(|s| {
            if s.deadline > Instant::now() {
                Some((FAMILY100_QUESTIONS[s.question_idx].0, s.remaining.len()))
            } else {
                None
            }
        })
    };
    if let Some((question, remaining)) = running {
        return ctx
            .reply(format!(
                "🎮 Game masih berjalan!\n❓ {question}\nSisa {remaining} jawaban. Ketik jawabanmu langsung, atau {}family100 nyerah.",
                ctx.used_prefix
            ))
            .await;
    }
    // Soal acak sederhana dari waktu.
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as usize)
        .unwrap_or(0);
    let idx = seed % FAMILY100_QUESTIONS.len();
    let (question, answers) = FAMILY100_QUESTIONS[idx];
    let session_id = seed as u64;
    ctx.state.family100.lock().unwrap().insert(
        chat_str.clone(),
        Family100Session {
            question_idx: idx,
            remaining: answers.iter().map(|(a, p)| (a.to_string(), *p)).collect(),
            scores: HashMap::new(),
            deadline: Instant::now() + Duration::from_secs(FAMILY100_TIMEOUT_SECS),
            session_id,
        },
    );
    // Timer: akhiri sesi bila masih sesi yang sama saat waktu habis.
    {
        let state = ctx.state.clone();
        let client = ctx.client().clone();
        let chat = ctx.chat().clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(FAMILY100_TIMEOUT_SECS)).await;
            let ended = {
                let mut map = state.family100.lock().unwrap();
                match map.get(&chat_str) {
                    Some(s) if s.session_id == session_id => map.remove(&chat_str),
                    _ => None,
                }
            };
            if let Some(s) = ended {
                let remaining = s
                    .remaining
                    .iter()
                    .map(|(a, p)| format!("• {a} ({p})"))
                    .collect::<Vec<_>>()
                    .join("\n");
                let _ = setup::send_text(
                    &client,
                    &chat,
                    &format!(
                        "⏰ Waktu Family 100 habis!\nJawaban tersisa:\n{remaining}\n\n🏆 *Skor akhir:*\n{}",
                        scoreboard(&s.scores)
                    ),
                )
                .await;
            }
        });
    }
    ctx.reply(format!(
        "🎮 *FAMILY 100*\n\n❓ {question}\n\nAda {} jawaban. Ketik jawabanmu langsung di chat (tanpa prefix). Waktu {} menit!\nBerhenti: {}family100 nyerah",
        answers.len(),
        FAMILY100_TIMEOUT_SECS / 60,
        ctx.used_prefix
    ))
    .await
}

/// Hook jawaban Family 100: return true bila pesan adalah jawaban benar
/// (sudah ditangani, jangan diproses sebagai perintah).
pub async fn family100_hook(state: &AppState, m: &Msg) -> bool {
    if m.from_me {
        return false;
    }
    let chat_str = m.chat.to_string();
    let answer = normalize_answer(&m.body);
    if answer.is_empty() {
        return false;
    }
    let outcome = {
        let mut map = state.family100.lock().unwrap();
        let Some(session) = map.get_mut(&chat_str) else {
            return false;
        };
        if session.deadline <= Instant::now() {
            map.remove(&chat_str);
            return false;
        }
        let Some(pos) = session
            .remaining
            .iter()
            .position(|(a, _)| normalize_answer(a) == answer)
        else {
            return false;
        };
        let (found, points) = session.remaining.remove(pos);
        let name = if m.push_name.is_empty() {
            m.sender_number.clone()
        } else {
            m.push_name.clone()
        };
        let entry = session
            .scores
            .entry(m.sender_number.clone())
            .or_insert((name.clone(), 0));
        entry.0 = name;
        entry.1 += points;
        let remaining = session.remaining.len();
        let finished = if remaining == 0 {
            map.remove(&chat_str)
        } else {
            None
        };
        (found, points, remaining, finished)
    };
    let (found, points, remaining, finished) = outcome;
    if let Some(s) = finished {
        let _ = m
            .reply(format!(
                "🎉 *{found}* benar (+{points})! Semua jawaban ketemu!\n\n🏆 *Skor akhir:*\n{}",
                scoreboard(&s.scores)
            ))
            .await;
    } else {
        let _ = m
            .reply(format!(
                "✅ *{found}* benar (+{points} poin)! Sisa {remaining} jawaban."
            ))
            .await;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{normalize_answer, parse_remind, FAMILY100_QUESTIONS};

    #[test]
    fn bank_soal_cukup() {
        assert!(FAMILY100_QUESTIONS.len() >= 10);
        for (_, answers) in FAMILY100_QUESTIONS {
            assert!(answers.len() >= 4);
        }
    }

    #[test]
    fn normalisasi_jawaban() {
        assert_eq!(normalize_answer("  Burung! "), "burung");
        assert_eq!(normalize_answer("ES   TEH"), "es teh");
        assert_eq!(normalize_answer("kupu-kupu"), "kupu-kupu");
    }

    #[test]
    fn parse_remind_valid() {
        assert_eq!(parse_remind("10 angkat jemuran"), Some((10, "angkat jemuran".into())));
        assert_eq!(parse_remind("0 halo"), None);
        assert_eq!(parse_remind("abc halo"), None);
        assert_eq!(parse_remind("10"), None);
    }
}
