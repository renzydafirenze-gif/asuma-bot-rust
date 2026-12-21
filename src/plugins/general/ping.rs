//! .ping gaya screenshot Renzy: kirim "🏓 *PONG!*" dulu, lalu edit
//! pesan itu jadi statistik lengkap (latency, CPU, RAM, disk, uptime).
//! Semua angka dibaca dari /proc + df saat itu juga, bukan karangan.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use whatsapp_rust::prelude::MessageBuilderExt;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::core::message;
use crate::lib::handle::Ctx;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let incoming_ms = incoming_ms(ctx);

    // Kirim PONG dulu (quote pesan perintah), ukur roundtrip kirimnya
    // sebagai send latency, lalu edit jadi statistik lengkap.
    let send_start = Instant::now();
    // Quote bersih tanpa mention warisan (anti tag-all tidak sengaja).
    let sent = ctx
        .m
        .ctx
        .send_message(wa::Message::text_with_context(
            "🏓 *PONG!*",
            ctx.m.quote_context(),
        ))
        .await;
    let send_ms = send_start.elapsed().as_millis() as u64;

    let stats = collect(ctx, incoming_ms, send_ms).await;
    let text = build_text(&stats);

    match sent {
        Ok(result) => {
            // Edit gagal (mis. jendela edit lewat) -> kirim statistik
            // sebagai pesan baru, jangan sampai user cuma lihat PONG.
            if ctx
                .m
                .ctx
                .edit_message(result.message_id, wa::Message::text(text.clone()))
                .await
                .is_err()
            {
                ctx.reply(text).await?;
            }
        }
        Err(_) => {
            ctx.reply(text).await?;
        }
    }
    Ok(())
}

/// Selisih timestamp pesan masuk (detik presisi stanza WA) ke sekarang.
fn incoming_ms(ctx: &Ctx) -> u64 {
    let ts_ms = ctx.m.ctx.info.timestamp.as_millis();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    (now_ms - ts_ms).max(0) as u64
}

struct Stats {
    incoming_ms: u64,
    send_ms: u64,
    lag_ms: f64,
    cpu_model: String,
    cpu_pct: f64,
    cpu_max_pct: u64,
    ram_used: u64,
    ram_total: u64,
    rss: u64,
    heap: u64,
    disk_used: u64,
    disk_total: u64,
    disk_avail: u64,
    uptime_server: u64,
    uptime_bot: u64,
}

async fn collect(ctx: &Ctx, incoming_ms: u64, send_ms: u64) -> Stats {
    // Sampel CPU /proc/stat selama ~200 ms; 10 ms pertama sekalian
    // dipakai mengukur event loop lag (overshoot sleep tokio).
    let stat_before = read_proc_stat_cpu();
    let lag_start = Instant::now();
    tokio::time::sleep(Duration::from_millis(10)).await;
    let lag_ms = (lag_start.elapsed().as_secs_f64() * 1000.0 - 10.0).max(0.0);
    tokio::time::sleep(Duration::from_millis(190)).await;
    let stat_after = read_proc_stat_cpu();

    let ncpu = std::thread::available_parallelism()
        .map(|n| n.get() as u64)
        .unwrap_or(1);
    let cpu_pct = match (stat_before, stat_after) {
        (Some(before), Some(after)) => cpu_pct(before, after, ncpu),
        _ => 0.0,
    };

    let (ram_total, ram_used) = read_meminfo();
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let (disk_total, disk_used, disk_avail) = read_disk();

    Stats {
        incoming_ms,
        send_ms,
        lag_ms,
        cpu_model: message::cpu_model(),
        cpu_pct,
        cpu_max_pct: ncpu * 100,
        ram_used,
        ram_total,
        rss: parse_status_kb(&status, "VmRSS:") * 1024,
        heap: parse_status_kb(&status, "RssAnon:") * 1024,
        disk_used,
        disk_total,
        disk_avail,
        uptime_server: read_uptime_secs(),
        uptime_bot: ctx.state.uptime_secs(),
    }
}

