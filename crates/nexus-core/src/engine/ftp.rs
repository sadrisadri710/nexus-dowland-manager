//! FTP / FTPS (açık TLS, AUTH TLS) indirme.
//!
//! HTTP ile aynı parça çatısını kullanır: her parça kendi denetim + veri bağlantısını açar,
//! `REST <konum>` ile kaldığı yerden `RETR` yapar ve parça sonuna gelince bağlantıyı kapatır.
//! Sunucu REST desteklemiyorsa (FEAT'te yoksa) tek bağlantıya düşülür.
//!
//! Kimlik bilgileri adresin içinden okunur (`ftp://kullanici:parola@sunucu/yol`); yoksa
//! anonim giriş yapılır. Parola hiçbir hata mesajına ya da günlüğe yazılmaz.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use percent_encoding::percent_decode_str;
use suppaftp::tokio::{AsyncFtpStream, AsyncRustlsConnector, AsyncRustlsFtpStream, ImplAsyncFtpStream, TokioTlsStream};
use suppaftp::types::FileType;
use suppaftp::{FtpError, Mode};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use super::job::{JobCtx, SegState};
use super::probe::{sanitize_filename, ProbeResult};
use crate::error::{NexusError, Result};
use crate::models::Download;

pub fn is_ftp(u: &str) -> bool {
    let l = u.trim_start().to_ascii_lowercase();
    l.starts_with("ftp://") || l.starts_with("ftps://")
}

struct Target {
    host: String,
    port: u16,
    secure: bool,
    user: String,
    pass: String,
    path: String,
}

fn target(raw: &str) -> Result<Target> {
    let u = url::Url::parse(raw.trim()).map_err(|_| NexusError::InvalidUrl(redact(raw)))?;
    let secure = match u.scheme() {
        "ftp" => false,
        "ftps" => true,
        _ => return Err(NexusError::InvalidUrl(redact(raw))),
    };
    let host = u.host_str().filter(|h| !h.is_empty()).ok_or_else(|| NexusError::InvalidUrl(redact(raw)))?.to_string();
    let dec = |s: &str| percent_decode_str(s).decode_utf8_lossy().into_owned();
    let user = if u.username().is_empty() { "anonymous".to_string() } else { dec(u.username()) };
    let pass = u.password().map(dec).unwrap_or_else(|| if user == "anonymous" { "nexus@".into() } else { String::new() });
    let path = dec(u.path());
    if path.is_empty() || path.ends_with('/') {
        return Err(NexusError::InvalidUrl("FTP adresi bir dosyayı göstermeli (klasör indirme desteklenmiyor)".into()));
    }
    Ok(Target { host, port: u.port().unwrap_or(21), secure, user, pass, path })
}

/// Adresteki parolayı gizler (hata mesajları ve günlükler için).
pub fn redact(raw: &str) -> String {
    match url::Url::parse(raw.trim()) {
        Ok(mut u) if u.password().is_some() => {
            let _ = u.set_password(Some("***"));
            u.to_string()
        }
        _ => raw.to_string(),
    }
}

fn map_err(e: FtpError) -> NexusError {
    match e {
        FtpError::ConnectionError(io) => NexusError::Network(format!("FTP bağlantı hatası: {io}")),
        FtpError::SecureError(m) => NexusError::Network(format!("FTPS (TLS) hatası: {m}")),
        FtpError::UnexpectedResponse(r) => {
            let code = r.status.code();
            let text = String::from_utf8_lossy(&r.body).trim().to_string();
            match code {
                // 421: sunucu meşgul / bağlantı sınırı → HTTP 429 gibi ele alınır (bağlantı sayısı düşürülür).
                421 => NexusError::Http { status: 429, message: "FTP sunucusu bağlantı sınırına ulaştı (421)".into() },
                530 => NexusError::Http { status: 401, message: "FTP oturum açma reddedildi (530). Kullanıcı adı ve parolayı kontrol edin".into() },
                550 => NexusError::Http { status: 404, message: "dosya FTP sunucusunda bulunamadı ya da erişim yok (550)".into() },
                425 | 426 | 450 | 451 => NexusError::Network(format!("FTP veri bağlantısı hatası ({code})")),
                _ => NexusError::Other(format!("FTP sunucusu isteği reddetti ({code}): {}", text.chars().take(160).collect::<String>())),
            }
        }
        other => NexusError::Network(format!("FTP hatası: {other}")),
    }
}

async fn timed<F: std::future::Future<Output = std::result::Result<T, FtpError>>, T>(t: Duration, f: F) -> Result<T> {
    match tokio::time::timeout(t, f).await {
        Ok(r) => r.map_err(map_err),
        Err(_) => Err(NexusError::Network("FTP sunucusu zamanında yanıt vermedi".into())),
    }
}

