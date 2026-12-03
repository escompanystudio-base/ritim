//! ytmdesktop uyumlu "Companion Server" ("companion-server" eklentisi).
//! ytmdesktop'un telefon uygulamaları, Stream Deck eklentileri ve diğer istemcileri bu sunucuyla
//! doğrudan çalışır: REST /api/v1 + Socket.IO /api/v1/realtime + mDNS (_ytmdesktop._tcp).

use crate::page;
use crate::state::{AppState, PlayerState};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use parking_lot::Mutex;
use serde_json::{json, Value};
use socketioxide::extract::{Data, SocketRef, State as IoState};
use socketioxide::handler::ConnectHandler;
use socketioxide::SocketIo;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;
use tower_http::cors::CorsLayer;

const NS: &str = "/api/v1/realtime";
const ID: &str = "companion-server";

struct PendingCode {
    app_id: String,
    app_name: String,
    app_version: String,
    created: Instant,
}

static CODES: LazyLock<Mutex<HashMap<String, PendingCode>>> = LazyLock::new(Default::default);
static QUEUE_CACHE: LazyLock<Mutex<(Instant, Value)>> =
    LazyLock::new(|| Mutex::new((Instant::now() - Duration::from_secs(60), Value::Null)));

fn err(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({
            "statusCode": status.as_u16(),
            "code": code,
            "error": status.canonical_reason().unwrap_or(""),
            "message": message,
        })),
    )
        .into_response()
}

fn tokens(app: &AppHandle) -> Vec<Value> {
    app.state::<AppState>()
        .config
        .read()
        .secrets
        .get("companion.tokens")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn valid_token(app: &AppHandle, token: &str) -> bool {
    !token.is_empty() && tokens(app).iter().any(|t| t["token"].as_str() == Some(token))
}

fn authed(app: &AppHandle, headers: &HeaderMap) -> bool {
    let t = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.trim().trim_start_matches("Bearer ").to_string())
        .unwrap_or_default();
    valid_token(app, &t)
}

fn thumbs(url: &str) -> Value {
    if url.is_empty() {
        return json!([]);
    }
    json!([{ "url": url, "width": 544, "height": 544 }])
}

fn video_type(media: &str) -> i32 {
    match media {
        "MUSIC_VIDEO_TYPE_ATV" => 0,
        "MUSIC_VIDEO_TYPE_OMV" | "MUSIC_VIDEO_TYPE_UGC" | "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" => 1,
        "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK" => 2,
        "MUSIC_VIDEO_TYPE_PODCAST_EPISODE" => 3,
        _ => -1,
    }
}

/// Sayfadaki sırayı ytmdesktop biçimine çevirir (3 sn önbellekli).
async fn queue(app: &AppHandle, s: &PlayerState) -> Value {
    {
        let c = QUEUE_CACHE.lock();
        if c.0.elapsed() < Duration::from_secs(3) && !c.1.is_null() {
            return c.1.clone();
        }
    }
    let Ok(q) = page::request(app, "getQueue", Value::Null).await else {
        return Value::Null;
    };
    let items: Vec<Value> = q["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|i| {
            json!({
                "thumbnails": thumbs(i["thumbnail"].as_str().unwrap_or_default()),
                "title": i["title"],
                "author": i["artist"],
                "duration": i["duration"],
                "selected": i["selected"],
                "videoId": i["videoId"],
                "counterparts": null,
            })
        })
        .collect();
    let selected = items.iter().position(|i| i["selected"] == true).map(|i| i as i64).unwrap_or(-1);
    let v = json!({
        "autoplay": q["autoPlaying"].as_bool().unwrap_or(false),
        "items": items,
        "automixItems": [],
        "isGenerating": false,
        "isInfinite": false,
        "repeatMode": repeat_num(&s.repeat),
        "selectedItemIndex": selected,
        "shuffleEnabled": s.shuffle,
    });
    *QUEUE_CACHE.lock() = (Instant::now(), v.clone());
    v
}

fn repeat_num(r: &str) -> i32 {
    match r {
        "NONE" => 0,
        "ALL" => 1,
        "ONE" => 2,
        _ => -1,
    }
}

