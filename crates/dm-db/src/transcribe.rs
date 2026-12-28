use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::error::DbError;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeTaskRow {
    pub id: String,
    pub source_type: String, // drama | live | local
    pub source_ref: String,
    pub title: String,
    pub file_path: String,
    pub duration_sec: i64,
    pub status: String, // queued | preparing | uploading | transcribing | completed | failed
    pub percent: i64,
    pub transcript: String,
    pub segments_json: String,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

fn map_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<TranscribeTaskRow> {
    Ok(TranscribeTaskRow {
        id: row.get(0)?,
        source_type: row.get(1)?,
        source_ref: row.get(2)?,
        title: row.get(3)?,
        file_path: row.get(4)?,
        duration_sec: row.get(5)?,
        status: row.get(6)?,
        percent: row.get(7)?,
        transcript: row.get(8)?,
        segments_json: row.get(9)?,
        error: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

pub fn list_transcribe_tasks(conn: &Connection) -> Result<Vec<TranscribeTaskRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, source_type, source_ref, title, file_path, duration_sec,
                status, percent, transcript, segments_json, error, created_at, updated_at
         FROM transcribe_tasks
         ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], map_task)?;
    let mut out = Vec::new();
    for item in rows {
        out.push(item?);
    }
    Ok(out)
}

pub fn get_transcribe_task(
    conn: &Connection,
    id: &str,
) -> Result<Option<TranscribeTaskRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, source_type, source_ref, title, file_path, duration_sec,
                status, percent, transcript, segments_json, error, created_at, updated_at
         FROM transcribe_tasks WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map(params![id], map_task)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn insert_transcribe_task(conn: &Connection, task: &TranscribeTaskRow) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO transcribe_tasks (
            id, source_type, source_ref, title, file_path, duration_sec,
            status, percent, transcript, segments_json, error, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            task.id,
            task.source_type,
            task.source_ref,
            task.title,
            task.file_path,
            task.duration_sec,
            task.status,
            task.percent,
            task.transcript,
            task.segments_json,
            task.error,
            task.created_at,
            task.updated_at,
        ],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn update_transcribe_task(
    conn: &Connection,
    id: &str,
    status: &str,
    percent: i64,
    duration_sec: Option<i64>,
    transcript: Option<&str>,
    segments_json: Option<&str>,
    error: Option<&str>,
    updated_at: i64,
) -> Result<Option<TranscribeTaskRow>, DbError> {
    conn.execute(
        "UPDATE transcribe_tasks
         SET status = ?2,
             percent = ?3,
             duration_sec = COALESCE(?4, duration_sec),
             transcript = COALESCE(?5, transcript),
             segments_json = COALESCE(?6, segments_json),
             error = ?7,
             updated_at = ?8
         WHERE id = ?1",
        params![
            id,
            status,
            percent.clamp(0, 100),
            duration_sec,
            transcript,
            segments_json,
            error,
            updated_at,
        ],
    )?;
    get_transcribe_task(conn, id)
}

pub fn delete_transcribe_task(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute("DELETE FROM transcribe_tasks WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn clear_completed_transcribe_tasks(conn: &Connection) -> Result<usize, DbError> {
    let n = conn.execute(
        "DELETE FROM transcribe_tasks WHERE status IN ('completed', 'failed')",
        [],
    )?;
    Ok(n)
}
