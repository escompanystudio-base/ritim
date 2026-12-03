//! Uygulama genelinde paylaşılan durum.

use crate::config::Config;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use tokio::sync::{broadcast, oneshot};

/// Sayfadaki enjekte betiğin gönderdiği oynatıcı durumu.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayerState {
    pub video_id: String,
    pub playlist_id: String,
    pub title: String,
    pub alternative_title: String,
    pub artist: String,
    pub album: String,
    pub year: String,
    pub image_url: String,
    pub url: String,
    pub duration: f64,
    pub elapsed: f64,
    pub is_paused: bool,
    pub has_song: bool,
    pub volume: f64,
    pub muted: bool,
    /// LIKE | DISLIKE | INDIFFERENT
    pub like_status: String,
    /// NONE | ALL | ONE
    pub repeat: String,
    pub shuffle: bool,
    pub media_type: String,
    pub is_ad: bool,
    pub views: u64,
    pub upload_date: String,
}

/// Bir durum değişikliğinin türü; entegrasyonlar gereksiz iş yapmasın diye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    /// Yeni şarkı başladı
    Track,
    /// Oynat/duraklat değişti
    PlayPause,
    /// Kullanıcı ileri/geri sardı
    Seek,
    /// Ses, beğeni, karıştırma vb.
    Meta,
    /// Periyodik ilerleme bildirimi
    Tick,
}

#[derive(Debug, Clone)]
pub struct PlayerEvent {
    pub change: Change,
    pub state: PlayerState,
}

pub struct AppState {
    pub config: RwLock<Config>,
    pub config_path: PathBuf,
    pub player: RwLock<PlayerState>,
    pub events: broadcast::Sender<PlayerEvent>,
    /// Ayarlar değişince tetiklenir (değişen eklenti kimliği veya "general").
    pub config_events: broadcast::Sender<String>,
    pub pending: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
    pub next_req: AtomicU64,
    /// WebView2 ortamı tek seferde kurulduğundan tüm pencereler aynı tarayıcı argümanlarını kullanmalı.
    pub browser_args: String,
    /// Test profili için ayrı WebView2 veri klasörü.
    pub data_dir: Option<PathBuf>,
}

impl AppState {
    pub fn new(config: Config, config_path: PathBuf, browser_args: String, data_dir: Option<PathBuf>) -> Self {
        let (events, _) = broadcast::channel(256);
        let (config_events, _) = broadcast::channel(64);
        Self {
            config: RwLock::new(config),
            config_path,
            player: RwLock::new(PlayerState::default()),
            events,
            config_events,
            pending: Mutex::new(HashMap::new()),
            next_req: AtomicU64::new(1),
            browser_args,
            data_dir,
        }
    }

    pub fn save_config(&self) {
        let cfg = self.config.read().clone();
        if let Err(e) = cfg.save(&self.config_path) {
            log::error!("Ayarlar kaydedilemedi: {e}");
        }
    }

    pub fn cfg(&self) -> Config {
        self.config.read().clone()
    }
}
