//! Kalıcı ayarlar: genel ayarlar + her eklentinin `{enabled, ...seçenekler}` nesnesi.
//! Varsayılanlar catalog.json'dan gelir; kayıtlı değerler bunların üzerine yazılır.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub static CATALOG_JSON: &str = include_str!("../catalog.json");

pub static CATALOG: LazyLock<Vec<Value>> =
    LazyLock::new(|| serde_json::from_str(CATALOG_JSON).expect("catalog.json geçersiz"));

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct General {
    pub hide_to_tray: bool,
    pub start_minimized: bool,
    pub autostart: bool,
    pub zoom: f64,
    pub custom_css: String,
    pub user_agent: String,
    pub restore_last_url: bool,
    pub last_url: String,
    pub resume_paused: bool,
    pub hardware_acceleration: bool,
    /// "auto" | "tr" | "en"
    pub language: String,
    pub window: Option<Bounds>,
    pub mini_window: Option<Bounds>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            hide_to_tray: true,
            start_minimized: false,
            autostart: false,
            zoom: 1.0,
            custom_css: String::new(),
            user_agent: String::new(),
            restore_last_url: true,
            last_url: String::new(),
            resume_paused: true,
            hardware_acceleration: true,
            language: "auto".into(),
            window: None,
            mini_window: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub general: General,
    /// eklenti kimliği -> { enabled: bool, ...seçenekler }
    pub plugins: Map<String, Value>,
    /// eklentilerin kullanıcıya gösterilmeyen verileri (ör. Last.fm oturum anahtarı, API jetonları)
    pub secrets: Map<String, Value>,
}

impl Config {
    pub fn load(path: &Path) -> Self {
        let mut cfg: Config = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        cfg.fill_defaults();
        cfg
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap())?;
        std::fs::rename(tmp, path)
    }

    /// Katalogdaki her eklenti ve seçenek için eksik değerleri varsayılanla doldurur.
    pub fn fill_defaults(&mut self) {
        for p in CATALOG.iter() {
            let id = p["id"].as_str().unwrap().to_string();
            let slot = self.plugins.entry(id).or_insert_with(|| json!({}));
            if !slot.is_object() {
                *slot = json!({});
            }
            let entry = slot.as_object_mut().unwrap();
            entry
                .entry("enabled")
                .or_insert_with(|| p["enabled"].clone());
            if let Some(opts) = p["options"].as_array() {
                for o in opts {
                    if o["type"] == "action" {
                        continue;
                    }
                    let key = o["key"].as_str().unwrap();
                    entry
                        .entry(key.to_string())
                        .or_insert_with(|| o["default"].clone());
                }
            }
        }
    }

    pub fn enabled(&self, id: &str) -> bool {
        self.plugins
            .get(id)
            .and_then(|p| p.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn opt_str(&self, id: &str, key: &str) -> String {
        self.plugins
            .get(id)
            .and_then(|p| p.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    pub fn opt_bool(&self, id: &str, key: &str) -> bool {
        self.plugins
            .get(id)
            .and_then(|p| p.get(key))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn opt_f64(&self, id: &str, key: &str, fallback: f64) -> f64 {
        self.plugins
            .get(id)
            .and_then(|p| p.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(fallback)
    }

    pub fn secret(&self, key: &str) -> Option<String> {
        self.secrets
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    /// Sayfaya gönderilen, gizli bilgileri içermeyen ayar görünümü.
    pub fn public_json(&self) -> Value {
        json!({ "general": self.general, "plugins": self.plugins })
    }
}

pub fn config_path(dir: PathBuf) -> PathBuf {
    dir.join("config.json")
}
