//! .cfotolive: video -> foto live (Motion Photo).
//! User reply video atau kirim video dengan caption .cfotolive, bot
//! membalas gambar JPEG ber-metadata XMP Motion Photo dengan byte MP4
//! ditempel di belakangnya, format yang dikenali galeri Android /
//! Google Photos dan badge live photo WhatsApp.
//!
//! Batas: input maks 20 MB, durasi dipotong maks 10 detik, resolusi
//! maks 1080p, audio dibuang (motion photo memang bisu), hasil maks
//! 15 MB. Apakah WhatsApp mempertahankan motion photo yang dikirim
//! lewat whatsapp-rust menunggu tes klien; format filenya sendiri
//! mengikuti spesifikasi Motion Photo 1.0 Google.

use std::path::PathBuf;
use std::process::Stdio;

use tokio::process::Command;

use crate::lib::handle::Ctx;
use crate::lib::setup;

const MAX_INPUT_BYTES: usize = 20 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 15 * 1024 * 1024;
const MAX_DURATION_SECS: u32 = 10;
/// Poster diambil di 0,5 detik biar tidak kena frame hitam pembuka.
const POSTER_AT_SECS: &str = "0.5";
const POSTER_TIMESTAMP_US: u64 = 500_000;

pub async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    // Target: video yang di-reply, atau video itu sendiri bila
    // perintah datang sebagai caption (pola .sticker).
    let (target_msg, mime) = match &ctx.m.quoted {
        Some(q) => (q.message.clone(), setup::media_mimetype(&q.message)),
        None => (
            (*ctx.m.message).clone(),
            setup::media_mimetype(&ctx.m.message),
        ),
    };
    if !mime.contains("video") {
        return ctx
            .reply(
                "❌ .cfotolive hanya untuk video!\n\nCara penggunaan:\n1. Kirim video dengan caption .cfotolive\n2. Atau reply video dengan .cfotolive",
            )
            .await;
    }
    ctx.reply("🔄 Mengubah video jadi foto live...").await?;
    let result = async {
        let media = download_target(ctx, &target_msg).await?;
        if media.len() > MAX_INPUT_BYTES {
            anyhow::bail!(
                "video terlalu besar ({:.1} MB), maks {} MB",
                media.len() as f64 / 1_048_576.0,
                MAX_INPUT_BYTES / 1_048_576
            );
        }
        let live = video_to_motion_photo(&media).await?;
        if live.len() > MAX_OUTPUT_BYTES {
            anyhow::bail!(
                "hasil foto live terlalu besar ({:.1} MB), coba video lebih pendek",
                live.len() as f64 / 1_048_576.0
            );
        }
        setup::send_image(
            ctx.client(),
            ctx.chat(),
            live,
            Some("✅ Foto Live — tekan & tahan fotonya buat memutar"),
        )
        .await?;
        anyhow::Ok(())
    }
    .await;
    if let Err(e) = result {
        eprintln!("[cfotolive] gagal convert: {e:#}");
        let mut msg = format!("❌ Gagal convert: {e}");
        msg.truncate(300);
        return ctx.reply(msg).await;
    }
    Ok(())
}

/// Unduh media target; bila salinan quoted tidak membawa kunci
/// unduhan, coba pesan asli dari cache bot (pola .toimg).
async fn download_target(
    ctx: &Ctx,
    target: &whatsapp_rust::waproto::whatsapp::Message,
) -> anyhow::Result<Vec<u8>> {
    match setup::download_media(ctx.client(), target).await {
        Ok(bytes) if !bytes.is_empty() => Ok(bytes),
        first => {
            if let Some(q) = &ctx.m.quoted {
                if !q.id.is_empty() {
                    if let Some(cached) =
                        ctx.state.peek_cached_message(&ctx.m.chat.to_string(), &q.id)
                    {
                        if let Ok(bytes) =
                            setup::download_media(ctx.client(), &cached.message).await
                        {
                            if !bytes.is_empty() {
                                return Ok(bytes);
                            }
                        }
                    }
                }
            }
            match first {
                Ok(_) => anyhow::bail!("media hasil unduhan kosong"),
                Err(e) => Err(anyhow::anyhow!("gagal mengunduh media: {e}")),
            }
        }
    }
}

