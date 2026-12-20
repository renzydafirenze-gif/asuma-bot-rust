use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use whatsapp_rust::waproto::whatsapp as wa;

use crate::config::Config;

/// Registry clone/jadibot: nomor -> handle task.
pub type CloneRegistry = Arc<Mutex<HashMap<String, tokio::task::JoinHandle<()>>>>;

/// Pengaturan per grup (antilink/welcome/antidelete), disimpan di
/// database/group_settings.json.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct GroupSettings {
    #[serde(default)]
    pub antilink: bool,
    #[serde(default)]
    pub welcome: bool,
    #[serde(default)]
    pub antidelete: bool,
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
    pub sender_number: String,
    pub push_name: String,
    pub text: String,
    pub message: wa::Message,
}

/// Maks pesan ter-cache per chat untuk antidelete.
pub const MSG_CACHE_PER_CHAT: usize = 100;
/// Maks chat yang di-cache (hindari memori tumbuh tanpa batas).
pub const MSG_CACHE_MAX_CHATS: usize = 200;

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
    /// AFK: nomor -> info.
    pub afk: Arc<Mutex<HashMap<String, AfkInfo>>>,
    /// Family 100: chat JID -> sesi.
    pub family100: Arc<Mutex<HashMap<String, Family100Session>>>,
    /// Cache pesan antidelete: chat JID -> antrean pesan terakhir.
    pub msg_cache: Arc<Mutex<HashMap<String, VecDeque<CachedMessage>>>>,
    /// True bila state ini milik clone jadibot: tidak pernah owner.
    pub is_clone: bool,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        let group_settings = load_group_settings(&config.database_dir);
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
            afk: Arc::new(Mutex::new(HashMap::new())),
            family100: Arc::new(Mutex::new(HashMap::new())),
            msg_cache: Arc::new(Mutex::new(HashMap::new())),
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
        let mut map = self.msg_cache.lock().unwrap();
        if !map.contains_key(chat) && map.len() >= MSG_CACHE_MAX_CHATS {
            // Buang chat tertua sembarang agar memori terbatas.
            if let Some(old) = map.keys().next().cloned() {
                map.remove(&old);
            }
        }
        let queue = map.entry(chat.to_string()).or_default();
        queue.push_back(msg);
        while queue.len() > MSG_CACHE_PER_CHAT {
            queue.pop_front();
        }
    }

    pub fn take_cached_message(&self, chat: &str, id: &str) -> Option<CachedMessage> {
        let mut map = self.msg_cache.lock().unwrap();
        let queue = map.get_mut(chat)?;
        let pos = queue.iter().position(|m| m.id == id)?;
        queue.remove(pos)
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
        let _ = std::fs::write(group_settings_path(database_dir), json);
    }
}
