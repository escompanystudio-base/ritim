//! Dış araçlar (yt-dlp, ffmpeg, Deno): bulunamazsa resmi GitHub sürümlerinden indirilir ve
//! yayıncının yayımladığı SHA-256 özetleriyle doğrulanır. Kullanıcının bir şey kurması gerekmez.

use super::http;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

static LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const YTDLP_SUMS: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
const FFMPEG_URL: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
const FFMPEG_SUMS: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/checksums.sha256";
const DENO_URL: &str = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";
const DENO_SUM: &str = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip.sha256sum";

pub fn tools_dir(app: &AppHandle) -> PathBuf {
    let base = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("ritim"));
    base.join("tools")
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// PATH içinde bir program arar.
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(exe(name));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn status(app: &AppHandle, msg: &str) {
    log::info!("{msg}");
    let _ = app.emit("tool-status", msg);
}

async fn fetch_text(url: &str) -> Result<String, String> {
    let r = http()
        .get(url)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("{url}: HTTP {}", r.status()));
    }
    r.text().await.map_err(|e| e.to_string())
}

/// Dosyayı indirir, SHA-256'sını hesaplar ve beklenenle karşılaştırır.
pub async fn download_verified(url: &str, dest: &Path, expected_sha256: &str) -> Result<(), String> {
    let expected = expected_sha256.trim().to_lowercase();
    if expected.len() != 64 {
        return Err("geçerli bir SHA-256 özeti yok; indirme doğrulanamaz".into());
    }
    if let Some(dir) = dest.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    // Yarım kalmış indirme varsa kaldığı yerden devam et (yavaş bağlantılar için).
    // Kesintide .part dosyası saklanır; özet her zaman dosyanın tamamı üzerinden hesaplanır.
    let tmp = dest.with_extension(format!("{}.part", &expected[..12]));
    let mut hasher = Sha256::new();
    let mut have: u64 = 0;
    if let Ok(existing) = tokio::fs::read(&tmp).await {
        have = existing.len() as u64;
        hasher.update(&existing);
    }
    let mut attempts = 0;
    loop {
        attempts += 1;
        let mut req = http().get(url).timeout(std::time::Duration::from_secs(3600));
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let mut res = match req.send().await {
            Ok(r) => r,
            Err(e) if attempts < 5 => {
                log::warn!("indirme bağlantısı koptu ({e}), yeniden deneniyor");
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let status = res.status().as_u16();
        if status == 416 {
            break; // zaten tamamı inmiş
        }
        if !(status == 200 || status == 206) {
            return Err(format!("{url}: HTTP {status}"));
        }
        if status == 200 && have > 0 {
            // sunucu devam desteklemiyor: baştan başla
            have = 0;
            hasher = Sha256::new();
            let _ = tokio::fs::remove_file(&tmp).await;
        }
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&tmp)
            .await
            .map_err(|e| e.to_string())?;
        let mut failed = None;
        loop {
            match res.chunk().await {
                Ok(Some(chunk)) => {
                    hasher.update(&chunk);
                    have += chunk.len() as u64;
                    file.write_all(&chunk).await.map_err(|e| e.to_string())?;
                }
                Ok(None) => break,
                Err(e) => {
                    failed = Some(e.to_string());
                    break;
                }
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);
        match failed {
            None => break,
            Some(e) if attempts < 5 => {
                log::warn!("indirme yarıda kaldı ({e}), {have} bayttan devam ediliyor");
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            Some(e) => return Err(format!("{e} (yarım dosya saklandı, tekrar denendiğinde kaldığı yerden devam edecek)")),
        }
    }
    let got = hex::encode(hasher.finalize());
    if got != expected {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(format!("SHA-256 uyuşmadı (beklenen {expected}, gelen {got})"));
    }
    tokio::fs::rename(&tmp, dest).await.map_err(|e| e.to_string())
}

/// "özet  dosya-adı" biçimindeki listeden ilgili dosyanın özetini bulur.
fn sum_for(list: &str, file: &str) -> Option<String> {
    list.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let h = it.next()?;
        let name = it.next()?.trim_start_matches('*');
        (name == file).then(|| h.to_string())
    })
}

fn extract_from_zip(zip_path: &Path, wanted: &[&str], out_dir: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut found = 0;
    for i in 0..z.len() {
        let mut entry = z.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let base = name.rsplit('/').next().unwrap_or_default().to_string();
        if wanted.contains(&base.as_str()) {
            let mut out = std::fs::File::create(out_dir.join(&base)).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            found += 1;
        }
    }
    if found < wanted.len() {
        return Err(format!("arşivde {wanted:?} bulunamadı"));
    }
    Ok(())
}

/// yt-dlp yolunu döndürür; gerekirse indirir.
pub async fn ytdlp(app: &AppHandle, configured: &str) -> Result<PathBuf, String> {
    let c = configured.trim();
    if !c.is_empty() && Path::new(c).is_file() {
        return Ok(PathBuf::from(c));
    }
    let local = tools_dir(app).join(exe("yt-dlp"));
    if local.is_file() {
        return Ok(local);
    }
    if let Some(p) = which("yt-dlp") {
        return Ok(p);
    }
    let _g = LOCK.lock().await;
    if local.is_file() {
        return Ok(local);
    }
    status(app, "yt-dlp indiriliyor…");
    let sums = fetch_text(YTDLP_SUMS).await?;
    let sum = sum_for(&sums, "yt-dlp.exe").ok_or("yt-dlp özeti bulunamadı")?;
    download_verified(YTDLP_URL, &local, &sum).await?;
    status(app, "yt-dlp hazır (SHA-256 doğrulandı)");
    Ok(local)
}

/// ffmpeg'in bulunduğu klasörü döndürür; gerekirse indirir.
pub async fn ffmpeg_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = tools_dir(app);
    if dir.join(exe("ffmpeg")).is_file() && dir.join(exe("ffprobe")).is_file() {
        return Ok(dir);
    }
    if let Some(p) = which("ffmpeg") {
        if let Some(parent) = p.parent() {
            if parent.join(exe("ffprobe")).is_file() {
                return Ok(parent.to_path_buf());
            }
        }
    }
    let _g = LOCK.lock().await;
    if dir.join(exe("ffmpeg")).is_file() {
        return Ok(dir);
    }
    status(app, "ffmpeg indiriliyor (yaklaşık 200 MB, bir kereliğine)…");
    let sums = fetch_text(FFMPEG_SUMS).await?;
    let sum = sum_for(&sums, "ffmpeg-master-latest-win64-gpl.zip").ok_or("ffmpeg özeti bulunamadı")?;
    let zip_path = dir.join("ffmpeg.zip");
    download_verified(FFMPEG_URL, &zip_path, &sum).await?;
    let d2 = dir.clone();
    let zp = zip_path.clone();
    tokio::task::spawn_blocking(move || extract_from_zip(&zp, &["ffmpeg.exe", "ffprobe.exe"], &d2))
        .await
        .map_err(|e| e.to_string())??;
    let _ = tokio::fs::remove_file(zip_path).await;
    status(app, "ffmpeg hazır (SHA-256 doğrulandı)");
    Ok(dir)
}

