//! Whisper 引擎一键安装与模型文件下载/导入/删除。

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use super::config::{
    find_homebrew, get_status, load_config, resolve_whisper_binary, save_config, whisper_bin_dir,
    whisper_models_dir, MODEL_CATALOG,
};
use super::runner::build_hidden_command;
use super::types::{WhisperDownloadProgress, WhisperManagerState, WhisperStatus};

fn emit_download(app: &AppHandle, progress: WhisperDownloadProgress) {
    let _ = app.emit("whisper://download-progress", &progress);
}

fn build_http_client(proxy_url: Option<&str>) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(10))
        .user_agent("DataMedia-Desktop/1.0");
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        let proxy = reqwest::Proxy::all(p).map_err(|e| format!("代理配置无效：{e}"))?;
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|e| format!("初始化网络客户端失败：{e}"))
}

async fn stream_download_to_file(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    dest_part: &Path,
    target: &str,
    cancel: &AtomicBool,
    label: &str,
) -> Result<u64, String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("请求下载失败：{e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下载失败，服务器返回 HTTP {}", resp.status().as_u16()));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let mut file = fs::File::create(dest_part).map_err(|e| format!("创建临时文件失败：{e}"))?;
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取下载数据失败：{e}"))?
    {
        if cancel.load(Ordering::SeqCst) {
            drop(file);
            let _ = fs::remove_file(dest_part);
            emit_download(
                app,
                WhisperDownloadProgress {
                    target: target.to_string(),
                    status: "cancelled".to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent: 0,
                    message: "已取消下载".to_string(),
                },
            );
            return Err("已取消下载".to_string());
        }

        file.write_all(&chunk)
            .map_err(|e| format!("写入文件失败：{e}"))?;
        downloaded += chunk.len() as u64;

        if last_emit.elapsed() >= Duration::from_millis(160) {
            let pct = if total_bytes > 0 {
                ((downloaded as f64 / total_bytes as f64) * 100.0).min(99.0) as u8
            } else {
                0
            };
            emit_download(
                app,
                WhisperDownloadProgress {
                    target: target.to_string(),
                    status: "downloading".to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent: pct,
                    message: format!("正在下载 {label}..."),
                },
            );
            last_emit = Instant::now();
        }
    }

    file.flush().map_err(|e| format!("刷新文件缓存失败：{e}"))?;
    Ok(downloaded)
}

/// 一键安装本地 whisper-cli 引擎
pub async fn install_engine(
    app: AppHandle,
    state: Arc<WhisperManagerState>,
    proxy_url: Option<String>,
) -> Result<WhisperStatus, String> {
    let cfg = load_config();
    if resolve_whisper_binary(&cfg).is_some() {
        emit_download(
            &app,
            WhisperDownloadProgress {
                target: "engine".to_string(),
                status: "completed".to_string(),
                downloaded_bytes: 0,
                total_bytes: 0,
                percent: 100,
                message: "本地 Whisper 引擎已就绪".to_string(),
            },
        );
        return get_status();
    }

    let cancel = state.register_cancel("engine");
    let result = install_engine_inner(&app, proxy_url.as_deref(), &cancel).await;
    state.clear_cancel("engine");

    match result {
        Ok(()) => {
            emit_download(
                &app,
                WhisperDownloadProgress {
                    target: "engine".to_string(),
                    status: "completed".to_string(),
                    downloaded_bytes: 0,
                    total_bytes: 0,
                    percent: 100,
                    message: "Whisper 引擎安装完成".to_string(),
                },
            );
            get_status()
        }
        Err(err) => {
            emit_download(
                &app,
                WhisperDownloadProgress {
                    target: "engine".to_string(),
                    status: "failed".to_string(),
                    downloaded_bytes: 0,
                    total_bytes: 0,
                    percent: 0,
                    message: err.clone(),
                },
            );
            Err(err)
        }
    }
}

