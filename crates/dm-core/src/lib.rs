//! 数据目录。下载、网络和壳都从这里定位 `~/.datamedia`。

mod path;

pub use path::{CoreError, data_root, db_path, default_download_dir};

pub const APP_NAME: &str = "datamedia";

/// 任务状态。库和下载调度共用这一组字符串。
pub const STATUS_DOWNLOADING: &str = "downloading";
pub const STATUS_PAUSED: &str = "paused";
pub const STATUS_COMPLETED: &str = "completed";
pub const STATUS_FAILED: &str = "failed";
