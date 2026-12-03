//! Birlikte dinleme ("music-together" eklentisi).
//! Oda sahibi yerel ağda bir WebSocket odası açar; misafirler bağlanır ve sahibin çaldığını
//! aynı saniyede çalar. Misafirler sıraya şarkı önerebilir.

use crate::page;
use crate::state::{AppState, Change, PlayerState};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::sync::{broadcast, mpsc, oneshot};

#[derive(Default)]
struct Status {
    role: String,
    connected: bool,
    peers: Vec<String>,
    error: String,
    address: String,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(Default::default);
static GUEST_TX: LazyLock<Mutex<Option<mpsc::UnboundedSender<String>>>> = LazyLock::new(Default::default);

pub fn status() -> Value {
    let s = STATUS.lock();
    json!({ "role": s.role, "connected": s.connected, "peers": s.peers, "error": s.error, "address": s.address })
}

fn sync_msg(s: &PlayerState) -> String {
    json!({
        "type": "sync",
        "videoId": s.video_id,
        "playlistId": s.playlist_id,
        "elapsed": s.elapsed,
        "paused": s.is_paused,
        "title": s.title,
        "artist": s.artist,
    })
    .to_string()
}

/// Misafir tarafı: sayfadaki "Odaya öner" düğmesinden çağrılır.
pub fn suggest(app: &AppHandle, video_id: String, title: String) {
    let name = app.state::<AppState>().cfg().opt_str("music-together", "name");
    if let Some(tx) = GUEST_TX.lock().as_ref() {
        let _ = tx.send(json!({ "type": "suggest", "videoId": video_id, "title": title, "from": name }).to_string());
    }
}

#[derive(Clone)]
struct HostCtx {
    app: AppHandle,
    out: broadcast::Sender<String>,
}

async fn host_ws(State(ctx): State<HostCtx>, ws: WebSocketUpgrade) -> axum::response::Response {
    ws.on_upgrade(move |socket| host_peer(ctx, socket))
}

async fn host_peer(ctx: HostCtx, socket: WebSocket) {
    let (mut tx, mut rx) = socket.split();
    let mut out = ctx.out.subscribe();
    let mut name = String::from("Misafir");
    let first = sync_msg(&ctx.app.state::<AppState>().player.read());
    if tx.send(Message::Text(first.into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            m = out.recv() => {
                let Ok(m) = m else { break };
                if tx.send(Message::Text(m.into())).await.is_err() { break; }
            }
            m = rx.next() => {
                let Some(Ok(Message::Text(t))) = m else {
                    if matches!(m, Some(Ok(_))) { continue; }
                    break;
                };
                let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                match v["type"].as_str() {
                    Some("hello") => {
                        name = v["name"].as_str().unwrap_or("Misafir").chars().take(32).collect();
                        STATUS.lock().peers.push(name.clone());
                        page::command(&ctx.app, "toast", json!(format!("{name} odaya katıldı")));
                    }
                    Some("suggest") => {
                        let vid = v["videoId"].as_str().unwrap_or_default().to_string();
                        if vid.len() == 11 {
                            let title = v["title"].as_str().unwrap_or_default();
                            page::command(&ctx.app, "toast", json!(format!("{name} sıraya ekledi: {title}")));
                            let _ = page::request(&ctx.app, "addToQueue", json!({ "videoId": vid, "insertPosition": "INSERT_AT_END" })).await;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let mut st = STATUS.lock();
    if let Some(i) = st.peers.iter().position(|p| *p == name) {
        st.peers.remove(i);
    }
}

async fn run_host(app: AppHandle, port: u16, stop: oneshot::Receiver<()>) {
    let (out, _) = broadcast::channel::<String>(64);
    let ctx = HostCtx { app: app.clone(), out: out.clone() };
    let router = Router::new().route("/", get(host_ws)).with_state(ctx);
    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
        Ok(l) => l,
        Err(e) => {
            STATUS.lock().error = format!("Oda açılamadı: {e}");
            return;
        }
    };
    {
        let mut st = STATUS.lock();
        st.connected = true;
        st.error.clear();
        st.address = format!("{}:{port}", local_ip().unwrap_or_else(|| "bu-bilgisayar".into()));
    }
    // Durum yayını
    let mut events = app.state::<AppState>().events.subscribe();
    let pump = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        let mut last = PlayerState::default();
        loop {
            tokio::select! {
                ev = events.recv() => {
                    let Ok(ev) = ev else { continue };
                    last = ev.state.clone();
                    if matches!(ev.change, Change::Track | Change::PlayPause | Change::Seek) {
                        let _ = out.send(sync_msg(&last));
                    }
                }
                _ = ticker.tick() => { if last.has_song { let _ = out.send(sync_msg(&last)); } }
            }
        }
    });
    let _ = axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = stop.await;
        })
        .await;
    pump.abort();
    let mut st = STATUS.lock();
    st.connected = false;
    st.peers.clear();
}

fn local_ip() -> Option<String> {
    // Hangi arayüzün dışarı çıktığını öğrenmek için UDP "bağlantısı" (paket gönderilmez).
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

async fn run_guest(app: AppHandle, address: String, mut stop: oneshot::Receiver<()>) {
    let url = if address.starts_with("ws://") { address.clone() } else { format!("ws://{address}/") };
    loop {
        STATUS.lock().address = address.clone();
        let conn = tokio::select! {
            c = tokio_tungstenite::connect_async(url.as_str()) => c,
            _ = &mut stop => return,
        };
        match conn {
            Ok((ws, _)) => {
                {
                    let mut st = STATUS.lock();
                    st.connected = true;
                    st.error.clear();
                }
                page::command(&app, "toast", json!("Odaya bağlanıldı"));
                let (mut tx, mut rx) = ws.split();
                let (gtx, mut grx) = mpsc::unbounded_channel::<String>();
                *GUEST_TX.lock() = Some(gtx);
                let name = app.state::<AppState>().cfg().opt_str("music-together", "name");
                let _ = tx
                    .send(tokio_tungstenite::tungstenite::Message::Text(json!({ "type": "hello", "name": name }).to_string().into()))
                    .await;
                loop {
                    tokio::select! {
                        _ = &mut stop => { let _ = tx.close().await; *GUEST_TX.lock() = None; return; }
                        m = grx.recv() => {
                            let Some(m) = m else { break };
                            if tx.send(tokio_tungstenite::tungstenite::Message::Text(m.into())).await.is_err() { break; }
                        }
                        m = rx.next() => {
                            match m {
                                Some(Ok(tokio_tungstenite::tungstenite::Message::Text(t))) => {
                                    if let Ok(v) = serde_json::from_str::<Value>(&t) {
                                        if v["type"] == "sync" {
                                            page::command(&app, "togetherSync", v);
                                        }
                                    }
                                }
                                Some(Ok(_)) => {}
                                _ => break,
                            }
                        }
                    }
                }
                *GUEST_TX.lock() = None;
                let mut st = STATUS.lock();
                st.connected = false;
                st.error = "Bağlantı koptu, yeniden deneniyor…".into();
            }
            Err(e) => {
                let mut st = STATUS.lock();
                st.connected = false;
                st.error = format!("Bağlanılamadı: {e}");
            }
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            _ = &mut stop => return,
        }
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
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            *STATUS.lock() = Status::default();
            let cfg = app.state::<AppState>().cfg();
            let id = "music-together";
            // İnternet modu sayfa tarafında (WebRTC) çalışır; burada yalnızca yerel ağ modu.
            let lan = cfg.opt_str(id, "mode") == "lan";
            let role = if cfg.enabled(id) && lan { cfg.opt_str(id, "role") } else { "off".into() };
            STATUS.lock().role = role.clone();
            let (tx, rx) = oneshot::channel();
            match role.as_str() {
                "host" => {
                    stop = Some(tx);
                    let port = cfg.opt_f64(id, "port", 26540.0) as u16;
                    tauri::async_runtime::spawn(run_host(app.clone(), port, rx));
                }
                "guest" => {
                    let addr = cfg.opt_str(id, "hostAddress").trim().to_string();
                    if addr.is_empty() {
                        STATUS.lock().error = "Oda adresi girilmedi".into();
                    } else {
                        stop = Some(tx);
                        tauri::async_runtime::spawn(run_guest(app.clone(), addr, rx));
                    }
                }
                _ => {}
            }
            loop {
                match cfg_events.recv().await {
                    Ok(i) if i == id => break,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    _ => {}
                }
            }
        }
    });
}
