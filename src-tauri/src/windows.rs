//! Pencerelerin oluşturulması: ana pencere (music.youtube.com), ayarlar, mini oynatıcı.

use crate::config::{Bounds, Config};
use crate::page::MAIN;
use crate::state::AppState;
use serde_json::json;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

pub const SETTINGS: &str = "settings";
pub const MINI: &str = "miniplayer";
pub const HOME: &str = "https://music.youtube.com/";

static INJECT_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/inject.js"));

/// Reklam ve izleme alan adları: DNS seviyesinde çözümlenemez hale getirilir.
pub const BLOCKED_HOSTS: &[&str] = &[
    "doubleclick.net",
    "*.doubleclick.net",
    "googlesyndication.com",
    "*.googlesyndication.com",
    "googleadservices.com",
    "*.googleadservices.com",
    "google-analytics.com",
    "*.google-analytics.com",
    "googletagmanager.com",
    "*.googletagmanager.com",
    "googletagservices.com",
    "*.googletagservices.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "imasdk.googleapis.com",
    "ade.googlesyndication.com",
    "*.adsrvr.org",
    "*.scorecardresearch.com",
];

/// WebView2 ortamı ilk pencereyle bir kez kurulur; tüm pencereler aynı argümanları kullanmalı.
pub fn browser_args(cfg: &Config) -> String {
    let mut disabled = vec!["msWebOOUI", "msPdfOOUI", "msSmartScreenProtection"];
    if cfg.enabled("shortcuts") && cfg.opt_bool("shortcuts", "mediaControls") {
        // Medya panelini ve medya tuşlarını kendimiz (souvlaki) yönetiyoruz; WebView2'ninki çift kayıt yapmasın.
        disabled.push("HardwareMediaKeyHandling");
        disabled.push("MediaSessionService");
    }
    let mut args = vec![
        format!("--disable-features={}", disabled.join(",")),
        "--autoplay-policy=no-user-gesture-required".to_string(),
    ];
    // Geliştirme: RITIM_DEBUG_PORT=9229 ile sayfa Chrome DevTools protokolüyle incelenebilir.
    if let Ok(port) = std::env::var("RITIM_DEBUG_PORT") {
        if port.chars().all(|c| c.is_ascii_digit()) {
            args.push(format!("--remote-debugging-port={port}"));
        }
    }
    if !cfg.general.hardware_acceleration {
        args.push("--disable-gpu".into());
    }
    if cfg.enabled("do-not-track") && cfg.opt_bool("do-not-track", "blockNetwork") {
        let rules: Vec<String> = BLOCKED_HOSTS
            .iter()
            .map(|h| format!("MAP {h} ~NOTFOUND"))
            .collect();
        args.push(format!("--host-resolver-rules=\"{}\"", rules.join(", ")));
    }
    if cfg.enabled("auth-proxy-adapter") && !cfg.opt_str("auth-proxy-adapter", "host").is_empty() {
        let port = cfg.opt_f64("auth-proxy-adapter", "localPort", 4545.0) as u16;
        args.push(format!("--proxy-server=http://127.0.0.1:{port}"));
    }
    args.join(" ")
}

fn init_script(cfg: &Config) -> String {
    let lang = crate::i18n::lang_of(&cfg.general.language);
    let boot = json!({
        "config": cfg.public_json(),
        "lang": lang,
        "i18n": crate::i18n::dict(lang),
        "platform": std::env::consts::OS,
        "version": env!("CARGO_PKG_VERSION"),
    });
    format!("window.__RITIM_BOOT__ = {boot};\n{INJECT_JS}")
}

fn start_url(cfg: &Config) -> String {
    let last = &cfg.general.last_url;
    if cfg.general.restore_last_url && last.starts_with(HOME) {
        last.clone()
    } else {
        HOME.to_string()
    }
}

fn apply_bounds(w: &WebviewWindow, b: &Option<Bounds>) {
    let Some(b) = b else { return };
    // Ekran dışında kalmasın: pencere bir monitörle kesişiyor mu?
    let visible = w
        .available_monitors()
        .map(|ms| {
            ms.iter().any(|m| {
                let p = m.position();
                let s = m.size();
                b.x + 50 < p.x + s.width as i32
                    && b.x + b.width as i32 - 50 > p.x
                    && b.y + 20 < p.y + s.height as i32
                    && b.y + 20 > p.y - 10
            })
        })
        .unwrap_or(false);
    if b.width >= 200 && b.height >= 150 {
        let _ = w.set_size(PhysicalSize::new(b.width, b.height));
    }
    if visible {
        let _ = w.set_position(PhysicalPosition::new(b.x, b.y));
    }
    if b.maximized {
        let _ = w.maximize();
    }
}

