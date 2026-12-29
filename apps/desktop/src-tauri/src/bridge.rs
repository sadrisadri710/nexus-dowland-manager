//! Native host'tan (tarayıcı uzantısından) gelen istekleri işler.

use std::sync::Arc;

use nexus_core::ipc;
use nexus_core::models::{DownloadStatus, NewDownload};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalAdd {
    pub token: String,
    pub url: String,
    pub file_name: Option<String>,
    pub referrer: Option<String>,
    pub source: String,
    pub media_kind: Option<String>,
    pub start_paused: bool,
    /// Tarayıcının zaten bildiği boyut ve tür: pencere sunucuya sormadan hemen gösterir.
    #[serde(default)]
    pub file_size: Option<u64>,
    #[serde(default)]
    pub mime: Option<String>,
    /// Sayfadaki oynatıcıdan bilinen kaliteler (video siteleri): pencere beklemeden gösterir.
    #[serde(default)]
    pub qualities: Option<Vec<InstantQuality>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstantQuality {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub ext: Option<String>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(|x| x.to_string()).filter(|x| !x.is_empty())
}

async fn handle(app: AppHandle, msg: Value) -> Value {
    let st = app.state::<AppState>();
    let engine = st.engine.clone();
    match msg.get("type").and_then(|t| t.as_str()).unwrap_or("") {
        "hello" | "ping" => {
            let browser = s(&msg, "browser").unwrap_or_else(|| "chrome".into());
            let _ = engine.db().touch_browser(&browser, s(&msg, "extensionId").as_deref(), s(&msg, "extensionVersion").as_deref());
            json!({ "type": "hello", "version": env!("CARGO_PKG_VERSION"), "appRunning": true })
        }
        "status" => {
            let (_, total_speed) = engine.live_all();
            let list = engine.db().list_downloads().unwrap_or_default();
            let active = list.iter().filter(|d| d.status.is_active()).count();
            let queued = list.iter().filter(|d| d.status == DownloadStatus::Queued).count();
            let recent: Vec<Value> = list.iter().take(5).map(|d| json!({
                "id": d.id, "fileName": d.file_name, "status": d.status, "totalSize": d.total_size, "downloaded": d.downloaded,
            })).collect();
            json!({ "type": "status", "active": active, "queued": queued, "totalSpeed": total_speed, "recent": recent })
        }
        "capture_settings" => {
            // Ayarlar > Tarayıcı: eklentinin yakalama kararında esas alınır (tek kaynak uygulama).
            let b = engine.settings().browser;
            let rules = engine.db().list_site_rules().unwrap_or_default();
            let sites = |a: &str| rules.iter().filter(|r| r.enabled && r.action == a).map(|r| r.pattern.clone()).collect::<Vec<_>>();
            json!({
                "type": "capture_settings",
                "enabled": b.capture_enabled,
                "extensions": b.capture_extensions,
                "excludedExtensions": b.excluded_extensions,
                "minSizeKb": b.min_capture_size_kb,
                "ask": b.ask_before_download,
                "excludedSites": sites("exclude"),
                "forcedSites": sites("force"),
            })
        }
        "open_app" => {
            crate::show_main(&app);
            json!({ "type": "ok" })
        }
        "add" => {
            let Some(url) = s(&msg, "url") else { return json!({ "type": "error", "message": "Adres eksik." }) };
            if let Err(e) = nexus_core::engine::probe::validate_url(&url) {
                return json!({ "type": "error", "message": e.user_message() });
            }
            let req = NewDownload {
                url: url.clone(),
                file_name: s(&msg, "fileName"),
                save_dir: None,
                connections: None,
                queue_id: s(&msg, "queueId"),
                referrer: s(&msg, "referrer"),
                expected_sha256: None,
                start_paused: msg.get("startPaused").and_then(|v| v.as_bool()).unwrap_or(false),
                source: s(&msg, "source").unwrap_or_else(|| "browser".into()),
                cookies: s(&msg, "cookies"),
                user_agent: s(&msg, "userAgent"),
                media_kind: s(&msg, "mediaKind"),
            };
            let interactive = msg.get("interactive").and_then(|v| v.as_bool()).unwrap_or(false);
            if interactive {
                // Kullanıcı masaüstündeki "Yeni indirme" penceresinde onaylar. Çerezler arayüze gönderilmez.
                let token = uuid_like();
                let ev = ExternalAdd {
                    token: token.clone(), url: req.url.clone(), file_name: req.file_name.clone(), referrer: req.referrer.clone(),
                    source: req.source.clone(), media_kind: req.media_kind.clone(), start_paused: req.start_paused,
                    file_size: msg.get("fileSize").and_then(|v| v.as_u64()).filter(|v| *v > 0),
                    mime: s(&msg, "mime"),
                    qualities: msg.get("qualities").cloned()
                        .and_then(|v| serde_json::from_value::<Vec<InstantQuality>>(v).ok())
                        .map(|mut v| { v.truncate(20); v.retain(|q| q.id.len() <= 16 && q.label.len() <= 64); v })
                        .filter(|v| !v.is_empty()),
                };
                st.pending.lock().unwrap().insert(token, req);
                crate::show_main(&app);
                let _ = app.emit("external-add", ev.clone());
                json!({ "type": "added", "downloadId": "", "fileName": ev.file_name.unwrap_or_else(|| url) })
            } else {
                match engine.add(req).await {
                    Ok(d) => json!({ "type": "added", "downloadId": d.id, "fileName": d.file_name }),
                    Err(e) => json!({ "type": "error", "message": e.user_message() }),
                }
            }
        }
        "prefetch" => {
            // Video sayfası açıldı: ad ve kalite bilgisini arka planda hazırla.
            let Some(url) = s(&msg, "url") else { return json!({ "type": "error", "message": "Adres eksik." }) };
            if nexus_core::engine::probe::validate_url(&url).is_ok() {
                engine.prefetch_site(url, s(&msg, "cookies"));
            }
            json!({ "type": "ok" })
        }
        "site_info" => {
            // Sayfadaki kalite menüsü için: hazırsa bilgi, değilse "hazırlanıyor" (eklenti tekrar sorar).
            let Some(url) = s(&msg, "url") else { return json!({ "type": "error", "message": "Adres eksik." }) };
            match engine.site_info_peek(&url, s(&msg, "cookies")) {
                Some(Ok(i)) => json!({ "type": "site_info", "pending": false, "title": i.title, "fileStem": i.file_stem, "qualities": i.qualities, "subtitles": i.subtitles }),
                Some(Err(e)) => json!({ "type": "error", "message": e }),
                None => json!({ "type": "site_info", "pending": true }),
            }
        }
        _ => json!({ "type": "error", "message": "Bilinmeyen istek" }),
    }
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{n:x}")
}

pub fn start(app: AppHandle) {
    let handler: ipc::Handler = Arc::new(move |msg| {
        let app = app.clone();
        Box::pin(handle(app, msg))
    });
    tauri::async_runtime::spawn(async move {
        if let Err(e) = ipc::serve(ipc::endpoint_name(), handler).await {
            tracing::error!("Tarayıcı köprüsü başlatılamadı: {}", e.user_message());
        }
    });
}
