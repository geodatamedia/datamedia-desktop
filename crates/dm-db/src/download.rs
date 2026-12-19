use rusqlite::{Connection, OptionalExtension, params};

use dm_core::{STATUS_DOWNLOADING, STATUS_PAUSED};

use crate::error::DbError;

/// 一条备用下载源（例如备用直连地址或服务端签名代理地址）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSource {
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
}

/// 一条下载任务。请求头留在库里，不返回给页面。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRow {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub dest: String,
    pub status: String,
    pub total_bytes: u64,
    pub completed_bytes: u64,
    pub error: Option<String>,
    #[serde(skip_serializing)]
    pub content_key: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[allow(clippy::too_many_arguments)]
pub fn insert_download(
    conn: &Connection,
    id: &str,
    url: &str,
    filename: &str,
    dest: &str,
    headers: &[(String, String)],
    fallbacks: &[DownloadSource],
    content_key: Option<&str>,
    now: i64,
) -> Result<DownloadRow, DbError> {
    let headers_json = serde_json::to_string(headers)
        .map_err(|error| DbError::InvalidRow(error.to_string()))?;
    let fallbacks_json = serde_json::to_string(fallbacks)
        .map_err(|error| DbError::InvalidRow(error.to_string()))?;
    conn.execute(
        "INSERT INTO downloads (
            id, url, filename, dest, status, total_bytes, completed_bytes, error,
            headers_json, fallbacks_json, content_key, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, NULL, ?6, ?7, ?8, ?9, ?9)",
        params![
            id,
            url,
            filename,
            dest,
            STATUS_DOWNLOADING,
            headers_json,
            fallbacks_json,
            content_key,
            now
        ],
    )?;
    load_download(conn, id)?.ok_or_else(|| DbError::InvalidRow("写入后读不到任务".into()))
}

pub fn load_download(conn: &Connection, id: &str) -> Result<Option<DownloadRow>, DbError> {
    let row = conn
        .query_row(
            "SELECT id, url, filename, dest, status, total_bytes, completed_bytes, error,
                    created_at, updated_at, content_key
             FROM downloads WHERE id = ?1",
            [id],
            map_row,
        )
        .optional()?;
    Ok(row)
}

pub fn load_headers(conn: &Connection, id: &str) -> Result<Vec<(String, String)>, DbError> {
    let json: String = conn.query_row(
        "SELECT headers_json FROM downloads WHERE id = ?1",
        [id],
        |row| row.get(0),
    )?;
    serde_json::from_str(&json).map_err(|error| DbError::InvalidRow(error.to_string()))
}

pub fn load_fallbacks(conn: &Connection, id: &str) -> Result<Vec<DownloadSource>, DbError> {
    let json: String = conn.query_row(
        "SELECT fallbacks_json FROM downloads WHERE id = ?1",
        [id],
        |row| row.get(0),
    )?;
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&json).map_err(|error| DbError::InvalidRow(error.to_string()))
}

pub fn list_downloads(conn: &Connection) -> Result<Vec<DownloadRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, url, filename, dest, status, total_bytes, completed_bytes, error,
                created_at, updated_at, content_key
         FROM downloads ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], map_row)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(DbError::from)
}

pub fn update_progress(
    conn: &Connection,
    id: &str,
    completed: u64,
    total: u64,
    now: i64,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE downloads
         SET completed_bytes = ?1, total_bytes = ?2, updated_at = ?3
         WHERE id = ?4",
        params![completed as i64, total as i64, now, id],
    )?;
    Ok(())
}

pub fn set_status(
    conn: &Connection,
    id: &str,
    status: &str,
    error: Option<&str>,
    completed: Option<u64>,
    total: Option<u64>,
    now: i64,
) -> Result<Option<DownloadRow>, DbError> {
    conn.execute(
        "UPDATE downloads
         SET status = ?1,
             error = ?2,
             completed_bytes = COALESCE(?3, completed_bytes),
             total_bytes = COALESCE(?4, total_bytes),
             updated_at = ?5
         WHERE id = ?6",
        params![
            status,
            error,
            completed.map(|value| value as i64),
            total.map(|value| value as i64),
            now,
            id
        ],
    )?;
    load_download(conn, id)
}

pub fn delete_download(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute("DELETE FROM downloads WHERE id = ?1", [id])?;
    Ok(())
}

/// 上次进程退出时还标着下载中的任务，改成暂停，避免列表把死任务显示成进行中。
pub fn pause_interrupted(conn: &Connection, now: i64) -> Result<(), DbError> {
    conn.execute(
        "UPDATE downloads SET status = ?1, updated_at = ?2 WHERE status = ?3",
        params![STATUS_PAUSED, now, STATUS_DOWNLOADING],
    )?;
    Ok(())
}

fn map_row(row: &rusqlite::Row<'_>) -> Result<DownloadRow, rusqlite::Error> {
    let total: i64 = row.get(5)?;
    let completed: i64 = row.get(6)?;
    Ok(DownloadRow {
        id: row.get(0)?,
        url: row.get(1)?,
        filename: row.get(2)?,
        dest: row.get(3)?,
        status: row.get(4)?,
        total_bytes: u64::try_from(total).unwrap_or(0),
        completed_bytes: u64::try_from(completed).unwrap_or(0),
        error: row.get(7)?,
        content_key: row.get(10)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}
