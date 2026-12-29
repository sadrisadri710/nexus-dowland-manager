//! Uygulama ayarları. Her bölüm `settings` tablosunda ayrı bir anahtar olarak
//! JSON biçiminde saklanır; eksik alanlar varsayılanlarla doldurulur, böylece
//! yeni sürümlerde eklenen ayarlar eski veritabanlarını bozmaz.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralSettings {
    pub launch_on_startup: bool,
    pub run_in_tray: bool,
    pub close_to_tray: bool,
    pub language: String,
    /// "dark" | "light" | "system"
    pub theme: String,
    pub notifications: bool,
    pub notify_on_complete: bool,
    pub notify_on_error: bool,
    /// İndirme sürerken bilgisayarın uykuya geçmesini engelle.
    pub prevent_sleep: bool,
    /// Açılışta yeni sürüm denetle.
    pub check_updates: bool,
    /// Test (ön) sürümlerini de öner.
    pub include_prerelease: bool,
    /// Yılbaşı, bayram gibi dönemlerde geçici tema öner.
    pub seasonal_themes: bool,
}
impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_on_startup: false,
            run_in_tray: true,
            close_to_tray: true,
            language: "tr".into(),
            theme: "dark".into(),
            notifications: true,
            notify_on_complete: true,
            notify_on_error: true,
            prevent_sleep: true,
            check_updates: true,
            include_prerelease: true,
            seasonal_themes: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConnectionSettings {
    /// 1, 2, 4, 8, 16, 32
    pub default_connections: u32,
    pub max_concurrent_downloads: u32,
    pub timeout_secs: u32,
    pub max_retries: u32,
    pub retry_delay_secs: u32,
    pub user_agent: String,
}
impl Default for ConnectionSettings {
    fn default() -> Self {
        Self {
            default_connections: 8,
            max_concurrent_downloads: 3,
            timeout_secs: 30,
            max_retries: 10,
            retry_delay_secs: 5,
            user_agent: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DownloadSettings {
    /// Boşsa sistemin İndirilenler klasörü kullanılır.
    pub default_dir: String,
    /// Boşsa uygulama veri klasörü altındaki "temp".
    pub temp_dir: String,
    pub segmented: bool,
    pub auto_retry: bool,
    pub use_category_folders: bool,
    /// "rename" | "overwrite" | "ask" | "skip"
    pub overwrite_policy: String,
    pub verify_sha256: bool,
    /// "none" | "open_folder" | "open_file"
    pub on_complete: String,
    /// İndirme bitince bildirim + kısa, yumuşak bir ses
    pub alert_on_complete: bool,
}
impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            default_dir: String::new(),
            temp_dir: String::new(),
            segmented: true,
            auto_retry: true,
            use_category_folders: true,
            overwrite_policy: "rename".into(),
            verify_sha256: true,
            on_complete: "alert".into(),
            alert_on_complete: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpeedSettings {
    /// Bayt/sn; 0 = sınırsız.
    pub global_limit: u64,
    pub alt_limit: u64,
    pub alt_enabled: bool,
    /// "HH:MM"; ikisi de doluysa bu aralıkta alternatif profil devreye girer.
    pub alt_start: String,
    pub alt_end: String,
}
impl Default for SpeedSettings {
    fn default() -> Self {
        Self { global_limit: 0, alt_limit: 512 * 1024, alt_enabled: false, alt_start: String::new(), alt_end: String::new() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProxySettings {
    /// "none" | "system" | "http" | "https" | "socks5"
    pub mode: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    /// Parola veritabanında değil işletim sisteminin kimlik kasasında tutulur (Aşama 3).
    pub has_password: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BrowserSettings {
    pub capture_enabled: bool,
    pub capture_extensions: Vec<String>,
    pub excluded_extensions: Vec<String>,
    pub min_capture_size_kb: u64,
    pub ask_before_download: bool,
}
impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            capture_enabled: true,
            capture_extensions: ["zip", "rar", "exe", "msi", "pdf", "mp4", "mkv", "mp3", "iso", "7z", "docx", "xlsx", "pptx", "jpg", "png"]
                .iter().map(|s| s.to_string()).collect(),
            excluded_extensions: vec![],
            min_capture_size_kb: 0,
            ask_before_download: true,
        }
    }
}

/// Video siteleri (YouTube vb.) — yt-dlp ile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VideoSiteSettings {
    pub enabled: bool,
    /// Eksik araçları (yt-dlp, ffmpeg, Deno) resmî kaynaktan indirip kurmaya izin ver.
    pub auto_install: bool,
    /// yt-dlp'yi haftada bir kendiliğinden güncelle (siteler sık değişir).
    pub auto_update: bool,
    /// Boşsa: araçlar klasörü, sonra PATH.
    pub ffmpeg_dir: String,
    /// Varsayılan kalite: "best" veya en çok yükseklik ("1080", "720", ...), "audio" = yalnızca ses.
    pub default_quality: String,
    /// Uzantıdan gelen isteklerde tarayıcı oturumunu (çerezleri) yt-dlp'ye ver: üyelere özel
    /// ("Katıl") veya yaş sınırlı videolar için. Çerezler yalnızca bellekte ve indirme süresince
    /// geçici bir dosyada tutulur.
    pub use_browser_cookies: bool,
}
impl Default for VideoSiteSettings {
    fn default() -> Self {
        Self { enabled: true, auto_install: true, auto_update: true, ffmpeg_dir: String::new(), default_quality: "1080".into(), use_browser_cookies: false }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub general: GeneralSettings,
    pub connection: ConnectionSettings,
    pub download: DownloadSettings,
    pub speed: SpeedSettings,
    pub proxy: ProxySettings,
    pub browser: BrowserSettings,
    pub video_sites: VideoSiteSettings,
}

pub const ALLOWED_CONNECTIONS: [u32; 6] = [1, 2, 4, 8, 16, 32];

impl Settings {
    /// Geçersiz değerleri güvenli sınırlara çeker.
    pub fn sanitize(&mut self) {
        // "Beni uyar" artık "İndirme tamamlanınca" seçeneklerinden biri; eski ayrı anahtar buna taşınır.
        let d = &mut self.download;
        if !matches!(d.on_complete.as_str(), "none" | "alert" | "open_folder" | "open_file") {
            d.on_complete = "alert".into();
        }
        if d.alert_on_complete && d.on_complete == "none" {
            d.on_complete = "alert".into();
        }
        d.alert_on_complete = d.on_complete == "alert";
        let c = &mut self.connection;
        if !ALLOWED_CONNECTIONS.contains(&c.default_connections) {
            c.default_connections = 8;
        }
        c.max_concurrent_downloads = c.max_concurrent_downloads.clamp(1, 20);
        c.timeout_secs = c.timeout_secs.clamp(5, 600);
        c.max_retries = c.max_retries.min(100);
        c.retry_delay_secs = c.retry_delay_secs.clamp(1, 3600);
        if !["rename", "overwrite", "ask", "skip"].contains(&self.download.overwrite_policy.as_str()) {
            self.download.overwrite_policy = "rename".into();
        }
        if !["dark", "light", "system"].contains(&self.general.theme.as_str()) {
            self.general.theme = "dark".into();
        }
        if self.proxy.mode.is_empty() {
            self.proxy.mode = "system".into();
        }
    }
}

#[cfg(test)]
mod on_complete_tests {
    use super::*;
    #[test]
    fn alert_option_migration() {
        let mut s = Settings::default();
        assert_eq!(s.download.on_complete, "alert");
        s.download.on_complete = "none".into();
        s.download.alert_on_complete = true;
        s.sanitize();
        assert_eq!(s.download.on_complete, "alert", "eski ayrı anahtar listeye taşınır");
        s.download.on_complete = "none".into();
        s.download.alert_on_complete = false;
        s.sanitize();
        s.sanitize();
        assert_eq!(s.download.on_complete, "none", "Hiçbir şey yapma kalıcı olmalı");
        s.download.on_complete = "open_folder".into();
        s.download.alert_on_complete = true;
        s.sanitize();
        assert_eq!(s.download.on_complete, "open_folder");
        assert!(!s.download.alert_on_complete);
    }
}
