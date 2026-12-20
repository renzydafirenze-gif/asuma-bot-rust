//! Eval owner Asuma.js: `=>`, `>`, `$`.
//! `$` (shell) diporting setara. `>`/`=>` adalah eval JavaScript — tidak ada
//! padanan di Rust; dibalas penjelasan, bukan pura-pura jalan.

use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx, raw: &str) -> anyhow::Result<()> {
    if let Some(cmd) = raw.strip_prefix('$') {
        let cmd = cmd.trim();
        if cmd.is_empty() {
            return Ok(());
        }
        let output = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .output()
            .await;
        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                if !stdout.trim().is_empty() {
                    ctx.reply(format!("📤 stdout:\n{}", truncate(&stdout))).await?;
                } else if !stderr.trim().is_empty() {
                    ctx.reply(format!("⚠️ stderr:\n{}", truncate(&stderr))).await?;
                } else {
                    ctx.reply("✅ Command executed (no output)").await?;
                }
            }
            Err(e) => {
                ctx.reply(format!("❌ Error:\n{e}")).await?;
            }
        }
        return Ok(());
    }
    // > dan =>
    ctx.reply(
        "❌ Eval JavaScript (> / =>) tidak tersedia di versi Rust.\nGunakan $ untuk perintah shell.",
    )
    .await
}

fn truncate(s: &str) -> String {
    if s.chars().count() > 4000 {
        format!("{}... (truncated)", s.chars().take(4000).collect::<String>())
    } else {
        s.to_string()
    }
}
