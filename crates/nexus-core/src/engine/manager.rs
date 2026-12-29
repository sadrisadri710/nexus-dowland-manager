//! Motor yöneticisi: kuyruk zamanlayıcısı, eş zamanlılık sınırları, hız profilleri,
//! canlı ilerleme olayları ve kullanıcı komutları (başlat/duraklat/iptal...).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, Timelike, Utc};
use serde::Serialize;
use tokio::sync::{broadcast, Notify};
use tokio_util::sync::CancellationToken;

use super::job::{self, JobConfig, JobCtx, Outcome, Progress, StopReason};
use super::probe::{self, ProbeResult};
use super::ratelimit::RateLimiter;
use crate::categories::classify;
use crate::db::Database;
use crate::error::{NexusError, Result};
use crate::models::*;
use crate::settings::Settings;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveProgress {
    pub id: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    /// Bayt/sn (son ~2 sn ortalaması).
    pub speed: u64,
    pub active_connections: u32,
    /// "downloading" | "verifying" | "moving"
    pub phase: String,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum EngineEvent {
    /// Her saniye aktif indirmelerin anlık durumu.
    Progress { items: Vec<LiveProgress>, total_speed: u64 },
    /// Bir kaydın durumu değişti; arayüz listeyi tazelemeli.
    Changed { id: String, status: DownloadStatus, error: Option<String> },
    Added { id: String },
    Removed { id: String },
}

struct Active {
    cancel: CancellationToken,
    reason: Arc<AtomicU8>,
    progress: Arc<Progress>,
    limiter: Arc<RateLimiter>,
    queue_id: String,
    last: Mutex<(Instant, u64, u64)>, // (zaman, bayt, hız)
}

pub struct Engine {
    db: Database,
    data_dir: PathBuf,
    default_download_dir: PathBuf,
    settings: RwLock<Settings>,
    client: RwLock<reqwest::Client>,
    global: Arc<RateLimiter>,
    queue_limiters: Mutex<HashMap<String, Arc<RateLimiter>>>,
    active: Mutex<HashMap<String, Arc<Active>>>,
    /// Tarayıcı oturum başlıkları (çerez). Güvenlik için yalnızca bellekte.
    extra_headers: Mutex<HashMap<String, reqwest::header::HeaderMap>>,
    events: broadcast::Sender<EngineEvent>,
    wake: Notify,
    tools: Arc<super::tools::Tools>,
    /// Video sitesi bilgileri (sayfa açılınca önceden alınır). Anahtar: adres + oturum kullanıldı mı.
    site_cache: Mutex<HashMap<String, Arc<SiteSlot>>>,
}

type SiteResult = std::result::Result<(super::site::SiteInfo, Arc<String>), String>;

struct SiteSlot {
    at: std::time::Instant,
    cell: tokio::sync::OnceCell<SiteResult>,
}

fn build_client(s: &Settings) -> Result<reqwest::Client> {
    let ua = if s.connection.user_agent.trim().is_empty() {
        format!("{}/{}", crate::brand::brand().product_name.replace(' ', ""), env!("CARGO_PKG_VERSION"))
    } else {
        s.connection.user_agent.clone()
    };
    let mut b = reqwest::Client::builder()
        .user_agent(ua)
        .connect_timeout(Duration::from_secs(s.connection.timeout_secs as u64))
        .read_timeout(Duration::from_secs(s.connection.timeout_secs as u64))
        .redirect(reqwest::redirect::Policy::limited(10))
        // Range isteklerinde sıkıştırma bayt ofsetlerini bozar.
        .no_gzip()
        .no_brotli();
    match s.proxy.mode.as_str() {
        "none" => b = b.no_proxy(),
        "http" | "https" | "socks5" if !s.proxy.host.is_empty() => {
            let scheme = if s.proxy.mode == "socks5" { "socks5h" } else { s.proxy.mode.as_str() };
            let mut p = reqwest::Proxy::all(format!("{scheme}://{}:{}", s.proxy.host, s.proxy.port))
                .map_err(|e| NexusError::Other(format!("Proxy ayarı geçersiz: {e}")))?;
            if !s.proxy.username.is_empty() {
                let pass = crate::secrets::get(crate::secrets::PROXY_PASSWORD).unwrap_or_default();
                p = p.basic_auth(&s.proxy.username, &pass);
            }
            b = b.proxy(p);
        }
        _ => {} // "system": reqwest ortam değişkenlerindeki proxy'yi kullanır
    }
    b.build().map_err(|e| NexusError::Other(format!("HTTP istemcisi oluşturulamadı: {e}")))
}

/// yt-dlp için proxy adresi. Kimlik doğrulamalı proxy'de kullanıcı adı ve parola adrese eklenir;
/// `site` bu adresi komut satırına değil yalnızca alt sürecin ortam değişkenlerine koyar (görünmesin diye).
fn proxy_url(s: &Settings) -> Option<String> {
    match s.proxy.mode.as_str() {
        "none" => Some(String::new()),
        "http" | "https" | "socks5" if !s.proxy.host.is_empty() => {
            let scheme = if s.proxy.mode == "socks5" { "socks5" } else { s.proxy.mode.as_str() };
            let mut u = url::Url::parse(&format!("{scheme}://{}:{}", s.proxy.host, s.proxy.port)).ok()?;
            if !s.proxy.username.is_empty() {
                let pass = crate::secrets::get(crate::secrets::PROXY_PASSWORD).unwrap_or_default();
                u.set_username(&s.proxy.username).ok()?;
                u.set_password(Some(&pass)).ok()?;
            }
            Some(u.as_str().trim_end_matches('/').to_string())
        }
        _ => None,
    }
}

fn hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)
}

