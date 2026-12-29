//! Video sitelerinden (YouTube, Vimeo, X, Instagram, TikTok ve yt-dlp'nin desteklediği
//! diğer siteler) indirme. Sayfa adresi yt-dlp ile çözümlenir; görüntü ve ses ayrı
//! geliyorsa ffmpeg ile tek dosyada birleştirilir.
//!
//! İndirme kaydında `media_kind` "site:<kalite>" biçimindedir; kalite "best",
//! en çok yükseklik ("1080") ya da "audio" olabilir.
//!
//! DRM'li içerik (Widevine/PlayReady/FairPlay) desteklenmez: yt-dlp bu biçimleri
//! listeler ama indirmez; biz de bunları seçeneklerden çıkarıp açıkça bildiririz.
//! Tarayıcı çerezleri yalnızca kullanıcı Ayarlar'da izin verdiyse ve istek uzantıdan geldiyse
//! yt-dlp'ye verilir (üyelere özel videolar için); geçici çerez dosyası iş bitince silinir.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::io::BufReader;

use super::job::{JobCtx, Outcome, SegState, StopReason};
use super::tools::{command, Resolved};
use crate::error::{NexusError, Result};
use crate::models::DownloadStatus;

pub const KIND_PREFIX: &str = "site:";

/// Kaydın media_kind değerinden kalite seçimini çıkarır.
pub fn quality_of(media_kind: &str) -> Option<&str> {
    media_kind.strip_prefix(KIND_PREFIX).or((media_kind == "site").then_some("best"))
}

