use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use base64::Engine;
use serde::{Deserialize, Serialize};
use whatsapp_rust::waproto::protobuf::Message as ProtoMessage;
use whatsapp_rust::prelude::MessageExt;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::config::Config;

/// Registry clone/jadibot: nomor -> handle task.
pub type CloneRegistry = Arc<Mutex<HashMap<String, tokio::task::JoinHandle<()>>>>;

/// Pengaturan per grup (antilink/welcome/antidelete), disimpan di
/// database/group_settings.json.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GroupSettings {
    #[serde(default)]
    pub antilink: bool,
    #[serde(default)]
    pub welcome: bool,
    #[serde(default)]
    pub antidelete: bool,
    /// Welcome/goodbye pakai foto profil grup sebagai gambar
    /// (caption = teks welcome). Default ON (permintaan Renzy
    /// 2026-12-21); `.welcomeimg off` untuk teks saja. JSON lama
    /// tanpa field ini terbaca ON.
    #[serde(default = "default_true")]
    pub welcome_img: bool,
    /// Mode admin-only per grup (`.adminonly on`): perintah dari
    /// member non-admin di grup ini diabaikan diam-diam, hanya
    /// admin grup + owner yang bisa memakai bot. Default OFF;
    /// JSON lama tanpa field ini terbaca OFF.
    #[serde(default)]
    pub admin_only: bool,
}

fn default_true() -> bool {
    true
}

impl Default for GroupSettings {
    fn default() -> Self {
        Self {
            antilink: false,
            welcome: false,
            antidelete: false,
            welcome_img: true,
            admin_only: false,
        }
    }
}

/// Status AFK satu pengguna.
#[derive(Debug, Clone)]
pub struct AfkInfo {
    pub reason: String,
    pub push_name: String,
    pub since: Instant,
}

/// Sesi game Family 100 per chat.
#[derive(Debug, Clone)]
pub struct Family100Session {
    pub question_idx: usize,
    /// Jawaban yang belum ketebak: (jawaban, poin).
    pub remaining: Vec<(String, u32)>,
    /// Skor per nomor pengirim: nomor -> (nama, skor).
    pub scores: HashMap<String, (String, u32)>,
    pub deadline: Instant,
    /// Penanda sesi agar timer lama tidak mengakhiri sesi baru.
    pub session_id: u64,
}

/// Pesan ter-cache untuk antidelete.
#[derive(Clone)]
pub struct CachedMessage {
    pub id: String,
    pub from_me: bool,
    pub sender_number: String,
    pub push_name: String,
    pub text: String,
    pub message: wa::Message,
}

/// Maks pesan ter-cache per chat untuk antidelete.
pub const MSG_CACHE_PER_CHAT: usize = 300;
/// Maks chat yang di-cache (hindari memori tumbuh tanpa batas).
pub const MSG_CACHE_MAX_CHATS: usize = 200;
/// Jeda minimum antar penulisan msg_cache.json (kecuali pesan
/// view-once & pengambilan antidelete, yang langsung disimpan).
const MSG_CACHE_SAVE_THROTTLE_SECS: u64 = 3;

/// Bentuk persisten CachedMessage di database/msg_cache.json.
/// Pesan protobuf disimpan utuh sebagai base64 (encode_to_vec),
/// jadi mediaKey/fileSha256/directPath view-once ikut tersimpan
/// dan .rvo tetap bisa mengunduh setelah bot restart.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedCachedMessage {
    id: String,
    #[serde(default)]
    from_me: bool,
    #[serde(default)]
    sender_number: String,
    #[serde(default)]
    push_name: String,
    #[serde(default)]
    text: String,
    message_b64: String,
}

impl From<&CachedMessage> for PersistedCachedMessage {
    fn from(m: &CachedMessage) -> Self {
        Self {
            id: m.id.clone(),
            from_me: m.from_me,
            sender_number: m.sender_number.clone(),
            push_name: m.push_name.clone(),
            text: m.text.clone(),
            message_b64: base64::engine::general_purpose::STANDARD
                .encode(m.message.encode_to_vec()),
        }
    }
}

