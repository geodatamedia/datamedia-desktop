use std::path::PathBuf;

/// 定位数据目录失败。
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("没有用户主目录，无法定位数据目录")]
    MissingHome,
}

/// `~/.datamedia`。与 DataTool 把业务库放在家目录隐藏目录下的做法一致，不用 Chromium userData。
pub fn data_root() -> Result<PathBuf, CoreError> {
    Ok(user_home()?.join(".datamedia"))
}

/// `~/.datamedia/data/db/datamedia.db`。
pub fn db_path() -> Result<PathBuf, CoreError> {
    Ok(data_root()?.join("data").join("db").join("datamedia.db"))
}

/// 用户下载目录。不存在时退回主目录，不编一个不存在的路径。
pub fn default_download_dir() -> Result<PathBuf, CoreError> {
    let home = user_home()?;
    let downloads = home.join("Downloads");
    if downloads.is_dir() {
        Ok(downloads)
    } else {
        Ok(home)
    }
}

fn user_home() -> Result<PathBuf, CoreError> {
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = std::env::var(key)
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or(CoreError::MissingHome)?;
    Ok(PathBuf::from(home))
}
