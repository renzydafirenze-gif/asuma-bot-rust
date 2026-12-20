use crate::lib::handle::Ctx;
use crate::plugins::owner::{list_plugin_files, relative_plugin_path};

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(sub) = ctx.args.first().map(|s| s.to_lowercase()) else {
        return ctx
            .reply("Usage:\n.plugin list\n.plugin get <nomor>\n.plugin del <nomor>\n.plugin reload")
            .await;
    };
    let plugins = list_plugin_files();
    match sub.as_str() {
        "list" => {
            if plugins.is_empty() {
                return ctx.reply("❌ Tidak ada plugin!").await;
            }
            let mut text = "📜 Daftar plugin:\n".to_string();
            for (i, p) in plugins.iter().enumerate() {
                text += &format!("{}. {}\n", i + 1, relative_plugin_path(p));
            }
            ctx.reply(text).await
        }
        "get" => {
            let Some(num_str) = ctx.args.get(1) else {
                return ctx.reply("Usage: .plugin get <nomor>").await;
            };
            let nomor: usize = num_str.trim().parse().unwrap_or(0);
            if nomor < 1 || nomor > plugins.len() {
                return ctx
                    .reply(format!(
                        "❌ Nomor tidak valid! Masukkan angka 1-{}",
                        plugins.len()
                    ))
                    .await;
            }
            let selected = &plugins[nomor - 1];
            let Ok(content) = std::fs::read_to_string(selected) else {
                return ctx.reply("❌ File plugin tidak ditemukan!").await;
            };
            let rel = relative_plugin_path(selected);
            // JS: sendRichCodeMessage; Rust: teks terformat setara.
            let body: String = content.chars().take(4000).collect();
            let suffix = if content.chars().count() > 4000 {
                "\n\n... (file terlalu panjang, terpotong)"
            } else {
                ""
            };
            ctx.reply(format!(
                "📄 {rel}\n\n```rust\n{body}{suffix}\n```\n📁 Path: {} | 📦 Size: {:.2} KB",
                selected.display(),
                content.len() as f64 / 1024.0
            ))
            .await
        }
        "del" => {
            let Some(num_str) = ctx.args.get(1) else {
                return ctx.reply("Usage: .plugin del <nomor>").await;
            };
            let nomor: usize = num_str.trim().parse().unwrap_or(0);
            if nomor < 1 || nomor > plugins.len() {
                return ctx.reply("❌ Nomor plugin tidak valid!").await;
            }
            let selected = plugins[nomor - 1].clone();
            let rel = relative_plugin_path(&selected);
            let _ = std::fs::remove_file(&selected);
            if let Some(parent) = selected.parent() {
                if std::fs::read_dir(parent).map(|mut d| d.next().is_none()).unwrap_or(false) {
                    let _ = std::fs::remove_dir(parent);
                }
            }
            ctx.reply(format!("✅ Plugin '{rel}' berhasil dihapus!")).await
        }
        "reload" => {
            // Plugin Rust terkompilasi; tidak ada cache runtime untuk dibersihkan.
            ctx.reply("✅ Plugin cache berhasil di-reload!\n📌 Plugin Rust terkompilasi — perubahan file plugin berlaku setelah rebuild + restart.")
                .await
        }
        _ => ctx
            .reply("Unknown action. Commands: list, get, del, reload")
            .await,
    }
}
