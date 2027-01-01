//! TinyASR 公共类型、模型缓存与运行态管理。

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TinyAsrConfig {
    /// 当前启用的模型文件名，如 "zh.tzf"
    pub active_model: String,
    /// 当前识别语言代码，如 "zh-Hans" / "zh-Hant" / "yue" / "en" / "ja" / "ko"
    pub language: String,
    /// 下载镜像："hf-mirror" | "huggingface"
    pub mirror: String,
    /// 推理线程数（0 表示自动按 CPU 核心数的一半，最多 4）
    #[serde(default)]
    pub threads: usize,
}

impl Default for TinyAsrConfig {
    fn default() -> Self {
        Self {
            active_model: String::new(),
            language: "zh-Hans".to_string(),
            mirror: "hf-mirror".to_string(),
            threads: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TinyAsrModelInfo {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub gz_filename: String,
    pub default_lang: String,
    pub langs: Vec<String>,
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
pub struct TinyAsrStatus {
    pub config: TinyAsrConfig,
    pub engine_version: u32,
    pub hardware_hint: String,
    pub vad_installed: bool,
    pub models_dir: String,
    pub models: Vec<TinyAsrModelInfo>,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TinyAsrDownloadProgress {
    pub target: String,
    /// "downloading" | "extracting" | "completed" | "cancelled" | "failed"
    pub status: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveAsrSegment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveAsrCaptionEvent {
    pub room_key: String,
    pub task_id: String,
    pub anchor_name: String,
    pub active: bool,
    pub committed_segments: Vec<LiveAsrSegment>,
    pub partial_text: String,
    pub duration_sec: i64,
    pub error: Option<String>,
}

struct CachedModels {
    key: String,
    threads: usize,
    models: Arc<tinyasr::Models>,
}

pub struct TinyAsrManagerState {
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    cached: Mutex<Option<CachedModels>>,
    offline_sem: Arc<Semaphore>,
    live_stops: Mutex<HashMap<String, Arc<AtomicBool>>>,
    live_snapshots: Mutex<HashMap<String, LiveAsrCaptionEvent>>,
}

impl Default for TinyAsrManagerState {
    fn default() -> Self {
        Self {
            cancels: Mutex::new(HashMap::new()),
            cached: Mutex::new(None),
            offline_sem: Arc::new(Semaphore::new(1)),
            live_stops: Mutex::new(HashMap::new()),
            live_snapshots: Mutex::new(HashMap::new()),
        }
    }
}

impl TinyAsrManagerState {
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

    pub fn invalidate_model_cache(&self) {
        if let Ok(mut guard) = self.cached.lock() {
            *guard = None;
        }
    }

    pub(crate) fn offline_semaphore(&self) -> Arc<Semaphore> {
        self.offline_sem.clone()
    }

    pub fn get_or_load_models(
        &self,
        asr_path: &Path,
        vad_path: &Path,
        threads: usize,
    ) -> Result<Arc<tinyasr::Models>, String> {
        let key = format!("{}|{}", asr_path.display(), vad_path.display());
        if let Ok(guard) = self.cached.lock() {
            if let Some(c) = guard.as_ref() {
                if c.key == key && c.threads == threads {
                    return Ok(c.models.clone());
                }
            }
        }

        let mut loaded = tinyasr::Models::load_file(asr_path, vad_path)
            .map_err(|e| format!("加载 TinyASR 模型失败：{e}"))?;
        if threads > 1 {
            loaded.set_threads(threads);
        }
        let arc = Arc::new(loaded);
        if let Ok(mut guard) = self.cached.lock() {
            *guard = Some(CachedModels {
                key,
                threads,
                models: arc.clone(),
            });
        }
        Ok(arc)
    }

    pub(crate) fn register_live_stop(&self, room_key: &str) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.live_stops.lock() {
            if let Some(prev) = guard.insert(room_key.to_string(), stop.clone()) {
                prev.store(true, Ordering::SeqCst);
            }
        }
        stop
    }

    pub(crate) fn stop_live_room(&self, room_key: &str) {
        if let Ok(mut guard) = self.live_stops.lock() {
            if let Some(flag) = guard.remove(room_key) {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }

    pub(crate) fn clear_live_stop_if_same(&self, room_key: &str, flag: &Arc<AtomicBool>) {
        if let Ok(mut guard) = self.live_stops.lock() {
            if let Some(cur) = guard.get(room_key) {
                if Arc::ptr_eq(cur, flag) {
                    guard.remove(room_key);
                }
            }
        }
    }

    pub(crate) fn set_live_snapshot(&self, ev: LiveAsrCaptionEvent) {
        if let Ok(mut guard) = self.live_snapshots.lock() {
            guard.insert(ev.room_key.clone(), ev);
        }
    }

    pub fn list_live_snapshots(&self) -> Vec<LiveAsrCaptionEvent> {
        self.live_snapshots
            .lock()
            .map(|g| g.values().cloned().collect())
            .unwrap_or_default()
    }
}
