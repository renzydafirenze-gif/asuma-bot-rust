//! Porting helper socket src/lib/setup.js yang dipakai plugin Asuma:
//! sendText, sendMedia, sendFileUrl, sendAudio, sendImageAsSticker,
//! sendVideoAsSticker, downloadMediaMessage, getFile.

use std::sync::Arc;

use whatsapp_rust::media::{self, AudioOptions, DocumentOptions, ImageOptions, VideoOptions};
use whatsapp_rust::prelude::*;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::wacore::download::MediaType;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::waproto::protobuf::MessageField;

use crate::lib::exif;

pub async fn send_text(client: &Arc<Client>, jid: &Jid, text: &str) -> anyhow::Result<()> {
    client
        .send_message(jid.clone(), wa::Message::text(text.to_string()))
        .await?;
    Ok(())
}

/// Saring daftar mention: hanya JID yang benar-benar disebut
/// sebagai `@<nomor>` di teks yang boleh memicu notifikasi.
/// Ini pagar pengaman anti tag-all tidak sengaja (insiden grup APB
/// 2026-12-21): daftar peserta grup yang bocor ke helper ini tidak
/// akan men-tag siapa pun bila teksnya tidak menyebut mereka.
/// Mention tersembunyi yang memang disengaja hanya lewat
/// `send_text_tagall` (perintah .hidetag/.tagall/.totag eksplisit).
pub fn filter_mentions_in_text(text: &str, mentions: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for jid in mentions {
        let user = jid.split('@').next().unwrap_or("");
        if user.is_empty() || out.contains(&jid) {
            continue;
        }
        // `@<nomor>` harus utuh: karakter sesudahnya bukan digit
        // (agar @628123 tidak cocok dengan @6281234).
        let needle = format!("@{user}");
        let mut start = 0;
        let mut found = false;
        while let Some(pos) = text[start..].find(&needle) {
            let after = start + pos + needle.len();
            if !text[after..].starts_with(|c: char| c.is_ascii_digit()) {
                found = true;
                break;
            }
            start += pos + 1;
        }
        if found {
            out.push(jid);
        }
    }
    out
}

pub async fn send_text_mentions(
    client: &Arc<Client>,
    jid: &Jid,
    text: &str,
    mentions: Vec<String>,
) -> anyhow::Result<()> {
    let mentions = filter_mentions_in_text(text, mentions);
    send_text_mentions_unchecked(client, jid, text, mentions).await
}

/// Tag semua member secara SENGAJA (mention tersembunyi, teks tidak
/// perlu menyebut @nomor). HANYA untuk perintah eksplisit
/// .hidetag/.tagall/.totag/.ht dan aliasnya — jangan dipakai jalur
/// lain, ini persis perilaku tag-all.
pub async fn send_text_tagall(
    client: &Arc<Client>,
    jid: &Jid,
    text: &str,
    mentions: Vec<String>,
) -> anyhow::Result<()> {
    send_text_mentions_unchecked(client, jid, text, mentions).await
}

async fn send_text_mentions_unchecked(
    client: &Arc<Client>,
    jid: &Jid,
    text: &str,
    mentions: Vec<String>,
) -> anyhow::Result<()> {
    let mut context = wa::ContextInfo::default();
    context.mentioned_jid = mentions;
    let mut ext = wa::message::ExtendedTextMessage::default();
    ext.text = Some(text.to_string());
    ext.context_info = MessageField::some(context);
    let mut msg = wa::Message::default();
    msg.extended_text_message = MessageField::some(ext);
    client.send_message(jid.clone(), msg).await?;
    Ok(())
}

pub async fn send_image(
    client: &Arc<Client>,
    jid: &Jid,
    bytes: Vec<u8>,
    caption: Option<&str>,
) -> anyhow::Result<()> {
    let upload = client
        .upload(bytes, MediaType::Image, UploadOptions::default())
        .await?;
    let mut opts = ImageOptions::default();
    if let Some(c) = caption {
        opts = opts.with_caption(c);
    }
    client
        .send_message(jid.clone(), media::image_message(upload, opts))
        .await?;
    Ok(())
}

