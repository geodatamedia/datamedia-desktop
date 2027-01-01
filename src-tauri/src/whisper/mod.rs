//! 本地 Whisper 模块入口：聚合类型、配置、安装与离线推理子模块。

mod config;
mod installer;
pub(crate) mod runner;
pub(crate) mod types;

pub use config::{get_status, load_config, save_config};
pub use installer::{delete_model, download_model, import_model_file, install_engine};
pub use runner::run_local_transcribe;
pub use types::{LocalTranscribeResult, WhisperConfig, WhisperManagerState, WhisperStatus};
