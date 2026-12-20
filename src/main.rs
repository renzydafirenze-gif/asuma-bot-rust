//! Asuma Bot — porting Rust dari asuma-labs/asuma (MIT).
//! Entry setara index.js: koneksi WhatsApp, pairing, reconnect,
//! watchdog RAM, handler pesan.

mod auth;
mod clone;
mod config;
mod core;
mod lib;
mod plugins;
mod state;

use std::io::Write;
use std::time::Duration;

use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;

use config::Config;
use state::AppState;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    plugins::main::menu::init_uptime();
    // ureq/rustls butuh CryptoProvider terpasang.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut cfg = Config::load();
    // Argumen CLI: --phone <nomor> untuk pairing code.
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--phone" || a == "-p") {
        if let Some(number) = args.get(pos + 1) {
            cfg.pairing_number = number.chars().filter(|c| c.is_ascii_digit()).collect();
        }
    }
    auth::sqlite::ensure_dirs(&cfg.session_dir, &cfg.database_dir);
    let state = AppState::new(cfg.clone());

    // Watchdog RAM index.js: RSS >= 1800 MB -> exit(1) untuk supervisor.
    tokio::spawn(async {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if core::message::rss_mb() >= 1800.0 {
                eprintln!("RAM melebihi 1800 MB, restart...");
                std::process::exit(1);
            }
        }
    });

    let db_path = auth::sqlite::session_db_path(&cfg.session_dir, "asuma_session");
    let session_exists = db_path.exists();
    let store = SqliteStore::open(db_path.to_string_lossy().as_ref()).await?;

    let state_msg = state.clone();
    let state_group = state.clone();
    let mut builder = Bot::builder()
        .with_backend(store)
        .on_event_for(&[EventKind::GroupUpdate], move |event, client| {
            let state = state_group.clone();
            async move {
                plugins::group::guard::handle_group_event(state.clone(), event.clone(), client.clone()).await;
                plugins::group::kudeta::handle_group_event(state, event, client).await;
            }
        })
        .on_qr_code(|code, _timeout| async move {
            println!("QR Code diterima, silakan scan:\n{code}");
        })
        .on_pair_code(|code, _timeout| async move {
            println!("Kode pairing: {code}");
        })
        .on_pair_code_error(|err, _client| async move {
            eprintln!("❌ Gagal meminta kode pairing: {err:?}");
        })
        .on_connected(|_client| async {
            println!("✅ Bot terhubung!");
        })
        .on_logged_out(|_info| async {
            eprintln!("❌ Bot logged out! Hapus folder sesi dan restart.");
            std::process::exit(1);
        })
        .on_message(move |ctx| {
            let state = state_msg.clone();
            async move {
                lib::handle::handle_message(state, ctx).await;
            }
        });

    if !cfg.pairing_number.is_empty() {
        builder = builder.with_pair_code(PairCodeOptions {
            phone_number: cfg.pairing_number.clone(),
            ..Default::default()
        });
    } else if !session_exists {
        // Setara prompt terminal index.js saat belum terdaftar.
        print!("Masukkan nomor WhatsApp bot (kosong = QR):\nNomor: ");
        let _ = std::io::stdout().flush();
        let mut input = String::new();
        if std::io::stdin().read_line(&mut input).is_ok() {
            let number: String = input.chars().filter(|c| c.is_ascii_digit()).collect();
            if !number.is_empty() {
                builder = builder.with_pair_code(PairCodeOptions {
                    phone_number: number,
                            ..Default::default()
                });
            }
        }
    }

    let bot = builder.build().await?;
    println!("🤖 {} v{} (Rust) berjalan...", cfg.name, cfg.version);
    bot.run().await;
    Ok(())
}
