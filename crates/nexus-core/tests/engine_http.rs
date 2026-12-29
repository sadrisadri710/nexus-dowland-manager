//! Gerçek HTTP bağlantılarıyla motor testleri. Yerel bir test sunucusu
//! Range, Range'siz, kopan bağlantı, yavaş yanıt, 404 ve değişen ETag senaryolarını üretir.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_core::db::Database;
use nexus_core::engine::{Engine, EngineEvent};
use nexus_core::models::{DownloadStatus, NewDownload};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn data(n: usize) -> Arc<Vec<u8>> {
    Arc::new((0..n).map(|i| ((i * 31 + i / 7) % 251) as u8).collect())
}

#[derive(Default)]
struct Counters {
    flaky_hits: AtomicUsize,
    max_parallel: AtomicUsize,
    current: AtomicUsize,
    etag_version: AtomicUsize,
    limited_cur: AtomicUsize,
    limited_max: AtomicUsize,
    throttled: AtomicUsize,
}

async fn handle(mut s: TcpStream, body: Arc<Vec<u8>>, c: Arc<Counters>) {
    let mut buf = vec![0u8; 8192];
    let mut req = Vec::new();
    loop {
        let n = match s.read(&mut buf).await { Ok(0) | Err(_) => return, Ok(n) => n };
        req.extend_from_slice(&buf[..n]);
        if req.windows(4).any(|w| w == b"\r\n\r\n") { break; }
    }
    let text = String::from_utf8_lossy(&req).to_string();
    let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
    let range = text.lines().find_map(|l| {
        let l = l.to_ascii_lowercase();
        l.strip_prefix("range: bytes=").map(|r| r.trim().to_string())
    });
    let if_range = text.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("if-range: ").map(|v| v.trim().to_string()));

    // /hlsref/: sayfanın Referer ve Origin başlıkları olmadan 404 döner (birçok film sitesi gibi).
    let mut path = path;
    if let Some(rest) = path.strip_prefix("/hlsref/") {
        let low = text.to_ascii_lowercase();
        if !low.contains("\r\nreferer: https://film.example/izle/1") || !low.contains("\r\norigin: https://film.example") {
            let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            return;
        }
        path = format!("/hls/{rest}");
    }
    if path.starts_with("/hls/") {
        // 5 parçalı bitmiş (VOD) HLS akışı; her parça gövdenin 1/5'i.
        let part = body.len() / 5;
        let (ct, data): (&str, Vec<u8>) = if path.ends_with("master.m3u8") {
            ("application/vnd.apple.mpegurl", b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=100\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=900\nindex.m3u8\n".to_vec())
        } else if path.ends_with("index.m3u8") {
            let mut t = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:4\n");
            for i in 0..5 { t.push_str(&format!("#EXTINF:4,\nseg{i}.ts\n")); }
            t.push_str("#EXT-X-ENDLIST\n");
            ("application/vnd.apple.mpegurl", t.into_bytes())
        } else if let Some(i) = path.strip_prefix("/hls/seg").and_then(|r| r.strip_suffix(".ts")).and_then(|n| n.parse::<usize>().ok()) {
            let end = if i == 4 { body.len() } else { (i + 1) * part };
            ("video/mp2t", body[i * part..end].to_vec())
        } else { ("text/plain", vec![]) };
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len());
        let _ = s.write_all(head.as_bytes()).await;
        let _ = s.write_all(&data).await;
        return;
    }
    if path.starts_with("/missing") {
        let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    }
    // /limited: sunucu aynı anda en çok 2 aktarıma izin verir, fazlasına 429 + Retry-After döner.
    let limited = path.starts_with("/limited") && range.as_deref() != Some("0-0");
    if limited {
        let n = c.limited_cur.fetch_add(1, Ordering::SeqCst) + 1;
        if n > 2 {
            c.limited_cur.fetch_sub(1, Ordering::SeqCst);
            c.throttled.fetch_add(1, Ordering::SeqCst);
            let _ = s.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            return;
        }
        c.limited_max.fetch_max(n, Ordering::SeqCst);
    }
    let supports_range = !path.starts_with("/norange");
    let etag = format!("\"v{}\"", c.etag_version.load(Ordering::SeqCst));
    let total = body.len();
    let mut range_ok = supports_range && range.is_some();
    if range_ok {
        if let Some(ir) = &if_range {
            if ir != &etag.to_ascii_lowercase() { range_ok = false; }
        }
    }
    let (start, end) = if range_ok {
        let r = range.unwrap();
        let (a, b) = r.split_once('-').unwrap();
        let a: usize = a.parse().unwrap();
        let b: usize = if b.is_empty() { total - 1 } else { b.parse::<usize>().unwrap().min(total - 1) };
        (a, b)
    } else { (0, total - 1) };
    let len = end + 1 - start;
    let head = if range_ok {
        format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {len}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nContent-Type: application/zip\r\nConnection: close\r\n\r\n")
    } else {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nETag: {etag}\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=\"test dosyası.zip\"\r\nConnection: close\r\n\r\n")
    };
    if s.write_all(head.as_bytes()).await.is_err() { return; }
    let cur = c.current.fetch_add(1, Ordering::SeqCst) + 1;
    c.max_parallel.fetch_max(cur, Ordering::SeqCst);
    let slice = &body[start..=end];
    // /uneven: ilk parça hızlı, diğerleri yavaş → dinamik bölme tetiklenir.
    let slow = path.starts_with("/slow") || path.starts_with("/limited") || (path.starts_with("/uneven") && start != 0);
    // /flaky: ilk 4 büyük aktarım ortasında bağlantı kopar.
    let drop_at = if path.starts_with("/flaky") && len > 1000 && c.flaky_hits.fetch_add(1, Ordering::SeqCst) < 4 { Some(len / 3) } else { None };
    let mut sent = 0;
    for chunk in slice.chunks(if slow { 8 * 1024 } else { 16 * 1024 }) {
        if let Some(d) = drop_at { if sent >= d { break; } }
        if s.write_all(chunk).await.is_err() { break; }
        sent += chunk.len();
        if slow { tokio::time::sleep(Duration::from_millis(30)).await; }
    }
    c.current.fetch_sub(1, Ordering::SeqCst);
    if limited { c.limited_cur.fetch_sub(1, Ordering::SeqCst); }
}

