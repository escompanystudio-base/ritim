//! Sistem tepsisi simgesi ve menüsü.

use crate::state::{AppState, Change};
use crate::{page, windows};
use serde_json::Value;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let now = MenuItem::with_id(app, "now", crate::i18n::t(app, "Şu an bir şey çalmıyor"), false, None::<&str>)?;
    let play = MenuItem::with_id(app, "play", crate::i18n::t(app, "Oynat / Duraklat"), true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", crate::i18n::t(app, "Sonraki"), true, None::<&str>)?;
    let prev = MenuItem::with_id(app, "prev", crate::i18n::t(app, "Önceki"), true, None::<&str>)?;
    let like = MenuItem::with_id(app, "like", crate::i18n::t(app, "Beğen"), true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", crate::i18n::t(app, "Mini oynatıcı"), true, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", crate::i18n::t(app, "Pencereyi göster"), true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", crate::i18n::t(app, "Ayarlar"), true, None::<&str>)?;
    let restart = MenuItem::with_id(app, "restart", crate::i18n::t(app, "Yeniden başlat"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", crate::i18n::t(app, "Çıkış"), true, None::<&str>)?;
    let sep = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(
        app,
        &[
            &now, &sep()?, &play, &next, &prev, &like, &sep()?, &mini, &show, &settings, &sep()?,
            &restart, &quit,
        ],
    )?;

    let tray = TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("uygulama simgesi"))
        .tooltip("Ritim")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "play" => page::command(app, "playPause", Value::Null),
            "next" => page::command(app, "next", Value::Null),
            "prev" => page::command(app, "previous", Value::Null),
            "like" => page::command(app, "like", Value::Null),
            "mini" => windows::toggle_mini(app),
            "show" => page::show_main(app),
            "settings" => windows::open_settings(app),
            "restart" => {
                app.state::<AppState>().save_config();
                app.restart();
            }
            "quit" => {
                app.state::<AppState>().save_config();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                page::toggle_main(tray.app_handle());
            }
        })
        .build(app)?;

    // Şarkı değiştikçe ipucu metnini ve menü başlığını güncelle.
    let mut rx = app.state::<AppState>().events.subscribe();
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            if !matches!(ev.change, Change::Track | Change::PlayPause) {
                continue;
            }
            let s = &ev.state;
            let label = if s.title.is_empty() {
                crate::i18n::t(&app2, "Şu an bir şey çalmıyor")
            } else {
                let icon = if s.is_paused { "⏸" } else { "▶" };
                let mut t = format!("{icon} {} — {}", s.title, s.artist);
                if t.chars().count() > 60 {
                    t = t.chars().take(57).collect::<String>() + "…";
                }
                t
            };
            let _ = now.set_text(&label);
            let tip = if s.title.is_empty() {
                "Ritim".to_string()
            } else {
                // Windows ipucu metni 127 karakterle sınırlı
                format!("{} — {}", s.title, s.artist).chars().take(120).collect()
            };
            let _ = tray.set_tooltip(Some(tip));
            let _ = like.set_text(crate::i18n::t(&app2, if s.like_status == "LIKE" { "Beğeniyi kaldır" } else { "Beğen" }));
        }
    });
    Ok(())
}
