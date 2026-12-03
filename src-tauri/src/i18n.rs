//! Basit çeviri: anahtar Türkçe metnin kendisidir. i18n/en.json "Türkçe" -> "English" eşlemesi tutar.
//! Böylece kodda metinler okunur kalır, eksik çeviri olursa Türkçe metin görünür.

use crate::config::CATALOG;
use crate::state::AppState;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::LazyLock;
use tauri::{AppHandle, Manager};

static EN_JSON: &str = include_str!("../i18n/en.json");

static EN: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let m: Map<String, Value> = serde_json::from_str(EN_JSON).expect("i18n/en.json geçersiz");
    m.into_iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
        .collect()
});

/// Etkin dil: "tr" ya da "en". "auto" ise sistem diline bakılır.
pub fn lang_of(setting: &str) -> &'static str {
    match setting {
        "tr" => "tr",
        "en" => "en",
        _ => {
            let sys = sys_locale::get_locale().unwrap_or_default().to_lowercase();
            if sys.starts_with("tr") { "tr" } else { "en" }
        }
    }
}

pub fn lang(app: &AppHandle) -> &'static str {
    let s = app.state::<AppState>().config.read().general.language.clone();
    lang_of(&s)
}

pub fn tr_lang(lang: &str, s: &str) -> String {
    if lang == "en" {
        if let Some(t) = EN.get(s) {
            return t.clone();
        }
    }
    s.to_string()
}

pub fn t(app: &AppHandle, s: &str) -> String {
    tr_lang(lang(app), s)
}

/// Yer tutuculu çeviri: "{n} şarkı" + [("n", "3")]
pub fn tf(app: &AppHandle, s: &str, vars: &[(&str, &str)]) -> String {
    let mut out = t(app, s);
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// Sayfaya ve ayarlar penceresine gönderilen sözlük (Türkçe için boş).
pub fn dict(lang: &str) -> Value {
    if lang != "en" {
        return Value::Object(Map::new());
    }
    Value::Object(EN.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect())
}

/// Katalogdaki görünen metinleri çevirir.
pub fn catalog(lang: &str) -> Value {
    let mut c = CATALOG.clone();
    if lang == "en" {
        let tr = |v: &mut Value| {
            if let Some(s) = v.as_str() {
                *v = Value::String(tr_lang("en", s));
            }
        };
        for p in c.iter_mut() {
            for k in ["name", "description", "category"] {
                tr(&mut p[k]);
            }
            if let Some(opts) = p["options"].as_array_mut() {
                for o in opts {
                    tr(&mut o["label"]);
                    tr(&mut o["help"]);
                    if let Some(choices) = o["options"].as_array_mut() {
                        for ch in choices {
                            tr(&mut ch["label"]);
                        }
                    }
                }
            }
        }
    }
    Value::Array(c)
}