async fn server(body: Arc<Vec<u8>>) -> (String, Arc<Counters>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let c = Arc::new(Counters::default());
    let c2 = c.clone();
    tokio::spawn(async move {
        loop {
            let (s, _) = l.accept().await.unwrap();
            tokio::spawn(handle(s, body.clone(), c2.clone()));
        }
    });
    (format!("http://{addr}"), c)
}

struct Env {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
    db_path: std::path::PathBuf,
}
fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    Env { db_path: root.join("nexus.db"), root, _dir: dir }
}

fn engine(e: &Env, tweak: impl FnOnce(&mut nexus_core::settings::Settings)) -> Arc<Engine> {
    let db = Database::open(&e.db_path).unwrap();
    let mut s = db.load_settings().unwrap();
    s.connection.retry_delay_secs = 1;
    s.download.use_category_folders = true;
    tweak(&mut s);
    db.save_settings(&s).unwrap();
    let eng = Engine::new(db, e.root.join("data"), e.root.join("Downloads")).unwrap();
    eng.spawn_background();
    eng
}

async fn wait_status(eng: &Engine, id: &str, want: &[DownloadStatus], secs: u64) -> DownloadStatus {
    let t = Instant::now();
    loop {
        let d = eng.db().get_download(id).unwrap();
        if want.contains(&d.status) { return d.status; }
        if t.elapsed() > Duration::from_secs(secs) { panic!("zaman aşımı; durum {:?}, hata {:?}", d.status, d.error); }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn sha(b: &[u8]) -> String { hex::encode(Sha256::digest(b)) }

fn new(url: String) -> NewDownload {
    NewDownload { url, file_name: None, save_dir: None, connections: None, queue_id: None, referrer: None, expected_sha256: None, start_paused: false, source: "test".into(), cookies: None, user_agent: None, media_kind: None }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn segmented_download_is_byte_exact() {
    let body = data(6 * 1024 * 1024 + 123);
    let (base, c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    // Yavaş uç nokta: bağlantıların gerçekten paralel çalıştığını ölçebilmek için.
    let mut req = new(format!("{base}/slow/buyuk.zip"));
    req.expected_sha256 = Some(sha(&body));
    let d = eng.add(req).await.unwrap();
    assert_eq!(d.total_size, Some(body.len() as u64));
    assert!(d.resumable);
    assert_eq!(d.category, "archive");
    assert!(d.save_dir.ends_with("Arşivler"));
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 30).await;
    let d = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    let got = std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap();
    assert_eq!(got.len(), body.len());
    assert_eq!(sha(&got), sha(&body));
    assert_eq!(d.sha256.as_deref(), Some(sha(&body).as_str()));
    assert!(c.max_parallel.load(Ordering::SeqCst) >= 4, "paralel bağlantı: {}", c.max_parallel.load(Ordering::SeqCst));
    // geçici dosya temizlenmiş olmalı
    assert!(!e.root.join("data/temp").join(format!("{}.part", d.id)).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn falls_back_to_single_connection_without_range() {
    let body = data(3 * 1024 * 1024);
    let (base, c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let d = eng.add(new(format!("{base}/norange/x"))).await.unwrap();
    assert!(!d.resumable);
    assert_eq!(d.file_name, "test dosyası.zip", "Content-Disposition adı kullanılmalı");
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 30).await;
    let d = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
    assert_eq!(c.max_parallel.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn retries_after_dropped_connections() {
    let body = data(4 * 1024 * 1024);
    let (base, c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let d = eng.add(new(format!("{base}/flaky/a.bin"))).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 60).await;
    let d = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert!(c.flaky_hits.load(Ordering::SeqCst) >= 4);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
    let errs = eng.db().errors_for(Some(&d.id), 50).unwrap();
    assert!(!errs.is_empty(), "kopmalar hata kaydına yazılmalı");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_then_resume_after_app_restart() {
    let body = data(8 * 1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let id;
    {
        let eng = engine(&e, |_| {});
        let d = eng.add(new(format!("{base}/slow/video.mp4"))).await.unwrap();
        id = d.id.clone();
        wait_status(&eng, &id, &[DownloadStatus::Downloading], 10).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        eng.pause(&id).unwrap();
        wait_status(&eng, &id, &[DownloadStatus::Paused], 10).await;
        let d = eng.db().get_download(&id).unwrap();
        assert!(d.downloaded > 0 && d.downloaded < body.len() as u64, "kısmi indirme bekleniyordu: {}", d.downloaded);
        let segs = eng.db().get_segments(&id).unwrap();
        assert!(segs.len() > 1);
        assert_eq!(segs.iter().map(|s| s.downloaded).sum::<u64>(), d.downloaded);
    } // uygulama kapandı
    let eng = engine(&e, |_| {});
    let before = eng.db().get_download(&id).unwrap().downloaded;
    eng.start(&id).unwrap();
    wait_status(&eng, &id, &[DownloadStatus::Completed, DownloadStatus::Failed], 60).await;
    let d = eng.db().get_download(&id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
    let hist = eng.db().history_for(&id).unwrap();
    assert!(hist.iter().any(|h| h.event == "resumed"), "kaldığı yerden devam etmeli ({before} bayttan)");
    assert!(d.save_dir.ends_with("Videolar"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn crash_recovery_resumes() {
    // Uygulama "çöker": motor duraklatılmadan bırakılır, DB'de durum 'downloading' kalır.
    let body = data(6 * 1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let id;
    {
        let eng = engine(&e, |_| {});
        let d = eng.add(new(format!("{base}/slow/c.iso"))).await.unwrap();
        id = d.id.clone();
        wait_status(&eng, &id, &[DownloadStatus::Downloading], 10).await;
        tokio::time::sleep(Duration::from_millis(1600)).await;
        eng.pause(&id).unwrap(); // görevleri durdur; ardından durumu elle 'downloading' yap
        wait_status(&eng, &id, &[DownloadStatus::Paused], 10).await;
        eng.db().set_status(&id, DownloadStatus::Downloading, None).unwrap();
    }
    let eng = engine(&e, |_| {});
    assert_eq!(eng.db().get_download(&id).unwrap().status, DownloadStatus::Paused, "açılışta duraklatılmış olmalı");
    eng.start(&id).unwrap();
    wait_status(&eng, &id, &[DownloadStatus::Completed, DownloadStatus::Failed], 60).await;
    let d = eng.db().get_download(&id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn per_download_speed_limit() {
    let body = data(1536 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let mut req = new(format!("{base}/a.bin"));
    req.start_paused = true;
    let d = eng.add(req).await.unwrap();
    eng.set_download_limit(&d.id, 512 * 1024).unwrap();
    let t = Instant::now();
    eng.start(&d.id).unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 30).await;
    let el = t.elapsed().as_secs_f64();
    assert!(el >= 2.4, "1.5 MB @ 512 KB/sn en az ~3 sn sürmeli, {el:.2} sn sürdü");
    assert_eq!(eng.db().get_download(&d.id).unwrap().status, DownloadStatus::Completed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn global_speed_limit() {
    let body = data(1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |s| s.speed.global_limit = 400 * 1024);
    let t = Instant::now();
    let d = eng.add(new(format!("{base}/g.bin"))).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 30).await;
    let el = t.elapsed().as_secs_f64();
    assert!(el >= 2.0, "1 MB @ 400 KB/sn ≈ 2.5 sn, {el:.2} sn sürdü");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn not_found_fails_with_turkish_message() {
    let (base, _c) = server(data(10)).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let d = eng.add(new(format!("{base}/missing/yok.zip"))).await.unwrap();
    assert_eq!(d.file_name, "yok.zip");
    wait_status(&eng, &d.id, &[DownloadStatus::Failed, DownloadStatus::Completed], 20).await;
    let d = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Failed);
    assert!(d.error.unwrap().contains("bulunamadı"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn restarts_when_remote_file_changes() {
    let body = data(6 * 1024 * 1024);
    let (base, c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let d = eng.add(new(format!("{base}/slow/r.bin"))).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Downloading], 10).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    eng.pause(&d.id).unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Paused], 10).await;
    c.etag_version.store(2, Ordering::SeqCst); // sunucudaki dosya "değişti"
    eng.start(&d.id).unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 60).await;
    let d2 = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d2.status, DownloadStatus::Completed, "hata: {:?}", d2.error);
    assert!(eng.db().history_for(&d.id).unwrap().iter().any(|h| h.event == "remote_changed"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn queue_respects_concurrency() {
    let body = data(2 * 1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |s| s.connection.max_concurrent_downloads = 1);
    let mut rx = eng.subscribe();
    let mut ids = vec![];
    for i in 0..3 {
        ids.push(eng.add(new(format!("{base}/slow/q{i}.bin"))).await.unwrap().id);
    }
    let mut max_active = 0;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(60) {
        if let Ok(Ok(EngineEvent::Progress { items, .. })) = tokio::time::timeout(Duration::from_millis(1500), rx.recv()).await {
            max_active = max_active.max(items.len());
        }
        let done = ids.iter().filter(|id| eng.db().get_download(id).unwrap().status == DownloadStatus::Completed).count();
        if done == 3 { break; }
    }
    assert_eq!(max_active, 1, "aynı anda yalnızca 1 indirme çalışmalı");
    for id in &ids {
        assert_eq!(eng.db().get_download(id).unwrap().status, DownloadStatus::Completed);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_removes_temp_file() {
    let body = data(6 * 1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let d = eng.add(new(format!("{base}/slow/k.bin"))).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Downloading], 10).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    eng.cancel(&d.id).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Cancelled], 10).await;
    assert!(!e.root.join("data/temp").join(format!("{}.part", d.id)).exists());
    assert!(eng.db().get_segments(&d.id).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dynamic_split_survives_restart() {
    let body = data(16 * 1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let id;
    {
        let eng = engine(&e, |s| s.connection.default_connections = 4);
        let d = eng.add(new(format!("{base}/uneven/s.bin"))).await.unwrap();
        id = d.id.clone();
        // İlk parça bitip bölme yapılana kadar bekle.
        let t = Instant::now();
        loop {
            if let Some(l) = eng.live(&id) { if l.segments.len() > 4 { break; } }
            assert!(t.elapsed() < Duration::from_secs(20), "dinamik bölme gerçekleşmedi");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        tokio::time::sleep(Duration::from_millis(1200)).await; // kontrol noktası yazılsın
        eng.pause(&id).unwrap();
        wait_status(&eng, &id, &[DownloadStatus::Paused], 10).await;
        assert!(eng.db().get_segments(&id).unwrap().len() > 4, "bölünen parçalar veritabanına yazılmalı");
    }
    let eng = engine(&e, |_| {});
    eng.start(&id).unwrap();
    wait_status(&eng, &id, &[DownloadStatus::Completed, DownloadStatus::Failed], 60).await;
    let d = eng.db().get_download(&id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn downloads_hls_stream() {
    let body = data(1024 * 1024 + 17);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let mut req = new(format!("{base}/hls/master.m3u8"));
    req.media_kind = Some("hls".into());
    req.file_name = Some("Deneme Videosu.ts".into());
    let d = eng.add(req).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 30).await;
    let d = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(d.file_name, "Deneme Videosu.ts");
    let got = std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap();
    assert_eq!(sha(&got), sha(&body), "parçalar doğru sırayla birleştirilmeli");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hls_sends_page_referer_and_origin() {
    let body = data(512 * 1024 + 5);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let mut req = new(format!("{base}/hlsref/master.m3u8"));
    req.media_kind = Some("hls".into());
    req.referrer = Some("https://film.example/izle/1".into());
    let d = eng.add(req).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 30).await;
    let d = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapts_to_server_connection_limit() {
    // 8 bağlantıyla başlar; sunucu 2'den fazlasına 429 verir. İndirme hata vermeden,
    // bağlantı sayısını düşürerek tamamlanmalı.
    let body = data(6 * 1024 * 1024 + 77);
    let (base, c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |s| s.connection.max_retries = 3);
    let d = eng.add(new(format!("{base}/limited/sinirli.zip"))).await.unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let d = eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert!(c.throttled.load(Ordering::SeqCst) >= 1, "sunucu en az bir kez sınırlamalı");
    assert!(c.limited_max.load(Ordering::SeqCst) <= 2);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
    let hist = eng.db().history_for(&d.id).unwrap();
    assert!(hist.iter().any(|h| h.event == "throttled"), "bağlantı düşürme geçmişe yazılmalı");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_is_prompt_under_low_speed_limit() {
    // Çok düşük hız sınırında duraklatma bekleme süresini beklememeli; sınır yeniden
    // başlatmadan sonra da korunmalı ve sürdürme çalışmalı.
    let body = data(2 * 1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let id;
    {
        let eng = engine(&e, |_| {});
        let mut req = new(format!("{base}/lim.bin"));
        req.start_paused = true;
        let d = eng.add(req).await.unwrap();
        id = d.id.clone();
        eng.set_download_limit(&id, 10 * 1024).unwrap();
        eng.start(&id).unwrap();
        wait_status(&eng, &id, &[DownloadStatus::Downloading], 10).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let t = Instant::now();
        eng.pause(&id).unwrap();
        wait_status(&eng, &id, &[DownloadStatus::Paused], 10).await;
        let el = t.elapsed().as_secs_f64();
        assert!(el < 1.0, "duraklatma {el:.2} sn sürdü");
        let d = eng.db().get_download(&id).unwrap();
        assert_eq!(d.speed_limit, 10 * 1024, "hız sınırı kaybolmamalı");
        let segs = eng.db().get_segments(&id).unwrap();
        assert_eq!(segs.iter().map(|s| s.downloaded).sum::<u64>(), d.downloaded);
    }
    let eng = engine(&e, |_| {});
    assert_eq!(eng.db().get_download(&id).unwrap().speed_limit, 10 * 1024, "yeniden açılışta sınır korunmalı");
    eng.set_download_limit(&id, 0).unwrap();
    eng.start(&id).unwrap();
    wait_status(&eng, &id, &[DownloadStatus::Completed, DownloadStatus::Failed], 60).await;
    let d = eng.db().get_download(&id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn speed_limit_holds_with_many_connections() {
    // 8 bağlantıda da toplam hız sınırı aşılmamalı (sınırın ~2 katına çıkan hataya karşı).
    let body = data(8 * 1024 * 1024);
    let (base, _c) = server(body.clone()).await;
    let e = env();
    let eng = engine(&e, |_| {});
    let mut req = new(format!("{base}/r.bin"));
    req.start_paused = true;
    req.connections = Some(8);
    let d = eng.add(req).await.unwrap();
    let limit = 20 * 1024u64;
    eng.set_download_limit(&d.id, limit).unwrap();
    eng.start(&d.id).unwrap();
    wait_status(&eng, &d.id, &[DownloadStatus::Downloading], 10).await;
    let sum = || eng.db().get_segments(&d.id).unwrap().iter().map(|s| s.downloaded).sum::<u64>();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (a, t) = (sum(), Instant::now());
    tokio::time::sleep(Duration::from_secs(5)).await;
    let rate = (sum() - a) as f64 / t.elapsed().as_secs_f64();
    eng.pause(&d.id).unwrap();
    assert!(rate < limit as f64 * 1.3, "hız {rate:.0} B/sn, sınır {limit}");
    assert!(rate > limit as f64 * 0.6, "hız {rate:.0} B/sn, sınır {limit}");
}
