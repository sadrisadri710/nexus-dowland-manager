//! Yönetici panelinde hazırlanıp depoya konan arayüz ayarı (ad, alt satır, "powered by",
//! yazılar, yerleşim). Yalnız veri içerir: HTML, CSS ya da kod kabul edilmez, her alanın
//! uzunluğu ve izinli değerleri denetlenir. Dosya `themes/arayuz.json` olarak yayımlanır;
//! yayın yetkisi deponun kendisidir (uygulamada parola ya da anahtar yoktur).

use crate::error::{NexusError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const MAX_FILE: usize = 32 * 1024;
pub const FILE_NAME: &str = "arayuz.json";
pub const TOOLBAR: [&str; 6] = ["new", "paste", "search", "speed", "theme", "bell"];
pub const LANGUAGES: [&str; 2] = ["tr", "en"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Brand {
    pub name: String,
    pub subtitle: String,
    pub powered_by: String,
    pub powered_by_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Layout {
    /// "left" ya da "right"; boşsa sol.
    pub sidebar: String,
    pub toolbar: Vec<String>,
    pub toolbar_hidden: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UiConfig {
    pub version: u32,
    pub brand: Brand,
    /// dil → (yazı anahtarı → yazı)
    pub texts: BTreeMap<String, BTreeMap<String, String>>,
    pub layout: Layout,
}

fn plain(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(|c| c.is_control() || c == '<' || c == '>')
}

fn is_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 40 && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

fn is_link(u: &str) -> bool {
    u.is_empty()
        || (u.len() <= 200 && u.starts_with("https://") && u.len() > 8 && !u.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '<' || c == '>'))
}

/// Dosyanın tamamı geçerliyse `true`. Bir alan bile bozuksa dosyanın hepsi yok sayılır.
pub fn valid(c: &UiConfig) -> bool {
    let b = &c.brand;
    let brand_ok = plain(&b.name, 40) && plain(&b.subtitle, 40) && plain(&b.powered_by, 60) && is_link(&b.powered_by_url);
    let texts_ok = c.texts.len() <= LANGUAGES.len()
        && c.texts.iter().all(|(lang, m)| {
            LANGUAGES.contains(&lang.as_str()) && m.len() <= 200 && m.iter().all(|(k, v)| is_key(k) && plain(v, 80))
        });
    let l = &c.layout;
    let uniq = |v: &[String]| v.iter().enumerate().all(|(i, x)| !v[..i].contains(x));
    let layout_ok = matches!(l.sidebar.as_str(), "" | "left" | "right")
        && l.toolbar.iter().all(|x| TOOLBAR.contains(&x.as_str()))
        && uniq(&l.toolbar)
        && l.toolbar_hidden.iter().all(|x| TOOLBAR.contains(&x.as_str()) && x != "new")
        && uniq(&l.toolbar_hidden);
    c.version == 1 && brand_ok && texts_ok && layout_ok
}

pub fn parse(body: &[u8]) -> Option<UiConfig> {
    if body.len() > MAX_FILE {
        return None;
    }
    serde_json::from_slice::<UiConfig>(body).ok().filter(valid)
}

/// Yayındaki ayarı getirir. Ulaşılamazsa son doğrulanan kopya kullanılır; dosya depodan
/// kaldırılmışsa (404) kopya da silinir ve varsayılan görünüme dönülür.
pub async fn fetch(client: &reqwest::Client, cache: &Path) -> Option<UiConfig> {
    let cached = || std::fs::read(cache).ok().and_then(|b| parse(&b));
    let Some(base) = crate::seasonal::base_url() else { return None };
    let resp = match client.get(format!("{base}/{FILE_NAME}")).header("User-Agent", "nexus-download-manager").send().await {
        Ok(r) => r,
        Err(_) => return cached(),
    };
    if resp.status().as_u16() == 404 {
        let _ = std::fs::remove_file(cache);
        return None;
    }
    if !resp.status().is_success() || resp.content_length().is_some_and(|n| n as usize > MAX_FILE) {
        return cached();
    }
    let Ok(body) = resp.bytes().await else { return cached() };
    match parse(&body) {
        Some(c) => {
            if let Some(dir) = cache.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(cache, &body);
            Some(c)
        }
        None => cached(),
    }
}

pub fn cached(cache: &Path) -> Result<Option<UiConfig>> {
    match std::fs::read(cache) {
        Ok(b) => Ok(parse(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(NexusError::Io(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> UiConfig {
        let mut texts = BTreeMap::new();
        texts.insert("tr".into(), BTreeMap::from([("nav.all".to_string(), "Hepsi".to_string())]));
        UiConfig {
            version: 1,
            brand: Brand { name: "Örnek".into(), subtitle: "İndirici".into(), powered_by: "Powered by İmdat".into(), powered_by_url: "https://example.com".into() },
            texts,
            layout: Layout { sidebar: "right".into(), toolbar: vec!["paste".into(), "new".into()], toolbar_hidden: vec!["speed".into()] },
        }
    }

    #[test]
    fn accepts_plain_data() {
        assert!(valid(&sample()));
        let s = serde_json::to_vec(&sample()).unwrap();
        assert_eq!(parse(&s), Some(sample()));
    }

    #[test]
    fn rejects_markup_links_and_unknown_values() {
        let mut c = sample(); c.brand.name = "<img src=x>".into(); assert!(!valid(&c));
        let mut c = sample(); c.brand.powered_by_url = "javascript:alert(1)".into(); assert!(!valid(&c));
        let mut c = sample(); c.brand.powered_by_url = "http://example.com".into(); assert!(!valid(&c));
        let mut c = sample(); c.layout.sidebar = "top".into(); assert!(!valid(&c));
        let mut c = sample(); c.layout.toolbar_hidden = vec!["new".into()]; assert!(!valid(&c));
        let mut c = sample(); c.layout.toolbar = vec!["new".into(), "new".into()]; assert!(!valid(&c));
        let mut c = sample(); c.texts.insert("de".into(), BTreeMap::new()); assert!(!valid(&c));
        let mut c = sample(); c.brand.name = "x".repeat(41); assert!(!valid(&c));
        let mut c = sample(); c.version = 2; assert!(!valid(&c));
        assert_eq!(parse(b"{not json"), None);
    }
}
