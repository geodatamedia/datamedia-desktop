//! Whisper 引擎一键安装与模型文件下载/导入/删除。

use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

#[cfg(unix)]
use super::config::find_cmake_and_compiler;
use super::config::{
    find_homebrew, get_status, load_config, resolve_whisper_binary, save_config, whisper_bin_dir,
    whisper_models_dir, whisper_root_dir, MODEL_CATALOG,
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

#[cfg(unix)]
async fn install_unix_from_source(
    app: &AppHandle,
    proxy_url: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let Some((cmake, _compiler)) = find_cmake_and_compiler() else {
        let hint = if cfg!(target_os = "macos") {
            "未检测到 Homebrew 或 cmake。请安装 Homebrew 后运行 brew install whisper-cpp，或点击「手动选择」指定 whisper-cli。"
        } else {
            "未检测到编译工具（cmake / g++）。请先安装依赖（如 Ubuntu/Debian：sudo apt install -y cmake g++；Arch：sudo pacman -S cmake gcc），再点击「一键安装引擎」，或点击「手动选择」指定 whisper-cli。"
        };
        return Err(hint.to_string());
    };

    let root = whisper_root_dir()?;
    let bin_dir = whisper_bin_dir()?;
    let build_root = root.join("src-build");
    let _ = fs::remove_dir_all(&build_root);
    fs::create_dir_all(&build_root).map_err(|e| format!("创建临时编译目录失败：{e}"))?;

    let tar_part = build_root.join("whisper-src.tar.gz.part");
    let tar_path = build_root.join("whisper-src.tar.gz");
    let client = build_http_client(proxy_url)?;
    let url = "https://github.com/ggml-org/whisper.cpp/archive/refs/heads/master.tar.gz";

    emit_download(
        app,
        WhisperDownloadProgress {
            target: "engine".to_string(),
            status: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes: 0,
            percent: 10,
            message: "正在下载 whisper.cpp 源码包...".to_string(),
        },
    );

    let dl_res = stream_download_to_file(
        app,
        &client,
        url,
        &tar_part,
        "engine",
        cancel,
        "whisper.cpp 源码",
    )
    .await;
    if let Err(err) = dl_res {
        let _ = fs::remove_dir_all(&build_root);
        return Err(err);
    }
    fs::rename(&tar_part, &tar_path).map_err(|e| format!("保存源码包失败：{e}"))?;

    emit_download(
        app,
        WhisperDownloadProgress {
            target: "engine".to_string(),
            status: "installing".to_string(),
            downloaded_bytes: 0,
            total_bytes: 0,
            percent: 45,
            message: "正在本机编译原生 whisper-cli（约需 30-90 秒）...".to_string(),
        },
    );

    let build_root_clone = build_root.clone();
    let bin_dir_clone = bin_dir.clone();
    let compile_res = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let extract = Command::new("tar")
            .arg("-xzf")
            .arg(&tar_path)
            .arg("-C")
            .arg(&build_root_clone)
            .output()
            .map_err(|e| format!("调用 tar 解压源码失败：{e}"))?;
        if !extract.status.success() {
            return Err(format!(
                "解压源码失败：{}",
                String::from_utf8_lossy(&extract.stderr).trim()
            ));
        }

        // 查找解压出来的源码根目录（如 whisper.cpp-master）
        let src_dir = fs::read_dir(&build_root_clone)
            .map_err(|e| format!("读取解压目录失败：{e}"))?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_dir() && p.join("CMakeLists.txt").is_file())
            .ok_or_else(|| "解压后未找到 whisper.cpp 源码目录".to_string())?;

        let build_dir = src_dir.join("build");
        let cfg_out = Command::new(&cmake)
            .arg("-S")
            .arg(&src_dir)
            .arg("-B")
            .arg(&build_dir)
            .arg("-DCMAKE_BUILD_TYPE=Release")
            .arg("-DBUILD_SHARED_LIBS=OFF")
            .arg("-DWHISPER_BUILD_TESTS=OFF")
            .arg("-DWHISPER_BUILD_EXAMPLES=ON")
            .output()
            .map_err(|e| format!("运行 cmake 配置失败：{e}"))?;
        if !cfg_out.status.success() {
            let err = String::from_utf8_lossy(&cfg_out.stderr);
            return Err(format!(
                "cmake 配置失败：{}",
                err.lines().last().unwrap_or(err.trim())
            ));
        }

        let build_out = Command::new(&cmake)
            .arg("--build")
            .arg(&build_dir)
            .arg("--target")
            .arg("whisper-cli")
            .arg("-j")
            .output()
            .map_err(|e| format!("运行 cmake 编译失败：{e}"))?;
        if !build_out.status.success() {
            let err = String::from_utf8_lossy(&build_out.stderr);
            return Err(format!(
                "编译 whisper-cli 失败：{}",
                err.lines().last().unwrap_or(err.trim())
            ));
        }

        let built_bin = [
            build_dir.join("bin/whisper-cli"),
            build_dir.join("whisper-cli"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| "编译完成但未找到生成的 whisper-cli 可执行文件".to_string())?;

        let dest = bin_dir_clone.join("whisper-cli");
        fs::copy(&built_bin, &dest).map_err(|e| format!("安装 whisper-cli 失败：{e}"))?;
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
        Ok(())
    })
    .await
    .map_err(|e| format!("编译任务异常：{e}"))?;

    let _ = fs::remove_dir_all(&build_root);
    compile_res
}

