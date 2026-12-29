//! SQLite kalıcılık katmanı.
//!
//! Tek bir bağlantı `Mutex` içinde tutulur; WAL kipi sayesinde ani kapanmalarda
//! veri kaybı en aza iner. Şema sürümü `PRAGMA user_version` ile yönetilir.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::categories::default_categories;
use crate::error::{NexusError, Result};
use crate::models::*;
use crate::settings::Settings;

const MIGRATIONS: &[&str] = &[
    // v1 — ilk şema
    r#"
    CREATE TABLE downloads (
        id              TEXT PRIMARY KEY,
        url             TEXT NOT NULL,
        final_url       TEXT,
        file_name       TEXT NOT NULL,
        save_dir        TEXT NOT NULL,
        category        TEXT NOT NULL DEFAULT 'other',
        mime_type       TEXT,
        total_size      INTEGER,
        downloaded      INTEGER NOT NULL DEFAULT 0,
        status          TEXT NOT NULL DEFAULT 'queued',
        resumable       INTEGER NOT NULL DEFAULT 0,
        connections     INTEGER NOT NULL DEFAULT 8,
        queue_id        TEXT REFERENCES queues(id) ON DELETE SET NULL,
        priority        INTEGER NOT NULL DEFAULT 0,
        speed_limit     INTEGER NOT NULL DEFAULT 0,
        etag            TEXT,
        last_modified   TEXT,
        referrer        TEXT,
        expected_sha256 TEXT,
        sha256          TEXT,
        error           TEXT,
        retry_count     INTEGER NOT NULL DEFAULT 0,
        source          TEXT NOT NULL DEFAULT 'manual',
        created_at      TEXT NOT NULL,
        updated_at      TEXT NOT NULL,
        completed_at    TEXT
    );
    CREATE INDEX idx_downloads_status ON downloads(status);
    CREATE INDEX idx_downloads_created ON downloads(created_at);

    CREATE TABLE download_segments (
        download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
        idx         INTEGER NOT NULL,
        start       INTEGER NOT NULL,
        end_byte    INTEGER,
        downloaded  INTEGER NOT NULL DEFAULT 0,
        status      TEXT NOT NULL DEFAULT 'pending',
        PRIMARY KEY (download_id, idx)
    );

    CREATE TABLE categories (
        id         TEXT PRIMARY KEY,
        name       TEXT NOT NULL,
        folder     TEXT NOT NULL,
        extensions TEXT NOT NULL DEFAULT '[]',
        icon       TEXT NOT NULL DEFAULT 'folder',
        sort_order INTEGER NOT NULL DEFAULT 0,
        builtin    INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE queues (
        id             TEXT PRIMARY KEY,
        name           TEXT NOT NULL,
        max_concurrent INTEGER NOT NULL DEFAULT 3,
        speed_limit    INTEGER NOT NULL DEFAULT 0,
        start_time     TEXT,
        stop_time      TEXT,
        days           TEXT NOT NULL DEFAULT '[]',
        enabled        INTEGER NOT NULL DEFAULT 1,
        builtin        INTEGER NOT NULL DEFAULT 0,
        sort_order     INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE queue_items (
        queue_id    TEXT NOT NULL REFERENCES queues(id) ON DELETE CASCADE,
        download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
        position    INTEGER NOT NULL,
        PRIMARY KEY (queue_id, download_id)
    );

    CREATE TABLE settings (
        key        TEXT PRIMARY KEY,
        value      TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );

    CREATE TABLE browser_integrations (
        browser        TEXT PRIMARY KEY,
        enabled        INTEGER NOT NULL DEFAULT 1,
        extension_id   TEXT,
        last_seen      TEXT,
        version        TEXT
    );

    CREATE TABLE download_history (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        download_id TEXT NOT NULL,
        event       TEXT NOT NULL,
        detail      TEXT,
        bytes       INTEGER NOT NULL DEFAULT 0,
        created_at  TEXT NOT NULL
    );
    CREATE INDEX idx_history_download ON download_history(download_id);
    CREATE INDEX idx_history_created ON download_history(created_at);

    CREATE TABLE error_logs (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        download_id TEXT,
        code        TEXT NOT NULL,
        message     TEXT NOT NULL,
        created_at  TEXT NOT NULL
    );

    CREATE TABLE schedules (
        id        INTEGER PRIMARY KEY AUTOINCREMENT,
        action    TEXT NOT NULL,
        target_id TEXT,
        at        TEXT NOT NULL,
        days      TEXT NOT NULL DEFAULT '[]',
        enabled   INTEGER NOT NULL DEFAULT 1,
        last_run  TEXT
    );

    CREATE TABLE site_rules (
        id      INTEGER PRIMARY KEY AUTOINCREMENT,
        pattern TEXT NOT NULL UNIQUE,
        action  TEXT NOT NULL CHECK (action IN ('exclude','force')),
        enabled INTEGER NOT NULL DEFAULT 1
    );
    "#,
    // v2 — medya türü (HLS akışları)
    r#"ALTER TABLE downloads ADD COLUMN media_kind TEXT NOT NULL DEFAULT 'file';"#,
    // v3: .bin genel bir ikili dosya uzantısı; "Oyunlar" yerine "Diğer"e düşsün (kullanıcı değiştirmediyse).
    r#"UPDATE categories SET extensions='["iso","cue","nsp","xci"]' WHERE id='game' AND extensions='["iso","bin","cue","nsp","xci"]';"#,
    // v4: Geçmiş, indirme listesinden bağımsız (listeden silmek geçmişi, geçmişi temizlemek listeyi etkilemesin)
    r#"
    CREATE TABLE finished_log (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        download_id TEXT NOT NULL,
        file_name   TEXT NOT NULL,
        status      TEXT NOT NULL,
        bytes       INTEGER NOT NULL DEFAULT 0,
        finished_at TEXT NOT NULL
    );
    CREATE INDEX idx_finished_at ON finished_log(finished_at);
    INSERT INTO finished_log (download_id,file_name,status,bytes,finished_at)
        SELECT id,file_name,status,downloaded,COALESCE(completed_at,updated_at) FROM downloads
        WHERE status IN ('completed','failed','cancelled') ORDER BY COALESCE(completed_at,updated_at);
    "#,
];

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}
fn parse_ts(s: String) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(&s).map(|d| d.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now())
}
fn parse_ts_opt(s: Option<String>) -> Option<DateTime<Utc>> {
    s.map(parse_ts)
}
fn json_vec<T: serde::de::DeserializeOwned>(s: String) -> Vec<T> {
    serde_json::from_str(&s).unwrap_or_default()
}

