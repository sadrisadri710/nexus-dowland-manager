use thiserror::Error;

/// Çekirdek hata tipi. `user_message` kullanıcıya gösterilecek Türkçe metni üretir.
#[derive(Debug, Error)]
pub enum NexusError {
    #[error("veritabanı hatası: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("dosya sistemi hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("ağ hatası: {0}")]
    Network(String),
    #[error("HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("yetersiz disk alanı")]
    DiskFull { needed: u64, available: u64 },
    #[error("sunucudaki dosya değişti")]
    RemoteChanged,
    #[error("geçersiz URL: {0}")]
    InvalidUrl(String),
    #[error("kayıt bulunamadı: {0}")]
    NotFound(String),
    #[error("serileştirme hatası: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("{0}")]
    Other(String),
}

impl NexusError {
    /// Kısa hata kodu (error_logs.code).
    pub fn code(&self) -> String {
        match self {
            NexusError::Database(_) => "DB".into(),
            NexusError::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "ACCESS_DENIED".into(),
            NexusError::Io(_) => "IO".into(),
            NexusError::Network(_) => "NETWORK".into(),
            NexusError::Http { status, .. } => format!("HTTP_{status}"),
            NexusError::DiskFull { .. } => "DISK_FULL".into(),
            NexusError::RemoteChanged => "REMOTE_CHANGED".into(),
            NexusError::InvalidUrl(_) => "INVALID_URL".into(),
            NexusError::NotFound(_) => "NOT_FOUND".into(),
            NexusError::Serde(_) => "SERDE".into(),
            NexusError::Other(_) => "OTHER".into(),
        }
    }

    /// Yeniden denemeye değer mi? (ağ kopması, 5xx, 429, 408)
    pub fn is_transient(&self) -> bool {
        match self {
            NexusError::Network(_) => true,
            NexusError::Http { status, .. } => matches!(status, 408 | 429 | 500..=599),
            NexusError::Io(e) => matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::UnexpectedEof),
            _ => false,
        }
    }

    /// Arayüzde gösterilecek anlaşılır Türkçe mesaj.
    pub fn user_message(&self) -> String {
        match self {
            NexusError::Database(_) => "Veritabanına erişilemedi. Uygulamayı yeniden başlatmayı deneyin.".into(),
            NexusError::Io(e) => match e.kind() {
                std::io::ErrorKind::PermissionDenied => "Klasöre yazma izni yok. Farklı bir kayıt klasörü seçin.".into(),
                std::io::ErrorKind::NotFound => "Dosya veya klasör bulunamadı.".into(),
                _ => format!("Dosya işlemi başarısız oldu: {e}"),
            },
            NexusError::Network(m) => format!("Bağlantı hatası: {m}"),
            NexusError::Http { message, .. } => format!("Sunucu hatası: {message}"),
            NexusError::DiskFull { needed, available } => format!(
                "Diskte yeterli alan yok. Gereken: {} MB, boş: {} MB.",
                needed / 1_048_576,
                available / 1_048_576
            ),
            NexusError::RemoteChanged => "Sunucudaki dosya değişmiş; indirme baştan başlatılmalı.".into(),
            NexusError::InvalidUrl(u) => format!("Geçersiz indirme adresi: {u}"),
            NexusError::NotFound(w) => format!("Kayıt bulunamadı: {w}"),
            NexusError::Serde(_) => "Veri biçimi okunamadı.".into(),
            NexusError::Other(m) => m.clone(),
        }
    }
}

pub type Result<T> = std::result::Result<T, NexusError>;