/// `now` dakika, [start, end) aralığında mı? Gece yarısını aşan aralıkları destekler.
pub fn in_window(now: u32, start: Option<u32>, end: Option<u32>) -> bool {
    match (start, end) {
        (Some(s), Some(e)) if s <= e => now >= s && now < e,
        (Some(s), Some(e)) => now >= s || now < e,
        (Some(s), None) => now >= s,
        (None, Some(e)) => now < e,
        (None, None) => true,
    }
}

impl Engine {
    pub fn new(db: Database, data_dir: PathBuf, default_download_dir: PathBuf) -> Result<Arc<Self>> {
        let settings = db.load_settings()?;
        let client = build_client(&settings)?;
        let data_dir_tools = data_dir.join("tools");
        let (tx, _) = broadcast::channel(256);
        let e = Arc::new(Self {
            db,
            data_dir,
            default_download_dir,
            global: Arc::new(RateLimiter::new(settings.speed.global_limit)),
            settings: RwLock::new(settings),
            client: RwLock::new(client),
            queue_limiters: Mutex::new(HashMap::new()),
            active: Mutex::new(HashMap::new()),
            extra_headers: Mutex::new(HashMap::new()),
            events: tx,
            wake: Notify::new(),
            tools: Arc::new(super::tools::Tools::new(data_dir_tools)),
            site_cache: Mutex::new(HashMap::new()),
        });
        e.apply_speed_profile();
        // Uygulama çökmüşse geride kalmış olabilecek oturum (çerez) dosyalarını sil.
        super::site::sweep_cookie_files(&e.temp_dir());
        // Listeden silinmiş indirmelerden kalan yarım dosyalar (eski sürümler bırakmış olabilir).
        if let Ok(list) = e.db.list_downloads() {
            let ids: std::collections::HashSet<String> = list.into_iter().map(|d| d.id).collect();
            let freed = super::job::sweep_orphan_temp(&e.temp_dir(), &ids);
            if freed > 0 {
                tracing::info!("listede olmayan indirmelerin geçici dosyaları temizlendi: {freed} bayt");
            }
        }
        Ok(e)
    }

