//! HLS (.m3u8) indirme: şifresiz, bitmiş (VOD) akışlar. Parçalar paralel indirilir,
//! her parça ayrı geçici dosyada tutulur (kaldığı yerden devam için), sonunda birleştirilir.
//! DRM'li veya şifreli akışlar ve canlı yayınlar bilinçli olarak desteklenmez.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

use super::job::{JobCtx, Outcome, SegState, StopReason};
use super::probe::{net_err, status_err};
use crate::error::{NexusError, Result};
use crate::models::DownloadStatus;

#[derive(Debug, PartialEq)]
pub struct MediaPlaylist {
    pub init: Option<String>,
    pub segments: Vec<String>,
}

/// Ana listeyse en yüksek bant genişlikli varyantın adresini döner.
pub fn best_variant(text: &str, base: &url::Url) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut best: Option<(u64, String)> = None;
    for (i, l) in lines.iter().enumerate() {
        if let Some(attrs) = l.strip_prefix("#EXT-X-STREAM-INF:") {
            let bw = attrs.split(',').find_map(|a| a.strip_prefix("BANDWIDTH=")).and_then(|v| v.parse().ok()).unwrap_or(0);
            if let Some(uri) = lines[i + 1..].iter().find(|x| !x.is_empty() && !x.starts_with('#')) {
                if best.as_ref().map_or(true, |(b, _)| bw > *b) {
                    best = base.join(uri).ok().map(|u| (bw, u.to_string()));
                }
            }
        }
    }
    best.map(|(_, u)| u)
}

pub fn parse_media(text: &str, base: &url::Url) -> Result<MediaPlaylist> {
    if !text.trim_start().starts_with("#EXTM3U") {
        return Err(NexusError::Other("Geçerli bir HLS oynatma listesi değil.".into()));
    }
    let mut init = None;
    let mut segments = Vec::new();
    for l in text.lines().map(str::trim) {
        if let Some(a) = l.strip_prefix("#EXT-X-KEY:") {
            if !a.contains("METHOD=NONE") {
                return Err(NexusError::Other("Şifreli veya DRM korumalı HLS akışları desteklenmez.".into()));
            }
        } else if let Some(a) = l.strip_prefix("#EXT-X-MAP:") {
            if let Some(uri) = a.split("URI=\"").nth(1).and_then(|r| r.split('"').next()) {
                init = Some(base.join(uri).map_err(|_| NexusError::InvalidUrl(uri.into()))?.to_string());
            }
        } else if !l.is_empty() && !l.starts_with('#') {
            segments.push(base.join(l).map_err(|_| NexusError::InvalidUrl(l.into()))?.to_string());
        }
    }
    if !text.contains("#EXT-X-ENDLIST") {
        return Err(NexusError::Other("Canlı yayınlar (bitmemiş HLS akışları) desteklenmez.".into()));
    }
    if segments.is_empty() {
        return Err(NexusError::Other("Oynatma listesinde parça yok.".into()));
    }
    Ok(MediaPlaylist { init, segments })
}

pub(crate) async fn get_text(ctx: &JobCtx, url: &str) -> Result<String> {
    let r = ctx.client.get(url).headers(ctx.headers.clone()).send().await.map_err(net_err)?;
    if !r.status().is_success() {
        return Err(status_err(r.status()));
    }
    r.text().await.map_err(net_err)
}

async fn fetch_part(ctx: &JobCtx, url: &str, tmp: &Path, seg: &SegState) -> Result<()> {
    let r = ctx.client.get(url).headers(ctx.headers.clone()).send().await.map_err(net_err)?;
    if !r.status().is_success() {
        return Err(status_err(r.status()));
    }
    let mut f = tokio::fs::File::create(tmp).await?;
    seg.downloaded.store(0, Ordering::Release);
    let mut stream = r.bytes_stream();
    let mut n = 0u64;
    loop {
        let next = tokio::select! {
            _ = ctx.cancel.cancelled() => return Ok(()),
            x = stream.next() => x,
        };
        let Some(chunk) = next else { break };
        let chunk = chunk.map_err(net_err)?;
        let go_on = ctx.throttle(chunk.len()).await;
        f.write_all(&chunk).await?;
        n += chunk.len() as u64;
        seg.downloaded.store(n, Ordering::Release);
        if !go_on {
            return Ok(());
        }
    }
    f.flush().await?;
    Ok(())
}