pub fn kind_for(quality: &str) -> String {
    let q = quality.trim();
    let q = if q == "best" || q == "audio" || subtitle_choice(q).is_some() || (!q.is_empty() && q.chars().all(|c| c.is_ascii_digit())) { q } else { "best" };
    format!("{KIND_PREFIX}{q}")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteQuality {
    /// "best", "1080", "720", …, "audio"
    pub id: String,
    pub label: String,
    pub height: Option<u32>,
    /// Görüntü + ses tahmini boyutu.
    pub size: Option<u64>,
    /// Çıktı uzantısı (mp4 / m4a / webm …)
    pub ext: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteInfo {
    pub title: String,
    pub site: String,
    pub page_url: String,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub uploader: Option<String>,
    pub qualities: Vec<SiteQuality>,
    /// Önerilen dosya adı (uzantısız, temizlenmiş).
    pub file_stem: String,
    /// Sayfada gerçekten bulunan altyazılar (otomatik çeviriler hariç).
    #[serde(default)]
    pub subtitles: Vec<SiteSubtitle>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSubtitle {
    /// Dil kodu (ör. "tr", "en-US")
    pub lang: String,
    pub name: String,
    /// Otomatik oluşturulmuş (konuşma tanıma) altyazı
    pub auto: bool,
}

/// Altyazı indirme seçimi: kalite "sub:<dil>" ya da "sub:<dil>:auto".
pub fn subtitle_choice(quality: &str) -> Option<(&str, bool)> {
    let rest = quality.strip_prefix("sub:")?;
    let (lang, auto) = match rest.strip_suffix(":auto") { Some(l) => (l, true), None => (rest, false) };
    // Dil kodu yalnız harf, rakam ve tire olabilir (komut satırına güvenle geçsin).
    (!lang.is_empty() && lang.len() <= 20 && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some((lang, auto))
}

#[derive(Debug, Deserialize)]
struct RawInfo {
    title: Option<String>,
    extractor_key: Option<String>,
    webpage_url: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
    uploader: Option<String>,
    is_live: Option<bool>,
    live_status: Option<String>,
    #[serde(rename = "_type")]
    kind: Option<String>,
    #[serde(default)]
    formats: Vec<RawFormat>,
    language: Option<String>,
    #[serde(default)]
    subtitles: std::collections::BTreeMap<String, Vec<RawSub>>,
    #[serde(default)]
    automatic_captions: std::collections::BTreeMap<String, Vec<RawSub>>,
}

#[derive(Debug, Deserialize, Clone)]
struct RawSub {
    name: Option<String>,
}

fn parse_subtitles(raw: &RawInfo) -> Vec<SiteSubtitle> {
    let mut out: Vec<SiteSubtitle> = raw.subtitles.iter()
        .filter(|(k, v)| k.as_str() != "live_chat" && !v.is_empty())
        .map(|(k, v)| SiteSubtitle { lang: k.clone(), name: v.iter().find_map(|s| s.name.clone()).unwrap_or_else(|| k.clone()), auto: false })
        .collect();
    // Otomatik altyazılardan yalnız videonun kendi dili ("-orig" ya da videonun dili); çeviriler listelenmez.
    let lang = raw.language.as_deref().unwrap_or("");
    for (k, v) in &raw.automatic_captions {
        let original = k.ends_with("-orig") || (!lang.is_empty() && k == lang && !raw.automatic_captions.contains_key(&format!("{k}-orig")));
        if original && !v.is_empty() && !out.iter().any(|s| s.lang == *k) {
            let name = v.iter().find_map(|s| s.name.clone()).unwrap_or_else(|| k.clone());
            out.push(SiteSubtitle { lang: k.clone(), name, auto: true });
        }
    }
    out
}

#[derive(Debug, Deserialize, Clone)]
struct RawFormat {
    ext: Option<String>,
    height: Option<u32>,
    vcodec: Option<String>,
    acodec: Option<String>,
    filesize: Option<f64>,
    filesize_approx: Option<f64>,
    tbr: Option<f64>,
    has_drm: Option<serde_json::Value>,
    protocol: Option<String>,
}

impl RawFormat {
    fn drm(&self) -> bool {
        matches!(&self.has_drm, Some(serde_json::Value::Bool(true)))
            || matches!(&self.has_drm, Some(serde_json::Value::String(s)) if s != "maybe")
    }
    fn has_video(&self) -> bool {
        self.vcodec.as_deref().is_some_and(|v| v != "none") || (self.vcodec.is_none() && self.height.is_some())
    }
    fn has_audio(&self) -> bool {
        self.acodec.as_deref().is_some_and(|a| a != "none")
    }
    fn size(&self) -> Option<u64> {
        self.filesize.or(self.filesize_approx).map(|v| v as u64)
    }
    fn usable(&self) -> bool {
        // Hikâye panoları (mhtml) ve önizleme resimleri video değildir.
        !self.drm() && self.ext.as_deref() != Some("mhtml") && self.protocol.as_deref() != Some("mhtml")
    }
}

/// yt-dlp'nin -J çıktısından kalite seçeneklerini üretir.
pub fn parse_info(json: &str, page_url: &str) -> Result<SiteInfo> {
    let raw: RawInfo = serde_json::from_str(json).map_err(|e| NexusError::Other(format!("Video bilgisi okunamadı: {e}")))?;
    if raw.kind.as_deref() == Some("playlist") {
        return Err(NexusError::Other("Bu bir oynatma listesi. Şimdilik tek tek videolar indirilebiliyor; listedeki bir videoyu açıp indirin.".into()));
    }
    if raw.is_live == Some(true) || raw.live_status.as_deref() == Some("is_live") {
        return Err(NexusError::Other("Canlı yayınlar indirilemez; yayın bittikten sonra kaydı indirebilirsiniz.".into()));
    }
    if raw.live_status.as_deref() == Some("is_upcoming") {
        return Err(NexusError::Other("Bu yayın henüz başlamadı.".into()));
    }
    let all = raw.formats.clone();
    let formats: Vec<RawFormat> = all.iter().filter(|f| f.usable()).cloned().collect();
    if formats.is_empty() {
        if all.iter().any(RawFormat::drm) {
            return Err(NexusError::Other("Bu içerik DRM ile korunuyor; Nexus DRM'li içerik indirmez.".into()));
        }
        // Bazı siteler biçim listesi vermez, yalnızca tek bir adres döner.
    }
    let best_audio = formats
        .iter()
        .filter(|f| f.has_audio() && !f.has_video())
        .max_by(|a, b| {
            let pref = |f: &RawFormat| (f.ext.as_deref() == Some("m4a")) as u8;
            pref(a).cmp(&pref(b)).then(a.tbr.unwrap_or(0.0).total_cmp(&b.tbr.unwrap_or(0.0)))
        });
    let mut by_height: BTreeMap<u32, &RawFormat> = BTreeMap::new();
    for f in formats.iter().filter(|f| f.has_video()) {
        let Some(h) = f.height.filter(|h| *h > 0) else { continue };
        let better = match by_height.get(&h) {
            None => true,
            Some(cur) => {
                let pref = |f: &RawFormat| (f.ext.as_deref() == Some("mp4")) as u8;
                (pref(f), f.tbr.unwrap_or(0.0)) > (pref(cur), cur.tbr.unwrap_or(0.0))
            }
        };
        if better {
            by_height.insert(h, f);
        }
    }
    let mut qualities = Vec::new();
    for (h, f) in by_height.iter().rev() {
        let audio = if f.has_audio() { Some(0) } else { best_audio.map(|a| a.size().unwrap_or(0)) };
        let size = f.size().map(|v| v + audio.unwrap_or(0));
        let label = match h {
            2160.. => format!("{h}p (4K)"),
            1440..=2159 => format!("{h}p (2K)"),
            1080..=1439 => format!("{h}p (Full HD)"),
            720..=1079 => format!("{h}p (HD)"),
            _ => format!("{h}p"),
        };
        qualities.push(SiteQuality { id: h.to_string(), label, height: Some(*h), size, ext: "mp4".into() });
    }
    if qualities.is_empty() {
        qualities.push(SiteQuality { id: "best".into(), label: "En iyi kalite".into(), height: None, size: None, ext: "mp4".into() });
    }
    if let Some(a) = best_audio {
        let ext = a.ext.clone().unwrap_or_else(|| "m4a".into());
        qualities.push(SiteQuality { id: "audio".into(), label: format!("Yalnızca ses ({ext})"), height: None, size: a.size(), ext });
    }
    let subtitles = parse_subtitles(&raw);
    let title = raw.title.unwrap_or_else(|| "video".into());
    Ok(SiteInfo {
        subtitles,
        file_stem: stem_for(&title),
        title,
        site: raw.extractor_key.unwrap_or_else(|| "Site".into()),
        page_url: raw.webpage_url.unwrap_or_else(|| page_url.to_string()),
        duration: raw.duration,
        thumbnail: raw.thumbnail,
        uploader: raw.uploader,
        qualities,
    })
}

fn stem_for(title: &str) -> String {
    let s = super::probe::sanitize_filename(title);
    let s: String = s.chars().take(150).collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() { "video".into() } else { s }
}

/// yt-dlp biçim seçimi argümanları.
/// Seçilen kalitenin tahmini toplam boyutu (görüntü + ses); bilinmiyorsa `None`.
pub fn estimated_size(info: &SiteInfo, quality: &str) -> Option<u64> {
    let q = &info.qualities;
    let pick = match quality {
        "best" => q.iter().find(|x| x.height.is_some()).or_else(|| q.first()),
        "audio" => q.iter().find(|x| x.id == "audio"),
        h => {
            let max: u32 = h.parse().ok()?;
            q.iter().find(|x| x.id == h).or_else(|| q.iter().find(|x| x.height.is_some_and(|v| v <= max)))
        }
    };
    pick.and_then(|x| x.size).filter(|v| *v > 0)
}

pub fn format_args(quality: &str) -> Vec<String> {
    let v = |s: &str| s.to_string();
    if let Some((lang, auto)) = subtitle_choice(quality) {
        return vec![v("--skip-download"), v(if auto { "--write-auto-subs" } else { "--write-subs" }), v("--sub-langs"), v(lang), v("--convert-subs"), v("srt")];
    }
    match quality {
        "audio" => vec![v("-f"), v("ba[ext=m4a]/ba/b")],
        "best" => vec![v("-f"), v("bv*+ba/b"), v("-S"), v("res,vcodec:h264,ext:mp4:m4a"), v("--merge-output-format"), v("mp4/mkv")],
        h => vec![v("-f"), v("bv*+ba/b"), v("-S"), format!("res:{h},vcodec:h264,ext:mp4:m4a"), v("--merge-output-format"), v("mp4/mkv")],
    }
}

/// Bilinen iki parçalı üst alan adları (ör. co.uk, com.tr).
const SECOND_LEVEL: &[&str] = &["co.uk", "com.tr", "org.tr", "gen.tr", "com.br", "co.jp", "com.au", "co.in", "co.kr", "com.mx", "com.ar"];

/// Çerezin geçerli olacağı alan adı: www.youtube.com → .youtube.com
pub fn cookie_domain(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let take = if SECOND_LEVEL.iter().any(|s| host.ends_with(&format!(".{s}"))) { 3 } else { 2 };
    if labels.len() <= take || host.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    format!(".{}", labels[labels.len() - take..].join("."))
}

/// "a=b; c=d" biçimindeki çerez başlığını yt-dlp'nin okuduğu Netscape çerez dosyasına çevirir.
pub fn netscape_cookies(cookie_header: &str, page_url: &str) -> Option<String> {
    let u = url::Url::parse(page_url).ok()?;
    let domain = cookie_domain(u.host_str()?);
    let sub = if domain.starts_with('.') { "TRUE" } else { "FALSE" };
    let secure = if u.scheme() == "https" { "TRUE" } else { "FALSE" };
    let expiry = chrono::Utc::now().timestamp() + 24 * 3600;
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    let mut n = 0;
    for part in cookie_header.split(';') {
        let Some((k, v)) = part.trim().split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if k.is_empty() || k.contains(['\t', '\n', '\r']) || v.contains(['\t', '\n', '\r']) {
            continue;
        }
        out.push_str(&format!("{domain}\t{sub}\t/\t{secure}\t{expiry}\t{k}\t{v}\n"));
        n += 1;
    }
    (n > 0).then_some(out)
}

/// Çerez dosyasını yalnızca kullanıcının okuyabileceği şekilde yazar.
pub(crate) async fn write_private(path: &Path, text: &str) -> Result<()> {
    let mut o = tokio::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    o.mode(0o600);
    let mut f = o.open(path).await?;
    tokio::io::AsyncWriteExt::write_all(&mut f, text.as_bytes()).await?;
    Ok(())
}

fn common_args(t: &Resolved, proxy: Option<&str>) -> Vec<String> {
    // --encoding: Windows'ta yt-dlp boruya ANSI (cp1254) yazar; geçersiz UTF-8 satırlar okunamaz.
    let mut a: Vec<String> = ["--no-playlist", "--no-warnings", "--no-color", "--ignore-config", "--no-mtime", "--encoding", "utf-8"].iter().map(|s| s.to_string()).collect();
    if let Some(d) = &t.ffmpeg_dir {
        a.push("--ffmpeg-location".into());
        a.push(d.display().to_string());
    }
    if let Some(js) = &t.js {
        a.push("--js-runtimes".into());
        a.push(js.arg());
    }
    // Parolalı proxy komut satırına yazılmaz (süreç listesinde görünür); ytdlp_command ortamla verir.
    if let Some(p) = proxy.filter(|p| !has_credentials(p)) {
        a.push("--proxy".into());
        a.push(p.into());
    }
    a
}

fn has_credentials(proxy: &str) -> bool {
    url::Url::parse(proxy).is_ok_and(|u| !u.username().is_empty())
}

/// yt-dlp komutu; parolalı proxy yalnızca bu alt sürecin ortam değişkenlerine konur.
pub(crate) fn ytdlp_command(path: &Path, proxy: Option<&str>) -> tokio::process::Command {
    let mut c = command(path);
    if let Some(p) = proxy.filter(|p| has_credentials(p)) {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
            c.env(k, p);
        }
    }
    c
}

/// Sitenin istek sınırı / robot doğrulaması (bu durumda başka istemciyle hemen yeniden denemek sınırı uzatır).
pub fn is_rate_limited(low: &str) -> bool {
    low.contains("sign in to confirm") || low.contains("not a bot") || low.contains("http error 429") || low.contains("too many requests")
}

/// yt-dlp hata metnini kullanıcıya anlaşılır Türkçe iletiye çevirir.
pub fn explain_error(stderr: &str) -> String {
    let line = stderr
        .lines()
        .rev()
        .find(|l| l.contains("ERROR:"))
        .map(|l| l.split_once("ERROR:").map(|(_, r)| r.trim()).unwrap_or(l).to_string())
        .unwrap_or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("bilinmeyen hata").trim().to_string());
    let low = line.to_ascii_lowercase();
    let hint = if low.contains("drm") {
        "Bu içerik DRM ile korunuyor; Nexus DRM'li içerik indirmez."
    } else if low.contains("sign in to confirm your age") || low.contains("age-restricted") {
        "Video yaş sınırlı ve oturum istiyor. Ayarlar > Video siteleri'nde \"Tarayıcı oturumunu kullan\"ı açıp videoyu tarayıcıdan gönderin."
    } else if low.contains("members-only") || low.contains("join this channel") || low.contains("premium") {
        "Bu video üyelere/abonelere özel. Ayarlar > Video siteleri'nde \"Tarayıcı oturumunu kullan\"ı açın ve videoyu tarayıcıdan (uzantıyla) gönderin."
    } else if low.contains("private video") {
        "Video gizli; indirilemedi."
    } else if !is_rate_limited(&low) && (low.contains("logged-in") || low.contains("login required") || low.contains("log in") || low.contains("sign in") || low.contains("requires authentication") || low.contains("cookies")) {
        "Bu site giriş istiyor. Tarayıcınızda siteye giriş yapın, Ayarlar > Video siteleri'nde \"Tarayıcı oturumunu kullan\"ı açın ve videoyu tarayıcıdaki Nexus düğmesiyle gönderin."
    } else if low.contains("unsupported url") {
        "Bu sayfada desteklenen bir video bulunamadı."
    } else if low.contains("not available") || low.contains("unavailable") {
        "Video bu bölgede veya artık mevcut değil."
    } else if is_rate_limited(&low) {
        "Site bu bağlantıyı geçici olarak sınırladı (çok fazla istek / robot doğrulaması). Bir süre sonra tekrar deneyin; Ayarlar > Video siteleri'nde \"Tarayıcı oturumunu kullan\" açıksa videoyu tarayıcıdan göndermek de yardımcı olur."
    } else if low.contains("http error 429") {
        "Site çok fazla istek aldığını bildirdi (429). Biraz sonra tekrar deneyin."
    } else {
        "Video alınamadı. Site değişmiş olabilir; Ayarlar > Video siteleri'nden güncellemeleri denetleyin."
    };
    format!("{hint} (Ayrıntı: {})", line.chars().take(300).collect::<String>())
}

/// Geçici klasörde kalmış çerez dosyalarını siler (`bilgi-*.cerez`, `*.site/oturum.cerez`).
pub fn sweep_cookie_files(temp_dir: &Path) {
    let Ok(rd) = std::fs::read_dir(temp_dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".cerez") && p.is_file() {
            let _ = std::fs::remove_file(&p);
        } else if name.ends_with(".site") && p.is_dir() {
            let _ = std::fs::remove_file(p.join("oturum.cerez"));
        }
    }
}

/// Sayfadaki videonun bilgilerini ve kalite seçeneklerini alır.
pub async fn info(t: &Resolved, url: &str, proxy: Option<&str>, cookies: Option<&str>, temp_dir: &Path) -> Result<SiteInfo> {
    info_raw(t, url, proxy, cookies, temp_dir).await.map(|(i, _)| i)
}

/// Bilgiyle birlikte yt-dlp'nin ham JSON çıktısını da döndürür; indirme bunu `--load-info-json`
/// ile yeniden kullanıp sayfayı ikinci kez çözümlemekten kurtulur.
pub async fn info_raw(t: &Resolved, url: &str, proxy: Option<&str>, cookies: Option<&str>, temp_dir: &Path) -> Result<(SiteInfo, String)> {
    // YouTube, oturumsuz: hafif istemciyle (ölçüm: ~1,9 sn yerine ~4 sn) dene; olmazsa varsayılana dön.
    if cookies.is_none() && is_youtube(url) {
        match info_once(t, url, proxy, None, temp_dir, Some(FAST_YT_ARGS)).await {
            Ok((i, raw)) if i.qualities.iter().any(|q| q.height.unwrap_or(0) >= 720) => return Ok((i, raw)),
            Ok(_) => tracing::info!("hızlı YouTube istemcisi az biçim verdi, varsayılana dönülüyor"),
            Err(e) if e.to_string().contains("geçici olarak sınırladı") => return Err(e),
            Err(e) => tracing::info!("hızlı YouTube istemcisi başarısız, varsayılana dönülüyor: {e}"),
        }
    }
    info_once(t, url, proxy, cookies, temp_dir, None).await
}

/// YouTube için hızlı bilgi alma: tek istemci, HLS/DASH bildirimlerini atla.
const FAST_YT_ARGS: &str = "youtube:player_client=visionos;skip=hls,dash";

fn is_youtube(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .is_some_and(|h| h == "youtu.be" || h == "youtube.com" || h.ends_with(".youtube.com"))
}

async fn info_once(t: &Resolved, url: &str, proxy: Option<&str>, cookies: Option<&str>, temp_dir: &Path, extractor_args: Option<&str>) -> Result<(SiteInfo, String)> {
    let mut args = common_args(t, proxy);
    if let Some(x) = extractor_args {
        args.push("--extractor-args".into());
        args.push(x.into());
    }
    let jar = match cookies.and_then(|c| netscape_cookies(c, url)) {
        Some(text) => {
            tokio::fs::create_dir_all(temp_dir).await?;
            let p = temp_dir.join(format!("bilgi-{}.cerez", uuid::Uuid::new_v4()));
            write_private(&p, &text).await?;
            args.push("--cookies".into());
            args.push(p.display().to_string());
            Some(p)
        }
        None => None,
    };
    args.extend(["-J".to_string(), "--".to_string(), url.to_string()]);
    let out = tokio::time::timeout(std::time::Duration::from_secs(120), ytdlp_command(&t.ytdlp, proxy).args(&args).output()).await;
    if let Some(p) = jar {
        let _ = tokio::fs::remove_file(p).await;
    }
    let out = out.map_err(|_| NexusError::Other("Video bilgisi 2 dakikada alınamadı.".into()))??;
    if !out.status.success() {
        return Err(NexusError::Other(explain_error(&String::from_utf8_lossy(&out.stderr))));
    }
    let raw = String::from_utf8_lossy(&out.stdout).into_owned();
    let info = parse_info(&raw, url)?;
    Ok((info, raw))
}

/// Önceden alınmış bilgi dosyası; bu süreden eskiyse (akış adresleri bayatlar) kullanılmaz.
pub const INFO_JSON: &str = "bilgi.json";
/// Bu dosya varken bilgi hazırlanıyordur; indirme en fazla bir süre bekler.
pub const INFO_WAIT: &str = "bilgi.bekleniyor";
pub const INFO_TTL: std::time::Duration = std::time::Duration::from_secs(20 * 60);

fn fresh_info_json(work: &Path) -> Option<PathBuf> {
    let p = work.join(INFO_JSON);
    let age = std::fs::metadata(&p).ok()?.modified().ok()?.elapsed().ok()?;
    (age < INFO_TTL).then_some(p)
}

/// Oynatma listesindeki bir video.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
    pub duration: Option<f64>,
    /// Önerilen dosya adı (uzantısız).
    pub file_stem: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistInfo {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
}

#[derive(Debug, Deserialize)]
struct RawPlaylist {
    title: Option<String>,
    #[serde(default)]
    entries: Vec<RawEntry>,
}

#[derive(Debug, Deserialize)]
struct RawEntry {
    id: Option<String>,
    url: Option<String>,
    webpage_url: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
    ie_key: Option<String>,
}

/// Adres bir oynatma listesini gösteriyor mu (YouTube list=, /playlist; diğer sitelerde yt-dlp karar verir).
pub fn looks_like_playlist(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| u.path().contains("/playlist") || u.query_pairs().any(|(k, v)| k == "list" && !v.is_empty()))
}

