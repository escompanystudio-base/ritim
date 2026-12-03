//! Amuse "şu an çalıyor" widget'ı için yerel HTTP sunucusu ("amuse" eklentisi).

use crate::state::AppState;
use axum::{extract::State, routing::get, Json, Router};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;
use tower_http::cors::CorsLayer;

pub async fn query(State(app): State<AppHandle>) -> Json<Value> {
    let s = app.state::<AppState>().player.read().clone();
    Json(json!({
        "player": {
            "hasSong": s.has_song && !s.title.is_empty(),
            "isPaused": s.is_paused,
            "seekbarCurrentPosition": s.elapsed,
        },
        "track": {
            "author": s.artist,
            "title": s.title,
            "cover": s.image_url,
            "duration": s.duration,
            "url": s.url,
            "id": s.video_id,
            "isAdvertisement": s.is_ad,
        }
    }))
}

async fn serve(app: AppHandle, port: u16, stop: oneshot::Receiver<()>) {
    let router = Router::new()
        .route("/", get(|| async { "Ritim Amuse köprüsü çalışıyor" }))
        .route("/query", get(query))
        .route("/api", get(query))
        .layer(CorsLayer::permissive())
        .with_state(app);
    match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => {
            log::info!("Amuse sunucusu 127.0.0.1:{port} adresinde");
            let _ = axum::serve(l, router)
                .with_graceful_shutdown(async {
                    let _ = stop.await;
                })
                .await;
        }
        Err(e) => log::warn!("Amuse portu {port} açılamadı: {e}"),
    }
}

pub fn start(app: &AppHandle) {
    let mut cfg_events = app.state::<AppState>().config_events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut stop: Option<oneshot::Sender<()>> = None;
        loop {
            let cfg = app.state::<AppState>().cfg();
            if let Some(s) = stop.take() {
                let _ = s.send(());
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            }
            let port = cfg.opt_f64("amuse", "port", 9863.0) as u16;
            let shared = super::companion::port(&app) == Some(port);
            if cfg.enabled("amuse") && !shared {
                let port = cfg.opt_f64("amuse", "port", 9863.0) as u16;
                let (tx, rx) = oneshot::channel();
                stop = Some(tx);
                tauri::async_runtime::spawn(serve(app.clone(), port, rx));
            }
            // yalnızca bu eklentinin ayarı değişince yeniden kur
            loop {
                match cfg_events.recv().await {
                    Ok(id) if id == "amuse" || id == "companion-server" => break,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    _ => {}
                }
            }
        }
    });
}
