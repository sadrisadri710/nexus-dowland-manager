//! FTP motor testleri: gerçek TCP üzerinde küçük bir FTP sunucusu (PASV, REST, SIZE, MDTM, FEAT).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_core::db::Database;
use nexus_core::engine::Engine;
use nexus_core::models::{DownloadStatus, NewDownload};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

#[derive(Default)]
struct Stats {
    retr: AtomicUsize,
    rest_nonzero: AtomicUsize,
    current: AtomicUsize,
    max_parallel: AtomicUsize,
}

#[derive(Clone, Copy)]
struct Opts {
    rest: bool,
    need_pass: bool,
}

async fn client(s: TcpStream, body: Arc<Vec<u8>>, st: Arc<Stats>, o: Opts) {
    let local = s.local_addr().unwrap();
    let (r, mut w) = s.into_split();
    let mut lines = BufReader::new(r).lines();
    let _ = w.write_all(b"220 Nexus test FTP\r\n").await;
    let mut user = String::new();
    let mut offset = 0usize;
    let mut pasv: Option<TcpListener> = None;
    while let Ok(Some(line)) = lines.next_line().await {
        let (cmd, arg) = line.split_once(' ').map(|(a, b)| (a.to_ascii_uppercase(), b.to_string())).unwrap_or((line.to_ascii_uppercase(), String::new()));
        let reply: String = match cmd.as_str() {
            "USER" => { user = arg; "331 parola\r\n".into() }
            "PASS" => {
                if o.need_pass && !(user == "ali" && arg == "gizli") { "530 giris reddedildi\r\n".into() } else { "230 tamam\r\n".into() }
            }
            "TYPE" => "200 tip\r\n".into(),
            "FEAT" => if o.rest { "211-Ozellikler:\r\n SIZE\r\n MDTM\r\n REST STREAM\r\n211 Son\r\n".into() } else { "211-Ozellikler:\r\n SIZE\r\n211 Son\r\n".into() },
            "SIZE" => if arg.ends_with("yok.bin") { "550 yok\r\n".into() } else { format!("213 {}\r\n", body.len()) },
            "MDTM" => "213 20261201120000\r\n".into(),
            "REST" => {
                if !o.rest { "502 yok\r\n".into() } else {
                    offset = arg.trim().parse().unwrap_or(0);
                    if offset > 0 { st.rest_nonzero.fetch_add(1, Ordering::SeqCst); }
                    format!("350 {offset}\r\n")
                }
            }
            // Gerçek sunucular gibi: IPv6 denetim bağlantısında PASV gelirse bağlantıyı keser.
            "PASV" if local.is_ipv6() => return,
            "EPSV" => {
                let l = TcpListener::bind(std::net::SocketAddr::new(local.ip(), 0)).await.unwrap();
                let p = l.local_addr().unwrap().port();
                pasv = Some(l);
                format!("229 Genisletilmis pasif (|||{p}|)\r\n")
            }
            "PASV" => {
                let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let p = l.local_addr().unwrap().port();
                pasv = Some(l);
                format!("227 Pasif (127,0,0,1,{},{})\r\n", p >> 8, p & 0xff)
            }
            "RETR" => {
                if arg.ends_with("yok.bin") { "550 yok\r\n".into() } else {
                    let Some(l) = pasv.take() else { let _ = w.write_all(b"425 pasv yok\r\n").await; continue };
                    let _ = w.write_all(b"150 gonderiliyor\r\n").await;
                    let (mut data, _) = l.accept().await.unwrap();
                    st.retr.fetch_add(1, Ordering::SeqCst);
                    let cur = st.current.fetch_add(1, Ordering::SeqCst) + 1;
                    st.max_parallel.fetch_max(cur, Ordering::SeqCst);
                    let mut ok = true;
                    for chunk in body[offset.min(body.len())..].chunks(16 * 1024) {
                        if data.write_all(chunk).await.is_err() { ok = false; break; }
                        tokio::time::sleep(Duration::from_millis(8)).await;
                    }
                    st.current.fetch_sub(1, Ordering::SeqCst);
                    drop(data);
                    offset = 0;
                    if ok { "226 bitti\r\n".into() } else { "426 kesildi\r\n".into() }
                }
            }
            "ABOR" => "226 iptal\r\n".into(),
            "QUIT" => { let _ = w.write_all(b"221 gule gule\r\n").await; return; }
            _ => "502 desteklenmiyor\r\n".into(),
        };
        if w.write_all(reply.as_bytes()).await.is_err() { return; }
    }
}

async fn server(body: Arc<Vec<u8>>, o: Opts) -> (String, Arc<Stats>) {
    server_on("127.0.0.1", body, o).await
}