/// Folder temp yang selalu dibersihkan saat drop, sukses atau gagal.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> anyhow::Result<Self> {
        let unique = format!(
            "asuma-fotolive-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SCALE_1080P: &str = "scale=w='min(1920,iw)':h='min(1080,ih)':force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2";

/// Video (byte apa adanya dari WhatsApp) -> Motion Photo utuh.
async fn video_to_motion_photo(video: &[u8]) -> anyhow::Result<Vec<u8>> {
    let tmp = TempDir::new()?;
    let input = tmp.0.join("input.bin");
    let poster = tmp.0.join("poster.jpg");
    let clip = tmp.0.join("clip.mp4");
    tokio::fs::write(&input, video).await?;

    // Poster di 0,5 dtk; video sangat pendek bisa tidak punya frame
    // di situ, jadi mundur ke frame pertama.
    let (poster_bytes, timestamp_us) = match ffmpeg_file(&[
        "-ss",
        POSTER_AT_SECS,
        "-i",
        path_str(&input),
        "-frames:v",
        "1",
        "-vf",
        SCALE_1080P,
        "-q:v",
        "3",
        path_str(&poster),
    ])
    .await
    {
        Ok(()) => (tokio::fs::read(&poster).await?, POSTER_TIMESTAMP_US),
        Err(_) => {
            ffmpeg_file(&[
                "-i",
                path_str(&input),
                "-frames:v",
                "1",
                "-vf",
                SCALE_1080P,
                "-q:v",
                "3",
                path_str(&poster),
            ])
            .await?;
            (tokio::fs::read(&poster).await?, 0)
        }
    };

    // Klip MP4 H.264 kompatibel: maks 10 dtk, 1080p, 30fps, tanpa
    // audio, bitrate dibatasi biar ukuran akhir wajar buat WhatsApp.
    let duration = MAX_DURATION_SECS.to_string();
    let vf = format!("{SCALE_1080P},fps=30");
    ffmpeg_file(&[
        "-i",
        path_str(&input),
        "-t",
        &duration,
        "-vf",
        &vf,
        "-an",
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "23",
        "-maxrate",
        "4M",
        "-bufsize",
        "8M",
        "-pix_fmt",
        "yuv420p",
        "-movflags",
        "+faststart",
        path_str(&clip),
    ])
    .await?;
    let mp4 = tokio::fs::read(&clip).await?;
    build_motion_photo(&poster_bytes, &mp4, timestamp_us)
}

fn path_str(p: &std::path::Path) -> &str {
    p.to_str().expect("path temp selalu UTF-8")
}

/// Jalankan ffmpeg file-ke-file, timeout 120 dtk (pola core::media).
async fn ffmpeg_file(args: &[&str]) -> anyhow::Result<()> {
    let child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| anyhow::anyhow!("ffmpeg tidak tersedia: {e}"))?;
    let output =
        match tokio::time::timeout(std::time::Duration::from_secs(120), child.wait_with_output())
            .await
        {
            Ok(out) => out?,
            Err(_) => anyhow::bail!("ffmpeg timeout (>120 detik)"),
        };
    if !output.status.success() {
        anyhow::bail!(
            "ffmpeg gagal: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Paket XMP Motion Photo 1.0 + field legacy MicroVideo untuk
/// galeri lama. Item Primary Length=0 artinya sisa file sebelum
/// item berikutnya, sesuai contoh spesifikasi Google.
fn xmp_packet(mp4_len: usize, presentation_timestamp_us: u64) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" xmlns:Container="http://ns.google.com/photos/1.0/container/" xmlns:Item="http://ns.google.com/photos/1.0/container/item/" GCamera:MotionPhoto="1" GCamera:MotionPhotoVersion="1" GCamera:MotionPhotoPresentationTimestampUs="{presentation_timestamp_us}" GCamera:MicroVideo="1" GCamera:MicroVideoVersion="1" GCamera:MicroVideoOffset="{mp4_len}" GCamera:MicroVideoPresentationTimestampUs="{presentation_timestamp_us}"><Container:Directory><rdf:Seq><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0" Item:Padding="0"/></rdf:li><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{mp4_len}"/></rdf:li></rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}

/// Rakit Motion Photo: JPEG poster + segmen APP1 XMP tepat setelah
/// SOI + byte MP4 ditempel setelah EOI JPEG. XMP lama di poster
/// dibuang dulu supaya tidak ada dua paket yang bertabrakan.
fn build_motion_photo(
    jpeg: &[u8],
    mp4: &[u8],
    presentation_timestamp_us: u64,
) -> anyhow::Result<Vec<u8>> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        anyhow::bail!("poster bukan JPEG valid");
    }
    if mp4.len() < 8 || &mp4[4..8] != b"ftyp" {
        anyhow::bail!("klip hasil convert bukan MP4 valid");
    }
    let still = strip_xmp_segments(jpeg);
    let xmp = xmp_packet(mp4.len(), presentation_timestamp_us);
    // APP1: marker 2 byte + panjang 2 byte (termasuk byte panjang
    // itu sendiri) + identifier XMP + paket XMP.
    let payload_len = 29 + xmp.len();
    let segment_len = payload_len + 2;
    if segment_len > u16::MAX as usize {
        anyhow::bail!("paket XMP terlalu besar");
    }
    let mut out = Vec::with_capacity(still.len() + 2 + segment_len + mp4.len());
    out.extend_from_slice(&still[..2]); // SOI
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&(segment_len as u16).to_be_bytes());
    out.extend_from_slice(b"http://ns.adobe.com/xap/1.0/\0");
    out.extend_from_slice(xmp.as_bytes());
    out.extend_from_slice(&still[2..]);
    out.extend_from_slice(mp4);
    Ok(out)
}

