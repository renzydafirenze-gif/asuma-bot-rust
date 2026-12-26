//! Porting src/clone/manager.js: registry clone, spawn/stop/list,
//! restart otomatis maks 5x cooldown 10 detik.

use std::time::Duration;

use crate::clone::worker::{run_clone, CloneEvent};
use crate::lib::handle::Ctx;
use crate::lib::setup;
use crate::state::AppState;

fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

pub async fn jadibot(ctx: &Ctx, raw_number: &str) -> anyhow::Result<()> {
    let number = digits(raw_number);
    // Hanya boleh pairing nomor sendiri (owner bebas) agar tidak
    // dipakai spam pairing / mengambil alih nomor orang.
    if number.len() < 9 {
        return ctx.reply("❌ Nomor tidak valid.").await;
    }
    if !ctx.is_owner && number != digits(&ctx.m.sender_number) {
        return ctx
            .reply("❌ Hanya bisa jadibot dengan nomor kamu sendiri.")
            .await;
    }
    // Reservasi atomik: placeholder di bawah lock yang sama
    // dengan cek, biar dua .jadibot konkuren tidak lolos dua-duanya.
    let already = {
        let mut clones = ctx.state.clones.lock().unwrap();
        if clones.contains_key(&number) {
            true
        } else {
            clones.insert(number.clone(), tokio::spawn(async {}));
            false
        }
    };
    if already {
        return ctx
            .reply(format!("⚠️ Bot clone untuk {number} sudah aktif!"))
            .await;
    }
    ctx.reply(format!("🔄 Membuat bot clone untuk {number}..."))
        .await?;
    spawn_clone(ctx.state.clone(), number, Some(ctx), 0);
    Ok(())
}

fn spawn_clone(state: AppState, number: String, ctx: Option<&Ctx>, restart_count: u32) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<CloneEvent>();
    // Kanal notifikasi ke chat peminta (IPC manager.js).
    if let Some(ctx) = ctx {
        let client = ctx.m.client.clone();
        let chat = ctx.m.chat.clone();
        let number_notify = number.clone();
        tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                let text = match event {
                    CloneEvent::Connected => {
                        Some(format!("✅ Bot clone {number_notify} berhasil terhubung!"))
                    }
                    CloneEvent::PairingCode(code) => Some(format!(
                        "🔑 Kode pairing untuk {number_notify}:\n*{code}*\n\nMasukkan kode ini di WhatsApp → Perangkat Tertaut → Tautkan dengan nomor telepon"
                    )),
                    CloneEvent::PairingFailed(msg) => {
                        Some(format!("❌ Gagal mendapatkan kode pairing: {msg}"))
                    }
                    CloneEvent::Disconnected => None,
                };
                if let Some(text) = text {
                    let _ = setup::send_text(&client, &chat, &text).await;
                }
            }
        });
    } else {
        tokio::spawn(async move { while rx.recv().await.is_some() {} });
    }

    let state_task = state.clone();
    let number_task = number.clone();
    let handle = tokio::spawn(async move {
        run_clone(state_task.clone(), number_task.clone(), tx).await;
        // Worker berhenti: restart maks 5x (manager.js), kecuali dihentikan manual
        // (registry sudah tidak memuat nomor ini).
        let still_registered = state_task
            .clones
            .lock()
            .unwrap()
            .contains_key(&number_task);
        if still_registered && restart_count < 5 {
            tokio::time::sleep(Duration::from_secs(10)).await;
            spawn_clone(state_task, number_task, None, restart_count + 1);
        } else {
            state_task.clones.lock().unwrap().remove(&number_task);
        }
    });
    state.clones.lock().unwrap().insert(number, handle);
}

pub async fn stopjadibot(ctx: &Ctx, raw_number: &str) -> anyhow::Result<()> {
    let number = digits(raw_number);
    if !ctx.is_owner && number != digits(&ctx.m.sender_number) {
        return ctx
            .reply("❌ Hanya bisa menghentikan jadibot nomor kamu sendiri.")
            .await;
    }
    let handle = ctx.state.clones.lock().unwrap().remove(&number);
    match handle {
        Some(h) => {
            h.abort();
            ctx.reply(format!("✅ Bot clone {number} berhasil dihentikan!"))
                .await
        }
        None => {
            ctx.reply(format!("⚠️ Bot clone untuk {number} tidak ditemukan!"))
                .await
        }
    }
}

pub async fn listjadibot(ctx: &Ctx) -> anyhow::Result<()> {
    let numbers: Vec<String> = {
        let all: Vec<String> = ctx.state.clones.lock().unwrap().keys().cloned().collect();
        if ctx.is_owner {
            all
        } else {
            // Non-owner hanya melihat clone miliknya sendiri.
            all.into_iter()
                .filter(|n| *n == digits(&ctx.m.sender_number))
                .collect()
        }
    };
    if numbers.is_empty() {
        return ctx.reply("📋 Tidak ada bot clone yang aktif.").await;
    }
    let mut text = format!("📋 *DAFTAR CLONE BOT*\nTotal: {}\n\n", numbers.len());
    for (i, n) in numbers.iter().enumerate() {
        text += &format!("{}. {} 🟢 Online\n", i + 1, n);
    }
    text += "\nGunakan .stopjadibot <nomor> untuk menghentikan.";
    ctx.reply(text).await
}
