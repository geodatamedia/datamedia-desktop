/// 网络和代理失败。不把失败改写成空结果。
#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("代理地址无效: {0}")]
    InvalidProxy(String),
    #[error("下载地址无效")]
    InvalidUrl,
    #[error("请求失败: {0}")]
    Transport(String),
    #[error("请求超时")]
    Timeout,
    #[error("HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("{0}")]
    Message(String),
}