fn build_text(s: &Stats) -> String {
    let disk_pct = if s.disk_total > 0 {
        s.disk_used as f64 * 100.0 / s.disk_total as f64
    } else {
        0.0
    };
    // Di container /proc/uptime adalah uptime host; server dan host
    // memang mesin yang sama, jadi angkanya sama (bukan dikarang beda).
    format!(
        "🏓 *PONG!*\n\n\
         📩 Incoming: {} ms\n\
         📤 Send latency: {} ms\n\
         ⚙️ Event loop lag: {:.2} ms\n\n\
         💻 CPU: {}\n\
         📊 CPU server: {:.2}% / {}%\n\n\
         🗄️ RAM server: {} / {}\n\
         🤖 RAM proses bot: {}\n\
         🧠 Heap terpakai: {}\n\n\
         💿 Disk server: {} / {}\n\
         📦 Disk terpakai: {:.2}%\n\
         🗂️ Disk tersedia: {}\n\n\
         ⏱️ Uptime server: {}\n\
         🔄 Uptime bot: {}\n\
         🔌 Uptime host: {}\n\
         🟢 Rust: {}",
        s.incoming_ms,
        s.send_ms,
        s.lag_ms,
        s.cpu_model,
        s.cpu_pct,
        s.cpu_max_pct,
        fmt_bytes(s.ram_used),
        fmt_bytes(s.ram_total),
        fmt_bytes(s.rss),
        fmt_bytes(s.heap),
        fmt_bytes(s.disk_used),
        fmt_bytes(s.disk_total),
        disk_pct,
        fmt_bytes(s.disk_avail),
        fmt_duration(s.uptime_server),
        fmt_duration(s.uptime_bot),
        fmt_duration(s.uptime_server),
        rust_version(),
    )
}

/// Versi rustc saat build (di-bake build.rs), fallback nama library.
fn rust_version() -> String {
    match option_env!("ASUMA_RUSTC_VERSION") {
        Some(v) if !v.is_empty() => format!("v{v} (whatsapp-rust)"),
        _ => "whatsapp-rust".to_string(),
    }
}

/// "211.20 MiB" / "8.40 GiB" / "512 B".
fn fmt_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.2} {}", UNITS[unit])
}

/// "11d 18h 51m 30s" / "1h 32m 36s" / "42s".
fn fmt_duration(secs: u64) -> String {
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    let mut parts = Vec::new();
    if d > 0 {
        parts.push(format!("{d}d"));
    }
    if h > 0 {
        parts.push(format!("{h}h"));
    }
    if m > 0 {
        parts.push(format!("{m}m"));
    }
    parts.push(format!("{s}s"));
    parts.join(" ")
}

/// Baris agregat "cpu  user nice system idle iowait irq softirq steal ..."
/// -> (busy, total) jiffies. Busy = total - idle - iowait.
fn parse_proc_stat_cpu(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    if vals.len() < 5 {
        return None;
    }
    let total: u64 = vals.iter().sum();
    let idle = vals[3] + vals[4];
    Some((total.saturating_sub(idle), total))
}

fn read_proc_stat_cpu() -> Option<(u64, u64)> {
    parse_proc_stat_cpu(&std::fs::read_to_string("/proc/stat").ok()?)
}

/// Persentase busy diskala ke jumlah CPU: 100% = satu core penuh,
/// maksimum ncpu*100% (gaya "103.98% / 400%" di screenshot).
fn cpu_pct(before: (u64, u64), after: (u64, u64), ncpu: u64) -> f64 {
    let busy = after.0.saturating_sub(before.0) as f64;
    let total = after.1.saturating_sub(before.1) as f64;
    if total <= 0.0 {
        return 0.0;
    }
    (busy / total * ncpu as f64 * 100.0).min(ncpu as f64 * 100.0)
}

/// (total, used) byte; used = MemTotal - MemAvailable.
fn read_meminfo() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    parse_meminfo(&text)
}

