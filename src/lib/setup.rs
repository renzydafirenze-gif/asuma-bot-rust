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

pub async fn send_text_mentions(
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
    let limits = DownloadLimits::default();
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