pub fn parse_playlist(json: &str) -> Result<PlaylistInfo> {
    let raw: RawPlaylist = serde_json::from_str(json).map_err(|e| NexusError::Other(format!("Liste bilgisi okunamadı: {e}")))?;
    let entries: Vec<PlaylistEntry> = raw
        .entries
        .into_iter()
        .filter_map(|e| {
            let url = e.webpage_url.or(e.url).or_else(|| match (e.ie_key.as_deref(), e.id.as_deref()) {
                (Some("Youtube"), Some(id)) => Some(format!("https://www.youtube.com/watch?v={id}")),
                _ => None,
            })?;
            if !url.starts_with("http") {
                return None;
            }
            let title = e.title.filter(|t| !t.trim().is_empty() && t != "[Private video]" && t != "[Deleted video]")?;
            Some(PlaylistEntry { file_stem: stem_for(&title), url, title, duration: e.duration })
        })
        .collect();
    if entries.is_empty() {
        return Err(NexusError::Other("Listede indirilebilir video bulunamadı.".into()));
    }
    Ok(PlaylistInfo { title: raw.title.unwrap_or_else(|| "Oynatma listesi".into()), entries })
}

/// Oynatma listesindeki videoları (çözümlemeden, hızlıca) listeler.
pub async fn playlist(t: &Resolved, url: &str, proxy: Option<&str>, cookies: Option<&str>, temp_dir: &Path) -> Result<PlaylistInfo> {
    let mut args = common_args(t, proxy);
    args.retain(|a| a != "--no-playlist");
    let jar = match cookies.and_then(|c| netscape_cookies(c, url)) {
        Some(text) => {
            tokio::fs::create_dir_all(temp_dir).await?;
            let p = temp_dir.join(format!("liste-{}.cerez", uuid::Uuid::new_v4()));
            write_private(&p, &text).await?;
            args.push("--cookies".into());
            args.push(p.display().to_string());
            Some(p)
        }
        None => None,
    };
    args.extend(["--yes-playlist", "--flat-playlist", "-J", "--", url].iter().map(|s| s.to_string()));
    let out = tokio::time::timeout(std::time::Duration::from_secs(180), ytdlp_command(&t.ytdlp, proxy).args(&args).output()).await;
    if let Some(p) = jar {
        let _ = tokio::fs::remove_file(p).await;
    }
    let out = out.map_err(|_| NexusError::Other("Liste 3 dakikada alınamadı.".into()))??;
    if !out.status.success() {
        return Err(NexusError::Other(explain_error(&String::from_utf8_lossy(&out.stderr))));
    }
    parse_playlist(&String::from_utf8_lossy(&out.stdout))
}

