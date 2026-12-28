//! 本地 Whisper 模块公共类型与下载取消状态管理。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperConfig {
    /// "cloud" (DataMedia 官方云端) | "local" (本地 Whisper)
    pub provider: String,
    /// 当前启用的模型文件名，如 "ggml-medium.bin"
    pub active_model: String,
    /// 识别语言："zh" | "auto" | "en"
    pub language: String,
    /// 模型下载源："hf-mirror" | "huggingface"
    pub mirror: String,
    /// 可选：用户手动指定的 whisper-cli 可执行文件路径
    #[serde(default)]
    pub custom_binary_path: String,
}

impl Default for WhisperConfig {
    fn default() -> Self {
        Self {
            provider: "cloud".to_string(),
            active_model: String::new(),
            language: "zh".to_string(),
            mirror: "hf-mirror".to_string(),
            custom_binary_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperModelInfo {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub size_label: String,
    pub size_bytes: u64,
    pub desc: String,
    pub recommended: bool,
    pub installed: bool,
    pub file_size: u64,
    pub file_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperStatus {
    pub config: WhisperConfig,
    pub engine_installed: bool,
    pub engine_path: String,
    pub engine_source: String,
    pub platform: String,
    pub hardware_hint: String,
    pub has_homebrew: bool,
    pub models_dir: String,
    pub models: Vec<WhisperModelInfo>,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperDownloadProgress {
    /// "engine" 或 模型 id（如 "medium"）
    pub target: String,
    /// "downloading" | "extracting" | "installing" | "completed" | "cancelled" | "failed"
    pub status: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperTranscribeProgress {
    pub task_id: String,
    pub percent: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTranscribeResult {
    pub text: String,
    pub segments_json: String,
    pub duration_sec: i64,
}

#[derive(Default)]
pub struct WhisperManagerState {
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl WhisperManagerState {
    pub(crate) fn register_cancel(&self, target: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.cancels.lock() {
            guard.insert(target.to_string(), flag.clone());
        }
        flag
    }

    pub(crate) fn clear_cancel(&self, target: &str) {
        if let Ok(mut guard) = self.cancels.lock() {
            guard.remove(target);
        }
    }

    pub fn cancel(&self, target: &str) -> bool {
        if let Ok(guard) = self.cancels.lock() {
            if let Some(flag) = guard.get(target) {
                flag.store(true, Ordering::SeqCst);
                return true;
            }
        }
        false
    }
}
