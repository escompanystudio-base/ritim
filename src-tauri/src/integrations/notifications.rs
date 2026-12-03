//! Şarkı değişince bildirim ("notifications" eklentisi).

use crate::page;
use crate::state::{AppState, Change};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

pub fn start(app: &AppHandle) {
    let mut events = app.state::<AppState>().events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_id = String::new();
        loop {
            let ev = match events.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                Err(_) => continue,
            };
            let cfg = app.state::<AppState>().cfg();
            if !cfg.enabled("notifications") {
                continue;
            }
            let s = &ev.state;
            if !s.has_song || s.is_ad || s.is_paused || s.title.is_empty() {
                continue;
            }
            let is_new = ev.change == Change::Track && s.video_id != last_id;
            let unpause = ev.change == Change::PlayPause && cfg.opt_bool("notifications", "onUnpause");
            if !(is_new || unpause) {
                continue;
            }
            last_id = s.video_id.clone();
            if cfg.opt_bool("notifications", "onlyWhenHidden") {
                if let Some(w) = app.get_webview_window(page::MAIN) {
                    let focused = w.is_focused().unwrap_or(false);
                    let visible = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
                    if focused && visible {
                        continue;
                    }
                }
            }
            let body = if s.album.is_empty() {
                s.artist.clone()
            } else {
                format!("{} • {}", s.artist, s.album)
            };
            let r = app.notification().builder().title(&s.title).body(body).show();
            if let Err(e) = r {
                log::warn!("Bildirim gösterilemedi: {e}");
            }
        }
    });
}