/// İlerleme satırı: `NXP|durum|indirilen|toplam|tahmini_toplam|biçim|dosya`
const PROGRESS_TEMPLATE: &str =
    "download:NXP|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(info.format_id)s|%(progress.filename)s";
const FILE_PRINT: &str = "after_move:NXF|%(filepath)s";
/// İndirme başlamadan seçilen biçimlerin toplam boyutu (görüntü + ses): ilerleme baştan doğru olsun.
const SIZE_PRINT: &str = "before_dl:NXT|%(filesize,filesize_approx)s";

#[derive(Debug, PartialEq)]
pub enum Line {
    Progress { status: String, downloaded: u64, total: Option<u64>, format: String },
    File(PathBuf),
    Total(u64),
    Other,
}

pub fn parse_line(l: &str) -> Line {
    let l = l.trim_end_matches(['\r', '\n']);
    if let Some(rest) = l.strip_prefix("NXT|") {
        return rest.trim().parse::<f64>().ok().filter(|v| *v > 0.0).map(|v| Line::Total(v as u64)).unwrap_or(Line::Other);
    }
    if let Some(rest) = l.strip_prefix("NXF|") {
        return Line::File(PathBuf::from(rest.trim()));
    }
    if let Some(rest) = l.strip_prefix("NXP|") {
        let p: Vec<&str> = rest.split('|').collect();
        if p.len() >= 5 {
            let num = |s: &str| s.trim().parse::<f64>().ok().map(|v| v as u64);
            return Line::Progress {
                status: p[0].to_string(),
                downloaded: num(p[1]).unwrap_or(0),
                total: num(p[2]).or_else(|| num(p[3])),
                // Biçim + dosya adı: birleşik indirmede ("137+140") görüntü ve ses ayrı sayılsın.
                format: p[4..].join("|"),
            };
        }
    }
    Line::Other
}

