//! TinyASR 目录路径、配置持久化、模型清单与状态检测。

use std::fs;
use std::path::PathBuf;

use super::types::{TinyAsrConfig, TinyAsrModelInfo, TinyAsrStatus};

pub(crate) const SILERO_VAD_FILENAME: &str = "silero_vad.onnx";
pub(crate) const SILERO_VAD_GZ: &str = "silero_vad.onnx.gz";
pub(crate) const SILERO_VAD_SIZE_BYTES: u64 = 1_936_861;

pub(crate) struct TinyAsrCatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub gz_filename: &'static str,
    pub default_lang: &'static str,
    pub langs: &'static [&'static str],
    pub size_label: &'static str,
    pub size_bytes: u64,
    pub desc: &'static str,
    pub recommended: bool,
}

pub(crate) const MODEL_CATALOG: &[TinyAsrCatalogEntry] = &[
    TinyAsrCatalogEntry {
        id: "zh",
        name: "中文普通话（简/繁 · 含英文混说）",
        filename: "zh.tzf",
        gz_filename: "zh.tzf.gz",
        default_lang: "zh-Hans",
        langs: &["zh-Hans", "zh-Hant"],
        size_label: "约 35.5 MB",
        size_bytes: 37_248_441,
        desc: "INT4 量化中文主力模型，支持简体/繁体与句内英文词汇，适合短剧、口播与直播秒级实时字幕",
        recommended: true,
    },
    TinyAsrCatalogEntry {
        id: "yue",
        name: "粤语（Cantonese）",
        filename: "yue.tzf",
        gz_filename: "yue.tzf.gz",
        default_lang: "yue",
        langs: &["yue"],
        size_label: "约 37.9 MB",
        size_bytes: 39_740_000,
        desc: "专精粤语语音识别，支持粤语直播与影视内容离线及实时转写",
        recommended: false,
    },
    TinyAsrCatalogEntry {
        id: "en",
        name: "英语 / 俄语 / 乌克兰语",
        filename: "en-ru-uk.tzf",
        gz_filename: "en-ru-uk.tzf.gz",
        default_lang: "en",
        langs: &["en", "ru", "uk"],
        size_label: "约 33.4 MB",
        size_bytes: 35_020_000,
        desc: "覆盖纯英语与 TikTok 英文短剧、海外播客等场景",
        recommended: false,
    },
    TinyAsrCatalogEntry {
        id: "ja",
        name: "日语（Japanese）",
        filename: "ja.tzf",
        gz_filename: "ja.tzf.gz",
        default_lang: "ja",
        langs: &["ja"],
        size_label: "约 37.0 MB",
        size_bytes: 38_800_000,
        desc: "支持汉字与假名混合输出，适合日剧、动漫与日语直播",
        recommended: false,
    },
    TinyAsrCatalogEntry {
        id: "ko",
        name: "韩语（Korean）",
        filename: "ko.tzf",
        gz_filename: "ko.tzf.gz",
        default_lang: "ko",
        langs: &["ko"],
        size_label: "约 36.0 MB",
        size_bytes: 37_750_000,
        desc: "支持韩语及句内英文词汇，适合韩剧与韩语内容转写",
        recommended: false,
    },
];

pub fn tinyasr_root_dir() -> Result<PathBuf, String> {
    let root = dm_core::data_root()
        .map_err(|e| format!("定位数据目录失败：{e}"))?
        .join("tinyasr");
    fs::create_dir_all(&root).map_err(|e| format!("创建 TinyASR 目录失败：{e}"))?;
    Ok(root)
}

pub fn tinyasr_models_dir() -> Result<PathBuf, String> {
    let dir = tinyasr_root_dir()?.join("models");
    fs::create_dir_all(&dir).map_err(|e| format!("创建 TinyASR 模型目录失败：{e}"))?;
    Ok(dir)
}

pub fn vad_model_path() -> Result<PathBuf, String> {
    Ok(tinyasr_models_dir()?.join(SILERO_VAD_FILENAME))
}

fn config_file_path() -> Result<PathBuf, String> {
    Ok(tinyasr_root_dir()?.join("config.json"))
}

pub fn effective_threads(cfg: &TinyAsrConfig) -> usize {
    if cfg.threads > 0 {
        return cfg.threads.clamp(1, 8);
    }
    let avail = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    (avail / 2).clamp(1, 4)
}

fn normalize_config(mut cfg: TinyAsrConfig) -> TinyAsrConfig {
    if cfg.language.trim().is_empty() {
        cfg.language = "zh-Hans".to_string();
    }
    if cfg.mirror != "hf-mirror" && cfg.mirror != "huggingface" {
        cfg.mirror = "hf-mirror".to_string();
    }
    cfg
}

pub fn load_config() -> TinyAsrConfig {
    let Ok(path) = config_file_path() else {
        return TinyAsrConfig::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return TinyAsrConfig::default();
    };
    let cfg: TinyAsrConfig = serde_json::from_str(&raw).unwrap_or_default();
    normalize_config(cfg)
}

