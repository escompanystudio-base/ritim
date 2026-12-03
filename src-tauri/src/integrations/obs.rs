//! Yayın araçları: Tuna (OBS) ve Lumia Stream.

use super::http;
use crate::state::{AppState, Change, PlayerState};
use serde_json::json;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

fn ms(s: f64) -> u64 {
    (s * 1000.0).round() as u64
}

async fn tuna(port: u16, s: &PlayerState) {
    let data = json!({
        "data": {
            "title": s.title,
            "artists": [s.artist],
            "album": s.album,
            "cover": s.image_url,
            "cover_url": s.image_url,
            "album_url": s.image_url,
            "duration": ms(s.duration),
            "progress": ms(s.elapsed),
            "status": if s.is_paused { "stopped" } else { "playing" },
            "url": s.url,
            "alternativeTitle": s.alternative_title,
        }
    });
    let _ = http()
        .post(format!("http://127.0.0.1:{port}/"))
        .header("Access-Control-Allow-Origin", "*")
        .json(&data)
        .timeout(Duration::from_secs(2))
        .send()
        .await;
}

async fn lumia(s: &PlayerState, event_type: &str) {
    let data = json!({
        "token": "lsmedia_ytmsI7812",
        "data": {
            "origin": "youtubemusic",
            "eventType": event_type,
            "url": s.url,
            "videoId": s.video_id,
            "playlistId": s.playlist_id,
            "cover": s.image_url,
            "cover_url": s.image_url,
            "title": s.title,
            "artists": [s.artist],
            "status": if s.is_paused { "stopped" } else { "playing" },
            "progress": ms(s.elapsed),
            "duration": ms(s.duration),
            "album_url": s.image_url,
            "album": s.album,
            "views": s.views,
            "isPaused": s.is_paused,
        }
    });
    let _ = http()
        .post("http://127.0.0.1:39231/api/media")
        .json(&data)
        .timeout(Duration::from_secs(2))
        .send()
        .await;
}

pub fn start(app: &AppHandle) {
    let mut events = app.state::<AppState>().events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_tuna = Instant::now() - Duration::from_secs(10);
        loop {
            let ev = match events.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                Err(_) => continue,
            };
            let cfg = app.state::<AppState>().cfg();
            let s = ev.state;
            if !s.has_song || s.is_ad {
                continue;
            }
            if cfg.enabled("tuna-obs") && (ev.change != Change::Tick || last_tuna.elapsed() >= Duration::from_secs(1)) {
                last_tuna = Instant::now();
                let port = cfg.opt_f64("tuna-obs", "port", 1608.0) as u16;
                let s2 = s.clone();
                tauri::async_runtime::spawn(async move { tuna(port, &s2).await });
            }
            if cfg.enabled("lumiastream") {
                let kind = match ev.change {
                    Change::Track => Some("switchSong"),
                    Change::PlayPause => Some(if s.is_paused { "pause" } else { "play" }),
                    _ => None,
                };
                if let Some(kind) = kind {
                    let s2 = s.clone();
                    tauri::async_runtime::spawn(async move { lumia(&s2, kind).await });
                }
            }
        }
    });
}
