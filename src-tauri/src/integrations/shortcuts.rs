//! Genel kısayollar ("shortcuts" ve "picture-in-picture" eklentileri).

use crate::state::AppState;
use crate::{page, windows};
use serde_json::{json, Value};
use std::collections::HashMap;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Kaydedilemeyen kısayollar (başka uygulama kullanıyor): "eklenti.anahtar" listesi.
pub static FAILED: std::sync::LazyLock<parking_lot::Mutex<Vec<String>>> = std::sync::LazyLock::new(Default::default);

const ACTIONS: &[&str] = &[
    "playPause", "next", "previous", "like", "dislike", "volumeUp", "volumeDown", "mute", "shuffle",
    "repeat", "showWindow",
];

fn run_action(app: &AppHandle, action: &str) {
    match action {
        "showWindow" => page::toggle_main(app),
        "mini" => windows::toggle_mini(app),
        "volumeUp" => page::command(app, "volumeStep", json!(5)),
        "volumeDown" => page::command(app, "volumeStep", json!(-5)),
        "mute" => page::command(app, "toggleMute", Value::Null),
        "shuffle" => page::command(app, "shuffle", Value::Null),
        "repeat" => page::command(app, "switchRepeat", Value::Null),
        other => page::command(app, other, Value::Null),
    }
}

fn register(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let cfg = app.state::<AppState>().cfg();
    let mut wanted: Vec<(String, String)> = Vec::new();
    FAILED.lock().clear();
    if cfg.enabled("shortcuts") {
        for a in ACTIONS {
            let s = cfg.opt_str("shortcuts", a);
            if !s.trim().is_empty() {
                wanted.push((s, a.to_string()));
            }
        }
    }
    if cfg.enabled("picture-in-picture") {
        let s = cfg.opt_str("picture-in-picture", "hotkey");
        if !s.trim().is_empty() {
            wanted.push((s, "mini".into()));
        }
    }
    let mut map: HashMap<u32, String> = HashMap::new();
    let mut shortcuts = Vec::new();
    for (accel, action) in wanted {
        match accel.parse::<Shortcut>() {
            Ok(sc) => {
                map.insert(sc.id(), action);
                shortcuts.push(sc);
            }
            Err(e) => log::warn!("Geçersiz kısayol '{accel}': {e}"),
        }
    }
    // Hata durumunda ayarlarda gösterilecek "eklenti.anahtar"
    let failed_key: HashMap<u32, String> = map
        .iter()
        .map(|(id, a)| (*id, if a == "mini" { "picture-in-picture.hotkey".to_string() } else { format!("shortcuts.{a}") }))
        .collect();
    {
    }
    for sc in shortcuts {
        let map = map.clone();
        let r = gs.on_shortcut(sc, move |app, shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                if let Some(action) = map.get(&shortcut.id()) {
                    run_action(app, action);
                }
            }
        });
        if let Err(e) = r {
            log::warn!("Kısayol kaydedilemedi ({sc:?}): {e}");
            if let Some(a) = failed_key.get(&sc.id()) {
                FAILED.lock().push(a.clone());
            }
        }
    }
}

pub fn start(app: &AppHandle) {
    register(app);
    let mut rx = app.state::<AppState>().config_events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Ok(id) = rx.recv().await {
            if id == "shortcuts" || id == "picture-in-picture" {
                register(&app);
            }
        }
    });
}
