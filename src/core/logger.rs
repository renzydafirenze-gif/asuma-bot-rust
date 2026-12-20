//! Porting src/core/logger.js (box log per pesan, tanpa warna ANSI).

pub fn log_box(title: &str, items: &[String]) {
    let width = 58usize;
    println!("╭{}╮", "─".repeat(width));
    println!("│ {:<width$}│", title, width = width - 1);
    for item in items {
        for line in item.lines() {
            let truncated: String = line.chars().take(width - 2).collect();
            println!("│ {:<width$}│", truncated, width = width - 1);
        }
    }
    println!("╰{}╯", "─".repeat(width));
}

pub fn info(msg: &str) {
    println!("[INFO] {msg}");
}

pub fn error(msg: &str, err: &dyn std::fmt::Display) {
    eprintln!("[ERROR] {msg}: {err}");
}
