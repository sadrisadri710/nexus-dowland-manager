//! Video sitesi (yt-dlp) uçtan uca testleri. Gerçek yt-dlp gerekir: `NEXUS_TEST_YTDLP`
//! ortam değişkeni ya da PATH. Bulunamazsa testler atlanır. İnternet gerekmez: yerel
//! sunucudaki HTML sayfası (yt-dlp'nin genel çözümleyicisi) ve ffmpeg ile üretilen DASH kullanılır.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_core::db::Database;
use nexus_core::engine::Engine;
use nexus_core::models::{DownloadStatus, NewDownload};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn ytdlp() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("NEXUS_TEST_YTDLP").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    nexus_core::engine::tools::which("yt-dlp")
}

fn have(cmd: &str) -> bool {
    Command::new(cmd).arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
}

static COOKIES_SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static PAGE_HITS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Range destekli, istenirse yavaş (yol "slow/" ile başlıyorsa) statik sunucu.
async fn server(root: PathBuf) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let root = Arc::new(root);
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let root = root.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/').to_string();
                if let Some(c) = req.lines().find_map(|l| l.strip_prefix("Cookie: ").or_else(|| l.strip_prefix("cookie: "))) {
                    COOKIES_SEEN.lock().unwrap().push(format!("{path} {c}"));
                }
                let bare = path.split('?').next().unwrap_or("").to_string();
                if bare.ends_with(".html") && !req.starts_with("HEAD") {
                    PAGE_HITS.lock().unwrap().push(bare.clone());
                }
                let (slow, file) = match bare.strip_prefix("slow/") { Some(p) => (true, p.to_string()), None => (false, bare.clone()) };
                let Ok(body) = std::fs::read(root.join(&file)) else {
                    let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    return;
                };
                let ct = if file.ends_with(".html") { "text/html; charset=utf-8" } else if file.ends_with(".mpd") { "application/dash+xml" } else { "video/mp4" };
                let range = req.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("range: bytes=").map(str::to_string));
                let (start, end) = match range.as_deref().and_then(|r| r.split_once('-')) {
                    Some((a, b)) => (a.trim().parse::<usize>().unwrap_or(0), b.trim().parse::<usize>().ok().unwrap_or(body.len() - 1).min(body.len() - 1)),
                    None => (0, body.len().saturating_sub(1)),
                };
                let part = &body[start..=end];
                let head = if range.is_some() {
                    format!("HTTP/1.1 206 Partial Content\r\nContent-Type: {ct}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len(), part.len())
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", part.len())
                };
                if s.write_all(head.as_bytes()).await.is_err() { return; }
                if req.starts_with("HEAD") { return; }
                for c in part.chunks(32 * 1024) {
                    if s.write_all(c).await.is_err() { return; }
                    if slow { tokio::time::sleep(Duration::from_millis(50)).await; }
                }
            });
        }
    });
    format!("http://{addr}")
}

struct Env { _dir: tempfile::TempDir, root: PathBuf, eng: Arc<Engine>, base: String }

async fn setup(yt: &Path) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let src = root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    // 8 sn'lik, sesli küçük bir MP4 ve onu gösteren bir HTML sayfası.
    let ok = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25", "-f", "lavfi", "-i", "sine=frequency=440",
               "-t", "8", "-c:v", "libx264", "-preset", "ultrafast", "-b:v", "2M", "-c:a", "aac", "-shortest"])
        .arg(src.join("klip.mp4"))
        .status().unwrap().success();
    assert!(ok);
    std::fs::write(src.join("sayfa.html"), "<!doctype html><html><head><title>Deneme Videosu: Ş/ğ</title></head><body><video controls src=\"klip.mp4\"></video></body></html>").unwrap();
    std::fs::write(src.join("yavas.html"), "<!doctype html><html><head><title>Yavas</title></head><body><video controls src=\"slow/klip.mp4\"></video></body></html>").unwrap();
    let base = server(src).await;

    let tools = root.join("data").join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(yt, tools.join("yt-dlp")).unwrap();
    #[cfg(windows)]
    std::fs::copy(yt, tools.join("yt-dlp.exe")).unwrap();

    let db = Database::open(&root.join("nexus.db")).unwrap();
    let mut s = db.load_settings().unwrap();
    s.video_sites.auto_install = false; // testte internetten araç indirilmesin
    s.video_sites.auto_update = false;
    s.download.use_category_folders = true;
    db.save_settings(&s).unwrap();
    let eng = Engine::new(db, root.join("data"), root.join("Downloads")).unwrap();
    eng.spawn_background();
    Env { _dir: dir, root, eng, base }
}

