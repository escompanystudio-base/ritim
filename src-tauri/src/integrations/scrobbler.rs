//! Last.fm ve ListenBrainz scrobble ("scrobbler" eklentisi).

use super::http;
use crate::config::Config;
use crate::state::{AppState, Change, PlayerState};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

fn lastfm_api() -> String {
    std::env::var("RITIM_LASTFM_API").unwrap_or_else(|_| "https://ws.audioscrobbler.com/2.0/".into())
}
fn lb_api() -> String {
    std::env::var("RITIM_LISTENBRAINZ_API").unwrap_or_else(|_| "https://api.listenbrainz.org/1/submit-listens".into())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn sign(params: &BTreeMap<&str, String>, secret: &str) -> String {
    let mut s = String::new();
    for (k, v) in params {
        if *k == "format" || *k == "callback" {
            continue;
        }
        s.push_str(k);
        s.push_str(v);
    }
    s.push_str(secret);
    format!("{:x}", md5::compute(s.as_bytes()))
}

async fn lastfm_call(
    method: &str,
    mut params: BTreeMap<&'static str, String>,
    key: &str,
    secret: &str,
    post: bool,
) -> Result<Value, String> {
    params.insert("method", method.to_string());
    params.insert("api_key", key.to_string());
    let sig = sign(&params, secret);
    params.insert("api_sig", sig);
    params.insert("format", "json".into());
    let req = if post {
        http().post(lastfm_api()).form(&params)
    } else {
        http().get(lastfm_api()).query(&params)
    };
    let v: Value = req
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(err) = v.get("error") {
        return Err(format!(
            "Last.fm hatası {err}: {}",
            v.get("message").and_then(Value::as_str).unwrap_or("")
        ));
    }
    Ok(v)
}

/// Ayarlar penceresindeki "Last.fm hesabını bağla" düğmesi.
pub async fn lastfm_connect(app: AppHandle) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let cfg = state.cfg();
    let key = cfg.opt_str("scrobbler", "lastfmApiKey").trim().to_string();
    let secret = cfg.opt_str("scrobbler", "lastfmSecret").trim().to_string();
    if key.is_empty() || secret.is_empty() {
        return Err("Önce Last.fm API anahtarını ve gizli anahtarı gir.".into());
    }
    let token = lastfm_call("auth.getToken", BTreeMap::new(), &key, &secret, false)
        .await?
        .get("token")
        .and_then(Value::as_str)
        .ok_or("token alınamadı")?
        .to_string();
    {
        use tauri_plugin_opener::OpenerExt;
        let url = format!("https://www.last.fm/api/auth/?api_key={key}&token={token}");
        app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())?;
    }
    // Kullanıcı tarayıcıda izin verene kadar (en fazla 3 dk) bekle.
    for _ in 0..60 {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let mut p = BTreeMap::new();
        p.insert("token", token.clone());
        if let Ok(v) = lastfm_call("auth.getSession", p, &key, &secret, false).await {
            let sk = v["session"]["key"].as_str().unwrap_or_default().to_string();
            let name = v["session"]["name"].as_str().unwrap_or_default().to_string();
            if !sk.is_empty() {
                {
                    let mut c = state.config.write();
                    c.secrets.insert("lastfm.session".into(), json!(sk));
                    c.secrets.insert("lastfm.user".into(), json!(name));
                }
                state.save_config();
                return Ok(json!({ "ok": true, "user": name }));
            }
        }
    }
    Err("Zaman aşımı: Last.fm sayfasında izin verilmedi.".into())
}

fn lastfm_track_params(s: &PlayerState) -> BTreeMap<&'static str, String> {
    let mut p = BTreeMap::new();
    p.insert("artist", s.artist.clone());
    p.insert("track", s.title.clone());
    if !s.album.is_empty() {
        p.insert("album", s.album.clone());
    }
    if s.duration > 0.0 {
        p.insert("duration", (s.duration as u64).to_string());
    }
    p
}