/// Kirim gambar + caption dengan mention yang disaring
/// `filter_mentions_in_text` (pagar anti tag-all yang sama dengan
/// send_text_mentions): hanya JID yang disebut `@<nomor>` di
/// caption yang memicu notifikasi.
pub async fn send_image_mentions(
    client: &Arc<Client>,
    jid: &Jid,
    bytes: Vec<u8>,
    caption: &str,
    mentions: Vec<String>,
) -> anyhow::Result<()> {
    let upload = client
        .upload(bytes, MediaType::Image, UploadOptions::default())
        .await?;
    let opts = ImageOptions::default().with_caption(caption);
    let msg = attach_image_mentions(media::image_message(upload, opts), caption, mentions);
    client.send_message(jid.clone(), msg).await?;
    Ok(())
}

/// Pasang context_info.mentioned_jid hasil saringan ke pesan
/// gambar. Dipisah agar bisa diuji tanpa jaringan.
fn attach_image_mentions(
    mut msg: wa::Message,
    caption: &str,
    mentions: Vec<String>,
) -> wa::Message {
    let mentions = filter_mentions_in_text(caption, mentions);
    if !mentions.is_empty() {
        if let Some(img) = msg.image_message.as_option_mut() {
            let mut context = wa::ContextInfo::default();
            context.mentioned_jid = mentions;
            img.context_info = MessageField::some(context);
        }
    }
    msg
}

pub async fn send_video(
    client: &Arc<Client>,
    jid: &Jid,
    bytes: Vec<u8>,
    caption: Option<&str>,
    gif_playback: bool,
) -> anyhow::Result<()> {
    let upload = client
        .upload(bytes, MediaType::Video, UploadOptions::default())
        .await?;
    let mut opts = VideoOptions::default();
    if let Some(c) = caption {
        opts = opts.with_caption(c);
    }
    if gif_playback {
        opts = opts.with_gif_playback(true);
    }
    client
        .send_message(jid.clone(), media::video_message(upload, opts))
        .await?;
    Ok(())
}

/// Satu item album WhatsApp (foto atau video).
pub enum AlbumItem {
    Image(Vec<u8>),
    Video(Vec<u8>),
}

/// Pesan induk album: Message.albumMessage (field 83) hanya
/// mengumumkan jumlah foto/video yang akan menyusul sebagai anak.
pub fn build_album_parent_message(image_count: u32, video_count: u32) -> wa::Message {
    let mut album = wa::message::AlbumMessage::default();
    album.expected_image_count = Some(image_count);
    album.expected_video_count = Some(video_count);
    let mut msg = wa::Message::default();
    msg.album_message = MessageField::some(album);
    msg
}

/// Bungkus pesan media jadi anak album: associatedChildMessage
/// (field 91) + messageContextInfo.messageAssociation
/// (MEDIA_ALBUM, parentMessageKey induk). Helper resmi wacore.
pub fn build_album_child_message(inner: wa::Message, parent_key: wa::MessageKey) -> wa::Message {
    whatsapp_rust::wacore::proto_helpers::wrap_as_album_child(inner, parent_key)
}