async fn install_engine_inner(
    app: &AppHandle,
    proxy_url: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = build_hidden_command::<&str>;
        if let Some(brew) = find_homebrew() {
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
                return Err(
                    "Homebrew 执行完成但未检测到 whisper-cli，请点击「手动选择」定位可执行文件"
                        .to_string(),
                );
            }
            return Ok(());
        }

        // 无 Homebrew 时，若本机已安装 cmake + Xcode CLT，则自动从源码编译独立静态二进制
        return install_unix_from_source(app, proxy_url, cancel).await;
    }

    #[cfg(target_os = "linux")]
    {
        let _ = (find_homebrew, build_hidden_command::<&str>);
        return install_unix_from_source(app, proxy_url, cancel).await;
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (find_homebrew, whisper_root_dir, Command::new::<&str>);
        let bin_dir = whisper_bin_dir()?;
        let zip_part = bin_dir.join("whisper-bin-x64.zip.part");
        let zip_path = bin_dir.join("whisper-bin-x64.zip");
        let client = build_http_client(proxy_url)?;
        let url =
            "https://github.com/ggml-org/whisper.cpp/releases/latest/download/whisper-bin-x64.zip";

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

        stream_download_to_file(app, &client, url, &zip_part, "engine", cancel, "Whisper 引擎")
            .await?;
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
        let extract_res = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
            // 优先使用 Windows 10/11 内置 tar.exe，失败时自动降级为 PowerShell Expand-Archive
            let tar_out = build_hidden_command("tar")
                .arg("-xf")
                .arg(&zip_clone)
                .arg("-C")
                .arg(&bin_dir_clone)
                .output();
            if let Ok(out) = tar_out {
                if out.status.success() {
                    return Ok(());
                }
            }
            let ps_script = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                zip_clone.display().to_string().replace('\'', "''"),
                bin_dir_clone.display().to_string().replace('\'', "''"),
            );
            let ps_out = build_hidden_command("powershell")
                .arg("-NoProfile")
                .arg("-NonInteractive")
                .arg("-Command")
                .arg(&ps_script)
                .output()
                .map_err(|e| format!("解压 Whisper 引擎失败：{e}"))?;
            if !ps_out.status.success() {
                let stderr = String::from_utf8_lossy(&ps_out.stderr).trim().to_string();
                return Err(format!("解压 Whisper 引擎失败：{stderr}"));
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("解压任务异常：{e}"))?;

        let _ = fs::remove_file(&zip_path);
        extract_res?;

        let cfg = load_config();
        if resolve_whisper_binary(&cfg).is_none() {
            return Err("解压完成但未找到 whisper-cli.exe，请尝试手动选择".to_string());
        }
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (
            app,
            proxy_url,
            cancel,
            find_homebrew,
            whisper_bin_dir,
            whisper_root_dir,
            build_hidden_command::<&str>,
            Command::new::<&str>,
        );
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
