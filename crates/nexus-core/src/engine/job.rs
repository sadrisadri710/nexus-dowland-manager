//! Tek bir indirmenin yürütülmesi: parça planı, paralel bağlantılar, dinamik
//! parça bölme, yeniden deneme, kontrol noktası ve tamamlama.

use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header;
use reqwest::{Client, StatusCode};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use super::probe::{net_err, probe, status_err};
use super::ratelimit::RateLimiter;
use crate::db::Database;
use crate::error::{NexusError, Result};
use crate::models::{Download, DownloadStatus, Segment};

/// Bir parçanın bu boyuttan küçük bölünmesine izin verilmez.
pub const MIN_SPLIT: u64 = 1024 * 1024;
const UNKNOWN_END: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StopReason {
    None = 0,
    Pause = 1,
    Cancel = 2,
}

/// Parçanın canlı durumu. `end` dinamik bölmede küçülebilir.
#[derive(Debug)]
pub struct SegState {
    pub idx: u32,
    pub start: u64,
    pub end: AtomicU64,
    pub downloaded: AtomicU64,
    pub done: AtomicBool,
    pub active: AtomicBool,
    pub retries: AtomicU64,
}

impl SegState {
    /// Sonu bilinmeyen, etkin tek parça (dış araçla yapılan indirmeler için).
    pub(crate) fn new_open(idx: u32, downloaded: u64) -> Self {
        let s = Self::new(idx, 0, None, downloaded, false);
        s.active.store(true, Ordering::Release);
        s
    }
    fn new(idx: u32, start: u64, end: Option<u64>, downloaded: u64, done: bool) -> Self {
        Self {
            idx,
            start,
            end: AtomicU64::new(end.unwrap_or(UNKNOWN_END)),
            downloaded: AtomicU64::new(downloaded),
            done: AtomicBool::new(done),
            active: AtomicBool::new(false),
            retries: AtomicU64::new(0),
        }
    }
    pub fn end(&self) -> Option<u64> {
        let e = self.end.load(Ordering::Acquire);
        (e != UNKNOWN_END).then_some(e)
    }
    pub fn pos(&self) -> u64 {
        self.start + self.downloaded.load(Ordering::Acquire)
    }
    pub fn remaining(&self) -> Option<u64> {
        self.end().map(|e| (e + 1).saturating_sub(self.pos()))
    }
    pub fn new_public(idx: u32, start: u64, end: Option<u64>, downloaded: u64, done: bool) -> Self {
        Self::new(idx, start, end, downloaded, done)
    }
    fn to_row(&self, id: &str) -> Segment {
        Segment {
            download_id: id.into(),
            idx: self.idx,
            start: self.start,
            end: self.end(),
            downloaded: self.downloaded.load(Ordering::Acquire),
            status: if self.done.load(Ordering::Acquire) { "done" } else if self.active.load(Ordering::Acquire) { "active" } else { "pending" }.into(),
        }
    }
}

/// Motor ve arayüz tarafından okunan canlı ilerleme.
#[derive(Debug, Default)]
pub struct Progress {
    pub segments: Mutex<Vec<Arc<SegState>>>,
    pub total: AtomicU64, // 0 = bilinmiyor
    /// 0 = indiriliyor, 1 = doğrulanıyor (SHA-256), 2 = taşınıyor
    pub phase: AtomicU8,
    /// Sunucu sınırlaması (429/503) sonrası izin verilen en çok bağlantı; 0 = sınır yok.
    pub conn_cap: AtomicU32,
    /// Bu ana kadar (UNIX ms) yeni bağlantı açma: sunucunun Retry-After isteği.
    pub throttle_until: AtomicU64,
}

impl Progress {
    fn active_workers(&self) -> usize {
        self.segments.lock().unwrap().iter().filter(|s| s.active.load(Ordering::Acquire)).count()
    }
    fn throttle_wait(&self) -> Duration {
        let until = self.throttle_until.load(Ordering::Acquire);
        Duration::from_millis(until.saturating_sub(now_ms()))
    }

