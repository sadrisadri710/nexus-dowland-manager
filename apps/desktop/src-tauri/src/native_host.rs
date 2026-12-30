//! Tarayıcı entegrasyonunun kaydı. Uygulama her açılışta native host manifestini
//! yazar ve (Windows'ta) HKCU altındaki tarayıcı kayıt defteri anahtarlarını günceller.
//! Böylece uygulama taşınsa veya güncellense bile tarayıcı doğru köprüyü bulur;
//! yönetici izni gerekmez. Kaldırıcı bu anahtarları siler (windows/hooks.nsh).

use std::path::{Path, PathBuf};

use serde_json::json;

/// Chromium tabanlı tarayıcıların kullanıcı başına kayıt anahtarları.
#[cfg(windows)]
pub const REG_KEYS: &[(&str, &str)] = &[
    ("chrome", r"Software\Google\Chrome\NativeMessagingHosts"),
    ("edge", r"Software\Microsoft\Edge\NativeMessagingHosts"),
    ("brave", r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts"),
    ("chromium", r"Software\Chromium\NativeMessagingHosts"),
];

/// Mağazadaki eklentinin tarayıcılara "harici eklenti" olarak tanıtıldığı anahtarlar
/// (HKCU; yönetici izni gerekmez). Edge ve Brave, Chrome Web Mağazası eklentilerini de kurar.
#[cfg(windows)]
pub const EXTERNAL_EXT_KEYS: &[(&str, &str)] = &[
    ("chrome", r"Software\Google\Chrome\Extensions"),
    ("edge", r"Software\Microsoft\Edge\Extensions"),
    ("brave", r"Software\BraveSoftware\Brave-Browser\Extensions"),
];
#[cfg(windows)]
pub const CHROME_STORE_UPDATE_URL: &str = "https://clients2.google.com/service/update2/crx";
#[cfg(windows)]
pub const EDGE_STORE_UPDATE_URL: &str = "https://edge.microsoft.com/extensionwebstorebase/v1/crx";

/// Tarayıcıya tanıtılacak mağaza eklentisi: (kimlik, güncelleme adresi). Edge'in kendi mağaza
/// kimliği varsa onu, yoksa Chrome Web Mağazası sürümünü kullanır.
#[cfg(windows)]
pub fn external_extension(b: &nexus_core::brand::Brand, browser: &str) -> Option<(String, &'static str)> {
    let edge = b.edge_store_extension_id.trim();
    if browser == "edge" && !edge.is_empty() {
        return Some((edge.to_string(), EDGE_STORE_UPDATE_URL));
    }
    let id = b.store_extension_id.trim();
    (!id.is_empty()).then(|| (id.to_string(), CHROME_STORE_UPDATE_URL))
}

pub fn host_exe() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let name = if cfg!(windows) { "nexus-host.exe" } else { "nexus-host" };
    let p = dir.join(name);
    p.exists().then_some(p)
}

fn manifest(host: &Path) -> serde_json::Value {
    let b = nexus_core::brand::brand();
    json!({
        "name": b.native_host_name,
        "description": format!("{} tarayıcı köprüsü", b.product_name),
        "path": host.display().to_string(),
        "type": "stdio",
        "allowed_origins": b.allowed_extension_ids().iter().map(|id| format!("chrome-extension://{id}/")).collect::<Vec<_>>(),
    })
}

/// macOS'ta tarayıcıların ~/Library/Application Support altındaki klasörleri.
#[cfg(target_os = "macos")]
const MAC_BROWSER_DIRS: &[(&str, &str)] = &[
    ("chrome", "Google/Chrome"),
    ("chromium", "Chromium"),
    ("edge", "Microsoft Edge"),
    ("brave", "BraveSoftware/Brave-Browser"),
];

/// Kaydı yapar; hangi tarayıcılar için yapıldığını döner.
pub fn register(data_dir: &Path) -> Result<Vec<String>, String> {
    let host = host_exe().ok_or("nexus-host bulunamadı (kurulum eksik)")?;
    let b = nexus_core::brand::brand();
    let body = serde_json::to_vec_pretty(&manifest(&host)).map_err(|e| e.to_string())?;
    let mut done = Vec::new();

    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let path = data_dir.join(format!("{}.json", b.native_host_name));
        std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, &body).map_err(|e| format!("Manifest yazılamadı: {e}"))?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for (browser, base) in REG_KEYS {
            let (key, _) = hkcu.create_subkey(format!(r"{base}\{}", b.native_host_name)).map_err(|e| e.to_string())?;
            key.set_value("", &path.display().to_string()).map_err(|e| e.to_string())?;
            done.push(browser.to_string());
        }
        // Mağaza eklentisi: tarayıcı bir sonraki açılışta eklentiyi indirir ve bir kez onay ister.
        // Kullanıcı eklentiyi kaldırırsa tarayıcı bunu hatırlar ve yeniden kurmaz.
        for (browser, base) in EXTERNAL_EXT_KEYS {
            if let Some((id, url)) = external_extension(&b, browser) {
                if let Ok((key, _)) = hkcu.create_subkey(format!(r"{base}\{id}")) {
                    let _ = key.set_value("update_url", &url);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = data_dir;
        let home = dirs::home_dir().ok_or("ev klasörü yok")?;
        let support = home.join("Library/Application Support");
        for (browser, rel) in MAC_BROWSER_DIRS {
            let dir = support.join(rel).join("NativeMessagingHosts");
            if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(dir.join(format!("{}.json", b.native_host_name)), &body).is_ok() {
                done.push(browser.to_string());
            }
        }
        // Mağaza eklentisi (Windows'taki kayıt anahtarlarının macOS karşılığı): tarayıcı bir
        // sonraki açılışta eklentiyi indirir ve bir kez onay ister.
        let id = b.store_extension_id.trim();
        if !id.is_empty() {
            let ext = serde_json::to_vec(&json!({ "external_update_url": "https://clients2.google.com/service/update2/crx" })).map_err(|e| e.to_string())?;
            for (_, rel) in MAC_BROWSER_DIRS {
                let dir = support.join(rel).join("External Extensions");
                if support.join(rel).is_dir() && std::fs::create_dir_all(&dir).is_ok() {
                    let _ = std::fs::write(dir.join(format!("{id}.json")), &ext);
                }
            }
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = data_dir;
        let home = dirs::home_dir().ok_or("ev klasörü yok")?;
        for (browser, rel) in [("chrome", ".config/google-chrome"), ("chromium", ".config/chromium"), ("edge", ".config/microsoft-edge")] {
            let dir = home.join(rel).join("NativeMessagingHosts");
            if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(dir.join(format!("{}.json", b.native_host_name)), &body).is_ok() {
                done.push(browser.to_string());
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_id_is_allowed() {
        let mut b = nexus_core::brand::brand();
        b.store_extension_id = "abcdefghijklmnopabcdefghijklmnop".into();
        let ids = b.allowed_extension_ids();
        assert!(ids.contains(&"abcdefghijklmnopabcdefghijklmnop".to_string()));
        assert!(ids.contains(&b.extension_ids[0]));
    }
    #[test]
    fn manifest_shape() {
        let m = manifest(Path::new("C:\\Program Files\\Nexus\\nexus-host.exe"));
        assert_eq!(m["type"], "stdio");
        assert_eq!(m["name"], "com.nexusdm.host");
        assert!(m["allowed_origins"][0].as_str().unwrap().starts_with("chrome-extension://"));
        assert!(m["allowed_origins"][0].as_str().unwrap().ends_with('/'));
    }
}
