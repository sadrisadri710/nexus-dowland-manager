//! Arayüzün çağırdığı Tauri komutları. Hatalar kullanıcıya gösterilecek
//! Türkçe metin olarak döner.

use nexus_core::models::*;
use nexus_core::settings::Settings;
use nexus_core::NexusError;
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

fn ui(e: NexusError) -> String {
    tracing::error!("{e}");
    e.user_message()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    product_name: String,
    short_name: String,
    version: String,
    data_dir: String,
    db_path: String,
    schema_version: i64,
    default_download_dir: String,
    platform: String,
}

#[tauri::command]
pub fn app_info(state: State<AppState>) -> CmdResult<AppInfo> {
    let b = nexus_core::brand::brand();
    Ok(AppInfo {
        product_name: b.product_name,
        short_name: b.short_name,
        version: env!("CARGO_PKG_VERSION").into(),
        data_dir: state.data_dir.display().to_string(),
        db_path: state.db_path.display().to_string(),
        schema_version: state.db.schema_version().map_err(ui)?,
        default_download_dir: state.default_download_dir().display().to_string(),
        platform: std::env::consts::OS.into(),
    })
}

#[tauri::command]
pub fn list_downloads(state: State<AppState>) -> CmdResult<Vec<Download>> {
    state.db.list_downloads().map_err(ui)
}

#[tauri::command]
pub fn get_stats(state: State<AppState>) -> CmdResult<Stats> {
    state.db.stats().map_err(ui)
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> CmdResult<Settings> {
    state.db.load_settings().map_err(ui)
}

#[tauri::command]
pub fn save_settings(state: State<AppState>, settings: Settings) -> CmdResult<Settings> {
    state.db.save_settings(&settings).map_err(ui)
}

#[tauri::command]
pub fn list_categories(state: State<AppState>) -> CmdResult<Vec<Category>> {
    state.db.list_categories().map_err(ui)
}

#[tauri::command]
pub fn save_category(state: State<AppState>, category: Category) -> CmdResult<()> {
    if category.name.trim().is_empty() || category.folder.trim().is_empty() {
        return Err("Kategori adı ve klasörü boş olamaz.".into());
    }
    state.db.upsert_category(&category).map_err(ui)
}

#[tauri::command]
pub fn delete_category(state: State<AppState>, id: String) -> CmdResult<()> {
    state.db.delete_category(&id).map_err(ui)
}

#[tauri::command]
pub fn list_queues(state: State<AppState>) -> CmdResult<Vec<Queue>> {
    state.db.list_queues().map_err(ui)
}

#[tauri::command]
pub fn save_queue(state: State<AppState>, queue: Queue) -> CmdResult<()> {
    if queue.name.trim().is_empty() {
        return Err("Kuyruk adı boş olamaz.".into());
    }
    for t in [&queue.start_time, &queue.stop_time].into_iter().flatten() {
        if chrono_like_hhmm(t).is_none() {
            return Err(format!("Geçersiz saat: {t} (SS:DD biçiminde olmalı)"));
        }
    }
    state.db.upsert_queue(&queue).map_err(ui)
}

fn chrono_like_hhmm(s: &str) -> Option<(u8, u8)> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

#[tauri::command]
pub fn delete_queue(state: State<AppState>, id: String) -> CmdResult<()> {
    state.db.delete_queue(&id).map_err(ui)
}

#[tauri::command]
pub fn list_site_rules(state: State<AppState>) -> CmdResult<Vec<SiteRule>> {
    state.db.list_site_rules().map_err(ui)
}

#[tauri::command]
pub fn add_site_rule(state: State<AppState>, pattern: String, action: String) -> CmdResult<i64> {
    let p = pattern.trim();
    if p.is_empty() || p.contains(' ') || p.contains('/') {
        return Err("Geçerli bir alan adı girin (örn. example.com veya *.example.com).".into());
    }
    if action != "exclude" && action != "force" {
        return Err("Geçersiz kural türü.".into());
    }
    state.db.add_site_rule(p, &action).map_err(ui)
}

#[tauri::command]
pub fn delete_site_rule(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.db.delete_site_rule(id).map_err(ui)
}

#[tauri::command]
pub fn recent_errors(state: State<AppState>, download_id: Option<String>) -> CmdResult<Vec<ErrorLog>> {
    state.db.errors_for(download_id.as_deref(), 200).map_err(ui)
}