/// Kirim banyak foto/video sebagai satu album WhatsApp (bukan spam
/// satu-satu): pesan induk albumMessage, lalu tiap media sebagai
/// associatedChildMessage. Caption menempel di item pertama.
/// Album WhatsApp maks 30 item; lebih dari itu dipecah beberapa
/// album. Satu item saja dikirim biasa tanpa induk.
pub async fn send_album(
    client: &Arc<Client>,
    jid: &Jid,
    items: Vec<AlbumItem>,
    caption: Option<&str>,
) -> anyhow::Result<()> {
    const MAX_PER_ALBUM: usize = 30;
    if items.len() < 2 {
        return match items.into_iter().next() {
            Some(AlbumItem::Image(bytes)) => send_image(client, jid, bytes, caption).await,
            Some(AlbumItem::Video(bytes)) => {
                send_video(client, jid, bytes, caption, false).await
            }
            None => Ok(()),
        };
    }
    let mut items = items.into_iter().peekable();
    let mut first_album = true;
    while items.peek().is_some() {
        let chunk: Vec<AlbumItem> = items.by_ref().take(MAX_PER_ALBUM).collect();
        let image_count = chunk
            .iter()
            .filter(|i| matches!(i, AlbumItem::Image(_)))
            .count() as u32;
        let video_count = chunk.len() as u32 - image_count;
        // Upload semua anak bersamaan, kirim tetap berurutan.
        let mut set = tokio::task::JoinSet::new();
        for (i, item) in chunk.into_iter().enumerate() {
            let client = client.clone();
            set.spawn(async move {
                let (bytes, media_type) = match item {
                    AlbumItem::Image(b) => (b, MediaType::Image),
                    AlbumItem::Video(b) => (b, MediaType::Video),
                };
                let upload = client
                    .upload(bytes, media_type, UploadOptions::default())
                    .await?;
                anyhow::Ok((i, media_type, upload))
            });
        }
        let mut uploaded: Vec<Option<(MediaType, whatsapp_rust::upload::UploadResponse)>> =
            (0..(image_count + video_count) as usize).map(|_| None).collect();
        while let Some(joined) = set.join_next().await {
            let (i, media_type, upload) = joined??;
            uploaded[i] = Some((media_type, upload));
        }
        let parent = client
            .send_message(
                jid.clone(),
                build_album_parent_message(image_count, video_count),
            )
            .await?;
        let mut parent_key = wa::MessageKey::default();
        parent_key.remote_jid = Some(jid.to_string());
        parent_key.from_me = Some(true);
        parent_key.id = Some(parent.message_id.to_string());
        for (i, slot) in uploaded.into_iter().enumerate() {
            let (media_type, upload) =
                slot.ok_or_else(|| anyhow::anyhow!("upload album hilang"))?;
            let cap = if first_album && i == 0 { caption } else { None };
            let inner = match media_type {
                MediaType::Video => {
                    let mut opts = VideoOptions::default();
                    if let Some(c) = cap {
                        opts = opts.with_caption(c);
                    }
                    media::video_message(upload, opts)
                }
                _ => {
                    let mut opts = ImageOptions::default();
                    if let Some(c) = cap {
                        opts = opts.with_caption(c);
                    }
                    media::image_message(upload, opts)
                }
            };
            client
                .send_message(
                    jid.clone(),
                    build_album_child_message(inner, parent_key.clone()),
                )
                .await?;
        }
        first_album = false;
    }
    Ok(())
}

pub async fn send_document(
    client: &Arc<Client>,
    jid: &Jid,
    bytes: Vec<u8>,
    file_name: &str,
    mimetype: &str,
    caption: Option<&str>,
) -> anyhow::Result<()> {
    let upload = client
        .upload(bytes, MediaType::Document, UploadOptions::default())
        .await?;
    let mut opts = DocumentOptions::default()
        .with_mimetype(mimetype)
        .with_file_name(file_name);
    if let Some(c) = caption {
        opts = opts.with_caption(c);
    }
    client
        .send_message(jid.clone(), media::document_message(upload, opts))
        .await?;
    Ok(())
}

/// sendAudio JS: konversi ke Ogg/Opus via ffmpeg bila input bukan opus.
pub async fn send_audio(
    client: &Arc<Client>,
    jid: &Jid,
    bytes: Vec<u8>,
    ptt: bool,
) -> anyhow::Result<()> {
    let opus = crate::core::media::to_opus(bytes).await?;
    let upload = client
        .upload(opus, MediaType::Audio, UploadOptions::default())
        .await?;
    let mut opts = AudioOptions::default();
    opts = opts.with_ptt(ptt);
    client
        .send_message(jid.clone(), media::audio_message(upload, opts))
        .await?;
    Ok(())
}

/// sendImageAsSticker / sendVideoAsSticker JS: konversi WebP + EXIF pack.
pub async fn send_as_sticker(
    client: &Arc<Client>,
    jid: &Jid,
    bytes: Vec<u8>,
    packname: &str,
    author: &str,
) -> anyhow::Result<()> {
    let webp = crate::core::media::to_webp_sticker(bytes).await?;
    let webp = exif::write_exif(&webp, packname, author).unwrap_or(webp);
    let is_animated = crate::core::media::webp_is_animated(&webp);
    let upload = client
        .upload(webp, MediaType::Sticker, UploadOptions::default())
        .await?;
    let mut sticker = wa::message::StickerMessage::default();
    sticker.url = Some(upload.url.clone());
    sticker.direct_path = Some(upload.direct_path.clone());
    sticker.media_key = Some(upload.media_key.to_vec());
    sticker.file_sha256 = Some(upload.file_sha256.to_vec());
    sticker.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
    sticker.file_length = Some(upload.file_length);
    sticker.media_key_timestamp = Some(upload.media_key_timestamp);
    sticker.mimetype = Some("image/webp".to_string());
    sticker.is_animated = Some(is_animated);
    let mut msg = wa::Message::default();
    msg.sticker_message = MessageField::some(sticker);
    client.send_message(jid.clone(), msg).await?;
    Ok(())
}

