use std::path::PathBuf;
use std::sync::Arc;

use dm_db::{
    Database, DouyinAccountRow, DownloadRow, LiveEventRow, LiveRecordPrefs, LiveRecordingRow,
    Settings, TranscribeTaskRow,
};
use dm_download::DownloadHub;
use dm_live::{LiveDashboardSnapshot, LiveMonitorHub, LiveRoomSnapshot};
use dm_net::ProbeInfo;
use serde::Serialize;
use tauri::{AppHandle, State};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeaderPair {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadFallback {
    pub url: String,
    #[serde(default)]
    pub headers: Vec<HeaderPair>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    effective_proxy: String,
    data_dir: String,
    client_platform: &'static str,
    client_arch: &'static str,
}

fn effective_api_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if !trimmed.is_empty() && trimmed != "http://127.0.0.1:3020" {
        return trimmed.to_string();
    }
    if let Some(env_default) = option_env!("DATAMEDIA_DEFAULT_API_BASE") {
        let env_trimmed = env_default.trim().trim_end_matches('/');
        if !env_trimmed.is_empty() {
            return env_trimmed.to_string();
        }
    }
    "http://127.0.0.1:3030/api".to_string()
}

fn view(mut settings: Settings) -> Result<SettingsView, String> {
    settings.api_base = effective_api_base(&settings.api_base);
    let effective_proxy = dm_net::resolve_effective_proxy(&settings).unwrap_or_default();
    let data_dir = dm_core::data_root()
        .map(|path| path.display().to_string())
        .map_err(|error| error.to_string())?;
    Ok(SettingsView {
        settings,
        effective_proxy,
        data_dir,
        client_platform: std::env::consts::OS,
        client_arch: std::env::consts::ARCH,
    })
}

fn pairs(headers: Vec<HeaderPair>) -> Vec<(String, String)> {
    headers
        .into_iter()
        .map(|header| (header.name, header.value))
        .collect()
}

#[tauri::command]
pub fn get_settings(db: State<'_, Arc<Database>>) -> Result<SettingsView, String> {
    view(db.settings().map_err(|error| error.to_string())?)
}

#[tauri::command]
pub fn save_settings(db: State<'_, Arc<Database>>, settings: Settings) -> Result<SettingsView, String> {
    view(db.save_settings(&settings).map_err(|error| error.to_string())?)
}

#[tauri::command]
pub async fn pick_directory() -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(|| rfd::FileDialog::new().pick_folder())
        .await
        .map_err(|error| error.to_string())?;
    Ok(picked.map(|path| path.display().to_string()))
}

#[tauri::command]
pub async fn probe_url(
    db: State<'_, Arc<Database>>,
    url: String,
    headers: Vec<HeaderPair>,
) -> Result<ProbeInfo, String> {
    let settings = db.settings().map_err(|error| error.to_string())?;
    dm_net::probe_url(&settings, &url, &pairs(headers))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn start_download(
    hub: State<'_, DownloadHub>,
    url: String,
    filename: Option<String>,
    headers: Vec<HeaderPair>,
    fallbacks: Option<Vec<DownloadFallback>>,
    content_key: Option<String>,
) -> Result<DownloadRow, String> {
    let fallback_sources = fallbacks
        .unwrap_or_default()
        .into_iter()
        .map(|item| dm_download::DownloadSource {
            url: item.url,
            headers: pairs(item.headers),
        })
        .collect();
    hub.start(url, filename, pairs(headers), fallback_sources, content_key)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn pause_download(hub: State<'_, DownloadHub>, id: String) -> Result<(), String> {
    hub.pause(&id).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn resume_download(hub: State<'_, DownloadHub>, id: String) -> Result<(), String> {
    hub.resume(&id).await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn remove_download(
    hub: State<'_, DownloadHub>,
    id: String,
    delete_file: bool,
) -> Result<(), String> {
    hub.remove(&id, delete_file)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_downloads(db: State<'_, Arc<Database>>) -> Result<Vec<DownloadRow>, String> {
    db.list_downloads().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    let target = PathBuf::from(&path);
    let target = if target.exists() {
        target
    } else {
        target
            .parent()
            .map(|parent| parent.to_path_buf())
            .unwrap_or(target)
    };
    reveal(&target).map_err(|error| error.to_string())
}

fn reveal(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::new(std::io::ErrorKind::Other, "无法打开所在位置"))
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer");
        if path.is_dir() {
            cmd.arg(path);
        } else {
            // explorer.exe forwards to the existing shell process and often exits with code 1 on success.
            cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        }
        cmd.spawn().map(|_| ())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let status = std::process::Command::new("xdg-open").arg(dir).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::new(std::io::ErrorKind::Other, "无法打开所在位置"))
        }
    }
}

#[tauri::command]
pub async fn merge_videos(
    hub: State<'_, DownloadHub>,
    source_paths: Vec<String>,
    output_name: String,
    delete_source_ids: Vec<String>,
) -> Result<crate::merge::MergeResult, String> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::merge::merge_videos(source_paths, output_name, None)
    })
    .await
    .map_err(|error| error.to_string())??;

    for id in delete_source_ids {
        let _ = hub.remove(&id, true).await;
    }

    Ok(result)
}

