use std::path::PathBuf;

use nexus_core::db::Database;

pub struct AppState {
    pub db: Database,
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
}

impl AppState {
    pub fn init(data_dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(&data_dir)?;
        let db_path = data_dir.join("nexus.db");
        let db = Database::open(&db_path)?;
        tracing::info!("veritabanı: {}", db_path.display());
        Ok(Self { db, data_dir, db_path })
    }

    /// Ayarlarda boş bırakılmışsa sistemin İndirilenler klasörü.
    pub fn default_download_dir(&self) -> PathBuf {
        dirs::download_dir().unwrap_or_else(|| self.data_dir.join("Downloads"))
    }
}
