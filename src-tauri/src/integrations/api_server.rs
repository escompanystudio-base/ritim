//! REST + WebSocket API sunucusu ("api-server" eklentisi).
//! Yollar Pear Desktop'ın /api/v1 sürümüyle uyumludur; mevcut istemciler doğrudan çalışır.

use crate::page;
use crate::state::{AppState, Change, PlayerState};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;
use tower_http::cors::CorsLayer;

type Ctx = State<AppHandle>;

fn song_info(s: &PlayerState) -> Value {
    json!({
        "title": s.title,
        "alternativeTitle": s.alternative_title,
        "artist": s.artist,
        "views": s.views,
        "uploadDate": s.upload_date,
        "imageSrc": s.image_url,
        "isPaused": s.is_paused,
        "songDuration": s.duration,
        "elapsedSeconds": s.elapsed,
        "url": s.url,
        "album": if s.album.is_empty() { Value::Null } else { json!(s.album) },
        "videoId": s.video_id,
        "playlistId": s.playlist_id,
        "mediaType": s.media_type,
        "tags": [],
    })
}

fn tokens(app: &AppHandle) -> Vec<String> {
    app.state::<AppState>()
        .config
        .read()
        .secrets
        .get("api.tokens")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

async fn auth_mw(State(app): Ctx, headers: HeaderMap, req: Request, next: Next) -> Response {
    let mode = app.state::<AppState>().cfg().opt_str("api-server", "auth");
    if mode == "none" {
        return next.run(req).await;
    }
    let token = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::trim)
        .map(String::from)
        // WebSocket istemcileri başlık gönderemeyebilir: ?token=
        .or_else(|| {
            req.uri().query().and_then(|q| {
                url::form_urlencoded::parse(q.as_bytes())
                    .find(|(k, _)| k == "token")
                    .map(|(_, v)| v.to_string())
            })
        });
    match token {
        Some(t) if tokens(&app).contains(&t) => next.run(req).await,
        _ => (StatusCode::UNAUTHORIZED, Json(json!({ "error": "yetkisiz" }))).into_response(),
    }
}

/// POST /auth/{id}: kullanıcıya onay sorar, kabul edilirse erişim jetonu verir.
async fn auth_request(State(app): Ctx, Path(id): Path<String>) -> Response {
    let mode = app.state::<AppState>().cfg().opt_str("api-server", "auth");
    let allowed = if mode == "none" {
        true
    } else {
        use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
        let app2 = app.clone();
        let name: String = id.chars().take(64).collect();
        let msg = crate::i18n::tf(
            &app,
            "\"{name}\" adlı uygulama Ritim'i uzaktan kontrol etmek istiyor.\nİzin verilsin mi?",
            &[("name", &name)],
        );
        let title = crate::i18n::t(&app, "Ritim — API erişim isteği");
        let (ok, no) = (crate::i18n::t(&app, "İzin ver"), crate::i18n::t(&app, "Reddet"));
        tokio::task::spawn_blocking(move || {
            app2.dialog()
                .message(msg)
                .title(title)
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(ok, no))
                .blocking_show()
        })
        .await
        .unwrap_or(false)
    };
    if !allowed {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "reddedildi" }))).into_response();
    }
    let token = uuid::Uuid::new_v4().simple().to_string();
    let state = app.state::<AppState>();
    {
        let mut cfg = state.config.write();
        let list = cfg.secrets.entry("api.tokens").or_insert_with(|| json!([]));
        if let Some(a) = list.as_array_mut() {
            a.push(json!(token));
        }
    }
    state.save_config();
    Json(json!({ "accessToken": token })).into_response()
}

fn cmd(app: &AppHandle, c: &str, arg: Value) -> StatusCode {
    page::command(app, c, arg);
    StatusCode::NO_CONTENT
}

async fn page_req(app: &AppHandle, method: &str, args: Value) -> Response {
    match page::request(app, method, args).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": e }))).into_response(),
    }
}