impl PersistedCachedMessage {
    fn into_cached(self) -> Option<CachedMessage> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&self.message_b64)
            .ok()?;
        let message = wa::Message::decode_from_slice(&bytes).ok()?;
        Some(CachedMessage {
            id: self.id,
            from_me: self.from_me,
            sender_number: self.sender_number,
            push_name: self.push_name,
            text: self.text,
            message,
        })
    }
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    /// Ditss.public di JS: true = public, false = self.
    pub public: Arc<AtomicBool>,
    pub started: Instant,
    pub http: reqwest::Client,
    pub clones: CloneRegistry,
    /// Pengaturan grup: chat JID -> settings (persisten JSON).
    pub group_settings: Arc<Mutex<HashMap<String, GroupSettings>>>,
    /// Cache nama grup: chat JID -> subject (buat log console).
    pub group_names: Arc<Mutex<HashMap<String, String>>>,
    /// AFK: nomor -> info.
    pub afk: Arc<Mutex<HashMap<String, AfkInfo>>>,
    /// Family 100: chat JID -> sesi.
    pub family100: Arc<Mutex<HashMap<String, Family100Session>>>,
    /// Cache pesan antidelete/.rvo: chat JID -> antrean pesan
    /// terakhir. Persisten ke database/msg_cache.json agar pesan
    /// asli view-once tidak hilang saat bot restart (deploy).
    pub msg_cache: Arc<Mutex<HashMap<String, VecDeque<CachedMessage>>>>,
    /// Waktu penulisan msg_cache.json terakhir (throttle).
    msg_cache_last_save: Arc<Mutex<Option<Instant>>>,
    /// True bila state ini milik clone jadibot: tidak pernah owner.
    pub is_clone: bool,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        let group_settings = load_group_settings(&config.database_dir);
        let msg_cache = load_msg_cache(&config.database_dir);
        Self {
            config: Arc::new(config),
            public: Arc::new(AtomicBool::new(true)),
            started: Instant::now(),
            http: reqwest::Client::builder()
                .user_agent("Mozilla/5.0 (compatible; AsumaBot/1.0; +https://www.asuma.my.id)")
                .build()
                .expect("http client"),
            clones: Arc::new(Mutex::new(HashMap::new())),
            group_settings: Arc::new(Mutex::new(group_settings)),
            group_names: Arc::new(Mutex::new(HashMap::new())),
            afk: Arc::new(Mutex::new(HashMap::new())),
            family100: Arc::new(Mutex::new(HashMap::new())),
            msg_cache: Arc::new(Mutex::new(msg_cache)),
            msg_cache_last_save: Arc::new(Mutex::new(None)),
            is_clone: false,
        }
    }

    /// Salinan state untuk clone jadibot (berbagi registry/data,
    /// tapi tanpa hak owner).
    pub fn as_clone(&self) -> Self {
        let mut s = self.clone();
        s.is_clone = true;
        s
    }

    pub fn is_public(&self) -> bool {
        self.public.load(Ordering::Relaxed)
    }

    pub fn set_public(&self, v: bool) {
        self.public.store(v, Ordering::Relaxed);
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    pub fn group_settings(&self, chat: &str) -> GroupSettings {
        self.group_settings
            .lock()
            .unwrap()
            .get(chat)
            .copied()
            .unwrap_or_default()
    }

    /// Ubah satu pengaturan grup lalu simpan ke disk.
    pub fn set_group_setting(&self, chat: &str, f: impl FnOnce(&mut GroupSettings)) {
        let snapshot = {
            let mut map = self.group_settings.lock().unwrap();
            let entry = map.entry(chat.to_string()).or_default();
            f(entry);
            map.clone()
        };
        save_group_settings(&self.config.database_dir, &snapshot);
    }

    pub fn cache_message(&self, chat: &str, msg: CachedMessage) {
        // Pesan view-once langsung dipersistenkan: .rvo bergantung
        // padanya dan bot sering restart saat deploy.
        let force_save = msg.message.is_view_once();
        {
            let mut map = self.msg_cache.lock().unwrap();
            if !map.contains_key(chat) && map.len() >= MSG_CACHE_MAX_CHATS {
                // Buang chat tertua sembarang agar memori terbatas.
                if let Some(old) = map.keys().next().cloned() {
                    map.remove(&old);
                }
            }
            let queue = map.entry(chat.to_string()).or_default();
            // Hindari duplikat id yang sama (pesan masuk ulang).
            queue.retain(|m| m.id != msg.id);
            queue.push_back(msg);
            // View-once dipertahankan lebih lama: .rvo bergantung
            // padanya, dan di grup ramai 100 pesan lewat dalam
            // hitungan menit (laporan user 2026-12-26 cache miss).
            // Buang pesan biasa tertua dulu; view-once hanya
            // dibuang bila semua isi cache view-once.
            while queue.len() > MSG_CACHE_PER_CHAT {
                match queue.iter().position(|m| !m.message.is_view_once()) {
                    Some(pos) => {
                        queue.remove(pos);
                    }
                    None => {
                        queue.pop_front();
                    }
                }
            }
        }
        self.save_msg_cache(force_save);
    }

    /// Tulis msg_cache ke database/msg_cache.json (tmp + rename).
    /// Throttle MSG_CACHE_SAVE_THROTTLE_SECS kecuali force.
    fn save_msg_cache(&self, force: bool) {
        {
            let mut last = self.msg_cache_last_save.lock().unwrap();
            let now = Instant::now();
            if !force {
                if let Some(t) = *last {
                    if now.duration_since(t).as_secs() < MSG_CACHE_SAVE_THROTTLE_SECS {
                        return;
                    }
                }
            }
            *last = Some(now);
        }
        let snapshot: HashMap<String, Vec<PersistedCachedMessage>> = {
            let map = self.msg_cache.lock().unwrap();
            map.iter()
                .map(|(chat, queue)| {
                    (
                        chat.clone(),
                        queue.iter().map(PersistedCachedMessage::from).collect(),
                    )
                })
                .collect()
        };
        save_msg_cache_file(&self.config.database_dir, &snapshot);
    }

    /// Lihat pesan ter-cache tanpa menghapus (untuk .rvo: pesan asli
    /// view-once, karena salinan quoted dari WA mediaKey/url-nya
    /// dilucuti sehingga tidak bisa diunduh). Dicari di chat yang
    /// sama dulu, lalu SEMUA chat: JID chat pesan asli bisa beda
    /// bentuk (LID vs PN) dari chat tempat .rvo di-reply.
    pub fn peek_cached_message(&self, chat: &str, id: &str) -> Option<CachedMessage> {
        let map = self.msg_cache.lock().unwrap();
        if let Some(found) = map.get(chat).and_then(|q| q.iter().find(|m| m.id == id)) {
            return Some(found.clone());
        }
        map.values()
            .flat_map(|q| q.iter())
            .find(|m| m.id == id)
            .cloned()
    }

    pub fn take_cached_message(&self, chat: &str, id: &str) -> Option<CachedMessage> {
        let taken = {
            let mut map = self.msg_cache.lock().unwrap();
            let mut found = None;
            if let Some(queue) = map.get_mut(chat) {
                if let Some(pos) = queue.iter().position(|m| m.id == id) {
                    found = queue.remove(pos);
                }
            }
            if found.is_none() {
                // Fallback lintas chat (mismatch JID LID/PN).
                for queue in map.values_mut() {
                    if let Some(pos) = queue.iter().position(|m| m.id == id) {
                        found = queue.remove(pos);
                        break;
                    }
                }
            }
            found
        };
        if taken.is_some() {
            // Persist penghapusan agar antidelete tidak dobel
            // setelah restart.
            self.save_msg_cache(true);
        }
        taken
    }
}

