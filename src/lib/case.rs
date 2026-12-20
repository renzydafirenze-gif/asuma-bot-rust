//! Porting src/lib/case.js: CRUD blok `case "nama": { ... }` di Asuma.js
//! (file referensi). Di Rust case-handler tidak dieksekusi; ini murni
//! pengelolaan teks seperti aslinya untuk perintah case-manager.

use std::path::PathBuf;

fn case_file() -> PathBuf {
    // Di JS path dari cwd: Asuma.js. Di Rust: referensi/Asuma.js.
    let p = PathBuf::from("referensi/Asuma.js");
    if p.exists() {
        p
    } else {
        PathBuf::from("Asuma.js")
    }
}

fn read() -> anyhow::Result<String> {
    Ok(std::fs::read_to_string(case_file())?)
}

fn extract_block(content: &str, name: &str) -> Option<(usize, usize, String)> {
    for quote in ['"', '\''] {
        let needle = format!("case {quote}{name}{quote}");
        if let Some(start) = content.find(&needle) {
            let brace = content[start..].find('{')? + start;
            let mut depth = 0i32;
            for (i, c) in content[brace..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            let end = brace + i + 1;
                            return Some((start, end, content[start..end].to_string()));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

pub fn get(name: &str) -> anyhow::Result<Option<String>> {
    let content = read()?;
    Ok(extract_block(&content, name).map(|(_, _, block)| block))
}

pub fn list() -> anyhow::Result<Vec<String>> {
    let content = read()?;
    let mut names = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("case ") {
            let rest = rest.trim_start();
            if let Some(q) = rest.chars().next() {
                if q == '"' || q == '\'' {
                    if let Some(end) = rest[1..].find(q) {
                        names.push(rest[1..1 + end].to_string());
                    }
                }
            }
        }
    }
    Ok(names)
}

pub fn add(code: &str) -> anyhow::Result<()> {
    if !code.contains("case") || !code.contains('{') || !code.contains("break") {
        anyhow::bail!("Kode case tidak valid (harus mengandung case, {{ }}, dan break)");
    }
    let name = code
        .split("case")
        .nth(1)
        .and_then(|s| {
            let s = s.trim_start();
            let q = s.chars().next()?;
            let end = s[1..].find(q)?;
            Some(s[1..1 + end].to_string())
        })
        .ok_or_else(|| anyhow::anyhow!("Nama case tidak ditemukan"))?;
    let content = read()?;
    if extract_block(&content, &name).is_some() {
        anyhow::bail!("Case \"{name}\" sudah ada");
    }
    let marker = "// [END CASES]";
    let Some(pos) = content.find(marker) else {
        anyhow::bail!("Marker // [END CASES] tidak ditemukan di Asuma.js");
    };
    let new_content = format!(
        "{}\n{}\n{}",
        &content[..pos],
        code.trim(),
        &content[pos..]
    );
    std::fs::write(case_file(), new_content)?;
    Ok(())
}

pub fn delete(name: &str) -> anyhow::Result<bool> {
    let content = read()?;
    let Some((start, end, _)) = extract_block(&content, name) else {
        return Ok(false);
    };
    let new_content = format!("{}{}", &content[..start], &content[end..]);
    std::fs::write(case_file(), new_content)?;
    Ok(true)
}