fn req(url: String, kind: &str, name: Option<&str>) -> NewDownload {
    NewDownload { url, file_name: name.map(str::to_string), save_dir: None, connections: None, queue_id: None, referrer: None, expected_sha256: None, start_paused: false, source: "test".into(), cookies: Some("SID=gizli".into()), user_agent: None, media_kind: Some(kind.into()) }
}

async fn wait(eng: &Engine, id: &str, want: &[DownloadStatus], secs: u64) -> DownloadStatus {
    let t = Instant::now();
    loop {
        let d = eng.db().get_download(id).unwrap();
        if want.contains(&d.status) { return d.status; }
        assert!(t.elapsed() < Duration::from_secs(secs), "zaman aşımı: {:?} {:?}", d.status, d.error);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn sha(p: &Path) -> String { hex::encode(Sha256::digest(std::fs::read(p).unwrap())) }

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn page_video_info_and_download() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { eprintln!("ffmpeg yok, test atlandı"); return; }
    let e = setup(&yt).await;
    let info = e.eng.site_info(&format!("{}/sayfa.html", e.base), None).await.unwrap();
    assert!(info.title.starts_with("Deneme Videosu: Ş/ğ"), "{}", info.title);
    assert!(!info.file_stem.contains('/'));
    assert!(!info.qualities.is_empty());

    let d = e.eng.add(req(format!("{}/sayfa.html", e.base), "site:best", Some(&info.file_stem))).await.unwrap();
    assert_eq!(d.media_kind, "site:best");
    assert_eq!(d.category, "video");
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let d = e.eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert!(d.file_name.ends_with(".mp4"), "{}", d.file_name);
    let out = Path::new(&d.save_dir).join(&d.file_name);
    assert_eq!(sha(&out), sha(&e.root.join("src/klip.mp4")), "dosya birebir aynı olmalı");
    assert!(!e.root.join("data/temp").join(format!("{}.site", d.id)).exists(), "geçici klasör silinmeli");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_and_resume_site_download() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { return; }
    let e = setup(&yt).await;
    let d = e.eng.add(req(format!("{}/yavas.html", e.base), "site:best", Some("Yavas"))).await.unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Downloading], 30).await;
    // İlerleme görünene kadar bekle.
    let t = Instant::now();
    loop {
        let live = e.eng.live_all().0;
        if live.iter().any(|l| l.id == d.id && l.downloaded > 64 * 1024) { break; }
        assert!(t.elapsed() < Duration::from_secs(30), "ilerleme gelmedi");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let t = Instant::now();
    e.eng.pause(&d.id).unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Paused], 10).await;
    assert!(t.elapsed() < Duration::from_secs(3), "duraklatma {:?} sürdü", t.elapsed());
    let paused = e.eng.db().get_download(&d.id).unwrap();
    assert!(paused.downloaded > 0, "duraklatmada ilerleme kaydedilmeli");
    // Duraklatınca arka planda indirme sürmemeli (yt-dlp alt süreçleri de durmalı).
    let work = e.root.join("data/temp").join(format!("{}.site", d.id));
    let size = |w: &Path| -> u64 { std::fs::read_dir(w).map(|r| r.filter_map(|e| e.ok()).map(|e| e.metadata().map(|m| m.len()).unwrap_or(0)).sum()).unwrap_or(0) };
    let before = size(&work);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(size(&work), before, "duraklatmadan sonra veri inmeye devam etti");
    assert!(before < std::fs::metadata(e.root.join("src/klip.mp4")).unwrap().len(), "duraklatma dosya bitmeden olmalı");
    e.eng.start(&d.id).unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 120).await;
    let d = e.eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&Path::new(&d.save_dir).join(&d.file_name)), sha(&e.root.join("src/klip.mp4")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn separate_video_and_audio_are_merged() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") || !have("ffprobe") { return; }
    let e = setup(&yt).await;
    // Ayrı görüntü ve ses izli DASH: yt-dlp ikisini indirip ffmpeg ile birleştirmeli.
    let dash = e.root.join("src");
    let ok = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-i"]).arg(dash.join("klip.mp4"))
        .args(["-map", "0:v", "-map", "0:a", "-c", "copy", "-f", "dash", "-seg_duration", "2"])
        .arg(dash.join("akis.mpd"))
        .status().unwrap().success();
    assert!(ok);
    let info = e.eng.site_info(&format!("{}/akis.mpd", e.base), None).await.unwrap();
    assert!(info.qualities.iter().any(|q| q.id == "180"), "{:?}", info.qualities);
    assert!(info.qualities.iter().any(|q| q.id == "audio"));
    let d = e.eng.add(req(format!("{}/akis.mpd", e.base), "site:720", Some("Birlesik"))).await.unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let d = e.eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    let out = Path::new(&d.save_dir).join(&d.file_name);
    let probe = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0"]).arg(&out).output().unwrap();
    let kinds = String::from_utf8_lossy(&probe.stdout).to_string();
    assert!(kinds.contains("video") && kinds.contains("audio"), "iki iz de olmalı: {kinds}");

    // Yalnızca ses.
    let a = e.eng.add(req(format!("{}/akis.mpd", e.base), "site:audio", Some("Ses"))).await.unwrap();
    assert_eq!(a.category, "music");
    wait(&e.eng, &a.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let a = e.eng.db().get_download(&a.id).unwrap();
    assert_eq!(a.status, DownloadStatus::Completed, "hata: {:?}", a.error);
    let probe = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0"]).arg(Path::new(&a.save_dir).join(&a.file_name)).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&probe.stdout).trim(), "audio");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn browser_session_is_used_only_when_allowed() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { return; }
    let e = setup(&yt).await;
    // Varsayılan: kapalı → sunucu çerez görmemeli.
    let d = e.eng.add(req(format!("{}/sayfa.html?k=1", e.base), "site:best", Some("Kapali"))).await.unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    assert!(!COOKIES_SEEN.lock().unwrap().iter().any(|c| c.contains("k=1")), "izin yokken çerez gönderilmemeli");

    let mut s = e.eng.settings();
    s.video_sites.use_browser_cookies = true;
    e.eng.update_settings(&s).unwrap();
    let d = e.eng.add(req(format!("{}/sayfa.html?k=2", e.base), "site:best", Some("Acik"))).await.unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let d = e.eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert!(COOKIES_SEEN.lock().unwrap().iter().any(|c| c.contains("k=2") && c.contains("SID=gizli")), "{:?}", COOKIES_SEEN.lock().unwrap());
    let work = e.root.join("data/temp").join(format!("{}.site", d.id));
    assert!(!work.exists(), "geçici çerez dosyası silinmeli");
}

/// Önceden alınan bilgi önbellekten gelir ve indirme sayfayı yeniden çözümlemez (IDM hızı).
#[tokio::test]
async fn prefetched_info_is_reused_by_dialog_and_download() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { eprintln!("ffmpeg yok, test atlandı"); return; }
    let e = setup(&yt).await;
    std::fs::copy(e.root.join("src/sayfa.html"), e.root.join("src/onbellek.html")).unwrap();
    let page = format!("{}/onbellek.html", e.base);
    let hits = || PAGE_HITS.lock().unwrap().iter().filter(|p| p.as_str() == "onbellek.html").count();
    e.eng.prefetch_site(page.clone(), None);
    let t = std::time::Instant::now();
    while hits() == 0 && t.elapsed() < Duration::from_secs(30) { tokio::time::sleep(Duration::from_millis(50)).await; }
    // Pencere açılınca: süren isteği bekler, ikinci kez yt-dlp çalıştırmaz.
    let info = e.eng.site_info(&page, None).await.unwrap();
    let t = std::time::Instant::now();
    let again = e.eng.site_info(&page, None).await.unwrap();
    assert!(t.elapsed() < Duration::from_millis(50), "önbellekten gelmeli: {:?}", t.elapsed());
    assert_eq!(again.title, info.title);
    assert_eq!(hits(), 1, "sayfa bir kez çözümlenmeli");

    let d = e.eng.add(req(page.clone(), "site:best", Some(&info.file_stem))).await.unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let d = e.eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(hits(), 1, "indirme sayfayı yeniden çözümlememeli");
    assert_eq!(sha(&Path::new(&d.save_dir).join(&d.file_name)), sha(&e.root.join("src/klip.mp4")));
}