async fn ytmd_state(app: &AppHandle) -> Value {
    let s = app.state::<AppState>().player.read().clone();
    let q = queue(app, &s).await;
    let video = if s.has_song {
        json!({
            "author": s.artist,
            "channelId": "",
            "title": s.title,
            "album": if s.album.is_empty() { Value::Null } else { json!(s.album) },
            "albumId": null,
            "likeStatus": match s.like_status.as_str() { "DISLIKE" => 0, "LIKE" => 2, "INDIFFERENT" => 1, _ => -1 },
            "thumbnails": thumbs(&s.image_url),
            "durationSeconds": s.duration.round() as i64,
            "id": s.video_id,
            "isLive": false,
            "videoType": video_type(&s.media_type),
            "metadataFilled": true,
        })
    } else {
        Value::Null
    };
    json!({
        "player": {
            "trackState": if !s.has_song { -1 } else if s.is_paused { 0 } else { 1 },
            "videoProgress": s.elapsed,
            "volume": s.volume,
            "muted": s.muted,
            "adPlaying": s.is_ad,
            "queue": q,
        },
        "video": video,
        "playlistId": if s.playlist_id.is_empty() { Value::Null } else { json!(s.playlist_id) },
    })
}

async fn request_code(State(app): State<AppHandle>, Json(b): Json<Value>) -> Response {
    let cfg = app.state::<AppState>().cfg();
    if cfg.opt_str(ID, "authorization") == "off" {
        return err(StatusCode::FORBIDDEN, "AUTHORIZATION_DISABLED", "Authorization requests are disabled");
    }
    let app_id = b["appId"].as_str().unwrap_or_default().to_string();
    let app_name = b["appName"].as_str().unwrap_or_default().to_string();
    let app_version = b["appVersion"].as_str().unwrap_or_default().to_string();
    if app_id.len() < 2 || app_id.len() > 32 || app_name.len() < 2 || app_name.len() > 48 || app_version.is_empty() {
        return err(StatusCode::BAD_REQUEST, "FST_ERR_VALIDATION", "body must have appId, appName and appVersion");
    }
    let mut codes = CODES.lock();
    codes.retain(|_, c| c.created.elapsed() < Duration::from_secs(30));
    let code = loop {
        let n = uuid::Uuid::new_v4().as_u128() % 10_000;
        let c = format!("{n:04}");
        if !codes.contains_key(&c) {
            break c;
        }
    };
    codes.insert(code.clone(), PendingCode { app_id, app_name, app_version, created: Instant::now() });
    Json(json!({ "code": code })).into_response()
}

async fn request_token(State(app): State<AppHandle>, Json(b): Json<Value>) -> Response {
    let app_id = b["appId"].as_str().unwrap_or_default().to_string();
    let code = b["code"].as_str().unwrap_or_default().to_string();
    let pending = {
        let mut codes = CODES.lock();
        match codes.get(&code) {
            Some(c) if c.app_id == app_id && c.created.elapsed() < Duration::from_secs(30) => codes.remove(&code),
            _ => None,
        }
    };
    let Some(p) = pending else {
        return err(StatusCode::FORBIDDEN, "AUTHORIZATION_INVALID", "Authorization invalid");
    };
    let allowed = {
        use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
        let app2 = app.clone();
        let msg = crate::i18n::tf(
            &app,
            "\"{app}\" ({version}) Ritim'i uzaktan kontrol etmek istiyor.\n\nUygulamada görünen kod: {code}\n\nİzin verilsin mi?",
            &[("app", &p.app_name), ("version", &p.app_version), ("code", &code)],
        );
        let title = crate::i18n::t(&app, "Ritim — Bağlantı isteği");
        let ok = crate::i18n::t(&app, "İzin ver");
        let no = crate::i18n::t(&app, "Reddet");
        let task = tokio::task::spawn_blocking(move || {
            app2.dialog()
                .message(msg)
                .title(title)
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(ok, no))
                .blocking_show()
        });
        matches!(tokio::time::timeout(Duration::from_secs(60), task).await, Ok(Ok(true)))
    };
    if !allowed {
        return err(StatusCode::FORBIDDEN, "AUTHORIZATION_DENIED", "Authorization denied");
    }
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let state = app.state::<AppState>();
    {
        let mut cfg = state.config.write();
        let list = cfg.secrets.entry("companion.tokens").or_insert_with(|| json!([]));
        if let Some(a) = list.as_array_mut() {
            a.retain(|t| t["appId"].as_str() != Some(p.app_id.as_str()));
            a.push(json!({
                "id": uuid::Uuid::new_v4().to_string(),
                "appId": p.app_id,
                "appName": p.app_name,
                "appVersion": p.app_version,
                "token": token,
            }));
        }
    }
    state.save_config();
    Json(json!({ "token": token })).into_response()
}

