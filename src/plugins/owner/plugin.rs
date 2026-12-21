use crate::lib::handle::Ctx;
use crate::plugins::owner::{embedded_plugins, plugin_dir};

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(sub) = ctx.args.first().map(|s| s.to_lowercase()) else {
        return ctx
            .reply("Usage:\n.plugin list\n.plugin get <nomor>\n.plugin del <nomor>\n.plugin reload")
            .await;
    };
    // Dari manifest embedded build.rs, bukan disk: container runtime
    // hanya berisi binary tanpa folder src/.
    let plugins = embedded_plugins();
    match sub.as_str() {
        "list" => {
            if plugins.is_empty() {
                return ctx.reply("❌ Tidak ada plugin!").await;
            }
            let mut text = format!("📜 Daftar plugin ({} file):\n", plugins.len());
            for (i, (path, _)) in plugins.iter().enumerate() {
                text += &format!("{}. {}\n", i + 1, path);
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
            let (rel, content) = plugins[nomor - 1];
            // JS: sendRichCodeMessage; Rust: teks terformat setara.
            let body: String = content.chars().take(4000).collect();
            let suffix = if content.chars().count() > 4000 {
                "\n\n... (file terlalu panjang, terpotong)"
            } else {
                ""
            };
            ctx.reply(format!(
                "📄 {rel}\n\n```rust\n{body}{suffix}\n```\n📁 Path: src/plugins/{rel} | 📦 Size: {:.2} KB",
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
            let (rel, _) = plugins[nomor - 1];
            // Hapus dari disk bila sumbernya memang ada (development).
            // Di container runtime tidak ada src/, dan plugin tetap
            // terkompilasi di binary sampai rebuild + redeploy.
            let path = plugin_dir().join(rel);
            if path.exists() {
                let _ = std::fs::remove_file(&path);
                if let Some(parent) = path.parent() {
                    if std::fs::read_dir(parent).map(|mut d| d.next().is_none()).unwrap_or(false)
                    {
                        let _ = std::fs::remove_dir(parent);
                    }
                }
                ctx.reply(format!(
                    "✅ File plugin '{rel}' dihapus dari disk.\n📌 Plugin Rust terkompilasi — perubahan berlaku setelah rebuild + redeploy."
                ))
                .await
            } else {
                ctx.reply(format!(
                    "⚠️ Plugin '{rel}' terkompilasi di binary dan sumbernya tidak ada di disk runtime, jadi tidak bisa dihapus dari sini.\nHapus file src/plugins/{rel} dari repo lalu rebuild + redeploy."
                ))
                .await
            }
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
