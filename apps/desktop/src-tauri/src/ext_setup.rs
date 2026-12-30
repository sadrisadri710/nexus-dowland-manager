//! Kurulumla gelen tarayıcı eklentisi. Kurulum paketi eklentiyi uygulamanın kaynak
//! klasöründe taşır; uygulama her açılışta onu sabit bir klasöre (veri klasörü altında)
//! kopyalar. Böylece kullanıcı Chrome'da "Paketlenmemiş öğe yükle" ile bu klasörü bir kez
//! seçer; Nexus güncellendikçe eklenti dosyaları da yenilenir (tarayıcı yeniden başlayınca
//! etkinleşir). Mağaza sürümü yayınlandığında kurulum eklentiyi kendisi tanıtır
//! (native_host.rs); bu yol yine de yedek olarak kalır.

use std::path::{Path, PathBuf};

use serde::Serialize;

pub const DIR_NAME: &str = "tarayici-eklentisi";

pub fn target_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR_NAME)
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let p = e.path();
        let name = e.file_name();
        if name == ".gitkeep" {
            continue;
        }
        if e.file_type()?.is_dir() {
            copy_dir(&p, &dst.join(&name))?;
        } else {
            std::fs::copy(&p, dst.join(&name))?;
        }
    }
    Ok(())
}

/// Paketlenmiş eklentiyi hedef klasöre eşitler. Değişiklik yoksa dokunmaz.
pub fn sync(bundled: &Path, data_dir: &Path) -> Result<Option<PathBuf>, String> {
    let src_manifest = bundled.join("manifest.json");
    let Ok(want) = std::fs::read(&src_manifest) else { return Ok(None) }; // geliştirme derlemesi: paket yok
    let dst = target_dir(data_dir);
    let same = std::fs::read(dst.join("manifest.json")).is_ok_and(|have| have == want)
        && files_equal(&bundled.join("background.js"), &dst.join("background.js"));
    if !same {
        // Önce yeni kopya, sonra yer değiştir: tarayıcı yarım bir klasör görmesin.
        let tmp = data_dir.join(format!("{DIR_NAME}.yeni"));
        let _ = std::fs::remove_dir_all(&tmp);
        copy_dir(bundled, &tmp).map_err(|e| format!("Eklenti kopyalanamadı: {e}"))?;
        if dst.exists() {
            // Klasörün içini değiştir (yol aynı kalmalı; tarayıcı bu yolu hatırlıyor).
            for e in std::fs::read_dir(&dst).map_err(|e| e.to_string())?.flatten() {
                let p = e.path();
                let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            }
            copy_dir(&tmp, &dst).map_err(|e| format!("Eklenti güncellenemedi: {e}"))?;
            let _ = std::fs::remove_dir_all(&tmp);
        } else {
            std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
        }
        tracing::info!("tarayıcı eklentisi hazır: {}", dst.display());
    }
    Ok(Some(dst))
}

fn files_equal(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        (Err(_), Err(_)) => true,
        _ => false,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserApp {
    /// "chrome" | "edge" | "brave"
    pub id: String,
    pub name: String,
    pub exe: String,
    /// Eklentiler sayfası adresi.
    pub extensions_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedBrowser {
    pub browser: String,
    pub extension_id: Option<String>,
    pub last_seen: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionSetup {
    /// "Paketlenmemiş öğe yükle" ile seçilecek klasör (yoksa bu derlemede eklenti paketlenmemiş).
    pub path: Option<String>,
    pub browsers: Vec<BrowserApp>,
    pub connected: Vec<ConnectedBrowser>,
    /// Mağaza sürümü tanımlıysa kimliği.
    pub store_extension_id: Option<String>,
}

const KNOWN: &[(&str, &str, &str, &str)] = &[
    ("chrome", "Google Chrome", "chrome.exe", "chrome://extensions/"),
    ("edge", "Microsoft Edge", "msedge.exe", "edge://extensions/"),
    ("brave", "Brave", "brave.exe", "brave://extensions/"),
];

/// Kurulu Chromium tabanlı tarayıcıları bulur.
pub fn detect_browsers() -> Vec<BrowserApp> {
    let mut out = Vec::new();
    for (id, name, exe, url) in KNOWN {
        if let Some(p) = find_exe(exe) {
            out.push(BrowserApp { id: id.to_string(), name: name.to_string(), exe: p.display().to_string(), extensions_url: url.to_string() });
        }
    }
    out
}

#[cfg(windows)]
fn find_exe(exe: &str) -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    let sub = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Ok(k) = RegKey::predef(root).open_subkey(&sub) {
            if let Ok(v) = k.get_value::<String, _>("") {
                let p = PathBuf::from(v.trim_matches('"'));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn find_exe(exe: &str) -> Option<PathBuf> {
    let app = match exe {
        "chrome.exe" => "Google Chrome.app/Contents/MacOS/Google Chrome",
        "msedge.exe" => "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "brave.exe" => "Brave Browser.app/Contents/MacOS/Brave Browser",
        _ => return None,
    };
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(h) = dirs::home_dir() {
        roots.push(h.join("Applications"));
    }
    roots.into_iter().map(|r| r.join(app)).find(|p| p.is_file())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn find_exe(exe: &str) -> Option<PathBuf> {
    let names: &[&str] = match exe {
        "chrome.exe" => &["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"],
        "msedge.exe" => &["microsoft-edge", "microsoft-edge-stable"],
        "brave.exe" => &["brave-browser", "brave"],
        _ => &[],
    };
    names.iter().find_map(|n| nexus_core::engine::tools::which(n))
}

/// Tarayıcının eklentiler sayfasını açar (tarayıcı açıksa yeni sekmede).
pub fn open_extensions_page(browser_id: &str) -> Result<(), String> {
    let b = detect_browsers().into_iter().find(|b| b.id == browser_id).ok_or("Tarayıcı bulunamadı.")?;
    // Tarayıcılar chrome:// ve edge:// adreslerini komut satırından açmaz (boş sekme gelir);
    // bu yüzden yalnızca yeni pencere açılır, adresi arayüz panoya kopyalar.
    std::process::Command::new(&b.exe).arg("--new-window").spawn().map(|_| ()).map_err(|e| format!("Tarayıcı açılamadı: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn syncs_and_updates_in_place() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("res");
        std::fs::create_dir_all(src.join("icons")).unwrap();
        std::fs::write(src.join("manifest.json"), "{\"version\":\"1\"}").unwrap();
        std::fs::write(src.join("background.js"), "a").unwrap();
        std::fs::write(src.join("icons/16.png"), "x").unwrap();
        let data = t.path().join("data");
        let dst = sync(&src, &data).unwrap().unwrap();
        assert_eq!(dst, target_dir(&data));
        assert!(dst.join("icons/16.png").is_file());
        // Yeni sürüm: aynı yol, içerik yenilenir, eski dosya kalmaz.
        std::fs::write(src.join("manifest.json"), "{\"version\":\"2\"}").unwrap();
        std::fs::write(dst.join("eski.js"), "z").unwrap();
        sync(&src, &data).unwrap();
        assert_eq!(std::fs::read_to_string(dst.join("manifest.json")).unwrap(), "{\"version\":\"2\"}");
        assert!(!dst.join("eski.js").exists());
        // Paket yoksa (geliştirme derlemesi) hiçbir şey yapılmaz.
        assert!(sync(&t.path().join("yok"), &data).unwrap().is_none());
    }
}
