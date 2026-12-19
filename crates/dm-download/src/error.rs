use thiserror::Error;

/// 下载引擎和任务编排的失败。暂停不是错误，见 `DownloadStop::Paused`。
#[derive(Debug, Clone, Error)]
pub enum DownloadError {
    #[error("不支持磁力链接")]
    MagnetUnsupported,
    #[error("下载地址为空")]
    EmptyUrl,
    #[error("暂不支持 m3u8，请使用文件直链")]
    M3u8Unsupported,
    #[error("下载地址无效")]
    InvalidUrl,
    #[error("下载配置无效: {0}")]
    InvalidConfig(String),
    #[error("服务器不支持断点续传")]
    ResumeUnsupported,
    #[error("无法确定文件大小")]
    UnknownLength,
    #[error("HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("下载在 {0} 秒内没有新数据")]
    IdleTimeout(u64),
    #[error("{0}")]
    Message(String),
    #[error("下载状态锁已损坏")]
    Poisoned,
    #[error("网络错误: {0}")]
    Transport(String),
    #[error("{0}")]
    Io(String),
}