/// Adres listesindeki parçaları `dir` altına paralel indirir (her parça `NNNNNN.seg`).
/// Biten parçalar sonraki oturumda yeniden indirilmez. Durdurulursa `Some(Outcome::Stopped)` döner.
pub(crate) async fn download_parts(ctx: &Arc<JobCtx>, id: &str, urls: &[String], dir: &Path, label: &str, connections: u32) -> Result<Option<Outcome>> {
    tokio::fs::create_dir_all(dir).await?;
    let seg_path = |i: usize| dir.join(format!("{i:06}.seg"));
    // Önceki oturumdan tamamlanan parçalar.
    let mut states = Vec::with_capacity(urls.len());
    for i in 0..urls.len() {
        let done = tokio::fs::metadata(seg_path(i)).await.ok();
        let s = Arc::new(SegState::new_public(i as u32, 0, None, done.as_ref().map_or(0, |m| m.len()), done.is_some()));
        states.push(s);
    }
    *ctx.progress.segments.lock().unwrap() = states.clone();
    ctx.db.add_history(id, "started", Some(label), 0)?;

    let sem = Arc::new(Semaphore::new(connections.clamp(1, 8) as usize));
    let mut set = tokio::task::JoinSet::new();
    for (i, u) in urls.iter().enumerate() {
        if states[i].done.load(Ordering::Acquire) {
            continue;
        }
        let (ctx, sem, seg, u, fin, tmp) = (ctx.clone(), sem.clone(), states[i].clone(), u.clone(), seg_path(i), dir.join(format!("{i:06}.part")));
        set.spawn(async move {
            let _permit = sem.acquire_owned().await.map_err(|_| NexusError::Other("iptal".into()))?;
            let mut attempts = 0;
            loop {
                if ctx.cancel.is_cancelled() {
                    return Ok(());
                }
                seg.active.store(true, Ordering::Release);
                let r = fetch_part(&ctx, &u, &tmp, &seg).await;
                seg.active.store(false, Ordering::Release);
                match r {
                    Ok(()) if ctx.cancel.is_cancelled() => return Ok(()),
                    Ok(()) => {
                        tokio::fs::rename(&tmp, &fin).await?;
                        seg.done.store(true, Ordering::Release);
                        return Ok(());
                    }
                    Err(e) if e.is_transient() && attempts < ctx.cfg.max_retries => {
                        attempts += 1;
                        tokio::time::sleep(Duration::from_millis(500 * attempts as u64)).await;
                    }
                    Err(e) => return Err(e),
                }
            }
        });
    }
    // Tahmini toplam boyut: biten parçaların ortalaması × parça sayısı.
    let estimator = {
        let (ctx, states) = (ctx.clone(), states.clone());
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(700)).await;
                let done: Vec<u64> = states.iter().filter(|s| s.done.load(Ordering::Acquire)).map(|s| s.downloaded.load(Ordering::Acquire)).collect();
                if !done.is_empty() {
                    let est = done.iter().sum::<u64>() / done.len() as u64 * states.len() as u64;
                    ctx.progress.total.store(est.max(ctx.progress.downloaded()), Ordering::Release);
                }
            }
        })
    };
    let mut err = None;
    while let Some(r) = set.join_next().await {
        if let Ok(Err(e)) = r {
            if err.is_none() {
                ctx.cancel.cancel();
                err = Some(e);
            }
        }
    }
    estimator.abort();
    if let Some(e) = err {
        return Err(e);
    }
    if ctx.cancel.is_cancelled() {
        ctx.db.set_progress(id, ctx.progress.downloaded())?;
        return Ok(Some(Outcome::Stopped(if ctx.reason.load(Ordering::Acquire) == StopReason::Cancel as u8 { StopReason::Cancel } else { StopReason::Pause })));
    }

    Ok(None)
}

