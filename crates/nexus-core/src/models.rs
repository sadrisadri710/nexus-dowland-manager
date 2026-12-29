use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    /// Kuyrukta, başlamayı bekliyor.
    Queued,
    /// Dosya bilgileri alınıyor (HEAD/GET).
    Probing,
    Downloading,
    Paused,
    Completed,
    Failed,
    Cancelled,
    /// Zamanlanmış, başlangıç saatini bekliyor.
    Scheduled,
    /// Ağ hatası sonrası yeniden deneme bekleniyor.
    Retrying,
}

impl DownloadStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Probing => "probing",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Scheduled => "scheduled",
            Self::Retrying => "retrying",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "probing" => Self::Probing,
            "downloading" => Self::Downloading,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            "scheduled" => Self::Scheduled,
            "retrying" => Self::Retrying,
            _ => Self::Queued,
        }
    }
    /// Uygulama açıldığında yarım kalmış sayılan durumlar.
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Probing | Self::Downloading | Self::Retrying)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub url: String,
    /// Yönlendirmeler sonrası gerçek adres.
    pub final_url: Option<String>,
    pub file_name: String,
    pub save_dir: String,
    pub category: String,
    pub mime_type: Option<String>,
    /// Bilinmiyorsa None.
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub status: DownloadStatus,
    pub resumable: bool,
    pub connections: u32,
    pub queue_id: Option<String>,
    pub priority: i32,
    /// Bayt/sn; 0 = sınırsız.
    pub speed_limit: u64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub referrer: Option<String>,
    pub expected_sha256: Option<String>,
    pub sha256: Option<String>,
    pub error: Option<String>,
    pub retry_count: u32,
    pub source: String,
    /// "file" | "hls" | "dash"
    #[serde(default = "default_kind")]
    pub media_kind: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDownload {
    pub url: String,
    pub file_name: Option<String>,
    pub save_dir: Option<String>,
    pub connections: Option<u32>,
    pub queue_id: Option<String>,
    pub referrer: Option<String>,
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub start_paused: bool,
    #[serde(default = "default_source")]
    pub source: String,
    /// Tarayıcıdan gelen çerezler: yalnızca bellekte tutulur, veritabanına yazılmaz.
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    /// "file" | "hls" | "dash"
    #[serde(default)]
    pub media_kind: Option<String>,
}
fn default_kind() -> String {
    "file".into()
}
fn default_source() -> String {
    "manual".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub download_id: String,
    pub idx: u32,
    pub start: u64,
    /// Dahil (inclusive) bitiş baytı. Boyut bilinmiyorsa None.
    pub end: Option<u64>,
    pub downloaded: u64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// Küçük harf, noktasız uzantılar.
    pub extensions: Vec<String>,
    pub icon: String,
    pub sort_order: i32,
    pub builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub id: String,
    pub name: String,
    pub max_concurrent: u32,
    /// Bayt/sn; 0 = sınırsız.
    pub speed_limit: u64,
    /// "HH:MM" yerel saat.
    pub start_time: Option<String>,
    pub stop_time: Option<String>,
    /// Pazartesi=1 ... Pazar=7.
    pub days: Vec<u8>,
    pub enabled: bool,
    pub builtin: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishedEntry {
    pub id: i64,
    pub download_id: String,
    pub file_name: String,
    pub status: String,
    pub bytes: u64,
    pub finished_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorLog {
    pub id: i64,
    pub download_id: Option<String>,
    pub code: String,
    pub message: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEvent {
    pub id: i64,
    pub download_id: String,
    pub event: String,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteRule {
    pub id: i64,
    /// Örn. "example.com" veya "*.example.com".
    pub pattern: String,
    /// "exclude" | "force"
    pub action: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: i64,
    /// "start_queue" | "stop_queue" | "start_download" | "speed_profile"
    pub action: String,
    pub target_id: Option<String>,
    /// Tek seferlik için ISO tarih-saat, tekrarlı için "HH:MM".
    pub at: String,
    pub days: Vec<u8>,
    pub enabled: bool,
    pub last_run: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total_completed: u64,
    pub total_bytes: u64,
    pub active: u64,
    pub queued: u64,
    pub failed: u64,
    /// Son 7 gün: (YYYY-MM-DD, bayt)
    pub daily_bytes: Vec<(String, u64)>,
}
