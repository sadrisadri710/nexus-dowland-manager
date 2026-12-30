//! "Sorun Bildir": kullanıcının yazdığı iletiyi, kurulum kimliğiyle birlikte aracı sunucuya
//! gönderir. Sunucu iletiyi Telegram'daki gizli gruba aktarır; bot anahtarı uygulamada yoktur.
//!
//! Kurulum kimliği ilk açılışta rastgele üretilir (ör. `NX-7K3F-9Q2M`); ad, bilgisayar adı ya da
//! donanım bilgisi içermez. Yalnız bildirimleri ayırt etmeye yarar, kimlik doğrulaması değildir.

use crate::error::{NexusError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const ID_FILE: &str = "kurulum-kimligi";
pub const MAX_MESSAGE: usize = 2000;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"; // Crockford base32: I, L, O, U yok

pub fn valid_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 12
        && s.starts_with("NX-")
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i < 3 || i == 7 || ALPHABET.contains(c))
}

fn new_id() -> String {
    let bytes = uuid::Uuid::new_v4().into_bytes();
    let c: Vec<char> = bytes.iter().take(8).map(|b| ALPHABET[(*b & 31) as usize] as char).collect();
    format!("NX-{}-{}", c[..4].iter().collect::<String>(), c[4..].iter().collect::<String>())
}

/// Kalıcı kurulum kimliği; yoksa ya da bozuksa yenisini üretip kaydeder.
pub fn install_id(data_dir: &Path) -> String {
    let path = data_dir.join(ID_FILE);
    if let Ok(s) = std::fs::read_to_string(&path) {
        let s = s.trim();
        if valid_id(s) {
            return s.to_string();
        }
    }
    let id = new_id();
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(&path, &id);
    id
}

/// Kimliği yeniler (Hakkında > "Kimliği sıfırla").
pub fn reset_id(data_dir: &Path) -> String {
    let _ = std::fs::remove_file(data_dir.join(ID_FILE));
    install_id(data_dir)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub id: String,
    pub version: String,
    pub os: String,
    /// "hata", "oneri" ya da "diger"
    pub kind: String,
    pub message: String,
    /// Kullanıcının seçip eklediği hata kayıtları (adreslerin sorgu kısmı ayıklanmış olarak).
    #[serde(default)]
    pub errors: Vec<String>,
}

/// Adreslerin `?`/`#` sonrasını (imzalar, oturum anahtarları) ve Windows kullanıcı klasörü adını siler.
pub fn scrub(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_inclusive(char::is_whitespace) {
        let (w, ws) = match word.char_indices().last() {
            Some((i, c)) if c.is_whitespace() => (&word[..i], &word[i..]),
            _ => (word, ""),
        };
        let lower = w.to_ascii_lowercase();
        if lower.contains("://") {
            out.push_str(w.split(['?', '#']).next().unwrap_or(""));
        } else {
            out.push_str(w);
        }
        out.push_str(ws);
    }
    // C:\Users\<ad>\… → C:\Users\…\…
    let mut res = String::new();
    let mut rest = out.as_str();
    while let Some(i) = rest.to_ascii_lowercase().find("\\users\\") {
        let start = i + "\\users\\".len();
        res.push_str(&rest[..start]);
        let tail = &rest[start..];
        let end = tail.find(['\\', ' ', '"', '\'']).unwrap_or(tail.len());
        res.push('…');
        rest = &tail[end..];
    }
    res.push_str(rest);
    res
}

pub fn validate(r: &Report) -> Result<()> {
    let n = r.message.trim().chars().count();
    if n < 5 {
        return Err(NexusError::Other("Lütfen sorunu birkaç kelimeyle anlatın.".into()));
    }
    if n > MAX_MESSAGE {
        return Err(NexusError::Other(format!("İleti en çok {MAX_MESSAGE} karakter olabilir.")));
    }
    if !valid_id(&r.id) || !matches!(r.kind.as_str(), "hata" | "oneri" | "diger") || r.errors.len() > 5 {
        return Err(NexusError::Other("Bildirim hazırlanamadı.".into()));
    }
    Ok(())
}