async fn get_state(State(app): State<AppHandle>, headers: HeaderMap) -> Response {
    if !authed(&app, &headers) {
        return err(StatusCode::UNAUTHORIZED, "UNAUTHENTICATED", "Authentication not provided or invalid");
    }
    Json(ytmd_state(&app).await).into_response()
}

async fn get_playlists(State(app): State<AppHandle>, headers: HeaderMap) -> Response {
    if !authed(&app, &headers) {
        return err(StatusCode::UNAUTHORIZED, "UNAUTHENTICATED", "Authentication not provided or invalid");
    }
    match page::request(&app, "getPlaylists", Value::Null).await {
        Ok(v) => Json(v).into_response(),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "YOUTUBE_MUSIC_TIMEOUT", "Timed out waiting for YouTube Music"),
    }
}

async fn command(State(app): State<AppHandle>, headers: HeaderMap, Json(b): Json<Value>) -> Response {
    if !authed(&app, &headers) {
        return err(StatusCode::UNAUTHORIZED, "UNAUTHENTICATED", "Authentication not provided or invalid");
    }
    let data = &b["data"];
    let s = app.state::<AppState>().player.read().clone();
    let c = |name: &str, arg: Value| page::command(&app, name, arg);
    match b["command"].as_str().unwrap_or_default() {
        "playPause" => c("playPause", Value::Null),
        "play" => c("play", Value::Null),
        "pause" => c("pause", Value::Null),
        "volumeUp" => c("volumeStep", json!(10)),
        "volumeDown" => c("volumeStep", json!(-10)),
        "setVolume" => {
            let v = data.as_f64().unwrap_or(-1.0);
            if !(0.0..=100.0).contains(&v) {
                return err(StatusCode::BAD_REQUEST, "INVALID_VOLUME", "Invalid volume");
            }
            c("setVolume", json!(v));
        }
        "mute" => c("mute", Value::Null),
        "unmute" => c("unmute", Value::Null),
        "seekTo" => {
            let p = data.as_f64().unwrap_or(-1.0);
            if p < 0.0 || (s.duration > 0.0 && p > s.duration) {
                return err(StatusCode::BAD_REQUEST, "INVALID_POSITION", "Invalid position");
            }
            c("seek", json!(p));
        }
        "changeVideo" => {
            if data["videoId"].is_null() && data["playlistId"].is_null() {
                return err(StatusCode::BAD_REQUEST, "INVALID_CHANGE_VIDEO_REQUEST", "videoId or playlistId required");
            }
            c("playVideo", json!({ "videoId": data["videoId"], "playlistId": data["playlistId"] }));
        }
        "next" => c("next", Value::Null),
        "previous" => c("previous", Value::Null),
        "repeatMode" => {
            let m = match data.as_i64() {
                Some(0) => "NONE",
                Some(1) => "ALL",
                Some(2) => "ONE",
                _ => return err(StatusCode::BAD_REQUEST, "INVALID_REPEAT_MODE", "Invalid repeat mode"),
            };
            c("setRepeat", json!(m));
        }
        "shuffle" => c("shuffle", Value::Null),
        "playQueueIndex" => {
            let i = data.as_i64().unwrap_or(-1);
            if i < 0 {
                return err(StatusCode::BAD_REQUEST, "INVALID_QUEUE_INDEX", "Invalid queue index");
            }
            let _ = page::request(&app, "setQueueIndex", json!({ "index": i })).await;
        }
        "toggleLike" => c("like", Value::Null),
        "toggleDislike" => c("dislike", Value::Null),
        "queueAdd" => {
            let (v, p) = (&data["videoId"], &data["playlistId"]);
            if v.is_null() == p.is_null() {
                return err(StatusCode::BAD_REQUEST, "INVALID_QUEUE_ADD_REQUEST", "Exactly one of videoId or playlistId");
            }
            let _ = page::request(&app, "addToQueue", json!({ "videoId": v, "playlistId": p, "index": data["index"] })).await;
        }
        "queueRemove" => {
            let _ = page::request(&app, "removeQueue", json!({ "index": data.as_i64().unwrap_or(-1) })).await;
        }
        "queueMove" => {
            let _ = page::request(&app, "moveQueue", json!({ "index": data["fromIndex"], "toIndex": data["toIndex"] })).await;
        }
        other => return err(StatusCode::BAD_REQUEST, "FST_ERR_VALIDATION", &format!("unknown command {other}")),
    }
    *QUEUE_CACHE.lock() = (Instant::now() - Duration::from_secs(60), Value::Null);
    StatusCode::NO_CONTENT.into_response()
}

