use std::path::{Path, PathBuf};

use crate::lib::handle::Ctx;
use crate::plugins::owner::{list_plugin_files, plugin_dir, relative_plugin_path};

fn find_plugin(query: &str) -> Option<PathBuf> {
    let direct = plugin_dir().join(query);
    if direct.exists() {
        return Some(direct);
    }
    list_plugin_files().into_iter().find(|p| {
        relative_plugin_path(p) == query
            || p.file_name().map(|n| n.to_string_lossy() == query).unwrap_or(false)
            || p.file_stem().map(|n| n.to_string_lossy() == query).unwrap_or(false)
    })
}

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "listplugin" | "listp" | "listplugins" => {
            let plugins = list_plugin_files();
            if plugins.is_empty() {
                return ctx.reply("❌ Tidak ada file plugin").await;
            }
            let mut text = format!("📜 *DAFTAR PLUGIN*\n📦 Total: {} file\n\n", plugins.len());
            for (i, p) in plugins.iter().enumerate() {
                text += &format!("{}. {}\n", i + 1, relative_plugin_path(p));
            }
            ctx.reply(text).await
        }
        "getp" | "gp" | "getplugin" | "getplugins" => {
            let Some(query) = ctx.args.first() else {
                return ctx
                    .reply("❌ Masukkan nama/path plugin!\nContoh: .getp general/ping.rs")
                    .await;
            };
            let Some(path) = find_plugin(query) else {
                return ctx.reply(format!("❌ Plugin '{query}' tidak ditemukan!")).await;
            };
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            let rel = relative_plugin_path(&path);
            let body: String = content.chars().take(4000).collect();
            let suffix = if content.chars().count() > 4000 {
                "\n\n... (file terlalu panjang, terpotong)"
            } else {
                ""
            };
            ctx.reply(format!("📄 Isi plugin '{rel}':\n\n{body}{suffix}"))
                .await
        }
        "delp" | "dp" | "delplugin" | "delplugins" => {
            let Some(query) = ctx.args.first() else {
                return ctx
                    .reply("❌ Masukkan nama/path plugin!\nContoh: .delp general/ping.rs")
                    .await;
            };
            let Some(path) = find_plugin(query) else {
                return ctx.reply(format!("❌ Plugin '{query}' tidak ditemukan!")).await;
            };
            let rel = relative_plugin_path(&path);
            let _ = std::fs::remove_file(&path);
            if let Some(parent) = path.parent() {
                if std::fs::read_dir(parent).map(|mut d| d.next().is_none()).unwrap_or(false) {
                    let _ = std::fs::remove_dir(parent);
                }
            }
            ctx.reply(format!("✅ Plugin *{rel}* berhasil dihapus!")).await
        }
        _ => {
            // addp/addplugin/saveplugin/svp/sp: reply pesan berisi kode.
            let Some(rel) = ctx.args.first() else {
                return ctx
                    .reply("❌ Masukkan path plugin!\nContoh: .addp general/halo.rs (sambil reply kode)")
                    .await;
            };
            if rel.contains("..") {
                return ctx.reply("❌ Path tidak valid!").await;
            }
            let code = ctx
                .m
                .quoted
                .as_ref()
                .map(|q| q.text.clone())
                .filter(|t| !t.is_empty());
            let Some(code) = code else {
                return ctx
                    .reply("❌ Reply pesan yang berisi kode plugin-nya!")
                    .await;
            };
            let mut path = plugin_dir().join(rel);
            if path.extension().is_none() {
                path.set_extension("rs");
            }
            if path.exists() {
                return ctx
                    .reply(format!("❌ Plugin '{}' sudah ada!", relative_plugin_path(&path)))
                    .await;
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&path, code)?;
            ctx.reply(format!(
                "✅ Berhasil menambah plugin *{}*\n📌 Plugin Rust perlu didaftarkan di mod.rs + rebuild agar aktif.",
                relative_plugin_path(&path)
            ))
            .await
        }
    }
}

#[allow(dead_code)]
fn _unused(_: &Path) {}