/// downloadMediaMessage JS: unduh media dari sub-pesan mana pun.
pub async fn download_media(client: &Arc<Client>, msg: &wa::Message) -> anyhow::Result<Vec<u8>> {
    use whatsapp_rust::download::DownloadLimits;
    let base = msg.get_base_message();
    let limits = DownloadLimits::new(100 * 1024 * 1024, 100 * 1024 * 1024);
    if let Some(m) = base.image_message.as_option() {
        return Ok(client.download(m, limits).await?);
    }
    if let Some(m) = base.video_message.as_option() {
        return Ok(client.download(m, limits).await?);
    }
    if let Some(m) = base.audio_message.as_option() {
        return Ok(client.download(m, limits).await?);
    }
    if let Some(m) = base.sticker_message.as_option() {
        return Ok(client.download(m, limits).await?);
    }
    if let Some(m) = base.document_message.as_option() {
        return Ok(client.download(m, limits).await?);
    }
    anyhow::bail!("pesan tidak mengandung media yang bisa diunduh")
}

pub fn media_mimetype(msg: &wa::Message) -> String {
    let base = msg.get_base_message();
    if let Some(m) = base.image_message.as_option() {
        return m.mimetype.clone().unwrap_or_else(|| "image/jpeg".into());
    }
    if let Some(m) = base.video_message.as_option() {
        return m.mimetype.clone().unwrap_or_else(|| "video/mp4".into());
    }
    if let Some(m) = base.audio_message.as_option() {
        return m.mimetype.clone().unwrap_or_else(|| "audio/ogg".into());
    }
    if let Some(m) = base.sticker_message.as_option() {
        return m.mimetype.clone().unwrap_or_else(|| "image/webp".into());
    }
    if let Some(m) = base.document_message.as_option() {
        return m
            .mimetype
            .clone()
            .unwrap_or_else(|| "application/octet-stream".into());
    }
    String::new()
}

/// Stiker bersuara native WhatsApp (fitur stiker suara 2026):
/// Message.audioStickerMessage (field 134) = FutureProofMessage
/// membungkus Message.stickerMessage, dan StickerMessage.audio
/// (oneof field 26) = AudioMessage Ogg/Opus ptt=false. Stiker dan
/// audio di-upload terpisah sebagai media terenkripsi masing-masing.
/// Salinan field UploadResponse (struct-nya non_exhaustive).
pub struct UploadedMedia {
    pub url: String,
    pub direct_path: String,
    pub media_key: Vec<u8>,
    pub file_sha256: Vec<u8>,
    pub file_enc_sha256: Vec<u8>,
    pub file_length: u64,
    pub media_key_timestamp: i64,
    pub streaming_sidecar: Option<Vec<u8>>,
}

impl From<whatsapp_rust::upload::UploadResponse> for UploadedMedia {
    fn from(u: whatsapp_rust::upload::UploadResponse) -> Self {
        Self {
            url: u.url,
            direct_path: u.direct_path,
            media_key: u.media_key.to_vec(),
            file_sha256: u.file_sha256.to_vec(),
            file_enc_sha256: u.file_enc_sha256.to_vec(),
            file_length: u.file_length,
            media_key_timestamp: u.media_key_timestamp,
            streaming_sidecar: u.streaming_sidecar,
        }
    }
}