pub fn read_bounds(w: &WebviewWindow) -> Option<Bounds> {
    let maximized = w.is_maximized().unwrap_or(false);
    if w.is_minimized().unwrap_or(false) {
        return None;
    }
    let pos = w.outer_position().ok()?;
    let size = w.inner_size().ok()?;
    Some(Bounds {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
        maximized,
    })
}

pub fn create_main(app: &AppHandle, show: bool) -> tauri::Result<WebviewWindow> {
    let state = app.state::<AppState>();
    let cfg = state.cfg();
    let in_app_menu = cfg.enabled("in-app-menu");
    let transparent = cfg.enabled("transparent-player");
    let url = start_url(&cfg);

    let mut b = WebviewWindowBuilder::new(
        app,
        MAIN,
        WebviewUrl::External(url.parse().expect("geçerli URL")),
    )
    .title("Ritim")
    .inner_size(1280.0, 800.0)
    .min_inner_size(420.0, 320.0)
    .center()
    .visible(false)
    .decorations(!in_app_menu)
    .transparent(transparent)
    .initialization_script(init_script(&cfg))
    .additional_browser_args(&state.browser_args);
    let ua = cfg.general.user_agent.trim();
    if !ua.is_empty() {
        b = b.user_agent(ua);
    }
    if let Some(d) = &state.data_dir {
        b = b.data_directory(d.clone());
    }
    let w = b.build()?;
    apply_bounds(&w, &cfg.general.window);
    if (cfg.general.zoom - 1.0).abs() > 0.01 {
        let _ = w.set_zoom(cfg.general.zoom);
    }
    if transparent {
        let effect = match cfg.opt_str("transparent-player", "effect").as_str() {
            "acrylic" => Effect::Acrylic,
            "tabbed" => Effect::Tabbed,
            "blur" => Effect::Blur,
            _ => Effect::Mica,
        };
        let _ = w.set_effects(EffectsBuilder::new().effect(effect).build());
    }
    if show {
        let _ = w.show();
    }
    Ok(w)
}

pub fn open_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let state = app.state::<AppState>();
    let mut b = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("settings.html".into()))
        .title(crate::i18n::t(app, "Ritim — Ayarlar"))
        .inner_size(1040.0, 760.0)
        .min_inner_size(720.0, 480.0)
        .center()
        .additional_browser_args(&state.browser_args);
    if let Some(d) = &state.data_dir {
        b = b.data_directory(d.clone());
    }
    let r = b.build();
    if let Err(e) = r {
        log::error!("Ayarlar penceresi açılamadı: {e}");
    }
}

pub fn toggle_mini(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MINI) {
        let _ = w.close();
        if let Some(m) = app.get_webview_window(MAIN) {
            let _ = m.show();
        }
        return;
    }
    let state = app.state::<AppState>();
    let cfg = state.cfg();
    let on_top = cfg.opt_bool("picture-in-picture", "alwaysOnTop");
    let mut b = WebviewWindowBuilder::new(app, MINI, WebviewUrl::App("miniplayer.html".into()))
        .title(crate::i18n::t(app, "Ritim — Mini oynatıcı"))
        .inner_size(340.0, 420.0)
        .min_inner_size(220.0, 120.0)
        .decorations(false)
        .always_on_top(on_top)
        .resizable(true)
        .skip_taskbar(false)
        .additional_browser_args(&state.browser_args);
    if let Some(d) = &state.data_dir {
        b = b.data_directory(d.clone());
    }
    let r = b.build();
    match r {
        Ok(w) => {
            apply_bounds(&w, &cfg.general.mini_window);
            if cfg.opt_bool("picture-in-picture", "hideMain") {
                if let Some(m) = app.get_webview_window(MAIN) {
                    let _ = m.hide();
                }
            }
        }
        Err(e) => log::error!("Mini oynatıcı açılamadı: {e}"),
    }
}