    pub fn downloaded(&self) -> u64 {
        self.segments.lock().unwrap().iter().map(|s| s.downloaded.load(Ordering::Acquire)).sum()
    }
    pub fn rows(&self, id: &str) -> Vec<Segment> {
        self.segments.lock().unwrap().iter().map(|s| s.to_row(id)).collect()
    }
}

pub struct JobConfig {
    pub temp_dir: PathBuf,
    pub max_retries: u32,
    pub retry_delay: Duration,
    /// Bağlantı / okuma zaman aşımı (FTP için; HTTP istemcisi kendi ayarını taşır).
    pub timeout: Duration,
    pub segmented: bool,
    pub verify_sha256: bool,
    pub overwrite_policy: String,
}

pub struct JobCtx {
    pub client: Client,
    /// Çerez / User-Agent gibi tarayıcıdan gelen ek başlıklar.
    pub headers: reqwest::header::HeaderMap,
    pub db: Database,
    pub limiters: Vec<Arc<RateLimiter>>,
    pub cancel: CancellationToken,
    pub reason: Arc<AtomicU8>,
    pub progress: Arc<Progress>,
    pub cfg: JobConfig,
    /// Bilgi alma bitip indirme başladığında arayüze haber verir.
    pub on_started: Arc<dyn Fn() + Send + Sync>,
    /// Video siteleri (yt-dlp) için araçlar ve ayarlar.
    pub tools: Arc<super::tools::Tools>,
    pub video: crate::settings::VideoSiteSettings,
    /// yt-dlp'ye verilecek proxy adresi (parolasız).
    pub proxy_url: Option<String>,
}

impl JobCtx {
    /// Hız sınırı beklemesi. Duraklatma/iptal beklemeyi hemen keser (false döner);
    /// aksi hâlde düşük sınırlarda duraklatma saniyelerce gecikirdi.
    pub async fn throttle(&self, n: usize) -> bool {
        tokio::select! {
            _ = self.cancel.cancelled() => false,
            _ = async { for l in &self.limiters { l.acquire(n).await; } } => true,
        }
    }
}

pub enum Outcome {
    Completed(Download),
    Stopped(StopReason),
}

/// Listeden silinmiş (veritabanında olmayan) indirmelerin geçici dosya/klasörlerini siler; yer tutmasın.
/// Yalnız adı Nexus'un verdiği kimlikle (UUID) başlayanlara dokunur; listede duran (duraklatılmış,
/// bekleyen) indirmelerinkiler korunur. Silinen bayt sayısını döndürür.
pub fn sweep_orphan_temp(temp_dir: &Path, known_ids: &std::collections::HashSet<String>) -> u64 {
    let Ok(rd) = std::fs::read_dir(temp_dir) else { return 0 };
    let mut freed = 0u64;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // Yalnız Nexus'un kendi geçici adları: <uuid>.part / .joined (dosya), <uuid>.site / .hls / .dash (klasör).
        // Geçici klasör kullanıcının başka dosyalarını da içerebilir; başka hiçbir şeye dokunulmaz.
        let Some((stem, ext)) = name.split_once('.') else { continue };
        if stem.len() != 36 || uuid::Uuid::parse_str(stem).is_err() || known_ids.contains(stem) {
            continue;
        }
        let p = e.path();
        let ok = match ext {
            "part" | "joined" => p.is_file(),
            "site" | "hls" | "dash" => p.is_dir(),
            _ => false,
        };
        if !ok {
            continue;
        }
        if p.is_dir() {
            freed += dir_size(&p);
            let _ = std::fs::remove_dir_all(&p);
        } else {
            freed += e.metadata().map(|m| m.len()).unwrap_or(0);
            let _ = std::fs::remove_file(&p);
        }
    }
    freed
}

fn dir_size(p: &Path) -> u64 {
    std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| {
        let q = e.path();
        if q.is_dir() { dir_size(&q) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }
    }).sum()).unwrap_or(0)
}

