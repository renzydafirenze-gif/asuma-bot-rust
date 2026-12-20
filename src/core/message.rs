//! Porting utilitas src/core/message.js yang dipakai plugin.

/// runtime() versi Inggris di info.js.
pub fn runtime_en(seconds: u64) -> String {
    let d = seconds / 86400;
    let h = (seconds % 86400) / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    let mut out = String::new();
    if d > 0 {
        out += &format!("{d} day{}, ", if d == 1 { "" } else { "s" });
    }
    if h > 0 {
        out += &format!("{h} hour{}, ", if h == 1 { "" } else { "s" });
    }
    if m > 0 {
        out += &format!("{m} minute{}, ", if m == 1 { "" } else { "s" });
    }
    if s > 0 {
        out += &format!("{s} second{}", if s == 1 { "" } else { "s" });
    }
    out.trim_end_matches(", ").to_string()
}

/// runtime ringkas status.js: "1d 2h 3m 4s".
pub fn runtime_short(seconds: u64) -> String {
    let d = seconds / 86400;
    let h = (seconds % 86400) / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    let mut out = String::new();
    if d > 0 {
        out += &format!("{d}d ");
    }
    if h > 0 {
        out += &format!("{h}h ");
    }
    if m > 0 {
        out += &format!("{m}m ");
    }
    out += &format!("{s}s");
    out
}

pub fn clock_string(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

pub fn bytes_to_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut i = 0;
    while size >= 1024.0 && i < UNITS.len() - 1 {
        size /= 1024.0;
        i += 1;
    }
    format!("{size:.2} {}", UNITS[i])
}

/// parseMention: @<5-16 digit> -> daftar JID.
pub fn parse_mention(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let len = end - start;
            if (5..=16).contains(&len) {
                out.push(format!("{}@s.whatsapp.net", &text[start..end]));
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// RSS proses saat ini (MB), pengganti process.memoryUsage().rss.
pub fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("RssAnon:"))
                .or_else(|| s.lines().find(|l| l.starts_with("VmRSS:")))
                .and_then(|l| l.split_whitespace().nth(1).map(|v| v.to_string()))
        })
        .and_then(|v| v.parse::<f64>().ok())
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

pub fn total_ram_gb() -> f64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1).map(|v| v.to_string()))
        })
        .and_then(|v| v.parse::<f64>().ok())
        .map(|kb| kb / 1024.0 / 1024.0)
        .unwrap_or(0.0)
}

pub fn cpu_model() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split(':').nth(1).map(|v| v.trim().to_string()))
        })
        .unwrap_or_else(|| "Unknown".into())
}

pub fn os_type_release() -> (String, String) {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    ("Linux".into(), release)
}
