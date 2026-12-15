//! Native Messaging host. Chrome bu süreci başlatır; stdin/stdout üzerinden
//! 4 baytlık (native endian) uzunluk önekli JSON mesajlar alışverişi yapılır.
//! Aşama 5'te masaüstü uygulamasına yerel IPC (Windows named pipe) ile bağlanacak.
//! Şimdilik yalnızca protokol çerçeveleme ve "ping" yanıtı vardır.

use std::io::{self, Read, Write};

const MAX_IN: usize = 4 * 1024 * 1024; // Chrome -> host sınırı 4 GB, biz 4 MB ile sınırlıyoruz.

fn read_message(r: &mut impl Read) -> io::Result<Option<serde_json::Value>> {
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

fn write_message(w: &mut impl Write, v: &serde_json::Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(v)?;
    // Host -> Chrome sınırı 1 MB.
    if bytes.len() > 1024 * 1024 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "yanıt 1 MB sınırını aşıyor"));
    }
    w.write_all(&(bytes.len() as u32).to_ne_bytes())?;
    w.write_all(&bytes)?;
    w.flush()
}

fn main() -> io::Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    while let Some(msg) = read_message(&mut stdin)? {
        let id = msg.get("id").cloned().unwrap_or(serde_json::Value::Null);
        let reply = match msg.get("type").and_then(|t| t.as_str()) {
            Some("ping") => serde_json::json!({ "id": id, "type": "pong", "version": env!("CARGO_PKG_VERSION") }),
            _ => serde_json::json!({ "id": id, "type": "error", "message": "Henüz desteklenmiyor (Aşama 5)" }),
        };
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
        write_message(&mut buf, &serde_json::json!({"type":"ping","id":1})).unwrap();
        let v = read_message(&mut buf.as_slice()).unwrap().unwrap();
        assert_eq!(v["type"], "ping");
    }
}