async fn install_engine_inner(
    app: &AppHandle,
    proxy_url: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = (proxy_url, cancel, whisper_bin_dir, build_hidden_command::<&str>);
        let Some(brew) = find_homebrew() else {
            return Err(
                "未检测到 Homebrew。请在终端先安装 Homebrew（或运行 brew install whisper-cpp），安装后点击「重新检测」即可，也可点击「手动选择」指定 whisper-cli 文件。".to_string(),
            );
        };

        emit_download(
            app,
            WhisperDownloadProgress {
                target: "engine".to_string(),
                status: "installing".to_string(),
                downloaded_bytes: 0,
                total_bytes: 0,
                percent: 25,
                message: "正在通过 Homebrew 安装 whisper-cpp（首次约需 1-2 分钟）...".to_string(),
            },
        );

        let output = tauri::async_runtime::spawn_blocking(move || {
            let mut cmd = Command::new(&brew);
            cmd.arg("install").arg("whisper-cpp");
            cmd.output()
        })
        .await
        .map_err(|e| format!("安装任务异常：{e}"))?
        .map_err(|e| format!("启动 Homebrew 失败：{e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let detail = if stderr.is_empty() {
                "Homebrew 安装失败".to_string()
            } else {
                stderr.lines().last().unwrap_or(&stderr).to_string()
            };
            return Err(format!("安装 whisper-cpp 失败：{detail}"));
        }

        let cfg = load_config();
        if resolve_whisper_binary(&cfg).is_none() {
            return Err("Homebrew 执行完成但未检测到 whisper-cli，请点击「手动选择」定位可执行文件".to_string());
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (find_homebrew, Command::new::<&str>);
        let bin_dir = whisper_bin_dir()?;
        let zip_part = bin_dir.join("whisper-bin-x64.zip.part");
        let zip_path = bin_dir.join("whisper-bin-x64.zip");
        let client = build_http_client(proxy_url)?;
        let url = "https://github.com/ggml-org/whisper.cpp/releases/latest/download/whisper-bin-x64.zip";

        emit_download(
            app,
            WhisperDownloadProgress {
                target: "engine".to_string(),
                status: "downloading".to_string(),
                downloaded_bytes: 0,
                total_bytes: 0,
                percent: 5,
                message: "正在连接下载 Whisper 引擎...".to_string(),
            },
        );

        stream_download_to_file(app, &client, url, &zip_part, "engine", cancel, "Whisper 引擎").await?;
        let _ = fs::rename(&zip_part, &zip_path);

        emit_download(
            app,
            WhisperDownloadProgress {
                target: "engine".to_string(),
                status: "extracting".to_string(),
                downloaded_bytes: 0,
                total_bytes: 0,
                percent: 95,
                message: "正在解压 Whisper 引擎...".to_string(),
            },
        );

        let bin_dir_clone = bin_dir.clone();
        let zip_clone = zip_path.clone();
        let extract = tauri::async_runtime::spawn_blocking(move || {
            let mut cmd = build_hidden_command("tar");
            cmd.arg("-xf").arg(&zip_clone).arg("-C").arg(&bin_dir_clone);
            cmd.output()
        })
        .await
        .map_err(|e| format!("解压任务异常：{e}"))?
        .map_err(|e| format!("调用 tar 解压失败：{e}"))?;

        let _ = fs::remove_file(&zip_path);
        if !extract.status.success() {
            let stderr = String::from_utf8_lossy(&extract.stderr).trim().to_string();
            return Err(format!("解压 Whisper 引擎失败：{stderr}"));
        }

        let cfg = load_config();
        if resolve_whisper_binary(&cfg).is_none() {
            return Err("解压完成但未找到 whisper-cli.exe，请尝试手动选择".to_string());
        }
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (app, proxy_url, cancel, find_homebrew, whisper_bin_dir, build_hidden_command::<&str>, Command::new::<&str>);
        Err("当前系统暂不支持一键自动安装，请先安装 whisper.cpp 后点击「手动选择」指定 whisper-cli".to_string())
    }
}