    pub fn db(&self) -> &Database {
        &self.db
    }
    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }
    fn emit(&self, ev: EngineEvent) {
        let _ = self.events.send(ev);
    }
    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    pub fn temp_dir(&self) -> PathBuf {
        let s = self.settings.read().unwrap();
        if s.download.temp_dir.trim().is_empty() { self.data_dir.join("temp") } else { PathBuf::from(&s.download.temp_dir) }
    }
    pub fn download_root(&self) -> PathBuf {
        let s = self.settings.read().unwrap();
        if s.download.default_dir.trim().is_empty() { self.default_download_dir.clone() } else { PathBuf::from(&s.download.default_dir) }
    }

    pub fn update_settings(&self, s: &Settings) -> Result<Settings> {
        let saved = self.db.save_settings(s)?;
        *self.client.write().unwrap() = build_client(&saved)?;
        *self.settings.write().unwrap() = saved.clone();
        self.apply_speed_profile();
        self.wake.notify_one();
        Ok(saved)
    }

    /// Genel limit; alternatif profil etkin ve saat aralığındaysa alternatif limit.
    fn apply_speed_profile(&self) {
        let s = self.settings.read().unwrap();
        let now = Local::now();
        let minute = now.hour() * 60 + now.minute();
        let alt = s.speed.alt_enabled
            && (hhmm(&s.speed.alt_start).is_some() || hhmm(&s.speed.alt_end).is_some())
            && in_window(minute, hhmm(&s.speed.alt_start), hhmm(&s.speed.alt_end));
        let alt_always = s.speed.alt_enabled && s.speed.alt_start.is_empty() && s.speed.alt_end.is_empty();
        self.global.set_limit(if alt || alt_always { s.speed.alt_limit } else { s.speed.global_limit });
    }

    /// Verilen ayarlarla bir test isteği gönderir (proxy testi).
    pub async fn test_connection(s: &Settings, url: &str) -> Result<u128> {
        let client = build_client(s)?;
        let t = Instant::now();
        let r = client.head(url).send().await.map_err(probe::net_err)?;
        if r.status().is_server_error() || r.status().as_u16() == 407 {
            return Err(probe::status_err(r.status()));
        }
        Ok(t.elapsed().as_millis())
    }

    pub fn current_global_limit(&self) -> u64 {
        self.global.limit()
    }

    pub async fn probe(&self, url: &str, referrer: Option<&str>) -> Result<ProbeResult> {
        self.probe_with(url, referrer, &reqwest::header::HeaderMap::new()).await
    }

    pub async fn probe_with(&self, url: &str, referrer: Option<&str>, headers: &reqwest::header::HeaderMap) -> Result<ProbeResult> {
        if super::ftp::is_ftp(url) {
            probe::validate_url(url)?;
            let to = Duration::from_secs(self.settings().connection.timeout_secs as u64);
            return super::ftp::probe(url, to).await;
        }
        let client = self.client.read().unwrap().clone();
        probe::probe(&client, url, referrer, headers).await
    }

    /// Aktif indirmelerin anlık durumu ve toplam hız.
    pub fn live_all(&self) -> (Vec<LiveProgress>, u64) {
        let actives: Vec<(String, Arc<Active>)> = self.active.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let items: Vec<LiveProgress> = actives.iter().map(|(id, a)| self.snapshot(id, a)).collect();
        let total = items.iter().map(|i| i.speed).sum();
        (items, total)
    }

    // ---------------- komutlar ----------------

    // ---------------- video siteleri ----------------

    /// `cookies`: uzantıdan gelen tarayıcı oturumu; yalnızca kullanıcı izin verdiyse kullanılır.
    pub async fn site_info(&self, url: &str, cookies: Option<&str>) -> Result<super::site::SiteInfo> {
        self.site_info_raw(url, cookies).await.map(|(i, _)| i)
    }

    /// Bilgiyi önbellekten verir; aynı adres için süren bir istek varsa onu bekler (iki kez
    /// yt-dlp çalıştırılmaz). Hatalı sonuçlar önbellekte tutulmaz.
    async fn site_info_raw(&self, url: &str, cookies: Option<&str>) -> Result<(super::site::SiteInfo, Arc<String>)> {
        let url = probe::validate_url(url)?;
        let s = self.settings();
        if !s.video_sites.enabled {
            return Err(NexusError::Other("Video siteleri desteği Ayarlar'da kapalı.".into()));
        }
        let cookies = cookies.filter(|_| s.video_sites.use_browser_cookies).map(str::to_string);
        let key = format!("{}|{}", url.as_str(), cookies.is_some() as u8);
        let slot = {
            let mut c = self.site_cache.lock().unwrap();
            c.retain(|_, v| v.at.elapsed() < super::site::INFO_TTL);
            c.entry(key.clone()).or_insert_with(|| Arc::new(SiteSlot { at: std::time::Instant::now(), cell: tokio::sync::OnceCell::new() })).clone()
        };
        let r = slot
            .cell
            .get_or_init(|| async {
                let client = self.client.read().unwrap().clone();
                let t = self.tools.ensure(&client, &s.video_sites).await.map_err(|e| e.user_message())?;
                super::site::info_raw(&t, url.as_str(), proxy_url(&s).as_deref(), cookies.as_deref(), &self.temp_dir())
                    .await
                    .map(|(i, raw)| (i, Arc::new(raw)))
                    .map_err(|e| e.user_message())
            })
            .await
            .clone();
        if r.is_err() {
            let mut c = self.site_cache.lock().unwrap();
            if c.get(&key).is_some_and(|v| Arc::ptr_eq(v, &slot)) {
                c.remove(&key);
            }
        }
        r.map_err(NexusError::Other)
    }

    /// Oynatma listesindeki videolar (kullanıcı seçip toplu ekler).
    pub async fn playlist_info(&self, url: &str, cookies: Option<&str>) -> Result<super::site::PlaylistInfo> {
        let url = probe::validate_url(url)?;
        let s = self.settings();
        if !s.video_sites.enabled {
            return Err(NexusError::Other("Video siteleri desteği Ayarlar'da kapalı.".into()));
        }
        let client = self.client.read().unwrap().clone();
        let t = self.tools.ensure(&client, &s.video_sites).await?;
        let cookies = cookies.filter(|_| s.video_sites.use_browser_cookies);
        super::site::playlist(&t, url.as_str(), proxy_url(&s).as_deref(), cookies, &self.temp_dir()).await
    }

    /// Tarayıcıda video sayfası açılınca bilgiyi arka planda hazırlar; kullanıcı düğmeye
    /// bastığında ad ve kaliteler beklemeden gelir.
    pub fn prefetch_site(self: &Arc<Self>, url: String, cookies: Option<String>) {
        let s = self.settings();
        if !s.video_sites.enabled || !self.tools_ready_hint() {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let _ = me.site_info_raw(&url, cookies.as_deref()).await;
        });
    }

    /// Beklemeden bakar: bilgi hazırsa döndürür, değilse hazırlamaya başlar ve `None` verir.
    /// Tarayıcı köprüsü tek hatlı olduğundan uzun süren istekle köprüyü tıkamamak için.
    pub fn site_info_peek(self: &Arc<Self>, url: &str, cookies: Option<String>) -> Option<std::result::Result<super::site::SiteInfo, String>> {
        let u = match probe::validate_url(url) {
            Ok(u) => u,
            Err(e) => return Some(Err(e.user_message())),
        };
        let s = self.settings();
        if !s.video_sites.enabled {
            return Some(Err("Video siteleri desteği Ayarlar'da kapalı.".into()));
        }
        let used = cookies.is_some() && s.video_sites.use_browser_cookies;
        let key = format!("{}|{}", u.as_str(), used as u8);
        let slot = self.site_cache.lock().unwrap().get(&key).filter(|v| v.at.elapsed() < super::site::INFO_TTL).cloned();
        match slot {
            Some(sl) => {
                if let Some(r) = sl.cell.get() {
                    return Some(r.clone().map(|(i, _)| i));
                }
                None // hazırlanıyor
            }
            None => {
                if self.tools.find_ytdlp().is_none() {
                    return Some(Err("Video siteleri için araçlar henüz kurulmadı. Nexus'ta bir kez \"Diğer seçenekler\" ile açın.".into()));
                }
                let me = self.clone();
                let url = url.to_string();
                tokio::spawn(async move {
                    let _ = me.site_info_raw(&url, cookies.as_deref()).await;
                });
                None
            }
        }
    }

    /// Araçlar kurulu değilse önceden alma, kullanıcı istemeden 100 MB indirmesin.
    fn tools_ready_hint(&self) -> bool {
        self.tools.find_ytdlp().is_some()
    }

    /// Bu adres için önbellekteki (bitmiş ya da süren) bilgi hücresi. Oturum izni varsa önce
    /// oturumlu anahtar, yoksa/ bulunamazsa oturumsuz anahtar.
    fn site_slot_for(&self, url: &str) -> Option<Arc<SiteSlot>> {
        let c = self.site_cache.lock().unwrap();
        let use_cookies = self.settings().video_sites.use_browser_cookies;
        let mut keys = vec![format!("{url}|0")];
        if use_cookies {
            keys.insert(0, format!("{url}|1"));
        }
        let live: Vec<Arc<SiteSlot>> = keys.iter().filter_map(|k| c.get(k)).filter(|v| v.at.elapsed() < super::site::INFO_TTL).cloned().collect();
        // Bitmiş ve başarılı olan önce; yoksa süren.
        live.iter().find(|v| matches!(v.cell.get(), Some(Ok(_)))).cloned().or_else(|| live.into_iter().find(|v| v.cell.get().is_none()))
    }

    pub fn tool_busy(&self) -> Option<String> {
        self.tools.busy()
    }

    pub async fn tool_status(&self) -> super::tools::ToolStatus {
        self.tools.status(&self.settings().video_sites).await
    }

    pub async fn install_tools(&self) -> Result<()> {
        let client = self.client.read().unwrap().clone();
        self.tools.install_missing(&client, &self.settings().video_sites).await
    }

    pub async fn component_update_available(&self) -> Result<bool> {
        let client = self.client.read().unwrap().clone();
        self.tools.component_update_available(&client).await
    }

    pub async fn update_ytdlp(&self) -> Result<()> {
        let client = self.client.read().unwrap().clone();
        self.tools.update_ytdlp(&client).await
    }

    async fn add_site(&self, req: NewDownload, media_kind: String) -> Result<Download> {
        let audio = media_kind.ends_with(":audio");
        let stem = req
            .file_name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| probe::sanitize_filename(n))
            .unwrap_or_else(|| "video".into());
        // Uzantı indirme bitince gerçek biçime göre düzeltilir; kategori için tahmini uzantı.
        let lower = stem.to_ascii_lowercase();
        let has_media_ext = [".mp4", ".mkv", ".webm", ".m4a", ".mp3", ".opus", ".ogg"].iter().any(|e| lower.ends_with(e));
        let sub = super::site::quality_of(&media_kind).and_then(super::site::subtitle_choice).map(|(l, _)| l.to_string());
        let name = match sub {
            Some(lang) => format!("{stem}.{lang}.srt"),
            None if has_media_ext => stem,
            None => format!("{stem}.{}", if audio { "m4a" } else { "mp4" }),
        };
        let mut req = req;
        req.file_name = Some(name);
        req.media_kind = Some(media_kind);
        if !self.settings().video_sites.use_browser_cookies {
            req.cookies = None; // kullanıcı izin vermedikçe tarayıcı oturumu video sitelerine verilmez
        }
        let url = probe::validate_url(&req.url).map(|u| u.to_string()).unwrap_or_default();
        let d = self.add_resolved(req).await?;
        if let Some(slot) = self.site_slot_for(&url) {
            let work = self.temp_dir().join(format!("{}.site", d.id));
            if tokio::fs::create_dir_all(&work).await.is_ok() {
                match slot.cell.get() {
                    Some(Ok((_, raw))) => {
                        let _ = super::site::write_private(&work.join(super::site::INFO_JSON), raw).await;
                    }
                    Some(Err(_)) => {}
                    None => {
                        // Bilgi hâlâ hazırlanıyor (kullanıcı oynatıcıdan gelen listeden hızlı seçti):
                        // indirme ikinci kez çözümlemesin, bu hazırlığı beklesin.
                        let marker = work.join(super::site::INFO_WAIT);
                        let _ = tokio::fs::write(&marker, b"").await;
                        tokio::spawn(async move {
                            let r = slot.cell.get_or_init(|| async { Err("hazırlık başarısız".to_string()) }).await;
                            if let Ok((_, raw)) = r {
                                let _ = super::site::write_private(&work.join(super::site::INFO_JSON), raw).await;
                            }
                            let _ = tokio::fs::remove_file(&marker).await;
                        });
                    }
                }
            }
        }
        Ok(d)
    }

    pub async fn add(&self, req: NewDownload) -> Result<Download> {
        if let Some(k) = req.media_kind.as_deref().filter(|k| *k == "site" || k.starts_with(super::site::KIND_PREFIX)) {
            // Kalite belirtilmemişse ("site") kullanıcının varsayılan kalitesi.
            let q = if k == "site" { self.settings().video_sites.default_quality } else { super::site::quality_of(k).unwrap_or("best").to_string() };
            let kind = super::site::kind_for(&q);
            return self.add_site(req.clone(), kind).await;
        }
        self.add_resolved(req).await
    }

    async fn add_resolved(&self, req: NewDownload) -> Result<Download> {
        let url = probe::validate_url(&req.url)?;
        let headers = probe::browser_headers(req.cookies.as_deref(), req.user_agent.as_deref());
        let path = url.path().to_ascii_lowercase();
        let media_kind = match req.media_kind.as_deref() {
            Some(k) if k.starts_with(super::site::KIND_PREFIX) => k,
            Some("hls") => "hls",
            Some("dash") => "dash",
            _ if path.ends_with(".m3u8") => "hls",
            _ if path.ends_with(".mpd") => "dash",
            _ => "file",
        }
        .to_string();
        let info = if media_kind == "file" { self.probe_with(url.as_str(), req.referrer.as_deref(), &headers).await.ok() } else { None };
        let settings = self.settings();
        let cats = self.db.list_categories()?;
        let name = req
            .file_name
            .filter(|n| !n.trim().is_empty())
            .map(|n| probe::sanitize_filename(&n))
            .or_else(|| info.as_ref().map(|i| i.file_name.clone()))
            .or_else(|| probe::filename_from_url(&url).map(|n| probe::sanitize_filename(&n)))
            .unwrap_or_else(|| "indirme".into());
        // Akış listesi adı (.m3u8/.mpd) yerine çıktı biçimi: kategori "Video" olsun.
        let name = match (media_kind.as_str(), name.rsplit_once('.')) {
            ("hls" | "dash", Some((stem, ext))) if ext.eq_ignore_ascii_case("m3u8") || ext.eq_ignore_ascii_case("mpd") => format!("{stem}.mp4"),
            _ => name,
        };
        // Altyazı videonun yanına (Video klasörüne) iner ki oynatıcı kendiliğinden bulsun.
        let is_sub = super::site::quality_of(&media_kind).and_then(super::site::subtitle_choice).is_some();
        let category = if is_sub && cats.iter().any(|c| c.id == "video") { "video".to_string() } else { classify(&name, &cats) };
        let save_dir = match req.save_dir.filter(|d| !d.trim().is_empty()) {
            Some(d) => d,
            None => {
                let mut root = self.download_root();
                if settings.download.use_category_folders {
                    if let Some(c) = cats.iter().find(|c| c.id == category) {
                        root = root.join(&c.folder);
                    }
                }
                root.display().to_string()
            }
        };
        let connections = req.connections.filter(|c| crate::settings::ALLOWED_CONNECTIONS.contains(c)).unwrap_or(settings.connection.default_connections);
        let now = Utc::now();
        let d = Download {
            id: uuid::Uuid::new_v4().to_string(),
            url: url.to_string(),
            final_url: info.as_ref().map(|i| i.final_url.clone()),
            file_name: name,
            save_dir,
            category,
            mime_type: info.as_ref().and_then(|i| i.mime_type.clone()),
            total_size: info.as_ref().and_then(|i| i.total_size),
            downloaded: 0,
            status: if req.start_paused { DownloadStatus::Paused } else { DownloadStatus::Queued },
            resumable: info.as_ref().is_some_and(|i| i.resumable),
            connections,
            queue_id: Some(req.queue_id.unwrap_or_else(|| "main".into())),
            priority: 0,
            speed_limit: 0,
            etag: info.as_ref().and_then(|i| i.etag.clone()),
            last_modified: info.as_ref().and_then(|i| i.last_modified.clone()),
            referrer: req.referrer,
            expected_sha256: req.expected_sha256.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()),
            sha256: None,
            error: None,
            retry_count: 0,
            source: req.source,
            media_kind,
            created_at: now,
            updated_at: now,
            completed_at: None,
        };
        self.db.insert_download(&d)?;
        if !headers.is_empty() {
            self.extra_headers.lock().unwrap().insert(d.id.clone(), headers);
        }
        self.db.add_history(&d.id, "added", Some(&d.url), 0)?;
        self.emit(EngineEvent::Added { id: d.id.clone() });
        self.wake.notify_one();
        Ok(d)
    }

    fn stop_active(&self, id: &str, reason: StopReason) -> bool {
        if let Some(a) = self.active.lock().unwrap().get(id) {
            a.reason.store(reason as u8, Ordering::Release);
            a.cancel.cancel();
            true
        } else {
            false
        }
    }

    /// Kuyruğa al (başlat / devam ettir).
    pub fn start(&self, id: &str) -> Result<()> {
        let d = self.db.get_download(id)?;
        if d.status == DownloadStatus::Completed || self.active.lock().unwrap().contains_key(id) {
            return Ok(());
        }
        self.db.set_status(id, DownloadStatus::Queued, None)?;
        self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Queued, error: None });
        self.wake.notify_one();
        Ok(())
    }

    pub fn pause(&self, id: &str) -> Result<()> {
        if !self.stop_active(id, StopReason::Pause) {
            let d = self.db.get_download(id)?;
            if matches!(d.status, DownloadStatus::Queued | DownloadStatus::Scheduled | DownloadStatus::Retrying) {
                self.db.set_status(id, DownloadStatus::Paused, None)?;
                self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Paused, error: None });
            }
        }
        Ok(())
    }

    pub async fn cancel(&self, id: &str) -> Result<()> {
        if !self.stop_active(id, StopReason::Cancel) {
            self.finish_cancel(id).await?;
        }
        Ok(())
    }

    async fn finish_cancel(&self, id: &str) -> Result<()> {
        let _ = tokio::fs::remove_file(job::part_path(&self.temp_dir(), id)).await;
        let _ = tokio::fs::remove_dir_all(self.temp_dir().join(format!("{id}.hls"))).await;
        let _ = tokio::fs::remove_dir_all(self.temp_dir().join(format!("{id}.dash"))).await;
        let _ = tokio::fs::remove_dir_all(self.temp_dir().join(format!("{id}.site"))).await;
        self.db.replace_segments(id, &[])?;
        let mut d = self.db.get_download(id)?;
        d.downloaded = 0;
        d.status = DownloadStatus::Cancelled;
        self.db.update_download(&d)?;
        self.db.add_history(id, "cancelled", None, 0)?;
        let _ = self.db.log_finished(id);
        self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Cancelled, error: None });
        Ok(())
    }

    /// Baştan indir.
    pub async fn restart(&self, id: &str) -> Result<()> {
        if self.stop_active(id, StopReason::Cancel) {
            // Görevin kapanmasını bekle.
            for _ in 0..100 {
                if !self.active.lock().unwrap().contains_key(id) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        let _ = tokio::fs::remove_file(job::part_path(&self.temp_dir(), id)).await;
        let _ = tokio::fs::remove_dir_all(self.temp_dir().join(format!("{id}.hls"))).await;
        let _ = tokio::fs::remove_dir_all(self.temp_dir().join(format!("{id}.dash"))).await;
        let _ = tokio::fs::remove_dir_all(self.temp_dir().join(format!("{id}.site"))).await;
        self.db.replace_segments(id, &[])?;
        let mut d = self.db.get_download(id)?;
        d.downloaded = 0;
        d.retry_count = 0;
        d.error = None;
        d.sha256 = None;
        d.completed_at = None;
        d.status = DownloadStatus::Queued;
        self.db.update_download(&d)?;
        self.db.add_history(id, "restarted", None, 0)?;
        self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Queued, error: None });
        self.wake.notify_one();
        Ok(())
    }

    /// Kaydı siler; `delete_file` ise tamamlanmış dosyayı da siler.
    pub async fn remove(&self, id: &str, delete_file: bool) -> Result<()> {
        let d = self.db.get_download(id)?;
        if self.stop_active(id, StopReason::Cancel) {
            for _ in 0..100 {
                if !self.active.lock().unwrap().contains_key(id) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        // Yarım indirmenin tüm geçici dosyaları (her indirme türü için) silinir; yer tutmasın.
        let td = self.temp_dir();
        let _ = tokio::fs::remove_file(job::part_path(&td, id)).await;
        let _ = tokio::fs::remove_file(td.join(format!("{id}.joined"))).await;
        for ext in ["site", "hls", "dash"] {
            let _ = tokio::fs::remove_dir_all(td.join(format!("{id}.{ext}"))).await;
        }
        if delete_file && d.status == DownloadStatus::Completed {
            // Geri Dönüşüm Kutusu'na gönderilir (yanlışlıkla silme geri alınabilsin). Olmazsa dosya silinmez,
            // kayıt listede kalır ve kullanıcıya söylenir.
            let path = PathBuf::from(&d.save_dir).join(&d.file_name);
            if path.exists() {
                let p2 = path.clone();
                let r = tokio::task::spawn_blocking(move || trash::delete(&p2)).await;
                match r {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        // Ham sistem iletisi yerine anlaşılır neden (ayrıntı günlüğe).
                        tracing::warn!("çöpe taşıma başarısız: {e}");
                        let raw = e.to_string();
                        let why = if raw.contains("-2144927705") || raw.contains("80270027") || raw.contains("32)") || raw.to_ascii_lowercase().contains("used by another process") {
                            "Dosya başka bir programda açık; kapatıp yeniden deneyin."
                        } else {
                            "Dosya Geri Dönüşüm Kutusu'na taşınamadı."
                        };
                        return Err(NexusError::Other(format!("{why} Dosya ve kayıt yerinde bırakıldı.")));
                    }
                    Err(e) => return Err(NexusError::Other(format!("Dosya Geri Dönüşüm Kutusu'na taşınamadı ({e})."))),
                }
            }
        }
        self.db.delete_download(id)?;
        self.extra_headers.lock().unwrap().remove(id);
        self.emit(EngineEvent::Removed { id: id.into() });
        Ok(())
    }

    pub fn set_download_limit(&self, id: &str, bytes_per_sec: u64) -> Result<()> {
        self.db.set_speed_limit(id, bytes_per_sec)?;
        if let Some(a) = self.active.lock().unwrap().get(id) {
            a.limiter.set_limit(bytes_per_sec);
        }
        Ok(())
    }

    pub fn live(&self, id: &str) -> Option<LiveProgress> {
        let a = self.active.lock().unwrap().get(id)?.clone();
        Some(self.snapshot(id, &a))
    }

    fn snapshot(&self, id: &str, a: &Active) -> LiveProgress {
        let downloaded = a.progress.downloaded();
        let total = a.progress.total.load(Ordering::Acquire);
        let segments = a.progress.rows(id);
        let mut last = a.last.lock().unwrap();
        let now = Instant::now();
        let dt = now.duration_since(last.0).as_secs_f64();
        if dt >= 0.9 {
            let inst = (downloaded.saturating_sub(last.1)) as f64 / dt;
            // Üstel yumuşatma: hız göstergesi zıplamasın.
            let smoothed = if last.2 == 0 || inst == 0.0 { inst } else { 0.5 * inst + 0.5 * last.2 as f64 };
            *last = (now, downloaded, smoothed as u64);
        }
        LiveProgress {
            id: id.into(),
            downloaded,
            total: (total > 0).then_some(total),
            speed: last.2,
            active_connections: segments.iter().filter(|s| s.status == "active").count() as u32,
            phase: match a.progress.phase.load(Ordering::Acquire) { 1 => "verifying", 2 => "moving", _ => "downloading" }.into(),
            segments,
        }
    }

    // ---------------- zamanlayıcı ----------------

    /// Arka plan döngüleri. Uygulama açılışında bir kez çağrılır.
    pub fn spawn_background(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                me.schedule_tick().await;
                tokio::select! {
                    _ = me.wake.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
        });
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let actives: Vec<(String, Arc<Active>)> = me.active.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                if actives.is_empty() {
                    continue;
                }
                let items: Vec<LiveProgress> = actives.iter().map(|(id, a)| me.snapshot(id, a)).collect();
                let total_speed = items.iter().map(|i| i.speed).sum();
                me.emit(EngineEvent::Progress { items, total_speed });
            }
        });
    }

    /// Zamanlanmış görevleri çalıştırır.
    fn run_schedules(&self) {
        let Ok(list) = self.db.list_schedules() else { return };
        let now = Local::now();
        for s in list.into_iter().filter(|s| s.enabled) {
            if !schedule_due(&s, now) {
                continue;
            }
            let _ = self.db.mark_schedule_run(s.id);
            let target = s.target_id.clone().unwrap_or_default();
            let all = self.db.list_downloads().unwrap_or_default();
            match s.action.as_str() {
                "start_queue" => {
                    for d in all.iter().filter(|d| d.queue_id.as_deref() == Some(&target)) {
                        if matches!(d.status, DownloadStatus::Paused | DownloadStatus::Scheduled | DownloadStatus::Failed) {
                            let _ = self.start(&d.id);
                        }
                    }
                }
                "stop_queue" => {
                    for d in all.iter().filter(|d| d.queue_id.as_deref() == Some(&target)) {
                        let _ = self.pause(&d.id);
                    }
                }
                "start_download" => {
                    let _ = self.start(&target);
                }
                "pause_all" => {
                    for d in &all {
                        let _ = self.pause(&d.id);
                    }
                }
                _ => {}
            }
            tracing::info!("zamanlanmış görev çalıştı: {} {}", s.action, target);
        }
    }

    async fn schedule_tick(self: &Arc<Self>) {
        self.apply_speed_profile();
        self.run_schedules();
        let Ok(queues) = self.db.list_queues() else { return };
        let Ok(all) = self.db.list_downloads() else { return };
        let now = Local::now();
        let minute = now.hour() * 60 + now.minute();
        let weekday = now.weekday().number_from_monday() as u8;
        let queue_open = |q: &Queue| {
            q.enabled
                && (q.days.is_empty() || q.days.contains(&weekday))
                && in_window(minute, q.start_time.as_deref().and_then(hhmm), q.stop_time.as_deref().and_then(hhmm))
        };
        // Çalışma saati biten kuyrukların aktif indirmelerini duraklat (otomatik durdurma).
        let closed: Vec<String> = queues.iter().filter(|q| !queue_open(q)).map(|q| q.id.clone()).collect();
        let to_pause: Vec<String> = self.active.lock().unwrap().iter().filter(|(_, a)| closed.contains(&a.queue_id)).map(|(k, _)| k.clone()).collect();
        for id in to_pause {
            // Kuyrukta beklesin: saat gelince otomatik devam etsin.
            if let Some(a) = self.active.lock().unwrap().get(&id) {
                a.reason.store(StopReason::Pause as u8, Ordering::Release);
                a.cancel.cancel();
            }
            let _ = self.db.add_history(&id, "queue_window_closed", None, 0);
            let id2 = id.clone();
            let me = self.clone();
            tokio::spawn(async move {
                for _ in 0..100 {
                    if !me.active.lock().unwrap().contains_key(&id2) { break; }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                let _ = me.db.set_status(&id2, DownloadStatus::Queued, None);
                me.emit(EngineEvent::Changed { id: id2, status: DownloadStatus::Queued, error: None });
            });
        }

        let max_global = self.settings.read().unwrap().connection.max_concurrent_downloads as usize;
        let mut candidates: Vec<&Download> = all.iter().filter(|d| d.status == DownloadStatus::Queued).collect();
        candidates.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.created_at.cmp(&b.created_at)));
        for d in candidates {
            let (running_total, running_in_q) = {
                let act = self.active.lock().unwrap();
                let qid = d.queue_id.clone().unwrap_or_else(|| "main".into());
                (act.len(), act.values().filter(|a| a.queue_id == qid).count())
            };
            if running_total >= max_global {
                break;
            }
            let qid = d.queue_id.clone().unwrap_or_else(|| "main".into());
            let q = queues.iter().find(|q| q.id == qid);
            if let Some(q) = q {
                if !queue_open(q) || running_in_q >= q.max_concurrent as usize {
                    continue;
                }
            }
            self.launch(d.clone(), q.map(|q| q.speed_limit).unwrap_or(0));
        }
    }

    fn queue_limiter(&self, qid: &str, limit: u64) -> Arc<RateLimiter> {
        let mut m = self.queue_limiters.lock().unwrap();
        let l = m.entry(qid.into()).or_insert_with(|| Arc::new(RateLimiter::new(limit))).clone();
        l.set_limit(limit);
        l
    }

    fn launch(self: &Arc<Self>, d: Download, queue_limit: u64) {
        let qid = d.queue_id.clone().unwrap_or_else(|| "main".into());
        let active = Arc::new(Active {
            cancel: CancellationToken::new(),
            reason: Arc::new(AtomicU8::new(0)),
            progress: Arc::new(Progress::default()),
            limiter: Arc::new(RateLimiter::new(d.speed_limit)),
            queue_id: qid.clone(),
            last: Mutex::new((Instant::now(), d.downloaded, 0)),
        });
        {
            let mut act = self.active.lock().unwrap();
            if act.contains_key(&d.id) {
                return;
            }
            act.insert(d.id.clone(), active.clone());
        }
        let s = self.settings();
        let notify = {
            let events = self.events.clone();
            let id = d.id.clone();
            Arc::new(move || {
                let _ = events.send(EngineEvent::Changed { id: id.clone(), status: DownloadStatus::Downloading, error: None });
            })
        };
        let ctx = Arc::new(JobCtx {
            on_started: notify,
            tools: self.tools.clone(),
            video: s.video_sites.clone(),
            proxy_url: proxy_url(&s),
            client: self.client.read().unwrap().clone(),
            headers: with_page_headers(self.extra_headers.lock().unwrap().get(&d.id).cloned().unwrap_or_default(), d.referrer.as_deref(), matches!(d.media_kind.as_str(), "hls" | "dash")),
            db: self.db.clone(),
            limiters: vec![self.global.clone(), self.queue_limiter(&qid, queue_limit), active.limiter.clone()],
            cancel: active.cancel.clone(),
            reason: active.reason.clone(),
            progress: active.progress.clone(),
            cfg: JobConfig {
                temp_dir: self.temp_dir(),
                max_retries: if s.download.auto_retry { s.connection.max_retries } else { 0 },
                retry_delay: Duration::from_secs(s.connection.retry_delay_secs as u64),
                timeout: Duration::from_secs(s.connection.timeout_secs as u64),
                segmented: s.download.segmented,
                verify_sha256: s.download.verify_sha256,
                overwrite_policy: s.download.overwrite_policy.clone(),
            },
        });
        let _ = self.db.set_status(&d.id, DownloadStatus::Probing, None);
        self.emit(EngineEvent::Changed { id: d.id.clone(), status: DownloadStatus::Downloading, error: None });
        let me = self.clone();
        let id = d.id.clone();
        tokio::spawn(async move {
            let res = job::run(ctx, id.clone()).await;
            me.active.lock().unwrap().remove(&id);
            me.on_finished(&id, res).await;
            me.wake.notify_one();
        });
    }

    async fn on_finished(&self, id: &str, res: Result<Outcome>) {
        match res {
            Ok(Outcome::Completed(_)) => {
                self.extra_headers.lock().unwrap().remove(id);
                let _ = self.db.log_finished(id);
                self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Completed, error: None });
            }
            Ok(Outcome::Stopped(StopReason::Cancel)) => {
                let _ = self.finish_cancel(id).await;
            }
            Ok(Outcome::Stopped(_)) => {
                // Kuyruk penceresi kapandıysa durum zaten 'queued' yapılacak.
                let _ = self.db.set_status(id, DownloadStatus::Paused, None);
                let _ = self.db.add_history(id, "paused", None, 0);
                self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Paused, error: None });
            }
            Err(NexusError::RemoteChanged) => {
                let _ = self.db.log_error(Some(id), "REMOTE_CHANGED", "Sunucudaki dosya değişti; baştan indiriliyor.");
                let _ = self.db.replace_segments(id, &[]);
                let _ = tokio::fs::remove_file(job::part_path(&self.temp_dir(), id)).await;
                if let Ok(mut d) = self.db.get_download(id) {
                    d.downloaded = 0;
                    d.status = DownloadStatus::Queued;
                    d.etag = None;
                    d.total_size = None;
                    let _ = self.db.update_download(&d);
                }
                self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Queued, error: None });
            }
            Err(e) => {
                let msg = e.user_message();
                let _ = self.db.log_error(Some(id), &e.code(), &msg);
                let _ = self.db.set_status(id, DownloadStatus::Failed, Some(&msg));
                let _ = self.db.add_history(id, "failed", Some(&msg), 0);
                let _ = self.db.log_finished(id);
                self.emit(EngineEvent::Changed { id: id.into(), status: DownloadStatus::Failed, error: Some(msg) });
            }
        }
    }
}

