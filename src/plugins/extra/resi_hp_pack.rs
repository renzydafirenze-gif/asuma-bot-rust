//! `.cekresi` + `.hp` (order Renzy 2026-12-20 ".cekresi ama cari
//! seputar HP beserta spesifikasi nya Dan harga nya").
//!
//! Cek resi: endpoint publik resmi tiap kurir, tanpa API key.
//! Referensi endpoint: OpenResi (MIT, github.com/amayonaise/OpenResi)
//! — logika ditulis ulang ke Rust, bukan disalin mentah.
//! - J&T: router jet.co.id (sesi cookie + tanda tangan md5 murmur),
//!   detail bisa minta 4 digit terakhir HP penerima.
//! - Ninja: walrus.ninjavan.co public orders.
//! - Lion Parcel: lionparcel.com/api/my-tracking.
//! - AnterAja: api.anteraja.id/order/tracking (header aplikasi resmi).
//! - ID Express: rest.idexpress.com track web (+attest pakai 4 digit).
//! - JNE: form jne.co.id/tracking-package; detail butuh 5 digit HP.
//! - SiCepat: api.sicepatconsumer.com check-awb (tanpa token
//!   reCAPTCHA — server bisa menolak; error ditampilkan jujur).
//! - SPX/Wahana/Pos: belum ada endpoint publik tanpa key/captcha
//!   yang andal, dijawab jujur + link lacak resmi.
//! Alamat penerima dimask: hanya kota yang ditampilkan.
//!
//! HP: Telset.id (pencarian + halaman harga-spesifikasi, Indonesia)
//! untuk spek ringkas + foto + harga bila tersedia; harga fallback
//! baris "Price" GSMArena (bisa kena Turnstile, best-effort).
//! `.spekhp` diarahkan ke sini (lebih lengkap dari conv_tools lama:
//! ada harga + foto); `.gsmarena` tetap di conv_tools.

use serde_json::{json, Value};

use crate::lib::handle::Ctx;
use crate::lib::{scrape, setup};

pub const COMMANDS: &[&str] = &[
    "cekresi", "resi", "lacakpaket", "hp", "carihp", "spekhp", "spek", "spesifikasi",
];

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub async fn run(ctx: &Ctx) -> anyhow::Result<bool> {
    match ctx.command.as_str() {
        "cekresi" | "resi" | "lacakpaket" => cek_resi(ctx).await?,
        "hp" | "carihp" | "spekhp" | "spek" | "spesifikasi" => cari_hp(ctx).await?,
        _ => return Ok(false),
    }
    Ok(true)
}

// ---------------------------------------------------------------- util

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

