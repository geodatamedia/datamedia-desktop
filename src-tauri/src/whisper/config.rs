//! Whisper 目录路径、配置持久化、模型清单与环境状态检测。

use std::fs;
use std::path::PathBuf;

use super::types::{WhisperConfig, WhisperModelInfo, WhisperStatus};

pub(crate) struct ModelCatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub size_label: &'static str,
    pub size_bytes: u64,
    pub desc: &'static str,
    pub recommended: bool,
}

pub(crate) const MODEL_CATALOG: &[ModelCatalogEntry] = &[
    ModelCatalogEntry {
        id: "tiny",
        name: "Tiny · 极速体验",
        filename: "ggml-tiny.bin",
        size_label: "约 75 MB",
        size_bytes: 77_700_000,
        desc: "体积最小、速度极快，适合快速测试本地流程",
        recommended: false,
    },
    ModelCatalogEntry {
        id: "small",
        name: "Small · 轻量日常",
        filename: "ggml-small.bin",
        size_label: "约 466 MB",
        size_bytes: 488_000_000,
        desc: "速度与准确度均衡，普通电脑也能流畅运行",
        recommended: false,
    },
    ModelCatalogEntry {
        id: "medium",
        name: "Medium · 中文主力",
        filename: "ggml-medium.bin",
        size_label: "约 1.46 GB",
        size_bytes: 1_533_000_000,
        desc: "中文识别准确率高，适合口播、短剧与直播复盘",
        recommended: true,
    },
    ModelCatalogEntry {
        id: "large-v3-turbo",
        name: "Large-v3-Turbo · 旗舰提速",
        filename: "ggml-large-v3-turbo.bin",
        size_label: "约 1.54 GB",
        size_bytes: 1_624_000_000,
        desc: "新一代大模型提速版，长直播与复杂语音表现最佳",
        recommended: false,
    },
];

pub fn whisper_root_dir() -> Result<PathBuf, String> {
    let root = dm_core::data_root()
        .map_err(|e| format!("定位数据目录失败：{e}"))?
        .join("whisper");
    fs::create_dir_all(&root).map_err(|e| format!("创建 Whisper 目录失败：{e}"))?;
    Ok(root)
}

pub fn whisper_bin_dir() -> Result<PathBuf, String> {
    let dir = whisper_root_dir()?.join("bin");
    fs::create_dir_all(&dir).map_err(|e| format!("创建引擎目录失败：{e}"))?;
    Ok(dir)
}

pub fn whisper_models_dir() -> Result<PathBuf, String> {
    let dir = whisper_root_dir()?.join("models");
    fs::create_dir_all(&dir).map_err(|e| format!("创建模型目录失败：{e}"))?;
    Ok(dir)
}

fn config_file_path() -> Result<PathBuf, String> {
    Ok(whisper_root_dir()?.join("config.json"))
}

fn normalize_config(mut cfg: WhisperConfig) -> WhisperConfig {
    if cfg.provider != "cloud" && cfg.provider != "local" && cfg.provider != "tinyasr" {
        cfg.provider = "cloud".to_string();
    }
    if cfg.language.trim().is_empty() {
        cfg.language = "zh".to_string();
    }
    if cfg.mirror != "hf-mirror" && cfg.mirror != "huggingface" {
        cfg.mirror = "hf-mirror".to_string();
    }
    cfg
}

pub fn load_config() -> WhisperConfig {
    let Ok(path) = config_file_path() else {
        return WhisperConfig::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return WhisperConfig::default();
    };
    let cfg: WhisperConfig = serde_json::from_str(&raw).unwrap_or_default();
    normalize_config(cfg)
}

pub fn save_config(cfg: WhisperConfig) -> Result<WhisperConfig, String> {
    let cfg = normalize_config(cfg);
    let path = config_file_path()?;
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("保存 Whisper 配置失败：{e}"))?;
    Ok(cfg)
}

pub(crate) fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let full = dir.join(name);
        if full.is_file() {
            return Some(full);
        }
    }
    None
}

pub(crate) fn find_homebrew() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        for candidate in ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(p) = find_in_path("brew") {
            return Some(p);
        }
    }
    #[cfg(target_os = "linux")]
    {
        for candidate in ["/home/linuxbrew/.linuxbrew/bin/brew"] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(p) = find_in_path("brew") {
            return Some(p);
        }
    }
    None
}

#[cfg(unix)]
pub(crate) fn find_cmake_and_compiler() -> Option<(PathBuf, PathBuf)> {
    let cmake = find_in_path("cmake")?;
    let compiler = find_in_path("c++")
        .or_else(|| find_in_path("g++"))
        .or_else(|| find_in_path("clang++"))?;
    Some((cmake, compiler))
}