pub async fn run(ctx: Arc<JobCtx>, id: String, tools: Resolved, proxy: Option<String>) -> Result<Outcome> {
    let mut d = ctx.db.get_download(&id)?;
    let quality = quality_of(&d.media_kind).unwrap_or("best").to_string();
    ctx.db.set_status(&id, DownloadStatus::Downloading, None)?;
    d.status = DownloadStatus::Downloading;
    d.resumable = true;
    (ctx.on_started)();

    let work = ctx.cfg.temp_dir.join(format!("{id}.site"));
    tokio::fs::create_dir_all(&work).await?;
    let mut args = common_args(&tools, proxy.as_deref());
    args.extend(format_args(&quality));
    args.extend(
        [
            "--newline", "--progress", "--progress-template", PROGRESS_TEMPLATE, "--print", FILE_PRINT, "--continue",
            "--no-overwrites", "-o",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    args.push(work.join("v.%(ext)s").display().to_string());
    // Altyazıda (yalnız altyazı iner) videonun boyutu bildirilmesin.
    if subtitle_choice(&quality).is_none() {
        args.push("--print".into());
        args.push(SIZE_PRINT.into());
    }
    // Parçalı (HLS/DASH) biçimlerde eşzamanlı parça sayısı.
    args.push("-N".into());
    args.push(d.connections.clamp(1, 16).to_string());
    let limit = ctx.limiters.iter().map(|l| l.limit()).filter(|v| *v > 0).min();
    if let Some(l) = limit {
        args.push("-r".into());
        args.push(l.to_string());
    }
    // Kullanıcı izin verdiyse tarayıcı oturumu (üyelere özel videolar). Dosya iş bitince silinir.
    let cookie_file = work.join("oturum.cerez");
    let header = ctx.headers.get(reqwest::header::COOKIE).and_then(|v| v.to_str().ok()).map(str::to_string);
    let mut used_cookies = false;
    if ctx.video.use_browser_cookies {
        if let Some(text) = header.as_deref().and_then(|h| netscape_cookies(h, &d.url)) {
            write_private(&cookie_file, &text).await?;
            args.push("--cookies".into());
            args.push(cookie_file.display().to_string());
            used_cookies = true;
        }
    }
    // Bilgi arka planda hazırlanıyorsa bitmesini bekle (iki yt-dlp yan yana çalışmasın).
    let marker = work.join(INFO_WAIT);
    let waited = std::time::Instant::now();
    while marker.exists() && waited.elapsed() < std::time::Duration::from_secs(90) {
        if ctx.cancel.is_cancelled() {
            return Ok(Outcome::Stopped(if ctx.reason.load(Ordering::Acquire) == StopReason::Cancel as u8 { StopReason::Cancel } else { StopReason::Pause }));
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let _ = tokio::fs::remove_file(&marker).await;
    // Toplam boyut baştan bilinsin: ilk biçim (görüntü) bitince %100 görünüp ses inerken takılmasın.
    if d.total_size.is_none() {
        if let Some(j) = fresh_info_json(&work) {
            let est = tokio::fs::read_to_string(&j).await.ok().and_then(|t| parse_info(&t, &d.url).ok()).and_then(|i| estimated_size(&i, &quality));
            if let Some(t) = est {
                d.total_size = Some(t);
                ctx.db.set_total_size(&id, t)?;
            }
        }
    }
    // Pencerede alınan bilgi tazeyse sayfa yeniden çözümlenmez: indirme hemen başlar.
    let mut res = match fresh_info_json(&work) {
        Some(j) => {
            let mut a = args.clone();
            a.push("--load-info-json".into());
            a.push(j.display().to_string());
            let r = run_process(&ctx, &id, &mut d, &tools, &a, &work, proxy.as_deref()).await;
            if r.is_err() {
                let _ = tokio::fs::remove_file(&j).await; // bayat olabilir; adresten yeniden dene
            }
            Some(r)
        }
        None => None,
    };
    if !matches!(res, Some(Ok(_))) {
        // Sayfa yeniden çözümlenecek: YouTube'da istekler arasına kısa bekleme (liste indirirken sınıra takılmamak için).
        if is_youtube(&d.url) {
            args.push("--sleep-requests".into());
            args.push("1".into());
        }
        args.push("--".into());
        args.push(d.url.clone());
        res = Some(run_process(&ctx, &id, &mut d, &tools, &args, &work, proxy.as_deref()).await);
    }
    let res = res.unwrap();
    if used_cookies {
        let _ = tokio::fs::remove_file(&cookie_file).await;
    }
    res
}

#[allow(clippy::too_many_arguments)]
async fn run_process(ctx: &Arc<JobCtx>, id: &str, d: &mut crate::models::Download, tools: &Resolved, args: &[String], work: &Path, proxy: Option<&str>) -> Result<Outcome> {
    let id = id.to_string();
    let mut cmd = ytdlp_command(&tools.ytdlp, proxy);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| NexusError::Other(format!("video aracı başlatılamadı: {e}")))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let err_task = tokio::spawn(async move {
        let mut s = String::new();
        let mut r = BufReader::new(stderr);
        while let Some(l) = read_line_lossy(&mut r).await {
            if s.len() < 64 * 1024 {
                s.push_str(&l);
                s.push('\n');
            }
        }
        s
    });

    let seg = Arc::new(SegState::new_open(0, d.downloaded));
    *ctx.progress.segments.lock().unwrap() = vec![seg.clone()];
    if let Some(t) = d.total_size {
        ctx.progress.total.store(t, Ordering::Release);
    }
    let mut per_format: HashMap<String, (u64, u64)> = HashMap::new();
    let mut out_file: Option<PathBuf> = None;
    let mut lines = BufReader::new(stdout);
    let cancelled = loop {
        tokio::select! {
            _ = ctx.cancel.cancelled() => break true,
            l = read_line_lossy(&mut lines) => match l {
                Some(l) => match parse_line(&l) {
                    Line::Progress { status, downloaded, total, format } => {
                        let e = per_format.entry(format).or_insert((0, 0));
                        e.0 = downloaded;
                        if let Some(t) = total { e.1 = t.max(downloaded); }
                        if status == "finished" { e.1 = e.1.max(e.0); }
                        let got: u64 = per_format.values().map(|v| v.0).sum();
                        let tot: u64 = per_format.values().map(|v| v.1).sum();
                        seg.downloaded.store(got, Ordering::Release);
                        // İlk biçim bitince ikincisi (ses) henüz görünmez: tahmini toplamdan küçük gösterme.
                        let known = d.total_size.unwrap_or(0);
                        let shown = if per_format.len() < 2 { tot.max(known) } else { tot }.max(got);
                        ctx.progress.total.store(shown, Ordering::Release);
                    }
                    Line::File(p) => out_file = Some(p),
                    Line::Total(t) => {
                        // yt-dlp'nin seçtiği biçimlerin toplamı: tahminden doğrudur.
                        if d.total_size != Some(t) {
                            d.total_size = Some(t);
                            let _ = ctx.db.set_total_size(&id, t);
                        }
                        let got = seg.downloaded.load(Ordering::Acquire);
                        ctx.progress.total.store(t.max(got), Ordering::Release);
                    }
                    Line::Other => {}
                },
                _ => break false,
            }
        }
    };
    if cancelled {
        kill_tree(&mut child).await;
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), err_task).await;
        let got = seg.downloaded.load(Ordering::Acquire);
        ctx.db.set_progress(&id, got)?;
        // Duraklatınca boyut "Bilinmiyor"a dönmesin.
        let tot = ctx.progress.total.load(Ordering::Acquire);
        if tot > 0 && d.total_size != Some(tot) {
            d.total_size = Some(tot);
            ctx.db.set_total_size(&id, tot)?;
        }
        let reason = if ctx.reason.load(Ordering::Acquire) == StopReason::Cancel as u8 { StopReason::Cancel } else { StopReason::Pause };
        if reason == StopReason::Cancel {
            let _ = tokio::fs::remove_dir_all(work).await;
        }
        return Ok(Outcome::Stopped(reason));
    }
    let status = child.wait().await?;
    let stderr = err_task.await.unwrap_or_default();
    if !status.success() {
        ctx.db.set_progress(&id, seg.downloaded.load(Ordering::Acquire))?;
        return Err(NexusError::Other(explain_error(&stderr)));
    }

    ctx.progress.phase.store(2, Ordering::Release);
    let produced = match out_file.filter(|p| p.is_file()) {
        Some(p) => p,
        None => largest_file(work).ok_or_else(|| NexusError::Other("video aracı bitti ama çıktı dosyası bulunamadı.".into()))?,
    };
    // Altyazıda dil de adda kalır: "v.tr.srt" → "Video adı.tr.srt".
    let is_sub = quality_of(&d.media_kind).and_then(subtitle_choice).is_some();
    let pname = produced.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = match (is_sub, pname.strip_prefix("v.")) {
        (true, Some(rest)) if !rest.is_empty() => rest.to_string(),
        _ => produced.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "mp4".into()),
    };
    let stem = if is_sub {
        // "Video adı.tr.srt" → "Video adı" (dil kısmı yeniden eklenir).
        let s = d.file_name.strip_suffix(".srt").unwrap_or(&d.file_name);
        match s.rsplit_once('.') {
            Some((a, l)) if !l.is_empty() && l.len() <= 20 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => a.to_string(),
            _ => s.to_string(),
        }
    } else {
        d.file_name.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or_else(|| d.file_name.clone())
    };
    d.file_name = format!("{stem}.{ext}");
    let target = super::job::resolve_target(Path::new(&d.save_dir), &d.file_name, &ctx.cfg.overwrite_policy)?;
    tokio::fs::create_dir_all(&d.save_dir).await?;
    if tokio::fs::rename(&produced, &target).await.is_err() {
        tokio::fs::copy(&produced, &target).await?;
        tokio::fs::remove_file(&produced).await?;
    }
    let _ = tokio::fs::remove_dir_all(work).await;
    let size = tokio::fs::metadata(&target).await?.len();
    d.file_name = target.file_name().unwrap().to_string_lossy().into_owned();
    d.total_size = Some(size);
    d.downloaded = size;
    d.status = DownloadStatus::Completed;
    d.completed_at = Some(chrono::Utc::now());
    if ctx.cfg.verify_sha256 {
        d.sha256 = super::job::sha256_file(&target, &ctx.cancel).await.ok();
    }
    ctx.db.update_download(d)?;
    ctx.db.add_history(&id, "completed", Some(&target.display().to_string()), size)?;
    Ok(Outcome::Completed(d.clone()))
}