pub fn save_config(cfg: TinyAsrConfig) -> Result<TinyAsrConfig, String> {
    let cfg = normalize_config(cfg);
    let path = config_file_path()?;
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("保存 TinyASR 配置失败：{e}"))?;
    Ok(cfg)
}

/// 根据当前加载的模型所支持的语言列表，匹配最合适的目标语言代码。
pub fn resolve_language_for_model(models: &tinyasr::Models, preferred: &str) -> String {
    let langs = models.langs();
    if langs.is_empty() {
        return preferred.to_string();
    }
    let pref = preferred.trim();
    if let Some(exact) = langs.iter().find(|l| l.eq_ignore_ascii_case(pref)) {
        return (*exact).to_string();
    }
    // 兼容 "zh" -> "zh-Hans" 等前缀匹配
    let base = pref.split(['-', '_']).next().unwrap_or(pref);
    if let Some(matched) = langs
        .iter()
        .find(|l| l.split(['-', '_']).next().is_some_and(|b| b.eq_ignore_ascii_case(base)))
    {
        return (*matched).to_string();
    }
    langs[0].to_string()
}

fn hardware_hint() -> String {
    let threads = effective_threads(&load_config());
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        format!("内置 Rust 引擎 · Apple Silicon ARM SIMD（{threads} 线程）")
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        format!("内置 Rust 引擎 · macOS x86_64 SIMD（{threads} 线程）")
    }
    #[cfg(target_os = "windows")]
    {
        format!("内置 Rust 引擎 · Windows SIMD（{threads} 线程）")
    }
    #[cfg(target_os = "linux")]
    {
        format!(
            "内置 Rust 引擎 · Linux {} SIMD（{threads} 线程）",
            std::env::consts::ARCH
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        format!("内置 Rust 引擎（{threads} 线程）")
    }
}

pub fn get_status() -> Result<TinyAsrStatus, String> {
    let mut cfg = load_config();
    let models_dir = tinyasr_models_dir()?;
    let vad_path = models_dir.join(SILERO_VAD_FILENAME);
    let vad_installed = fs::metadata(&vad_path)
        .map(|m| m.is_file() && m.len() > 200_000)
        .unwrap_or(false);

    let mut models = Vec::new();
    let mut first_installed: Option<(String, String)> = None;

    for entry in MODEL_CATALOG {
        let path = models_dir.join(entry.filename);
        let meta = fs::metadata(&path).ok();
        let installed = meta
            .as_ref()
            .map(|m| m.is_file() && m.len() > 5_000_000)
            .unwrap_or(false);
        let file_size = if installed {
            meta.map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        if installed && first_installed.is_none() {
            first_installed = Some((entry.filename.to_string(), entry.default_lang.to_string()));
        }
        models.push(TinyAsrModelInfo {
            id: entry.id.to_string(),
            name: entry.name.to_string(),
            filename: entry.filename.to_string(),
            gz_filename: entry.gz_filename.to_string(),
            default_lang: entry.default_lang.to_string(),
            langs: entry.langs.iter().map(|s| (*s).to_string()).collect(),
            size_label: entry.size_label.to_string(),
            size_bytes: entry.size_bytes,
            desc: entry.desc.to_string(),
            recommended: entry.recommended,
            installed,
            file_size,
            file_path: path.display().to_string(),
        });
    }

    // 扫描用户手动导入的 .tzf 模型文件
    if let Ok(read_dir) = fs::read_dir(&models_dir) {
        for item in read_dir.flatten() {
            let p = item.path();
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.ends_with(".tzf") || fname.ends_with(".part") {
                continue;
            }
            if MODEL_CATALOG.iter().any(|c| c.filename == fname) {
                continue;
            }
            let file_size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if file_size < 5_000_000 {
                continue;
            }
            if first_installed.is_none() {
                first_installed = Some((fname.to_string(), "zh-Hans".to_string()));
            }
            models.push(TinyAsrModelInfo {
                id: fname.trim_end_matches(".tzf").to_string(),
                name: format!("自定义模型 · {fname}"),
                filename: fname.to_string(),
                gz_filename: format!("{fname}.gz"),
                default_lang: "zh-Hans".to_string(),
                langs: vec![],
                size_label: format!("{:.1} MB", file_size as f64 / (1024.0 * 1024.0)),
                size_bytes: file_size,
                desc: "本地导入的 TinyASR .tzf 模型文件".to_string(),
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
        if let Some((first_file, first_lang)) = first_installed {
            cfg.active_model = first_file;
            if cfg.language.trim().is_empty() {
                cfg.language = first_lang;
            }
            let _ = save_config(cfg.clone());
        }
    }

    let has_active_model = !cfg.active_model.is_empty()
        && models
            .iter()
            .any(|m| m.filename == cfg.active_model && m.installed);

    Ok(TinyAsrStatus {
        config: cfg,
        engine_version: tinyasr::version(),
        hardware_hint: hardware_hint(),
        vad_installed,
        models_dir: models_dir.display().to_string(),
        models,
        ready: vad_installed && has_active_model,
    })
}