/// Sayfadaki kalite menüsü köprüyü tıkamadan sorar: önce "hazırlanıyor", sonra bilgi.
#[tokio::test]
async fn peek_starts_fetch_and_returns_when_ready() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { eprintln!("ffmpeg yok, test atlandı"); return; }
    let e = setup(&yt).await;
    let page = format!("{}/sayfa.html", e.base);
    assert!(e.eng.site_info_peek(&page, None).is_none(), "ilk sorguda hazırlanıyor olmalı");
    let t = std::time::Instant::now();
    let got = loop {
        if let Some(r) = e.eng.site_info_peek(&page, None) { break r; }
        assert!(t.elapsed() < Duration::from_secs(60), "bilgi gelmedi");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let info = got.unwrap();
    assert!(info.title.starts_with("Deneme Videosu"));
    assert!(!info.qualities.is_empty());
}

/// Kullanıcı hazırlık bitmeden kalite seçerse indirme hazırlığı bekler; sayfa yalnız bir kez çözümlenir.
#[tokio::test]
async fn download_waits_for_inflight_prefetch() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { eprintln!("ffmpeg yok, test atlandı"); return; }
    let e = setup(&yt).await;
    std::fs::copy(e.root.join("src/sayfa.html"), e.root.join("src/suren.html")).unwrap();
    let page = format!("{}/suren.html", e.base);
    let hits = || PAGE_HITS.lock().unwrap().iter().filter(|p| p.as_str() == "suren.html").count();
    e.eng.prefetch_site(page.clone(), None);
    let t = std::time::Instant::now();
    while hits() == 0 && t.elapsed() < Duration::from_secs(30) { tokio::time::sleep(Duration::from_millis(5)).await; }
    // Hazırlık sürerken ekle.
    let d = e.eng.add(req(page.clone(), "site:best", Some("Hızlı seçim"))).await.unwrap();
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let d = e.eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(hits(), 1, "sayfa yalnız bir kez çözümlenmeli");
}

