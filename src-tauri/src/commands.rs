//! Sayfanın ve yerel pencerelerin çağırdığı Tauri komutları.

use crate::state::{AppState, Change, PlayerEvent, PlayerState};
use crate::{integrations, page, windows};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager, State};

fn parse_change(s: &str) -> Change {
    match s {
        "track" => Change::Track,
        "playpause" => Change::PlayPause,
        "seek" => Change::Seek,
        "tick" => Change::Tick,
        _ => Change::Meta,
    }
}

#[tauri::command]
pub fn player_update(app: AppHandle, state: State<'_, AppState>, change: String, player: PlayerState) {
    let change = parse_change(&change);
    *state.player.write() = player.clone();
    let _ = state.events.send(PlayerEvent {
        change,
        state: player.clone(),
    });
    // mini oynatıcı ve ayarlar penceresi için
    let _ = app.emit("player-state", json!({ "change": change, "state": player }));
}

#[tauri::command]
pub fn page_response(state: State<'_, AppState>, id: u64, value: Value) {
    if let Some(tx) = state.pending.lock().remove(&id) {
        let _ = tx.send(value);
    }
}

#[tauri::command]
pub fn nav_update(state: State<'_, AppState>, url: String) {
    if url.starts_with(windows::HOME) {
        state.config.write().general.last_url = url;
    }
}

#[tauri::command]
pub fn get_catalog(app: AppHandle) -> Value {
    crate::i18n::catalog(crate::i18n::lang(&app))
}

#[tauri::command]
pub fn get_i18n(app: AppHandle) -> Value {
    let lang = crate::i18n::lang(&app);
    json!({ "lang": lang, "dict": crate::i18n::dict(lang) })
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Value {
    let cfg = state.cfg();
    let mut v = cfg.public_json();
    // hangi hesapların bağlı olduğunu (anahtarları göstermeden) bildir
    v["connected"] = json!({
        "lastfm": cfg.secret("lastfm.session").is_some(),
        "lastfmUser": cfg.secret("lastfm.user"),
        "companionClients": cfg.secrets.get("companion.tokens").and_then(Value::as_array).map(|a| a.iter().map(|t| t["appName"].clone()).collect::<Vec<_>>()).unwrap_or_default(),
        "apiClients": cfg.secrets.get("api.tokens").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0),
    });
    v["update"] = integrations::updater::last().unwrap_or(Value::Null);
    v["version"] = json!(env!("CARGO_PKG_VERSION"));
    v["shortcutErrors"] = json!(*integrations::shortcuts::FAILED.lock());
    v
}

#[tauri::command]
pub fn get_player_state(state: State<'_, AppState>) -> PlayerState {
    state.player.read().clone()
}

/// Bir eklentinin ayarlarını birleştirir. `true` dönerse uygulamanın yeniden başlatılması gerekir.
#[tauri::command]
pub fn set_plugin(app: AppHandle, state: State<'_, AppState>, id: String, values: Map<String, Value>) -> bool {
    let needs_restart = crate::config::CATALOG
        .iter()
        .find(|p| p["id"] == id.as_str())
        .and_then(|p| p["restart"].as_bool())
        .unwrap_or(false);
    {
        let mut cfg = state.config.write();
        let entry = cfg.plugins.entry(id.clone()).or_insert_with(|| json!({}));
        if let Some(obj) = entry.as_object_mut() {
            for (k, v) in values {
                obj.insert(k, v);
            }
        }
    }
    state.save_config();
    page::push_config(&app);
    let _ = state.config_events.send(id);
    needs_restart
}

#[tauri::command]
pub fn set_general(app: AppHandle, state: State<'_, AppState>, values: Map<String, Value>) -> Result<(), String> {
    {
        let mut cfg = state.config.write();
        let mut g = serde_json::to_value(&cfg.general).map_err(|e| e.to_string())?;
        for (k, v) in values {
            g[k] = v;
        }
        cfg.general = serde_json::from_value(g).map_err(|e| e.to_string())?;
    }
    state.save_config();
    let cfg = state.cfg();
    if let Some(w) = app.get_webview_window(page::MAIN) {
        let _ = w.set_zoom(cfg.general.zoom);
    }
    integrations::system::apply_autostart(&app, cfg.general.autostart);
    page::push_config(&app);
    let _ = state.config_events.send("general".into());
    Ok(())
}

