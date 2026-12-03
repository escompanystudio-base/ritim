//! Kimlik doğrulamalı SOCKS5 proxy köprüsü ("auth-proxy-adapter" eklentisi).
//! WebView2 kullanıcı adı/şifreli SOCKS5 desteklemez. Bu yüzden 127.0.0.1 üzerinde basit bir
//! HTTP proxy açıp her bağlantıyı kimlik bilgileriyle üst SOCKS5 sunucusuna aktarıyoruz.

use crate::state::AppState;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_socks::tcp::Socks5Stream;

#[derive(Clone)]
struct Upstream {
    block: bool,
    host: String,
    port: u16,
    user: String,
    pass: String,
}

async fn dial(up: &Upstream, host: &str, port: u16) -> Result<Socks5Stream<TcpStream>, String> {
    let proxy = (up.host.as_str(), up.port);
    let r = if up.user.is_empty() {
        Socks5Stream::connect(proxy, (host, port)).await
    } else {
        Socks5Stream::connect_with_password(proxy, (host, port), &up.user, &up.pass).await
    };
    r.map_err(|e| e.to_string())
}

fn split_host_port(s: &str, default_port: u16) -> (String, u16) {
    // [ipv6]:port | host:port | host
    if let Some(rest) = s.strip_prefix('[') {
        if let Some((h, p)) = rest.split_once(']') {
            let port = p.trim_start_matches(':').parse().unwrap_or(default_port);
            return (h.to_string(), port);
        }
    }
    match s.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => (h.to_string(), p.parse().unwrap_or(default_port)),
        _ => (s.to_string(), default_port),
    }
}

/// Reklam engelleyici açıksa engellenen alan adı mı? (Proxy varken Chromium host-resolver-rules uygulamaz.)
fn blocked(host: &str, block: bool) -> bool {
    if !block {
        return false;
    }
    let h = host.to_ascii_lowercase();
    crate::windows::BLOCKED_HOSTS.iter().any(|b| match b.strip_prefix("*.") {
        Some(suffix) => h.ends_with(&format!(".{suffix}")) || h == suffix,
        None => h == *b,
    })
}

async fn handle(mut inbound: TcpStream, up: Upstream) -> Result<(), String> {
    let mut buf = vec![0u8; 16 * 1024];
    let mut n = 0;
    let head_end = loop {
        let r = inbound.read(&mut buf[n..]).await.map_err(|e| e.to_string())?;
        if r == 0 {
            return Ok(());
        }
        n += r;
        if let Some(p) = buf[..n].windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        if n == buf.len() {
            return Err("istek başlığı çok büyük".into());
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut first = head.lines().next().unwrap_or_default().split_whitespace();
    let method = first.next().unwrap_or_default().to_string();
    let target = first.next().unwrap_or_default().to_string();
    let version = first.next().unwrap_or("HTTP/1.1").to_string();

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_host_port(&target, 443);
        if blocked(&host, up.block) {
            let _ = inbound.write_all(b"HTTP/1.1 403 Forbidden

").await;
            return Ok(());
        }
        let mut outbound = match dial(&up, &host, port).await {
            Ok(s) => s,
            Err(e) => {
                let _ = inbound.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
                return Err(e);
            }
        };
        inbound
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .map_err(|e| e.to_string())?;
        if n > head_end {
            outbound.write_all(&buf[head_end..n]).await.map_err(|e| e.to_string())?;
        }
        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
        return Ok(());
    }

    // Düz HTTP: http://host[:port]/yol -> origin biçimine çevir
    let Some(rest) = target.strip_prefix("http://") else {
        let _ = inbound.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        return Ok(());
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = split_host_port(authority, 80);
    if blocked(&host, up.block) {
        let _ = inbound.write_all(b"HTTP/1.1 403 Forbidden

").await;
        return Ok(());
    }
    let mut outbound = dial(&up, &host, port).await?;
    let mut new_head = format!("{method} {path} {version}\r\n");
    for line in head.lines().skip(1) {
        if line.is_empty() || line.to_ascii_lowercase().starts_with("proxy-") {
            continue;
        }
        new_head.push_str(line);
        new_head.push_str("\r\n");
    }
    new_head.push_str("\r\n");
    outbound.write_all(new_head.as_bytes()).await.map_err(|e| e.to_string())?;
    if n > head_end {
        outbound.write_all(&buf[head_end..n]).await.map_err(|e| e.to_string())?;
    }
    let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
    Ok(())
}

/// Ayar değişince uygulama yeniden başlatılır (WebView2 proxy'si başlangıçta belirlenir).
pub fn start(app: &AppHandle) {
    let cfg = app.state::<AppState>().cfg();
    let id = "auth-proxy-adapter";
    if !cfg.enabled(id) || cfg.opt_str(id, "host").trim().is_empty() {
        return;
    }
    let up = Upstream {
        block: cfg.enabled("do-not-track") && cfg.opt_bool("do-not-track", "blockNetwork"),
        host: cfg.opt_str(id, "host").trim().to_string(),
        port: cfg.opt_f64(id, "port", 1080.0) as u16,
        user: cfg.opt_str(id, "username"),
        pass: cfg.opt_str(id, "password"),
    };
    let local = cfg.opt_f64(id, "localPort", 4545.0) as u16;
    // Pencere açılmadan dinlemeye başlamış olmak için bağlamayı eşzamanlı yap.
    let std_listener = match std::net::TcpListener::bind(("127.0.0.1", local)) {
        Ok(l) => l,
        Err(e) => {
            log::error!("Proxy köprüsü 127.0.0.1:{local} açılamadı: {e}");
            return;
        }
    };
    let _ = std_listener.set_nonblocking(true);
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::from_std(std_listener) {
            Ok(l) => l,
            Err(e) => {
                log::error!("Proxy köprüsü: {e}");
                return;
            }
        };
        log::info!("Proxy köprüsü 127.0.0.1:{local} -> socks5://{}:{}", up.host, up.port);
        loop {
            let Ok((stream, _)) = listener.accept().await else { continue };
            let up = up.clone();
            tokio::spawn(async move {
                if let Err(e) = handle(stream, up).await {
                    log::debug!("proxy bağlantısı: {e}");
                }
            });
        }
    });
}
