use crate::lib::handle::Ctx;
use crate::plugins::owner::{
    embedded_plugins, find_embedded_plugin, plugin_dir, relative_plugin_path,
};

/// Catatan jujur untuk add/del: plugin Rust terkompilasi ke binary,
/// perubahan runtime tidak aktif tanpa rebuild + redeploy.
const REBUILD_NOTE: &str =
    "📌 Plugin Rust terkompilasi ke binary — perubahan baru aktif setelah rebuild + redeploy.";

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "listplugin" | "listp" | "listplugins" => {
            // Dari manifest embedded build.rs, bukan disk: container
            // runtime hanya berisi binary tanpa folder src/.
            let plugins = embedded_plugins();
            if plugins.is_empty() {
                return ctx.reply("❌ Tidak ada file plugin").await;
            }
            let mut text = format!("📜 *DAFTAR PLUGIN*\n📦 Total: {} file\n\n", plugins.len());
            for (i, (path, _)) in plugins.iter().enumerate() {
                text += &format!("{}. {}\n", i + 1, path);
            }
            ctx.reply(text).await
        }
        "getp" | "gp" | "getplugin" | "getplugins" => {
            let Some(query) = ctx.args.first() else {
                return ctx
                    .reply("❌ Masukkan nama/path plugin!\nContoh: .getp general/ping.rs")
                    .await;
            };
            let Some((rel, content)) = find_embedded_plugin(query) else {
                return ctx.reply(format!("❌ Plugin '{query}' tidak ditemukan!")).await;
            };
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
            let Some((rel, _)) = find_embedded_plugin(query) else {
                return ctx.reply(format!("❌ Plugin '{query}' tidak ditemukan!")).await;
            };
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
                    "✅ File plugin *{rel}* dihapus dari disk.\n{REBUILD_NOTE}"
                ))
                .await
            } else {
                ctx.reply(format!(
                    "⚠️ Plugin *{rel}* terkompilasi di binary dan sumbernya tidak ada di disk runtime, jadi tidak bisa dihapus dari sini.\nHapus file src/plugins/{rel} dari repo lalu rebuild + redeploy."
                ))
                .await
            }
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
            let rel_path = relative_plugin_path(&path);
            if path.exists() || find_embedded_plugin(&rel_path).is_some() {
                return ctx
                    .reply(format!("❌ Plugin '{rel_path}' sudah ada!"))
                    .await;
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(&path, code) {
                Ok(()) => {
                    ctx.reply(format!(
                        "✅ Plugin *{rel_path}* tersimpan ke disk, tapi BELUM aktif.\n📌 Daftarkan di mod.rs lalu rebuild + redeploy agar aktif (binary terkompilasi)."
                    ))
                    .await
                }
                Err(e) => {
                    ctx.reply(format!(
                        "❌ Gagal menyimpan plugin *{rel_path}* ke disk: {e}\n{REBUILD_NOTE}"
                    ))
                    .await
                }
            }
        }
    }
}