fn num(body: &Option<Json<Value>>, key: &str) -> f64 {
    body.as_ref()
        .and_then(|b| b.get(key))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn api_routes() -> Router<AppHandle> {
    Router::new()
        .route("/previous", post(|State(a): Ctx| async move { cmd(&a, "previous", Value::Null) }))
        .route("/next", post(|State(a): Ctx| async move { cmd(&a, "next", Value::Null) }))
        .route("/play", post(|State(a): Ctx| async move { cmd(&a, "play", Value::Null) }))
        .route("/pause", post(|State(a): Ctx| async move { cmd(&a, "pause", Value::Null) }))
        .route("/toggle-play", post(|State(a): Ctx| async move { cmd(&a, "playPause", Value::Null) }))
        .route("/like", post(|State(a): Ctx| async move { cmd(&a, "like", Value::Null) }))
        .route("/dislike", post(|State(a): Ctx| async move { cmd(&a, "dislike", Value::Null) }))
        .route(
            "/like-state",
            get(|State(a): Ctx| async move {
                let s = a.state::<AppState>().player.read().like_status.clone();
                Json(json!({ "state": if s.is_empty() { Value::Null } else { json!(s) } }))
            }),
        )
        .route(
            "/seek-to",
            post(|State(a): Ctx, b: Option<Json<Value>>| async move { cmd(&a, "seek", json!(num(&b, "seconds"))) }),
        )
        .route(
            "/go-back",
            post(|State(a): Ctx, b: Option<Json<Value>>| async move { cmd(&a, "seekBy", json!(-num(&b, "seconds"))) }),
        )
        .route(
            "/go-forward",
            post(|State(a): Ctx, b: Option<Json<Value>>| async move { cmd(&a, "seekBy", json!(num(&b, "seconds"))) }),
        )
        .route(
            "/shuffle",
            get(|State(a): Ctx| async move {
                Json(json!({ "state": a.state::<AppState>().player.read().shuffle }))
            })
            .post(|State(a): Ctx| async move { cmd(&a, "shuffle", Value::Null) }),
        )
        .route(
            "/repeat-mode",
            get(|State(a): Ctx| async move {
                Json(json!({ "mode": a.state::<AppState>().player.read().repeat }))
            }),
        )
        .route(
            "/switch-repeat",
            post(|State(a): Ctx, b: Option<Json<Value>>| async move {
                let n = num(&b, "iteration").max(1.0);
                cmd(&a, "switchRepeat", json!(n))
            }),
        )
        .route(
            "/volume",
            get(|State(a): Ctx| async move {
                let s = a.state::<AppState>().player.read().clone();
                Json(json!({ "state": s.volume, "isMuted": s.muted }))
            })
            .post(|State(a): Ctx, b: Option<Json<Value>>| async move { cmd(&a, "setVolume", json!(num(&b, "volume"))) }),
        )
        .route("/toggle-mute", post(|State(a): Ctx| async move { cmd(&a, "toggleMute", Value::Null) }))
        .route(
            "/fullscreen",
            get(|State(a): Ctx| async move { page_req(&a, "getFullscreen", Value::Null).await }).post(
                |State(a): Ctx, b: Option<Json<Value>>| async move {
                    let on = b.as_ref().and_then(|b| b.get("state")).and_then(Value::as_bool).unwrap_or(false);
                    cmd(&a, "fullscreen", json!(on))
                },
            ),
        )
        .route("/song", get(song))
        .route("/song-info", get(song))
        .route(
            "/queue",
            get(|State(a): Ctx| async move { page_req(&a, "getQueue", Value::Null).await })
                .post(|State(a): Ctx, Json(b): Json<Value>| async move { page_req(&a, "addToQueue", b).await })
                .patch(|State(a): Ctx, Json(b): Json<Value>| async move { page_req(&a, "setQueueIndex", b).await })
                .delete(|State(a): Ctx| async move { page_req(&a, "clearQueue", Value::Null).await }),
        )
        .route("/queue-info", get(|State(a): Ctx| async move { page_req(&a, "getQueue", Value::Null).await }))
        .route("/queue/next", get(|State(a): Ctx| async move { page_req(&a, "getNextSong", Value::Null).await }))
        .route(
            "/queue/{index}",
            patch(|State(a): Ctx, Path(i): Path<i64>, Json(b): Json<Value>| async move {
                page_req(&a, "moveQueue", json!({ "index": i, "toIndex": b.get("toIndex") })).await
            })
            .delete(|State(a): Ctx, Path(i): Path<i64>| async move {
                page_req(&a, "removeQueue", json!({ "index": i })).await
            }),
        )
        .route(
            "/search",
            post(|State(a): Ctx, Json(b): Json<Value>| async move { page_req(&a, "search", b).await }),
        )
        .route("/ws", get(ws_upgrade))
}

async fn song(State(a): Ctx) -> Response {
    let s = a.state::<AppState>().player.read().clone();
    if !s.has_song {
        return StatusCode::NO_CONTENT.into_response();
    }
    Json(song_info(&s)).into_response()
}

async fn ws_upgrade(State(a): Ctx, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| ws_loop(a, socket))
}

