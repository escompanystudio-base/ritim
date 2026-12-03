//! Otomatik güncelleme ("updater" eklentisi): GitHub sürümlerini denetler, kurulum dosyasını
//! indirir, GitHub'ın yayımladığı SHA-256 özetiyle doğrular, sessizce kurar ve uygulamayı yeniden açar.

use super::http;
use crate::state::AppState;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

const ID: &str = "updater";

static LATEST: LazyLock<Mutex<Option<Value>>> = LazyLock::new(Default::default);

fn api_base() -> String {
    std::env::var("RITIM_UPDATE_API").unwrap_or_else(|_| "https://api.github.com".into())
}

fn parse_ver(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

pub fn newer(remote: &str, local: &str) -> bool {
    let (mut r, mut l) = (parse_ver(remote), parse_ver(local));
    r.resize(3, 0);
    l.resize(3, 0);
    r > l
}

fn pick_asset(assets: &[Value]) -> Option<Value> {
    let by = |pred: &dyn Fn(&str) -> bool| {
        assets
            .iter()
            .find(|a| pred(&a["name"].as_str().unwrap_or_default().to_lowercase()))
            .cloned()
    };
    by(&|n| n.ends_with("-setup.exe"))
        .or_else(|| by(&|n| n.ends_with(".exe") && n.contains("setup")))
        .or_else(|| by(&|n| n.ends_with(".msi")))
}

/// Güncelleme var mı? {current, latest, available, notes, asset}
pub async fn check(app: &AppHandle) -> Result<Value, String> {
    let cfg = app.state::<AppState>().cfg();
    let repo = cfg.opt_str(ID, "repo").trim().to_string();
    if !repo.contains('/') {
        return Err("Güncelleme deposu ayarlı değil (sahip/depo).".into());
    }
    let url = format!("{}/repos/{repo}/releases/latest", api_base());
    let res = http()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.status().as_u16() == 404 {
        return Ok(json!({ "current": env!("CARGO_PKG_VERSION"), "available": false, "latest": null, "message": "Henüz yayımlanmış sürüm yok." }));
    }
    if !res.status().is_success() {
        return Err(format!("GitHub yanıtı: HTTP {}", res.status()));
    }
    let rel: Value = res.json().await.map_err(|e| e.to_string())?;
    let tag = rel["tag_name"].as_str().unwrap_or_default().to_string();
    let current = env!("CARGO_PKG_VERSION");
    let available = !tag.is_empty() && newer(&tag, current);
    let asset = pick_asset(rel["assets"].as_array().map(|v| v.as_slice()).unwrap_or(&[]));
    let info = json!({
        "current": current,
        "latest": tag,
        "available": available && asset.is_some(),
        "notes": rel["body"].as_str().unwrap_or_default().chars().take(2000).collect::<String>(),
        "asset": asset,
        "assets": rel["assets"],
    });
    *LATEST.lock() = Some(info.clone());
    Ok(info)
}

async fn expected_sha(asset: &Value, all: &Value) -> Result<String, String> {
    if let Some(d) = asset["digest"].as_str() {
        if let Some(h) = d.strip_prefix("sha256:") {
            return Ok(h.to_string());
        }
    }
    // Yedek: SHA256SUMS ya da <dosya>.sha256 varlığı
    let name = asset["name"].as_str().unwrap_or_default();
    for a in all.as_array().cloned().unwrap_or_default() {
        let n = a["name"].as_str().unwrap_or_default();
        if n.eq_ignore_ascii_case("SHA256SUMS") || n.eq_ignore_ascii_case(&format!("{name}.sha256")) {
            let url = a["browser_download_url"].as_str().unwrap_or_default();
            let text = http().get(url).send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;
            for line in text.lines() {
                let mut it = line.split_whitespace();
                if let (Some(h), f) = (it.next(), it.next()) {
                    if h.len() == 64 && (f.is_none() || f.map(|f| f.trim_start_matches('*')) == Some(name)) {
                        return Ok(h.to_string());
                    }
                }
            }
        }
    }
    Err("Bu sürüm için SHA-256 özeti yayımlanmamış; güvenlik nedeniyle kurulmadı.".into())
}

/// İndirir, doğrular ve kurar. RITIM_UPDATE_DRYRUN ayarlıysa kurulumu çalıştırmaz (test için).
pub async fn install(app: &AppHandle) -> Result<Value, String> {
    let cached = LATEST.lock().clone();
    let info = match cached {
        Some(i) => i,
        None => check(app).await?,
    };
    if info["available"] != true {
        return Err("Kurulacak yeni sürüm yok.".into());
    }
    let asset = &info["asset"];
    let name = asset["name"].as_str().unwrap_or("ritim-setup.exe").to_string();
    let url = asset["browser_download_url"].as_str().unwrap_or_default().to_string();
    let sha = expected_sha(asset, &info["assets"]).await?;
    let dir = std::env::temp_dir().join("ritim-update");
    let path = dir.join(&name);
    super::tools::download_verified(&url, &path, &sha).await?;
    log::info!("Güncelleme indirildi ve doğrulandı: {}", path.display());
    if std::env::var_os("RITIM_UPDATE_DRYRUN").is_some() {
        return Ok(json!({ "ok": true, "verified": true, "path": path.display().to_string(), "dryRun": true }));
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    // Kurulum bitince uygulamayı yeniden aç.
    let installer = if name.to_lowercase().ends_with(".msi") {
        format!("msiexec /i \"{}\" /passive /norestart", path.display())
    } else {
        format!("\"{}\" /S", path.display())
    };
    let script = format!("timeout /t 2 /nobreak >nul & start /wait \"\" {installer} & start \"\" \"{}\"", me.display());
    let mut c = std::process::Command::new("cmd");
    c.args(["/C", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_0008); // CREATE_NO_WINDOW | DETACHED_PROCESS
    }
    c.spawn().map_err(|e| e.to_string())?;
    app.state::<AppState>().save_config();
    app.exit(0);
    Ok(json!({ "ok": true }))
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let cfg = app.state::<AppState>().cfg();
        if !cfg.enabled(ID) || !cfg.opt_bool(ID, "checkOnStart") {
            return;
        }
        match check(&app).await {
            Ok(info) if info["available"] == true => {
                let latest = info["latest"].as_str().unwrap_or_default().to_string();
                if cfg.opt_bool(ID, "autoInstall") {
                    if let Err(e) = install(&app).await {
                        log::warn!("Otomatik güncelleme başarısız: {e}");
                    }
                    return;
                }
                let body = crate::i18n::tf(&app, "Ritim {v} yayımlandı. Ayarlar → Güncelleyici bölümünden tek tıkla kurabilirsin.", &[("v", &latest)]);
                let _ = app.notification().builder().title(crate::i18n::t(&app, "Güncelleme var")).body(body.clone()).show();
                crate::page::command(&app, "toast", json!(body));
            }
            Ok(_) => log::info!("Ritim güncel"),
            Err(e) => log::info!("Güncelleme denetlenemedi: {e}"),
        }
    });
}

pub fn last() -> Option<Value> {
    LATEST.lock().clone()
}