/// 查找已安装的 whisper-cli 路径与来源标识
pub fn resolve_whisper_binary(cfg: &WhisperConfig) -> Option<(PathBuf, String)> {
    let custom = cfg.custom_binary_path.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some((p, "自定义路径".to_string()));
        }
    }

    if let Ok(bin_dir) = whisper_bin_dir() {
        let names: &[&str] = if cfg!(windows) {
            &["whisper-cli.exe", "main.exe"]
        } else {
            &["whisper-cli", "main"]
        };
        for name in names {
            let p = bin_dir.join(name);
            if p.is_file() {
                return Some((p, "内置安装".to_string()));
            }
        }
        if let Ok(entries) = fs::read_dir(&bin_dir) {
            for entry in entries.flatten() {
                let sub = entry.path();
                if sub.is_dir() {
                    for name in names {
                        let p = sub.join(name);
                        if p.is_file() {
                            return Some((p, "内置安装".to_string()));
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        for candidate in [
            "/opt/homebrew/bin/whisper-cli",
            "/usr/local/bin/whisper-cli",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some((p, "Homebrew".to_string()));
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        for candidate in [
            "/usr/local/bin/whisper-cli",
            "/usr/bin/whisper-cli",
            "/home/linuxbrew/.linuxbrew/bin/whisper-cli",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some((p, "系统环境".to_string()));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let p = PathBuf::from(home).join(".local/bin/whisper-cli");
            if p.is_file() {
                return Some((p, "用户目录".to_string()));
            }
        }
    }

    let bin_name = if cfg!(windows) {
        "whisper-cli.exe"
    } else {
        "whisper-cli"
    };
    find_in_path(bin_name).map(|p| (p, "系统环境".to_string()))
}

fn hardware_hint() -> String {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "Apple Silicon · 支持 Metal GPU 加速".to_string()
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "macOS Intel · CPU 加速模式".to_string()
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "Windows ARM64 · 本地离线推理".to_string()
    }
    #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
    {
        "Windows x64 · 本地离线推理".to_string()
    }
    #[cfg(target_os = "linux")]
    {
        let arch = std::env::consts::ARCH;
        if PathBuf::from("/dev/nvidia0").exists() {
            format!("Linux {arch} · 检测到 NVIDIA GPU")
        } else {
            format!("Linux {arch} · 多线程 CPU 离线推理")
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "本地 CPU 推理".to_string()
    }
}

pub fn get_status() -> Result<WhisperStatus, String> {
    let mut cfg = load_config();
    let models_dir = whisper_models_dir()?;
    let bin_opt = resolve_whisper_binary(&cfg);

    let mut models = Vec::new();
    let mut first_installed: Option<String> = None;

    for entry in MODEL_CATALOG {
        let path = models_dir.join(entry.filename);
        let meta = fs::metadata(&path).ok();
        let installed = meta
            .as_ref()
            .map(|m| m.is_file() && m.len() > 1_000_000)
            .unwrap_or(false);
        let file_size = if installed {
            meta.map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        if installed && first_installed.is_none() {
            first_installed = Some(entry.filename.to_string());
        }
        models.push(WhisperModelInfo {
            id: entry.id.to_string(),
            name: entry.name.to_string(),
            filename: entry.filename.to_string(),
            size_label: entry.size_label.to_string(),
            size_bytes: entry.size_bytes,
            desc: entry.desc.to_string(),
            recommended: entry.recommended,
            installed,
            file_size,
            file_path: path.display().to_string(),
        });
    }

    if let Ok(read_dir) = fs::read_dir(&models_dir) {
        for item in read_dir.flatten() {
            let p = item.path();
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.ends_with(".bin") || fname.ends_with(".part") {
                continue;
            }
            if MODEL_CATALOG.iter().any(|c| c.filename == fname) {
                continue;
            }
            let file_size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if file_size < 1_000_000 {
                continue;
            }
            if first_installed.is_none() {
                first_installed = Some(fname.to_string());
            }
            models.push(WhisperModelInfo {
                id: fname.trim_end_matches(".bin").to_string(),
                name: format!("自定义模型 · {fname}"),
                filename: fname.to_string(),
                size_label: format!("{:.0} MB", file_size as f64 / (1024.0 * 1024.0)),
                size_bytes: file_size,
                desc: "本地导入的 Whisper GGML 模型文件".to_string(),
                recommended: false,
                installed: true,
                file_size,
                file_path: p.display().to_string(),
            });
        }
    }

    let active_exists = !cfg.active_model.is_empty()
        && models
            .iter()
            .any(|m| m.filename == cfg.active_model && m.installed);
    if !active_exists {
        if let Some(first) = first_installed {
            cfg.active_model = first;
            let _ = save_config(cfg.clone());
        }
    }

    let engine_installed = bin_opt.is_some();
    let (engine_path, engine_source) = bin_opt
        .map(|(p, src)| (p.display().to_string(), src))
        .unwrap_or_default();
    let has_active_model = !cfg.active_model.is_empty()
        && models
            .iter()
            .any(|m| m.filename == cfg.active_model && m.installed);

    Ok(WhisperStatus {
        config: cfg,
        engine_installed,
        engine_path,
        engine_source,
        platform: std::env::consts::OS.to_string(),
        hardware_hint: hardware_hint(),
        has_homebrew: find_homebrew().is_some(),
        models_dir: models_dir.display().to_string(),
        models,
        ready: engine_installed && has_active_model,
    })
}
