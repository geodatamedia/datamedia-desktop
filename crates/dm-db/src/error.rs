
/// 打开或读写库失败。不把缺行补成空对象。
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("创建或写入数据目录失败: {0}")]
    Io(#[from] std::io::Error),
    #[error("数据库版本 {version} 高于当前支持的 {supported}，不降级")]
    FutureVersion { version: i64, supported: i64 },
    #[error("设置无效: {0}")]
    InvalidSettings(String),
    #[error("页数据损坏: {0}")]
    InvalidRow(String),
    #[error("数据库锁已损坏")]
    Poisoned,
    #[error(transparent)]
    Core(#[from] dm_core::CoreError),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}
