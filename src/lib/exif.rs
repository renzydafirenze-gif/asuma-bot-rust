//! Porting writeExif src/lib/exif.js: sematkan metadata sticker pack
//! (pack id/name/publisher) sebagai chunk EXIF di file WebP.
//! Implementasi murni Rust (pengganti node-webpmux).

/// Sisipkan chunk EXIF ke WebP. Mengembalikan None bila bukan WebP valid.
pub fn write_exif(webp: &[u8], packname: &str, author: &str) -> Option<Vec<u8>> {
    if webp.len() < 20 || &webp[0..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return None;
    }
    let json = serde_json::json!({
        "sticker-pack-id": "https://asuma.my.id",
        "sticker-pack-name": packname,
        "sticker-pack-publisher": author,
        "emojis": [""],
    })
    .to_string();
    // Header EXIF gaya node-webpmux: II*\0 + offset IFD + tag 0x5741 (UserComment-ish)
    // berisi JSON. WhatsApp membaca JSON ini untuk nama pack/author.
    let mut exif = Vec::new();
    exif.extend_from_slice(b"II*\x00\x08\x00\x00\x00");
    exif.extend_from_slice(&[0x01, 0x00]); // 1 entry
    exif.extend_from_slice(&[0x41, 0x57]); // tag 0x5741
    exif.extend_from_slice(&[0x07, 0x00]); // type undefined
    exif.extend_from_slice(&(json.len() as u32).to_le_bytes());
    exif.extend_from_slice(&22u32.to_le_bytes()); // offset data
    exif.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // next IFD
    exif.extend_from_slice(json.as_bytes());

    // Buang chunk EXIF lama bila ada, kumpulkan chunk lain.
    let mut chunks: Vec<u8> = Vec::new();
    let mut pos = 12usize;
    let mut has_vp8x = false;
    while pos + 8 <= webp.len() {
        let fourcc = &webp[pos..pos + 4];
        let size = u32::from_le_bytes(webp[pos + 4..pos + 8].try_into().ok()?) as usize;
        let end = pos + 8 + size + (size % 2);
        if end > webp.len() {
            return None;
        }
        if fourcc == b"VP8X" {
            has_vp8x = true;
            let mut chunk = webp[pos..end].to_vec();
            // Set flag EXIF (bit 0x08 pada byte flags VP8X).
            if chunk.len() > 8 {
                chunk[8] |= 0x08;
            }
            chunks.extend_from_slice(&chunk);
        } else if fourcc != b"EXIF" {
            chunks.extend_from_slice(&webp[pos..end]);
        }
        pos = end;
    }
    if !has_vp8x {
        // WebP sederhana (VP8/VP8L) tanpa VP8X: bungkus ulang tidak aman
        // dilakukan di sini; kembalikan asli tanpa EXIF.
        return None;
    }
    // Tambah chunk EXIF di akhir.
    chunks.extend_from_slice(b"EXIF");
    chunks.extend_from_slice(&(exif.len() as u32).to_le_bytes());
    chunks.extend_from_slice(&exif);
    if exif.len() % 2 == 1 {
        chunks.push(0);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((4 + chunks.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&chunks);
    Some(out)
}