async fn now_playing(cfg: &Config, s: &PlayerState) {
    if cfg.opt_bool("scrobbler", "lastfmEnabled") {
        if let Some(sk) = cfg.secret("lastfm.session") {
            let mut p = lastfm_track_params(s);
            p.insert("sk", sk);
            let key = cfg.opt_str("scrobbler", "lastfmApiKey");
            let secret = cfg.opt_str("scrobbler", "lastfmSecret");
            if let Err(e) = lastfm_call("track.updateNowPlaying", p, &key, &secret, true).await {
                log::warn!("{e}");
            }
        }
    }
    if cfg.opt_bool("scrobbler", "listenbrainzEnabled") {
        lb_submit(cfg, s, "playing_now", None).await;
    }
}

async fn scrobble(cfg: &Config, s: &PlayerState, started: u64) {
    if cfg.opt_bool("scrobbler", "lastfmEnabled") {
        if let Some(sk) = cfg.secret("lastfm.session") {
            let mut p = lastfm_track_params(s);
            p.insert("sk", sk);
            p.insert("timestamp", started.to_string());
            let key = cfg.opt_str("scrobbler", "lastfmApiKey");
            let secret = cfg.opt_str("scrobbler", "lastfmSecret");
            match lastfm_call("track.scrobble", p, &key, &secret, true).await {
                Ok(_) => log::info!("Last.fm'e kaydedildi: {} — {}", s.artist, s.title),
                Err(e) => log::warn!("{e}"),
            }
        }
    }
    if cfg.opt_bool("scrobbler", "listenbrainzEnabled") {
        lb_submit(cfg, s, "single", Some(started)).await;
    }
}

async fn lb_submit(cfg: &Config, s: &PlayerState, kind: &str, listened_at: Option<u64>) {
    let token = cfg.opt_str("scrobbler", "listenbrainzToken");
    if token.trim().is_empty() {
        return;
    }
    let mut item = json!({
        "track_metadata": {
            "artist_name": s.artist,
            "track_name": s.title,
            "additional_info": {
                "media_player": "Ritim",
                "submission_client": "Ritim",
                "submission_client_version": env!("CARGO_PKG_VERSION"),
                "music_service": "music.youtube.com",
                "origin_url": format!("https://music.youtube.com/watch?v={}", s.video_id),
                "duration_ms": (s.duration * 1000.0) as u64,
            }
        }
    });
    if !s.album.is_empty() {
        item["track_metadata"]["release_name"] = json!(s.album);
    }
    if let Some(t) = listened_at {
        item["listened_at"] = json!(t);
    }
    let body = json!({ "listen_type": kind, "payload": [item] });
    let r = http()
        .post(lb_api())
        .header("Authorization", format!("Token {}", token.trim()))
        .json(&body)
        .send()
        .await;
    if let Err(e) = r {
        log::warn!("ListenBrainz: {e}");
    }
}

pub fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut events = state.events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut current = String::new();
        let mut started = 0u64;
        let mut listened = 0f64;
        let mut last_elapsed = 0f64;
        let mut done = false;
        loop {
            let ev = match events.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                Err(_) => continue,
            };
            let cfg = app.state::<AppState>().cfg();
            if !cfg.enabled("scrobbler") {
                continue;
            }
            let s = ev.state;
            if !s.has_song || s.is_ad || s.title.is_empty() {
                continue;
            }
            let key = format!("{}|{}", s.video_id, s.title);
            if ev.change == Change::Track || key != current {
                current = key;
                started = now();
                listened = 0.0;
                last_elapsed = s.elapsed;
                done = false;
                if !s.is_paused {
                    now_playing(&cfg, &s).await;
                }
                continue;
            }
            // Gerçekten dinlenen süreyi say (ileri sarmaları sayma).
            let delta = s.elapsed - last_elapsed;
            if !s.is_paused && delta > 0.0 && delta < 5.0 {
                listened += delta;
            }
            last_elapsed = s.elapsed;
            if ev.change == Change::PlayPause && !s.is_paused {
                now_playing(&cfg, &s).await;
            }
            // Last.fm kuralı: 30 sn'den uzun parça; yarısı veya 4 dk dinlenmiş olmalı.
            let pct = cfg.opt_f64("scrobbler", "percent", 50.0).clamp(30.0, 100.0) / 100.0;
            if !done && s.duration > 30.0 && (listened >= s.duration * pct || listened >= 240.0) {
                done = true;
                scrobble(&cfg, &s, started).await;
            }
        }
    });
}
