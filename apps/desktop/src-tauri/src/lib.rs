mod bridge;
mod commands;
mod ext_setup;
mod native_host;
mod power;
mod shortcut_icon;
mod state;

use std::sync::atomic::Ordering;

use nexus_core::engine::EngineEvent;
use nexus_core::models::DownloadStatus;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_notification::NotificationExt;

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Nexus'u göster", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause_all", "Tümünü duraklat", true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume_all", "Tümünü sürdür", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Çıkış", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &PredefinedMenuItem::separator(app)?, &pause, &resume, &PredefinedMenuItem::separator(app)?, &quit])?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("uygulama simgesi"))
        .tooltip(nexus_core::brand::brand().product_name)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id.as_ref() {
            "show" => show_main(app),
            "pause_all" => { let _ = commands::pause_all(app.state()); }
            "resume_all" => { let _ = commands::resume_all(app.state()); }
            "quit" => {
                app.state::<state::AppState>().quitting.store(true, Ordering::Release);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Motor olaylarını arayüze iletir; bildirim, tepsi ipucu, uyku engelleme ve
/// "indirmeler bitince" mantığını yürütür.
async fn pump_events(handle: AppHandle) {
    let engine = handle.state::<state::AppState>().engine.clone();
    engine.spawn_background();
    let mut rx = engine.subscribe();
    let mut was_busy = false;
    loop {
        let ev = match rx.recv().await {
            Ok(ev) => ev,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(_) => break,
        };
        let settings = engine.settings();
        match &ev {
            EngineEvent::Progress { items, total_speed } => {
                if let Some(tray) = handle.tray_by_id("main") {
                    let _ = tray.set_tooltip(Some(format!("Nexus — {} indirme, {:.1} MB/sn", items.len(), *total_speed as f64 / 1_048_576.0)));
                }
            }
            EngineEvent::Changed { id, status, .. } if *status == DownloadStatus::Completed => {
                let d = engine.db().get_download(id).ok();
                let name = d.as_ref().map(|d| d.file_name.clone()).unwrap_or_default();
                // "Bitince beni uyar": genel bildirimler kapalı olsa da uyarır; ses arayüzde çalınır
                let notify = (settings.download.on_complete == "alert") || (settings.general.notifications && settings.general.notify_on_complete);
                if notify {
                    let mut b = handle.notification().builder().title("İndirme tamamlandı").body(name.clone());
                    // Kendi kısa sesimiz çalacak: Windows'un bildirim sesi üst üste binmesin
                    // (tanınmayan ses adı = sessiz bildirim).
                    if settings.download.on_complete == "alert" { b = b.sound("Sessiz"); }
                    let _ = b.show();
                }
                if settings.download.on_complete == "alert" {
                    let _ = handle.emit("download-alert", name.clone());
                }
                if let Some(d) = d {
                    let full = std::path::Path::new(&d.save_dir).join(&d.file_name);
                    use tauri_plugin_opener::OpenerExt;
                    match settings.download.on_complete.as_str() {
                        "open_folder" => { let _ = handle.opener().reveal_item_in_dir(&full); }
                        "open_file" => { let _ = handle.opener().open_path(full.to_string_lossy(), None::<&str>); }
                        _ => {}
                    }
                }
            }
            EngineEvent::Changed { id, status, error } if settings.general.notifications => {
                let name = engine.db().get_download(id).map(|d| d.file_name).unwrap_or_default();
                let (show, title, body) = match status {
                    DownloadStatus::Failed => (settings.general.notify_on_error, "İndirme başarısız", format!("{name}\n{}", error.clone().unwrap_or_default())),
                    _ => (false, "", String::new()),
                };
                if show {
                    let _ = handle.notification().builder().title(title).body(body).show();
                }
            }
            _ => {}
        }
        if matches!(ev, EngineEvent::Changed { .. }) {
            let busy = engine.db().list_downloads().map(|l| l.iter().any(|d| d.status.is_active() || d.status == DownloadStatus::Queued)).unwrap_or(false);
            power::keep_awake(busy && settings.general.prevent_sleep);
            if was_busy && !busy {
                let action = handle.state::<state::AppState>().after_done.lock().unwrap().clone();
                if action != "none" {
                    // Arayüz 60 sn geri sayım gösterir; kullanıcı iptal edebilir.
                    show_main(&handle);
                    let _ = handle.emit("after-done", action);
                }
            }
            was_busy = busy;
        }
        let _ = handle.emit("engine", ev);
    }
}

pub fn run() {
    // Kurulum sihirbazı tarayıcı köprüsünü kaydetmek için bu bayrakla çağırır.
    if std::env::args().any(|a| a == "--register-native-host") {
        let dir = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join(nexus_core::brand::brand().identifier.clone());
        let _ = std::fs::create_dir_all(&dir);
        let code = match native_host::register(&dir) { Ok(_) => 0, Err(_) => 1 };
        std::process::exit(code);
    }
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    tauri::Builder::default()
        // İkinci kez açılırsa mevcut pencereyi öne getir.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .setup(|app| {
            std::thread::spawn(commands::sweep_update_dirs);
            let data_dir = app.path().app_data_dir()?;
            // Kurulumla gelen tarayıcı eklentisini sabit klasöre eşitle (güncellemede yenilenir).
            if let Ok(res) = app.path().resource_dir() {
                let (bundled, dd) = (res.join("extension"), data_dir.clone());
                std::thread::spawn(move || {
                    if let Err(e) = ext_setup::sync(&bundled, &dd) {
                        tracing::warn!("{e}");
                    }
                });
            }
            let state = state::AppState::init(data_dir)?;
            let tray_enabled = state.engine.settings().general.run_in_tray;
            let want_autostart = state.engine.settings().general.launch_on_startup;
            app.manage(state);
            // Ayar ile Windows kaydını eşitle: yeniden kurulum veya elle silme sonrası
            // "Windows açılışında başlat" açık görünüp çalışmama durumunu önler.
            {
                use tauri_plugin_autostart::ManagerExt;
                let al = app.autolaunch();
                if al.is_enabled().unwrap_or(false) != want_autostart {
                    let r = if want_autostart { al.enable() } else { al.disable() };
                    if let Err(e) = r { tracing::warn!("başlangıç kaydı eşitlenemedi: {e}"); }
                }
            }
            if tray_enabled {
                build_tray(app)?;
            }
            if std::env::args().any(|a| a == "--minimized") && tray_enabled {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            tauri::async_runtime::spawn(pump_events(app.handle().clone()));
            bridge::start(app.handle().clone());
            // Tarayıcı entegrasyonunu (native host manifesti + kayıt defteri) güncelle.
            let data_dir = app.path().app_data_dir()?;
            match native_host::register(&data_dir) {
                Ok(b) => {
                    tracing::info!("tarayıcı köprüsü kaydedildi: {}", b.join(", "));
                    for name in b {
                        let _ = app.state::<state::AppState>().db().touch_browser(&name, None, None);
                    }
                }
                Err(e) => tracing::warn!("tarayıcı köprüsü kaydedilemedi: {e}"),
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let st = window.state::<state::AppState>();
                let s = st.engine.settings();
                if s.general.close_to_tray && s.general.run_in_tray && !st.quitting.load(Ordering::Acquire) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::finished_log,
            commands::check_all_updates,
            commands::seasonal_theme,
            commands::ui_config,
            commands::report_info,
            commands::reset_install_id,
            commands::report_preview,
            commands::report_send,
            commands::ui_config_valid,
            commands::set_seasonal_icon,
            commands::apply_updates,
            commands::clipboard_read,
            commands::clipboard_write,
            commands::clear_finished_log,
            commands::clear_errors,
            commands::remove_many,
            commands::check_update,
            commands::site_info,
            commands::extension_setup,
            commands::tool_busy,
            commands::playlist_info,
            commands::add_many,
            commands::open_extensions_page,
            commands::tool_status,
            commands::install_tools,
            commands::update_ytdlp,
            commands::list_downloads,
            commands::get_stats,
            commands::get_settings,
            commands::save_settings,
            commands::list_categories,
            commands::save_category,
            commands::delete_category,
            commands::list_queues,
            commands::save_queue,
            commands::delete_queue,
            commands::list_site_rules,
            commands::add_site_rule,
            commands::delete_site_rule,
            commands::recent_errors,
            commands::probe_url,
            commands::add_download,
            commands::start_download,
            commands::pause_download,
            commands::cancel_download,
            commands::restart_download,
            commands::remove_download,
            commands::set_download_limit,
            commands::download_detail,
            commands::pause_all,
            commands::resume_all,
            commands::list_schedules,
            commands::add_schedule,
            commands::delete_schedule,
            commands::toggle_schedule,
            commands::get_after_done,
            commands::set_after_done,
            commands::perform_after_done,
            commands::export_config,
            commands::import_config,
            commands::quit_app,
            commands::discard_pending,
            commands::pending_external,
            commands::set_proxy_password,
            commands::test_proxy,
        ])
        .run(tauri::generate_context!())
        .expect("Nexus Download Manager başlatılamadı");
}
