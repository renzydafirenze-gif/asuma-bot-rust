//! `.outgroup` (alias `.leftgroup`, `.leavegroup`, `.keluargrup`):
//! bot keluar dari grup ini. Hanya owner bot atau admin grup.
//!
//! Pengaman: panggilan pertama hanya memberi peringatan dan
//! mencatat konfirmasi tertunda per (grup, pengirim) selama 60
//! detik. Bot baru benar-benar keluar bila pengirim yang sama
//! mengulang `.outgroup confirm` dalam jendela itu; bot mengirim
//! pesan perpisahan dulu, lalu leave via whatsapp-rust.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

use crate::lib::handle::Ctx;

/// Jendela konfirmasi setelah peringatan pertama.
const CONFIRM_WINDOW: Duration = Duration::from_secs(60);

/// (jid grup, identitas pengirim) -> waktu peringatan diberikan.
static PENDING: Mutex<Option<HashMap<(String, String), Instant>>> = Mutex::const_new(None);

#[derive(Debug, PartialEq, Eq)]
enum Action {
    /// Belum ada konfirmasi tertunda yang valid: beri peringatan.
    Warn,
    /// Konfirmasi valid: kirim perpisahan lalu keluar.
    Leave,
    /// `confirm` tanpa peringatan sebelumnya / sudah kedaluwarsa.
    ConfirmExpired,
}

/// Logika murni keputusan konfirmasi (diuji unit test).
fn decide(pending: Option<Instant>, now: Instant, confirm_arg: bool) -> Action {
    let valid = pending
        .map(|t| now.duration_since(t) <= CONFIRM_WINDOW)
        .unwrap_or(false);
    match (confirm_arg, valid) {
        (true, true) => Action::Leave,
        (true, false) => Action::ConfirmExpired,
        (false, _) => Action::Warn,
    }
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.m.is_group {
        return ctx
            .reply("❌ Command ini hanya bisa digunakan di grup yang mau ditinggalkan bot!")
            .await;
    }
    if !(ctx.is_admin || ctx.is_owner) {
        return ctx
            .reply("❌ Hanya admin grup atau owner yang bisa menyuruh bot keluar!")
            .await;
    }

    let confirm_arg = matches!(
        ctx.text.trim().to_lowercase().as_str(),
        "confirm" | "konfirmasi" | "ya" | "yes"
    );
    let sender = if ctx.m.sender_number.is_empty() {
        ctx.m.sender.user.to_string()
    } else {
        ctx.m.sender_number.clone()
    };
    let key = (ctx.chat().to_string(), sender);
    let now = Instant::now();

    let action = {
        let mut guard = PENDING.lock().await;
        let map = guard.get_or_insert_with(HashMap::new);
        // Bersihkan entri kedaluwarsa biar map tidak membengkak.
        map.retain(|_, t| now.duration_since(*t) <= CONFIRM_WINDOW);
        let pending = map.get(&key).copied();
        let action = decide(pending, now, confirm_arg);
        match action {
            Action::Warn => {
                map.insert(key.clone(), now);
            }
            Action::Leave | Action::ConfirmExpired => {
                map.remove(&key);
            }
        }
        action
    };

    match action {
        Action::Warn => {
            ctx.reply(format!(
                "⚠️ Yakin mau mengeluarkan bot dari grup ini?\n\
                 Ketik *{p}outgroup confirm* dalam 60 detik untuk konfirmasi.\n\
                 Bot tidak bisa masuk lagi sendiri, harus diundang ulang.",
                p = ctx.used_prefix
            ))
            .await
        }
        Action::ConfirmExpired => {
            ctx.reply(format!(
                "❌ Belum ada konfirmasi tertunda atau sudah lewat 60 detik.\n\
                 Ketik *{p}outgroup* dulu, lalu *{p}outgroup confirm*.",
                p = ctx.used_prefix
            ))
            .await
        }
        Action::Leave => {
            // Perpisahan dulu; kalau gagal terkirim tetap lanjut keluar.
            let _ = ctx
                .reply("👋 Dadah! Bot keluar dari grup ini atas perintah admin/owner. Terima kasih!")
                .await;
            match ctx.client().groups().leave(ctx.chat().clone()).await {
                Ok(()) => Ok(()),
                Err(e) => {
                    ctx.reply(format!("❌ Gagal keluar grup: {e}")).await
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_call_warns() {
        let now = Instant::now();
        assert_eq!(decide(None, now, false), Action::Warn);
        // Ulang tanpa kata confirm tetap peringatan (jendela diperbarui).
        assert_eq!(decide(Some(now), now, false), Action::Warn);
    }

    #[test]
    fn confirm_within_window_leaves() {
        let start = Instant::now();
        let later = start + Duration::from_secs(59);
        assert_eq!(decide(Some(start), later, true), Action::Leave);
        let edge = start + CONFIRM_WINDOW;
        assert_eq!(decide(Some(start), edge, true), Action::Leave);
    }

    #[test]
    fn confirm_without_or_after_window_expires() {
        let start = Instant::now();
        assert_eq!(decide(None, start, true), Action::ConfirmExpired);
        let late = start + Duration::from_secs(61);
        assert_eq!(decide(Some(start), late, true), Action::ConfirmExpired);
    }
}
