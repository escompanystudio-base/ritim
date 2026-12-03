//! Ritim — YouTube Music için hafif, eklentili masaüstü istemcisi.

mod commands;
mod config;
mod i18n;
mod integrations;
mod page;
mod state;
mod tray;
mod windows;

use config::Config;
use state::AppState;
use tauri::{Manager, RunEvent, WindowEvent};

/// RITIM_PROFILE=ad ile ayrı ayar/veri klasörüyle ikinci bir örnek çalıştırılabilir
/// (ör. "birlikte dinle" testleri için). Profil adı yalnızca harf/rakam/-/_ içerebilir.
pub fn profile() -> Option<String> {
    std::env::var("RITIM_PROFILE")
        .ok()
        .filter(|p| !p.is_empty() && p.len() <= 32 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

pub fn run() {
    let start_hidden_arg = std::env::args().any(|a| a == "--minimized");
    let profile = profile();

    let mut builder = tauri::Builder::default();
    if profile.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            page::show_main(app);
        }));
    }
    builder
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(2_000_000)
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::player_update,
            commands::page_response,
            commands::nav_update,
            commands::get_catalog,
            commands::get_config,
            commands::get_i18n,
            commands::get_player_state,
            commands::set_plugin,
            commands::set_general,
            commands::plugin_action,
            commands::player_command,
            commands::window_action,
            commands::fetch_text,
            commands::download,
            commands::audio_url,
            commands::open_external,
            commands::together_status,
            commands::together_suggest,
        ])
        .setup(move |app| {
            let mut dir = app.path().app_config_dir()?;
            if let Some(p) = &profile {
                dir = dir.join("profiles").join(p);
            }
            let path = config::config_path(dir.clone());
            let cfg = Config::load(&path);
            let args = windows::browser_args(&cfg);
            let hidden = start_hidden_arg || cfg.general.start_minimized;
            let data_dir = profile.as_ref().map(|_| dir.join("webview"));
            app.manage(AppState::new(cfg, path, args, data_dir));
            let handle = app.handle().clone();
            // Proxy köprüsü pencereden önce ayağa kalkmalı.
            integrations::proxy::start(&handle);
            windows::create_main(&handle, !hidden)?;
            tray::create(&handle)?;
            integrations::start_all(&handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                WindowEvent::CloseRequested { api, .. } if window.label() == page::MAIN => {
                    let state = app.state::<AppState>();
                    if let Some(w) = app.get_webview_window(page::MAIN) {
                        if let Some(b) = windows::read_bounds(&w) {
                            state.config.write().general.window = Some(b);
                        }
                    }
                    state.save_config();
                    if state.config.read().general.hide_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        app.exit(0);
                    }
                }
                WindowEvent::CloseRequested { .. } if window.label() == windows::MINI => {
                    let state = app.state::<AppState>();
                    if let Some(w) = app.get_webview_window(windows::MINI) {
                        if let Some(b) = windows::read_bounds(&w) {
                            state.config.write().general.mini_window = Some(b);
                        }
                    }
                    state.save_config();
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("Ritim başlatılamadı")
        .run(|app, event| {
            if let RunEvent::ExitRequested { .. } = event {
                let state = app.state::<AppState>();
                if let Some(w) = app.get_webview_window(page::MAIN) {
                    if let Some(b) = windows::read_bounds(&w) {
                        state.config.write().general.window = Some(b);
                    }
                }
                state.save_config();
            }
        });
}