#[tauri::command]
pub async fn pick_media_file(filters: Vec<String>) -> Result<Option<crate::media::MediaFileInfo>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new();
        if !filters.is_empty() {
            let refs: Vec<&str> = filters.iter().map(String::as_str).collect();
            dialog = dialog.add_filter("媒体文件", &refs);
        }
        dialog.pick_file()
    })
    .await
    .map_err(|error| error.to_string())?;

    match picked {
        Some(path) => Ok(Some(crate::media::inspect_media_file(&path)?)),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn extract_audio_local(
    db: State<'_, Arc<Database>>,
    input_path: String,
    format: String,
) -> Result<crate::media::LocalConvertResult, String> {
    let settings = db.settings().map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::media::extract_audio_local(input_path, format, settings.download_dir)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn video_to_gif_local(
    db: State<'_, Arc<Database>>,
    input_path: String,
    start_sec: f64,
    duration_sec: f64,
    fps: u32,
    width: u32,
) -> Result<crate::media::LocalConvertResult, String> {
    let settings = db.settings().map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::media::video_to_gif_local(
            input_path,
            start_sec,
            duration_sec,
            fps,
            width,
            settings.download_dir,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn prepare_audio_for_transcribe(
    input_path: String,
) -> Result<crate::media::PreparedAudioResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::media::prepare_audio_for_transcribe(input_path)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn upload_file_to_presigned_url(
    db: State<'_, Arc<Database>>,
    file_path: String,
    upload_url: String,
    content_type: String,
    remove_after: bool,
) -> Result<(), String> {
    let settings = db.settings().map_err(|error| error.to_string())?;
    let path = PathBuf::from(&file_path);
    let result = dm_net::upload_file_put(&settings, &path, &upload_url, &content_type)
        .await
        .map_err(|error| error.to_string());
    if remove_after {
        let _ = std::fs::remove_file(&path);
    }
    result
}

#[tauri::command]
pub async fn google_oauth_login(
    google_auth: State<'_, Arc<crate::google_auth::GoogleAuthState>>,
    site_origin: String,
    client_id: String,
) -> Result<crate::google_auth::GoogleOAuthResult, String> {
    let state = Arc::clone(google_auth.inner());
    tauri::async_runtime::spawn_blocking(move || {
        crate::google_auth::run_google_oauth(state, site_origin, client_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn cancel_google_oauth_login(
    google_auth: State<'_, Arc<crate::google_auth::GoogleAuthState>>,
) -> Result<(), String> {
    google_auth.cancel_active();
    Ok(())
}

#[tauri::command]
pub async fn live_get_dashboard(
    live: State<'_, LiveMonitorHub>,
) -> Result<LiveDashboardSnapshot, String> {
    Ok(live.dashboard_snapshot().await)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn live_add_rooms(
    live: State<'_, LiveMonitorHub>,
    inputs: Vec<String>,
    tag: Option<String>,
    keywords: Option<String>,
    min_gift_diamond: Option<i64>,
    account_id: Option<String>,
    record_mode: Option<String>,
    transcribe_mode: Option<String>,
    record_quality: Option<String>,
    segment_minutes: Option<i64>,
    auto_start: Option<bool>,
) -> Result<Vec<LiveRoomSnapshot>, String> {
    live.add_rooms(
        inputs,
        tag.unwrap_or_default(),
        keywords.unwrap_or_default(),
        min_gift_diamond.unwrap_or(0),
        account_id.unwrap_or_default(),
        record_mode.unwrap_or_else(|| "none".into()),
        transcribe_mode.unwrap_or_else(|| "none".into()),
        record_quality.unwrap_or_else(|| "origin".into()),
        segment_minutes.unwrap_or(30),
        auto_start.unwrap_or(true),
    )
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn live_remove_room(live: State<'_, LiveMonitorHub>, id: String) -> Result<(), String> {
    live.remove_room(&id)
        .await
        .map_err(|error| error.to_string())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn live_update_room_rules(
    live: State<'_, LiveMonitorHub>,
    id: String,
    tag: String,
    keywords: String,
    min_gift_diamond: i64,
    account_id: String,
    record_mode: Option<String>,
    transcribe_mode: Option<String>,
    record_quality: Option<String>,
    segment_minutes: Option<i64>,
) -> Result<Option<LiveRoomSnapshot>, String> {
    live.update_room_rules(
        &id,
        &tag,
        &keywords,
        min_gift_diamond,
        &account_id,
        record_mode.as_deref().unwrap_or("none"),
        transcribe_mode.as_deref().unwrap_or("none"),
        record_quality.as_deref().unwrap_or("origin"),
        segment_minutes.unwrap_or(30),
    )
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn live_toggle_recording(
    live: State<'_, LiveMonitorHub>,
    id: String,
    enable: bool,
    mode: Option<String>,
) -> Result<(), String> {
    live.toggle_room_recording(&id, enable, mode).await;
    Ok(())
}

#[tauri::command]
pub fn live_list_recordings(
    db: State<'_, Arc<Database>>,
    room_key: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<LiveRecordingRow>, String> {
    db.list_live_recordings(room_key.as_deref(), limit.unwrap_or(300))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn live_delete_recording(
    db: State<'_, Arc<Database>>,
    id: String,
    delete_file: Option<bool>,
) -> Result<(), String> {
    let path = db
        .delete_live_recording(&id)
        .map_err(|error| error.to_string())?;
    if delete_file.unwrap_or(false) {
        if let Some(p) = path {
            let _ = std::fs::remove_file(p);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn live_get_record_prefs(db: State<'_, Arc<Database>>) -> Result<LiveRecordPrefs, String> {
    db.get_live_record_prefs()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn live_save_record_prefs(
    db: State<'_, Arc<Database>>,
    prefs: LiveRecordPrefs,
) -> Result<LiveRecordPrefs, String> {
    db.save_live_record_prefs(&prefs)
        .map_err(|error| error.to_string())?;
    Ok(prefs)
}

#[tauri::command]
pub async fn live_test_webhook(url: String) -> Result<(), String> {
    dm_live::send_webhook_notice_result(
        &url,
        "✅ DataMedia 直播监控测试通知\n群机器人连接成功，开播提醒与关键词/礼物告警将实时推送至此。",
    )
    .await
}

#[tauri::command]
pub async fn live_start_room(live: State<'_, LiveMonitorHub>, id: String) -> Result<(), String> {
    live.start_room(&id).await;
    Ok(())
}

#[tauri::command]
pub async fn live_stop_room(live: State<'_, LiveMonitorHub>, id: String) -> Result<(), String> {
    live.stop_room(&id).await;
    Ok(())
}

#[tauri::command]
pub async fn live_start_all(live: State<'_, LiveMonitorHub>) -> Result<(), String> {
    live.start_all().await;
    Ok(())
}

#[tauri::command]
pub async fn live_stop_all(live: State<'_, LiveMonitorHub>) -> Result<(), String> {
    live.stop_all().await;
    Ok(())
}

#[tauri::command]
pub async fn live_focus_room(
    live: State<'_, LiveMonitorHub>,
    id: Option<String>,
) -> Result<(), String> {
    live.set_focused_room(id).await;
    Ok(())
}

#[tauri::command]
pub async fn live_list_events(
    db: State<'_, Arc<Database>>,
    room_key: Option<String>,
    event_type: Option<String>,
    alerts_only: Option<bool>,
    limit: Option<usize>,
) -> Result<Vec<LiveEventRow>, String> {
    let db = db.inner().clone();
    tokio::task::spawn_blocking(move || {
        db.list_live_events(
            room_key.as_deref(),
            event_type.as_deref(),
            alerts_only.unwrap_or(false),
            limit.unwrap_or(120),
        )
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn live_clear_events(
    db: State<'_, Arc<Database>>,
    room_key: Option<String>,
) -> Result<usize, String> {
    db.clear_live_events(room_key.as_deref())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn live_export_events_csv(
    db: State<'_, Arc<Database>>,
    room_key: Option<String>,
    event_type: Option<String>,
    alerts_only: Option<bool>,
) -> Result<Option<String>, String> {
    let default_name = match room_key.as_deref().filter(|s| !s.is_empty()) {
        Some(rk) => format!("douyin_live_{rk}.csv"),
        None => "douyin_live_events.csv".to_string(),
    };
    let picked = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("CSV", &["csv"])
            .save_file()
    })
    .await
    .map_err(|error| error.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };

    let db_clone = Arc::clone(db.inner());
    let out_path = path.clone();
    let count = tauri::async_runtime::spawn_blocking(move || {
        let file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
        let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
        db_clone
            .export_live_events_csv(
                room_key.as_deref(),
                event_type.as_deref(),
                alerts_only.unwrap_or(false),
                &mut writer,
            )
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|error| error.to_string())??;

    Ok(Some(format!("{}（共 {} 条）", path.display(), count)))
}

#[tauri::command]
pub fn live_open_douyin_login(
    signer: State<'_, Arc<crate::live_signer::TauriLiveSigner>>,
) -> Result<(), String> {
    signer.open_login_window()
}

#[tauri::command]
pub async fn live_sync_douyin_login(
    signer: State<'_, Arc<crate::live_signer::TauriLiveSigner>>,
    hide_window: Option<bool>,
) -> Result<crate::live_signer::DouyinLoginStatus, String> {
    signer.sync_login_cookies(hide_window.unwrap_or(true)).await
}

#[tauri::command]
pub async fn live_get_douyin_login_status(
    signer: State<'_, Arc<crate::live_signer::TauriLiveSigner>>,
) -> Result<crate::live_signer::DouyinLoginStatus, String> {
    Ok(signer.login_status().await)
}

#[tauri::command]
pub fn douyin_list_accounts(db: State<'_, Arc<Database>>) -> Result<Vec<DouyinAccountRow>, String> {
    db.list_douyin_accounts().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn douyin_save_account(
    db: State<'_, Arc<Database>>,
    signer: State<'_, Arc<crate::live_signer::TauriLiveSigner>>,
    account_id: Option<String>,
    nickname: Option<String>,
) -> Result<DouyinAccountRow, String> {
    signer
        .save_logged_in_account(db.inner(), account_id, nickname.unwrap_or_default())
        .await
}

#[tauri::command]
pub fn douyin_rename_account(
    db: State<'_, Arc<Database>>,
    id: String,
    nickname: String,
) -> Result<Option<DouyinAccountRow>, String> {
    db.rename_douyin_account(&id, nickname.trim())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn douyin_delete_account(
    db: State<'_, Arc<Database>>,
    live: State<'_, LiveMonitorHub>,
    id: String,
) -> Result<(), String> {
    db.delete_douyin_account(&id).map_err(|e| e.to_string())?;
    live.clear_account_binding(&id).await;
    Ok(())
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueTranscribeItem {
    pub source_type: String,
    #[serde(default)]
    pub source_ref: String,
    pub title: String,
    pub file_path: String,
}

#[tauri::command]
pub fn transcribe_list_tasks(
    db: State<'_, Arc<Database>>,
) -> Result<Vec<TranscribeTaskRow>, String> {
    db.list_transcribe_tasks().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn transcribe_enqueue_tasks(
    db: State<'_, Arc<Database>>,
    items: Vec<EnqueueTranscribeItem>,
) -> Result<Vec<TranscribeTaskRow>, String> {
    let mut created = Vec::new();
    let base_now = dm_db::now_ms();
    for (idx, item) in items.into_iter().enumerate() {
        let path = item.file_path.trim().to_string();
        if path.is_empty() {
            continue;
        }
        let now = base_now + idx as i64;
        let row = TranscribeTaskRow {
            id: format!("tr-{now}-{idx:03}"),
            source_type: item.source_type,
            source_ref: item.source_ref,
            title: item.title.trim().to_string(),
            file_path: path,
            duration_sec: 0,
            status: "queued".into(),
            percent: 0,
            transcript: String::new(),
            segments_json: "[]".into(),
            error: None,
            created_at: now,
            updated_at: now,
        };
        db.insert_transcribe_task(&row).map_err(|e| e.to_string())?;
        created.push(row);
    }
    Ok(created)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn transcribe_update_task(
    db: State<'_, Arc<Database>>,
    id: String,
    status: String,
    percent: i64,
    duration_sec: Option<i64>,
    transcript: Option<String>,
    segments_json: Option<String>,
    error: Option<String>,
) -> Result<Option<TranscribeTaskRow>, String> {
    db.update_transcribe_task(
        &id,
        &status,
        percent,
        duration_sec,
        transcript.as_deref(),
        segments_json.as_deref(),
        error.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn transcribe_remove_task(db: State<'_, Arc<Database>>, id: String) -> Result<(), String> {
    db.delete_transcribe_task(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn transcribe_clear_completed(db: State<'_, Arc<Database>>) -> Result<usize, String> {
    db.clear_completed_transcribe_tasks()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn transcribe_export_text(
    default_name: String,
    content: String,
    ext: Option<String>,
) -> Result<Option<String>, String> {
    let ext_clean = ext.unwrap_or_else(|| "txt".into());
    let picked = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(&ext_clean.to_uppercase(), &[ext_clean.as_str()])
            .save_file()
    })
    .await
    .map_err(|error| error.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };
    std::fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

// ─── 本地 Whisper 引擎与离线转文本 ────────────────────────────────────────

#[tauri::command]
pub fn whisper_get_status() -> Result<crate::whisper::WhisperStatus, String> {
    crate::whisper::get_status()
}

#[tauri::command]
pub fn whisper_save_config(
    config: crate::whisper::WhisperConfig,
) -> Result<crate::whisper::WhisperStatus, String> {
    crate::whisper::save_config(config)?;
    crate::whisper::get_status()
}

#[tauri::command]
pub async fn whisper_install_engine(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    whisper_state: State<'_, Arc<crate::whisper::WhisperManagerState>>,
) -> Result<crate::whisper::WhisperStatus, String> {
    let proxy = db
        .settings()
        .ok()
        .and_then(|s| dm_net::resolve_effective_proxy(&s).ok());
    crate::whisper::install_engine(app, whisper_state.inner().clone(), proxy).await
}

#[tauri::command]
pub async fn whisper_download_model(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    whisper_state: State<'_, Arc<crate::whisper::WhisperManagerState>>,
    model_id: String,
    mirror: Option<String>,
) -> Result<crate::whisper::WhisperStatus, String> {
    let proxy = db
        .settings()
        .ok()
        .and_then(|s| dm_net::resolve_effective_proxy(&s).ok());
    crate::whisper::download_model(app, whisper_state.inner().clone(), model_id, mirror, proxy).await
}

#[tauri::command]
pub fn whisper_cancel_download(
    whisper_state: State<'_, Arc<crate::whisper::WhisperManagerState>>,
    target: String,
) -> bool {
    whisper_state.cancel(&target)
}

#[tauri::command]
pub fn whisper_delete_model(filename: String) -> Result<crate::whisper::WhisperStatus, String> {
    crate::whisper::delete_model(&filename)
}

#[tauri::command]
pub async fn whisper_pick_binary() -> Result<Option<crate::whisper::WhisperStatus>, String> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        let dialog = rfd::FileDialog::new().set_title("选择 whisper-cli 可执行文件");
        #[cfg(windows)]
        let dialog = dialog.add_filter("可执行文件", &["exe"]);
        dialog.pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };
    let mut cfg = crate::whisper::load_config();
    cfg.custom_binary_path = path.display().to_string();
    crate::whisper::save_config(cfg)?;
    Ok(Some(crate::whisper::get_status()?))
}

#[tauri::command]
pub async fn whisper_import_model() -> Result<Option<crate::whisper::WhisperStatus>, String> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("导入 Whisper GGML 模型文件 (.bin)")
            .add_filter("Whisper GGML 模型", &["bin"])
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };
    let status = tauri::async_runtime::spawn_blocking(move || crate::whisper::import_model_file(&path))
        .await
        .map_err(|e| e.to_string())??;
    Ok(Some(status))
}

#[tauri::command]
pub async fn transcribe_local_whisper(
    app: AppHandle,
    task_id: String,
    input_path: String,
) -> Result<crate::whisper::LocalTranscribeResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::whisper::run_local_transcribe(&app, &task_id, &input_path)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ─── 内置 TinyASR 极速离线与实时流式转文本 ────────────────────────────────

#[tauri::command]
pub fn tinyasr_get_status() -> Result<crate::tinyasr::TinyAsrStatus, String> {
    crate::tinyasr::get_status()
}

#[tauri::command]
pub fn tinyasr_save_config(
    tinyasr_state: State<'_, Arc<crate::tinyasr::TinyAsrManagerState>>,
    config: crate::tinyasr::TinyAsrConfig,
) -> Result<crate::tinyasr::TinyAsrStatus, String> {
    crate::tinyasr::save_config(config)?;
    tinyasr_state.invalidate_model_cache();
    crate::tinyasr::get_status()
}

#[tauri::command]
pub async fn tinyasr_download_model(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    tinyasr_state: State<'_, Arc<crate::tinyasr::TinyAsrManagerState>>,
    model_id: String,
    mirror: Option<String>,
) -> Result<crate::tinyasr::TinyAsrStatus, String> {
    let proxy = db
        .settings()
        .ok()
        .and_then(|s| dm_net::resolve_effective_proxy(&s).ok());
    crate::tinyasr::download_model(
        app,
        tinyasr_state.inner().clone(),
        model_id,
        mirror,
        proxy,
    )
    .await
}

#[tauri::command]
pub fn tinyasr_cancel_download(
    tinyasr_state: State<'_, Arc<crate::tinyasr::TinyAsrManagerState>>,
    target: String,
) -> bool {
    tinyasr_state.cancel(&target)
}

#[tauri::command]
pub fn tinyasr_delete_model(
    tinyasr_state: State<'_, Arc<crate::tinyasr::TinyAsrManagerState>>,
    filename: String,
) -> Result<crate::tinyasr::TinyAsrStatus, String> {
    crate::tinyasr::delete_model(tinyasr_state.inner(), &filename)
}

#[tauri::command]
pub async fn tinyasr_import_model(
    tinyasr_state: State<'_, Arc<crate::tinyasr::TinyAsrManagerState>>,
) -> Result<Option<crate::tinyasr::TinyAsrStatus>, String> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("导入 TinyASR 模型文件 (.tzf / .tzf.gz / silero_vad.onnx)")
            .add_filter("TinyASR 模型", &["tzf", "gz", "onnx"])
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };
    let state_clone = tinyasr_state.inner().clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        crate::tinyasr::import_model_file(&state_clone, &path)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(Some(status))
}

#[tauri::command]
pub async fn transcribe_local_tinyasr(
    app: AppHandle,
    tinyasr_state: State<'_, Arc<crate::tinyasr::TinyAsrManagerState>>,
    task_id: String,
    input_path: String,
) -> Result<crate::whisper::LocalTranscribeResult, String> {
    crate::tinyasr::run_offline_transcribe(
        app,
        tinyasr_state.inner().clone(),
        task_id,
        input_path,
    )
    .await
}

#[tauri::command]
pub fn tinyasr_get_live_captions(
    tinyasr_state: State<'_, Arc<crate::tinyasr::TinyAsrManagerState>>,
) -> Vec<crate::tinyasr::LiveAsrCaptionEvent> {
    tinyasr_state.list_live_snapshots()
}