/// Bir satır okur; geçersiz UTF-8 baytlar (ör. Windows ANSI) işi bozmasın diye yerine konur.
/// Akış bitince `None`.
async fn read_line_lossy<R: tokio::io::AsyncBufRead + Unpin>(r: &mut R) -> Option<String> {
    use tokio::io::AsyncBufReadExt as _;
    let mut buf = Vec::new();
    match r.read_until(b'\n', &mut buf).await {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            while matches!(buf.last(), Some(b'\n' | b'\r')) {
                buf.pop();
            }
            Some(String::from_utf8_lossy(&buf).into_owned())
        }
    }
}

/// yt-dlp.exe (PyInstaller) asıl işi bir alt süreçte yapar; birleştirmede ffmpeg de
/// çalışır. Yalnızca ana süreci öldürmek indirmeyi durdurmaz, bu yüzden tüm ağaç öldürülür.
async fn kill_tree(child: &mut tokio::process::Child) {
    if let Some(pid) = child.id() {
        #[cfg(windows)]
        {
            let taskkill = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("System32")
                .join("taskkill.exe");
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                command(&taskkill).args(["/T", "/F", "/PID", &pid.to_string()]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status(),
            )
            .await;
        }
        #[cfg(unix)]
        {
            // Süreç kendi grubunu yönetir (spawn'da process_group(0)); grubun tamamına SIGKILL.
            let _ = std::process::Command::new("kill").args(["-KILL", "--", &format!("-{pid}")]).status();
        }
    }
    let _ = child.start_kill();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(10), child.wait()).await;
}

