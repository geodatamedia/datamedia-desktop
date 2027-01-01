//! TinyASR 模型下载（含 Silero VAD 自动补齐、国内镜像与 GitHub 兜底、Gzip 流式解压）、导入与删除。

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use tauri::{AppHandle, Emitter};

use super::config::{
    get_status, load_config, save_config, tinyasr_models_dir, vad_model_path, MODEL_CATALOG,
    SILERO_VAD_FILENAME, SILERO_VAD_GZ, SILERO_VAD_SIZE_BYTES,
};
use super::types::{TinyAsrDownloadProgress, TinyAsrManagerState, TinyAsrStatus};

fn emit_download(app: &AppHandle, progress: TinyAsrDownloadProgress) {
    let _ = app.emit("tinyasr://download-progress", &progress);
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
    builder
        .build()
        .map_err(|e| format!("初始化网络客户端失败：{e}"))
}

fn candidate_urls(mirror: &str, gz_filename: &str) -> Vec<String> {
    if mirror == "huggingface" {
        vec![
            format!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/{gz_filename}"),
            format!("https://raw.githubusercontent.com/dkaraush/tinyasr/main/models/{gz_filename}"),
        ]
    } else {
        vec![
            format!("https://hf-mirror.com/TelegramMessenger/TinyASR/resolve/main/{gz_filename}"),
            format!("https://raw.githubusercontent.com/dkaraush/tinyasr/main/models/{gz_filename}"),
        ]
    }
}

async fn download_with_fallback(
    app: &AppHandle,
    client: &reqwest::Client,
    urls: &[String],
    dest_part: &Path,
    target: &str,
    cancel: &AtomicBool,
    label: &str,
    fallback_total: u64,
) -> Result<u64, String> {
    let mut last_err = String::from("下载失败");
    for url in urls {
        if cancel.load(Ordering::SeqCst) {
            return Err("已取消下载".to_string());
        }
        match stream_download_to_file(
            app,
            client,
            url,
            dest_part,
            target,
            cancel,
            label,
            fallback_total,
        )
        .await
        {
            Ok(bytes) => return Ok(bytes),
            Err(err) => {
                let _ = fs::remove_file(dest_part);
                if err == "已取消下载" {
                    return Err(err);
                }
                last_err = err;
            }
        }
    }
    Err(last_err)
}

#[allow(clippy::too_many_arguments)]
async fn stream_download_to_file(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    dest_part: &Path,
    target: &str,
    cancel: &AtomicBool,
    label: &str,
    fallback_total: u64,
) -> Result<u64, String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("请求下载失败：{e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "下载失败，服务器返回 HTTP {}",
            resp.status().as_u16()
        ));
    }

    let total_bytes = resp.content_length().unwrap_or(fallback_total);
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
                TinyAsrDownloadProgress {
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
            last_emit = Instant::now();
            let percent = if total_bytes > 0 {
                ((downloaded.saturating_mul(92)) / total_bytes).min(92) as u8
            } else {
                0
            };
            emit_download(
                app,
                TinyAsrDownloadProgress {
                    target: target.to_string(),
                    status: "downloading".to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent,
                    message: format!("正在下载 {label}..."),
                },
            );
        }
    }

    file.flush().map_err(|e| format!("刷新文件失败：{e}"))?;
    Ok(downloaded)
}

