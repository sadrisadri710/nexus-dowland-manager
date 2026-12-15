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
            NexusError::InvalidUrl(u) => format!("Geçersiz indirme adresi: {u}"),
            NexusError::NotFound(w) => format!("Kayıt bulunamadı: {w}"),
            NexusError::Serde(_) => "Veri biçimi okunamadı.".into(),
            NexusError::Other(m) => m.clone(),
        }
    }
}

pub type Result<T> = std::result::Result<T, NexusError>;