const DOWNLOAD_COLS: &str = "id,url,final_url,file_name,save_dir,category,mime_type,total_size,downloaded,status,resumable,connections,queue_id,priority,speed_limit,etag,last_modified,referrer,expected_sha256,sha256,error,retry_count,source,created_at,updated_at,completed_at,media_kind";

fn row_to_download(r: &Row) -> rusqlite::Result<Download> {
    Ok(Download {
        id: r.get(0)?,
        url: r.get(1)?,
        final_url: r.get(2)?,
        file_name: r.get(3)?,
        save_dir: r.get(4)?,
        category: r.get(5)?,
        mime_type: r.get(6)?,
        total_size: r.get::<_, Option<i64>>(7)?.map(|v| v as u64),
        downloaded: r.get::<_, i64>(8)? as u64,
        status: DownloadStatus::parse(&r.get::<_, String>(9)?),
        resumable: r.get(10)?,
        connections: r.get(11)?,
        queue_id: r.get(12)?,
        priority: r.get(13)?,
        speed_limit: r.get::<_, i64>(14)? as u64,
        etag: r.get(15)?,
        last_modified: r.get(16)?,
        referrer: r.get(17)?,
        expected_sha256: r.get(18)?,
        sha256: r.get(19)?,
        error: r.get(20)?,
        retry_count: r.get(21)?,
        source: r.get(22)?,
        created_at: parse_ts(r.get(23)?),
        updated_at: parse_ts(r.get(24)?),
        completed_at: parse_ts_opt(r.get(25)?),
        media_kind: r.get(26)?,
    })
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let db = Self { conn: Arc::new(Mutex::new(conn)) };
        db.migrate()?;
        db.seed()?;
        db.recover_interrupted()?;
        Ok(db)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // Zehirlenmiş kilit, başka bir iş parçacığının panik yaptığı anlamına gelir;
        // bağlantı yine de tutarlıdır (SQLite işlemleri atomik).
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.lock();
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
            tracing::info!("veritabanı şeması v{} uygulandı", i + 1);
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.lock().pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    fn seed(&self) -> Result<()> {
        let conn = self.lock();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0))?;
        if n == 0 {
            for c in default_categories() {
                conn.execute(
                    "INSERT INTO categories (id,name,folder,extensions,icon,sort_order,builtin) VALUES (?1,?2,?3,?4,?5,?6,1)",
                    params![c.id, c.name, c.folder, serde_json::to_string(&c.extensions)?, c.icon, c.sort_order],
                )?;
            }
        }
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM queues", [], |r| r.get(0))?;
        if n == 0 {
            conn.execute(
                "INSERT INTO queues (id,name,max_concurrent,builtin,sort_order) VALUES ('main','Genel indirmeler',3,1,0)",
                [],
            )?;
        }
        Ok(())
    }

    /// Uygulama beklenmedik şekilde kapandıysa "indiriliyor" görünen kayıtları
    /// duraklatılmış olarak işaretler; parça ilerlemeleri korunur.
    fn recover_interrupted(&self) -> Result<usize> {
        let conn = self.lock();
        let n = conn.execute(
            "UPDATE downloads SET status='paused', updated_at=?1 WHERE status IN ('probing','downloading','retrying')",
            params![now()],
        )?;
        if n > 0 {
            tracing::warn!("{n} yarım kalmış indirme duraklatıldı olarak işaretlendi");
        }
        Ok(n)
    }

    // ---------- downloads ----------

    pub fn insert_download(&self, d: &Download) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            &format!("INSERT INTO downloads ({DOWNLOAD_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27)"),
            params![
                d.id, d.url, d.final_url, d.file_name, d.save_dir, d.category, d.mime_type,
                d.total_size.map(|v| v as i64), d.downloaded as i64, d.status.as_str(), d.resumable,
                d.connections, d.queue_id, d.priority, d.speed_limit as i64, d.etag, d.last_modified,
                d.referrer, d.expected_sha256, d.sha256, d.error, d.retry_count, d.source,
                d.created_at.to_rfc3339(), d.updated_at.to_rfc3339(), d.completed_at.map(|t| t.to_rfc3339()),
                d.media_kind,
            ],
        )?;
        Ok(())
    }

    pub fn set_speed_limit(&self, id: &str, bytes_per_sec: u64) -> Result<()> {
        let n = self.lock().execute("UPDATE downloads SET speed_limit=?2, updated_at=?3 WHERE id=?1", params![id, bytes_per_sec as i64, now()])?;
        if n == 0 {
            return Err(NexusError::NotFound(id.into()));
        }
        Ok(())
    }

    /// Tüm alanları günceller (updated_at otomatik). Hız sınırı hariç: o kullanıcıya aittir ve
    /// çalışan bir işin eski kopyası onu ezmemeli; `set_speed_limit` ile değişir.
    pub fn update_download(&self, d: &Download) -> Result<()> {
        let conn = self.lock();
        let n = conn.execute(
            "UPDATE downloads SET url=?2,final_url=?3,file_name=?4,save_dir=?5,category=?6,mime_type=?7,total_size=?8,
             downloaded=?9,status=?10,resumable=?11,connections=?12,queue_id=?13,priority=?14,etag=?15,
             last_modified=?16,referrer=?17,expected_sha256=?18,sha256=?19,error=?20,retry_count=?21,updated_at=?22,completed_at=?23
             WHERE id=?1",
            params![
                d.id, d.url, d.final_url, d.file_name, d.save_dir, d.category, d.mime_type,
                d.total_size.map(|v| v as i64), d.downloaded as i64, d.status.as_str(), d.resumable,
                d.connections, d.queue_id, d.priority, d.etag, d.last_modified,
                d.referrer, d.expected_sha256, d.sha256, d.error, d.retry_count, now(),
                d.completed_at.map(|t| t.to_rfc3339()),
            ],
        )?;
        if n == 0 {
            return Err(NexusError::NotFound(d.id.clone()));
        }
        Ok(())
    }

    pub fn set_status(&self, id: &str, status: DownloadStatus, error: Option<&str>) -> Result<()> {
        let conn = self.lock();
        let completed = (status == DownloadStatus::Completed).then(now);
        conn.execute(
            "UPDATE downloads SET status=?2, error=?3, updated_at=?4, completed_at=COALESCE(?5, completed_at) WHERE id=?1",
            params![id, status.as_str(), error, now(), completed],
        )?;
        Ok(())
    }

    /// Tahmini/öğrenilen toplam boyut (video siteleri: duraklatınca "Bilinmiyor" görünmesin).
    pub fn set_total_size(&self, id: &str, total: u64) -> Result<()> {
        self.lock().execute(
            "UPDATE downloads SET total_size=?2, updated_at=?3 WHERE id=?1",
            params![id, total as i64, now()],
        )?;
        Ok(())
    }

    pub fn set_progress(&self, id: &str, downloaded: u64) -> Result<()> {
        self.lock().execute(
            "UPDATE downloads SET downloaded=?2, updated_at=?3 WHERE id=?1",
            params![id, downloaded as i64, now()],
        )?;
        Ok(())
    }

    pub fn get_download(&self, id: &str) -> Result<Download> {
        let conn = self.lock();
        conn.query_row(&format!("SELECT {DOWNLOAD_COLS} FROM downloads WHERE id=?1"), [id], row_to_download)
            .optional()?
            .ok_or_else(|| NexusError::NotFound(id.into()))
    }

    pub fn list_downloads(&self) -> Result<Vec<Download>> {
        let conn = self.lock();
        let mut st = conn.prepare(&format!("SELECT {DOWNLOAD_COLS} FROM downloads ORDER BY created_at DESC"))?;
        let rows = st.query_map([], row_to_download)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_download(&self, id: &str) -> Result<()> {
        self.lock().execute("DELETE FROM downloads WHERE id=?1", [id])?;
        Ok(())
    }

    // ---------- segments ----------

    pub fn replace_segments(&self, download_id: &str, segs: &[Segment]) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM download_segments WHERE download_id=?1", [download_id])?;
        for s in segs {
            tx.execute(
                "INSERT INTO download_segments (download_id,idx,start,end_byte,downloaded,status) VALUES (?1,?2,?3,?4,?5,?6)",
                params![download_id, s.idx, s.start as i64, s.end.map(|v| v as i64), s.downloaded as i64, s.status],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Parça ilerlemelerini tek işlemde kaydeder (periyodik kontrol noktası).
    pub fn checkpoint_segments(&self, download_id: &str, segs: &[Segment], total_downloaded: u64) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        // Dinamik bölmede yeni parçalar oluşur: güncelle veya ekle.
        for s in segs {
            tx.execute(
                "INSERT INTO download_segments (download_id,idx,start,end_byte,downloaded,status) VALUES (?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(download_id,idx) DO UPDATE SET end_byte=excluded.end_byte, downloaded=excluded.downloaded, status=excluded.status",
                params![download_id, s.idx, s.start as i64, s.end.map(|v| v as i64), s.downloaded as i64, s.status],
            )?;
        }
        tx.execute(
            "UPDATE downloads SET downloaded=?2, updated_at=?3 WHERE id=?1",
            params![download_id, total_downloaded as i64, now()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_segments(&self, download_id: &str) -> Result<Vec<Segment>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT download_id,idx,start,end_byte,downloaded,status FROM download_segments WHERE download_id=?1 ORDER BY idx",
        )?;
        let rows = st.query_map([download_id], |r| {
            Ok(Segment {
                download_id: r.get(0)?,
                idx: r.get(1)?,
                start: r.get::<_, i64>(2)? as u64,
                end: r.get::<_, Option<i64>>(3)?.map(|v| v as u64),
                downloaded: r.get::<_, i64>(4)? as u64,
                status: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---------- categories ----------

    pub fn list_categories(&self) -> Result<Vec<Category>> {
        let conn = self.lock();
        let mut st = conn.prepare("SELECT id,name,folder,extensions,icon,sort_order,builtin FROM categories ORDER BY sort_order")?;
        let rows = st.query_map([], |r| {
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
                folder: r.get(2)?,
                extensions: json_vec(r.get(3)?),
                icon: r.get(4)?,
                sort_order: r.get(5)?,
                builtin: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn upsert_category(&self, c: &Category) -> Result<()> {
        let exts: Vec<String> = c.extensions.iter().map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase()).filter(|e| !e.is_empty()).collect();
        self.lock().execute(
            "INSERT INTO categories (id,name,folder,extensions,icon,sort_order,builtin) VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, folder=excluded.folder, extensions=excluded.extensions,
             icon=excluded.icon, sort_order=excluded.sort_order",
            params![c.id, c.name, c.folder, serde_json::to_string(&exts)?, c.icon, c.sort_order, c.builtin],
        )?;
        Ok(())
    }

    pub fn delete_category(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        let builtin: Option<bool> = conn.query_row("SELECT builtin FROM categories WHERE id=?1", [id], |r| r.get(0)).optional()?;
        if builtin == Some(true) {
            return Err(NexusError::Other("Yerleşik kategoriler silinemez.".into()));
        }
        conn.execute("DELETE FROM categories WHERE id=?1", [id])?;
        Ok(())
    }

    // ---------- queues ----------

    pub fn list_queues(&self) -> Result<Vec<Queue>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT id,name,max_concurrent,speed_limit,start_time,stop_time,days,enabled,builtin,sort_order FROM queues ORDER BY sort_order, name",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Queue {
                id: r.get(0)?,
                name: r.get(1)?,
                max_concurrent: r.get(2)?,
                speed_limit: r.get::<_, i64>(3)? as u64,
                start_time: r.get(4)?,
                stop_time: r.get(5)?,
                days: json_vec(r.get(6)?),
                enabled: r.get(7)?,
                builtin: r.get(8)?,
                sort_order: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn upsert_queue(&self, q: &Queue) -> Result<()> {
        self.lock().execute(
            "INSERT INTO queues (id,name,max_concurrent,speed_limit,start_time,stop_time,days,enabled,builtin,sort_order)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, max_concurrent=excluded.max_concurrent,
             speed_limit=excluded.speed_limit, start_time=excluded.start_time, stop_time=excluded.stop_time,
             days=excluded.days, enabled=excluded.enabled, sort_order=excluded.sort_order",
            params![q.id, q.name, q.max_concurrent.max(1), q.speed_limit as i64, q.start_time, q.stop_time,
                    serde_json::to_string(&q.days)?, q.enabled, q.builtin, q.sort_order],
        )?;
        Ok(())
    }

    pub fn delete_queue(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        let builtin: Option<bool> = conn.query_row("SELECT builtin FROM queues WHERE id=?1", [id], |r| r.get(0)).optional()?;
        if builtin == Some(true) {
            return Err(NexusError::Other("Ana kuyruk silinemez.".into()));
        }
        conn.execute("UPDATE downloads SET queue_id='main' WHERE queue_id=?1", [id])?;
        conn.execute("DELETE FROM queues WHERE id=?1", [id])?;
        Ok(())
    }

    // ---------- settings ----------

    pub fn load_settings(&self) -> Result<Settings> {
        let conn = self.lock();
        let mut st = conn.prepare("SELECT key, value FROM settings")?;
        let mut obj = serde_json::Map::new();
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (k, v) = row?;
            if let Ok(val) = serde_json::from_str(&v) {
                obj.insert(k, val);
            }
        }
        let mut s: Settings = serde_json::from_value(serde_json::Value::Object(obj)).unwrap_or_default();
        s.sanitize();
        Ok(s)
    }

    pub fn save_settings(&self, s: &Settings) -> Result<Settings> {
        let mut s = s.clone();
        s.sanitize();
        let value = serde_json::to_value(&s)?;
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        if let serde_json::Value::Object(map) = value {
            for (k, v) in map {
                tx.execute(
                    "INSERT INTO settings (key,value,updated_at) VALUES (?1,?2,?3)
                     ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
                    params![k, v.to_string(), now()],
                )?;
            }
        }
        tx.commit()?;
        Ok(s)
    }

    // ---------- history & errors ----------

    pub fn add_history(&self, download_id: &str, event: &str, detail: Option<&str>, bytes: u64) -> Result<()> {
        self.lock().execute(
            "INSERT INTO download_history (download_id,event,detail,bytes,created_at) VALUES (?1,?2,?3,?4,?5)",
            params![download_id, event, detail, bytes as i64, now()],
        )?;
        Ok(())
    }

    pub fn history_for(&self, download_id: &str) -> Result<Vec<HistoryEvent>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT id,download_id,event,detail,created_at FROM download_history WHERE download_id=?1 ORDER BY id",
        )?;
        let rows = st.query_map([download_id], |r| {
            Ok(HistoryEvent { id: r.get(0)?, download_id: r.get(1)?, event: r.get(2)?, detail: r.get(3)?, created_at: parse_ts(r.get(4)?) })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn log_error(&self, download_id: Option<&str>, code: &str, message: &str) -> Result<()> {
        self.lock().execute(
            "INSERT INTO error_logs (download_id,code,message,created_at) VALUES (?1,?2,?3,?4)",
            params![download_id, code, message, now()],
        )?;
        Ok(())
    }

    /// Biten (tamamlanan/başarısız/iptal) indirmeyi geçmişe yazar.
    pub fn log_finished(&self, download_id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO finished_log (download_id,file_name,status,bytes,finished_at)
             SELECT id,file_name,status,downloaded,?2 FROM downloads WHERE id=?1",
            params![download_id, now()],
        )?;
        Ok(())
    }

    pub fn finished_log(&self, limit: u32) -> Result<Vec<FinishedEntry>> {
        let conn = self.lock();
        let mut st = conn.prepare("SELECT id,download_id,file_name,status,bytes,finished_at FROM finished_log ORDER BY id DESC LIMIT ?1")?;
        let rows = st.query_map(params![limit], |r| {
            Ok(FinishedEntry { id: r.get(0)?, download_id: r.get(1)?, file_name: r.get(2)?, status: r.get(3)?, bytes: r.get::<_, i64>(4)? as u64, finished_at: parse_ts(r.get(5)?) })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Yalnız geçmiş listesini temizler; indirmeler ve Genel Bakış grafiği etkilenmez.
    pub fn clear_finished_log(&self) -> Result<usize> {
        Ok(self.lock().execute("DELETE FROM finished_log", [])?)
    }

    pub fn clear_errors(&self) -> Result<usize> {
        Ok(self.lock().execute("DELETE FROM error_logs", [])?)
    }

    pub fn errors_for(&self, download_id: Option<&str>, limit: u32) -> Result<Vec<ErrorLog>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT id,download_id,code,message,created_at FROM error_logs
             WHERE (?1 IS NULL OR download_id=?1) ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![download_id, limit], |r| {
            Ok(ErrorLog { id: r.get(0)?, download_id: r.get(1)?, code: r.get(2)?, message: r.get(3)?, created_at: parse_ts(r.get(4)?) })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---------- site rules ----------

    pub fn list_site_rules(&self) -> Result<Vec<SiteRule>> {
        let conn = self.lock();
        let mut st = conn.prepare("SELECT id,pattern,action,enabled FROM site_rules ORDER BY pattern")?;
        let rows = st.query_map([], |r| Ok(SiteRule { id: r.get(0)?, pattern: r.get(1)?, action: r.get(2)?, enabled: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_site_rule(&self, pattern: &str, action: &str) -> Result<i64> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO site_rules (pattern,action) VALUES (?1,?2) ON CONFLICT(pattern) DO UPDATE SET action=excluded.action",
            params![pattern.trim().to_ascii_lowercase(), action],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn delete_site_rule(&self, id: i64) -> Result<()> {
        self.lock().execute("DELETE FROM site_rules WHERE id=?1", [id])?;
        Ok(())
    }

    // ---------- schedules ----------

    pub fn list_schedules(&self) -> Result<Vec<Schedule>> {
        let conn = self.lock();
        let mut st = conn.prepare("SELECT id,action,target_id,at,days,enabled,last_run FROM schedules ORDER BY at")?;
        let rows = st.query_map([], |r| {
            Ok(Schedule {
                id: r.get(0)?,
                action: r.get(1)?,
                target_id: r.get(2)?,
                at: r.get(3)?,
                days: json_vec(r.get(4)?),
                enabled: r.get(5)?,
                last_run: parse_ts_opt(r.get(6)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_schedule(&self, s: &Schedule) -> Result<i64> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO schedules (action,target_id,at,days,enabled) VALUES (?1,?2,?3,?4,?5)",
            params![s.action, s.target_id, s.at, serde_json::to_string(&s.days)?, s.enabled],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn mark_schedule_run(&self, id: i64) -> Result<()> {
        self.lock().execute("UPDATE schedules SET last_run=?2 WHERE id=?1", params![id, now()])?;
        Ok(())
    }

    pub fn set_schedule_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        self.lock().execute("UPDATE schedules SET enabled=?2 WHERE id=?1", params![id, enabled])?;
        Ok(())
    }

    /// Ayarlar, kategoriler, kuyruklar, site kuralları ve zamanlamaları tek JSON olarak dışa aktarır.
    pub fn export_config(&self) -> Result<serde_json::Value> {
        Ok(serde_json::json!({
            "format": "nexus-backup",
            "version": 1,
            "exportedAt": now(),
            "settings": self.load_settings()?,
            "categories": self.list_categories()?,
            "queues": self.list_queues()?,
            "siteRules": self.list_site_rules()?,
            "schedules": self.list_schedules()?,
        }))
    }

    pub fn import_config(&self, v: &serde_json::Value) -> Result<()> {
        if v.get("format").and_then(|f| f.as_str()) != Some("nexus-backup") {
            return Err(NexusError::Other("Bu dosya bir Nexus yedeği değil.".into()));
        }
        if let Some(s) = v.get("settings") {
            self.save_settings(&serde_json::from_value(s.clone())?)?;
        }
        for c in v.get("categories").and_then(|x| x.as_array()).into_iter().flatten() {
            self.upsert_category(&serde_json::from_value(c.clone())?)?;
        }
        for q in v.get("queues").and_then(|x| x.as_array()).into_iter().flatten() {
            self.upsert_queue(&serde_json::from_value(q.clone())?)?;
        }
        for r in v.get("siteRules").and_then(|x| x.as_array()).into_iter().flatten() {
            let r: SiteRule = serde_json::from_value(r.clone())?;
            self.add_site_rule(&r.pattern, &r.action)?;
        }
        for s in v.get("schedules").and_then(|x| x.as_array()).into_iter().flatten() {
            let s: Schedule = serde_json::from_value(s.clone())?;
            if !self.list_schedules()?.iter().any(|e| e.action == s.action && e.at == s.at && e.target_id == s.target_id) {
                self.add_schedule(&s)?;
            }
        }
        Ok(())
    }

    pub fn delete_schedule(&self, id: i64) -> Result<()> {
        self.lock().execute("DELETE FROM schedules WHERE id=?1", [id])?;
        Ok(())
    }

    // ---------- browser integrations ----------

    /// Uzantının bağlandığı tarayıcılar: (tarayıcı, uzantı kimliği, son görülme, sürüm).
    pub fn list_browsers(&self) -> Result<Vec<(String, Option<String>, Option<String>, Option<String>)>> {
        let conn = self.lock();
        let mut st = conn.prepare("SELECT browser, extension_id, last_seen, version FROM browser_integrations ORDER BY last_seen DESC")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn touch_browser(&self, browser: &str, extension_id: Option<&str>, version: Option<&str>) -> Result<()> {
        self.lock().execute(
            "INSERT INTO browser_integrations (browser,extension_id,last_seen,version) VALUES (?1,?2,?3,?4)
             ON CONFLICT(browser) DO UPDATE SET extension_id=COALESCE(excluded.extension_id, extension_id),
             last_seen=excluded.last_seen, version=COALESCE(excluded.version, version)",
            params![browser, extension_id, now(), version],
        )?;
        Ok(())
    }

    // ---------- stats ----------

    pub fn stats(&self) -> Result<Stats> {
        let conn = self.lock();
        let count = |sql: &str| -> rusqlite::Result<u64> { conn.query_row(sql, [], |r| r.get::<_, i64>(0)).map(|v| v as u64) };
        let mut s = Stats {
            total_completed: count("SELECT COUNT(*) FROM downloads WHERE status='completed'")?,
            total_bytes: count("SELECT COALESCE(SUM(downloaded),0) FROM downloads WHERE status='completed'")?,
            active: count("SELECT COUNT(*) FROM downloads WHERE status IN ('downloading','probing','retrying')")?,
            queued: count("SELECT COUNT(*) FROM downloads WHERE status IN ('queued','scheduled')")?,
            failed: count("SELECT COUNT(*) FROM downloads WHERE status='failed'")?,
            daily_bytes: vec![],
        };
        // Günlük grafik: download_history bayt toplamı, kullanıcının yerel gününe göre gruplanır.
        let mut st = conn.prepare("SELECT created_at, bytes FROM download_history WHERE created_at >= ?1")?;
        let since = (Utc::now() - chrono::Duration::days(8)).to_rfc3339();
        let rows: Vec<(String, i64)> = st
            .query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(0))))?
            .collect::<rusqlite::Result<_>>()?;
        let mut per_day: std::collections::HashMap<String, u64> = Default::default();
        for (ts, b) in rows {
            if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&ts) {
                let day = t.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
                *per_day.entry(day).or_default() += b.max(0) as u64;
            }
        }
        let today = chrono::Local::now().date_naive();
        for i in (0..7).rev() {
            let day = (today - chrono::Duration::days(i)).format("%Y-%m-%d").to_string();
            let bytes = per_day.get(&day).copied().unwrap_or(0);
            s.daily_bytes.push((day, bytes));
        }
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str) -> Download {
        let t = Utc::now();
        Download {
            id: id.into(), url: "https://example.com/a.zip".into(), final_url: None, file_name: "a.zip".into(),
            save_dir: "/tmp".into(), category: "archive".into(), mime_type: None, total_size: Some(1000),
            downloaded: 0, status: DownloadStatus::Downloading, resumable: true, connections: 8,
            queue_id: Some("main".into()), priority: 0, speed_limit: 0, etag: None, last_modified: None,
            referrer: None, expected_sha256: None, sha256: None, error: None, retry_count: 0,
            source: "manual".into(), media_kind: "file".into(), created_at: t, updated_at: t, completed_at: None,
        }
    }

    #[test]
    fn schema_and_seed() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
        assert_eq!(db.list_categories().unwrap().len(), 9);
        assert_eq!(db.list_queues().unwrap()[0].id, "main");
        let tables: Vec<String> = {
            let c = db.lock();
            let mut st = c.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
            let v = st.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
            v
        };
        for t in ["browser_integrations", "categories", "download_history", "download_segments", "downloads", "error_logs", "finished_log", "queue_items", "queues", "schedules", "settings", "site_rules"] {
            assert!(tables.contains(&t.to_string()), "tablo eksik: {t}");
        }
    }

    #[test]
    fn persists_across_reopen_and_recovers_active() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nexus.db");
        {
            let db = Database::open(&path).unwrap();
            db.insert_download(&sample("d1")).unwrap();
            db.replace_segments("d1", &[
                Segment { download_id: "d1".into(), idx: 0, start: 0, end: Some(499), downloaded: 0, status: "active".into() },
                Segment { download_id: "d1".into(), idx: 1, start: 500, end: Some(999), downloaded: 0, status: "active".into() },
            ]).unwrap();
            let mut segs = db.get_segments("d1").unwrap();
            segs[0].downloaded = 300;
            segs[1].downloaded = 120;
            db.checkpoint_segments("d1", &segs, 420).unwrap();
            let mut s = db.load_settings().unwrap();
            s.connection.default_connections = 16;
            s.general.theme = "light".into();
            db.save_settings(&s).unwrap();
        } // "çökme": bağlantı kapanır
        let db = Database::open(&path).unwrap();
        let d = db.get_download("d1").unwrap();
        assert_eq!(d.status, DownloadStatus::Paused, "yarım kalan indirme duraklatılmalı");
        assert_eq!(d.downloaded, 420);
        let segs = db.get_segments("d1").unwrap();
        assert_eq!(segs[0].downloaded, 300);
        assert_eq!(segs[1].downloaded, 120);
        let s = db.load_settings().unwrap();
        assert_eq!(s.connection.default_connections, 16);
        assert_eq!(s.general.theme, "light");
    }

    #[test]
    fn settings_sanitize_rejects_bad_values() {
        let db = Database::open_in_memory().unwrap();
        let mut s = Settings::default();
        s.connection.default_connections = 7;
        s.connection.max_concurrent_downloads = 0;
        let saved = db.save_settings(&s).unwrap();
        assert_eq!(saved.connection.default_connections, 8);
        assert_eq!(saved.connection.max_concurrent_downloads, 1);
    }

    #[test]
    fn backup_roundtrip() {
        let a = Database::open_in_memory().unwrap();
        let mut s = a.load_settings().unwrap();
        s.connection.default_connections = 32;
        a.save_settings(&s).unwrap();
        a.add_site_rule("example.com", "exclude").unwrap();
        a.add_schedule(&Schedule { id: 0, action: "start_queue".into(), target_id: Some("main".into()), at: "02:00".into(), days: vec![], enabled: true, last_run: None }).unwrap();
        let dump = a.export_config().unwrap();
        let b = Database::open_in_memory().unwrap();
        b.import_config(&dump).unwrap();
        b.import_config(&dump).unwrap(); // iki kez içe aktarmak çoğaltmamalı
        assert_eq!(b.load_settings().unwrap().connection.default_connections, 32);
        assert_eq!(b.list_site_rules().unwrap().len(), 1);
        assert_eq!(b.list_schedules().unwrap().len(), 1);
        assert!(b.import_config(&serde_json::json!({"x":1})).is_err());
    }

    #[test]
    fn builtin_rows_are_protected() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.delete_category("video").is_err());
        assert!(db.delete_queue("main").is_err());
    }

    #[test]
    fn stats_has_seven_days() {
        let db = Database::open_in_memory().unwrap();
        db.insert_download(&sample("d1")).unwrap();
        db.add_history("d1", "progress", None, 2048).unwrap();
        let s = db.stats().unwrap();
        assert_eq!(s.daily_bytes.len(), 7);
        assert_eq!(s.daily_bytes.last().unwrap().1, 2048);
        assert_eq!(s.active, 1);
    }
}