/// Buang segmen APP1 XMP yang sudah ada di JPEG (segmen lain, mis.
/// JFIF/EXIF, dipertahankan). Berhenti memindai di SOS karena
/// setelah itu data scan bisa mengandung byte mirip marker.
fn strip_xmp_segments(jpeg: &[u8]) -> Vec<u8> {
    const XMP_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
    let mut out = Vec::with_capacity(jpeg.len());
    out.extend_from_slice(&jpeg[..2]); // SOI
    let mut i = 2;
    while i + 4 <= jpeg.len() {
        if jpeg[i] != 0xFF {
            break;
        }
        let marker = jpeg[i + 1];
        if marker == 0xDA {
            break; // SOS: sisa file data scan + EOI, salin apa adanya
        }
        // Marker tanpa payload: RSTn, SOI, EOI, TEM.
        if (0xD0..=0xD9).contains(&marker) || marker == 0x01 {
            out.extend_from_slice(&jpeg[i..i + 2]);
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        if len < 2 || i + 2 + len > jpeg.len() {
            break;
        }
        let segment = &jpeg[i..i + 2 + len];
        let is_xmp = marker == 0xE1
            && segment.len() >= 4 + XMP_ID.len()
            && &segment[4..4 + XMP_ID.len()] == XMP_ID;
        if !is_xmp {
            out.extend_from_slice(segment);
        }
        i += 2 + len;
    }
    out.extend_from_slice(&jpeg[i..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_jpeg() -> Vec<u8> {
        let img = image::RgbImage::from_pixel(16, 16, image::Rgb([200, 30, 30]));
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, image::ImageFormat::Jpeg)
            .unwrap();
        buf.into_inner()
    }

    fn sample_mp4() -> Vec<u8> {
        let mut mp4 = Vec::new();
        mp4.extend_from_slice(&24u32.to_be_bytes());
        mp4.extend_from_slice(b"ftypisom");
        mp4.extend_from_slice(&[0, 0, 2, 0]);
        mp4.extend_from_slice(b"isomiso2");
        mp4.extend_from_slice(&[0xAB; 100]);
        mp4
    }

    #[test]
    fn motion_photo_struktur_valid() {
        let jpeg = sample_jpeg();
        let mp4 = sample_mp4();
        let out = build_motion_photo(&jpeg, &mp4, 500_000).unwrap();

        // Tetap JPEG valid dan bisa dibuka decoder gambar.
        assert_eq!(&out[..2], &[0xFF, 0xD8]);
        let still_len = out.len() - mp4.len();
        let decoded = image::load_from_memory(&out[..still_len]).unwrap();
        assert_eq!(decoded.width(), 16);

        // MP4 utuh di ekor, mulai tepat di ukuran file - Item:Length.
        assert_eq!(&out[still_len..], &mp4[..]);
        assert_eq!(&out[still_len + 4..still_len + 8], b"ftyp");

        // XMP ada dengan field wajib dan length yang benar.
        let text = String::from_utf8_lossy(&out[..still_len]);
        assert!(text.contains("http://ns.adobe.com/xap/1.0/\0"));
        assert!(text.contains(r#"GCamera:MotionPhoto="1""#));
        assert!(text.contains(r#"GCamera:MotionPhotoVersion="1""#));
        assert!(text.contains(r#"GCamera:MotionPhotoPresentationTimestampUs="500000""#));
        assert!(text.contains(&format!(r#"GCamera:MicroVideoOffset="{}""#, mp4.len())));
        assert!(text.contains(r#"Item:Semantic="Primary""#));
        assert!(text.contains(r#"Item:Mime="image/jpeg""#));
        assert!(text.contains(r#"Item:Semantic="MotionPhoto""#));
        assert!(text.contains(r#"Item:Mime="video/mp4""#));
        assert!(text.contains(&format!(r#"Item:Length="{}""#, mp4.len())));

        // Panjang segmen APP1 konsisten dengan isi sebenarnya.
        assert_eq!(&out[2..4], &[0xFF, 0xE1]);
        let seg_len = u16::from_be_bytes([out[4], out[5]]) as usize;
        let seg_end = 4 + seg_len;
        assert!(out[..seg_end]
            .windows(b"</x:xmpmeta>".len())
            .any(|w| w == b"</x:xmpmeta>"));
        // Byte tepat setelah segmen adalah marker JPEG berikutnya.
        assert_eq!(out[seg_end], 0xFF);
    }

    #[test]
    fn xmp_lama_diganti_bukan_dobel() {
        let jpeg = sample_jpeg();
        let mp4 = sample_mp4();
        let once = build_motion_photo(&jpeg, &mp4, 0).unwrap();
        // Bangun ulang dari still yang sudah ber-XMP: paket lama
        // harus dibuang, bukan ditumpuk.
        let still = &once[..once.len() - mp4.len()];
        let twice = build_motion_photo(still, &mp4, 0).unwrap();
        let text = String::from_utf8_lossy(&twice);
        assert_eq!(text.matches("GCamera:MotionPhoto=\"1\"").count(), 1);
        assert_eq!(twice.len(), once.len());
    }

    #[test]
    fn input_rusak_ditolak() {
        assert!(build_motion_photo(b"bukan jpeg", &sample_mp4(), 0).is_err());
        assert!(build_motion_photo(&sample_jpeg(), b"bukan mp4 sama sekali", 0).is_err());
    }
}