async fn io_auth(_s: SocketRef, Data(auth): Data<Value>, IoState(app): IoState<AppHandle>) -> Result<(), String> {
    let token = auth["token"].as_str().unwrap_or_default();
    if valid_token(&app, token) {
        Ok(())
    } else {
        Err("Authentication not provided or invalid".into())
    }
}

async fn io_connect(_s: SocketRef) {
    log::info!("Companion realtime istemcisi bağlandı");
}

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "ritim".into())
        .to_lowercase()
}

async fn serve(app: AppHandle, port: u16, stop: oneshot::Receiver<()>) {
    let (io_layer, io) = SocketIo::builder().with_state(app.clone()).build_layer();
    io.ns(NS, io_connect.with(io_auth));

    let api = Router::new()
        .route("/auth/requestcode", post(request_code))
        .route("/auth/request", post(request_token))
        .route("/state", get(get_state))
        .route("/playlists", get(get_playlists))
        .route("/command", post(command));
    let mut router = Router::new()
        .route("/metadata", get(|| async { Json(json!({ "apiVersions": ["v1"] })) }))
        .nest("/api/v1", api);
    // Amuse widget'ı aynı 9863 portunu kullanır; ikisi birlikte açıksa aynı sunucuda sun.
    let cfg = app.state::<AppState>().cfg();
    if cfg.enabled("amuse") && cfg.opt_f64("amuse", "port", 9863.0) as u16 == port {
        router = router
            .route("/query", get(super::amuse::query))
            .route("/api", get(super::amuse::query));
    }
    let router = router.layer(io_layer).layer(CorsLayer::permissive()).with_state(app.clone());

    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
        Ok(l) => l,
        Err(e) => {
            log::warn!("Companion sunucusu {port} portunu açamadı: {e}");
            return;
        }
    };
    log::info!("Companion sunucusu 0.0.0.0:{port} adresinde");

    // mDNS duyurusu (ytmdesktop istemcileri sunucuyu ağda bu şekilde bulur)
    let mdns = mdns_sd::ServiceDaemon::new().ok().and_then(|d| {
        let host = hostname();
        let info = mdns_sd::ServiceInfo::new(
            "_ytmdesktop._tcp.local.",
            &host,
            &format!("{host}.local."),
            "",
            port,
            None::<HashMap<String, String>>,
        )
        .ok()?
        .enable_addr_auto();
        let full = info.get_fullname().to_string();
        d.register(info).ok()?;
        log::info!("mDNS duyurusu: {full}");
        Some((d, full))
    });

    // Durum yayını
    let mut events = app.state::<AppState>().events.subscribe();
    let app2 = app.clone();
    let io2 = io.clone();
    let pump = tokio::spawn(async move {
        let mut last = Instant::now() - Duration::from_secs(5);
        loop {
            let ev = match events.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                Err(_) => continue,
            };
            use crate::state::Change;
            if ev.change == Change::Tick && last.elapsed() < Duration::from_millis(900) {
                continue;
            }
            if ev.change == Change::Track {
                *QUEUE_CACHE.lock() = (Instant::now() - Duration::from_secs(60), Value::Null);
            }
            last = Instant::now();
            let st = ytmd_state(&app2).await;
            if let Some(ns) = io2.of(NS) {
                let _ = ns.emit("state-update", &st).await;
            }
        }
    });

    let _ = axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = stop.await;
        })
        .await;
    pump.abort();
    if let Some((d, full)) = mdns {
        let _ = d.unregister(&full);
        let _ = d.shutdown();
    }
}

pub fn port(app: &AppHandle) -> Option<u16> {
    let cfg = app.state::<AppState>().cfg();
    cfg.enabled(ID).then(|| cfg.opt_f64(ID, "port", 9863.0) as u16)
}

pub fn start(app: &AppHandle) {
    let mut cfg_events = app.state::<AppState>().config_events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut stop: Option<oneshot::Sender<()>> = None;
        loop {
            if let Some(s) = stop.take() {
                let _ = s.send(());
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            if let Some(p) = port(&app) {
                let (tx, rx) = oneshot::channel();
                stop = Some(tx);
                tauri::async_runtime::spawn(serve(app.clone(), p, rx));
            }
            loop {
                match cfg_events.recv().await {
                    Ok(id) if id == ID || id == "amuse" => break,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    _ => {}
                }
            }
        }
    });
}