pub fn build_audio_sticker_message(
    sticker: UploadedMedia,
    audio: UploadedMedia,
    is_animated: bool,
    seconds: u32,
    waveform: Vec<u8>,
) -> wa::Message {
    let mut audio_msg = wa::message::AudioMessage::default();
    audio_msg.url = Some(audio.url);
    audio_msg.direct_path = Some(audio.direct_path);
    audio_msg.media_key = Some(audio.media_key);
    audio_msg.file_sha256 = Some(audio.file_sha256);
    audio_msg.file_enc_sha256 = Some(audio.file_enc_sha256);
    audio_msg.file_length = Some(audio.file_length);
    audio_msg.media_key_timestamp = Some(audio.media_key_timestamp);
    audio_msg.streaming_sidecar = audio.streaming_sidecar;
    audio_msg.mimetype = Some("audio/ogg; codecs=opus".to_string());
    audio_msg.seconds = Some(seconds);
    audio_msg.ptt = Some(false);
    if !waveform.is_empty() {
        audio_msg.waveform = Some(waveform);
    }

    let mut sticker_msg = wa::message::StickerMessage::default();
    sticker_msg.url = Some(sticker.url);
    sticker_msg.direct_path = Some(sticker.direct_path);
    sticker_msg.media_key = Some(sticker.media_key);
    sticker_msg.file_sha256 = Some(sticker.file_sha256);
    sticker_msg.file_enc_sha256 = Some(sticker.file_enc_sha256);
    sticker_msg.file_length = Some(sticker.file_length);
    sticker_msg.media_key_timestamp = Some(sticker.media_key_timestamp);
    sticker_msg.mimetype = Some("image/webp".to_string());
    sticker_msg.width = Some(512);
    sticker_msg.height = Some(512);
    sticker_msg.is_animated = Some(is_animated);
    sticker_msg.audio = Some(wa::message::sticker_message::Audio::AudioMessage(
        Box::new(audio_msg),
    ));

    let mut inner = wa::Message::default();
    inner.sticker_message = MessageField::some(sticker_msg);
    let mut fp = wa::message::FutureProofMessage::default();
    fp.message = MessageField::some(inner);
    let mut msg = wa::Message::default();
    msg.audio_sticker_message = MessageField::some(fp);
    msg
}

/// Kirim stiker bersuara: webp (sudah 512x512 <=500KB) + opus
/// (mono 48kHz <=10dtk) di-upload terpisah lalu dibungkus native.
pub async fn send_audio_sticker(
    client: &Arc<Client>,
    jid: &Jid,
    webp: Vec<u8>,
    opus: Vec<u8>,
    seconds: u32,
    waveform: Vec<u8>,
    packname: &str,
    author: &str,
) -> anyhow::Result<()> {
    let webp = exif::write_exif(&webp, packname, author).unwrap_or(webp);
    let is_animated = crate::core::media::webp_is_animated(&webp);
    let sticker_upload = client
        .upload(webp, MediaType::Sticker, UploadOptions::default())
        .await?;
    let audio_upload = client
        .upload(opus, MediaType::Audio, UploadOptions::default())
        .await?;
    let msg = build_audio_sticker_message(
        sticker_upload.into(),
        audio_upload.into(),
        is_animated,
        seconds,
        waveform,
    );
    client.send_message(jid.clone(), msg).await?;
    Ok(())
}

#[cfg(test)]
mod mention_filter_tests {
    use super::filter_mentions_in_text;
    use whatsapp_rust::waproto::whatsapp as wa;

    fn jids(nums: &[&str]) -> Vec<String> {
        nums.iter()
            .map(|n| format!("{n}@s.whatsapp.net"))
            .collect()
    }

