use crate::lib::case;
use crate::lib::handle::Ctx;
use crate::lib::setup;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    match ctx.command.as_str() {
        "getcase" => {
            let Some(name) = ctx.args.first() else {
                return ctx.reply("❌ Masukkan nama case!\nContoh: .getcase menu").await;
            };
            match case::get(name) {
                Ok(Some(block)) => {
                    ctx.reply(format!(
                        "📋 Case: {name}\n\n```javascript\n{block}\n```\n📦 Dari Asuma Case System"
                    ))
                    .await
                }
                Ok(None) => ctx.reply(format!("❌ Case \"{name}\" tidak ditemukan!")).await,
                Err(e) => ctx.reply(format!("❌ {e}")).await,
            }
        }
        "addcase" => {
            if ctx.text.trim().is_empty() {
                return ctx.reply("❌ Masukkan kode case-nya!").await;
            }
            match case::add(&ctx.text) {
                Ok(()) => ctx.reply("✅ Case berhasil ditambahkan!").await,
                Err(e) => ctx.reply(format!("❌ {e}")).await,
            }
        }
        "delcase" => {
            let Some(name) = ctx.args.first() else {
                return ctx.reply("❌ Masukkan nama case!").await;
            };
            match case::delete(name) {
                Ok(true) => ctx.reply(format!("✅ Case \"{name}\" berhasil dihapus!")).await,
                Ok(false) => ctx.reply(format!("❌ Case \"{name}\" tidak ditemukan!")).await,
                Err(e) => ctx.reply(format!("❌ {e}")).await,
            }
        }
        "listcase" => match case::list() {
            Ok(names) if !names.is_empty() => {
                ctx.reply(format!("📜 List Case:\n\n{}", names.join("\n"))).await
            }
            _ => ctx.reply("📜 Tidak ada case yang tersimpan.").await,
        },
        "case2plugin" => {
            let code = if !ctx.text.trim().is_empty() {
                ctx.text.clone()
            } else {
                ctx.m.quoted.as_ref().map(|q| q.text.clone()).unwrap_or_default()
            };
            if code.trim().is_empty() {
                return ctx
                    .reply("❌ Kirim kode case atau reply pesan yang berisi case!")
                    .await;
            }
            let cmd_name = code
                .split("case")
                .nth(1)
                .and_then(|s| {
                    let s = s.trim_start();
                    let q = s.chars().next()?;
                    let end = s[1..].find(q)?;
                    Some(s[1..1 + end].to_string())
                })
                .unwrap_or_else(|| "command".into());
            let body = code
                .split('{')
                .nth(1)
                .map(|s| s.rsplit("break").next().unwrap_or(s).trim().to_string())
                .unwrap_or_default();
            let plugin = format!(
                "const handler = async (m, {{ reply }}) => {{\n{body}\n}};\n\nhandler.command = [\"{cmd_name}\"];\nhandler.owner = false;\n\nexport default handler;"
            );
            ctx.reply(format!(
                "🔄 CASE → ESM PLUGIN\n\n```javascript\n{plugin}\n```"
            ))
            .await
        }
        "cjs2esm" => {
            let code = if !ctx.text.trim().is_empty() {
                ctx.text.clone()
            } else {
                ctx.m.quoted.as_ref().map(|q| q.text.clone()).unwrap_or_default()
            };
            if code.trim().is_empty() {
                return ctx.reply("❌ Kirim kode CJS-nya!").await;
            }
            ctx.reply(format!(
                "🔄 CJS → ESM CONVERTED\n\n```javascript\n{}\n```",
                cjs_to_esm(&code)
            ))
            .await
        }
        "esm2cjs" => {
            let code = if !ctx.text.trim().is_empty() {
                ctx.text.clone()
            } else {
                ctx.m.quoted.as_ref().map(|q| q.text.clone()).unwrap_or_default()
            };
            if code.trim().is_empty() {
                return ctx.reply("❌ Kirim kode ESM-nya!").await;
            }
            setup::send_document(
                ctx.client(),
                ctx.chat(),
                esm_to_cjs(&code).into_bytes(),
                "converted.cjs",
                "text/javascript",
                None,
            )
            .await
        }
        _ => Ok(()),
    }
}

fn cjs_to_esm(code: &str) -> String {
    let mut out = String::new();
    for line in code.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("const ") {
            if let Some((name, rhs)) = rest.split_once('=') {
                let rhs = rhs.trim().trim_end_matches(';');
                if let Some(inner) = rhs
                    .strip_prefix("require(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    out += &format!("import {} from {};\n", name.trim(), inner.trim());
                    continue;
                }
            }
        }
        if let Some(rest) = trimmed.strip_prefix("module.exports =") {
            out += &format!("export default{}\n", rest);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("exports.") {
            out += &format!("export const {rest}\n");
            continue;
        }
        out += line;
        out += "\n";
    }
    out
}

fn esm_to_cjs(code: &str) -> String {
    let mut out = String::new();
    for line in code.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("import ") {
            if let Some((name, from)) = rest.split_once(" from ") {
                out += &format!(
                    "const {} = require({});\n",
                    name.trim(),
                    from.trim().trim_end_matches(';')
                );
                continue;
            }
        }
        if let Some(rest) = trimmed.strip_prefix("export default") {
            out += &format!("module.exports ={rest}\n");
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("export const ") {
            out += &format!("exports.{rest}\n");
            continue;
        }
        out += line;
        out += "\n";
    }
    out
}
