//! 设置和下载任务。连接放在锁里，供 Tauri 多线程调用。

mod download;
mod error;
mod schema;
mod settings;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};

pub use download::{DownloadRow, DownloadSource};
pub use error::DbError;
pub use settings::Settings;

use download::{
    delete_download, insert_download, list_downloads, load_download, load_fallbacks, load_headers,
    pause_interrupted, set_status, update_progress,
};
use settings::{ensure_settings, load_settings, save_settings};

/// 已打开的库。
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// 打开默认库 `~/.datamedia/data/db/datamedia.db`。目录不存在就创建。
    pub fn open_default() -> Result<Self, DbError> {
        let path = dm_core::db_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::open(&path)
    }

    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        schema::migrate(&mut conn)?;
        let download_dir = dm_core::default_download_dir()?.display().to_string();
        ensure_settings(&conn, &download_dir)?;
        pause_interrupted(&conn, now_ms())?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn settings(&self) -> Result<Settings, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        load_settings(&conn)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<Settings, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        save_settings(&conn, settings)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_download(
        &self,
        id: &str,
        url: &str,
        filename: &str,
        dest: &str,
        headers: &[(String, String)],
        fallbacks: &[DownloadSource],
        content_key: Option<&str>,
    ) -> Result<DownloadRow, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        insert_download(
            &conn,
            id,
            url,
            filename,
            dest,
            headers,
            fallbacks,
            content_key,
            now_ms(),
        )
    }

    pub fn get_download(&self, id: &str) -> Result<Option<DownloadRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        load_download(&conn, id)
    }

    pub fn download_headers(&self, id: &str) -> Result<Vec<(String, String)>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        load_headers(&conn, id)
    }

    pub fn download_fallbacks(&self, id: &str) -> Result<Vec<DownloadSource>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        load_fallbacks(&conn, id)
    }

    pub fn list_downloads(&self) -> Result<Vec<DownloadRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        list_downloads(&conn)
    }

    pub fn update_progress(&self, id: &str, completed: u64, total: u64) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        update_progress(&conn, id, completed, total, now_ms())
    }

    pub fn set_status(
        &self,
        id: &str,
        status: &str,
        error: Option<&str>,
        completed: Option<u64>,
        total: Option<u64>,
    ) -> Result<Option<DownloadRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        set_status(&conn, id, status, error, completed, total, now_ms())
    }

    pub fn delete_download(&self, id: &str) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        delete_download(&conn, id)
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 测试用的临时库路径。调用方负责删除目录。
pub fn test_db_path(dir: &Path) -> PathBuf {
    dir.join("datamedia.db")
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn unique_test_dir(name: &str) -> PathBuf {
        let seq = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "datamedia-db-{name}-{}-{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_roundtrip_and_download_row() {
        let dir = unique_test_dir("roundtrip");
        let db = Database::open(&test_db_path(&dir)).unwrap();
        let mut settings = db.settings().unwrap();
        let initial_device_id = settings.device_id.clone();
        assert!(initial_device_id.starts_with("dm-"));
        assert!(initial_device_id.len() >= 32);
        settings.proxy_mode = "manual".into();
        settings.proxy_type = "socks5".into();
        settings.proxy_host = "127.0.0.1".into();
        settings.proxy_port = "7890".into();
        settings.max_connections = 99;
        settings.use_cloud_relay = true;
        settings.device_id = String::new();
        let saved = db.save_settings(&settings).unwrap();
        assert_eq!(saved.max_connections, 16);
        assert_eq!(saved.proxy_type, "socks5");
        assert!(saved.use_cloud_relay);
        assert_eq!(saved.device_id, initial_device_id);
        let row = db
            .insert_download(
                "a1",
                "https://example.com/a.bin",
                "a.bin",
                "/tmp/a.bin",
                &[("Referer".into(), "https://example.com".into())],
                &[DownloadSource {
                    url: "https://proxy.example.com/api/drama/download?p=x&sig=y".into(),
                    headers: vec![],
                }],
                None,
            )
            .unwrap();
        assert_eq!(row.status, dm_core::STATUS_DOWNLOADING);
        db.update_progress("a1", 10, 100).unwrap();
        db.set_status("a1", dm_core::STATUS_PAUSED, None, Some(10), Some(100))
            .unwrap();
        let listed = db.list_downloads().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].completed_bytes, 10);
        let headers = db.download_headers("a1").unwrap();
        assert_eq!(headers[0].0, "Referer");
        let fallbacks = db.download_fallbacks("a1").unwrap();
        assert_eq!(fallbacks.len(), 1);
        assert_eq!(
            fallbacks[0].url,
            "https://proxy.example.com/api/drama/download?p=x&sig=y"
        );
        db.delete_download("a1").unwrap();
        assert!(db.list_downloads().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_v1_database_to_latest() {
        let dir = unique_test_dir("v1");
        let path = test_db_path(&dir);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    download_dir TEXT NOT NULL,
                    proxy_mode TEXT NOT NULL,
                    proxy_type TEXT NOT NULL,
                    proxy_host TEXT NOT NULL,
                    proxy_port TEXT NOT NULL,
                    proxy_username TEXT NOT NULL,
                    proxy_password TEXT NOT NULL,
                    max_connections INTEGER NOT NULL
                );
                CREATE TABLE downloads (
                    id TEXT PRIMARY KEY,
                    url TEXT NOT NULL,
                    filename TEXT NOT NULL,
                    dest TEXT NOT NULL,
                    status TEXT NOT NULL,
                    total_bytes INTEGER NOT NULL,
                    completed_bytes INTEGER NOT NULL,
                    error TEXT,
                    headers_json TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO settings (
                    id, download_dir, proxy_mode, proxy_type, proxy_host, proxy_port,
                    proxy_username, proxy_password, max_connections
                ) VALUES (1, '/custom/downloads', 'manual', 'http', '10.0.0.2', '8080', '', '', 4)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO downloads (
                    id, url, filename, dest, status, total_bytes, completed_bytes, error,
                    headers_json, created_at, updated_at
                ) VALUES ('old-1', 'https://example.com/old.mp4', 'old.mp4', '/custom/downloads/old.mp4', 'paused', 100, 40, NULL, '[]', 1000, 1001)",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
        }

        let db = Database::open(&path).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(schema::user_version(&conn).unwrap(), schema::SCHEMA_VERSION);
        }

        let mut settings = db.settings().unwrap();
        assert_eq!(settings.download_dir, "/custom/downloads");
        assert_eq!(settings.proxy_host, "10.0.0.2");
        assert_eq!(settings.api_base, "");
        assert_eq!(settings.account, "");
        assert_eq!(settings.access_token, "");
        assert_eq!(settings.refresh_token, "");
        assert!(!settings.use_cloud_relay);

        settings.account = "13800138000".into();
        settings.use_cloud_relay = true;
        let saved = db.save_settings(&settings).unwrap();
        assert_eq!(saved.account, "13800138000");
        assert!(saved.use_cloud_relay);

        let existing = db.get_download("old-1").unwrap().unwrap();
        assert_eq!(existing.content_key, None);
        assert_eq!(existing.completed_bytes, 40);

        let inserted = db
            .insert_download(
                "new-2",
                "https://example.com/ep1.mp4",
                "ep1.mp4",
                "/custom/downloads/ep1.mp4",
                &[],
                &[],
                Some("drama:ep1"),
            )
            .unwrap();
        assert_eq!(inserted.content_key.as_deref(), Some("drama:ep1"));
        assert!(db.download_fallbacks("old-1").unwrap().is_empty());

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_v3_database_to_v4_preserving_account() {
        let dir = unique_test_dir("v3");
        let path = test_db_path(&dir);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    download_dir TEXT NOT NULL,
                    proxy_mode TEXT NOT NULL,
                    proxy_type TEXT NOT NULL,
                    proxy_host TEXT NOT NULL,
                    proxy_port TEXT NOT NULL,
                    proxy_username TEXT NOT NULL,
                    proxy_password TEXT NOT NULL,
                    max_connections INTEGER NOT NULL,
                    api_base TEXT NOT NULL DEFAULT '',
                    account TEXT NOT NULL DEFAULT '',
                    access_token TEXT NOT NULL DEFAULT '',
                    refresh_token TEXT NOT NULL DEFAULT ''
                );
                CREATE TABLE downloads (
                    id TEXT PRIMARY KEY,
                    url TEXT NOT NULL,
                    filename TEXT NOT NULL,
                    dest TEXT NOT NULL,
                    status TEXT NOT NULL,
                    total_bytes INTEGER NOT NULL,
                    completed_bytes INTEGER NOT NULL,
                    error TEXT,
                    headers_json TEXT NOT NULL,
                    content_key TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO settings (
                    id, download_dir, proxy_mode, proxy_type, proxy_host, proxy_port,
                    proxy_username, proxy_password, max_connections,
                    api_base, account, access_token, refresh_token
                ) VALUES (1, '/v3/dl', 'system', 'http', '', '', '', '', 6, 'https://api.example.com', 'user@example.com', 'tok_123', '')",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 3).unwrap();
        }

        let db = Database::open(&path).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(schema::user_version(&conn).unwrap(), schema::SCHEMA_VERSION);
        }

        let mut settings = db.settings().unwrap();
        assert_eq!(settings.api_base, "https://api.example.com");
        assert_eq!(settings.account, "user@example.com");
        assert_eq!(settings.access_token, "tok_123");
        assert!(!settings.use_cloud_relay);
        assert!(settings.device_id.starts_with("dm-"));

        settings.use_cloud_relay = true;
        db.save_settings(&settings).unwrap();
        assert!(db.settings().unwrap().use_cloud_relay);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_future_schema_version() {
        let dir = unique_test_dir("future");
        let path = test_db_path(&dir);
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", 999).unwrap();
        }

        let err = Database::open(&path).err().expect("future schema should fail");
        assert!(matches!(
            err,
            DbError::FutureVersion {
                version: 999,
                supported: schema::SCHEMA_VERSION
            }
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
