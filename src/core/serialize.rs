//! Porting src/core/serialize.js (smsg) ke struktur Rust.
//! whatsapp-rust sudah memberi MessageInfo terstruktur (chat/sender/alt),
//! jadi normalisasi LID/PN jauh lebih sederhana dari versi Baileys.

use std::sync::Arc;

use whatsapp_rust::prelude::*;
use whatsapp_rust::waproto::whatsapp as wa;

#[derive(Clone)]
pub struct Quoted {
    pub mtype: String,
    pub id: String,
    pub sender: String,
    pub text: String,
    pub message: wa::Message,
    pub is_animated: bool,
}

#[derive(Clone)]
pub struct Msg {
    pub id: String,
    pub chat: Jid,
    pub sender: Jid,
    /// Nomor polos pengirim bila bisa diketahui (PN), kosong bila LID saja.
    pub sender_number: String,
    pub push_name: String,
    pub from_me: bool,
    pub is_group: bool,
    pub is_newsletter: bool,
    pub mtype: String,
    /// m.body / m.text di JS.
    pub body: String,
    pub mentioned_jid: Vec<String>,
    pub quoted: Option<Quoted>,
    pub message: Arc<wa::Message>,
    pub client: Arc<Client>,
    pub ctx: MessageContext,
}

pub fn message_type(msg: &wa::Message) -> &'static str {
    let base = msg.get_base_message();
    if base.conversation.is_some() {
        "conversation"
    } else if base.extended_text_message.as_option().is_some() {
        "extendedTextMessage"
    } else if base.image_message.as_option().is_some() {
        "imageMessage"
    } else if base.video_message.as_option().is_some() {
        "videoMessage"
    } else if base.audio_message.as_option().is_some() {
        "audioMessage"
    } else if base.sticker_message.as_option().is_some() {
        "stickerMessage"
    } else if base.document_message.as_option().is_some() {
        "documentMessage"
    } else if base.reaction_message.as_option().is_some() {
        "reactionMessage"
    } else if base.buttons_response_message.as_option().is_some() {
        "buttonsResponseMessage"
    } else if base.list_response_message.as_option().is_some() {
        "listResponseMessage"
    } else if base.template_button_reply_message.as_option().is_some() {
        "templateButtonReplyMessage"
    } else if base.interactive_response_message.as_option().is_some() {
        "interactiveResponseMessage"
    } else if base.poll_update_message.as_option().is_some() {
        "pollUpdateMessage"
    } else {
        "unknown"
    }
}

/// Ekstraksi body persis urutan Asuma.js.
pub fn extract_body(msg: &wa::Message) -> String {
    let base = msg.get_base_message();
    // PollUpdateMessage: vote terenkripsi (PollEncValue) di whatsapp-rust;
    // Baileys menyerahkannya sudah terdekripsi. Tidak diekstrak di sini.
    if let Some(t) = base.text_content() {
        return t.trim().to_string();
    }
    if let Some(b) = base.buttons_response_message.as_option() {
        if let Some(id) = &b.selected_button_id {
            return id.trim().to_string();
        }
    }
    if let Some(l) = base.list_response_message.as_option() {
        if let Some(reply) = l.single_select_reply.as_option() {
            if let Some(id) = &reply.selected_row_id {
                return id.trim().to_string();
            }
        }
    }
    if let Some(t) = base.template_button_reply_message.as_option() {
        if let Some(id) = &t.selected_id {
            return id.trim().to_string();
        }
    }
    // Ketukan tombol native-flow (single_select menu, quick_reply, dst):
    // id baris/tombol ada di params_json, mis. {"id":".ping",...}.
    if let Some(r) = base.interactive_response_message.as_option() {
        if let Some(wa::message::interactive_response_message::InteractiveResponseMessage::NativeFlowResponseMessage(nf)) =
            r.interactive_response_message.as_ref()
        {
            if let Some(params) = &nf.params_json {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(params) {
                    if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
                        return id.trim().to_string();
                    }
                }
            }
        }
        if let Some(body) = r.body.as_option() {
            if let Some(text) = &body.text {
                return text.trim().to_string();
            }
        }
    }
    if let Some(caption) = base.get_caption() {
        return caption.trim().to_string();
    }
    String::new()
}