/// HTML -> baris teks bersih (script/style dibuang).
pub fn html_lines(html: &str) -> Vec<String> {
    let mut s = html.to_string();
    for tag in ["script", "style", "noscript"] {
        loop {
            let lower = s.to_lowercase();
            let Some(start) = lower.find(&format!("<{tag}")) else { break };
            let Some(end_rel) = lower[start..].find(&format!("</{tag}>")) else { break };
            let end = start + end_rel + tag.len() + 3;
            s.replace_range(start..end.min(s.len()), " ");
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push('\n');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect()
}

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

async fn fetch_text(url: &str, referer: Option<&str>) -> anyhow::Result<(u16, String)> {
    let client = scrape::http_client(25)?;
    let mut req = client.get(url).header("User-Agent", UA);
    if let Some(r) = referer {
        req = req.header("Referer", r);
    }
    let resp = req.send().await?;
    let status = resp.status().as_u16();
    Ok((status, resp.text().await.unwrap_or_default()))
}

fn jstr(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(s) = v.get(k).and_then(|x| x.as_str()) {
            if !s.trim().is_empty() {
                return s.trim().to_string();
            }
        }
        if let Some(n) = v.get(k).and_then(|x| x.as_i64()) {
            return n.to_string();
        }
    }
    String::new()
}

/// Mask nama penerima: nama depan + inisial sisanya.
pub fn mask_name(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.len() {
        0 => String::new(),
        1 => {
            let p = parts[0];
            if p.chars().count() > 3 {
                format!("{}***", p.chars().take(3).collect::<String>())
            } else {
                p.to_string()
            }
        }
        _ => format!(
            "{} {}***",
            parts[0],
            parts[1].chars().next().unwrap_or('*')
        ),
    }
}

/// Ambil kota saja dari alamat lengkap (privasi penerima).
pub fn mask_address(addr: &str) -> String {
    let a = addr.trim();
    if a.is_empty() {
        return String::new();
    }
    let segs: Vec<&str> = a.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    for seg in &segs {
        let low = seg.to_lowercase();
        if low.starts_with("kota ") || low.starts_with("kab") || low.contains("kota ") {
            return seg.to_string();
        }
    }
    // Segmen terakhir biasanya kota/provinsi; buang kode pos.
    segs.last()
        .map(|s| {
            s.split_whitespace()
                .filter(|w| !(w.len() == 5 && w.chars().all(|c| c.is_ascii_digit())))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------- MD5
// Implementasi MD5 ringkas (RFC 1321) untuk tanda tangan router J&T,
// menghindari dependensi baru. Diverifikasi test vector standar.

pub fn md5_hex(input: &[u8]) -> String {
    // K[i] = floor(abs(sin(i+1)) * 2^32), dihitung agar tidak salah ketik.
    let mut k = [0u32; 64];
    for (i, ki) in k.iter_mut().enumerate() {
        *ki = (((i as f64 + 1.0).sin().abs()) * 4294967296.0).floor() as u32;
    }
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6,
        10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0): (u32, u32, u32, u32) =
        (0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476);
    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = f
                .wrapping_add(a)
                .wrapping_add(k[i])
                .wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(tmp.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = String::new();
    for v in [a0, b0, c0, d0] {
        for byte in v.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

// ---------------------------------------------------------------- cekresi

#[derive(Debug, Clone, PartialEq)]
pub struct TrackEvent {
    pub when: String,
    pub desc: String,
    pub location: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tracking {
    pub courier: String,
    pub resi: String,
    pub status: String,
    pub service: String,
    pub destination: String,
    pub receiver: String,
    pub history: Vec<TrackEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Courier {
    Jne,
    Jnt,
    Sicepat,
    Anteraja,
    Spx,
    Idexpress,
    Ninja,
    Wahana,
    Pos,
    Lion,
}

impl Courier {
    pub fn name(self) -> &'static str {
        match self {
            Courier::Jne => "JNE",
            Courier::Jnt => "J&T Express",
            Courier::Sicepat => "SiCepat",
            Courier::Anteraja => "AnterAja",
            Courier::Spx => "SPX Express",
            Courier::Idexpress => "ID Express",
            Courier::Ninja => "Ninja Xpress",
            Courier::Wahana => "Wahana",
            Courier::Pos => "Pos Indonesia",
            Courier::Lion => "Lion Parcel",
        }
    }
    pub fn from_alias(s: &str) -> Option<Courier> {
        match s.to_lowercase().replace(['&', '-', '_'], "").as_str() {
            "jne" => Some(Courier::Jne),
            "jnt" | "jt" | "jtexpress" | "jet" => Some(Courier::Jnt),
            "sicepat" => Some(Courier::Sicepat),
            "anteraja" | "anter" => Some(Courier::Anteraja),
            "spx" | "shopee" | "shopeeexpress" => Some(Courier::Spx),
            "idexpress" | "ide" | "id" => Some(Courier::Idexpress),
            "ninja" | "ninjaxpress" | "ninjavan" => Some(Courier::Ninja),
            "wahana" => Some(Courier::Wahana),
            "pos" | "posindonesia" | "posindo" => Some(Courier::Pos),
            "lion" | "lionparcel" => Some(Courier::Lion),
            _ => None,
        }
    }
}

/// Tebak kurir dari format resi. None = ambigu (coba beberapa).
pub fn detect_courier(resi: &str) -> Option<Courier> {
    let r = resi.to_uppercase();
    let digits = r.chars().all(|c| c.is_ascii_digit());
    if r.starts_with("SPX") || (r.starts_with("ID") && r.len() >= 13 && r[2..].chars().all(|c| c.is_ascii_digit())) {
        // ID + digit panjang juga format SPX internal; ID Express pakai IDD/IDE.
        if r.starts_with("SPX") {
            return Some(Courier::Spx);
        }
    }
    if r.starts_with("IDD") || r.starts_with("IDE") {
        return Some(Courier::Idexpress);
    }
    if r.starts_with("NLID") || r.starts_with("NV") || r.starts_with("NVID") {
        return Some(Courier::Ninja);
    }
    // Lion: digit + LP + digit, mis. 11LP1234567890
    if r.contains("LP") && r.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        return Some(Courier::Lion);
    }
    // J&T: J + huruf + 10 digit, atau 888/666/555 + 9 digit
    if r.len() == 12
        && r.starts_with('J')
        && r[1..2].chars().all(|c| c.is_ascii_alphabetic())
        && r[2..].chars().all(|c| c.is_ascii_digit())
    {
        return Some(Courier::Jnt);
    }
    if digits && r.len() == 12 && (r.starts_with("888") || r.starts_with("666") || r.starts_with("555")) {
        return Some(Courier::Jnt);
    }
    // Pos: P + 13 digit, atau format UPU EE...ID
    if (r.starts_with('P') && r.len() == 14 && r[1..].chars().all(|c| c.is_ascii_digit()))
        || (r.len() == 13 && r.ends_with("ID") && r[..2].chars().all(|c| c.is_ascii_alphabetic()))
    {
        return Some(Courier::Pos);
    }
    // AnterAja: 14 digit diawali 1000
    if digits && r.len() == 14 && r.starts_with("1000") {
        return Some(Courier::Anteraja);
    }
    // SiCepat: 12 digit diawali 00
    if digits && r.len() == 12 && r.starts_with("00") {
        return Some(Courier::Sicepat);
    }
    None
}

pub struct ResiArgs {
    pub courier: Option<Courier>,
    pub resi: String,
    pub phone: String,
}

/// Parse argumen: [kurir] <resi> [4/5 digit HP].
pub fn parse_resi_args(args: &[String]) -> Option<ResiArgs> {
    let mut rest: Vec<String> = args.to_vec();
    if rest.is_empty() {
        return None;
    }
    let mut courier = None;
    if rest.len() >= 2 {
        if let Some(c) = Courier::from_alias(&rest[0]) {
            courier = Some(c);
            rest.remove(0);
        }
    }
    let mut phone = String::new();
    if rest.len() >= 2 {
        let last = rest[rest.len() - 1].clone();
        if (last.len() == 4 || last.len() == 5) && last.chars().all(|c| c.is_ascii_digit()) {
            phone = last;
            rest.pop();
        }
    }
    let resi = rest
        .join("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    if resi.len() < 6 {
        return None;
    }
    Some(ResiArgs { courier, resi, phone })
}

fn status_label(raw: &str, history: &[TrackEvent]) -> String {
    let t = format!(
        "{} {}",
        raw,
        history.first().map(|e| e.desc.as_str()).unwrap_or("")
    )
    .to_uppercase();
    if t.contains("DELIVERED") || t.contains("TERKIRIM") || t.contains("DITERIMA") || t.contains("POD") || t.contains("SELESAI") {
        "✅ Terkirim".into()
    } else if t.contains("ON DELIVERY") || t.contains("SEDANG DIANTAR") || t.contains("DIANTAR") || t.contains("WITH COURIER") || t.contains("SIGESIT") || t.contains("SATRIA") {
        "🛵 Sedang diantar kurir".into()
    } else if t.contains("RETURN") || t.contains("RETUR") || t.contains("KEMBALI") {
        "↩️ Retur ke pengirim".into()
    } else if !raw.trim().is_empty() && raw.len() < 60 {
        format!("🚚 {}", raw.trim())
    } else {
        "🚚 Dalam perjalanan".into()
    }
}

/// Urutkan terbaru dulu: bila urutan sumber menaik, balik.
fn latest_first(mut h: Vec<TrackEvent>) -> Vec<TrackEvent> {
    if h.len() >= 2 && h.first().map(|e| e.when.clone()) < h.last().map(|e| e.when.clone()) {
        h.reverse();
    }
    h
}

pub fn format_tracking(t: &Tracking) -> String {
    let mut out = format!(
        "📦 *CEK RESI {}*\n\n> Resi: `{}`\n> Status: *{}*",
        t.courier, t.resi, t.status
    );
    if !t.service.is_empty() {
        out.push_str(&format!("\n> Layanan: {}", trunc(&t.service, 60)));
    }
    if !t.destination.is_empty() {
        out.push_str(&format!("\n> Tujuan: {}", trunc(&t.destination, 60)));
    }
    if !t.receiver.is_empty() {
        out.push_str(&format!("\n> Penerima: {}", mask_name(&t.receiver)));
    }
    if !t.history.is_empty() {
        out.push_str("\n\n🕘 *Riwayat (terbaru dulu):*");
        for e in t.history.iter().take(15) {
            out.push_str(&format!("\n\n• {}", trunc(&e.when, 30)));
            if !e.location.is_empty() {
                out.push_str(&format!(" — {}", trunc(&e.location, 50)));
            }
            out.push_str(&format!("\n  {}", trunc(&e.desc, 220)));
        }
    }
    trunc(&out, 4000)
}

// ---- parser per kurir (JSON -> Tracking), diuji fixture ----

pub fn parse_ninja(json: &Value, resi: &str) -> Option<Tracking> {
    let order = if json.is_array() {
        json.get(0)?
    } else if let Some(o) = json.get("orders").and_then(|o| o.get(0)) {
        o
    } else {
        json
    };
    if jstr(order, &["trackingId", "tracking_id", "id"]).is_empty() {
        return None;
    }
    let events = order
        .get("events")
        .or_else(|| order.get("trackingEvents"))
        .and_then(|e| e.as_array())
        .cloned()
        .unwrap_or_default();
    let history = latest_first(
        events
            .iter()
            .map(|e| TrackEvent {
                when: jstr(e, &["time", "timestamp", "createdAt"]),
                desc: {
                    let d = jstr(e, &["description", "message", "type"]);
                    if d.is_empty() { "Status diperbarui".into() } else { d }
                },
                location: jstr(e, &["location", "hub"]),
            })
            .collect(),
    );
    let dest = order
        .get("to")
        .map(|to| jstr(to, &["city"]))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| jstr(order, &["destinationCity"]));
    let receiver = order
        .get("to")
        .map(|to| jstr(to, &["name"]))
        .unwrap_or_default();
    Some(Tracking {
        courier: "Ninja Xpress".into(),
        resi: resi.into(),
        status: status_label(&jstr(order, &["granularStatus", "status"]), &history),
        service: jstr(order, &["serviceType", "service_type", "serviceLevel"]),
        destination: dest,
        receiver,
        history,
    })
}

pub fn parse_lion(json: &Value, resi: &str) -> Option<Tracking> {
    let item = json.get("data")?.get(0)?;
    let exists = item.get("is_exist").and_then(|v| v.as_bool()).unwrap_or(false);
    if !exists && jstr(item, &["stt_id", "product_type"]).is_empty() {
        return None;
    }
    let history = latest_first(
        item.get("histories")
            .and_then(|h| h.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|h| TrackEvent {
                        when: jstr(h, &["created_at", "date"]),
                        desc: {
                            let d = jstr(h, &["message", "status_description", "status"]);
                            if d.is_empty() { "Status diperbarui".into() } else { d }
                        },
                        location: jstr(h, &["location", "hub_name"]),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    );
    Some(Tracking {
        courier: "Lion Parcel".into(),
        resi: resi.into(),
        status: status_label(&jstr(item, &["current_status"]), &history),
        service: jstr(item, &["product_type"]),
        destination: mask_address(&jstr(item, &["destination"])),
        receiver: jstr(item, &["receiver", "received_by"]),
        history,
    })
}

pub fn parse_anteraja(json: &Value, resi: &str) -> Option<Tracking> {
    let content = json.get("content")?;
    let data = if content.is_array() { content.get(0)? } else { content };
    if data.get("detail").and_then(|d| d.as_str()) == Some("not found") {
        return None;
    }
    let history = latest_first(
        data.get("history")
            .and_then(|h| h.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|h| {
                        let desc = match h.get("message") {
                            Some(Value::String(s)) => s.clone(),
                            Some(m) => jstr(m, &["id", "en"]),
                            None => String::new(),
                        };
                        TrackEvent {
                            when: jstr(h, &["dateTime", "timestamp"]),
                            desc: if desc.is_empty() { "Status diperbarui".into() } else { desc },
                            location: jstr(h, &["hub_name"]),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
    );
    let detail = data.get("detail").cloned().unwrap_or(Value::Null);
    let receiver_obj = detail.get("receiver").cloned().unwrap_or(Value::Null);
    let dest = {
        let city = jstr(&receiver_obj, &["city"]);
        if !city.is_empty() {
            city
        } else {
            mask_address(&jstr(&receiver_obj, &["address"]))
        }
    };
    Some(Tracking {
        courier: "AnterAja".into(),
        resi: resi.into(),
        status: status_label(&jstr(&detail, &["finalStatus"]), &history),
        service: jstr(&detail, &["serviceCode", "service_code"]),
        destination: dest,
        receiver: {
            let r = jstr(&detail, &["actualReceiver"]);
            if r.is_empty() { jstr(&receiver_obj, &["name"]) } else { r }
        },
        history,
    })
}

pub fn parse_idexpress(json: &Value, resi: &str) -> Option<Tracking> {
    let order = json.get("data")?.get(0)?;
    let events = order
        .get("scanLineVOS")
        .and_then(|e| e.as_array())
        .cloned()
        .unwrap_or_default();
    if events.is_empty() && jstr(order, &["waybillNo"]).is_empty() {
        return None;
    }
    let history = latest_first(
        events
            .iter()
            .map(|e| {
                let signer = jstr(e, &["signer"]);
                let courier = jstr(e, &["courierName"]);
                let mut desc = jstr(e, &["registerReasonBahasa", "problemType"]);
                if desc.is_empty() {
                    desc = if !signer.is_empty() {
                        format!("Paket telah diterima oleh [{signer}]")
                    } else if !courier.is_empty() {
                        "Paket sedang dibawa kurir menuju alamat penerima".into()
                    } else if !jstr(e, &["nextBranchName"]).is_empty() {
                        format!("Paket diberangkatkan menuju [{}]", jstr(e, &["nextBranchName"]))
                    } else {
                        "Paket dalam proses operasional ID Express".into()
                    };
                }
                TrackEvent {
                    when: jstr(e, &["recordTime", "operationTime"]),
                    desc,
                    location: jstr(e, &["operationBranchName", "nextBranchName"]),
                }
            })
            .collect(),
    );
    let dest = [jstr(order, &["recipientDistrictName"]), jstr(order, &["recipientCityName"])]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    Some(Tracking {
        courier: "ID Express".into(),
        resi: resi.into(),
        status: status_label(&jstr(order, &["waybillStatus"]), &history),
        service: match jstr(order, &["serviceType"]).as_str() {
            "03" => "iDlite".into(),
            "06" => "iDtruck".into(),
            _ => String::new(),
        },
        destination: dest,
        receiver: jstr(order, &["recipientName"]),
        history,
    })
}

pub fn parse_jnt(json: &Value, resi: &str) -> Option<Tracking> {
    let list = if json.is_array() {
        json.as_array()?
    } else {
        json.get("data")?.as_array()?
    };
    let item = list.first()?;
    let details = item.get("details")?.as_array()?;
    if details.is_empty() {
        return None;
    }
    // J&T mengembalikan terbaru dulu.
    let history: Vec<TrackEvent> = details
        .iter()
        .map(|d| {
            let site = jstr(d, &["scanNetworkName", "siteName"]);
            let next = jstr(d, &["nextSite"]);
            let status = jstr(d, &["status", "scanstatus"]);
            let mut desc = jstr(d, &["customerTracking"]);
            if desc.is_empty() {
                desc = if !site.is_empty() && !next.is_empty() {
                    format!("{status} dari {site} menuju {next}")
                } else if !site.is_empty() {
                    format!("{status} di {site}")
                } else {
                    status
                };
            }
            TrackEvent {
                when: jstr(d, &["scanTime"]),
                desc,
                location: if site.is_empty() { next } else { site },
            }
        })
        .collect();
    Some(Tracking {
        courier: "J&T Express".into(),
        resi: resi.into(),
        status: status_label("", &history),
        service: jstr(item, &["serviceType"]),
        destination: history.first().map(|e| e.location.clone()).unwrap_or_default(),
        receiver: jstr(item, &["signer"]),
        history,
    })
}

pub fn parse_sicepat(json: &Value, resi: &str) -> Option<Tracking> {
    let result = json.get("data")?.get("sicepat")?.get("result")?;
    if result.as_object().map(|o| o.is_empty()).unwrap_or(true) {
        return None;
    }
    let history = latest_first(
        result
            .get("track_history")
            .and_then(|h| h.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|h| TrackEvent {
                        when: jstr(h, &["date_time"]),
                        desc: {
                            let city = jstr(h, &["city"]);
                            let recv = jstr(h, &["receiver_name"]);
                            if !recv.is_empty() {
                                format!("Diterima oleh {recv}")
                            } else if !city.is_empty() {
                                city
                            } else {
                                "Status diperbarui".into()
                            }
                        },
                        location: jstr(h, &["city"]),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    );
    let last_status = result
        .get("last_status")
        .map(|s| jstr(s, &["status"]))
        .unwrap_or_default();
    Some(Tracking {
        courier: "SiCepat".into(),
        resi: resi.into(),
        status: status_label(&last_status, &history),
        service: jstr(result, &["service"]),
        destination: mask_address(&jstr(result, &["receiver_address"])),
        receiver: jstr(result, &["receiver_name", "POD_receiver"]),
        history,
    })
}

// ---- fetcher per kurir ----

enum TrackErr {
    NotFound(String),
    NeedPhone(String),
    Unsupported(String),
    Other(String),
}

impl TrackErr {
    fn msg(&self) -> String {
        match self {
            TrackErr::NotFound(m)
            | TrackErr::NeedPhone(m)
            | TrackErr::Unsupported(m)
            | TrackErr::Other(m) => m.clone(),
        }
    }
}

fn cookie_header(resp: &reqwest::Response) -> String {
    resp.headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|c| c.split(';').next())
        .collect::<Vec<_>>()
        .join("; ")
}

async fn track_ninja(resi: &str) -> Result<Tracking, TrackErr> {
    for base in [
        "https://walrus.ninjavan.co/id/dash/1.2/public/orders",
        "https://walrus.ninjavan.co/global/dash/1.2/public/orders",
    ] {
        let url = format!("{base}?tracking_id={}", url_encode(resi));
        let client = scrape::http_client(20).map_err(|e| TrackErr::Other(e.to_string()))?;
        let resp = client
            .get(&url)
            .header("User-Agent", UA)
            .header("Referer", "https://www.ninjaxpress.co/id-id/tracking")
            .header("Origin", "https://www.ninjaxpress.co")
            .send()
            .await
            .map_err(|e| TrackErr::Other(format!("Ninja tidak bisa dihubungi: {e}")))?;
        if resp.status().as_u16() == 404 {
            continue;
        }
        let json: Value = resp.json().await.unwrap_or(Value::Null);
        if let Some(t) = parse_ninja(&json, resi) {
            return Ok(t);
        }
    }
    Err(TrackErr::NotFound(format!(
        "Resi `{resi}` tidak ditemukan di Ninja Xpress."
    )))
}

async fn track_lion(resi: &str) -> Result<Tracking, TrackErr> {
    let url = format!("https://lionparcel.com/api/my-tracking?q={}", url_encode(resi));
    let (status, body) = fetch_text(&url, Some("https://lionparcel.com/tarif"))
        .await
        .map_err(|e| TrackErr::Other(format!("Lion Parcel tidak bisa dihubungi: {e}")))?;
    if status != 200 {
        return Err(TrackErr::Other(format!(
            "Lion Parcel menolak permintaan (HTTP {status})."
        )));
    }
    let json: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    parse_lion(&json, resi).ok_or_else(|| {
        TrackErr::NotFound(format!("Resi `{resi}` tidak ditemukan di Lion Parcel."))
    })
}

async fn track_anteraja(resi: &str, phone: &str) -> Result<Tracking, TrackErr> {
    let client = scrape::http_client(20).map_err(|e| TrackErr::Other(e.to_string()))?;
    let msgid = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_default();
    let resp = client
        .post("https://api.anteraja.id/order/tracking")
        .header("User-Agent", "okhttp/4.9.3")
        .header("source", "aca_android")
        .header("mv", "1.2")
        .header("appVersion", "1.21.0")
        .header("appid", "JV_APP")
        .header("clientcode", "ACA")
        .header("version", "1.0")
        .header("msgid", msgid)
        .json(&json!([{ "codes": resi, "phoneNumber": phone }]))
        .send()
        .await
        .map_err(|e| TrackErr::Other(format!("AnterAja tidak bisa dihubungi: {e}")))?;
    let json: Value = resp.json().await.unwrap_or(Value::Null);
    parse_anteraja(&json, resi).ok_or_else(|| {
        TrackErr::NotFound(format!("Resi `{resi}` tidak ditemukan di AnterAja."))
    })
}

async fn track_idexpress(resi: &str, phone: &str) -> Result<Tracking, TrackErr> {
    let url = if phone.is_empty() {
        format!(
            "https://rest.idexpress.com/client/overt/track/web/{}",
            url_encode(resi)
        )
    } else {
        format!(
            "https://rest.idexpress.com/client/overt/track/attest/web/{},{}",
            url_encode(resi),
            url_encode(phone)
        )
    };
    let client = scrape::http_client(20).map_err(|e| TrackErr::Other(e.to_string()))?;
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("X-Platform-Type", "Website")
        .header("Timezone", "GMT+0700")
        .send()
        .await
        .map_err(|e| TrackErr::Other(format!("ID Express tidak bisa dihubungi: {e}")))?;
    let json: Value = resp.json().await.unwrap_or(Value::Null);
    parse_idexpress(&json, resi).ok_or_else(|| {
        TrackErr::NotFound(format!(
            "Resi `{resi}` tidak ditemukan di ID Express. Kalau resi baru, coba tambahkan 4 digit terakhir HP penerima: `.cekresi idexpress {resi} 1234`"
        ))
    })
}

async fn track_jnt(resi: &str, phone: &str) -> Result<Tracking, TrackErr> {
    let client = scrape::http_client(25).map_err(|e| TrackErr::Other(e.to_string()))?;
    // Sesi: ambil cookie dari halaman track.
    let page = client
        .get("https://www.jet.co.id/track")
        .header("User-Agent", UA)
        .send()
        .await
        .map_err(|e| TrackErr::Other(format!("J&T tidak bisa dihubungi: {e}")))?;
    let cookies = cookie_header(&page);
    let _ = page.text().await;
    // murmur acak dari waktu+resi; pst = md5(murmur + salt aplikasi web J&T).
    let seed = format!(
        "{}-{}-{}",
        resi,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        std::process::id()
    );
    let murmur = md5_hex(seed.as_bytes());
    let pst = md5_hex(format!("{murmur}j&t2020app!@#").as_bytes());
    let mut last_desc = String::new();
    for typ in 1..=3 {
        let form = [
            ("method", "query/findTrack".to_string()),
            ("pId", murmur.clone()),
            ("pst", pst.clone()),
            ("data[billcode]", resi.to_string()),
            ("data[lang]", "id".to_string()),
            ("data[source]", "3".to_string()),
            ("data[phone]", phone.to_string()),
            ("data[type]", typ.to_string()),
        ];
        let resp = client
            .post("https://www.jet.co.id/index/router/index.html")
            .header("User-Agent", UA)
            .header("X-Requested-With", "XMLHttpRequest")
            .header("Origin", "https://www.jet.co.id")
            .header("Referer", "https://www.jet.co.id/track")
            .header("Cookie", &cookies)
            .header("X-SimplyPost-Id", &murmur)
            .header("X-SimplyPost-Signature", &pst)
            .form(&form)
            .send()
            .await
            .map_err(|e| TrackErr::Other(format!("J&T tidak bisa dihubungi: {e}")))?;
        let text = resp.text().await.unwrap_or_default();
        let mut json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if let Some(s) = json.as_str() {
            json = serde_json::from_str(s).unwrap_or(Value::Null);
        }
        if let Some(s) = json.get("data").and_then(|d| d.as_str()) {
            if let Ok(parsed) = serde_json::from_str::<Value>(s) {
                json["data"] = parsed;
            }
        }
        match json.get("code").and_then(|c| c.as_i64()) {
            Some(8022) => {
                return Err(TrackErr::NeedPhone(format!(
                    "🔒 J&T minta verifikasi privasi. Ulangi dengan 4 digit terakhir HP pengirim/penerima:\n`.cekresi jnt {resi} 1234`"
                )))
            }
            Some(8023) => {
                return Err(TrackErr::NotFound(format!(
                    "Resi `{resi}` tidak ditemukan di J&T Express."
                )))
            }
            _ => {}
        }
        last_desc = jstr(&json, &["desc", "message"]);
        if let Some(t) = parse_jnt(&json, resi) {
            return Ok(t);
        }
    }
    Err(TrackErr::NotFound(if last_desc.is_empty() {
        format!("Resi `{resi}` tidak ditemukan / belum ada pergerakan di J&T Express.")
    } else {
        last_desc
    }))
}

async fn track_sicepat(resi: &str, phone: &str) -> Result<Tracking, TrackErr> {
    let client = scrape::http_client(20).map_err(|e| TrackErr::Other(e.to_string()))?;
    let resp = client
        .post("https://api.sicepatconsumer.com/v2/contentsvc/public/check-awb")
        .header("User-Agent", UA)
        .header("Origin", "https://www.sicepat.com")
        .header("Referer", "https://www.sicepat.com/")
        .json(&json!({ "awb_id": phone, "awb_number": resi }))
        .send()
        .await
        .map_err(|e| {
            TrackErr::Other(format!(
                "SiCepat tidak bisa dihubungi dari server bot ({e}). Cek manual: https://www.sicepat.com/checkAwb"
            ))
        })?;
    let status = resp.status().as_u16();
    let json: Value = resp.json().await.unwrap_or(Value::Null);
    if let Some(t) = parse_sicepat(&json, resi) {
        return Ok(t);
    }
    if status == 403 || status == 401 {
        return Err(TrackErr::Other(
            "SiCepat menolak permintaan bot (proteksi reCAPTCHA). Cek manual: https://www.sicepat.com/checkAwb".into(),
        ));
    }
    Err(TrackErr::NotFound(format!(
        "Resi `{resi}` tidak ditemukan di SiCepat. Sebagian resi SiCepat butuh 5 digit terakhir HP penerima: `.cekresi sicepat {resi} 12345`"
    )))
}

fn extract_jne_token(html: &str) -> Option<String> {
    let pos = html.find("name=\"_token\"")?;
    let tail = &html[pos..];
    let vpos = tail.find("value=\"")? + 7;
    let end = tail[vpos..].find('"')?;
    Some(tail[vpos..vpos + end].to_string())
}

/// Parse tabel hasil JNE: ada baris dengan No. AWB = resi?
pub fn jne_awb_found(html: &str, resi: &str) -> bool {
    html.to_uppercase().contains(&resi.to_uppercase())
        && (html.contains("No. AWB") || html.contains("data-label"))
}

/// Parse halaman detail JNE (setelah verifikasi HP) secara generik.
pub fn parse_jne_detail(html: &str, resi: &str) -> Tracking {
    let lines = html_lines(html);
    let get_after = |labels: &[&str]| -> String {
        for (i, l) in lines.iter().enumerate() {
            let low = l.to_lowercase();
            if labels.iter().any(|x| low.contains(x)) {
                if let Some(next) = lines.get(i + 1) {
                    if next.len() < 120 {
                        return next.clone();
                    }
                }
            }
        }
        String::new()
    };
    // Riwayat: baris yang diawali tanggal dd-mm-yyyy / yyyy-mm-dd.
    let mut history = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let is_date = l.len() >= 10
            && l.chars().take(4).all(|c| c.is_ascii_digit() || c == '-')
            && l.contains('-')
            && l.chars().filter(|c| c.is_ascii_digit()).count() >= 8;
        if is_date {
            if let Some(desc) = lines.get(i + 1) {
                if desc.len() > 5 && desc.len() < 250 {
                    history.push(TrackEvent {
                        when: l.clone(),
                        desc: desc.clone(),
                        location: lines.get(i + 2).cloned().unwrap_or_default(),
                    });
                }
            }
        }
    }
    let history = latest_first(history);
    Tracking {
        courier: "JNE".into(),
        resi: resi.into(),
        status: status_label(&get_after(&["status"]), &history),
        service: get_after(&["layanan", "service"]),
        destination: mask_address(&get_after(&["tujuan", "destination"])),
        receiver: get_after(&["penerima", "consignee", "receiver"]),
        history,
    }
}

async fn track_jne(resi: &str, phone: &str) -> Result<Tracking, TrackErr> {
    let client = scrape::http_client(25).map_err(|e| TrackErr::Other(e.to_string()))?;
    let page = client
        .get("https://jne.co.id/tracking-package")
        .header("User-Agent", UA)
        .send()
        .await
        .map_err(|e| TrackErr::Other(format!("JNE tidak bisa dihubungi: {e}")))?;
    let cookies = cookie_header(&page);
    let html = page.text().await.unwrap_or_default();
    let token = extract_jne_token(&html)
        .ok_or_else(|| TrackErr::Other("Halaman tracking JNE berubah, token tidak ditemukan.".into()))?;
    // Form sekarang plain text; versi lama Tagify JSON. Coba plain dulu.
    let mut found = false;
    for payload in [resi.to_string(), format!("[{{\"value\":\"{resi}\"}}]")] {
        let resp = client
            .post("https://jne.co.id/tracking-package")
            .header("User-Agent", UA)
            .header("Origin", "https://jne.co.id")
            .header("Referer", "https://jne.co.id/tracking-package")
            .header("Cookie", &cookies)
            .form(&[("_token", token.as_str()), ("cek-resi", payload.as_str())])
            .send()
            .await
            .map_err(|e| TrackErr::Other(format!("JNE tidak bisa dihubungi: {e}")))?;
        let body = resp.text().await.unwrap_or_default();
        if jne_awb_found(&body, resi) {
            found = true;
            break;
        }
        if !body.contains("Please insert your airwaybill") {
            break;
        }
    }
    if !found {
        return Err(TrackErr::NotFound(format!(
            "Resi `{resi}` tidak ditemukan di JNE."
        )));
    }
    if phone.len() != 5 {
        return Err(TrackErr::NeedPhone(format!(
            "📦 Resi `{resi}` terdaftar di JNE. Detail riwayat butuh verifikasi 5 digit terakhir HP penerima:\n`.cekresi jne {resi} 12345`"
        )));
    }
    let resp = client
        .post("https://jne.co.id/load-verify")
        .header("User-Agent", UA)
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Referer", "https://jne.co.id/tracking-package")
        .header("Cookie", &cookies)
        .form(&[
            ("_token", token.as_str()),
            ("resi_", resi),
            ("num_all", phone),
        ])
        .send()
        .await
        .map_err(|e| TrackErr::Other(format!("Verifikasi JNE gagal: {e}")))?;
    let json: Value = resp.json().await.unwrap_or(Value::Null);
    let url = jstr(&json, &["url"]);
    if url.is_empty() {
        return Err(TrackErr::NeedPhone(
            "Verifikasi JNE gagal: 5 digit HP penerima tidak cocok.".into(),
        ));
    }
    let detail = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Cookie", &cookies)
        .header("Referer", "https://jne.co.id/tracking-package")
        .send()
        .await
        .map_err(|e| TrackErr::Other(format!("Detail JNE gagal diambil: {e}")))?;
    let body = detail.text().await.unwrap_or_default();
    Ok(parse_jne_detail(&body, resi))
}

async fn track_one(courier: Courier, resi: &str, phone: &str) -> Result<Tracking, TrackErr> {
    match courier {
        Courier::Jne => track_jne(resi, phone).await,
        Courier::Jnt => track_jnt(resi, phone).await,
        Courier::Sicepat => track_sicepat(resi, phone).await,
        Courier::Anteraja => track_anteraja(resi, phone).await,
        Courier::Idexpress => track_idexpress(resi, phone).await,
        Courier::Ninja => track_ninja(resi).await,
        Courier::Lion => track_lion(resi).await,
        Courier::Spx => Err(TrackErr::Unsupported(format!(
            "SPX belum bisa dilacak dari bot (tidak ada endpoint publik tanpa login). Lacak di https://spx.co.id atau aplikasi Shopee dengan resi `{resi}`."
        ))),
        Courier::Wahana => Err(TrackErr::Unsupported(format!(
            "Wahana belum bisa dilacak dari bot. Lacak di https://www.wahana.com/tracking dengan resi `{resi}`."
        ))),
        Courier::Pos => Err(TrackErr::Unsupported(format!(
            "Pos Indonesia belum bisa dilacak dari bot (API-nya butuh key). Lacak di https://www.posindonesia.co.id/id/tracking dengan resi `{resi}`."
        ))),
    }
}

async fn cek_resi(ctx: &Ctx) -> anyhow::Result<()> {
    let Some(parsed) = parse_resi_args(&ctx.args) else {
        return ctx
            .reply(
                "📦 *CEK RESI*\n\nFormat: `.cekresi [kurir] <no resi> [4/5 digit HP]`\nContoh:\n• `.cekresi JP1234567890`\n• `.cekresi jne 0123456789012345 12345`\n• `.cekresi sicepat 001234567890`\n\nKurir: jne, jnt, sicepat, anteraja, idexpress, ninja, lion, spx, wahana, pos.\nTanpa nama kurir, bot menebak dari format resi.",
            )
            .await;
    };
    ctx.reply("⏳ Melacak paket...").await?;
    let candidates: Vec<Courier> = if let Some(c) = parsed.courier {
        vec![c]
    } else if let Some(c) = detect_courier(&parsed.resi) {
        vec![c]
    } else {
        // Ambigu: coba kurir ber-endpoint publik satu per satu.
        vec![
            Courier::Jnt,
            Courier::Ninja,
            Courier::Anteraja,
            Courier::Idexpress,
            Courier::Lion,
            Courier::Sicepat,
            Courier::Jne,
        ]
    };
    let mut errors: Vec<String> = Vec::new();
    for courier in candidates {
        match track_one(courier, &parsed.resi, &parsed.phone).await {
            Ok(t) => return ctx.reply(format_tracking(&t)).await,
            Err(e @ TrackErr::NeedPhone(_)) => return ctx.reply(e.msg()).await,
            Err(e @ TrackErr::Unsupported(_)) => return ctx.reply(e.msg()).await,
            Err(e) => errors.push(format!("{}: {}", courier.name(), e.msg())),
        }
    }
    ctx.reply(format!(
        "❌ Resi `{}` tidak ditemukan.\n\n{}",
        parsed.resi,
        trunc(&errors.join("\n"), 1500)
    ))
    .await
}

// ---------------------------------------------------------------- cari HP

#[derive(Debug, Clone, PartialEq)]
pub struct HpHit {
    pub title: String,
    pub url: String,
    pub image: String,
}

/// Parse hasil pencarian Telset: kartu produk harga-spesifikasi.
pub fn parse_telset_search(html: &str) -> Vec<HpHit> {
    let mut hits: Vec<HpHit> = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("href=\"/harga-spesifikasi/") {
        let tail = &rest[pos + 6..];
        let Some(end) = tail.find('"') else { break };
        let path = &tail[..end];
        let after = &tail[end..];
        // Judul + gambar dari img alt/src di dalam kartu yang sama.
        let card = &after[..after.len().min(600)];
        let image = card
            .find("src=\"")
            .and_then(|p| {
                let t = &card[p + 5..];
                t.find('"').map(|e| t[..e].to_string())
            })
            .unwrap_or_default();
        let title = card
            .find("alt=\"")
            .and_then(|p| {
                let t = &card[p + 5..];
                t.find('"').map(|e| decode_entities(&t[..e]))
            })
            .unwrap_or_default();
        let url = format!("https://telset.id{path}");
        if !title.is_empty() && !hits.iter().any(|h| h.url == url) {
            hits.push(HpHit { title, url, image });
        }
        rest = after;
        if hits.len() >= 12 {
            break;
        }
    }
    hits
}

/// Skor kecocokan judul vs query; varian ekstra (pro/plus/5g/r)
/// yang tidak diminta kena penalti.
pub fn rank_hits(hits: Vec<HpHit>, query: &str) -> Vec<HpHit> {
    let q: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    let mut scored: Vec<(i32, usize, HpHit)> = hits
        .into_iter()
        .enumerate()
        .map(|(i, h)| {
            let title = h.title.to_lowercase();
            let mut score = 0i32;
            for tok in &q {
                if title.split_whitespace().any(|w| w == tok) {
                    score += 10;
                } else if title.contains(tok.as_str()) {
                    score += 4;
                }
            }
            for extra in ["pro", "plus", "ultra", "max", "lite", "neo", "5g", "4g", "r", "s", "fe"] {
                if title.split_whitespace().any(|w| w == extra) && !q.iter().any(|t| t == extra) {
                    score -= 6;
                }
            }
            (score, i, h)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, h)| h).collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HpDetail {
    pub name: String,
    pub price: String,
    pub specs: Vec<(String, String)>,
    pub image: String,
}

/// Ambil nilai label dari baris teks (label di satu baris, nilai berikutnya).
fn label_value(lines: &[String], labels: &[&str]) -> String {
    for (i, l) in lines.iter().enumerate() {
        if labels.iter().any(|x| l.eq_ignore_ascii_case(x)) {
            if let Some(next) = lines.get(i + 1) {
                if next.len() < 200 {
                    return next.clone();
                }
            }
        }
    }
    String::new()
}

/// Cari angka harga Rp pertama yang masuk akal (>= Rp100.000).
pub fn extract_rp_price(lines: &[String]) -> String {
    for l in lines {
        let mut rest = l.as_str();
        while let Some(pos) = rest.find("Rp") {
            let tail = rest[pos + 2..].trim_start();
            let num: String = tail
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let digits: String = num.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 6 {
                if let Ok(v) = digits.parse::<u64>() {
                    if v >= 100_000 {
                        return format!("Rp{}", format_idr(v));
                    }
                }
            }
            rest = &rest[pos + 2..];
        }
    }
    String::new()
}

pub fn format_idr(v: u64) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Parse halaman detail Telset.
pub fn parse_telset_detail(html: &str) -> HpDetail {
    let lines = html_lines(html);
    let name = html
        .find("property=\"og:title\" content=\"")
        .and_then(|p| {
            let t = &html[p + 29..];
            t.find('"').map(|e| decode_entities(&t[..e]))
        })
        .map(|t| {
            t.replace("Spesifikasi ", "")
                .replace(" Lengkap & Perbandingan | Telset.id", "")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let image = html
        .find("property=\"og:image\" content=\"")
        .and_then(|p| {
            let t = &html[p + 29..];
            t.find('"').map(|e| t[..e].to_string())
        })
        .unwrap_or_default();
    let mut specs: Vec<(String, String)> = Vec::new();
    let mut push = |label: &str, value: String| {
        if !value.is_empty() && !specs.iter().any(|(l, _)| l == label) {
            specs.push((label.to_string(), value));
        }
    };
    // Layar dari blok "Spesifikasi lengkap" / ringkasan.
    let layar = label_value(&lines, &["Layar"]);
    push("📱 Layar", layar);
    push("⚙️ Chipset", label_value(&lines, &["Chipset"]));
    let ramrom = label_value(&lines, &["RAM/ROM", "Memori"]);
    push("💾 RAM/Storage", ramrom);
    push("📷 Kamera", label_value(&lines, &["Kamera", "Kamera utama"]));
    let baterai = label_value(&lines, &["Baterai"]);
    let charge = label_value(&lines, &["Fast charge", "Pengisian"]);
    push(
        "🔋 Baterai",
        if charge.is_empty() || baterai.contains(&charge) {
            baterai
        } else {
            format!("{baterai} (fast charge {charge})")
        },
    );
    push("🤖 OS", label_value(&lines, &["OS", "Sistem operasi"]));
    push("⚖️ Bobot", label_value(&lines, &["Bobot"]));
    push("📶 NFC", label_value(&lines, &["NFC"]));
    // Harga: abaikan baris "belum tersedia".
    let price_lines: Vec<String> = lines
        .iter()
        .filter(|l| !l.to_lowercase().contains("belum tersedia"))
        .cloned()
        .collect();
    let price = extract_rp_price(&price_lines);
    HpDetail { name, price, specs, image }
}

/// Parse baris Price GSMArena dari tabel ttl/nfo.
pub fn parse_gsmarena_price(html: &str) -> String {
    let mut rest = html;
    while let Some(pos) = rest.find("class=\"ttl\"") {
        let tail = &rest[pos..];
        let label = tail
            .find('>')
            .and_then(|g| tail[g + 1..].find("</td>").map(|e| tail[g + 1..g + 1 + e].to_string()))
            .map(|raw| html_lines(&raw).join(" "))
            .unwrap_or_default();
        let after = &tail[tail.find("</td>").map(|p| p + 5).unwrap_or(tail.len())..];
        if label.trim().eq_ignore_ascii_case("Price") {
            if let Some(p) = after.find("class=\"nfo\">") {
                let t = &after[p + 12..];
                if let Some(e) = t.find("</td>") {
                    let lines = html_lines(&t[..e]);
                    return lines.join(" ");
                }
            }
            return String::new();
        }
        rest = after;
    }
    String::new()
}

async fn gsmarena_price(query: &str) -> String {
    let search = format!(
        "https://www.gsmarena.com/results.php3?sQuickSearch=yes&sName={}",
        url_encode(query)
    );
    let Ok((status, html)) = fetch_text(&search, None).await else {
        return String::new();
    };
    if status != 200 || html.contains("Turnstile") {
        return String::new();
    }
    // Link detail pertama *.php selain results.
    let mut rest = html.as_str();
    let mut detail_url = String::new();
    while let Some(pos) = rest.find("href=\"") {
        let tail = &rest[pos + 6..];
        let Some(end) = tail.find('"') else { break };
        let href = &tail[..end];
        if href.ends_with(".php") && !href.contains("results") && !href.contains('/') {
            detail_url = format!("https://www.gsmarena.com/{href}");
            break;
        }
        rest = &tail[end..];
    }
    if detail_url.is_empty() {
        return String::new();
    }
    match fetch_text(&detail_url, None).await {
        Ok((200, body)) if !body.contains("Turnstile") => parse_gsmarena_price(&body),
        _ => String::new(),
    }
}

/// Pisah query dan nomor pilihan di akhir: "redmi note 13 2" -> (query, 2).
/// Nomor hanya bila query tersisa >= 2 kata (biar "note 13" tidak kepotong).
pub fn parse_hp_query(args: &[String]) -> (String, usize) {
    if args.len() >= 3 {
        if let Ok(n) = args[args.len() - 1].parse::<usize>() {
            if (1..=9).contains(&n) {
                return (args[..args.len() - 1].join(" "), n);
            }
        }
    }
    (args.join(" "), 1)
}

async fn cari_hp(ctx: &Ctx) -> anyhow::Result<()> {
    let (query, pick) = parse_hp_query(&ctx.args);
    if query.trim().is_empty() {
        return ctx
            .reply("📱 *CARI HP*\n\nFormat: `.hp <nama hp>`\nContoh: `.hp redmi note 13`, `.hp galaxy a55`, `.hp iphone 15`\nHasil lain: `.hp redmi note 13 2`")
            .await;
    }
    ctx.reply("⏳ Mencari HP...").await?;
    let search_url = format!("https://telset.id/search?q={}", url_encode(&query));
    let (status, html) = fetch_text(&search_url, None)
        .await
        .map_err(|e| anyhow::anyhow!("Telset tidak bisa dihubungi: {e}"))?;
    if status != 200 {
        anyhow::bail!("Telset menolak pencarian (HTTP {status}), coba lagi nanti.");
    }
    let hits = rank_hits(parse_telset_search(&html), &query);
    if hits.is_empty() {
        return ctx
            .reply(format!(
                "❌ HP *{query}* tidak ditemukan di Telset. Coba nama lebih spesifik, mis. `.hp samsung galaxy a55`."
            ))
            .await;
    }
    let idx = (pick - 1).min(hits.len() - 1);
    let hit = &hits[idx];
    let (_, detail_html) = fetch_text(&hit.url, None)
        .await
        .map_err(|e| anyhow::anyhow!("Halaman Telset gagal diambil: {e}"))?;
    let mut detail = parse_telset_detail(&detail_html);
    if detail.name.is_empty() {
        detail.name = hit.title.clone();
    }
    if detail.image.is_empty() {
        detail.image = hit.image.clone();
    }
    let mut price_note = String::new();
    if detail.price.is_empty() {
        let gsm = gsmarena_price(&detail.name).await;
        if !gsm.is_empty() {
            detail.price = gsm;
            price_note = " (GSMArena)".into();
        }
    }
    let mut out = format!("📱 *{}*\n", detail.name);
    if detail.price.is_empty() {
        out.push_str("\n💰 Harga: belum tersedia di sumber");
    } else {
        out.push_str(&format!("\n💰 Harga: *{}*{}", detail.price, price_note));
    }
    for (label, value) in &detail.specs {
        out.push_str(&format!("\n{label}: {}", trunc(value, 140)));
    }
    out.push_str(&format!("\n\n🔗 {}", hit.url));
    if hits.len() > 1 {
        out.push_str("\n\n🔎 *Hasil lain:*");
        for (i, h) in hits.iter().enumerate().take(6) {
            if i == idx {
                continue;
            }
            out.push_str(&format!("\n{}. {} — `.hp {} {}`", i + 1, trunc(&h.title, 50), query, i + 1));
        }
    }
    let out = trunc(&out, 3500);
    // Foto bila ada: unduh, konversi ke JPEG (sumber webp), kirim caption.
    if !detail.image.is_empty() {
        if let Ok(bytes) = scrape::download_bytes(&detail.image, 5 * 1024 * 1024).await {
            let jpeg = image::load_from_memory(&bytes).ok().and_then(|img| {
                let mut buf = std::io::Cursor::new(Vec::new());
                img.to_rgb8()
                    .write_to(&mut buf, image::ImageFormat::Jpeg)
                    .ok()
                    .map(|_| buf.into_inner())
            });
            if let Some(jpeg) = jpeg {
                if setup::send_image(ctx.client(), ctx.chat(), jpeg, Some(&out))
                    .await
                    .is_ok()
                {
                    return Ok(());
                }
            }
        }
    }
    ctx.reply(out).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_vector() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn detect_dan_parse_args() {
        assert_eq!(detect_courier("JP1234567890"), Some(Courier::Jnt));
        assert_eq!(detect_courier("SPXID123456789012"), Some(Courier::Spx));
        assert_eq!(detect_courier("NLIDRP0001897447"), Some(Courier::Ninja));
        assert_eq!(detect_courier("IDD123456789012"), Some(Courier::Idexpress));
        assert_eq!(detect_courier("11LP1234567890"), Some(Courier::Lion));
        assert_eq!(detect_courier("10001234567890"), Some(Courier::Anteraja));
        assert_eq!(detect_courier("001234567890"), Some(Courier::Sicepat));
        assert_eq!(detect_courier("P2401110098123"), Some(Courier::Pos));
        assert_eq!(detect_courier("0123456789012345"), None);
        let a = parse_resi_args(&["jne".into(), "0123456789012345".into(), "12345".into()]).unwrap();
        assert_eq!(a.courier, Some(Courier::Jne));
        assert_eq!(a.phone, "12345");
        let b = parse_resi_args(&["JP1234567890".into()]).unwrap();
        assert_eq!(b.courier, None);
        assert_eq!(b.resi, "JP1234567890");
    }

    #[test]
    fn mask_privasi() {
        assert_eq!(mask_name("Budi Santoso"), "Budi S***");
        assert_eq!(
            mask_address("Jl. Merdeka No. 1, RT 02, Kota Bandung, Jawa Barat 40115"),
            "Kota Bandung"
        );
    }

    #[test]
    fn parse_ninja_fixture() {
        let json: Value = serde_json::from_str(
            r#"{"trackingId":"NLIDRP1","granularStatus":"on_vehicle_for_delivery","serviceType":"Standard","to":{"name":"Budi Santoso","city":"Bandung","address1":"Jl. X"},"events":[{"time":"2026-12-19T08:00:00Z","description":"Parcel picked up","location":"Jakarta"},{"time":"2026-12-20T09:00:00Z","description":"Out for delivery","location":"Bandung"}]}"#,
        )
        .unwrap();
        let t = parse_ninja(&json, "NLIDRP1").unwrap();
        assert_eq!(t.destination, "Bandung");
        assert_eq!(t.history[0].desc, "Out for delivery");
        assert!(format_tracking(&t).contains("Budi S***"));
        assert!(!format_tracking(&t).contains("Jl. X"));
    }

    #[test]
    fn parse_lion_anteraja_idexpress_fixture() {
        let lion: Value = serde_json::from_str(
            r#"{"data":[{"is_exist":true,"stt_id":"11LP1","product_type":"REG","current_status":"DELIVERED","destination":"Kota Surabaya","receiver":"Ani Wijaya","histories":[{"created_at":"2026-12-19 08:00","message":"Picked up","location":"Jakarta"},{"created_at":"2026-12-20 10:00","message":"Delivered","location":"Surabaya"}]}]}"#,
        )
        .unwrap();
        let t = parse_lion(&lion, "11LP1").unwrap();
        assert!(t.status.contains("Terkirim"));
        assert_eq!(t.history[0].desc, "Delivered");

        let ant: Value = serde_json::from_str(
            r#"{"status":200,"content":[{"detail":{"finalStatus":"ON_DELIVERY","serviceCode":"REG","receiver":{"name":"Citra Dewi","city":"Depok","address":"Jl. Y No 2, Depok"}},"history":[{"dateTime":"2026-12-20 07:00","message":{"id":"Satria sedang mengantar paket"},"hub_name":"Depok"}]}]}"#,
        )
        .unwrap();
        let t = parse_anteraja(&ant, "10001").unwrap();
        assert_eq!(t.destination, "Depok");
        assert!(t.status.contains("diantar"));

        let ide: Value = serde_json::from_str(
            r#"{"code":0,"data":[{"waybillNo":"IDD1","serviceType":"03","recipientName":"Dedi","recipientCityName":"Semarang","recipientDistrictName":"Tembalang","scanLineVOS":[{"recordTime":"2026-12-20 08:00","operationBranchName":"Semarang","courierName":"Kurir A"}]}]}"#,
        )
        .unwrap();
        let t = parse_idexpress(&ide, "IDD1").unwrap();
        assert_eq!(t.service, "iDlite");
        assert_eq!(t.destination, "Tembalang, Semarang");
    }

    #[test]
    fn parse_jnt_sicepat_fixture() {
        let jnt: Value = serde_json::from_str(
            r#"{"data":[{"serviceType":"EZ","signer":"Eka","details":[{"scanTime":"2026-12-20 09:00","status":"Delivered","scanNetworkName":"Bandung","customerTracking":"Paket telah terkirim"},{"scanTime":"2026-12-19 09:00","status":"On Process","scanNetworkName":"Jakarta","nextSite":"Bandung"}]}]}"#,
        )
        .unwrap();
        let t = parse_jnt(&jnt, "JP1").unwrap();
        assert_eq!(t.history[0].desc, "Paket telah terkirim");
        assert!(t.history[1].desc.contains("menuju Bandung"));

        let sic: Value = serde_json::from_str(
            r#"{"data":{"sicepat":{"status":{"code":200},"result":{"service":"REG","receiver_name":"Fajar","receiver_address":"Jl. Z, Kota Malang, Jawa Timur","last_status":{"status":"DELIVERED"},"track_history":[{"date_time":"2026-12-19 08:00","city":"Jakarta"},{"date_time":"2026-12-20 11:00","city":"Malang","receiver_name":"Fajar"}]}}}}"#,
        )
        .unwrap();
        let t = parse_sicepat(&sic, "001").unwrap();
        assert_eq!(t.destination, "Kota Malang");
        assert!(t.history[0].desc.contains("Diterima"));
    }

    #[test]
    fn telset_search_rank_detail() {
        let html = r#"
        <a class="search-product-card" href="/harga-spesifikasi/xiaomi/xiaomi-redmi-note-13r-pro-256gb"><div><img src="https://img/1.webp" alt="Xiaomi Redmi Note 13R Pro"></div></a>
        <a class="search-product-card" href="/harga-spesifikasi/xiaomi/xiaomi-redmi-note-13-128gb"><div><img src="https://img/2.webp" alt="Xiaomi Redmi Note 13"></div></a>
        <a class="search-product-card" href="/harga-spesifikasi/xiaomi/xiaomi-redmi-note-13-pro-128gb"><div><img src="https://img/3.webp" alt="Xiaomi Redmi Note 13 Pro"></div></a>"#;
        let hits = rank_hits(parse_telset_search(html), "redmi note 13");
        assert_eq!(hits[0].title, "Xiaomi Redmi Note 13");

        let detail_html = r#"<html><head>
        <meta property="og:title" content="Spesifikasi Xiaomi Redmi Note 13 Lengkap &amp; Perbandingan | Telset.id">
        <meta property="og:image" content="https://img/2.webp"></head><body>
        <div>Xiaomi Redmi Note 13</div><div>Rp2.399.000</div>
        <div>Chipset</div><div>Snapdragon 685 (6 nm)</div>
        <div>RAM/ROM</div><div>8 GB / 256 GB</div>
        <div>Kamera</div><div>108 MP</div>
        <div>Baterai</div><div>5000 mAh</div>
        <div>Fast charge</div><div>33W</div>
        <div>OS</div><div>Android 13, HyperOS</div>
        <div>Layar</div><div>6,67 inci, 120 Hz</div>
        </body></html>"#;
        let d = parse_telset_detail(detail_html);
        assert_eq!(d.name, "Xiaomi Redmi Note 13");
        assert_eq!(d.price, "Rp2.399.000");
        assert!(d.specs.iter().any(|(l, v)| l.contains("Chipset") && v.contains("Snapdragon")));
        assert!(d.specs.iter().any(|(l, v)| l.contains("Baterai") && v.contains("33W")));
    }

    #[test]
    fn harga_helpers() {
        assert_eq!(format_idr(2399000), "2.399.000");
        assert_eq!(
            extract_rp_price(&["Harga Rp 1.199.000 di toko".into()]),
            "Rp1.199.000"
        );
        assert_eq!(extract_rp_price(&["Rp22 saja".into()]), "");
        let gsm = r#"<td class="ttl"><a>Price</a></td><td class="nfo">About 200 EUR</td>"#;
        assert_eq!(parse_gsmarena_price(gsm), "About 200 EUR");
        assert_eq!(parse_hp_query(&["redmi".into(), "note".into(), "13".into()]).1, 1);
        assert_eq!(
            parse_hp_query(&["redmi".into(), "note".into(), "13".into(), "2".into()]),
            ("redmi note 13".to_string(), 2)
        );
    }
}
