//! DASH uçtan uca testi: ffmpeg ile gerçek bir DASH sunumu (H.264 + AAC, fragmanlı MP4) üretir,
//! yerel HTTP sunucusundan indirir ve çıkan tek MP4'te iki izin de çözülebildiğini ffprobe ile doğrular.
//! ffmpeg kurulu değilse test atlanır.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use nexus_core::db::Database;
use nexus_core::engine::Engine;
use nexus_core::models::{DownloadStatus, NewDownload};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn have(cmd: &str) -> bool {
    Command::new(cmd).arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
}

async fn static_server(root: PathBuf) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let root = root.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/').to_string();
                match std::fs::read(root.join(&path)) {
                    Ok(body) => {
                        let ct = if path.ends_with(".mpd") { "application/dash+xml" } else { "video/mp4" };
                        let h = format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                        let _ = s.write_all(h.as_bytes()).await;
                        let _ = s.write_all(&body).await;
                    }
                    Err(_) => { let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await; }
                }
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dash_video_and_audio_are_muxed_into_one_mp4() {
    if !have("ffmpeg") || !have("ffprobe") {
        eprintln!("ffmpeg yok, DASH testi atlandı");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let ok = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
               "-t", "6", "-c:v", "libx264", "-preset", "ultrafast", "-g", "25", "-c:a", "aac", "-map", "0:v", "-map", "1:a",
               "-f", "dash", "-seg_duration", "1", "-use_template", "1", "-use_timeline", "1"])
        .arg(src.join("manifest.mpd"))
        .status()
        .unwrap()
        .success();
    assert!(ok, "ffmpeg DASH üretemedi");
    let base = static_server(src).await;

    let db = Database::open(&dir.path().join("nexus.db")).unwrap();
    let eng = Engine::new(db, dir.path().join("data"), dir.path().join("Downloads")).unwrap();
    eng.spawn_background();
    let d = eng
        .add(NewDownload { url: format!("{base}/manifest.mpd"), file_name: None, save_dir: None, connections: None, queue_id: None, referrer: None, expected_sha256: None, start_paused: false, source: "test".into(), cookies: None, user_agent: None, media_kind: None })
        .await
        .unwrap();
    assert_eq!(d.media_kind, "dash");
    assert_eq!(d.category, "video");
    let t = Instant::now();
    let d = loop {
        let d = eng.db().get_download(&d.id).unwrap();
        if matches!(d.status, DownloadStatus::Completed | DownloadStatus::Failed) { break d; }
        assert!(t.elapsed() < Duration::from_secs(60), "zaman aşımı");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert!(d.file_name.ends_with(".mp4"));
    let out = std::path::Path::new(&d.save_dir).join(&d.file_name);
    let probe = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0"]).arg(&out).output().unwrap();
    let kinds = String::from_utf8_lossy(&probe.stdout);
    assert!(kinds.contains("video") && kinds.contains("audio"), "iki iz bekleniyordu: {kinds}");
    let decode = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&out).args(["-f", "null", "-"]).output().unwrap();
    assert!(decode.status.success() && decode.stderr.is_empty(), "çözme hatası: {}", String::from_utf8_lossy(&decode.stderr));
}

/// WebM DASH (VP9 + Opus): ffmpeg varsa görüntü ve ses yeniden kodlanmadan tek .webm'de birleşir.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn webm_dash_is_merged_with_ffmpeg() {
    if !have("ffmpeg") || !have("ffprobe") {
        eprintln!("ffmpeg yok, test atlandı");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let ok = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=160x90:rate=15", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
               "-t", "3", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "200k", "-g", "15", "-c:a", "libopus",
               "-map", "0:v", "-map", "1:a", "-f", "dash", "-dash_segment_type", "webm", "-seg_duration", "1", "-use_template", "1", "-use_timeline", "1"])
        .arg(src.join("manifest.mpd"))
        .status()
        .unwrap()
        .success();
    if !ok { eprintln!("ffmpeg WebM DASH üretemedi, test atlandı"); return; }
    let base = static_server(src).await;
    let db = Database::open(&dir.path().join("nexus.db")).unwrap();
    let eng = Engine::new(db, dir.path().join("data"), dir.path().join("Downloads")).unwrap();
    eng.spawn_background();
    let d = eng
        .add(NewDownload { url: format!("{base}/manifest.mpd"), file_name: None, save_dir: None, connections: None, queue_id: None, referrer: None, expected_sha256: None, start_paused: false, source: "test".into(), cookies: None, user_agent: None, media_kind: None })
        .await
        .unwrap();
    let t = Instant::now();
    let d = loop {
        let d = eng.db().get_download(&d.id).unwrap();
        if matches!(d.status, DownloadStatus::Completed | DownloadStatus::Failed) { break d; }
        assert!(t.elapsed() < Duration::from_secs(60), "zaman aşımı");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert!(d.file_name.ends_with(".webm"), "{}", d.file_name);
    let out = std::path::Path::new(&d.save_dir).join(&d.file_name);
    let probe = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_name", "-of", "csv=p=0"]).arg(&out).output().unwrap();
    let codecs = String::from_utf8_lossy(&probe.stdout);
    assert!(codecs.contains("vp9") && codecs.contains("opus"), "iki iz bekleniyordu: {codecs}");
    let extra = std::fs::read_dir(&d.save_dir).unwrap().count();
    assert_eq!(extra, 1, "ayrı ses dosyası kalmamalı");
}