async fn ws_loop(app: AppHandle, mut socket: WebSocket) {
    let state = app.state::<AppState>();
    let mut rx = state.events.subscribe();
    let s = state.player.read().clone();
    let hello = json!({
        "type": "PLAYER_INFO",
        "song": song_info(&s),
        "isPlaying": !s.is_paused,
        "muted": s.muted,
        "position": s.elapsed,
        "volume": s.volume,
        "repeat": s.repeat,
        "shuffle": s.shuffle,
    });
    if socket.send(Message::Text(hello.to_string().into())).await.is_err() {
        return;
    }
    let mut prev = s;
    loop {
        tokio::select! {
            ev = rx.recv() => {
                let ev = match ev {
                    Ok(ev) => ev,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    Err(_) => continue,
                };
                let s = ev.state;
                let mut out = Vec::new();
                match ev.change {
                    Change::Track => out.push(json!({ "type": "VIDEO_CHANGED", "song": song_info(&s), "position": s.elapsed })),
                    Change::PlayPause => out.push(json!({ "type": "PLAYER_STATE_CHANGED", "isPlaying": !s.is_paused, "position": s.elapsed })),
                    Change::Seek | Change::Tick => out.push(json!({ "type": "POSITION_CHANGED", "position": s.elapsed })),
                    Change::Meta => {}
                }
                if s.volume != prev.volume || s.muted != prev.muted {
                    out.push(json!({ "type": "VOLUME_CHANGED", "volume": s.volume, "muted": s.muted }));
                }
                if s.repeat != prev.repeat {
                    out.push(json!({ "type": "REPEAT_CHANGED", "repeat": s.repeat }));
                }
                if s.shuffle != prev.shuffle {
                    out.push(json!({ "type": "SHUFFLE_CHANGED", "shuffle": s.shuffle }));
                }
                prev = s;
                for m in out {
                    if socket.send(Message::Text(m.to_string().into())).await.is_err() {
                        return;
                    }
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn serve(app: AppHandle, host: String, port: u16, stop: oneshot::Receiver<()>) {
    let api = api_routes().layer(middleware::from_fn_with_state(app.clone(), auth_mw));
    let router = Router::new()
        .route(
            "/",
            get(|| async {
                Json(json!({
                    "name": "Ritim API",
                    "version": "v1",
                    "auth": "POST /auth/{istemci-adı} ile jeton al, ardından 'Authorization: Bearer <jeton>' gönder",
                    "websocket": "/api/v1/ws",
                }))
            }),
        )
        .route("/auth/{id}", post(auth_request))
        .nest("/api/v1", api)
        .layer(CorsLayer::permissive())
        .with_state(app);
    match tokio::net::TcpListener::bind((host.as_str(), port)).await {
        Ok(l) => {
            log::info!("API sunucusu {host}:{port} adresinde");
            let _ = axum::serve(l, router)
                .with_graceful_shutdown(async {
                    let _ = stop.await;
                })
                .await;
        }
        Err(e) => log::warn!("API sunucusu {host}:{port} açılamadı: {e}"),
    }
}

pub fn start(app: &AppHandle) {
    let mut cfg_events = app.state::<AppState>().config_events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut stop: Option<oneshot::Sender<()>> = None;
        loop {
            if let Some(s) = stop.take() {
                let _ = s.send(());
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
            let cfg = app.state::<AppState>().cfg();
            if cfg.enabled("api-server") {
                let mut host = cfg.opt_str("api-server", "hostname");
                if host.is_empty() {
                    host = "127.0.0.1".into();
                }
                let port = cfg.opt_f64("api-server", "port", 26538.0) as u16;
                let (tx, rx) = oneshot::channel();
                stop = Some(tx);
                tauri::async_runtime::spawn(serve(app.clone(), host, port, rx));
            }
            loop {
                match cfg_events.recv().await {
                    Ok(id) if id == "api-server" => break,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    _ => {}
                }
            }
        }
    });
}
