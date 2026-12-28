//! 设置和下载任务。连接放在锁里，供 Tauri 多线程调用。

mod download;
mod error;
mod live;
mod schema;
mod settings;
mod transcribe;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};

pub use download::{DownloadRow, DownloadSource};
pub use error::DbError;
pub use live::{
    DouyinAccountRow, LiveEventRow, LiveRecordPrefs, LiveRecordingRow, LiveRoomRow, NewLiveEvent,
};
pub use settings::Settings;
pub use transcribe::TranscribeTaskRow;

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
        conn.pragma_update(None, "synchronous", "NORMAL")?;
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

    pub fn list_live_rooms(&self) -> Result<Vec<LiveRoomRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::list_live_rooms(&conn)
    }

    pub fn get_live_room(&self, id: &str) -> Result<Option<LiveRoomRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::get_live_room(&conn, id)
    }

    pub fn insert_live_room(&self, room: &LiveRoomRow) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::insert_live_room(&conn, room)
    }

    pub fn update_live_room_meta(
        &self,
        id: &str,
        web_rid: &str,
        room_id: &str,
        anchor_name: &str,
        title: &str,
    ) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::update_live_room_meta(&conn, id, web_rid, room_id, anchor_name, title, now_ms())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_live_room_rules(
        &self,
        id: &str,
        tag: &str,
        keywords: &str,
        min_gift_diamond: i64,
        account_id: &str,
        record_mode: &str,
        transcribe_mode: &str,
        record_quality: &str,
        segment_minutes: i64,
    ) -> Result<Option<LiveRoomRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::update_live_room_rules(
            &conn,
            id,
            tag,
            keywords,
            min_gift_diamond,
            account_id,
            record_mode,
            transcribe_mode,
            record_quality,
            segment_minutes,
            now_ms(),
        )
    }

    pub fn list_live_recordings(
        &self,
        room_key: Option<&str>,
        limit: usize,
    ) -> Result<Vec<LiveRecordingRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::list_live_recordings(&conn, room_key, limit)
    }

    pub fn upsert_live_recording(&self, rec: &LiveRecordingRow) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::upsert_live_recording(&conn, rec)
    }

    pub fn delete_live_recording(&self, id: &str) -> Result<Option<String>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::delete_live_recording(&conn, id)
    }

    pub fn get_live_record_prefs(&self) -> Result<LiveRecordPrefs, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::get_live_record_prefs(&conn)
    }

    pub fn save_live_record_prefs(&self, prefs: &LiveRecordPrefs) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::save_live_record_prefs(&conn, prefs)
    }

    pub fn list_transcribe_tasks(&self) -> Result<Vec<TranscribeTaskRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        transcribe::list_transcribe_tasks(&conn)
    }

    pub fn get_transcribe_task(&self, id: &str) -> Result<Option<TranscribeTaskRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        transcribe::get_transcribe_task(&conn, id)
    }

    pub fn insert_transcribe_task(&self, task: &TranscribeTaskRow) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        transcribe::insert_transcribe_task(&conn, task)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_transcribe_task(
        &self,
        id: &str,
        status: &str,
        percent: i64,
        duration_sec: Option<i64>,
        transcript: Option<&str>,
        segments_json: Option<&str>,
        error: Option<&str>,
    ) -> Result<Option<TranscribeTaskRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        transcribe::update_transcribe_task(
            &conn,
            id,
            status,
            percent,
            duration_sec,
            transcript,
            segments_json,
            error,
            now_ms(),
        )
    }

    pub fn delete_transcribe_task(&self, id: &str) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        transcribe::delete_transcribe_task(&conn, id)
    }

    pub fn clear_completed_transcribe_tasks(&self) -> Result<usize, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        transcribe::clear_completed_transcribe_tasks(&conn)
    }

    pub fn list_douyin_accounts(&self) -> Result<Vec<DouyinAccountRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::list_douyin_accounts(&conn)
    }

    pub fn get_douyin_account(&self, id: &str) -> Result<Option<DouyinAccountRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::get_douyin_account(&conn, id)
    }

    pub fn upsert_douyin_account(&self, acc: &DouyinAccountRow) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::upsert_douyin_account(&conn, acc)
    }

    pub fn rename_douyin_account(
        &self,
        id: &str,
        nickname: &str,
    ) -> Result<Option<DouyinAccountRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::rename_douyin_account(&conn, id, nickname, now_ms())
    }

    pub fn delete_douyin_account(&self, id: &str) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::delete_douyin_account(&conn, id)
    }

    pub fn delete_live_room(&self, id: &str) -> Result<(), DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::delete_live_room(&conn, id)
    }

    pub fn insert_live_events_batch(&self, events: &[NewLiveEvent]) -> Result<usize, DbError> {
        let mut conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::insert_live_events_batch(&mut conn, events)
    }

    pub fn list_live_events(
        &self,
        room_key: Option<&str>,
        event_type: Option<&str>,
        alerts_only: bool,
        limit: usize,
    ) -> Result<Vec<LiveEventRow>, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::list_live_events(&conn, room_key, event_type, alerts_only, limit)
    }

    pub fn clear_live_events(&self, room_key: Option<&str>) -> Result<usize, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::clear_live_events(&conn, room_key)
    }

    pub fn export_live_events_csv<W: std::io::Write>(
        &self,
        room_key: Option<&str>,
        event_type: Option<&str>,
        alerts_only: bool,
        writer: &mut W,
    ) -> Result<usize, DbError> {
        let conn = self.conn.lock().map_err(|_| DbError::Poisoned)?;
        live::export_live_events_csv(&conn, room_key, event_type, alerts_only, writer)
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