#[tauri::command]
pub async fn plugin_action(app: AppHandle, id: String, action: String) -> Result<Value, String> {
    match (id.as_str(), action.as_str()) {
        ("scrobbler", "lastfm-connect") => integrations::scrobbler::lastfm_connect(app).await,
        ("scrobbler", "lastfm-disconnect") => {
            let state = app.state::<AppState>();
            {
                let mut cfg = state.config.write();
                cfg.secrets.remove("lastfm.session");
                cfg.secrets.remove("lastfm.user");
            }
            state.save_config();
            Ok(json!({ "ok": true }))
        }
        ("updater", "update-check") => integrations::updater::check(&app).await,
        ("updater", "update-install") => integrations::updater::install(&app).await,
        ("companion-server", "revoke-all") | ("api-server", "revoke-all") => {
            let key = if id == "api-server" { "api.tokens" } else { "companion.tokens" };
            let state = app.state::<AppState>();
            state.config.write().secrets.remove(key);
            state.save_config();
            Ok(json!({ "ok": true }))
        }
        ("downloader", "prepare-tools") => {
            let cfg = app.state::<AppState>().cfg();
            let y = integrations::tools::ytdlp(&app, &cfg.opt_str("downloader", "ytdlpPath")).await?;
            let js = integrations::tools::js_runtime(&app).await?;
            let f = integrations::tools::ffmpeg_dir(&app).await?;
            Ok(json!({ "ok": true, "ytdlp": y, "js": js, "ffmpeg": f }))
        }
        _ => Err(format!("bilinmeyen işlem: {id}/{action}")),
    }
}

#[tauri::command]
pub fn player_command(app: AppHandle, cmd: String, arg: Option<Value>) {
    page::command(&app, &cmd, arg.unwrap_or(Value::Null));
}

/// Not: Windows'ta senkron komut içinde pencere oluşturmak WebView2'yi kilitler; bu yüzden async.
#[tauri::command]
pub async fn window_action(app: AppHandle, window: tauri::WebviewWindow, action: String) {
    let main = app.get_webview_window(page::MAIN);
    match action.as_str() {
        "minimize" => {
            let _ = window.minimize();
        }
        "maximize" => {
            if window.is_maximized().unwrap_or(false) {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        }
        "close" => {
            let _ = window.close();
        }
        "drag" => {
            let _ = window.start_dragging();
        }
        "settings" => windows::open_settings(&app),
        "mini" => windows::toggle_mini(&app),
        "show-main" => page::show_main(&app),
        "reload" => {
            if let Some(m) = main {
                let _ = m.eval("location.reload()");
            }
        }
        "home" => {
            if let Some(m) = main {
                let _ = m.eval(&format!("location.href = {:?}", windows::HOME));
            }
        }
        "devtools" => {
            #[cfg(debug_assertions)]
            window.open_devtools();
        }
        "zoom-in" | "zoom-out" | "zoom-reset" => {
            let state = app.state::<AppState>();
            let z = {
                let mut cfg = state.config.write();
                let z = match action.as_str() {
                    "zoom-in" => (cfg.general.zoom + 0.1).min(3.0),
                    "zoom-out" => (cfg.general.zoom - 0.1).max(0.3),
                    _ => 1.0,
                };
                cfg.general.zoom = (z * 100.0).round() / 100.0;
                cfg.general.zoom
            };
            state.save_config();
            if let Some(m) = main {
                let _ = m.set_zoom(z);
            }
        }
        "restart" => {
            app.state::<AppState>().save_config();
            app.restart();
        }
        "quit" => {
            app.state::<AppState>().save_config();
            app.exit(0);
        }
        _ => log::warn!("bilinmeyen pencere işlemi: {action}"),
    }
}

/// Sayfanın CSP/CORS'a takılmadan dış servislere (LRCLIB, SponsorBlock, Genius) erişmesi için vekil.
#[tauri::command]
pub async fn fetch_text(url: String, headers: Option<Map<String, Value>>) -> Result<Value, String> {
    const ALLOWED: &[&str] = &[
        "lrclib.net",
        "sponsor.ajay.app",
        "genius.com",
        "api.genius.com",
        "music.youtube.com",
    ];
    let parsed = url::Url::parse(&url).map_err(|e| e.to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "https" || !ALLOWED.iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))) {
        return Err(format!("izin verilmeyen adres: {host}"));
    }
    let mut req = integrations::http().get(parsed);
    if let Some(h) = headers {
        for (k, v) in h {
            if let Some(v) = v.as_str() {
                req = req.header(k, v);
            }
        }
    }
    let res = req.send().await.map_err(|e| e.to_string())?;
    let status = res.status().as_u16();
    let body = res.text().await.map_err(|e| e.to_string())?;
    Ok(json!({ "status": status, "body": body }))
}

#[tauri::command]
pub async fn audio_url(app: AppHandle, video_id: String) -> Result<String, String> {
    integrations::tools::audio_url(&app, &video_id).await
}

#[tauri::command]
pub async fn download(app: AppHandle, url: String, title: Option<String>) -> Result<String, String> {
    integrations::downloader::download(app, url, title.unwrap_or_default()).await
}

#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("sadece http(s) bağlantıları açılabilir".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn together_status(state: State<'_, AppState>) -> Value {
    let _ = state;
    integrations::together::status()
}

#[tauri::command]
pub fn together_suggest(app: AppHandle, video_id: String, title: String) {
    integrations::together::suggest(&app, video_id, title);
}
