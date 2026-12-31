//! 内置 TinyASR 轻量极速离线与实时流式语音转文本引擎。

pub mod config;
pub mod installer;
pub mod live;
pub mod runner;
pub mod types;

pub use config::{get_status, save_config};
pub use installer::{delete_model, download_model, import_model_file};
pub use live::TinyAsrLiveHandler;
pub use runner::run_offline_transcribe;
pub use types::{LiveAsrCaptionEvent, TinyAsrConfig, TinyAsrManagerState, TinyAsrStatus};
