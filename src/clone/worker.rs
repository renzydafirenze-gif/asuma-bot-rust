//! Porting src/clone/worker.js: satu bot clone per nomor, sesi SQLite
//! terpisah, handler yang sama dengan bot utama.
//! Di Rust clone adalah task tokio, bukan proses anak.

use std::sync::Arc;

use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;

use crate::auth::sqlite;
use crate::lib::handle;
use crate::state::AppState;

pub enum CloneEvent {
    PairingCode(String),
    Connected,
    PairingFailed(String),
    Disconnected,
}

pub async fn run_clone(
    state: AppState,
    number: String,
    notify: tokio::sync::mpsc::UnboundedSender<CloneEvent>,
) {
    let session_id = format!("clone_{number}");
    let db_path = sqlite::session_db_path(&state.config.session_dir, &session_id);
    let store = match SqliteStore::open(db_path.to_string_lossy().as_ref()).await {
        Ok(s) => s,
        Err(e) => {
            let _ = notify.send(CloneEvent::PairingFailed(e.to_string()));
            return;
        }
    };
    let notify_pair = notify.clone();
    let notify_conn = notify.clone();
    let state_msg = state.as_clone();
    let bot = Bot::builder()
        .with_backend(store)
        .with_pair_code(PairCodeOptions {
            phone_number: number.clone(),
            ..Default::default()
        })
        .on_pair_code(move |code, _timeout| {
            let notify = notify_pair.clone();
            async move {
                // Format per 4 karakter dipisah '-' seperti worker.js.
                let formatted = code
                    .chars()
                    .collect::<Vec<_>>()
                    .chunks(4)
                    .map(|c| c.iter().collect::<String>())
                    .collect::<Vec<_>>()
                    .join("-");
                let _ = notify.send(CloneEvent::PairingCode(formatted));
            }
        })
        .on_connected(move |_client| {
            let notify = notify_conn.clone();
            async move {
                let _ = notify.send(CloneEvent::Connected);
            }
        })
        .on_message(move |ctx| {
            let state = state_msg.clone();
            async move {
                handle::handle_message(state, ctx).await;
            }
        })
        .build()
        .await;
    match bot {
        Ok(bot) => {
            bot.run().await;
            let _ = notify.send(CloneEvent::Disconnected);
        }
        Err(e) => {
            let _ = notify.send(CloneEvent::PairingFailed(e.to_string()));
        }
    }
    let _ = Arc::new(());
}
