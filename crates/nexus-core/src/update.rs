//! Güncelleme denetimi: GitHub Releases üzerinden en yeni sürümü bulur.
//!
//! Kurulum dosyaları dijital olarak imzalanmadığı için otomatik indirip kurmak yerine
//! kullanıcıya sürüm notlarını ve indirme sayfasını gösteririz (güvenli varsayılan).

use crate::error::{NexusError, Result};
use semver::Version;
use serde::{Deserialize, Serialize};

/// Bu derlemenin sürümü. CI etiketli derlemelerde `NEXUS_BUILD_TAG` (ör. v0.1.0-test.2) gömülür.
pub fn current_version() -> String {
    let tag = option_env!("NEXUS_BUILD_TAG").filter(|t| !t.is_empty()).unwrap_or(env!("CARGO_PKG_VERSION"));
    tag.trim_start_matches('v').to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: Option<String>,
    pub available: bool,
    pub page_url: Option<String>,
    pub installer_url: Option<String>,
    /// GitHub'ın kurulum dosyası için yayımladığı SHA-256 özeti (varsa doğrulanır).
    #[serde(default)]
    pub installer_sha256: Option<String>,
    pub notes: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

fn parse(v: &str) -> Option<Version> {
    Version::parse(v.trim().trim_start_matches('v')).ok()
}

/// `releases` JSON listesinden en yeni uygun sürümü seçer (saf fonksiyon, test edilebilir).
fn pick(current: &str, releases: &[Release], include_pre: bool) -> UpdateInfo {
    let cur = parse(current);
    let best = releases
        .iter()
        .filter(|r| !r.draft && (include_pre || !r.prerelease))
        .filter_map(|r| parse(&r.tag_name).map(|v| (v, r)))
        .max_by(|a, b| a.0.cmp(&b.0));
    let mut info = UpdateInfo {
        current: current.to_string(), latest: None, available: false,
        page_url: None, installer_url: None, installer_sha256: None, notes: None, published_at: None,
    };
    if let Some((v, r)) = best {
        info.available = cur.map(|c| v > c).unwrap_or(true);
        info.latest = Some(v.to_string());
        info.page_url = Some(r.html_url.clone());
        let asset = r.assets.iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
            .or_else(|| r.assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")));
        info.installer_url = asset.map(|a| a.browser_download_url.clone());
        info.installer_sha256 = asset.and_then(|a| a.digest.as_deref()).and_then(|d| d.strip_prefix("sha256:")).map(|s| s.to_ascii_lowercase());
        info.notes = r.body.clone();
        info.published_at = r.published_at.clone();
    }
    info
}

pub async fn check(client: &reqwest::Client, include_pre: bool) -> Result<UpdateInfo> {
    let repo = crate::brand::brand().update_repo;
    if repo.is_empty() {
        return Err(NexusError::Other("Güncelleme denetimi bu derlemede yapılandırılmamış.".into()));
    }
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "nexus-download-manager-updater")
        .send()
        .await
        .map_err(|e| NexusError::Other(format!("Güncelleme sunucusuna ulaşılamadı: {e}")))?;
    if !resp.status().is_success() {
        return Err(NexusError::Other(format!("Güncelleme bilgisi alınamadı (HTTP {}).", resp.status().as_u16())));
    }
    let body = resp.bytes().await.map_err(|e| NexusError::Other(format!("Güncelleme yanıtı okunamadı: {e}")))?;
    let list: Vec<Release> = serde_json::from_slice(&body).map_err(|e| NexusError::Other(format!("Güncelleme yanıtı okunamadı: {e}")))?;
    Ok(pick(&current_version(), &list, include_pre))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, pre: bool) -> Release {
        Release {
            tag_name: tag.into(), html_url: format!("https://x/{tag}"), body: None, draft: false, prerelease: pre,
            published_at: None,
            assets: vec![Asset { name: format!("Nexus Download Manager_{tag}_x64-setup.exe"), browser_download_url: format!("https://x/{tag}.exe"), digest: None }],
        }
    }

    #[test]
    fn picks_newest_and_compares_prerelease() {
        let list = vec![rel("v0.1.0-test.1", true), rel("v0.1.0-test.10", true), rel("v0.1.0-test.2", true)];
        let i = pick("0.1.0-test.2", &list, true);
        assert!(i.available);
        assert_eq!(i.latest.as_deref(), Some("0.1.0-test.10"));
        assert_eq!(i.installer_url.as_deref(), Some("https://x/v0.1.0-test.10.exe"));
        // Kararlı sürümü kullanan, ön sürümleri görmez.
        assert!(!pick("0.1.0", &list, false).available);
        // 0.1.0 > 0.1.0-test.N
        assert!(!pick("0.1.0", &list, true).available);
        assert!(pick("0.1.0", &[rel("v0.2.0", false)], false).available);
    }
}

/// Kurulum dosyasını doğrulamak için SHA-256 (küçük harf onaltılık).
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
