mod commands;
mod google_auth;
mod live_signer;
mod media;
mod merge;
mod tinyasr;
mod whisper;

use std::sync::Arc;

use dm_db::Database;
use dm_download::DownloadHub;
use dm_live::{LiveHubEvent, LiveMonitorHub};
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
    let whisper_state = Arc::new(whisper::WhisperManagerState::default());
    let tinyasr_state = Arc::new(tinyasr::TinyAsrManagerState::default());
    let (live_hub, mut live_events) =
        tauri::async_runtime::block_on(async { LiveMonitorHub::new(db.clone()) });
    let live_hub_setup = live_hub.clone();
    let db_for_live_asr = db.clone();
    let tinyasr_for_live = tinyasr_state.clone();
    tauri::Builder::default()
        .manage(db)
        .manage(hub)
        .manage(live_hub)
        .manage(google_auth_state)
        .manage(whisper_state)
        .manage(tinyasr_state)
        .setup(move |app| {
            let signer = Arc::new(live_signer::TauriLiveSigner::new(
                app.handle().clone(),
                live_hub_setup.clone(),
            ));
            app.manage(Arc::clone(&signer));
            let live_asr_handler = Arc::new(tinyasr::TinyAsrLiveHandler::new(
                app.handle().clone(),
                db_for_live_asr.clone(),
                tinyasr_for_live.clone(),
            ));
            let hub_for_signer = live_hub_setup.clone();
            let ffmpeg_bin = merge::resolve_ffmpeg();
            tauri::async_runtime::spawn(async move {
                hub_for_signer.set_signer(signer).await;
                hub_for_signer.set_ffmpeg_path(ffmpeg_bin).await;
                hub_for_signer.set_realtime_asr_handler(live_asr_handler).await;
            });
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
                let app_close = app.handle().clone();
                window.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::Destroyed) {
                        if let Some(signer_win) =
                            app_close.get_webview_window(live_signer::SIGNER_WINDOW_LABEL)
                        {
                            let _ = signer_win.destroy();
                        }
                    }
                });
            }
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some(event) = events.recv().await {
                    let _ = handle.emit("download://event", &event);
                }
            });
            let live_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some(event) = live_events.recv().await {
                    match event {
                        LiveHubEvent::Snapshot(snap) => {
                            let _ = live_handle.emit("live://snapshot", &snap);
                        }
                        LiveHubEvent::Event(ev) => {
                            let _ = live_handle.emit("live://event", &ev);
                        }
                        LiveHubEvent::RecordReady(rec) => {
                            let _ = live_handle.emit("live://record-ready", &rec);
                        }
                    }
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
            commands::live_get_dashboard,
            commands::live_add_rooms,
            commands::live_remove_room,
            commands::live_update_room_rules,
            commands::live_toggle_recording,
            commands::live_list_recordings,
            commands::live_delete_recording,
            commands::live_get_record_prefs,
            commands::live_save_record_prefs,
            commands::live_test_webhook,
            commands::live_start_room,
            commands::live_stop_room,
            commands::live_start_all,
            commands::live_stop_all,
            commands::live_focus_room,
            commands::live_list_events,
            commands::live_clear_events,
            commands::live_export_events_csv,
            commands::live_open_douyin_login,
            commands::live_sync_douyin_login,
            commands::live_get_douyin_login_status,
            commands::douyin_list_accounts,
            commands::douyin_save_account,
            commands::douyin_rename_account,
            commands::douyin_delete_account,
            commands::transcribe_list_tasks,
            commands::transcribe_enqueue_tasks,
            commands::transcribe_update_task,
            commands::transcribe_remove_task,
            commands::transcribe_clear_completed,
            commands::transcribe_export_text,
            commands::whisper_get_status,
            commands::whisper_save_config,
            commands::whisper_install_engine,
            commands::whisper_download_model,
            commands::whisper_cancel_download,
            commands::whisper_delete_model,
            commands::whisper_pick_binary,
            commands::whisper_import_model,
            commands::transcribe_local_whisper,
            commands::tinyasr_get_status,
            commands::tinyasr_save_config,
            commands::tinyasr_download_model,
            commands::tinyasr_cancel_download,
            commands::tinyasr_delete_model,
            commands::tinyasr_import_model,
            commands::transcribe_local_tinyasr,
            commands::tinyasr_get_live_captions,
        ])
        .run(tauri::generate_context!())
        .expect("启动 DataMedia 失败");
}
