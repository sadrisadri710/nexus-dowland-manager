mod commands;
mod state;

use tauri::{Emitter, Manager};

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let state = state::AppState::init(data_dir)?;
            let engine = state.engine.clone();
            app.manage(state);
            // Motorun arka plan görevleri Tauri'nin tokio çalışma zamanında koşar.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                engine.spawn_background();
                let mut rx = engine.subscribe();
                loop {
                    match rx.recv().await {
                        Ok(ev) => {
                            let _ = handle.emit("engine", ev);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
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
        ])
        .run(tauri::generate_context!())
        .expect("Nexus Download Manager başlatılamadı");
}
