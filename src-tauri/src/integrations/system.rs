//! Bilgisayar açılınca başlatma.

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

pub fn apply_autostart(app: &AppHandle, enable: bool) {
    let al = app.autolaunch();
    let current = al.is_enabled().unwrap_or(false);
    let r = match (enable, current) {
        (true, false) => al.enable(),
        (false, true) => al.disable(),
        _ => Ok(()),
    };
    if let Err(e) = r {
        log::warn!("Otomatik başlatma ayarlanamadı: {e}");
    }
}
