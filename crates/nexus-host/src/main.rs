//! Native Messaging host. Chrome bu süreci başlatır ve stdin/stdout üzerinden
//! 4 baytlık (yerel bayt sıralı) uzunluk önekli JSON mesajlar gönderir.
//! Host her mesajı yerel IPC ile masaüstü uygulamasına iletir; uygulama kapalıysa
//! (yalnızca indirme ekleme / uygulamayı açma isteklerinde) uygulamayı başlatır.
//!
//! Güvenlik: Chrome yalnızca manifestteki `allowed_origins` uzantısının bu süreci
//! başlatmasına izin verir. Host tanımadığı mesaj türlerini uygulamaya iletmez.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nexus_core::ipc;
use serde_json::{json, Value};

/// Chrome → host mesaj sınırı Chrome'da 64 MB; biz 4 MB ile sınırlıyoruz.
const MAX_IN: usize = 4 * 1024 * 1024;
/// Host → Chrome sınırı 1 MB (Chrome kuralı).
const MAX_OUT: usize = 1024 * 1024;
const ALLOWED: [&str; 8] = ["hello", "ping", "status", "add", "open_app", "prefetch", "site_info", "capture_settings"];

fn read_message(r: &mut impl Read) -> io::Result<Option<Value>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let n = u32::from_ne_bytes(len) as usize;
    if n > MAX_IN {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "mesaj çok büyük"));
    }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map(Some).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn write_message(w: &mut impl Write, v: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(v)?;
    if bytes.len() > MAX_OUT {
        // Büyük durum yanıtlarını kırp: yalnızca kimlik ve hata gönder.
        bytes = serde_json::to_vec(&json!({ "id": v.get("id"), "type": "error", "message": "Yanıt 1 MB sınırını aşıyor" }))?;
    }
    w.write_all(&(bytes.len() as u32).to_ne_bytes())?;
    w.write_all(&bytes)?;
    w.flush()
}

/// Masaüstü uygulamasının yolu: önce NEXUS_APP_PATH, sonra host ile aynı klasör.
fn app_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("NEXUS_APP_PATH") {
        return Some(PathBuf::from(p));
    }
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let names: &[&str] = if cfg!(windows) {
        &["nexus-desktop.exe", "Nexus Download Manager.exe"]
    } else {
        &["nexus-desktop", "nexus-download-manager"]
    };
    names.iter().map(|n| dir.join(n)).find(|p| p.exists())
}

struct Bridge {
    endpoint: String,
    client: Option<ipc::Client>,
}

impl Bridge {
    fn connect(&mut self, launch: bool) -> Result<&mut ipc::Client, String> {
        if self.client.is_none() {
            match ipc::Client::connect(&self.endpoint) {
                Ok(c) => self.client = Some(c),
                Err(_) if launch => {
                    let exe = app_path().ok_or("Nexus masaüstü uygulaması bulunamadı. Lütfen yeniden kurun.")?;
                    let mut cmd = std::process::Command::new(&exe);
                    detach(&mut cmd);
                    cmd.arg("--minimized")
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .map_err(|e| format!("Uygulama başlatılamadı: {e}"))?;
                    let t = Instant::now();
                    while t.elapsed() < Duration::from_secs(20) {
                        std::thread::sleep(Duration::from_millis(250));
                        if let Ok(c) = ipc::Client::connect(&self.endpoint) {
                            self.client = Some(c);
                            break;
                        }
                    }
                    if self.client.is_none() {
                        return Err("Uygulama başlatıldı ancak yanıt vermedi.".into());
                    }
                }
                Err(_) => return Err("APP_NOT_RUNNING".into()),
            }
        }
        Ok(self.client.as_mut().unwrap())
    }

    fn forward(&mut self, msg: &Value) -> Value {
        let ty = msg.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let launch = matches!(ty, "add" | "open_app");
        // Bağlantı koptuysa (uygulama yeniden başladıysa) bir kez yeniden dene.
        for attempt in 0..2 {
            let client = match self.connect(launch) {
                Ok(c) => c,
                Err(e) if e == "APP_NOT_RUNNING" => {
                    return match ty {
                        "hello" | "ping" => json!({ "type": "hello", "version": env!("CARGO_PKG_VERSION"), "appRunning": false }),
                        _ => json!({ "type": "error", "code": "APP_NOT_RUNNING", "message": "Nexus masaüstü uygulaması çalışmıyor." }),
                    };
                }
                Err(e) => return json!({ "type": "error", "code": "LAUNCH_FAILED", "message": e }),
            };
            match client.request(msg) {
                Ok(v) => return v,
                Err(_) if attempt == 0 => self.client = None,
                Err(e) => return json!({ "type": "error", "code": "IPC", "message": format!("Uygulamayla bağlantı kesildi: {e}") }),
            }
        }
        unreachable!()
    }
}

fn main() -> io::Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    let mut bridge = Bridge { endpoint: ipc::endpoint_name(), client: None };
    while let Some(msg) = read_message(&mut stdin)? {
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        let ty = msg.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let mut reply = if ALLOWED.contains(&ty) {
            bridge.forward(&msg)
        } else {
            json!({ "type": "error", "message": "Bilinmeyen istek" })
        };
        if let Value::Object(m) = &mut reply {
            m.insert("id".into(), id);
        }
        write_message(&mut stdout, &reply)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_framing() {
        let mut buf = Vec::new();
        write_message(&mut buf, &json!({"type":"ping","id":1})).unwrap();
        let v = read_message(&mut buf.as_slice()).unwrap().unwrap();
        assert_eq!(v["type"], "ping");
    }
    #[test]
    fn rejects_oversized() {
        let mut buf = ((MAX_IN + 1) as u32).to_ne_bytes().to_vec();
        buf.extend_from_slice(b"{}");
        assert!(read_message(&mut buf.as_slice()).is_err());
    }
    #[test]
    fn truncates_large_reply() {
        let mut buf = Vec::new();
        write_message(&mut buf, &json!({"id": 1, "big": "x".repeat(MAX_OUT + 10)})).unwrap();
        let v = read_message(&mut buf.as_slice()).unwrap().unwrap();
        assert_eq!(v["type"], "error");
    }
}

/// Uygulama, Chrome'un host'a verdiği stdin/stdout/stderr borularını miras almamalı;
/// aksi hâlde host kapansa da borular açık kalır ve Chrome bağlantı kopmasını geç fark eder.
#[cfg(windows)]
fn detach(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe {
            let h = GetStdHandle(id);
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(windows))]
fn detach(cmd: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // Ayrı süreç grubu: tarayıcı host'u sonlandırınca uygulama etkilenmesin.
    cmd.process_group(0);
}