pub fn part_path(temp_dir: &Path, id: &str) -> PathBuf {
    temp_dir.join(format!("{id}.part"))
}

/// Eşit parçalara böler. Boyut bilinmiyorsa veya Range yoksa tek parça.
pub fn plan_segments(total: Option<u64>, resumable: bool, connections: u32, segmented: bool) -> Vec<(u64, Option<u64>)> {
    match total {
        Some(0) => vec![],
        Some(t) if resumable && segmented => {
            let n = (connections.max(1) as u64).min((t / MIN_SPLIT).max(1));
            let size = t / n;
            (0..n).map(|i| {
                let s = i * size;
                let e = if i == n - 1 { t - 1 } else { s + size - 1 };
                (s, Some(e))
            }).collect()
        }
        Some(t) => vec![(0, Some(t - 1))],
        None => vec![(0, None)],
    }
}

fn stopped(ctx: &JobCtx) -> Option<StopReason> {
    if ctx.cancel.is_cancelled() {
        Some(match ctx.reason.load(Ordering::Acquire) {
            2 => StopReason::Cancel,
            _ => StopReason::Pause,
        })
    } else {
        None
    }
}

pub async fn run(ctx: Arc<JobCtx>, id: String) -> Result<Outcome> {
    match ctx.db.get_download(&id)?.media_kind.as_str() {
        "hls" => {
            tokio::fs::create_dir_all(&ctx.cfg.temp_dir).await?;
            return super::hls::run(ctx, id).await;
        }
        "dash" => {
            tokio::fs::create_dir_all(&ctx.cfg.temp_dir).await?;
            return super::dash::run(ctx, id).await;
        }
        k if super::site::quality_of(k).is_some() => {
            if !ctx.video.enabled {
                return Err(NexusError::Other("Video siteleri desteği Ayarlar'da kapalı.".into()));
            }
            let tools = ctx.tools.ensure(&ctx.client, &ctx.video).await?;
            let proxy = ctx.proxy_url.clone();
            return super::site::run(ctx, id, tools, proxy).await;
        }
        _ => {}
    }
    let mut d = ctx.db.get_download(&id)?;
    tokio::fs::create_dir_all(&ctx.cfg.temp_dir).await?;
    let part = part_path(&ctx.cfg.temp_dir, &id);

    // 1) Bilgi al. Sunucu dosyayı değiştirdiyse baştan başla.
    ctx.db.set_status(&id, DownloadStatus::Probing, None)?;
    let p = if super::ftp::is_ftp(&d.url) {
        super::ftp::probe(&d.url, ctx.cfg.timeout).await?
    } else {
        probe(&ctx.client, &d.url, d.referrer.as_deref(), &ctx.headers).await?
    };
    let mut segs = ctx.db.get_segments(&id)?;
    let part_ok = tokio::fs::metadata(&part).await.is_ok();
    let changed = (d.etag.is_some() && p.etag.is_some() && d.etag != p.etag)
        || (d.total_size.is_some() && p.total_size.is_some() && d.total_size != p.total_size);
    if !segs.is_empty() && (changed || !part_ok || !p.resumable) {
        if changed {
            ctx.db.add_history(&id, "remote_changed", Some("Sunucudaki dosya değişti, baştan başlatılıyor"), 0)?;
        }
        segs.clear();
        let _ = tokio::fs::remove_file(&part).await;
    }
    d.final_url = Some(p.final_url.clone());
    d.total_size = p.total_size;
    d.resumable = p.resumable;
    d.mime_type = p.mime_type.clone();
    d.etag = p.etag.clone();
    d.last_modified = p.last_modified.clone();
    d.status = DownloadStatus::Downloading;
    d.error = None;

    // 2) Disk alanı.
    if let Some(total) = d.total_size {
        let already: u64 = segs.iter().map(|s| s.downloaded).sum();
        let need = total.saturating_sub(already);
        if let Ok(avail) = fs2::available_space(&ctx.cfg.temp_dir) {
            if avail < need + 16 * 1024 * 1024 {
                return Err(NexusError::DiskFull { needed: need, available: avail });
            }
        }
    }

    // 3) Parça planı.
    if segs.is_empty() {
        segs = plan_segments(d.total_size, d.resumable, d.connections, ctx.cfg.segmented)
            .into_iter()
            .enumerate()
            .map(|(i, (s, e))| Segment { download_id: id.clone(), idx: i as u32, start: s, end: e, downloaded: 0, status: "pending".into() })
            .collect();
        ctx.db.replace_segments(&id, &segs)?;
        let f = tokio::fs::OpenOptions::new().create(true).write(true).truncate(true).open(&part).await?;
        if let Some(t) = d.total_size {
            f.set_len(t).await?; // önceden yer ayır: parçalı yazımda parçalanmayı azaltır
        }
        ctx.db.add_history(&id, "started", Some(&format!("{} bağlantı", segs.len())), 0)?;
    } else {
        ctx.db.add_history(&id, "resumed", Some(&format!("{} bayt indirilmişti", segs.iter().map(|s| s.downloaded).sum::<u64>())), 0)?;
    }
    ctx.db.update_download(&d)?;
    (ctx.on_started)();

    {
        let mut live = ctx.progress.segments.lock().unwrap();
        *live = segs.iter().map(|s| Arc::new(SegState::new(s.idx, s.start, s.end, s.downloaded, s.status == "done" || s.end.is_some_and(|e| s.start + s.downloaded > e)))).collect();
        ctx.progress.total.store(d.total_size.unwrap_or(0), Ordering::Release);
    }

    // 4) Kontrol noktası görevi: her saniye parçaları veritabanına yazar.
    let cp_stop = CancellationToken::new();
    let cp = {
        let (ctx, id, stop) = (ctx.clone(), id.clone(), cp_stop.clone());
        tokio::spawn(async move {
            let mut last_bytes = ctx.progress.downloaded();
            let mut tick = 0u32;
            loop {
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
                let rows = ctx.progress.rows(&id);
                let now = ctx.progress.downloaded();
                let _ = ctx.db.checkpoint_segments(&id, &rows, now);
                tick += 1;
                if tick % 10 == 0 && now > last_bytes {
                    let _ = ctx.db.add_history(&id, "progress", None, now - last_bytes);
                    last_bytes = now;
                }
            }
            let now = ctx.progress.downloaded();
            if now > last_bytes {
                let _ = ctx.db.add_history(&id, "progress", None, now - last_bytes);
            }
        })
    };

    let result = run_workers(&ctx, &d, &part).await;
    cp_stop.cancel();
    let _ = cp.await;
    let rows = ctx.progress.rows(&id);
    let total_done = ctx.progress.downloaded();
    ctx.db.checkpoint_segments(&id, &rows, total_done)?;

    if let Err(e) = result {
        return Err(e);
    }
    if let Some(r) = stopped(&ctx) {
        return Ok(Outcome::Stopped(r));
    }

    // 5) Tamamlama.
    let size = tokio::fs::metadata(&part).await?.len();
    if let Some(t) = d.total_size {
        if size != t || total_done < t {
            return Err(NexusError::Other(format!("Dosya boyutu uyuşmuyor: beklenen {t}, inen {total_done}")));
        }
    } else {
        d.total_size = Some(total_done);
        // Boyut bilinmiyordu; önceden yer ayrılmadığı için dosya zaten doğru uzunlukta.
    }
    if ctx.cfg.verify_sha256 || d.expected_sha256.is_some() {
        ctx.progress.phase.store(1, Ordering::Release);
        let hash = match sha256_file(&part, &ctx.cancel).await {
            Ok(h) => h,
            Err(_) if ctx.cancel.is_cancelled() => return Ok(Outcome::Stopped(stopped(&ctx).unwrap_or(StopReason::Pause))),
            Err(e) => return Err(e),
        };
        if let Some(exp) = &d.expected_sha256 {
            if !exp.eq_ignore_ascii_case(&hash) {
                return Err(NexusError::Other("SHA-256 doğrulaması başarısız: dosya bozuk veya değiştirilmiş.".into()));
            }
        }
        d.sha256 = Some(hash);
    }
    ctx.progress.phase.store(2, Ordering::Release);
    let final_path = finalize(&part, Path::new(&d.save_dir), &d.file_name, &ctx.cfg.overwrite_policy).await?;
    d.file_name = final_path.file_name().unwrap().to_string_lossy().into_owned();
    d.downloaded = d.total_size.unwrap_or(total_done);
    d.status = DownloadStatus::Completed;
    d.completed_at = Some(chrono::Utc::now());
    d.error = None;
    ctx.db.update_download(&d)?;
    ctx.db.replace_segments(&id, &[])?; // tamamlanınca parça kayıtlarına gerek yok
    ctx.db.add_history(&id, "completed", Some(&final_path.display().to_string()), 0)?;
    Ok(Outcome::Completed(d))
}

