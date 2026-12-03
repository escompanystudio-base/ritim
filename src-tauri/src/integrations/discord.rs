//! Discord Rich Presence ("discord" eklentisi).

use crate::state::{AppState, Change, PlayerState};
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

#[derive(Clone)]
struct Opts {
    enabled: bool,
    client_id: String,
    show_paused: bool,
    show_time: bool,
    show_buttons: bool,
    clear_after: u64,
}

fn opts(app: &AppHandle) -> Opts {
    let c = app.state::<AppState>().cfg();
    Opts {
        enabled: c.enabled("discord"),
        client_id: c.opt_str("discord", "clientId").trim().to_string(),
        show_paused: c.opt_bool("discord", "showPaused"),
        show_time: c.opt_bool("discord", "showTime"),
        show_buttons: c.opt_bool("discord", "showButtons"),
        clear_after: c.opt_f64("discord", "clearAfter", 0.0) as u64,
    }
}

/// Discord 2..128 karakter ister.
fn fit(s: &str) -> String {
    let mut t: String = s.chars().take(127).collect();
    while t.chars().count() < 2 {
        t.push(' ');
    }
    t
}

enum Msg {
    State(PlayerState),
    Reconfigure,
}

struct Presence {
    client: Option<DiscordIpcClient>,
    connected_id: String,
    last_attempt: Option<Instant>,
}

impl Presence {
    fn ensure(&mut self, id: &str) -> bool {
        if self.client.is_some() && self.connected_id == id {
            return true;
        }
        self.close();
        if let Some(t) = self.last_attempt {
            if t.elapsed() < Duration::from_secs(15) {
                return false;
            }
        }
        self.last_attempt = Some(Instant::now());
        let Ok(mut c) = DiscordIpcClient::new(id) else { return false };
        match c.connect() {
            Ok(()) => {
                log::info!("Discord'a bağlanıldı");
                self.client = Some(c);
                self.connected_id = id.to_string();
                true
            }
            Err(_) => false,
        }
    }

    fn close(&mut self) {
        if let Some(mut c) = self.client.take() {
            let _ = c.clear_activity();
            let _ = c.close();
        }
    }

    fn clear(&mut self) {
        if let Some(c) = self.client.as_mut() {
            if c.clear_activity().is_err() {
                self.client = None;
            }
        }
    }

    fn set(&mut self, o: &Opts, s: &PlayerState) {
        let details = fit(&s.title);
        let state_line = if s.album.is_empty() || s.album == s.title {
            fit(&s.artist)
        } else {
            fit(&format!("{} • {}", s.artist, s.album))
        };
        let large_text = if s.album.is_empty() { fit(&s.title) } else { fit(&s.album) };
        let url = if s.video_id.is_empty() {
            "https://music.youtube.com".to_string()
        } else {
            format!("https://music.youtube.com/watch?v={}", s.video_id)
        };
        let mut assets = activity::Assets::new().large_text(&large_text);
        if s.image_url.starts_with("https://") {
            assets = assets.large_image(&s.image_url);
        }
        if s.is_paused {
            assets = assets.small_text("Duraklatıldı");
        }
        let mut act = activity::Activity::new()
            .activity_type(activity::ActivityType::Listening)
            .details(&details)
            .state(&state_line)
            .assets(assets);
        if o.show_time && !s.is_paused && s.duration > 0.0 {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
            let start = now - s.elapsed as i64;
            let end = start + s.duration as i64;
            act = act.timestamps(activity::Timestamps::new().start(start).end(end));
        }
        if o.show_buttons {
            act = act.buttons(vec![activity::Button::new("YouTube Music'te dinle", &url)]);
        }
        if let Some(c) = self.client.as_mut() {
            match c.set_activity(act) {
                Ok(()) => {
                    // Discord'un yanıtını oku: kabul edildi mi, hata mı?
                    match c.recv() {
                        Ok((_, resp)) if resp["evt"] == "ERROR" => {
                            log::warn!("Discord etkinliği reddetti: {}", resp["data"]);
                        }
                        Ok((_, resp)) => log::info!(
                            "Discord etkinliği kabul etti: {} — {} (uygulama: {})",
                            s.title,
                            s.artist,
                            resp["data"]["application_id"].as_str().unwrap_or("?")
                        ),
                        Err(e) => log::warn!("Discord yanıtı okunamadı: {e}"),
                    }
                }
                Err(e) => {
                    log::warn!("Discord etkinliği ayarlanamadı: {e}");
                    self.client = None;
                }
            }
        }
    }
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = mpsc::channel::<Msg>();
    let app_t = app.clone();
    std::thread::Builder::new()
        .name("discord".into())
        .spawn(move || {
            let mut p = Presence { client: None, connected_id: String::new(), last_attempt: None };
            let mut last: Option<PlayerState> = None;
            let mut paused_since: Option<Instant> = None;
            loop {
                let msg = rx.recv_timeout(Duration::from_secs(20));
                let o = opts(&app_t);
                match msg {
                    Ok(Msg::State(s)) => last = Some(s),
                    Ok(Msg::Reconfigure) => {}
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                if !o.enabled || o.client_id.is_empty() {
                    p.close();
                    continue;
                }
                let Some(s) = last.clone() else { continue };
                if !p.ensure(&o.client_id) {
                    continue;
                }
                if !s.has_song || s.is_ad {
                    p.clear();
                    continue;
                }
                if s.is_paused {
                    let since = *paused_since.get_or_insert_with(Instant::now);
                    if o.show_paused {
                        p.set(&o, &s);
                    } else if since.elapsed() >= Duration::from_secs(o.clear_after * 60) {
                        p.clear();
                    }
                } else {
                    paused_since = None;
                    p.set(&o, &s);
                }
            }
        })
        .expect("discord iş parçacığı");

    let state = app.state::<AppState>();
    let mut events = state.events.subscribe();
    let mut cfg_events = state.config_events.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::select! {
                ev = events.recv() => {
                    match ev {
                        Ok(ev) if matches!(ev.change, Change::Track | Change::PlayPause | Change::Seek) => {
                            let _ = tx.send(Msg::State(ev.state));
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        _ => {}
                    }
                }
                id = cfg_events.recv() => {
                    if matches!(id.as_deref(), Ok("discord")) {
                        let _ = tx.send(Msg::Reconfigure);
                    }
                }
            }
        }
    });
}
