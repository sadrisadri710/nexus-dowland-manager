//! Komut satırından motoru gerçek bir adresle denemek için:
//! cargo run -p nexus-core --example fetch -- <URL> [bağlantı]
use std::time::{Duration, Instant};

use nexus_core::db::Database;
use nexus_core::engine::{Engine, EngineEvent};
use nexus_core::models::{DownloadStatus, NewDownload};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let url = args.next().expect("kullanım: fetch <URL> [bağlantı]");
    let conns: Option<u32> = args.next().and_then(|s| s.parse().ok());
    let dir = std::env::temp_dir().join("nexus-fetch");
    let db = Database::open(&dir.join("nexus.db")).unwrap();
    let eng = Engine::new(db, dir.join("data"), dir.join("Downloads")).unwrap();
    eng.spawn_background();
    let mut rx = eng.subscribe();
    let d = eng.add(NewDownload { url, file_name: None, save_dir: None, connections: conns, queue_id: None, referrer: None, expected_sha256: None, start_paused: false, source: "cli".into(), cookies: None, user_agent: None, media_kind: None }).await.unwrap();
    println!("{} | boyut: {:?} | Range: {} | bağlantı: {}", d.file_name, d.total_size, d.resumable, d.connections);
    let t = Instant::now();
    loop {
        if let Ok(Ok(EngineEvent::Progress { items, total_speed })) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
            if let Some(p) = items.first() {
                println!("  {:>6.1} MB  {:>7.2} MB/sn  {} aktif bağlantı", p.downloaded as f64 / 1048576.0, total_speed as f64 / 1048576.0, p.active_connections);
            }
        }
        let d = eng.db().get_download(&d.id).unwrap();
        if matches!(d.status, DownloadStatus::Completed | DownloadStatus::Failed) {
            println!("{:?} {:.1} sn | sha256={:?} | hata={:?} | {}/{}", d.status, t.elapsed().as_secs_f64(), d.sha256, d.error, d.save_dir, d.file_name);
            break;
        }
    }
}