async fn run_workers(ctx: &Arc<JobCtx>, d: &Download, part: &Path) -> Result<()> {
    let mut set: JoinSet<Result<()>> = JoinSet::new();
    let max_workers = d.connections.max(1) as usize;
    let cap = |ctx: &JobCtx| match ctx.progress.conn_cap.load(Ordering::Acquire) {
        0 => max_workers,
        c => (c as usize).min(max_workers),
    };
    // Boş bağlantılara iş ver: önce başlamamış parçalar, izin varsa dinamik bölme.
    let fill = |set: &mut JoinSet<Result<()>>, allow_split: bool| {
        let limit = cap(ctx);
        let segs = ctx.progress.segments.lock().unwrap().clone();
        for s in segs.iter().filter(|s| !s.done.load(Ordering::Acquire) && !s.active.load(Ordering::Acquire)) {
            if set.len() >= limit {
                return;
            }
            spawn_worker(set, ctx.clone(), d.clone(), part.to_path_buf(), s.clone());
        }
        if allow_split && d.resumable && ctx.cfg.segmented && set.len() < limit {
            if let Some(new_seg) = split_largest(&ctx.progress) {
                spawn_worker(set, ctx.clone(), d.clone(), part.to_path_buf(), new_seg);
            }
        }
    };
    fill(&mut set, false);
    let mut first_err: Option<NexusError> = None;
    loop {
        if set.is_empty() {
            let pending = ctx.progress.segments.lock().unwrap().iter().any(|s| !s.done.load(Ordering::Acquire));
            if !pending || ctx.cancel.is_cancelled() || first_err.is_some() {
                break;
            }
            // Tüm bağlantılar sunucu sınırlaması nedeniyle geri çekildi: bekle, tek bağlantıyla sürdür.
            let wait = ctx.progress.throttle_wait().max(Duration::from_secs(1));
            tokio::select! {
                _ = ctx.cancel.cancelled() => break,
                _ = tokio::time::sleep(wait) => {}
            }
            fill(&mut set, false);
            continue;
        }
        let res = set.join_next().await.expect("küme boş değil");
        match res {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                    // Bir parça kalıcı hata verdiyse diğerlerini de durdur.
                    ctx.reason.store(StopReason::Pause as u8, Ordering::Release);
                    ctx.cancel.cancel();
                }
                continue;
            }
            Err(j) => {
                first_err.get_or_insert(NexusError::Other(format!("iş parçacığı hatası: {j}")));
                ctx.cancel.cancel();
                continue;
            }
        }
        if ctx.cancel.is_cancelled() {
            continue;
        }
        // Sunucu sınırlaması sürerken yeni bağlantı açma.
        if ctx.progress.throttle_wait().is_zero() {
            fill(&mut set, true);
        }
    }
    match first_err {
        Some(e) if ctx.reason.load(Ordering::Acquire) != StopReason::Cancel as u8 => {
            // Hata kaynaklı durdurmayı kullanıcı durdurmasından ayır.
            Err(e)
        }
        _ => Ok(()),
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Retry-After başlığı: saniye ya da HTTP tarihi. 1–120 sn arasına sıkıştırılır.
fn retry_after(h: &header::HeaderMap) -> Duration {
    let v = h.get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(str::trim);
    let secs = v.and_then(|v| {
        v.parse::<u64>().ok().or_else(|| {
            chrono::DateTime::parse_from_rfc2822(v).ok().map(|t| (t.timestamp() - chrono::Utc::now().timestamp()).max(0) as u64)
        })
    });
    Duration::from_secs(secs.unwrap_or(5).clamp(1, 120))
}

fn is_throttle(e: &NexusError) -> bool {
    matches!(e, NexusError::Http { status: 429 | 503, .. })
}

/// IDM tarzı dinamik bölme: en çok kalan aktif parçanın ikinci yarısını yeni parçaya verir.
fn split_largest(p: &Progress) -> Option<Arc<SegState>> {
    let mut segs = p.segments.lock().unwrap();
    let victim = segs
        .iter()
        .filter(|s| s.active.load(Ordering::Acquire) && !s.done.load(Ordering::Acquire))
        .filter_map(|s| s.remaining().map(|r| (s.clone(), r)))
        .filter(|(_, r)| *r >= 2 * MIN_SPLIT)
        .max_by_key(|(_, r)| *r)?;
    let (s, rem) = victim;
    let old_end = s.end()?;
    let new_start = s.pos() + rem / 2;
    s.end.store(new_start - 1, Ordering::Release);
    let idx = segs.iter().map(|x| x.idx).max().unwrap_or(0) + 1;
    let ns = Arc::new(SegState::new(idx, new_start, Some(old_end), 0, false));
    segs.push(ns.clone());
    Some(ns)
}

fn spawn_worker(set: &mut JoinSet<Result<()>>, ctx: Arc<JobCtx>, d: Download, part: PathBuf, seg: Arc<SegState>) {
    seg.active.store(true, Ordering::Release);
    set.spawn(async move {
        let r = worker(&ctx, &d, &part, &seg).await;
        seg.active.store(false, Ordering::Release);
        r
    });
}

async fn worker(ctx: &JobCtx, d: &Download, part: &Path, seg: &SegState) -> Result<()> {
    let url = d.final_url.clone().unwrap_or_else(|| d.url.clone());
    let mut attempts = 0u32;
    loop {
        if ctx.cancel.is_cancelled() {
            return Ok(());
        }
        match fetch_segment(ctx, d, &url, part, seg).await {
            Ok(()) => return Ok(()),
            // Sunucu bağlantı sayısını sınırlıyor: başka bağlantı varsa bu bağlantıyı kapat,
            // parçayı daha sonra kalan bağlantılar alsın. Deneme hakkı harcanmaz.
            Err(e) if is_throttle(&e) && ctx.progress.active_workers() > 1 => {
                let active = ctx.progress.active_workers() as u32;
                let _ = ctx.progress.conn_cap.fetch_update(Ordering::AcqRel, Ordering::Acquire, |c| {
                    let cur = if c == 0 { active } else { c.min(active) };
                    Some(cur.saturating_sub(1).max(1))
                });
                let cap = ctx.progress.conn_cap.load(Ordering::Acquire);
                let _ = ctx.db.add_history(&d.id, "throttled", Some(&format!("Sunucu bağlantıları sınırladı ({}); bağlantı sayısı {cap} olarak düşürüldü", e.code())), 0);
                return Ok(());
            }
            Err(e) if e.is_transient() && attempts < ctx.cfg.max_retries => {
                attempts += 1;
                seg.retries.fetch_add(1, Ordering::Relaxed);
                let _ = ctx.db.log_error(Some(&d.id), &e.code(), &format!("Parça {}: {} — {}. deneme", seg.idx, e.user_message(), attempts));
                // Üstel geri çekilme, ayarlanan bekleme süresi tavan. Sunucu Retry-After verdiyse ona uy.
                let mut delay = Duration::from_millis((ctx.cfg.retry_delay.as_millis() as u64).min(500 * 2u64.pow(attempts.min(6))).max(200));
                if is_throttle(&e) {
                    delay = delay.max(ctx.progress.throttle_wait());
                }
                tokio::select! {
                    _ = ctx.cancel.cancelled() => return Ok(()),
                    _ = tokio::time::sleep(delay) => {}
                }
                // Tek bağlantılı ve Range desteksiz indirme kaldığı yerden devam edemez.
                if !d.resumable {
                    seg.downloaded.store(0, Ordering::Release);
                }
            }
            Err(e) => return Err(e),
        }
    }
}

async fn fetch_segment(ctx: &JobCtx, d: &Download, url: &str, part: &Path, seg: &SegState) -> Result<()> {
    if super::ftp::is_ftp(url) {
        return super::ftp::fetch_segment(ctx, d, url, part, seg).await;
    }
    let pos = seg.pos();
    if let Some(end) = seg.end() {
        if pos > end {
            seg.done.store(true, Ordering::Release);
            return Ok(());
        }
    }
    let mut req = ctx.client.get(url).headers(ctx.headers.clone());
    if let Some(r) = d.referrer.as_ref().filter(|_| !ctx.headers.contains_key(header::REFERER)) {
        req = req.header(header::REFERER, r);
    }
    let ranged = d.resumable;
    if ranged {
        let range = match seg.end() {
            Some(e) => format!("bytes={pos}-{e}"),
            None => format!("bytes={pos}-"),
        };
        req = req.header(header::RANGE, range);
        // Sunucudaki dosya değiştiyse 206 yerine 200 döner; bunu aşağıda yakalarız.
        if let Some(tag) = d.etag.as_deref().filter(|t| !t.starts_with("W/")) {
            req = req.header(header::IF_RANGE, tag);
        } else if let Some(lm) = &d.last_modified {
            req = req.header(header::IF_RANGE, lm);
        }
    }
    let resp = req.send().await.map_err(net_err)?;
    let status = resp.status();
    if ranged && status == StatusCode::OK {
        return Err(NexusError::RemoteChanged);
    }
    if !(status == StatusCode::PARTIAL_CONTENT || (status == StatusCode::OK && !ranged)) {
        if matches!(status.as_u16(), 429 | 503) {
            let until = now_ms() + retry_after(resp.headers()).as_millis() as u64;
            ctx.progress.throttle_until.fetch_max(until, Ordering::AcqRel);
        }
        return Err(status_err(status));
    }

    let mut file = tokio::fs::OpenOptions::new().write(true).open(part).await?;
    let mut write_pos = if ranged { pos } else { 0 };
    if !ranged {
        file.set_len(0).await?;
        seg.downloaded.store(0, Ordering::Release);
    }
    file.seek(SeekFrom::Start(write_pos)).await?;
    let mut stream = resp.bytes_stream();
    loop {
        let next = tokio::select! {
            _ = ctx.cancel.cancelled() => { file.flush().await?; return Ok(()); }
            n = stream.next() => n,
        };
        let Some(chunk) = next else { break };
        let chunk = chunk.map_err(net_err)?;
        let mut data = &chunk[..];
        // Dinamik bölmede `end` küçülmüş olabilir: sınırı aşan baytları yazma.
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
    match seg.end() {
        Some(e) if write_pos <= e => Err(NexusError::Network("bağlantı aktarım sırasında koptu".into())),
        _ => {
            seg.done.store(true, Ordering::Release);
            Ok(())
        }
    }
}

pub async fn sha256_file(path: &Path, cancel: &CancellationToken) -> Result<String> {
    let mut f = tokio::fs::File::open(path).await?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(NexusError::Other("iptal edildi".into()));
        }
        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Var olan dosya politikası: rename → "ad (1).uzantı", overwrite, skip/ask → hata.
pub fn resolve_target(dir: &Path, name: &str, policy: &str) -> Result<PathBuf> {
    let target = dir.join(name);
    if !target.exists() {
        return Ok(target);
    }
    match policy {
        "overwrite" => Ok(target),
        "skip" | "ask" => Err(NexusError::Other(format!("“{name}” klasörde zaten var."))),
        _ => {
            let (stem, ext) = match name.rsplit_once('.') {
                Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
                _ => (name.to_string(), String::new()),
            };
            for i in 1..10_000 {
                let p = dir.join(format!("{stem} ({i}){ext}"));
                if !p.exists() {
                    return Ok(p);
                }
            }
            Err(NexusError::Other("Uygun dosya adı bulunamadı.".into()))
        }
    }
}

async fn finalize(part: &Path, dir: &Path, name: &str, policy: &str) -> Result<PathBuf> {
    tokio::fs::create_dir_all(dir).await?;
    let target = resolve_target(dir, name, policy)?;
    if tokio::fs::rename(part, &target).await.is_err() {
        // Farklı sürücüler arasında taşıma: kopyala + sil.
        tokio::fs::copy(part, &target).await?;
        tokio::fs::remove_file(part).await?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sweeps_only_removed_downloads() {
        let d = tempfile::tempdir().unwrap();
        let kept = "11111111-1111-4111-8111-111111111111";
        let gone = "22222222-2222-4222-8222-222222222222";
        std::fs::write(d.path().join(format!("{kept}.part")), b"abc").unwrap();
        std::fs::write(d.path().join(format!("{gone}.part")), b"abcd").unwrap();
        std::fs::create_dir(d.path().join(format!("{gone}.site"))).unwrap();
        std::fs::write(d.path().join(format!("{gone}.site/v.f137.mp4")), b"12345").unwrap();
        std::fs::write(d.path().join("kullanici-dosyasi.mp4"), b"x").unwrap();
        std::fs::write(d.path().join(format!("{gone}.jpg")), b"resim").unwrap();
        std::fs::write(d.path().join(format!("{gone}.part.bak")), b"y").unwrap();
        let known: std::collections::HashSet<String> = [kept.to_string()].into();
        assert_eq!(sweep_orphan_temp(d.path(), &known), 9);
        assert!(d.path().join(format!("{kept}.part")).exists());
        assert!(!d.path().join(format!("{gone}.part")).exists());
        assert!(!d.path().join(format!("{gone}.site")).exists());
        assert!(d.path().join("kullanici-dosyasi.mp4").exists());
        assert!(d.path().join(format!("{gone}.jpg")).exists(), "UUID adlı kullanıcı dosyası silinmemeli");
        assert!(d.path().join(format!("{gone}.part.bak")).exists());
    }
    #[test]
    fn plans() {
        assert_eq!(plan_segments(Some(10 * MIN_SPLIT), true, 8, true).len(), 8);
        assert_eq!(plan_segments(Some(3 * MIN_SPLIT), true, 8, true).len(), 3);
        assert_eq!(plan_segments(Some(100), true, 8, true), vec![(0, Some(99))]);
        assert_eq!(plan_segments(Some(100), false, 8, true), vec![(0, Some(99))]);
        assert_eq!(plan_segments(None, false, 8, true), vec![(0, None)]);
        let p = plan_segments(Some(10_000_001), true, 4, true);
        assert_eq!(p.last().unwrap().1, Some(10_000_000));
        let total: u64 = p.iter().map(|(s, e)| e.unwrap() - s + 1).sum();
        assert_eq!(total, 10_000_001);
    }
    #[test]
    fn rename_policy() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.zip"), b"x").unwrap();
        std::fs::write(dir.path().join("a (1).zip"), b"x").unwrap();
        assert_eq!(resolve_target(dir.path(), "a.zip", "rename").unwrap().file_name().unwrap(), "a (2).zip");
        assert!(resolve_target(dir.path(), "a.zip", "skip").is_err());
        assert_eq!(resolve_target(dir.path(), "a.zip", "overwrite").unwrap().file_name().unwrap(), "a.zip");
    }
}