/// Birden çok video içeren sayfa yt-dlp'de liste olarak gelir; videolar seçilip eklenebilir.
#[tokio::test]
async fn playlist_lists_entries() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { eprintln!("ffmpeg yok, test atlandı"); return; }
    let e = setup(&yt).await;
    std::fs::copy(e.root.join("src/klip.mp4"), e.root.join("src/klip2.mp4")).unwrap();
    std::fs::write(e.root.join("src/liste.html"), "<!doctype html><html><head><title>Liste</title></head><body><video controls src=\"klip.mp4\"></video><video controls src=\"klip2.mp4\"></video></body></html>").unwrap();
    let p = e.eng.playlist_info(&format!("{}/liste.html", e.base), None).await.unwrap();
    assert_eq!(p.entries.len(), 2, "{p:?}");
    assert!(p.entries.iter().all(|x| x.url.starts_with("http")));
}

/// Windows'ta yt-dlp hata metni ANSI (geçersiz UTF-8) gelebilir; kullanıcı yine doğru nedeni görmeli.
#[cfg(unix)]
#[tokio::test]
async fn non_utf8_error_text_is_explained() {
    if !have("ffmpeg") { eprintln!("ffmpeg yok, test atlandı"); return; }
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("sahte-yt-dlp");
    std::fs::write(&fake, "#!/bin/sh\nprintf 'ERROR: [youtube] abc: Sign in to confirm you\\222re not a bot\\n' >&2\nexit 1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let e = setup(&fake).await;
    let d = e.eng.add(req("https://www.youtube.com/watch?v=abcdefghijk".into(), "site:720", Some("x"))).await.unwrap();
    assert_eq!(wait(&e.eng, &d.id, &[DownloadStatus::Failed, DownloadStatus::Completed], 30).await, DownloadStatus::Failed);
    let err = e.eng.db().get_download(&d.id).unwrap().error.unwrap_or_default();
    assert!(err.contains("geçici olarak sınırladı"), "{err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn subtitle_is_listed_and_downloaded_as_srt() {
    let Some(yt) = ytdlp() else { eprintln!("yt-dlp yok, test atlandı"); return };
    if !have("ffmpeg") { return; }
    let e = setup(&yt).await;
    std::fs::write(e.root.join("src/alt.vtt"), "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\nMerhaba dünya\n").unwrap();
    std::fs::write(e.root.join("src/altyazi.html"), "<!doctype html><html><head><title>Altyazili</title></head><body><video controls src=\"klip.mp4\"><track kind=\"subtitles\" srclang=\"tr\" label=\"Türkçe\" src=\"alt.vtt\"></video></body></html>").unwrap();
    let url = format!("{}/altyazi.html", e.base);
    let info = e.eng.site_info(&url, None).await.unwrap();
    assert!(info.subtitles.iter().any(|s| s.lang == "tr" && !s.auto), "{:?}", info.subtitles);

    let d = e.eng.add(req(url, "site:sub:tr", Some("Altyazili"))).await.unwrap();
    assert_eq!(d.file_name, "Altyazili.tr.srt");
    wait(&e.eng, &d.id, &[DownloadStatus::Completed, DownloadStatus::Failed], 90).await;
    let d = e.eng.db().get_download(&d.id).unwrap();
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(d.file_name, "Altyazili.tr.srt");
    let text = std::fs::read_to_string(Path::new(&d.save_dir).join(&d.file_name)).unwrap();
    assert!(text.contains("Merhaba dünya") && text.contains("-->"), "{text}");
}
