//! Arayüzün çağırdığı Tauri komutları. Hatalar kullanıcıya gösterilecek
//! Türkçe metin olarak döner.

use nexus_core::engine::{LiveProgress, ProbeResult};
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
    update_repo: String,
}

#[tauri::command]
pub fn app_info(state: State<AppState>) -> CmdResult<AppInfo> {
    let b = nexus_core::brand::brand();
    Ok(AppInfo {
        product_name: b.product_name,
        short_name: b.short_name,
        version: nexus_core::update::current_version(),
        data_dir: state.data_dir.display().to_string(),
        db_path: state.db_path.display().to_string(),
        schema_version: state.db().schema_version().map_err(ui)?,
        default_download_dir: state.default_download_dir.display().to_string(),
        platform: std::env::consts::OS.into(),
        update_repo: b.update_repo,
    })
}

#[tauri::command]
pub fn list_downloads(state: State<AppState>) -> CmdResult<Vec<Download>> {
    state.db().list_downloads().map_err(ui)
}

#[tauri::command]
pub fn get_stats(state: State<AppState>) -> CmdResult<Stats> {
    state.db().stats().map_err(ui)
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> CmdResult<Settings> {
    state.db().load_settings().map_err(ui)
}

#[tauri::command]
pub fn save_settings(app: tauri::AppHandle, state: State<AppState>, settings: Settings) -> CmdResult<Settings> {
    // Motor yeni zaman aşımı, proxy ve hız limitlerini hemen uygular.
    let saved = state.engine.update_settings(&settings).map_err(ui)?;
    // Windows açılışında başlatma (HKCU\...\Run kaydı).
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    let current = al.is_enabled().unwrap_or(false);
    if saved.general.launch_on_startup != current {
        let r = if saved.general.launch_on_startup { al.enable() } else { al.disable() };
        r.map_err(|e| format!("Başlangıç ayarı uygulanamadı: {e}"))?;
    }
    Ok(saved)
}

#[tauri::command]
pub fn list_categories(state: State<AppState>) -> CmdResult<Vec<Category>> {
    state.db().list_categories().map_err(ui)
}

#[tauri::command]
pub fn save_category(state: State<AppState>, category: Category) -> CmdResult<()> {
    if category.name.trim().is_empty() || category.folder.trim().is_empty() {
        return Err("Kategori adı ve klasörü boş olamaz.".into());
    }
    state.db().upsert_category(&category).map_err(ui)
}

#[tauri::command]
pub fn delete_category(state: State<AppState>, id: String) -> CmdResult<()> {
    state.db().delete_category(&id).map_err(ui)
}

#[tauri::command]
pub fn list_queues(state: State<AppState>) -> CmdResult<Vec<Queue>> {
    state.db().list_queues().map_err(ui)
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
    state.db().upsert_queue(&queue).map_err(ui)
}

fn chrono_like_hhmm(s: &str) -> Option<(u8, u8)> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

#[tauri::command]
pub fn delete_queue(state: State<AppState>, id: String) -> CmdResult<()> {
    state.db().delete_queue(&id).map_err(ui)
}

#[tauri::command]
pub fn list_site_rules(state: State<AppState>) -> CmdResult<Vec<SiteRule>> {
    state.db().list_site_rules().map_err(ui)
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
    state.db().add_site_rule(p, &action).map_err(ui)
}

#[tauri::command]
pub fn delete_site_rule(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.db().delete_site_rule(id).map_err(ui)
}

#[tauri::command]
pub fn recent_errors(state: State<AppState>, download_id: Option<String>) -> CmdResult<Vec<ErrorLog>> {
    state.db().errors_for(download_id.as_deref(), 200).map_err(ui)
}

#[tauri::command]
pub fn finished_log(state: State<AppState>) -> CmdResult<Vec<nexus_core::models::FinishedEntry>> {
    state.db().finished_log(500).map_err(ui)
}

#[tauri::command]
pub fn clear_finished_log(state: State<AppState>) -> CmdResult<usize> {
    state.db().clear_finished_log().map_err(ui)
}

#[tauri::command]
pub fn clear_errors(state: State<AppState>) -> CmdResult<usize> {
    state.db().clear_errors().map_err(ui)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveManyResult { removed: usize, failed: Vec<String> }

/// Birden çok indirmeyi kaldırır (ör. "Tamamlananları sil"). Kaldırılamayanlar (kilitli dosya) listede kalır.
#[tauri::command]
pub async fn remove_many(state: State<'_, AppState>, ids: Vec<String>, delete_file: bool) -> CmdResult<RemoveManyResult> {
    let engine = state.engine.clone();
    let mut removed = 0;
    let mut failed = Vec::new();
    for id in ids {
        match engine.remove(&id, delete_file).await {
            Ok(()) => removed += 1,
            Err(e) => failed.push(e.user_message()),
        }
    }
    Ok(RemoveManyResult { removed, failed })
}

// ---------------- indirme komutları ----------------

#[tauri::command]
pub async fn probe_url(state: State<'_, AppState>, url: String, referrer: Option<String>, token: Option<String>) -> CmdResult<ProbeResult> {
    let engine = state.engine.clone();
    // Uzantıdan gelen istekte tarayıcının çerezleriyle bilgi al (oturum gerektiren siteler).
    let headers = token
        .and_then(|t| state.pending.lock().unwrap().get(&t).map(|p| nexus_core::engine::probe::browser_headers(p.cookies.as_deref(), p.user_agent.as_deref())))
        .unwrap_or_default();
    engine.probe_with(&url, referrer.as_deref(), &headers).await.map_err(ui)
}

#[tauri::command]
pub async fn add_download(state: State<'_, AppState>, request: NewDownload, token: Option<String>) -> CmdResult<Download> {
    let mut request = request;
    // Uzantıdan gelen istekse tarayıcı oturum bilgilerini (çerez, User-Agent, medya türü) geri ekle.
    if let Some(p) = token.and_then(|t| state.pending.lock().unwrap().remove(&t)) {
        request.cookies = p.cookies;
        request.user_agent = p.user_agent;
        // Video sitesi için arayüzde seçilen kalite ("site:720") korunur.
        request.media_kind = request.media_kind.filter(|k| k.starts_with("site")).or(p.media_kind);
        request.referrer = request.referrer.or(p.referrer);
        request.source = p.source;
    }
    let engine = state.engine.clone();
    engine.add(request).await.map_err(ui)
}

/// Oynatma listesinden seçilen videoları toplu ekler; tarayıcı oturumu (izin varsa) hepsine uygulanır.
#[tauri::command]
pub async fn add_many(state: State<'_, AppState>, requests: Vec<NewDownload>, token: Option<String>) -> CmdResult<usize> {
    let pending = token.and_then(|t| state.pending.lock().unwrap().remove(&t));
    let engine = state.engine.clone();
    let mut n = 0;
    let mut last_err = None;
    for mut r in requests {
        if let Some(p) = &pending {
            r.cookies = p.cookies.clone();
            r.user_agent = p.user_agent.clone();
            r.source = p.source.clone();
        }
        match engine.add(r).await {
            Ok(_) => n += 1,
            Err(e) => last_err = Some(ui(e)),
        }
    }
    match (n, last_err) {
        (0, Some(e)) => Err(e),
        _ => Ok(n),
    }
}

#[tauri::command]
pub fn discard_pending(state: State<AppState>, token: String) {
    state.pending.lock().unwrap().remove(&token);
}

#[tauri::command]
pub fn start_download(state: State<AppState>, id: String) -> CmdResult<()> {
    state.engine.start(&id).map_err(ui)
}

#[tauri::command]
pub fn pause_download(state: State<AppState>, id: String) -> CmdResult<()> {
    state.engine.pause(&id).map_err(ui)
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let engine = state.engine.clone();
    engine.cancel(&id).await.map_err(ui)
}

#[tauri::command]
pub async fn restart_download(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let engine = state.engine.clone();
    engine.restart(&id).await.map_err(ui)
}

#[tauri::command]
pub async fn remove_download(state: State<'_, AppState>, id: String, delete_file: bool) -> CmdResult<()> {
    let engine = state.engine.clone();
    engine.remove(&id, delete_file).await.map_err(ui)
}

#[tauri::command]
pub fn set_download_limit(state: State<AppState>, id: String, bytes_per_sec: u64) -> CmdResult<()> {
    state.engine.set_download_limit(&id, bytes_per_sec).map_err(ui)
}

#[tauri::command]
pub fn pause_all(state: State<AppState>) -> CmdResult<u32> {
    let mut n = 0;
    for d in state.db().list_downloads().map_err(ui)? {
        if d.status.is_active() || matches!(d.status, DownloadStatus::Queued) {
            state.engine.pause(&d.id).map_err(ui)?;
            n += 1;
        }
    }
    Ok(n)
}

#[tauri::command]
pub fn resume_all(state: State<AppState>) -> CmdResult<u32> {
    let mut n = 0;
    for d in state.db().list_downloads().map_err(ui)? {
        if matches!(d.status, DownloadStatus::Paused | DownloadStatus::Failed) {
            state.engine.start(&d.id).map_err(ui)?;
            n += 1;
        }
    }
    Ok(n)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDetail {
    download: Download,
    segments: Vec<Segment>,
    history: Vec<HistoryEvent>,
    errors: Vec<ErrorLog>,
    live: Option<LiveProgress>,
    full_path: String,
}

#[tauri::command]
pub fn download_detail(state: State<AppState>, id: String) -> CmdResult<DownloadDetail> {
    let db = state.db();
    let download = db.get_download(&id).map_err(ui)?;
    let live = state.engine.live(&id);
    let segments = match &live {
        Some(l) => l.segments.clone(),
        None => db.get_segments(&id).map_err(ui)?,
    };
    let full_path = std::path::Path::new(&download.save_dir).join(&download.file_name).display().to_string();
    Ok(DownloadDetail {
        segments,
        history: db.history_for(&id).map_err(ui)?,
        errors: db.errors_for(Some(&id), 200).map_err(ui)?,
        live,
        full_path,
        download,
    })
}

// ---------------- zamanlayıcı ve güç ----------------

#[tauri::command]
pub fn list_schedules(state: State<AppState>) -> CmdResult<Vec<Schedule>> {
    state.db().list_schedules().map_err(ui)
}

#[tauri::command]
pub fn add_schedule(state: State<AppState>, schedule: Schedule) -> CmdResult<i64> {
    if !["start_queue", "stop_queue", "start_download", "pause_all"].contains(&schedule.action.as_str()) {
        return Err("Geçersiz zamanlama türü.".into());
    }
    let ok = if schedule.at.contains('T') {
        chrono::NaiveDateTime::parse_from_str(&schedule.at, "%Y-%m-%dT%H:%M").is_ok()
    } else {
        chrono_like_hhmm(&schedule.at).is_some()
    };
    if !ok {
        return Err("Geçersiz tarih/saat.".into());
    }
    state.db().add_schedule(&schedule).map_err(ui)
}

#[tauri::command]
pub fn delete_schedule(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.db().delete_schedule(id).map_err(ui)
}

#[tauri::command]
pub fn toggle_schedule(state: State<AppState>, id: i64, enabled: bool) -> CmdResult<()> {
    state.db().set_schedule_enabled(id, enabled).map_err(ui)
}

#[tauri::command]
pub fn get_after_done(state: State<AppState>) -> String {
    state.after_done.lock().unwrap().clone()
}

#[tauri::command]
pub fn set_after_done(state: State<AppState>, action: String) -> CmdResult<()> {
    if !["none", "quit", "sleep", "shutdown"].contains(&action.as_str()) {
        return Err("Geçersiz seçim.".into());
    }
    *state.after_done.lock().unwrap() = action;
    Ok(())
}

/// Arayüzdeki geri sayım tamamlanınca (kullanıcı iptal etmediyse) çağrılır.
#[tauri::command]
pub fn perform_after_done(app: tauri::AppHandle, state: State<AppState>) -> CmdResult<()> {
    let action = std::mem::replace(&mut *state.after_done.lock().unwrap(), "none".into());
    match action.as_str() {
        "quit" => {
            state.quitting.store(true, std::sync::atomic::Ordering::Release);
            app.exit(0);
            Ok(())
        }
        "sleep" | "shutdown" => crate::power::perform(&action),
        _ => Ok(()),
    }
}

#[tauri::command]
pub fn quit_app(app: tauri::AppHandle, state: State<AppState>) {
    state.quitting.store(true, std::sync::atomic::Ordering::Release);
    app.exit(0);
}

#[tauri::command]
pub fn export_config(state: State<AppState>, path: String) -> CmdResult<()> {
    let v = state.db().export_config().map_err(ui)?;
    std::fs::write(&path, serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| format!("Dosya yazılamadı: {e}"))
}

#[tauri::command]
pub fn import_config(state: State<AppState>, path: String) -> CmdResult<Settings> {
    let raw = std::fs::read(&path).map_err(|e| format!("Dosya okunamadı: {e}"))?;
    let v: serde_json::Value = serde_json::from_slice(&raw).map_err(|_| "Yedek dosyası okunamadı.".to_string())?;
    state.db().import_config(&v).map_err(ui)?;
    let s = state.db().load_settings().map_err(ui)?;
    state.engine.update_settings(&s).map_err(ui)
}

#[tauri::command]
pub fn set_proxy_password(password: String) -> CmdResult<()> {
    nexus_core::secrets::set(nexus_core::secrets::PROXY_PASSWORD, &password)
}

/// Kaydedilmemiş ayarlarla proxy/bağlantı testi. Süreyi milisaniye döner.
#[tauri::command]
pub async fn test_proxy(settings: Settings) -> CmdResult<u64> {
    nexus_core::engine::Engine::test_connection(&settings, "https://www.gstatic.com/generate_204")
        .await
        .map(|ms| ms as u64)
        .map_err(ui)
}

/// Arayüz açılmadan önce uzantıdan gelmiş, onay bekleyen indirmeler.
#[tauri::command]
pub fn pending_external(state: State<AppState>) -> Vec<crate::bridge::ExternalAdd> {
    state.pending.lock().unwrap().iter().map(|(token, r)| crate::bridge::ExternalAdd {
        token: token.clone(), url: r.url.clone(), file_name: r.file_name.clone(), referrer: r.referrer.clone(),
        source: r.source.clone(), media_kind: r.media_kind.clone(), start_paused: r.start_paused,
        file_size: None, mime: None, qualities: None,
    }).collect()
}

// ---------------- tarayıcı eklentisi kurulumu ----------------

#[tauri::command]
pub fn extension_setup(state: State<AppState>) -> CmdResult<crate::ext_setup::ExtensionSetup> {
    let dir = crate::ext_setup::target_dir(&state.data_dir);
    let connected = state
        .engine
        .db()
        .list_browsers()
        .map_err(ui)?
        .into_iter()
        // Yalnızca eklentinin kendisinin "merhaba" dediği (kimliğini bildirdiği) tarayıcılar bağlı sayılır;
        // köprü kaydı sırasında yazılan satırlar eklentinin yüklü olduğunu göstermez.
        .filter(|(_, extension_id, _, _): &(String, Option<String>, Option<String>, Option<String>)| extension_id.as_deref().is_some_and(|x| !x.is_empty()))
        .map(|(browser, extension_id, last_seen, version)| crate::ext_setup::ConnectedBrowser { browser, extension_id, last_seen, version })
        .collect();
    let b = nexus_core::brand::brand();
    let store = if b.store_extension_id.trim().is_empty() { b.edge_store_extension_id } else { b.store_extension_id };
    Ok(crate::ext_setup::ExtensionSetup {
        path: dir.join("manifest.json").is_file().then(|| dir.display().to_string()),
        browsers: crate::ext_setup::detect_browsers(),
        connected,
        store_extension_id: (!store.trim().is_empty()).then_some(store),
    })
}

#[tauri::command]
pub fn open_extensions_page(browser: String) -> CmdResult<()> {
    crate::ext_setup::open_extensions_page(&browser)
}

// ---------------- video siteleri (yt-dlp) ----------------

#[tauri::command]
pub async fn site_info(state: State<'_, AppState>, url: String, token: Option<String>) -> CmdResult<nexus_core::engine::site::SiteInfo> {
    let engine = state.engine.clone();
    // Uzantıdan gelen istekte tarayıcı oturumu (izin verildiyse motor kullanır).
    let cookies = token.and_then(|t| state.pending.lock().unwrap().get(&t).and_then(|p| p.cookies.clone()));
    engine.site_info(&url, cookies.as_deref()).await.map_err(ui)
}

#[tauri::command]
pub async fn playlist_info(state: State<'_, AppState>, url: String, token: Option<String>) -> CmdResult<nexus_core::engine::site::PlaylistInfo> {
    let engine = state.engine.clone();
    let cookies = token.and_then(|t| state.pending.lock().unwrap().get(&t).and_then(|p| p.cookies.clone()));
    engine.playlist_info(&url, cookies.as_deref()).await.map_err(ui)
}

#[tauri::command]
pub fn tool_busy(state: State<AppState>) -> Option<String> {
    state.engine.tool_busy()
}

#[tauri::command]
pub async fn tool_status(state: State<'_, AppState>) -> CmdResult<nexus_core::engine::tools::ToolStatus> {
    let engine = state.engine.clone();
    Ok(engine.tool_status().await)
}

#[tauri::command]
pub async fn install_tools(state: State<'_, AppState>) -> CmdResult<()> {
    let engine = state.engine.clone();
    engine.install_tools().await.map_err(ui)
}

#[tauri::command]
pub async fn update_ytdlp(state: State<'_, AppState>) -> CmdResult<()> {
    let engine = state.engine.clone();
    engine.update_ytdlp().await.map_err(ui)
}

/// GitHub Releases üzerinden yeni sürüm denetimi.
#[tauri::command]
pub async fn check_update(include_prerelease: bool) -> CmdResult<nexus_core::update::UpdateInfo> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    nexus_core::update::check(&client, include_prerelease).await.map_err(ui)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllUpdates { app: Option<nexus_core::update::UpdateInfo>, components: bool }

/// Açılış denetimi: uygulama ve bileşenler. Az veri harcar (sürüm listesi + özet dosyası, toplam birkaç on KB).
#[tauri::command]
pub async fn check_all_updates(state: State<'_, AppState>, include_prerelease: bool) -> CmdResult<AllUpdates> {
    let engine = state.engine.clone();
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let app = nexus_core::update::check(&client, include_prerelease).await.ok().filter(|u| u.available && u.installer_url.is_some());
    let components = engine.component_update_available().await.unwrap_or(false);
    Ok(AllUpdates { app, components })
}

/// Onaydan sonra: bileşenleri günceller; uygulama güncellemesi varsa kurulumu indirip (özet doğrulanarak)
/// sessiz kurar ve uygulamayı yeniden başlatır. Yalnız uygulamanın kendi sürüm sayfasındaki dosya kabul edilir.
#[tauri::command]
pub async fn apply_updates(app: tauri::AppHandle, state: State<'_, AppState>, components: bool, app_update: bool, include_prerelease: bool) -> CmdResult<()> {
    let engine = state.engine.clone();
    if components {
        engine.update_ytdlp().await.map_err(ui)?;
    }
    if app_update {
        // Adres ve özet arayüzden alınmaz: yayın burada yeniden okunur.
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
        let info = nexus_core::update::check(&client, include_prerelease).await.map_err(ui)?;
        let (Some(url), Some(want)) = (info.installer_url.filter(|_| info.available), info.installer_sha256) else {
            return Err("Güncelleme dosyası doğrulanamadı; kurulum yapılmadı.".into());
        };
        let repo = format!("https://github.com/{}/releases/download/", nexus_core::brand::brand().update_repo);
        if !url.starts_with(&repo) {
            return Err("Güncelleme adresi beklenen yerden değil; kurulum yapılmadı.".into());
        }
        let dl = reqwest::Client::builder().timeout(std::time::Duration::from_secs(600)).build().map_err(|e| e.to_string())?;
        let bytes = dl.get(&url).send().await.and_then(|r| r.error_for_status()).map_err(|e| format!("Güncelleme indirilemedi: {e}"))?
            .bytes().await.map_err(|e| format!("Güncelleme indirilemedi: {e}"))?;
        if !nexus_core::update::sha256_hex(&bytes).eq_ignore_ascii_case(&want) {
            return Err("Güncelleme dosyası doğrulanamadı; kurulum yapılmadı.".into());
        }
        // Her seferinde rastgele adlı yeni bir klasör; bir sonraki açılışta silinir.
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let rand = nexus_core::update::sha256_hex(format!("{nanos}-{}-{want}", std::process::id()).as_bytes());
        let dir = std::env::temp_dir().join(format!("{UPDATE_DIR_PREFIX}{}", &rand[..16]));
        // create_dir: klasör zaten varsa (önceden yerleştirilmişse) hata verir, üzerine yazılmaz.
        std::fs::create_dir(&dir).map_err(|e| format!("Güncelleme kaydedilemedi: {e}"))?;
        #[cfg(target_os = "macos")]
        {
            // macOS: doğrulanmış disk görüntüsü açılır; kullanıcı uygulamayı Uygulamalar'a sürükler.
            let path = dir.join("Nexus-guncelleme.dmg");
            std::fs::write(&path, &bytes).map_err(|e| format!("Güncelleme kaydedilemedi: {e}"))?;
            std::process::Command::new("/usr/bin/open").arg(&path).spawn().map_err(|e| format!("Kurulum açılamadı: {e}"))?;
            return Ok(());
        }
        #[allow(unreachable_code)]
        let path = dir.join("nexus-setup.exe");
        std::fs::write(&path, &bytes).map_err(|e| format!("Güncelleme kaydedilemedi: {e}"))?;
        // /P: soru sormadan ilerleme göstererek kurar, /R: bitince uygulamayı yeniden açar.
        if let Err(e) = std::process::Command::new(&path).args(["/P", "/R", "/UPDATE"]).spawn() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!("Kurulum başlatılamadı: {e}"));
        }
        app.exit(0);
        return Ok(());
    }
    if components {
        app.restart();
    }
    Ok(())
}

pub const UPDATE_DIR_PREFIX: &str = "nexus-guncelleme-";

/// Önceki güncellemelerden kalan kurulum klasörlerini siler (uygulama açıldıysa kurulum bitmiştir).
pub fn sweep_update_dirs() {
    let tmp = std::env::temp_dir();
    let _ = std::fs::remove_file(tmp.join("nexus-guncelleme-setup.exe"));
    if let Ok(rd) = std::fs::read_dir(&tmp) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with(UPDATE_DIR_PREFIX) && e.path().is_dir() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

// ---------------- dönem temaları ----------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonalOffer {
    pub theme: nexus_core::seasonal::SeasonalTheme,
    /// Doğrulanmış görsel, veri adresi olarak (arayüz kendi deposunda saklar).
    pub image: String,
    /// Dönem simgesi (varsa), önizleme için.
    pub icon: Option<String>,
}

/// Bugün için önerilecek dönem temaları; yoksa ya da ayar kapalıysa boş liste. Hatalar sessizce atlanır.
#[tauri::command]
pub async fn seasonal_theme(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<Vec<SeasonalOffer>> {
    use tauri::Manager;
    let s = state.engine.settings();
    if !s.general.seasonal_themes {
        return Ok(vec![]);
    }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    let Ok(themes) = nexus_core::seasonal::active(&client, &s.general.language).await else { return Ok(vec![]) };
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("donem-temalari");
    nexus_core::seasonal::prune_cache(&dir, &themes);
    let mut out = Vec::new();
    for theme in themes {
        if let Ok((_, bytes)) = nexus_core::seasonal::image(&client, &theme, &dir).await {
            let image = format!("data:{};base64,{}", nexus_core::seasonal::mime_of(&theme.image), nexus_core::seasonal::base64(&bytes));
            let icon = nexus_core::seasonal::icon(&client, &theme, &dir).await.ok().flatten()
                .map(|b| format!("data:image/png;base64,{}", nexus_core::seasonal::base64(&b)));
            out.push(SeasonalOffer { theme, image, icon });
        }
    }
    Ok(out)
}

/// Yönetici panelinde yayımlanan arayüz ayarı (ad, yazılar, yerleşim). Ulaşılamazsa son
/// doğrulanan kopya; hiç yoksa `None` (varsayılan görünüm).
#[tauri::command]
pub async fn ui_config(app: tauri::AppHandle) -> CmdResult<Option<nexus_core::ui_config::UiConfig>> {
    use tauri::Manager;
    let cache = app.path().app_data_dir().map_err(|e| e.to_string())?.join(nexus_core::ui_config::FILE_NAME);
    let Ok(client) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build() else {
        return nexus_core::ui_config::cached(&cache).map_err(|e| e.to_string());
    };
    Ok(nexus_core::ui_config::fetch(&client, &cache).await)
}

/// Yayından önce yönetici panelindeki taslağı denetler; yalnız geçerli dosya yayımlanabilir.
#[tauri::command]
pub fn ui_config_valid(config: nexus_core::ui_config::UiConfig) -> bool {
    nexus_core::ui_config::valid(&config)
}

/// Dönem simgesini pencereye, görev çubuğuna ve tepsiye uygular; `None` uygulamanın kendi simgesine döner.
/// Yalnız önbellekteki, özeti doğrulanan dosya kullanılır.
#[tauri::command]
pub fn set_seasonal_icon(app: tauri::AppHandle, name: Option<String>, sha256: Option<String>) -> CmdResult<bool> {
    use tauri::Manager;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("donem-temalari");
    let bytes = match (name, sha256) {
        (Some(n), Some(h)) => nexus_core::seasonal::cached_icon(&dir, &n, &h),
        _ => None,
    };
    // Masaüstü ve Başlat menüsü kısayolları da (arka planda; birkaç saniye sürebilir).
    // Görsel önbelleğinden ayrı klasör: önbellek temizliği bunlara dokunmaz.
    let sdir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("donem-simgesi");
    let (ico, state) = (sdir.join("simge.ico"), sdir.join("kisayol-simgeleri.json"));
    match bytes.clone() {
        Some(b) => {
            std::thread::spawn(move || {
                if std::fs::create_dir_all(ico.parent().unwrap()).is_ok() && std::fs::write(&ico, crate::shortcut_icon::png_to_ico(&b)).is_ok() {
                    if let Err(e) = crate::shortcut_icon::apply(&ico, &state) { tracing::warn!("kısayol simgesi değiştirilemedi: {e}"); }
                }
            });
        }
        None => {
            std::thread::spawn(move || {
                // Kısayollar geri yazılmadan .ico silinmez (aksi hâlde boş simge kalır).
                match crate::shortcut_icon::restore(&ico, &state) {
                    Ok(()) => { let _ = std::fs::remove_file(&ico); }
                    Err(e) => tracing::warn!("kısayol simgesi geri alınamadı: {e}"),
                }
            });
        }
    }
    let custom = bytes.and_then(|b| tauri::image::Image::from_bytes(&b).ok());
    let applied = custom.is_some();
    let Some(icon) = custom.or_else(|| app.default_window_icon().cloned()) else { return Ok(false) };
    for w in app.webview_windows().values() {
        let _ = w.set_icon(icon.clone());
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_icon(Some(icon));
    }
    Ok(applied)
}

// ---------------- pano ----------------
// Pano, WebView'in tarayıcı izni yerine doğrudan uygulama tarafından okunur/yazılır:
// "http://tauri.localhost şunu yapmak istiyor" gibi bir izin penceresi çıkmaz.

#[tauri::command]
pub fn clipboard_read() -> CmdResult<String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Pano açılamadı: {e}"))?;
    Ok(cb.get_text().unwrap_or_default())
}

#[tauri::command]
pub fn clipboard_write(text: String) -> CmdResult<()> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Pano açılamadı: {e}"))?;
    cb.set_text(text).map_err(|e| format!("Panoya kopyalanamadı: {e}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportInfo {
    id: String,
    version: String,
    os: String,
    /// Sunucu tanımlı değilse arayüz "Gönder" yerine "Kopyala" önerir.
    can_send: bool,
}

fn os_label() -> String {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion") {
            let build: String = k.get_value("CurrentBuild").unwrap_or_default();
            let display: String = k.get_value("DisplayVersion").unwrap_or_default();
            // ProductName Windows 11'de de "Windows 10" der; derleme numarasından ayırt edilir.
            let major = if build.parse::<u32>().unwrap_or(0) >= 22000 { "Windows 11" } else { "Windows 10" };
            let mut label = major.to_string();
            if !display.is_empty() {
                label.push(' ');
                label.push_str(&display);
            }
            if !build.is_empty() {
                label.push_str(&format!(" ({build})"));
            }
            return label;
        }
        "Windows".into()
    }
    #[cfg(not(windows))]
    {
        std::env::consts::OS.into()
    }
}

