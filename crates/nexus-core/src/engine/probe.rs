//! İndirme öncesi dosya bilgilerini alır: boyut, Range desteği, ad, tür.

use reqwest::header::{self, HeaderMap};
use reqwest::{Client, StatusCode};
use serde::Serialize;

use crate::error::{NexusError, Result};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub url: String,
    pub final_url: String,
    pub file_name: String,
    pub total_size: Option<u64>,
    pub resumable: bool,
    pub mime_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// Arayüzün "HTTP Header Bilgileri" sekmesi için (hassas başlıklar çıkarılmış).
    pub headers: Vec<(String, String)>,
}

pub fn validate_url(raw: &str) -> Result<url::Url> {
    let u = url::Url::parse(raw.trim()).map_err(|_| NexusError::InvalidUrl(raw.into()))?;
    match u.scheme() {
        "http" | "https" => {}
        "ftp" => return Err(NexusError::InvalidUrl("FTP desteği sonraki bir sürümde eklenecek".into())),
        _ => return Err(NexusError::InvalidUrl(raw.into())),
    }
    if u.host_str().map_or(true, |h| h.is_empty()) {
        return Err(NexusError::InvalidUrl(raw.into()));
    }
    Ok(u)
}

/// Content-Disposition başlığından dosya adı (RFC 6266, filename* öncelikli).
pub fn filename_from_disposition(v: &str) -> Option<String> {
    let mut plain = None;
    for part in v.split(';').map(str::trim) {
        let lower = part.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("filename*=").map(|_| &part[10..]) {
            // UTF-8''ad%20.zip
            let enc = rest.trim_matches('"');
            let val = enc.splitn(3, '\'').nth(2).unwrap_or(enc);
            if let Ok(s) = percent_encoding::percent_decode_str(val).decode_utf8() {
                return Some(s.into_owned());
            }
        } else if lower.starts_with("filename=") {
            plain = Some(part[9..].trim().trim_matches('"').to_string());
        }
    }
    plain
}

pub fn filename_from_url(u: &url::Url) -> Option<String> {
    let last = u.path_segments()?.filter(|s| !s.is_empty()).last()?;
    let decoded = percent_encoding::percent_decode_str(last).decode_utf8_lossy().into_owned();
    (!decoded.is_empty()).then_some(decoded)
}

/// Windows'ta geçersiz karakterleri ve ayrılmış adları temizler.
pub fn sanitize_filename(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c })
        .collect();
    s = s.trim().trim_end_matches(['.', ' ']).to_string();
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: [&str; 22] = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    if RESERVED.contains(&stem.as_str()) {
        s = format!("_{s}");
    }
    if s.is_empty() {
        s = "indirme".into();
    }
    if s.chars().count() > 200 {
        s = s.chars().take(200).collect();
    }
    s
}

fn hv(h: &HeaderMap, k: header::HeaderName) -> Option<String> {
    // Bazı sunucular başlıkta ham UTF-8 gönderir; to_str() bunları reddeder.
    h.get(k).map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
}

fn safe_headers(h: &HeaderMap) -> Vec<(String, String)> {
    h.iter()
        .filter(|(k, _)| !matches!(k.as_str(), "set-cookie" | "authorization" | "proxy-authorization"))
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("<ikili>").to_string()))
        .collect()
}

/// `Content-Range: bytes 0-0/12345` → 12345
fn total_from_content_range(v: &str) -> Option<u64> {
    v.rsplit('/').next()?.trim().parse().ok()
}