pub async fn run(ctx: Arc<JobCtx>, id: String) -> Result<Outcome> {
    let mut d = ctx.db.get_download(&id)?;
    ctx.db.set_status(&id, DownloadStatus::Probing, None)?;
    let base = url::Url::parse(&d.url).map_err(|_| NexusError::InvalidUrl(d.url.clone()))?;
    let mut text = get_text(&ctx, base.as_str()).await?;
    let mut list_url = base.clone();
    if text.contains("#EXT-X-STREAM-INF") {
        let v = best_variant(&text, &base).ok_or_else(|| NexusError::Other("HLS varyantı bulunamadı.".into()))?;
        list_url = url::Url::parse(&v).map_err(|_| NexusError::InvalidUrl(v.clone()))?;
        text = get_text(&ctx, list_url.as_str()).await?;
    }
    let pl = parse_media(&text, &list_url)?;
    let mut urls: Vec<String> = pl.init.iter().cloned().collect();
    urls.extend(pl.segments.iter().cloned());
    let ext = if pl.init.is_some() { "mp4" } else { "ts" };
    if !d.file_name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
        let stem = d.file_name.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(d.file_name.clone());
        d.file_name = format!("{stem}.{ext}");
    }
    d.final_url = Some(list_url.to_string());
    d.status = DownloadStatus::Downloading;
    d.resumable = true;
    ctx.db.update_download(&d)?;
    (ctx.on_started)();

    let dir = ctx.cfg.temp_dir.join(format!("{id}.hls"));
    if let Some(stopped) = download_parts(&ctx, &id, &urls, &dir, &format!("HLS: {} parça", urls.len()), d.connections).await? {
        return Ok(stopped);
    }
    let seg_path = |i: usize| dir.join(format!("{i:06}.seg"));

    // Birleştir.
    ctx.progress.phase.store(2, Ordering::Release);
    let joined: PathBuf = ctx.cfg.temp_dir.join(format!("{id}.joined"));
    let mut out = tokio::fs::File::create(&joined).await?;
    let mut total = 0u64;
    for i in 0..urls.len() {
        let mut f = tokio::fs::File::open(seg_path(i)).await?;
        total += tokio::io::copy(&mut f, &mut out).await?;
    }
    out.flush().await?;
    drop(out);
    let target = super::job::resolve_target(Path::new(&d.save_dir), &d.file_name, &ctx.cfg.overwrite_policy)?;
    tokio::fs::create_dir_all(&d.save_dir).await?;
    if tokio::fs::rename(&joined, &target).await.is_err() {
        tokio::fs::copy(&joined, &target).await?;
        tokio::fs::remove_file(&joined).await?;
    }
    let _ = tokio::fs::remove_dir_all(&dir).await;
    d.file_name = target.file_name().unwrap().to_string_lossy().into_owned();
    d.total_size = Some(total);
    d.downloaded = total;
    d.status = DownloadStatus::Completed;
    d.completed_at = Some(chrono::Utc::now());
    if ctx.cfg.verify_sha256 {
        d.sha256 = super::job::sha256_file(&target, &ctx.cancel).await.ok();
    }
    ctx.db.update_download(&d)?;
    ctx.db.add_history(&id, "completed", Some(&target.display().to_string()), total)?;
    Ok(Outcome::Completed(d))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses() {
        let base = url::Url::parse("https://cdn.x.com/v/index.m3u8").unwrap();
        let p = parse_media("#EXTM3U\n#EXTINF:4,\nseg0.ts\n#EXTINF:4,\nhttps://o.com/seg1.ts\n#EXT-X-ENDLIST\n", &base).unwrap();
        assert_eq!(p.segments, vec!["https://cdn.x.com/v/seg0.ts", "https://o.com/seg1.ts"]);
        assert!(parse_media("#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\nseg.ts\n#EXT-X-ENDLIST", &base).is_err());
        assert!(parse_media("#EXTM3U\nseg.ts\n", &base).is_err(), "canlı yayın reddedilmeli");
        let f = parse_media("#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\na.m4s\n#EXT-X-ENDLIST", &base).unwrap();
        assert_eq!(f.init.as_deref(), Some("https://cdn.x.com/v/init.mp4"));
        let m = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=100\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=900\nhi.m3u8\n";
        assert_eq!(best_variant(m, &base).as_deref(), Some("https://cdn.x.com/v/hi.m3u8"));
    }
}
