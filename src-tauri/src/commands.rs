use std::path::PathBuf;
use std::sync::Arc;

use dm_db::{Database, DownloadRow, Settings};
use dm_download::DownloadHub;
use dm_net::ProbeInfo;
use serde::Serialize;
use tauri::State;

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