// reqwest de ring sağlayıcısını kullanır; tek bir kripto arka ucu tutulur.
#[allow(deprecated)]
fn tls_connector() -> Result<AsyncRustlsConnector> {
    let mut roots = rustls::RootCertStore::empty();
    for c in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(c);
    }
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| NexusError::Other(format!("TLS yapılandırılamadı: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(AsyncRustlsConnector::from(tokio_rustls::TlsConnector::from(Arc::new(cfg))))
}

async fn login<T: TokioTlsStream + Send>(mut ftp: ImplAsyncFtpStream<T>, t: &Target, to: Duration) -> Result<ImplAsyncFtpStream<T>> {
    timed(to, ftp.login(t.user.as_str(), t.pass.as_str())).await?;
    timed(to, ftp.transfer_type(FileType::Binary)).await?;
    Ok(ftp)
}

fn addr(t: &Target) -> String {
    format!("{}:{}", t.host, t.port)
}

/// Sunucu adresini çözer; IPv4 adresi varsa onu tercih eder (PASV her sunucuda çalışır).
/// Yalnızca IPv6 varsa EPSV kullanılır: PASV IPv6'da tanımsızdır ve sunucular bağlantıyı keser.
async fn resolve(t: &Target, to: Duration) -> Result<(std::net::SocketAddr, Mode)> {
    let addrs: Vec<std::net::SocketAddr> = match tokio::time::timeout(to, tokio::net::lookup_host(addr(t))).await {
        Ok(Ok(a)) => a.collect(),
        Ok(Err(e)) => return Err(NexusError::Network(format!("FTP sunucusu adı çözülemedi: {e}"))),
        Err(_) => return Err(NexusError::Network("FTP sunucusu adı zamanında çözülemedi".into())),
    };
    let a = addrs.iter().find(|a| a.is_ipv4()).or(addrs.first()).copied().ok_or_else(|| NexusError::Network("FTP sunucusunun adresi bulunamadı".into()))?;
    Ok((a, if a.is_ipv6() { Mode::ExtendedPassive } else { Mode::Passive }))
}

// ---------------- bilgi alma ----------------

async fn probe_session<T: TokioTlsStream + Send>(mut ftp: ImplAsyncFtpStream<T>, t: &Target, raw: &str, to: Duration) -> Result<ProbeResult> {
    let size = timed(to, ftp.size(&t.path)).await.ok().map(|s| s as u64);
    let mdtm = timed(to, ftp.mdtm(&t.path)).await.ok().map(|d| d.to_string());
    let rest = timed(to, ftp.feat()).await.map(|f| f.keys().any(|k| k.eq_ignore_ascii_case("REST"))).unwrap_or(false);
    let _ = timed(Duration::from_secs(3), ftp.quit()).await;
    if size.is_none() {
        // SIZE yoksa dosyanın varlığını da doğrulayamayız; RETR sırasında anlaşılır.
        tracing::debug!("FTP SIZE yanıtı yok");
    }
    let name = t.path.rsplit('/').next().unwrap_or("indirme");
    let mut headers = vec![
        ("Protokol".to_string(), if t.secure { "FTPS (AUTH TLS)".into() } else { "FTP".into() }),
        ("Sunucu".to_string(), addr(t)),
        ("Kullanıcı".to_string(), t.user.clone()),
        ("REST (devam ettirme)".to_string(), if rest { "destekleniyor".into() } else { "yok".into() }),
    ];
    if let Some(m) = &mdtm {
        headers.push(("Değiştirilme (MDTM)".into(), m.clone()));
    }
    Ok(ProbeResult {
        url: raw.trim().to_string(),
        final_url: raw.trim().to_string(),
        file_name: sanitize_filename(name),
        total_size: size,
        resumable: rest && size.is_some(),
        mime_type: None,
        etag: None,
        last_modified: mdtm,
        headers,
    })
}

pub async fn probe(raw: &str, to: Duration) -> Result<ProbeResult> {
    let t = target(raw)?;
    if t.secure {
        let (sa, mode) = resolve(&t, to).await?;
        let mut ftp = timed(to, AsyncRustlsFtpStream::connect(sa)).await?;
        ftp.set_mode(mode);
        let ftp = timed(to, ftp.into_secure(tls_connector()?, &t.host)).await?;
        probe_session(login(ftp, &t, to).await?, &t, raw, to).await
    } else {
        let (sa, mode) = resolve(&t, to).await?;
        let mut ftp = timed(to, AsyncFtpStream::connect(sa)).await?;
        ftp.set_mode(mode);
        probe_session(login(ftp, &t, to).await?, &t, raw, to).await
    }
}

// ---------------- parça indirme ----------------

async fn fetch_session<T: TokioTlsStream + Send>(
    mut ftp: ImplAsyncFtpStream<T>,
    t: &Target,
    ctx: &JobCtx,
    d: &Download,
    part: &Path,
    seg: &SegState,
    to: Duration,
) -> Result<()> {
    let ranged = d.resumable;
    let pos = if ranged { seg.pos() } else { 0 };
    if pos > 0 {
        timed(to, ftp.resume_transfer(pos as usize)).await?;
    }
    let mut stream = timed(to, ftp.retr_as_stream(&t.path)).await?;

    let mut file = tokio::fs::OpenOptions::new().write(true).open(part).await?;
    if !ranged {
        file.set_len(0).await?;
        seg.downloaded.store(0, Ordering::Release);
    }
    let mut write_pos = pos;
    file.seek(std::io::SeekFrom::Start(write_pos)).await?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut eof = false;
    loop {
        let n = tokio::select! {
            _ = ctx.cancel.cancelled() => { file.flush().await?; return Ok(()); }
            r = tokio::time::timeout(to, stream.read(&mut buf)) => match r {
                Ok(Ok(n)) => n,
                Ok(Err(e)) => return Err(NexusError::Network(format!("FTP veri bağlantısı koptu: {e}"))),
                Err(_) => return Err(NexusError::Network("FTP sunucusu zamanında yanıt vermedi".into())),
            },
        };
        if n == 0 {
            eof = true;
            break;
        }
        let mut data = &buf[..n];
        if let Some(end) = seg.end() {
            if write_pos > end {
                break;
            }
            let allowed = (end + 1 - write_pos) as usize;
            if data.len() > allowed {
                data = &data[..allowed];
            }
        }
        // Bekleme duraklatmayla kesilse de elimizdeki veri yazılır, kaybolmaz.
        let go_on = ctx.throttle(data.len()).await;
        file.write_all(data).await?;
        write_pos += data.len() as u64;
        seg.downloaded.store(write_pos - seg.start, Ordering::Release);
        if !go_on {
            file.flush().await?;
            return Ok(());
        }
        if seg.end().is_some_and(|e| write_pos > e) {
            break;
        }
    }
    file.flush().await?;
    file.sync_data().await?;
    if eof {
        let _ = timed(Duration::from_secs(5), stream.finish()).await;
        let _ = timed(Duration::from_secs(3), ftp.quit()).await;
    }
    // Parça sonuna erken ulaşıldıysa akış ve bağlantı düşürülür; sunucu aktarımı kendisi keser.
    match seg.end() {
        Some(e) if write_pos <= e => Err(NexusError::Network("FTP aktarımı parça bitmeden kapandı".into())),
        _ => {
            seg.done.store(true, Ordering::Release);
            Ok(())
        }
    }
}

pub async fn fetch_segment(ctx: &JobCtx, d: &Download, url: &str, part: &Path, seg: &SegState) -> Result<()> {
    if let Some(end) = seg.end() {
        if seg.pos() > end {
            seg.done.store(true, Ordering::Release);
            return Ok(());
        }
    }
    let t = target(url)?;
    let to = ctx.cfg.timeout;
    if t.secure {
        let (sa, mode) = resolve(&t, to).await?;
        let mut ftp = timed(to, AsyncRustlsFtpStream::connect(sa)).await?;
        ftp.set_mode(mode);
        let ftp = timed(to, ftp.into_secure(tls_connector()?, &t.host)).await?;
        fetch_session(login(ftp, &t, to).await?, &t, ctx, d, part, seg, to).await
    } else {
        let (sa, mode) = resolve(&t, to).await?;
        let mut ftp = timed(to, AsyncFtpStream::connect(sa)).await?;
        ftp.set_mode(mode);
        fetch_session(login(ftp, &t, to).await?, &t, ctx, d, part, seg, to).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_targets() {
        let t = target("ftp://ftp.example.com/pub/a%20b.iso").unwrap();
        assert_eq!((t.host.as_str(), t.port, t.secure, t.user.as_str(), t.path.as_str()), ("ftp.example.com", 21, false, "anonymous", "/pub/a b.iso"));
        let t = target("ftps://ali:gizli%40p@ftp.example.com:2121/x.zip").unwrap();
        assert_eq!((t.port, t.secure, t.user.as_str(), t.pass.as_str()), (2121, true, "ali", "gizli@p"));
        assert!(target("ftp://ftp.example.com/pub/").is_err());
        assert_eq!(redact("ftp://ali:gizli@h/x.zip"), "ftp://ali:***@h/x.zip");
        assert!(is_ftp("FTP://h/x") && !is_ftp("https://h/x"));
    }
}
