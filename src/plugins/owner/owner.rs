use std::time::Duration;

use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "restart" => {
            ctx.reply("🔄 Restarting bot...").await?;
            tokio::spawn(async {
                tokio::time::sleep(Duration::from_secs(2)).await;
                std::process::exit(0);
            });
            Ok(())
        }
        "setpref" => {
            if ctx.text.trim().is_empty() {
                return ctx
                    .reply("❌ Masukkan prefix baru!\nContoh: .setpref !")
                    .await;
            }
            let new_prefix = ctx.text.split(' ').next().unwrap_or(".").to_string();
            // JS menulis ulang config.js; Rust menulis config.toml.
            let result = (|| -> anyhow::Result<()> {
                let content = std::fs::read_to_string("config.toml").unwrap_or_default();
                let line = format!("prefa = [\"{new_prefix}\"]");
                let new_content = if content.lines().any(|l| l.trim_start().starts_with("prefa")) {
                    content
                        .lines()
                        .map(|l| {
                            if l.trim_start().starts_with("prefa") {
                                line.as_str()
                            } else {
                                l
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    format!("{line}\n{content}")
                };
                std::fs::write("config.toml", new_content)?;
                Ok(())
            })();
            match result {
                Ok(()) => {
                    ctx.reply(format!(
                        "✅ Prefix berhasil diubah ke: {new_prefix}\n📌 Restart bot agar perubahan berlaku."
                    ))
                    .await
                }
                Err(e) => ctx.reply(format!("❌ Gagal mengubah prefix: {e}")).await,
            }
        }
        "bc" | "broadcast" => {
            if ctx.text.trim().is_empty() {
                return ctx.reply("❌ Teks broadcast-nya mana?").await;
            }
            ctx.reply("📢 Mengirim broadcast ke semua grup...").await?;
            let groups = ctx.client().groups().list_participating().await;
            match groups {
                Ok(groups) => {
                    let mut success = 0;
                    let mut failed = 0;
                    for group in &groups {
                        let text = format!(
                            "📢 *BROADCAST FROM OWNER*\n\n{}\n\n_⚠️ This is an automated broadcast message_",
                            ctx.text
                        );
                        match setup::send_text(ctx.client(), &group.id, &text).await {
                            Ok(()) => success += 1,
                            Err(_) => failed += 1,
                        }
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                    ctx.reply(format!(
                        "✅ Broadcast selesai!\n📨 Terkirim: {success} grup\n❌ Gagal: {failed} grup"
                    ))
                    .await
                }
                Err(e) => ctx.reply(format!("❌ Gagal broadcast: {e}")).await,
            }
        }
        _ => Ok(()),
    }
}