pub async fn probe(client: &Client, raw_url: &str, referrer: Option<&str>, extra: &HeaderMap) -> Result<ProbeResult> {
    let u = validate_url(raw_url)?;
    // Range: bytes=0-0 ile GET hem boyutu hem Range desteğini tek istekte söyler;
    // HEAD'i desteklemeyen sunucularda da çalışır.
    let mut req = client.get(u.clone()).headers(extra.clone()).header(header::RANGE, "bytes=0-0");
    if let Some(r) = referrer {
        req = req.header(header::REFERER, r);
    }
    let resp = req.send().await.map_err(net_err)?;
    let status = resp.status();
    if !(status.is_success()) {
        return Err(status_err(status));
    }
    let h = resp.headers().clone();
    let final_url = resp.url().clone();
    drop(resp); // gövdeyi okumadan bağlantıyı kapat

    let (total_size, resumable) = if status == StatusCode::PARTIAL_CONTENT {
        (hv(&h, header::CONTENT_RANGE).and_then(|v| total_from_content_range(&v)), true)
    } else {
        (hv(&h, header::CONTENT_LENGTH).and_then(|v| v.parse().ok()), false)
    };

    let name = hv(&h, header::CONTENT_DISPOSITION)
        .and_then(|v| filename_from_disposition(&v))
        .or_else(|| filename_from_url(&final_url))
        .or_else(|| filename_from_url(&u))
        .unwrap_or_else(|| "indirme".into());

    let mime = hv(&h, header::CONTENT_TYPE).map(|m| m.split(';').next().unwrap_or("").trim().to_string());
    let mut file_name = sanitize_filename(&name);
    if crate::categories::extension_of(&file_name).is_none() {
        if let Some(ext) = mime.as_deref().and_then(ext_for_mime) {
            file_name = format!("{file_name}.{ext}");
        }
    }

    Ok(ProbeResult {
        url: u.to_string(),
        final_url: final_url.to_string(),
        file_name,
        total_size,
        resumable,
        mime_type: mime,
        etag: hv(&h, header::ETAG),
        last_modified: hv(&h, header::LAST_MODIFIED),
        headers: safe_headers(&h),
    })
}

fn ext_for_mime(m: &str) -> Option<&'static str> {
    Some(match m {
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/mpeg" => "mp3",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "application/x-msdownload" | "application/vnd.microsoft.portable-executable" => "exe",
        _ => return None,
    })
}

pub fn net_err(e: reqwest::Error) -> NexusError {
    let msg = if e.is_timeout() {
        "sunucu zamanında yanıt vermedi".to_string()
    } else if e.is_connect() {
        "sunucuya bağlanılamadı (internet bağlantınızı kontrol edin)".to_string()
    } else if e.is_redirect() {
        "çok fazla yönlendirme".to_string()
    } else if e.is_body() || e.is_decode() {
        "bağlantı aktarım sırasında koptu".to_string()
    } else {
        e.to_string()
    };
    NexusError::Network(msg)
}

pub fn status_err(s: StatusCode) -> NexusError {
    let msg = match s.as_u16() {
        401 => "kimlik doğrulama gerekli (401)".to_string(),
        403 => "erişim reddedildi (403). Bağlantının süresi dolmuş olabilir".to_string(),
        404 => "dosya sunucuda bulunamadı (404)".to_string(),
        410 => "bağlantının süresi dolmuş (410)".to_string(),
        416 => "sunucu istenen aralığı kabul etmedi (416)".to_string(),
        429 => "sunucu çok fazla istek aldı, bağlantı sınırlandı (429)".to_string(),
        500..=599 => format!("sunucu hatası ({})", s.as_u16()),
        _ => format!("beklenmeyen yanıt ({})", s.as_u16()),
    };
    NexusError::Http { status: s.as_u16(), message: msg }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disposition_parsing() {
        assert_eq!(filename_from_disposition(r#"attachment; filename="a b.zip""#).as_deref(), Some("a b.zip"));
        assert_eq!(filename_from_disposition("attachment; filename=x.pdf; filename*=UTF-8''%C3%B6zet.pdf").as_deref(), Some("özet.pdf"));
    }
    #[test]
    fn sanitizes_windows_names() {
        assert_eq!(sanitize_filename("a:b?.zip"), "a_b_.zip");
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("dosya. "), "dosya");
    }
    #[test]
    fn rejects_bad_urls() {
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("dosya.zip").is_err());
        assert!(validate_url("https://example.com/a.zip").is_ok());
    }
}

/// Tarayıcıdan gelen çerez ve User-Agent başlıkları.
pub fn browser_headers(cookies: Option<&str>, user_agent: Option<&str>) -> HeaderMap {
    let mut h = HeaderMap::new();
    if let Some(c) = cookies.filter(|c| !c.is_empty()) {
        if let Ok(v) = header::HeaderValue::from_str(c) {
            h.insert(header::COOKIE, v);
        }
    }
    if let Some(ua) = user_agent.filter(|u| !u.is_empty()) {
        if let Ok(v) = header::HeaderValue::from_str(ua) {
            h.insert(header::USER_AGENT, v);
        }
    }
    h
}
