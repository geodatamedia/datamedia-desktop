//! HTTP 下载引擎和任务编排。
//! 直链用 reqwest 分段下载。续传记录是目标文件旁的 `.dmpart`。
//! 磁力链接和 m3u8 直接拒绝，不假装下成了。

mod decrypt;
mod engine;
mod error;
mod headers;
mod naming;
mod plan;
mod progress;
mod session;

pub use decrypt::decrypt_file;
pub use dm_db::DownloadSource;
pub use engine::{
    DownloadRequest, DownloadStop, EngineConfig, MAX_CONNECTIONS, MIN_SPLIT_SIZE, ProgressTick,
    download_file, remove_partial_files, sidecar_path,
};
pub use error::DownloadError;
pub use headers::{ensure_download_url, filter_download_headers};
pub use naming::{sanitize_filename, unique_filename};
pub use plan::{ByteRange, merge_ranges, plan_segments, uncovered};
pub use progress::{SpeedState, progress_ratio};
pub use session::{DownloadEvent, DownloadHub};
