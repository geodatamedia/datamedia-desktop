mod commands;
mod google_auth;
mod media;
mod merge;

use std::sync::Arc;

use dm_db::Database;
use dm_download::DownloadHub;
use tauri::{Emitter, Manager};

/**
 * 启动 Tauri 壳。
 * 网络和下载在 `dm-net` / `dm-download`，这里只打开库、转发进度，并把命令交给页面。
 */
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = Arc::new(Database::open_default().expect("打开数据库失败"));
    let (hub, mut events) = DownloadHub::new(db.clone());
    hub.set_finisher(std::sync::Arc::new(|path, key| {
        dm_download::decrypt_file(path, key).map_err(|error| error.to_string())
    }));
    let google_auth_state = Arc::new(google_auth::GoogleAuthState::default());
    tauri::Builder::default()
        .manage(db)
        .manage(hub)
        .manage(google_auth_state)
        .setup(move |app| {
            let has_updater_pubkey = app
                .config()
                .plugins
                .0
                .get("updater")
                .and_then(|cfg| cfg.get("pubkey"))
                .and_then(|v| v.as_str())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            if has_updater_pubkey {
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            app.handle().plugin(tauri_plugin_process::init())?;
            if let Some(window) = app.get_webview_window("main") {
                if let Some(monitor) = window
                    .current_monitor()
                    .ok()
                    .flatten()
                    .or_else(|| window.primary_monitor().ok().flatten())
                {
                    let logical = monitor.size().to_logical::<f64>(monitor.scale_factor());
                    let target_w = (logical.width * 0.85).round().max(880.0);
                    let target_h = (logical.height * 0.85).round().max(560.0);
                    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                        target_w, target_h,
                    )));
                    let _ = window.center();
                }
                let _ = window.show();
            }
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some(event) = events.recv().await {
                    let _ = handle.emit("download://event", &event);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::pick_directory,
            commands::probe_url,
            commands::start_download,
            commands::pause_download,
            commands::resume_download,
            commands::remove_download,
            commands::list_downloads,
            commands::reveal_path,
            commands::merge_videos,
            commands::pick_media_file,
            commands::extract_audio_local,
            commands::video_to_gif_local,
            commands::prepare_audio_for_transcribe,
            commands::upload_file_to_presigned_url,
            commands::google_oauth_login,
            commands::cancel_google_oauth_login,
        ])
        .run(tauri::generate_context!())
        .expect("启动 DataMedia 失败");
}
