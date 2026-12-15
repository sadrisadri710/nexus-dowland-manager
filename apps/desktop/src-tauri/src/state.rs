use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use nexus_core::db::Database;
use nexus_core::engine::Engine;

pub struct AppState {
    pub engine: Arc<Engine>,
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub default_download_dir: PathBuf,
    /// "none" | "quit" | "sleep" | "shutdown" — yalnızca bu oturum için (IDM'deki gibi).
    pub after_done: Mutex<String>,
    pub quitting: AtomicBool,
    /// Uzantıdan gelen ve kullanıcı onayı bekleyen indirmeler (çerezler burada kalır).
    pub pending: Mutex<std::collections::HashMap<String, nexus_core::models::NewDownload>>,
}

impl AppState {
    pub fn init(data_dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(&data_dir)?;
        let db_path = data_dir.join("nexus.db");
        let db = Database::open(&db_path)?;
        tracing::info!("veritabanı: {}", db_path.display());
        let default_download_dir = dirs::download_dir().unwrap_or_else(|| data_dir.join("Downloads"));
        let engine = Engine::new(db, data_dir.clone(), default_download_dir.clone())?;
        Ok(Self { engine, data_dir, db_path, default_download_dir, after_done: Mutex::new("none".into()), quitting: AtomicBool::new(false), pending: Mutex::new(Default::default()) })
    }

    pub fn db(&self) -> &Database {
        self.engine.db()
    }
}