fn group_settings_path(database_dir: &str) -> std::path::PathBuf {
    Path::new(database_dir).join("group_settings.json")
}

fn load_group_settings(database_dir: &str) -> HashMap<String, GroupSettings> {
    std::fs::read_to_string(group_settings_path(database_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_group_settings(database_dir: &str, map: &HashMap<String, GroupSettings>) {
    let _ = std::fs::create_dir_all(database_dir);
    if let Ok(json) = serde_json::to_string_pretty(map) {
        // Tulis atomik tmp+rename: crash di tengah tulis tidak
        // mereset settings semua grup.
        let path = group_settings_path(database_dir);
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}


fn msg_cache_path(database_dir: &str) -> std::path::PathBuf {
    Path::new(database_dir).join("msg_cache.json")
}

fn load_msg_cache(
    database_dir: &str,
) -> HashMap<String, VecDeque<CachedMessage>> {
    let raw: HashMap<String, Vec<PersistedCachedMessage>> =
        std::fs::read_to_string(msg_cache_path(database_dir))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
    let mut out: HashMap<String, VecDeque<CachedMessage>> = HashMap::new();
    for (chat, msgs) in raw.into_iter().take(MSG_CACHE_MAX_CHATS) {
        let queue: VecDeque<CachedMessage> = msgs
            .into_iter()
            .filter_map(|m| m.into_cached())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .take(MSG_CACHE_PER_CHAT)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if !queue.is_empty() {
            out.insert(chat, queue);
        }
    }
    out
}

fn save_msg_cache_file(
    database_dir: &str,
    map: &HashMap<String, Vec<PersistedCachedMessage>>,
) {
    let _ = std::fs::create_dir_all(database_dir);
    if let Ok(json) = serde_json::to_string(map) {
        let path = msg_cache_path(database_dir);
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::waproto::protobuf::MessageField;

    fn temp_db(tag: &str) -> String {
        let dir = std::env::temp_dir().join(format!(
            "asuma-state-test-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.to_string_lossy().to_string()
    }

    fn view_once_image(id: &str) -> CachedMessage {
        let mut img = wa::message::ImageMessage::default();
        img.url = Some("https://mmg.whatsapp.net/v/t62.7118-24/abc.enc".into());
        img.mimetype = Some("image/jpeg".into());
        img.caption = Some("rahasia".into());
        img.file_sha256 = Some(vec![1u8; 32]);
        img.file_enc_sha256 = Some(vec![2u8; 32]);
        img.file_length = Some(12345);
        img.media_key = Some(vec![3u8; 32]);
        img.direct_path = Some("/v/t62.7118-24/abc.enc".into());
        img.view_once = Some(true);
        let mut inner = wa::Message::default();
        inner.image_message = MessageField::some(img);
        let mut fp = wa::message::FutureProofMessage::default();
        fp.message = MessageField::some(inner);
        let mut msg = wa::Message::default();
        msg.view_once_message_v2 = MessageField::some(fp);
        CachedMessage {
            id: id.into(),
            from_me: false,
            sender_number: "6281234567890".into(),
            push_name: "Renzy".into(),
            text: "rahasia".into(),
            message: msg,
        }
    }

    fn state_in(dir: &str) -> AppState {
        let mut cfg = Config::default();
        cfg.database_dir = dir.to_string();
        AppState::new(cfg)
    }

    #[test]
    fn msg_cache_persist_roundtrip() {
        let dir = temp_db("roundtrip");
        {
            let state = state_in(&dir);
            state.cache_message("6281234567890@s.whatsapp.net", view_once_image("ABC123"));
            // File harus langsung tertulis (view-once = force save).
            assert!(msg_cache_path(&dir).exists());
        }
        // "Restart": state baru membaca dari disk.
        let state = state_in(&dir);
        let found = state
            .peek_cached_message("6281234567890@s.whatsapp.net", "ABC123")
            .expect("pesan view-once harus selamat dari restart");
        assert_eq!(found.text, "rahasia");
        assert!(found.message.is_view_once());
        let base = found.message.get_base_message();
        let img = base.image_message.as_option().expect("imageMessage");
        assert_eq!(img.file_sha256.as_deref(), Some(&[1u8; 32][..]));
        assert_eq!(img.media_key.as_deref(), Some(&[3u8; 32][..]));
        assert_eq!(img.direct_path.as_deref(), Some("/v/t62.7118-24/abc.enc"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn peek_lintas_chat_lid_pn() {
        let dir = temp_db("crosschat");
        let state = state_in(&dir);
        // Pesan asli ter-cache di bawah JID LID...
        state.cache_message("123456789012345@lid", view_once_image("XYZ789"));
        // ...tapi .rvo di-reply dari chat PN: tetap ketemu.
        let found = state.peek_cached_message("6281234567890@s.whatsapp.net", "XYZ789");
        assert!(found.is_some());
        // Id tidak dikenal tetap None.
        assert!(state
            .peek_cached_message("6281234567890@s.whatsapp.net", "TIDAKADA")
            .is_none());
        // take juga lintas chat + persisten penghapusannya.
        let taken = state.take_cached_message("6281234567890@s.whatsapp.net", "XYZ789");
        assert!(taken.is_some());
        let state2 = state_in(&dir);
        assert!(state2.peek_cached_message("123456789012345@lid", "XYZ789").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn welcome_img_default_on_dan_json_lama() {
        // Grup baru: gambar welcome ON secara default.
        assert!(GroupSettings::default().welcome_img);
        // JSON lama tanpa field welcome_img terbaca ON.
        let lama: GroupSettings =
            serde_json::from_str(r#"{"antilink":true,"welcome":true}"#).unwrap();
        assert!(lama.welcome_img);
        assert!(lama.welcome);
        // Toggle off tersimpan dan terbaca lagi.
        let off: GroupSettings =
            serde_json::from_str(r#"{"welcome":true,"welcome_img":false}"#).unwrap();
        assert!(!off.welcome_img);
        let json = serde_json::to_string(&off).unwrap();
        let balik: GroupSettings = serde_json::from_str(&json).unwrap();
        assert!(!balik.welcome_img);
    }

    #[test]
    fn admin_only_default_off_dan_json_lama() {
        // Grup baru + JSON lama tanpa field: admin-only OFF.
        assert!(!GroupSettings::default().admin_only);
        let lama: GroupSettings =
            serde_json::from_str(r#"{"antilink":true,"welcome":true}"#).unwrap();
        assert!(!lama.admin_only);
        // Toggle on tersimpan dan terbaca lagi.
        let on: GroupSettings = serde_json::from_str(r#"{"admin_only":true}"#).unwrap();
        assert!(on.admin_only);
        let json = serde_json::to_string(&on).unwrap();
        let balik: GroupSettings = serde_json::from_str(&json).unwrap();
        assert!(balik.admin_only);
    }
}