/// Kosongkan mentioned_jid/group_mentions di semua carrier
/// context_info umum pada salinan pesan quote, termasuk wrapper
/// ephemeral/view-once/document-with-caption satu lapis.
fn strip_context_mentions(msg: &mut wa::Message) {
    macro_rules! clear {
        ($field:ident) => {
            if let Some(m) = msg.$field.as_option_mut() {
                if let Some(ci) = m.context_info.as_option_mut() {
                    ci.mentioned_jid.clear();
                    ci.group_mentions.clear();
                }
            }
        };
    }
    clear!(extended_text_message);
    clear!(image_message);
    clear!(video_message);
    clear!(audio_message);
    clear!(document_message);
    clear!(sticker_message);
    clear!(buttons_message);
    clear!(list_message);
    clear!(template_message);
    clear!(interactive_message);
    macro_rules! recurse {
        ($field:ident) => {
            if let Some(w) = msg.$field.as_option_mut() {
                if let Some(inner) = w.message.as_option_mut() {
                    strip_context_mentions(inner);
                }
            }
        };
    }
    recurse!(ephemeral_message);
    recurse!(view_once_message);
    recurse!(view_once_message_v2);
    recurse!(view_once_message_v2_extension);
    recurse!(document_with_caption_message);
    recurse!(edited_message);
    recurse!(device_sent_message);
    recurse!(associated_child_message);
}

impl Msg {
    pub fn from_context(ctx: MessageContext) -> Self {
        let info = &ctx.info;
        let chat = info.source.chat.clone();
        let sender = info.source.sender.clone();
        // Nomor PN: sender_alt bila sender LID, selain itu sender sendiri.
        let pn_jid = match (&info.source.sender_alt, sender.server) {
            (Some(alt), _) => Some(alt.clone()),
            (None, Server::Pn) => Some(sender.clone()),
            _ => None,
        };
        let sender_number = pn_jid.map(|j| j.user.to_string()).unwrap_or_default();
        let body = extract_body(&ctx.message);
        let mtype = message_type(&ctx.message).to_string();

        let mut mentioned_jid = Vec::new();
        let mut quoted = None;
        if let Some(ci) = ctx.message.context_info() {
            mentioned_jid = ci.mentioned_jid.clone();
            if let Some(qm) = ci.quoted_message.as_option() {
                let is_animated = qm
                    .get_base_message()
                    .sticker_message
                    .as_option()
                    .and_then(|s| s.is_animated)
                    .unwrap_or(false);
                quoted = Some(Quoted {
                    mtype: message_type(qm).to_string(),
                    id: ci.stanza_id.clone().unwrap_or_default(),
                    sender: ci.participant.clone().unwrap_or_default(),
                    text: extract_body(qm),
                    message: qm.clone(),
                    is_animated,
                });
            }
        }

        Self {
            id: info.id.to_string(),
            is_group: info.source.is_group,
            is_newsletter: chat.to_string().ends_with("@newsletter"),
            from_me: info.source.is_from_me,
            push_name: info.push_name.to_string(),
            chat,
            sender,
            sender_number,
            mtype,
            body,
            mentioned_jid,
            quoted,
            message: ctx.message.clone(),
            client: ctx.client.clone(),
            ctx,
        }
    }