/// 一键下载指定 Whisper GGML 模型
pub async fn download_model(
    app: AppHandle,
    state: Arc<WhisperManagerState>,
    model_id: String,
    mirror_override: Option<String>,
    proxy_url: Option<String>,
) -> Result<WhisperStatus, String> {
    let entry = MODEL_CATALOG
        .iter()
        .find(|m| m.id == model_id || m.filename == model_id)
        .ok_or_else(|| format!("未找到模型：{model_id}"))?;

    let mut cfg = load_config();
    let mirror = mirror_override
        .filter(|s| s == "hf-mirror" || s == "huggingface")
        .unwrap_or_else(|| cfg.mirror.clone());

    let host = if mirror == "huggingface" {
        "https://huggingface.co"
    } else {
        "https://hf-mirror.com"
    };
    let url = format!("{host}/ggerganov/whisper.cpp/resolve/main/{}", entry.filename);

    let models_dir = whisper_models_dir()?;
    let final_path = models_dir.join(entry.filename);
    let part_path = models_dir.join(format!("{}.part", entry.filename));

    let cancel = state.register_cancel(entry.id);
    let client = build_http_client(proxy_url.as_deref())?;

    emit_download(
        &app,
        WhisperDownloadProgress {
            target: entry.id.to_string(),
            status: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes: entry.size_bytes,
            percent: 1,
            message: format!("正在连接下载 {}...", entry.name),
        },
    );

    let res = stream_download_to_file(
        &app,
        &client,
        &url,
        &part_path,
        entry.id,
        &cancel,
        entry.name,
    )
    .await;
    state.clear_cancel(entry.id);

    match res {
        Ok(bytes) => {
            if bytes < 1_000_000 {
                let _ = fs::remove_file(&part_path);
                return Err("下载文件过小，可能镜像暂时不可用，请切换下载源重试".to_string());
            }
            if final_path.exists() {
                let _ = fs::remove_file(&final_path);
            }
            fs::rename(&part_path, &final_path).map_err(|e| format!("保存模型文件失败：{e}"))?;

            if cfg.active_model.is_empty() {
                cfg.active_model = entry.filename.to_string();
                let _ = save_config(cfg);
            }

            emit_download(
                &app,
                WhisperDownloadProgress {
                    target: entry.id.to_string(),
                    status: "completed".to_string(),
                    downloaded_bytes: bytes,
                    total_bytes: bytes,
                    percent: 100,
                    message: format!("{} 下载完成", entry.name),
                },
            );
            get_status()
        }
        Err(err) => {
            if err != "已取消下载" {
                emit_download(
                    &app,
                    WhisperDownloadProgress {
                        target: entry.id.to_string(),
                        status: "failed".to_string(),
                        downloaded_bytes: 0,
                        total_bytes: 0,
                        percent: 0,
                        message: err.clone(),
                    },
                );
            }
            Err(err)
        }
    }
}

pub fn delete_model(filename: &str) -> Result<WhisperStatus, String> {
    let clean = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无效的模型文件名".to_string())?;
    let path = whisper_models_dir()?.join(clean);
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("删除模型文件失败：{e}"))?;
    }
    let mut cfg = load_config();
    if cfg.active_model == clean {
        cfg.active_model.clear();
        let _ = save_config(cfg);
    }
    get_status()
}

pub fn import_model_file(source: &Path) -> Result<WhisperStatus, String> {
    if !source.is_file() {
        return Err("所选模型文件不存在".to_string());
    }
    let fname = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无效的文件名".to_string())?;
    if !fname.ends_with(".bin") {
        return Err("请选择 Whisper GGML 格式的模型文件（.bin）".to_string());
    }
    let dest = whisper_models_dir()?.join(fname);
    if dest != source {
        fs::copy(source, &dest).map_err(|e| format!("复制模型文件失败：{e}"))?;
    }
    let mut cfg = load_config();
    cfg.active_model = fname.to_string();
    let _ = save_config(cfg);
    get_status()
}