fn gunzip_file(gz_path: &Path, out_path: &Path) -> Result<u64, String> {
    let gz_file = fs::File::open(gz_path).map_err(|e| format!("打开压缩文件失败：{e}"))?;
    let mut decoder = GzDecoder::new(gz_file);
    let tmp_out = out_path.with_extension("tmp");
    let mut out = fs::File::create(&tmp_out).map_err(|e| format!("创建解压目标失败：{e}"))?;
    let mut buf = vec![0u8; 128 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = decoder
            .read(&mut buf)
            .map_err(|e| format!("解压模型文件失败：{e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("写入解压文件失败：{e}"))?;
        total += n as u64;
    }
    out.flush().map_err(|e| format!("刷新解压文件失败：{e}"))?;
    drop(out);
    if out_path.exists() {
        let _ = fs::remove_file(out_path);
    }
    fs::rename(&tmp_out, out_path).map_err(|e| format!("保存解压文件失败：{e}"))?;
    Ok(total)
}

async fn ensure_vad_installed(
    app: &AppHandle,
    client: &reqwest::Client,
    mirror: &str,
    target: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let vad_path = vad_model_path()?;
    if fs::metadata(&vad_path)
        .map(|m| m.is_file() && m.len() > 200_000)
        .unwrap_or(false)
    {
        return Ok(());
    }

    let part_gz = tinyasr_models_dir()?.join(format!("{SILERO_VAD_GZ}.part"));
    emit_download(
        app,
        TinyAsrDownloadProgress {
            target: target.to_string(),
            status: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes: SILERO_VAD_SIZE_BYTES,
            percent: 1,
            message: "正在下载基础语音检测组件 (Silero VAD ~1.9 MB)...".to_string(),
        },
    );

    let urls = candidate_urls(mirror, SILERO_VAD_GZ);
    let bytes = download_with_fallback(
        app,
        client,
        &urls,
        &part_gz,
        target,
        cancel,
        "Silero VAD",
        SILERO_VAD_SIZE_BYTES,
    )
    .await?;

    if bytes < 100_000 {
        let _ = fs::remove_file(&part_gz);
        return Err("Silero VAD 下载异常，请切换下载源重试".to_string());
    }

    let part_clone = part_gz.clone();
    let vad_clone = vad_path.clone();
    let res = tauri::async_runtime::spawn_blocking(move || gunzip_file(&part_clone, &vad_clone))
        .await
        .map_err(|e| format!("解压任务异常：{e}"))?;
    let _ = fs::remove_file(&part_gz);
    res?;
    Ok(())
}

/// 一键下载指定 TinyASR 模型（自动补齐 Silero VAD 并解压 .tzf.gz -> .tzf）
pub async fn download_model(
    app: AppHandle,
    state: Arc<TinyAsrManagerState>,
    model_id: String,
    mirror_override: Option<String>,
    proxy_url: Option<String>,
) -> Result<TinyAsrStatus, String> {
    let entry = MODEL_CATALOG
        .iter()
        .find(|m| m.id == model_id || m.filename == model_id)
        .ok_or_else(|| format!("未找到 TinyASR 模型：{model_id}"))?;

    let mut cfg = load_config();
    let mirror = mirror_override
        .filter(|s| s == "hf-mirror" || s == "huggingface")
        .unwrap_or_else(|| cfg.mirror.clone());

    let models_dir = tinyasr_models_dir()?;
    let final_path = models_dir.join(entry.filename);
    let part_gz_path = models_dir.join(format!("{}.part", entry.gz_filename));

    let cancel = state.register_cancel(entry.id);
    let client = build_http_client(proxy_url.as_deref())?;

    let result: Result<u64, String> = async {
        ensure_vad_installed(&app, &client, &mirror, entry.id, &cancel).await?;

        emit_download(
            &app,
            TinyAsrDownloadProgress {
                target: entry.id.to_string(),
                status: "downloading".to_string(),
                downloaded_bytes: 0,
                total_bytes: entry.size_bytes,
                percent: 2,
                message: format!("正在连接下载 {}...", entry.name),
            },
        );

        let urls = candidate_urls(&mirror, entry.gz_filename);
        let gz_bytes = download_with_fallback(
            &app,
            &client,
            &urls,
            &part_gz_path,
            entry.id,
            &cancel,
            entry.name,
            entry.size_bytes,
        )
        .await?;

        if gz_bytes < 5_000_000 {
            let _ = fs::remove_file(&part_gz_path);
            return Err("下载文件过小，镜像可能暂时不可用，请切换下载源重试".to_string());
        }

        emit_download(
            &app,
            TinyAsrDownloadProgress {
                target: entry.id.to_string(),
                status: "extracting".to_string(),
                downloaded_bytes: gz_bytes,
                total_bytes: gz_bytes,
                percent: 95,
                message: format!("正在解压 {}...", entry.name),
            },
        );

        let gz_clone = part_gz_path.clone();
        let out_clone = final_path.clone();
        let unpacked = tauri::async_runtime::spawn_blocking(move || gunzip_file(&gz_clone, &out_clone))
            .await
            .map_err(|e| format!("解压任务异常：{e}"))??;
        let _ = fs::remove_file(&part_gz_path);
        Ok(unpacked)
    }
    .await;

    state.clear_cancel(entry.id);

    match result {
        Ok(unpacked_bytes) => {
            if cfg.active_model.is_empty() {
                cfg.active_model = entry.filename.to_string();
                cfg.language = entry.default_lang.to_string();
                let _ = save_config(cfg);
            }
            state.invalidate_model_cache();
            emit_download(
                &app,
                TinyAsrDownloadProgress {
                    target: entry.id.to_string(),
                    status: "completed".to_string(),
                    downloaded_bytes: unpacked_bytes,
                    total_bytes: unpacked_bytes,
                    percent: 100,
                    message: format!("{} 已就绪", entry.name),
                },
            );
            get_status()
        }
        Err(err) => {
            let _ = fs::remove_file(&part_gz_path);
            if err != "已取消下载" {
                emit_download(
                    &app,
                    TinyAsrDownloadProgress {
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

pub fn delete_model(state: &TinyAsrManagerState, filename: &str) -> Result<TinyAsrStatus, String> {
    let clean = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无效的模型文件名".to_string())?;
    if clean == SILERO_VAD_FILENAME {
        return Err("Silero VAD 为基础语音检测组件，不可单独删除".to_string());
    }
    let path = tinyasr_models_dir()?.join(clean);
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("删除模型文件失败：{e}"))?;
    }
    let mut cfg = load_config();
    if cfg.active_model == clean {
        cfg.active_model.clear();
        let _ = save_config(cfg);
    }
    state.invalidate_model_cache();
    get_status()
}

pub fn import_model_file(state: &TinyAsrManagerState, source: &Path) -> Result<TinyAsrStatus, String> {
    if !source.is_file() {
        return Err("所选模型文件不存在".to_string());
    }
    let fname = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无效的文件名".to_string())?;

    let models_dir = tinyasr_models_dir()?;
    let target_filename = if let Some(stripped) = fname.strip_suffix(".tzf.gz") {
        let out_name = format!("{stripped}.tzf");
        let dest = models_dir.join(&out_name);
        gunzip_file(source, &dest)?;
        out_name
    } else if fname.ends_with(".tzf") {
        let dest = models_dir.join(fname);
        if dest != source {
            fs::copy(source, &dest).map_err(|e| format!("复制模型文件失败：{e}"))?;
        }
        fname.to_string()
    } else if fname == SILERO_VAD_GZ {
        let dest = models_dir.join(SILERO_VAD_FILENAME);
        gunzip_file(source, &dest)?;
        state.invalidate_model_cache();
        return get_status();
    } else if fname == SILERO_VAD_FILENAME {
        let dest = models_dir.join(SILERO_VAD_FILENAME);
        if dest != source {
            fs::copy(source, &dest).map_err(|e| format!("复制 VAD 文件失败：{e}"))?;
        }
        state.invalidate_model_cache();
        return get_status();
    } else {
        return Err("请选择 TinyASR 模型文件（.tzf / .tzf.gz）或 silero_vad.onnx".to_string());
    };

    let mut cfg = load_config();
    cfg.active_model = target_filename;
    let _ = save_config(cfg);
    state.invalidate_model_cache();
    get_status()
}