/// Tek seferlik ("2026-12-16T02:00") veya tekrarlı ("02:00" + günler) zamanlama vadesi geldi mi?
pub fn schedule_due(s: &Schedule, now: chrono::DateTime<Local>) -> bool {
    if s.at.contains('T') {
        let Ok(at) = chrono::NaiveDateTime::parse_from_str(&s.at, "%Y-%m-%dT%H:%M") else { return false };
        return s.last_run.is_none() && now.naive_local() >= at;
    }
    let Some(m) = hhmm(&s.at) else { return false };
    let today = now.weekday().number_from_monday() as u8;
    if !s.days.is_empty() && !s.days.contains(&today) {
        return false;
    }
    let minute = now.hour() * 60 + now.minute();
    // Hedef dakikadan sonraki 5 dakika içinde ve bugün henüz çalışmadıysa.
    if minute < m || minute > m + 5 {
        return false;
    }
    match s.last_run {
        Some(lr) => lr.with_timezone(&Local).date_naive() != now.date_naive(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn sched(at: &str, days: Vec<u8>) -> Schedule {
        Schedule { id: 1, action: "start_queue".into(), target_id: None, at: at.into(), days, enabled: true, last_run: None }
    }
    #[test]
    fn schedules() {
        let mon_0200 = Local.with_ymd_and_hms(2026, 12, 14, 2, 1, 0).unwrap(); // Pazartesi
        assert!(schedule_due(&sched("02:00", vec![]), mon_0200));
        assert!(schedule_due(&sched("02:00", vec![1]), mon_0200));
        assert!(!schedule_due(&sched("02:00", vec![2]), mon_0200));
        assert!(!schedule_due(&sched("03:00", vec![]), mon_0200));
        let mut s = sched("02:00", vec![]);
        s.last_run = Some(mon_0200.with_timezone(&Utc));
        assert!(!schedule_due(&s, mon_0200), "aynı gün ikinci kez çalışmamalı");
        assert!(schedule_due(&sched("2026-12-14T01:30", vec![]), mon_0200));
        assert!(!schedule_due(&sched("2026-12-14T03:30", vec![]), mon_0200));
    }
    #[test]
    fn windows() {
        assert!(in_window(600, Some(540), Some(1020)));
        assert!(!in_window(1100, Some(540), Some(1020)));
        // 23:00 - 07:00 gece
        assert!(in_window(1400, Some(1380), Some(420)));
        assert!(in_window(100, Some(1380), Some(420)));
        assert!(!in_window(600, Some(1380), Some(420)));
        assert!(in_window(5, None, None));
    }
}

/// Akış (HLS/DASH) parçaları da sayfanın Referer ve Origin başlıklarıyla istenir; birçok site
/// bunlar olmadan 403/404 döndürür (tarayıcı ve IDM de gönderir). Yeniden başlatmadan sonra da
/// kayıtlı sayfa adresinden üretilir.
fn with_page_headers(mut h: reqwest::header::HeaderMap, referrer: Option<&str>, stream: bool) -> reqwest::header::HeaderMap {
    use reqwest::header::{HeaderValue, ORIGIN, REFERER};
    if let Some(r) = referrer.and_then(|r| url::Url::parse(r).ok()).filter(|u| matches!(u.scheme(), "http" | "https")) {
        if !h.contains_key(REFERER) {
            if let Ok(v) = HeaderValue::from_str(r.as_str()) { h.insert(REFERER, v); }
        }
        if stream && !h.contains_key(ORIGIN) {
            if let Ok(v) = HeaderValue::from_str(&r.origin().ascii_serialization()) { h.insert(ORIGIN, v); }
        }
    }
    h
}
