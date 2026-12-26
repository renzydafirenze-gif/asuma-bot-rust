use crate::auth::sqlite;
use crate::lib::handle::Ctx;
use crate::lib::setup;
use whatsapp_rust::Jid;

/// Tujuan pengiriman backup: DM owner, bukan chat asal
/// (backup berisi session/database; jangan bocor ke grup).
fn dest(ctx: &Ctx) -> Jid {
    if !ctx.m.is_group {
        return ctx.chat().clone();
    }
    let mut numbers = ctx.state.config.owner.clone();
    numbers.extend(sqlite::owner_numbers(&ctx.state.config.database_dir));
    for n in numbers {
        if let Ok(jid) = format!("{n}@s.whatsapp.net").parse::<Jid>() {
            return jid;
        }
    }
    ctx.m.sender.clone()
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.is_owner {
        return ctx.reply("kamu bukan creator").await;
    }
    let sub = ctx.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
    match sub.as_str() {
        "all" => {
            ctx.reply("📦 Sedang mengumpulkan semua file untuk backup...")
                .await?;
            let date = chrono::Local::now().format("%Y-%m-%d").to_string();
            let file_name = format!("Backup_{date}.zip");
            let tmp = std::env::temp_dir().join(&file_name);
            let status = tokio::process::Command::new("zip")
                .args([
                    "-r",
                    "-q",
                    tmp.to_string_lossy().as_ref(),
                    ".",
                    "-x",
                    "target/*",
                    "node_modules/*",
                    "package-lock.json",
                    "yarn.lock",
                    "jadibot/*",
                    "temp/*",
                    "tmp/*",
                ])
                .status()
                .await;
            match status {
                Ok(s) if s.success() => {
                    let bytes = std::fs::read(&tmp).unwrap_or_default();
                    let _ = std::fs::remove_file(&tmp);
                    setup::send_document(
                        ctx.client(),
                        &dest(ctx),
                        bytes,
                        &file_name,
                        "application/zip",
                        None,
                    )
                    .await?;
                    ctx.reply("✅ Backup selesai, file berhasil dikirim ke owner.")
                        .await
                }
                _ => {
                    ctx.reply("⚠️ Terjadi kesalahan saat proses backup.")
                        .await
                }
            }
        }
        "session" => {
            let path = crate::auth::sqlite::session_db_path(
                &ctx.state.config.session_dir,
                "asuma_session",
            );
            match std::fs::read(&path) {
                Ok(bytes) => {
                    setup::send_document(
                        ctx.client(),
                        &dest(ctx),
                        bytes,
                        "session_asuma_session.db",
                        "application/octet-stream",
                        None,
                    )
                    .await
                }
                Err(_) => ctx.reply("⚠️ File sesi tidak ditemukan.").await,
            }
        }
        "database" => {
            let mut sent = false;
            for file in ["owner.json", "premium.json"] {
                let path = std::path::Path::new(&ctx.state.config.database_dir).join(file);
                if let Ok(bytes) = std::fs::read(&path) {
                    setup::send_document(
                        ctx.client(),
                        &dest(ctx),
                        bytes,
                        file,
                        "application/json",
                        None,
                    )
                    .await?;
                    sent = true;
                }
            }
            if sent {
                Ok(())
            } else {
                ctx.reply("⚠️ Database tidak ditemukan.").await
            }
        }
        "auto" => {
            // Di JS cabang ini rusak (variabel tidak terdefinisi).
            ctx.reply("⚠️ Backup auto belum tersedia.").await
        }
        _ => {
            ctx.reply(
                "📦 *BACKUP*\n\n\
                 📍 .backup all - Backup semua file\n\
                 📍 .backup auto - Backup otomatis\n\
                 📍 .backup session - Backup sesi\n\
                 📍 .backup database - Backup database\n\n\
                 © Powered by Asuma",
            )
            .await
        }
    }
}