#[tauri::command]
pub fn report_info(state: State<AppState>) -> ReportInfo {
    ReportInfo {
        id: nexus_core::report::install_id(&state.data_dir),
        version: nexus_core::update::current_version(),
        os: os_label(),
        can_send: nexus_core::brand::brand().report_endpoint.starts_with("https://"),
    }
}

#[tauri::command]
pub fn reset_install_id(state: State<AppState>) -> String {
    nexus_core::report::reset_id(&state.data_dir)
}

/// Kimlik, sürüm ve işletim sistemi burada doldurulur; arayüzden gelen değerlere güvenilmez.
fn build_report(state: &AppState, kind: String, message: String, errors: Vec<String>) -> nexus_core::report::Report {
    nexus_core::report::Report {
        id: nexus_core::report::install_id(&state.data_dir),
        version: nexus_core::update::current_version(),
        os: os_label(),
        kind,
        message: message.trim().to_string(),
        errors: errors.iter().take(5).map(|e| nexus_core::report::scrub(e)).collect(),
    }
}

#[tauri::command]
pub fn report_preview(state: State<AppState>, kind: String, message: String, errors: Vec<String>) -> String {
    nexus_core::report::preview(&build_report(&state, kind, message, errors))
}

#[tauri::command]
pub async fn report_send(state: State<'_, AppState>, kind: String, message: String, errors: Vec<String>) -> CmdResult<()> {
    let r = build_report(&state, kind, message, errors);
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    nexus_core::report::send(&client, &r).await.map_err(|e| e.to_string())
}