    #[test]
    fn reply_tanpa_sebutan_tidak_men_tag_siapa_pun() {
        // Regresi insiden APB: teks gate registrasi + daftar peserta
        // grup tidak boleh menghasilkan mention apa pun.
        let peserta = jids(&["628111111111", "628222222222", "628333333333"]);
        let out = filter_mentions_in_text(
            "❌ Kamu belum terdaftar. Ketik .daftar <nama>.<umur>",
            peserta,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn hanya_yang_disebut_di_teks() {
        let out = filter_mentions_in_text(
            "halo @628111111111 dan @628333333333",
            jids(&["628111111111", "628222222222", "628333333333"]),
        );
        assert_eq!(out, jids(&["628111111111", "628333333333"]));
    }

    #[test]
    fn nomor_prefix_tidak_salah_cocok_dan_dedupe() {
        let out = filter_mentions_in_text(
            "@6281234 halo",
            jids(&["628123", "6281234", "6281234"]),
        );
        assert_eq!(out, jids(&["6281234"]));
    }

    #[test]
    fn gambar_welcome_mention_tersaring() {
        // Caption welcome hanya menyebut member baru; daftar yang
        // bocor (semua peserta) tidak boleh jadi tag-all di gambar.
        use super::attach_image_mentions;
        use whatsapp_rust::waproto::protobuf::MessageField;
        let caption = "👋 Selamat datang @628111111111 di grup!";
        let mut img = wa::message::ImageMessage::default();
        img.caption = Some(caption.to_string());
        let mut msg = wa::Message::default();
        msg.image_message = MessageField::some(img);
        let msg = attach_image_mentions(
            msg,
            caption,
            jids(&["628111111111", "628222222222", "628333333333"]),
        );
        let img = msg.image_message.as_option().expect("imageMessage");
        assert_eq!(img.caption.as_deref(), Some(caption));
        let ci = img.context_info.as_option().expect("contextInfo");
        assert_eq!(ci.mentioned_jid, jids(&["628111111111"]));
    }

    #[test]
    fn lid_yang_disebut_tetap_lolos() {
        let out = filter_mentions_in_text(
            "👋 Selamat datang @123456789012345 di grup!",
            vec!["123456789012345@lid".to_string()],
        );
        assert_eq!(out, vec!["123456789012345@lid".to_string()]);
    }
}

#[cfg(test)]
mod audio_sticker_tests {
    use super::*;
    fn fake_upload(url: &str) -> UploadedMedia {
        UploadedMedia {
            url: url.to_string(),
            direct_path: format!("/v/{url}"),
            media_key: vec![7u8; 32],
            file_enc_sha256: vec![8u8; 32],
            file_sha256: vec![9u8; 32],
            file_length: 12345,
            media_key_timestamp: 1_700_000_000,
            streaming_sidecar: None,
        }
    }

    #[test]
    fn struktur_audio_sticker_native() {
        let msg = build_audio_sticker_message(
            fake_upload("sticker"),
            fake_upload("audio"),
            true,
            4,
            vec![10, 50, 100],
        );
        // Field 134 FutureProof -> stickerMessage -> audio oneof 26.
        let fp = msg.audio_sticker_message.as_option().expect("audioStickerMessage");
        let inner = fp.message.as_option().expect("futureProof.message");
        let sticker = inner.sticker_message.as_option().expect("stickerMessage");
        assert_eq!(sticker.mimetype.as_deref(), Some("image/webp"));
        assert_eq!(sticker.is_animated, Some(true));
        assert_eq!(sticker.width, Some(512));
        match &sticker.audio {
            Some(wa::message::sticker_message::Audio::AudioMessage(a)) => {
                assert_eq!(a.mimetype.as_deref(), Some("audio/ogg; codecs=opus"));
                assert_eq!(a.ptt, Some(false));
                assert_eq!(a.seconds, Some(4));
                assert_eq!(a.waveform.as_deref(), Some(&[10u8, 50, 100][..]));
                assert!(a.media_key.is_some() && a.url.is_some());
            }
            other => panic!("audio oneof salah: {other:?}"),
        }
        // Bukan stiker polos di level atas.
        assert!(msg.sticker_message.as_option().is_none());
    }
}

#[cfg(test)]
mod album_tests {
    use super::*;

    #[test]
    fn struktur_album_parent_dan_child() {
        let parent = build_album_parent_message(7, 1);
        let album = parent.album_message.as_option().expect("albumMessage");
        assert_eq!(album.expected_image_count, Some(7));
        assert_eq!(album.expected_video_count, Some(1));

        let mut key = wa::MessageKey::default();
        key.remote_jid = Some("120363000000000000@g.us".to_string());
        key.from_me = Some(true);
        key.id = Some("PARENT123".to_string());
        let mut image = wa::message::ImageMessage::default();
        image.url = Some("https://mmg.whatsapp.net/x".to_string());
        image.caption = Some("halo".to_string());
        let mut inner = wa::Message::default();
        inner.image_message = MessageField::some(image);
        let child = build_album_child_message(inner, key);
        // Anak dibungkus associatedChildMessage, bukan image polos.
        assert!(child.image_message.as_option().is_none());
        let fp = child
            .associated_child_message
            .as_option()
            .expect("associatedChildMessage");
        let inner = fp.message.as_option().expect("child inner");
        assert_eq!(
            inner
                .image_message
                .as_option()
                .and_then(|m| m.caption.as_deref()),
            Some("halo")
        );
        let ctx = child
            .message_context_info
            .as_option()
            .expect("messageContextInfo");
        let assoc = ctx.message_association.as_option().expect("association");
        assert_eq!(
            assoc.association_type,
            Some(wa::message_association::AssociationType::MEDIA_ALBUM)
        );
        let parent_key = assoc.parent_message_key.as_option().expect("parentKey");
        assert_eq!(parent_key.id.as_deref(), Some("PARENT123"));
        assert_eq!(parent_key.from_me, Some(true));
        assert_eq!(
            parent_key.remote_jid.as_deref(),
            Some("120363000000000000@g.us")
        );
    }
}