/// Telegram'a gidecek metnin aynısı: kullanıcıya gönderilmeden önce gösterilir.
pub fn preview(r: &Report) -> String {
    let kind = match r.kind.as_str() { "hata" => "Hata", "oneri" => "Öneri", _ => "Diğer" };
    let mut s = format!("ID: {} · v{} · {}\nTür: {}\n\n{}", r.id, r.version, r.os, kind, r.message.trim());
    if !r.errors.is_empty() {
        s.push_str("\n\nHata kayıtları:");
        for e in &r.errors {
            s.push_str("\n• ");
            s.push_str(&e.chars().take(300).collect::<String>());
        }
    }
    s
}

pub async fn send(client: &reqwest::Client, r: &Report) -> Result<()> {
    validate(r)?;
    let endpoint = crate::brand::brand().report_endpoint;
    if !endpoint.starts_with("https://") {
        return Err(NexusError::Other("Bildirim servisi henüz açılmadı. İletiyi kopyalayıp bize başka yoldan ulaştırabilirsiniz.".into()));
    }
    let body = serde_json::to_vec(r).map_err(|e| NexusError::Other(e.to_string()))?;
    let resp = client.post(&endpoint).header("Content-Type", "application/json").header("User-Agent", "nexus-download-manager").body(body).send().await
        .map_err(|_| NexusError::Other("Bildirim gönderilemedi. İnternet bağlantınızı kontrol edip yeniden deneyin.".into()))?;
    match resp.status().as_u16() {
        200..=299 => Ok(()),
        429 => Err(NexusError::Other("Kısa sürede çok bildirim gönderildi. Biraz sonra yeniden deneyin.".into())),
        _ => Err(NexusError::Other(format!("Bildirim gönderilemedi (sunucu {}). Biraz sonra yeniden deneyin.", resp.status().as_u16()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_stable_and_valid() {
        let dir = std::env::temp_dir().join(format!("nx-id-{}", uuid::Uuid::new_v4()));
        let a = install_id(&dir);
        assert!(valid_id(&a), "{a}");
        assert_eq!(install_id(&dir), a);
        std::fs::write(dir.join(ID_FILE), "bozuk").unwrap();
        let b = install_id(&dir);
        assert!(valid_id(&b) && b != "bozuk");
        assert_ne!(reset_id(&dir), b);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!valid_id("NX-ABCD-EFGI")); // I yok
        assert!(!valid_id("NX-ABCDEFGHJ"));
    }

    #[test]
    fn scrub_removes_query_and_user_name() {
        let s = scrub(r"HTTP 403 https://cdn.example.com/a/b.zip?sig=GIZLI&token=X yolu C:\Users\Ahmet\Downloads\a.zip");
        assert!(!s.contains("GIZLI") && !s.contains("Ahmet"), "{s}");
        assert!(s.contains("https://cdn.example.com/a/b.zip") && s.contains(r"C:\Users\…\Downloads\a.zip"), "{s}");
    }

    #[test]
    fn validates_and_previews() {
        let mut r = Report { id: "NX-7K3F-9Q2M".into(), version: "0.1.0-test.14".into(), os: "Windows 11".into(), kind: "hata".into(), message: "Video inmiyor".into(), errors: vec!["HTTP 404".into()] };
        assert!(validate(&r).is_ok());
        let p = preview(&r);
        assert!(p.starts_with("ID: NX-7K3F-9Q2M · v0.1.0-test.14 · Windows 11"), "{p}");
        r.message = "ab".into(); assert!(validate(&r).is_err());
        r.message = "x".repeat(MAX_MESSAGE + 1); assert!(validate(&r).is_err());
        r.message = "geçerli ileti".into(); r.kind = "<b>".into(); assert!(validate(&r).is_err());
    }
}
