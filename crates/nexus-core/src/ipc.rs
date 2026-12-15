//! Masaüstü uygulaması ile native host arasındaki yerel IPC.
//!
//! Windows'ta adlandırılmış boru (`\\.\pipe\nexus-dm-<kullanıcı>`), Linux'ta soyut
//! Unix soketi kullanılır. Varsayılan Windows boru güvenliği yalnızca oluşturan
//! kullanıcıya (ve yöneticilere) yazma izni verir; uzak istemciler reddedilir.
//! Mesajlar satır sonuyla ayrılmış JSON'dur; her satır en fazla 8 MB olabilir.

use std::future::Future;
use std::io::{BufRead, BufReader, Write};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Name, ToNsName};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

use crate::error::{NexusError, Result};

pub const MAX_LINE: usize = 8 * 1024 * 1024;

pub fn endpoint_name() -> String {
    let user: String = whoami::username().chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect();
    format!("nexus-dm-{}.sock", if user.is_empty() { "user".into() } else { user.to_lowercase() })
}

fn name(endpoint: &str) -> std::io::Result<Name<'_>> {
    endpoint.to_ns_name::<GenericNamespaced>()
}

pub type Handler = Arc<dyn Fn(Value) -> Pin<Box<dyn Future<Output = Value> + Send>> + Send + Sync>;

/// IPC sunucusunu başlatır (uygulama tarafı). Her bağlantı ayrı görevde işlenir.
pub async fn serve(endpoint: String, handler: Handler) -> Result<()> {
    use interprocess::local_socket::traits::tokio::Listener as _;
    let listener = ListenerOptions::new()
        .name(name(&endpoint)?)
        .create_tokio()
        .map_err(|e| NexusError::Other(format!("IPC dinleyicisi açılamadı ({endpoint}): {e}")))?;
    tracing::info!("IPC dinleniyor: {endpoint}");
    loop {
        let conn = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("IPC bağlantısı kabul edilemedi: {e}");
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        let handler = handler.clone();
        tokio::spawn(async move {
            let (recv, mut send) = tokio::io::split(conn);
            let mut reader = tokio::io::BufReader::new(recv);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if line.len() > MAX_LINE {
                    break;
                }
                let reply = match serde_json::from_str::<Value>(&line) {
                    Ok(v) => {
                        let id = v.get("id").cloned().unwrap_or(Value::Null);
                        let mut r = handler(v).await;
                        if let Value::Object(m) = &mut r {
                            m.insert("id".into(), id);
                        }
                        r
                    }
                    Err(_) => serde_json::json!({ "type": "error", "message": "Geçersiz mesaj" }),
                };
                let mut out = serde_json::to_vec(&reply).unwrap_or_default();
                out.push(b'\n');
                if send.write_all(&out).await.is_err() {
                    break;
                }
            }
        });
    }
}

/// Eşzamanlı (bloklayan) istemci: native host tarafında kullanılır.
pub struct Client {
    stream: BufReader<interprocess::local_socket::Stream>,
}

impl Client {
    pub fn connect(endpoint: &str) -> std::io::Result<Self> {
        use interprocess::local_socket::traits::Stream as _;
        let stream = interprocess::local_socket::Stream::connect(name(endpoint)?)?;
        Ok(Self { stream: BufReader::new(stream) })
    }

    pub fn request(&mut self, msg: &Value) -> std::io::Result<Value> {
        let mut out = serde_json::to_vec(msg)?;
        out.push(b'\n');
        self.stream.get_mut().write_all(&out)?;
        self.stream.get_mut().flush()?;
        let mut line = String::new();
        if self.stream.read_line(&mut line)? == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::ConnectionAborted, "uygulama bağlantıyı kapattı"));
        }
        serde_json::from_str(&line).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn roundtrip() {
        let ep = format!("nexus-test-{}.sock", std::process::id());
        let h: Handler = Arc::new(|v: Value| Box::pin(async move { serde_json::json!({ "type": "echo", "got": v["type"] }) }));
        tokio::spawn(serve(ep.clone(), h));
        tokio::time::sleep(Duration::from_millis(200)).await;
        let ep2 = ep.clone();
        let r = tokio::task::spawn_blocking(move || {
            let mut c = Client::connect(&ep2).unwrap();
            let a = c.request(&serde_json::json!({"id": 7, "type": "ping"})).unwrap();
            let b = c.request(&serde_json::json!({"id": 8, "type": "status"})).unwrap();
            (a, b)
        })
        .await
        .unwrap();
        assert_eq!(r.0["id"], 7);
        assert_eq!(r.0["got"], "ping");
        assert_eq!(r.1["id"], 8);
    }
}
