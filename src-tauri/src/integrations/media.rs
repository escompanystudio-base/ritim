//! Windows medya paneli (SMTC) ve klavye medya tuşları — souvlaki ile.

use crate::page;
use crate::state::{AppState, Change, PlayerState};
use serde_json::{json, Value};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

enum Msg {
    State(PlayerState, bool),
    Enable(bool),
}

fn wanted(app: &AppHandle) -> bool {
    let cfg = app.state::<AppState>().cfg();
    cfg.enabled("shortcuts") && cfg.opt_bool("shortcuts", "mediaControls")
}

fn handle_event(app: &AppHandle, ev: MediaControlEvent) {
    match ev {
        MediaControlEvent::Play => page::command(app, "play", Value::Null),
        MediaControlEvent::Pause => page::command(app, "pause", Value::Null),
        MediaControlEvent::Toggle => page::command(app, "playPause", Value::Null),
        MediaControlEvent::Next => page::command(app, "next", Value::Null),
        MediaControlEvent::Previous => page::command(app, "previous", Value::Null),
        MediaControlEvent::Stop => page::command(app, "pause", Value::Null),
        MediaControlEvent::Seek(dir) => {
            let d = if matches!(dir, SeekDirection::Forward) { 10 } else { -10 };
            page::command(app, "seekBy", json!(d));
        }
        MediaControlEvent::SeekBy(dir, dur) => {
            let s = dur.as_secs_f64();
            let d = if matches!(dir, SeekDirection::Forward) { s } else { -s };
            page::command(app, "seekBy", json!(d));
        }
        MediaControlEvent::SetPosition(MediaPosition(p)) => {
            page::command(app, "seek", json!(p.as_secs_f64()))
        }
        MediaControlEvent::SetVolume(v) => page::command(app, "setVolume", json!((v * 100.0).round())),
        MediaControlEvent::Raise => page::show_main(app),
        MediaControlEvent::Quit => app.exit(0),
        _ => {}
    }
}

#[cfg(windows)]
fn hwnd(app: &AppHandle) -> Option<*mut std::ffi::c_void> {
    let w = app.get_webview_window(page::MAIN)?;
    w.hwnd().ok().map(|h| h.0 as *mut std::ffi::c_void)
}

#[cfg(not(windows))]
fn hwnd(_app: &AppHandle) -> Option<*mut std::ffi::c_void> {
    None
}

fn create(app: &AppHandle) -> Option<MediaControls> {
    let hwnd = hwnd(app);
    if cfg!(windows) && hwnd.is_none() {
        return None;
    }
    let config = PlatformConfig {
        dbus_name: "ritim",
        display_name: "Ritim",
        hwnd,
    };
    let mut controls = match MediaControls::new(config) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("Medya kontrolleri başlatılamadı: {e:?}");
            return None;
        }
    };
    let app2 = app.clone();
    if let Err(e) = controls.attach(move |ev| handle_event(&app2, ev)) {
        log::warn!("Medya kontrolleri bağlanamadı: {e:?}");
        return None;
    }
    Some(controls)
}

fn apply(controls: &mut MediaControls, s: &PlayerState, last_key: &mut String) {
    // Meta veri, olay türüne bakmadan şarkı/başlık değişince güncellenir.
    let key = format!("{}|{}|{}|{}", s.video_id, s.title, s.artist, s.image_url);
    if key != *last_key && !s.title.is_empty() {
        let meta = |cover: bool| MediaMetadata {
            title: Some(&s.title),
            artist: Some(&s.artist),
            album: if s.album.is_empty() { None } else { Some(&s.album) },
            cover_url: if cover && !s.image_url.is_empty() { Some(&s.image_url) } else { None },
            duration: if s.duration > 0.0 { Some(Duration::from_secs_f64(s.duration)) } else { None },
        };
        match controls.set_metadata(meta(true)) {
            Ok(()) => log::info!("Medya paneli güncellendi: {} — {}", s.title, s.artist),
            Err(e) => {
                log::warn!("Medya paneli kapakla güncellenemedi ({e:?}), kapaksız deneniyor");
                if let Err(e) = controls.set_metadata(meta(false)) {
                    log::warn!("Medya paneli güncellenemedi: {e:?}");
                }
            }
        }
        *last_key = key;
    }
    let progress = Some(MediaPosition(Duration::from_secs_f64(s.elapsed.max(0.0))));
    let pb = if !s.has_song {
        MediaPlayback::Stopped
    } else if s.is_paused {
        MediaPlayback::Paused { progress }
    } else {
        MediaPlayback::Playing { progress }
    };
    let _ = controls.set_playback(pb);
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = mpsc::channel::<Msg>();
    let app_t = app.clone();
    let initially = wanted(app);
    std::thread::Builder::new()
        .name("medya-kontrolleri".into())
        .spawn(move || {
            let mut controls: Option<MediaControls> = None;
            let mut enabled = initially;
            let mut last_key = String::new();
            // Pencere tanıtıcısı hazır olsun diye kısa bekleme
            std::thread::sleep(Duration::from_millis(800));
            if enabled {
                controls = create(&app_t);
            }
            while let Ok(msg) = rx.recv() {
                match msg {
                    Msg::Enable(on) => {
                        enabled = on;
                        if on && controls.is_none() {
                            controls = create(&app_t);
                            last_key.clear();
                        } else if !on {
                            if let Some(mut c) = controls.take() {
                                let _ = c.detach();
                            }
                        }
                    }
                    Msg::State(s, track) => {
                        if !enabled {
                            continue;
                        }
                        let _ = track;
                        if let Some(c) = controls.as_mut() {
                            apply(c, &s, &mut last_key);
                        }
                    }
                }
            }
        })
        .expect("medya iş parçacığı");

    let state = app.state::<AppState>();
    let mut events = state.events.subscribe();
    let mut cfg_events = state.config_events.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::select! {
                ev = events.recv() => {
                    let Ok(ev) = ev else { continue };
                    if ev.change == Change::Tick { continue; }
                    let _ = tx.send(Msg::State(ev.state, ev.change == Change::Track || ev.change == Change::Meta));
                }
                id = cfg_events.recv() => {
                    if let Ok(id) = id {
                        if id == "shortcuts" {
                            let _ = tx.send(Msg::Enable(wanted(&app)));
                        }
                    }
                }
            }
        }
    });
}
