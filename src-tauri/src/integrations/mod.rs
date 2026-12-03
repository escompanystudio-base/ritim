//! Yerel (Rust tarafında çalışan) eklentiler.

pub mod amuse;
pub mod api_server;
pub mod companion;
pub mod discord;
pub mod downloader;
pub mod media;
pub mod notifications;
pub mod obs;
pub mod proxy;
pub mod scrobbler;
pub mod shortcuts;
pub mod system;
pub mod taskbar;
pub mod together;
pub mod tools;
pub mod updater;

use std::sync::LazyLock;
use std::time::Duration;
use tauri::AppHandle;

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(concat!("Ritim/", env!("CARGO_PKG_VERSION"), " (+https://github.com)"))
        .timeout(Duration::from_secs(15))
        .build()
        .expect("HTTP istemcisi")
});

pub fn http() -> &'static reqwest::Client {
    &HTTP
}

pub fn start_all(app: &AppHandle) {
    let cfg = {
        use tauri::Manager;
        app.state::<crate::state::AppState>().cfg()
    };
    system::apply_autostart(app, cfg.general.autostart);
    shortcuts::start(app);
    media::start(app);
    taskbar::start(app);
    discord::start(app);
    scrobbler::start(app);
    notifications::start(app);
    obs::start(app);
    amuse::start(app);
    api_server::start(app);
    together::start(app);
    companion::start(app);
    updater::start(app);
}
