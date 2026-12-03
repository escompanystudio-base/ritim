//! yt-dlp ile şarkı / liste indirme ("downloader" eklentisi).

use crate::state::AppState;
use serde_json::json;
use std::path::PathBuf;
use std::process::Stdio;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

fn music_dir(app: &AppHandle, custom: &str) -> PathBuf {
    if !custom.trim().is_empty() {
        return PathBuf::from(custom.trim());
    }
    app.path()
        .audio_dir()
        .or_else(|_| app.path().download_dir())
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("Ritim")
}

fn normalize(url: &str) -> Result<String, String> {
    let u = url.trim();
    // yalın video kimliği
    if u.len() == 11 && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Ok(format!("https://music.youtube.com/watch?v={u}"));
    }
    let parsed = url::Url::parse(u).map_err(|e| e.to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    let ok = ["music.youtube.com", "www.youtube.com", "youtube.com", "youtu.be"].contains(&host);
    if parsed.scheme() != "https" || !ok {
        return Err("Sadece YouTube / YouTube Music bağlantıları indirilebilir.".into());
    }
    Ok(parsed.to_string())
}

pub async fn download(app: AppHandle, url: String, title: String) -> Result<String, String> {
    let cfg = app.state::<AppState>().cfg();
    if !cfg.enabled("downloader") {
        return Err("İndirici eklentisi kapalı.".into());
    }
    let url = normalize(&url)?;
    let label = if title.is_empty() { url.clone() } else { title.clone() };
    let _ = app.emit("download-progress", json!({ "url": url, "title": label, "percent": 0, "status": "hazırlanıyor" }));
    // Araçlar yoksa kendiliğinden indirilir ve doğrulanır.
    let exe = super::tools::ytdlp(&app, &cfg.opt_str("downloader", "ytdlpPath")).await?;
    let js = super::tools::js_runtime(&app).await?;
    let ffmpeg = super::tools::ffmpeg_dir(&app).await?;
    let format = match cfg.opt_str("downloader", "format").as_str() {
        f @ ("mp3" | "opus" | "m4a" | "flac") => f.to_string(),
        _ => "mp3".into(),
    };
    let dir = music_dir(&app, &cfg.opt_str("downloader", "folder"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    let template = dir.join("%(playlist_title&{}/|)s%(artist,uploader)s - %(title)s.%(ext)s");

    let mut cmd = Command::new(&exe);
    cmd.arg("--newline")
        .arg("--no-colors")
        .args(["--js-runtimes", &js])
        .arg("--ffmpeg-location")
        .arg(&ffmpeg)
        .args(["-x", "--audio-format", &format, "--audio-quality", "0"])
        .args(["--add-metadata", "--embed-metadata"])
        .args(["--parse-metadata", "%(artist,uploader)s:%(meta_artist)s"])
        .arg("-o")
        .arg(&template);
    if cfg.opt_bool("downloader", "embedThumbnail") {
        cmd.args(["--embed-thumbnail", "--convert-thumbnails", "jpg"]);
    }
    cmd.arg(&url).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // konsol penceresi açılmasın
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("yt-dlp çalıştırılamadı: {e}"))?;

    let _ = app.emit("download-progress", json!({ "url": url, "title": label, "percent": 0, "status": "başladı" }));
    if let Some(out) = child.stdout.take() {
        let app2 = app.clone();
        let url2 = url.clone();
        let label2 = label.clone();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                // [download]  42.3% of ...
                if let Some(rest) = line.strip_prefix("[download]") {
                    if let Some(pct) = rest.trim().split('%').next().and_then(|p| p.trim().parse::<f64>().ok()) {
                        let _ = app2.emit("download-progress", json!({ "url": url2, "title": label2, "percent": pct, "status": "iniyor" }));
                    }
                }
            }
        });
    }
    let output = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if output.status.success() {
        let _ = app.emit("download-progress", json!({ "url": url, "title": label, "percent": 100, "status": "bitti" }));
        let _ = app
            .notification()
            .builder()
            .title("İndirme tamamlandı")
            .body(format!("{label}\n{}", dir.display()))
            .show();
        Ok(dir.display().to_string())
    } else {
        let err = String::from_utf8_lossy(&output.stderr);
        let last = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("bilinmeyen hata").to_string();
        let _ = app.emit("download-progress", json!({ "url": url, "title": label, "percent": 0, "status": "hata", "error": last }));
        Err(last)
    }
}