async fn server_on(ip: &str, body: Arc<Vec<u8>>, o: Opts) -> (String, Arc<Stats>) {
    let l = TcpListener::bind((ip, 0)).await.unwrap();
    let port = l.local_addr().unwrap().port();
    let host = if ip.contains(':') { format!("[{ip}]") } else { ip.to_string() };
    let st = Arc::new(Stats::default());
    let st2 = st.clone();
    tokio::spawn(async move {
        loop {
            let (s, _) = l.accept().await.unwrap();
            tokio::spawn(client(s, body.clone(), st2.clone(), o));
        }
    });
    (format!("{host}:{port}"), st)
}

fn data(n: usize) -> Arc<Vec<u8>> {
    Arc::new((0..n).map(|i| ((i * 7 + i / 13) % 253) as u8).collect())
}
fn sha(b: &[u8]) -> String { hex::encode(Sha256::digest(b)) }
fn new(url: String) -> NewDownload {
    NewDownload { url, file_name: None, save_dir: None, connections: None, queue_id: None, referrer: None, expected_sha256: None, start_paused: false, source: "test".into(), cookies: None, user_agent: None, media_kind: None }
}

fn engine(root: &std::path::Path) -> Arc<Engine> {
    let db = Database::open(&root.join("nexus.db")).unwrap();
    let mut s = db.load_settings().unwrap();
    s.connection.retry_delay_secs = 1;
    s.connection.max_retries = 3;
    db.save_settings(&s).unwrap();
    let eng = Engine::new(db, root.join("data"), root.join("Downloads")).unwrap();
    eng.spawn_background();
    eng
}

async fn wait(eng: &Engine, id: &str, secs: u64) -> nexus_core::models::Download {
    let t = Instant::now();
    loop {
        let d = eng.db().get_download(id).unwrap();
        if matches!(d.status, DownloadStatus::Completed | DownloadStatus::Failed) { return d; }
        assert!(t.elapsed() < Duration::from_secs(secs), "zaman aşımı: {:?} {:?}", d.status, d.error);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ftp_segmented_download_with_rest() {
    let body = data(5 * 1024 * 1024 + 321);
    let (addr, st) = server(body.clone(), Opts { rest: true, need_pass: true }).await;
    let dir = tempfile::tempdir().unwrap();
    let eng = engine(dir.path());
    let url = format!("ftp://ali:gizli@{addr}/pub/arsiv%20dosyasi.zip");
    let p = eng.probe(&url, None).await.unwrap();
    assert_eq!(p.total_size, Some(body.len() as u64));
    assert!(p.resumable);
    assert_eq!(p.file_name, "arsiv dosyasi.zip");
    let mut req = new(url);
    req.expected_sha256 = Some(sha(&body));
    let d = eng.add(req).await.unwrap();
    let d = wait(&eng, &d.id, 60).await;
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    let got = std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap();
    assert_eq!(sha(&got), sha(&body));
    assert!(st.max_parallel.load(Ordering::SeqCst) >= 2, "paralel FTP bağlantısı: {}", st.max_parallel.load(Ordering::SeqCst));
    assert!(st.rest_nonzero.load(Ordering::SeqCst) >= 1, "REST ile ofsetli RETR kullanılmalı");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ftp_without_rest_uses_single_connection() {
    let body = data(1024 * 1024 + 5);
    let (addr, st) = server(body.clone(), Opts { rest: false, need_pass: false }).await;
    let dir = tempfile::tempdir().unwrap();
    let eng = engine(dir.path());
    let d = eng.add(new(format!("ftp://{addr}/tek.iso"))).await.unwrap();
    assert!(!d.resumable);
    let d = wait(&eng, &d.id, 60).await;
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
    assert_eq!(st.max_parallel.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ftp_wrong_password_is_reported_in_turkish() {
    let (addr, _) = server(data(10), Opts { rest: true, need_pass: true }).await;
    let dir = tempfile::tempdir().unwrap();
    let eng = engine(dir.path());
    let e = eng.probe(&format!("ftp://ali:yanlis@{addr}/a.zip"), None).await.unwrap_err();
    let m = e.user_message();
    assert!(m.contains("oturum açma reddedildi"), "{m}");
    assert!(!m.contains("yanlis"), "parola mesajda görünmemeli: {m}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ftp_over_ipv6_uses_epsv() {
    if std::net::TcpListener::bind("[::1]:0").is_err() {
        eprintln!("IPv6 yok, test atlandı");
        return;
    }
    let body = data(2 * 1024 * 1024 + 9);
    let (addr, _) = server_on("::1", body.clone(), Opts { rest: true, need_pass: false }).await;
    let dir = tempfile::tempdir().unwrap();
    let eng = engine(dir.path());
    let d = eng.add(new(format!("ftp://{addr}/v6.zip"))).await.unwrap();
    let d = wait(&eng, &d.id, 60).await;
    assert_eq!(d.status, DownloadStatus::Completed, "hata: {:?}", d.error);
    assert_eq!(sha(&std::fs::read(std::path::Path::new(&d.save_dir).join(&d.file_name)).unwrap()), sha(&body));
}