/// yt-dlp'nin YouTube imza çözümü için gereken JS çalışma zamanı: Deno ya da Node.
/// Hiçbiri yoksa Deno indirilir. Dönen değer `--js-runtimes` argümanıdır.
pub async fn js_runtime(app: &AppHandle) -> Result<String, String> {
    let dir = tools_dir(app);
    let local = dir.join(exe("deno"));
    if local.is_file() {
        return Ok(format!("deno:{}", local.display()));
    }
    if std::env::var_os("RITIM_FORCE_DENO_DOWNLOAD").is_none() {
        if let Some(p) = which("deno") {
            return Ok(format!("deno:{}", p.display()));
        }
        if let Some(p) = which("node") {
            return Ok(format!("node:{}", p.display()));
        }
    }
    let _g = LOCK.lock().await;
    if local.is_file() {
        return Ok(format!("deno:{}", local.display()));
    }
    status(app, "Deno indiriliyor (yt-dlp için, bir kereliğine)…");
    let sum_text = fetch_text(DENO_SUM).await?;
    let sum = sum_text
        .split_whitespace()
        .find(|w| w.len() == 64 && w.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or("Deno özeti bulunamadı")?
        .to_string();
    let zip_path = dir.join("deno.zip");
    download_verified(DENO_URL, &zip_path, &sum).await?;
    let d2 = dir.clone();
    let zp = zip_path.clone();
    tokio::task::spawn_blocking(move || extract_from_zip(&zp, &["deno.exe"], &d2))
        .await
        .map_err(|e| e.to_string())??;
    let _ = tokio::fs::remove_file(zip_path).await;
    status(app, "Deno hazır (SHA-256 doğrulandı)");
    Ok(format!("deno:{}", local.display()))
}

/// Komut penceresi açmadan çalıştırılacak bir yt-dlp komutu hazırlar.
pub fn command(path: &Path) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(path);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    c
}

/// Gerçek geçiş efekti için şarkının doğrudan ses akışı adresini döndürür (önbellekli).
pub async fn audio_url(app: &AppHandle, video_id: &str) -> Result<String, String> {
    static CACHE: LazyLock<parking_lot::Mutex<std::collections::HashMap<String, (std::time::Instant, String)>>> =
        LazyLock::new(Default::default);
    if video_id.len() != 11 || !video_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("geçersiz video kimliği".into());
    }
    if let Some((t, u)) = CACHE.lock().get(video_id) {
        if t.elapsed() < std::time::Duration::from_secs(3 * 3600) {
            return Ok(u.clone());
        }
    }
    let configured = {
        use crate::state::AppState;
        app.state::<AppState>().cfg().opt_str("downloader", "ytdlpPath")
    };
    let y = ytdlp(app, &configured).await?;
    let js = js_runtime(app).await?;
    let out = command(&y)
        .args(["--js-runtimes", &js, "--no-playlist", "--no-warnings", "-f", "bestaudio[ext=webm]/bestaudio[acodec=opus]/bestaudio", "-g"])
        .arg(format!("https://music.youtube.com/watch?v={video_id}"))
        .output();
    let out = tokio::time::timeout(std::time::Duration::from_secs(40), out)
        .await
        .map_err(|_| "yt-dlp zaman aşımı".to_string())?
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr);
        return Err(e.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("yt-dlp hatası").to_string());
    }
    let url = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or_default().trim().to_string();
    if !url.starts_with("https://") {
        return Err("akış adresi alınamadı".into());
    }
    CACHE.lock().insert(video_id.to_string(), (std::time::Instant::now(), url.clone()));
    Ok(url)
}