fn parse_meminfo(text: &str) -> (u64, u64) {
    let kb = |key: &str| -> u64 {
        text.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    let total = kb("MemTotal:") * 1024;
    let avail = kb("MemAvailable:") * 1024;
    (total, total.saturating_sub(avail))
}

fn parse_status_kb(text: &str, key: &str) -> u64 {
    text.lines()
        .find(|l| l.starts_with(key))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// (total, used, available) byte dari `df -kP /`.
fn read_disk() -> (u64, u64, u64) {
    let out = std::process::Command::new("df")
        .args(["-kP", "/"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();
    parse_df(&out).unwrap_or((0, 0, 0))
}

fn parse_df(text: &str) -> Option<(u64, u64, u64)> {
    // Filesystem 1024-blocks Used Available Capacity Mounted-on
    let line = text.lines().nth(1)?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 4 {
        return None;
    }
    let total: u64 = fields[1].parse().ok()?;
    let used: u64 = fields[2].parse().ok()?;
    let avail: u64 = fields[3].parse().ok()?;
    Some((total * 1024, used * 1024, avail * 1024))
}

fn read_uptime_secs() -> u64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
        })
        .map(|v| v as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_bytes_gaya_screenshot() {
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(211 * 1024 * 1024 + 204_800), "211.20 MiB");
        assert_eq!(fmt_bytes(8_40 * 1024 * 1024 * 1024 / 100), "8.40 GiB");
        assert_eq!(fmt_bytes(23_63 * 1024 * 1024 * 1024 / 100), "23.63 GiB");
        assert_eq!(fmt_bytes(1024), "1.00 KiB");
    }

    #[test]
    fn fmt_duration_gaya_screenshot() {
        assert_eq!(fmt_duration(11 * 86400 + 18 * 3600 + 51 * 60 + 30), "11d 18h 51m 30s");
        assert_eq!(fmt_duration(3600 + 32 * 60 + 36), "1h 32m 36s");
        assert_eq!(fmt_duration(5 * 60 + 3), "5m 3s");
        assert_eq!(fmt_duration(42), "42s");
        assert_eq!(fmt_duration(0), "0s");
    }

    #[test]
    fn parse_proc_stat_dan_cpu_pct() {
        let a = "cpu  100 0 100 800 0 0 0 0 0 0\ncpu0 50 0 50 400 0 0 0 0 0 0\n";
        let b = "cpu  200 0 200 1400 200 0 0 0 0 0\ncpu0 100 0 100 700 100 0 0 0 0 0\n";
        let before = parse_proc_stat_cpu(a).unwrap();
        let after = parse_proc_stat_cpu(b).unwrap();
        assert_eq!(before, (200, 1000));
        assert_eq!(after, (400, 2000));
        // busy delta 200 dari total delta 1000 = 20% dari 4 core = 80%.
        assert!((cpu_pct(before, after, 4) - 80.0).abs() < 0.01);
        assert_eq!(cpu_pct(after, after, 4), 0.0);
    }

    #[test]
    fn parse_meminfo_status_df() {
        let mem = "MemTotal:       8388608 kB\nMemFree:         102400 kB\nMemAvailable:   6291456 kB\n";
        let (total, used) = parse_meminfo(mem);
        assert_eq!(total, 8 * 1024 * 1024 * 1024);
        assert_eq!(used, 2 * 1024 * 1024 * 1024);

        let status = "Name:\tasuma\nVmRSS:\t  245760 kB\nRssAnon:\t   51200 kB\n";
        assert_eq!(parse_status_kb(status, "VmRSS:"), 245760);
        assert_eq!(parse_status_kb(status, "RssAnon:"), 51200);
        assert_eq!(parse_status_kb(status, "VmHWM:"), 0);

        let df = "Filesystem     1024-blocks    Used Available Capacity Mounted on\n\
                  overlay           25165824  392192  24773632       2% /\n";
        let (total, used, avail) = parse_df(df).unwrap();
        assert_eq!(total, 24 * 1024 * 1024 * 1024);
        assert_eq!(used, 392192 * 1024);
        assert_eq!(avail, 24773632 * 1024);
    }

    #[test]
    fn build_text_lengkap() {
        let s = Stats {
            incoming_ms: 474,
            send_ms: 252,
            lag_ms: 0.83,
            cpu_model: "Intel(R) Xeon(R) CPU E5-2670 v2 @ 2.50GHz".into(),
            cpu_pct: 103.98,
            cpu_max_pct: 400,
            ram_used: 211 * 1024 * 1024 + 204_800,
            ram_total: 8_40 * 1024 * 1024 * 1024 / 100,
            rss: 239 * 1024 * 1024,
            heap: 48 * 1024 * 1024,
            disk_used: 383 * 1024 * 1024,
            disk_total: 24 * 1024 * 1024 * 1024,
            disk_avail: 23_63 * 1024 * 1024 * 1024 / 100,
            uptime_server: 11 * 86400 + 18 * 3600 + 51 * 60 + 30,
            uptime_bot: 3600 + 32 * 60 + 24,
        };
        let text = build_text(&s);
        assert!(text.starts_with("🏓 *PONG!*"));
        assert!(text.contains("📩 Incoming: 474 ms"));
        assert!(text.contains("📤 Send latency: 252 ms"));
        assert!(text.contains("⚙️ Event loop lag: 0.83 ms"));
        assert!(text.contains("📊 CPU server: 103.98% / 400%"));
        assert!(text.contains("🗄️ RAM server: 211.20 MiB / 8.40 GiB"));
        assert!(text.contains("📦 Disk terpakai: 1.56%"));
        assert!(text.contains("⏱️ Uptime server: 11d 18h 51m 30s"));
        assert!(text.contains("🔄 Uptime bot: 1h 32m 24s"));
        assert!(text.contains("🟢 Rust: "));
        println!("{text}");
    }
}