fn largest_file(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        // Yalnız yt-dlp'nin çıktısı ("v.*"); bilgi.json ve oturum dosyası çıktı sayılmaz.
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("v.")) && !p.extension().is_some_and(|e| e == "part" || e == "ytdl"))
        .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn subtitles_listed_without_translations() {
        let j = r#"{"title":"T","language":"tr","formats":[{"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"}],
            "subtitles":{"en":[{"ext":"vtt","name":"English"}],"live_chat":[{"ext":"json"}]},
            "automatic_captions":{"tr-orig":[{"ext":"vtt","name":"Turkish (Original)"}],"tr":[{"ext":"vtt","name":"Turkish"}],"de":[{"ext":"vtt","name":"German"}]}}"#;
        assert_eq!(super::parse_line("NXT|38216447"), super::Line::Total(38216447));
        assert_eq!(super::parse_line("NXT|12345.6"), super::Line::Total(12345));
        assert_eq!(super::parse_line("NXT|NA"), super::Line::Other);
        let i = super::parse_info(j, "https://www.youtube.com/watch?v=x").unwrap();
        let l: Vec<_> = i.subtitles.iter().map(|s| (s.lang.as_str(), s.auto)).collect();
        assert_eq!(l, vec![("en", false), ("tr-orig", true)]);
        assert_eq!(super::subtitle_choice("sub:tr-orig:auto"), Some(("tr-orig", true)));
        assert_eq!(super::subtitle_choice("sub:en"), Some(("en", false)));
        assert_eq!(super::subtitle_choice("sub:en;rm"), None);
        assert_eq!(super::subtitle_choice("720"), None);
        assert!(super::format_args("sub:en").contains(&"--write-subs".to_string()));
    }

    #[test]
    fn estimated_size_counts_video_and_audio() {
        use super::{SiteInfo, SiteQuality};
        let q = |id: &str, h: Option<u32>, size: Option<u64>| SiteQuality { id: id.into(), label: id.into(), height: h, size, ext: "mp4".into() };
        let info = SiteInfo {
            title: "t".into(), site: "s".into(), page_url: "u".into(), duration: None, thumbnail: None, uploader: None, file_stem: "t".into(),
            qualities: vec![q("1080", Some(1080), Some(900)), q("720", Some(720), Some(500)), q("audio", None, Some(100))],
            subtitles: vec![],
        };
        assert_eq!(super::estimated_size(&info, "1080"), Some(900));
        assert_eq!(super::estimated_size(&info, "900"), Some(500));
        assert_eq!(super::estimated_size(&info, "best"), Some(900));
        assert_eq!(super::estimated_size(&info, "audio"), Some(100));
        assert_eq!(super::estimated_size(&info, "360"), None);
    }

    #[test]
    fn proxy_password_never_on_command_line() {
        let t = super::super::tools::Resolved { ytdlp: "yt-dlp".into(), ffmpeg_dir: None, js: None };
        let plain = super::common_args(&t, Some("http://vekil:8080"));
        assert!(plain.windows(2).any(|w| w[0] == "--proxy" && w[1] == "http://vekil:8080"));
        let auth = super::common_args(&t, Some("http://ali:gizli%40parola@vekil:8080"));
        assert!(!auth.iter().any(|a| a.contains("gizli") || a == "--proxy"), "{auth:?}");
        let c = super::ytdlp_command(std::path::Path::new("yt-dlp"), Some("http://ali:gizli@vekil:8080"));
        let envs: Vec<_> = c.as_std().get_envs().filter_map(|(k, v)| Some((k.to_string_lossy().to_string(), v?.to_string_lossy().to_string()))).collect();
        assert!(envs.iter().any(|(k, v)| k == "HTTPS_PROXY" && v.contains("gizli")));
        assert!(c.as_std().get_args().all(|a| !a.to_string_lossy().contains("gizli")));
    }

    #[test]
    fn parses_youtube_flat_playlist() {
        let j = r#"{"_type":"playlist","title":"Liste","entries":[
            {"_type":"url","ie_key":"Youtube","id":"aaaaaaaaaaa","url":"https://www.youtube.com/watch?v=aaaaaaaaaaa","title":"Bir: ilk/video","duration":61},
            {"_type":"url","ie_key":"Youtube","id":"bbbbbbbbbbb","title":"[Private video]"},
            {"_type":"url","ie_key":"Youtube","id":"ccccccccccc","title":"Üç"}]}"#;
        let p = super::parse_playlist(j).unwrap();
        assert_eq!(p.entries.len(), 2);
        assert_eq!(p.entries[0].file_stem.contains('/'), false);
        assert_eq!(p.entries[1].url, "https://www.youtube.com/watch?v=ccccccccccc");
        assert!(super::looks_like_playlist("https://www.youtube.com/playlist?list=PL1"));
        assert!(super::looks_like_playlist("https://www.youtube.com/watch?v=x&list=PL1"));
        assert!(!super::looks_like_playlist("https://www.youtube.com/watch?v=x"));
    }

    #[test]
    fn sweeps_leftover_cookie_files() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("bilgi-x.cerez"), "a").unwrap();
        std::fs::create_dir(d.path().join("5.site")).unwrap();
        std::fs::write(d.path().join("5.site/oturum.cerez"), "a").unwrap();
        std::fs::write(d.path().join("5.site/video.part"), "v").unwrap();
        super::sweep_cookie_files(d.path());
        assert!(!d.path().join("bilgi-x.cerez").exists());
        assert!(!d.path().join("5.site/oturum.cerez").exists());
        assert!(d.path().join("5.site/video.part").exists());
    }

    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind_for("720"), "site:720");
        assert_eq!(kind_for("audio"), "site:audio");
        assert_eq!(kind_for("x; rm"), "site:best");
        assert_eq!(quality_of("site:1080"), Some("1080"));
        assert_eq!(quality_of("site"), Some("best"));
        assert_eq!(quality_of("hls"), None);
    }

    #[test]
    fn progress_lines() {
        assert_eq!(
            parse_line("NXP|downloading|1024|NA|4096.5|137"),
            Line::Progress { status: "downloading".into(), downloaded: 1024, total: Some(4096), format: "137".into() }
        );
        assert_eq!(parse_line("NXF|/tmp/x/v.mp4"), Line::File(PathBuf::from("/tmp/x/v.mp4")));
        assert_eq!(parse_line("[youtube] abc: Downloading webpage"), Line::Other);
    }

    #[test]
    fn builds_qualities_and_rejects_drm() {
        let j = r#"{"title":"Deneme: Video/Başlık","extractor_key":"Youtube","webpage_url":"https://www.youtube.com/watch?v=x","duration":10,
          "formats":[
            {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","filesize":1000,"tbr":128},
            {"format_id":"251","ext":"webm","vcodec":"none","acodec":"opus","filesize":900,"tbr":140},
            {"format_id":"137","ext":"mp4","height":1080,"vcodec":"avc1","acodec":"none","filesize":50000,"tbr":4000},
            {"format_id":"248","ext":"webm","height":1080,"vcodec":"vp9","acodec":"none","filesize":40000,"tbr":3000},
            {"format_id":"22","ext":"mp4","height":720,"vcodec":"avc1","acodec":"mp4a","filesize":20000,"tbr":1500},
            {"format_id":"sb0","ext":"mhtml","protocol":"mhtml","vcodec":"none","acodec":"none"}
          ]}"#;
        let i = parse_info(j, "https://youtu.be/x").unwrap();
        assert_eq!(i.qualities.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(), ["1080", "720", "audio"]);
        assert_eq!(i.qualities[0].size, Some(51000), "1080p = mp4 görüntü + m4a ses");
        assert_eq!(i.qualities[1].size, Some(20000), "720p içinde ses var");
        assert_eq!(i.qualities[2].ext, "m4a");
        assert!(!i.file_stem.contains('/') && !i.file_stem.contains(':'));

        let drm = r#"{"title":"Film","formats":[{"format_id":"a","ext":"mp4","height":1080,"vcodec":"avc1","acodec":"none","has_drm":true}]}"#;
        assert!(parse_info(drm, "u").unwrap_err().to_string().contains("DRM"));
        let live = r#"{"title":"Canlı","is_live":true,"formats":[]}"#;
        assert!(parse_info(live, "u").is_err());
    }

    #[test]
    fn cookie_file() {
        assert_eq!(cookie_domain("www.youtube.com"), ".youtube.com");
        assert_eq!(cookie_domain("m.youtube.com"), ".youtube.com");
        assert_eq!(cookie_domain("www.bbc.co.uk"), ".bbc.co.uk");
        assert_eq!(cookie_domain("localhost"), "localhost");
        assert_eq!(cookie_domain("127.0.0.1"), "127.0.0.1");
        let t = netscape_cookies("SID=abc; __Secure-3PSID=x=y; bozuk; ", "https://www.youtube.com/watch?v=1").unwrap();
        assert!(t.starts_with("# Netscape HTTP Cookie File\n"));
        let lines: Vec<&str> = t.lines().skip(1).collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with(".youtube.com\tTRUE\t/\tTRUE\t"));
        assert!(lines[0].ends_with("\tSID\tabc"));
        assert!(lines[1].ends_with("\t__Secure-3PSID\tx=y"));
        assert!(netscape_cookies("", "https://x.com").is_none());
    }

    #[test]
    fn explains_errors() {
        assert!(explain_error("ERROR: [youtube] x: Private video. Sign in if you've been granted access").contains("gizli"));
        assert!(explain_error("ERROR: [vimeo] 1: The web client only works when logged-in. Use --cookies-from-browser").contains("giriş istiyor"));
        assert!(!explain_error("ERROR: [youtube] x: Sign in to confirm you're not a bot").contains("giriş istiyor"));
        assert!(explain_error("ERROR: [generic] Unsupported URL: https://x").contains("desteklenen"));
        assert!(explain_error("ERROR: This video is DRM protected").contains("DRM"));
    }
}