    /// ContextInfo quote yang dibersihkan dari mention: reply bot
    /// tidak boleh mewarisi mentioned_jid/group_mentions pesan asli
    /// (mis. perintah yang dikirim dengan @all / mention banyak
    /// orang) — itu yang membuat balasan bot terasa men-tag semua
    /// member grup. Library sudah membersihkan salinan quote-nya;
    /// ini pagar kedua di sisi kita, termasuk carrier bersarang
    /// yang umum.
    pub fn quote_context(&self) -> wa::ContextInfo {
        let mut context = self.ctx.build_quote_context();
        context.mentioned_jid.clear();
        context.group_mentions.clear();
        if let Some(quoted) = context.quoted_message.as_option_mut() {
            strip_context_mentions(quoted);
        }
        context
    }

    /// m.reply di JS: balas teks dengan quote, tanpa mention siapa pun.
    pub async fn reply(&self, text: impl Into<String>) -> anyhow::Result<()> {
        let context = self.quote_context();
        self.ctx
            .send_message(wa::Message::text_with_context(text.into(), context))
            .await?;
        Ok(())
    }

    pub async fn react(&self, emoji: &str) -> anyhow::Result<()> {
        self.ctx.react(emoji).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_interactive_single_select_id() {
        // Bentuk respons ketukan baris single_select dari WhatsApp.
        let mut nf =
            wa::message::interactive_response_message::NativeFlowResponseMessage::default();
        nf.name = Some("single_select".to_string());
        nf.params_json =
            Some(r#"{"id":".ping","title":".ping","description":"Cek kecepatan bot"}"#.to_string());
        nf.version = Some(1);
        let mut resp = wa::message::InteractiveResponseMessage::default();
        resp.interactive_response_message = Some(
            wa::message::interactive_response_message::InteractiveResponseMessage::NativeFlowResponseMessage(
                Box::new(nf),
            ),
        );
        let mut msg = wa::Message::default();
        msg.interactive_response_message = MessageField::some(resp);
        assert_eq!(extract_body(&msg), ".ping");
    }

    #[test]
    fn strip_mentions_dari_salinan_quote() {
        // Pesan asli dengan mention banyak orang (mis. @all) tidak
        // boleh mewariskan mention ke balasan bot.
        let mut ci = wa::ContextInfo::default();
        ci.mentioned_jid = vec![
            "628111111111@s.whatsapp.net".to_string(),
            "628222222222@s.whatsapp.net".to_string(),
        ];
        let mut ext = wa::message::ExtendedTextMessage::default();
        ext.text = Some(".daily @semua".to_string());
        ext.context_info = MessageField::some(ci);
        let mut msg = wa::Message::default();
        msg.extended_text_message = MessageField::some(ext);
        strip_context_mentions(&mut msg);
        let ci = msg.context_info().expect("context_info");
        assert!(ci.mentioned_jid.is_empty());
        assert!(ci.group_mentions.is_empty());
    }

    #[test]
    fn view_once_v2_wrapper_terbuka() {
        // Bentuk pesan view-once modern: viewOnceMessageV2 > imageMessage.
        let mut img = wa::message::ImageMessage::default();
        img.mimetype = Some("image/jpeg".into());
        img.caption = Some("rahasia".into());
        img.view_once = Some(true);
        let mut inner = wa::Message::default();
        inner.image_message = MessageField::some(img);
        let mut fp = wa::message::FutureProofMessage::default();
        fp.message = MessageField::some(inner);
        let mut msg = wa::Message::default();
        msg.view_once_message_v2 = MessageField::some(fp);
        assert!(msg.is_view_once());
        assert_eq!(message_type(&msg), "imageMessage");
        assert_eq!(extract_body(&msg), "rahasia");

        // Varian audio inline flag tanpa wrapper.
        let mut aud = wa::message::AudioMessage::default();
        aud.mimetype = Some("audio/ogg".into());
        aud.view_once = Some(true);
        let mut msg2 = wa::Message::default();
        msg2.audio_message = MessageField::some(aud);
        assert!(msg2.is_view_once());
        assert_eq!(message_type(&msg2), "audioMessage");
    }
}
