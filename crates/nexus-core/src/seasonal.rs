//! Dönem temaları (yılbaşı, bayramlar…): uygulamanın kendi deposundaki küçük bir listeden okunur.
//!
//! Liste yalnız veri içerir (ad, tarih, renk, görsel adı ve SHA-256'sı); kod, CSS ya da başka
//! sitelere adres kabul edilmez. Görsel yalnız aynı depodan indirilir ve özeti doğrulanır.

use crate::error::{NexusError, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_LIST: usize = 64 * 1024;
const MAX_IMAGE: usize = 4 * 1024 * 1024;
const MAX_DAYS: i64 = 45;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SeasonalTheme {
    pub id: String,
    pub name: String,
    /// Kullanıcıya sorulacak kısa metin, ör. "Yılbaşı teması hazır."
    #[serde(default)]
    pub prompt: Option<String>,
    pub starts: String,
    pub ends: String,
    pub mode: String,
    pub accent: String,
    pub accent2: String,
    pub base: [u8; 3],
    pub image: String,
    pub sha256: String,
    /// Boşsa tüm diller; ör. ["tr"] yalnız Türkçe kullananlara.
    #[serde(default)]
    pub languages: Vec<String>,
    /// Uygulamada hazır süslemeler; bilinmeyenler atılır.
    #[serde(default)]
    pub decorations: Vec<String>,
    /// Dönem boyunca kullanılacak uygulama simgesi (png, en çok 512 KB) ve özeti.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub icon_sha256: Option<String>,
}

fn safe_name(s: &str, exts: &[&str]) -> bool {
    s.len() <= 60
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
        && !s.contains("..")
        && exts.iter().any(|e| s.ends_with(e))
}

fn is_sha(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

pub const DECORATIONS: [&str; 3] = ["santa-hat", "snow-cap", "snowfall"];

#[derive(Deserialize)]
struct List {
    #[serde(default)]
    themes: Vec<SeasonalTheme>,
}

pub(crate) fn base_url() -> Option<String> {
    let repo = crate::brand::brand().update_repo;
    (!repo.is_empty()).then(|| format!("https://raw.githubusercontent.com/{repo}/main/themes"))
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Şema denetimi: geçersiz kayıt sessizce atlanır.
pub fn valid(t: &SeasonalTheme) -> bool {
    let id_ok = !t.id.is_empty() && t.id.len() <= 40 && t.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    let img_ok = safe_name(&t.image, &[".jpg", ".jpeg", ".png", ".webp"]);
    let icon_ok = match (&t.icon, &t.icon_sha256) {
        (None, None) => true,
        (Some(i), Some(h)) => safe_name(i, &[".png"]) && is_sha(h),
        _ => false,
    };
    let dates_ok = match (date(&t.starts), date(&t.ends)) {
        (Some(a), Some(b)) => b >= a && (b - a).num_days() <= MAX_DAYS,
        _ => false,
    };
    id_ok
        && img_ok
        && icon_ok
        && dates_ok
        && !t.name.trim().is_empty()
        && t.name.chars().count() <= 40
        && t.prompt.as_ref().is_none_or(|p| p.chars().count() <= 120)
        && matches!(t.mode.as_str(), "dark" | "light")
        && is_hex_color(&t.accent)
        && is_hex_color(&t.accent2)
        && is_sha(&t.sha256)
}

/// Bugün geçerli olan (ve dile uyan) temalar; kullanıcı aralarından seçer (en çok 4).
pub fn pick_all(list: &[SeasonalTheme], today: NaiveDate, language: &str) -> Vec<SeasonalTheme> {
    list.iter()
        .filter(|t| valid(t))
        .filter(|t| t.languages.is_empty() || t.languages.iter().any(|l| l == language))
        .filter(|t| date(&t.starts).is_some_and(|a| a <= today) && date(&t.ends).is_some_and(|b| today <= b))
        .take(4)
        .cloned()
        .map(|mut t| {
            t.decorations.retain(|d| DECORATIONS.contains(&d.as_str()));
            t
        })
        .collect()
}

/// Bugün geçerli olan (ve dile uyan) ilk tema.
pub fn pick(list: &[SeasonalTheme], today: NaiveDate, language: &str) -> Option<SeasonalTheme> {
    list.iter()
        .filter(|t| valid(t))
        .filter(|t| t.languages.is_empty() || t.languages.iter().any(|l| l == language))
        .find(|t| date(&t.starts).is_some_and(|a| a <= today) && date(&t.ends).is_some_and(|b| today <= b))
        .cloned()
        .map(|mut t| {
            t.decorations.retain(|d| DECORATIONS.contains(&d.as_str()));
            t
        })
}

pub(crate) async fn get_limited(client: &reqwest::Client, url: &str, max: usize) -> Result<Vec<u8>> {
    let resp = client.get(url).header("User-Agent", "nexus-download-manager").send().await
        .map_err(|e| NexusError::Other(format!("Tema listesine ulaşılamadı: {e}")))?;
    if !resp.status().is_success() {
        return Err(NexusError::Other(format!("Tema listesi alınamadı (HTTP {}).", resp.status().as_u16())));
    }
    if resp.content_length().is_some_and(|n| n as usize > max) {
        return Err(NexusError::Other("Tema dosyası çok büyük.".into()));
    }
    let body = resp.bytes().await.map_err(|e| NexusError::Other(format!("Tema okunamadı: {e}")))?;
    if body.len() > max {
        return Err(NexusError::Other("Tema dosyası çok büyük.".into()));
    }
    Ok(body.to_vec())
}

/// Bugün için önerilecek dönem temaları (boş olabilir).
pub async fn active(client: &reqwest::Client, language: &str) -> Result<Vec<SeasonalTheme>> {
    let Some(base) = base_url() else { return Ok(vec![]) };
    let body = get_limited(client, &format!("{base}/seasonal.json"), MAX_LIST).await?;
    let list: List = serde_json::from_slice(&body).map_err(|e| NexusError::Other(format!("Tema listesi okunamadı: {e}")))?;
    Ok(pick_all(&list.themes, chrono::Local::now().date_naive(), language))
}

async fn fetch_verified(client: &reqwest::Client, name: &str, sha: &str, max: usize, cache_dir: &Path) -> Result<(PathBuf, Vec<u8>)> {
    let path = cache_dir.join(name);
    if let Ok(b) = std::fs::read(&path) {
        if crate::update::sha256_hex(&b).eq_ignore_ascii_case(sha) {
            return Ok((path, b));
        }
    }
    let base = base_url().ok_or_else(|| NexusError::Other("Tema deposu yapılandırılmamış.".into()))?;
    let bytes = get_limited(client, &format!("{base}/seasonal/{name}"), max).await?;
    if !crate::update::sha256_hex(&bytes).eq_ignore_ascii_case(sha) {
        return Err(NexusError::Other("Tema dosyası doğrulanamadı.".into()));
    }
    std::fs::create_dir_all(cache_dir)?;
    std::fs::write(&path, &bytes)?;
    Ok((path, bytes))
}

/// Görseli indirir (önbellekte doğrulanmış kopyası varsa onu kullanır) ve özetini denetler.
pub async fn image(client: &reqwest::Client, t: &SeasonalTheme, cache_dir: &Path) -> Result<(PathBuf, Vec<u8>)> {
    if !valid(t) {
        return Err(NexusError::Other("Tema bilgisi geçersiz.".into()));
    }
    fetch_verified(client, &t.image, &t.sha256, MAX_IMAGE, cache_dir).await
}

/// Dönem simgesini indirir ve doğrular (yoksa None).
pub async fn icon(client: &reqwest::Client, t: &SeasonalTheme, cache_dir: &Path) -> Result<Option<Vec<u8>>> {
    match (&t.icon, &t.icon_sha256) {
        (Some(i), Some(h)) if valid(t) => Ok(Some(fetch_verified(client, i, h, 512 * 1024, cache_dir).await?.1)),
        _ => Ok(None),
    }
}

/// Önbellekteki, özeti tutan simge (uygulama açılışında; ağ gerekmez).
pub fn cached_icon(cache_dir: &Path, name: &str, sha: &str) -> Option<Vec<u8>> {
    if !safe_name(name, &[".png"]) || !is_sha(sha) {
        return None;
    }
    std::fs::read(cache_dir.join(name)).ok().filter(|b| crate::update::sha256_hex(b).eq_ignore_ascii_case(sha))
}

/// Önbellekte yalnız bu dönemin görselleri kalır (eskiler yer kaplamasın).
pub fn prune_cache(cache_dir: &Path, keep: &[SeasonalTheme]) {
    if let Ok(rd) = std::fs::read_dir(cache_dir) {
        for e in rd.flatten() {
            let n = e.file_name();
            if !keep.iter().any(|t| n == std::ffi::OsStr::new(&t.image) || t.icon.as_deref().is_some_and(|i| n == std::ffi::OsStr::new(i))) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

pub fn mime_of(name: &str) -> &'static str {
    if name.ends_with(".png") { "image/png" } else if name.ends_with(".webp") { "image/webp" } else { "image/jpeg" }
}

/// Küçük base64 kodlayıcı (veri adresi için).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, a: &str, b: &str) -> SeasonalTheme {
        SeasonalTheme {
            id: id.into(), name: "Yılbaşı".into(), prompt: None, starts: a.into(), ends: b.into(), mode: "dark".into(),
            accent: "#ff4f6d".into(), accent2: "#ffd36b".into(), base: [10, 14, 30], image: format!("{id}.jpg"),
            sha256: "a".repeat(64), languages: vec![], decorations: vec!["santa-hat".into(), "<script>".into()],
            icon: None, icon_sha256: None,
        }
    }

    #[test]
    fn picks_by_date_and_validates() {
        let d = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let list = vec![t("yilbasi-2027", "2026-12-28", "2027-01-05"), t("bayram", "2027-03-19", "2027-03-23")];
        let p = pick(&list, d("2026-12-30"), "tr").unwrap();
        assert_eq!(p.id, "yilbasi-2027");
        assert_eq!(p.decorations, vec!["santa-hat".to_string()], "bilinmeyen süsleme atılır");
        assert_eq!(pick(&list, d("2027-01-06"), "tr"), None);
        let mut bad = t("x", "2026-12-28", "2027-01-05");
        bad.image = "../x.jpg".into();
        assert!(!valid(&bad));
        let mut bad = t("y", "2026-12-28", "2027-01-05");
        bad.accent = "red;}".into();
        assert!(!valid(&bad));
        assert!(!valid(&t("uzun", "2026-01-01", "2026-12-31")), "45 günden uzun dönem reddedilir");
        let mut ic = t("ic", "2026-12-28", "2027-01-05");
        ic.icon = Some("simge.png".into());
        assert!(!valid(&ic), "özetsiz simge reddedilir");
        ic.icon_sha256 = Some("b".repeat(64));
        assert!(valid(&ic));
        ic.icon = Some("../x.png".into());
        assert!(!valid(&ic));
        let mut tr = t("ekim", "2026-12-28", "2027-01-05");
        tr.languages = vec!["tr".into()];
        assert!(pick(&[tr.clone()], d("2026-12-30"), "en").is_none());
        assert!(pick(&[tr], d("2026-12-30"), "tr").is_some());
        let all = pick_all(&[t("a", "2026-12-28", "2027-01-05"), t("b", "2026-12-28", "2027-01-05"), t("c", "2027-03-01", "2027-03-05")], d("2026-12-30"), "tr");
        assert_eq!(all.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
