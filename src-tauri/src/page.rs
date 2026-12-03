//! Rust -> sayfa (music.youtube.com) iletişimi.

use crate::state::AppState;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub const MAIN: &str = "main";

fn eval_main(app: &AppHandle, js: &str) {
    if let Some(w) = app.get_webview_window(MAIN) {
        if let Err(e) = w.eval(js) {
            log::warn!("eval başarısız: {e}");
        }
    }
}

/// Oynatıcıya komut gönderir: playPause, next, previous, seek, setVolume, like, ...
pub fn command(app: &AppHandle, cmd: &str, arg: Value) {
    let js = format!(
        "window.__RITIM__ && window.__RITIM__.command({}, {});",
        serde_json::to_string(cmd).unwrap(),
        arg
    );
    eval_main(app, &js);
}

/// Sayfadan bir değer ister (ör. sıra listesi, arama) ve cevabı bekler.
pub async fn request(app: &AppHandle, method: &str, args: Value) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let id = state.next_req.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = tokio::sync::oneshot::channel();
    state.pending.lock().insert(id, tx);
    let js = format!(
        "window.__RITIM__ && window.__RITIM__.request({id}, {}, {});",
        serde_json::to_string(method).unwrap(),
        args
    );
    eval_main(app, &js);
    match tokio::time::timeout(Duration::from_secs(8), rx).await {
        Ok(Ok(v)) => {
            if let Some(err) = v.get("__error").and_then(Value::as_str) {
                Err(err.to_string())
            } else {
                Ok(v)
            }
        }
        _ => {
            state.pending.lock().remove(&id);
            Err("sayfa yanıt vermedi".into())
        }
    }
}

/// Güncel ayarları sayfadaki eklenti çalıştırıcısına iletir.
pub fn push_config(app: &AppHandle) {
    let state = app.state::<AppState>();
    let cfg = state.config.read().public_json();
    eval_main(
        app,
        &format!("window.__RITIM__ && window.__RITIM__.setConfig({cfg});"),
    );
    // mini oynatıcı ve ayarlar penceresi de dinliyor olabilir
    use tauri::Emitter;
    let _ = app.emit("config-changed", json!(cfg));
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn toggle_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let visible = w.is_visible().unwrap_or(false);
        let minimized = w.is_minimized().unwrap_or(false);
        if visible && !minimized {
            let _ = w.hide();
        } else {
            show_main(app);
        }
    }
}
