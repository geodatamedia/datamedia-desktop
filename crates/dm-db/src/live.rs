use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::error::DbError;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DouyinAccountRow {
    pub id: String,
    pub nickname: String,
    #[serde(skip_serializing)]
    pub cookie: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRoomRow {
    pub id: String,
    pub platform: String,
    pub web_rid: String,
    pub source_url: String,
    pub room_id: String,
    pub anchor_name: String,
    pub title: String,
    pub tag: String,
    pub keywords: String,
    pub min_gift_diamond: i64,
    pub cookie: String,
    pub account_id: String,
    pub record_mode: String,
    pub transcribe_mode: String,
    pub record_quality: String,
    pub segment_minutes: i64,
    pub auto_start: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRecordingRow {
    pub id: String,
    pub room_key: String,
    pub anchor_name: String,
    pub title: String,
    pub file_path: String,
    pub record_mode: String,
    pub quality: String,
    pub duration_sec: i64,
    pub file_size: i64,
    pub status: String,
    pub started_at: i64,
    pub ended_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRecordPrefs {
    pub save_dir: String,
    pub default_quality: String,
    pub default_segment_minutes: i64,
    pub safe_ts_remux: bool,
    pub min_free_gb: i64,
    pub notify_desktop: bool,
    pub notify_webhook_url: String,
    pub notify_on_live: bool,
    pub notify_on_end: bool,
}

impl Default for LiveRecordPrefs {
    fn default() -> Self {
        Self {
            save_dir: String::new(),
            default_quality: "origin".into(),
            default_segment_minutes: 30,
            safe_ts_remux: true,
            min_free_gb: 2,
            notify_desktop: true,
            notify_webhook_url: String::new(),
            notify_on_live: true,
            notify_on_end: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEventRow {
    pub id: i64,
    pub room_key: String,
    pub event_type: String,
    pub user_id: String,
    pub user_name: String,
    pub content: String,
    pub gift_id: String,
    pub gift_name: String,
    pub gift_count: i64,
    pub diamond_count: i64,
    pub is_alert: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct NewLiveEvent {
    pub room_key: String,
    pub event_type: String,
    pub user_id: String,
    pub user_name: String,
    pub content: String,
    pub gift_id: String,
    pub gift_name: String,
    pub gift_count: i64,
    pub diamond_count: i64,
    pub is_alert: bool,
    pub created_at: i64,
}

fn map_room(row: &rusqlite::Row<'_>) -> rusqlite::Result<LiveRoomRow> {
    Ok(LiveRoomRow {
        id: row.get(0)?,
        platform: row.get(1)?,
        web_rid: row.get(2)?,
        source_url: row.get(3)?,
        room_id: row.get(4)?,
        anchor_name: row.get(5)?,
        title: row.get(6)?,
        tag: row.get(7)?,
        keywords: row.get(8)?,
        min_gift_diamond: row.get(9)?,
        cookie: row.get(10)?,
        account_id: row.get(11)?,
        record_mode: row.get(12)?,
        transcribe_mode: row.get(13)?,
        record_quality: row.get(14)?,
        segment_minutes: row.get(15)?,
        auto_start: row.get::<_, i64>(16)? != 0,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
    })
}

fn map_account(row: &rusqlite::Row<'_>) -> rusqlite::Result<DouyinAccountRow> {
    Ok(DouyinAccountRow {
        id: row.get(0)?,
        nickname: row.get(1)?,
        cookie: row.get(2)?,
        status: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn map_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<LiveEventRow> {
    Ok(LiveEventRow {
        id: row.get(0)?,
        room_key: row.get(1)?,
        event_type: row.get(2)?,
        user_id: row.get(3)?,
        user_name: row.get(4)?,
        content: row.get(5)?,
        gift_id: row.get(6)?,
        gift_name: row.get(7)?,
        gift_count: row.get(8)?,
        diamond_count: row.get(9)?,
        is_alert: row.get::<_, i64>(10)? != 0,
        created_at: row.get(11)?,
    })
}

pub fn list_live_rooms(conn: &Connection) -> Result<Vec<LiveRoomRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, platform, web_rid, source_url, room_id, anchor_name, title, tag, keywords,
                min_gift_diamond, cookie, account_id, record_mode, transcribe_mode,
                record_quality, segment_minutes, auto_start, created_at, updated_at
         FROM live_rooms
         ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], map_room)?;
    let mut out = Vec::new();
    for item in rows {
        out.push(item?);
    }
    Ok(out)
}

pub fn get_live_room(conn: &Connection, id: &str) -> Result<Option<LiveRoomRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, platform, web_rid, source_url, room_id, anchor_name, title, tag, keywords,
                min_gift_diamond, cookie, account_id, record_mode, transcribe_mode,
                record_quality, segment_minutes, auto_start, created_at, updated_at
         FROM live_rooms WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map(params![id], map_room)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

pub fn insert_live_room(conn: &Connection, room: &LiveRoomRow) -> Result<(), DbError> {
    let platform = if room.platform.trim().is_empty() {
        "douyin"
    } else {
        room.platform.trim()
    };
    conn.execute(
        "INSERT INTO live_rooms (
            id, platform, web_rid, source_url, room_id, anchor_name, title, tag, keywords,
            min_gift_diamond, cookie, account_id, record_mode, transcribe_mode,
            record_quality, segment_minutes, auto_start, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
        params![
            room.id,
            platform,
            room.web_rid,
            room.source_url,
            room.room_id,
            room.anchor_name,
            room.title,
            room.tag,
            room.keywords,
            room.min_gift_diamond,
            room.cookie,
            room.account_id,
            room.record_mode,
            room.transcribe_mode,
            room.record_quality,
            room.segment_minutes,
            if room.auto_start { 1 } else { 0 },
            room.created_at,
            room.updated_at,
        ],
    )?;
    Ok(())
}

pub fn update_live_room_meta(
    conn: &Connection,
    id: &str,
    web_rid: &str,
    room_id: &str,
    anchor_name: &str,
    title: &str,
    updated_at: i64,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE live_rooms
         SET web_rid = CASE WHEN ?2 != '' THEN ?2 ELSE web_rid END,
             room_id = CASE WHEN ?3 != '' THEN ?3 ELSE room_id END,
             anchor_name = CASE WHEN ?4 != '' THEN ?4 ELSE anchor_name END,
             title = CASE WHEN ?5 != '' THEN ?5 ELSE title END,
             updated_at = ?6
         WHERE id = ?1",
        params![id, web_rid, room_id, anchor_name, title, updated_at],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn update_live_room_rules(
    conn: &Connection,
    id: &str,
    tag: &str,
    keywords: &str,
    min_gift_diamond: i64,
    account_id: &str,
    record_mode: &str,
    transcribe_mode: &str,
    record_quality: &str,
    segment_minutes: i64,
    updated_at: i64,
) -> Result<Option<LiveRoomRow>, DbError> {
    conn.execute(
        "UPDATE live_rooms
         SET tag = ?2, keywords = ?3, min_gift_diamond = ?4, account_id = ?5,
             record_mode = ?6, transcribe_mode = ?7, record_quality = ?8,
             segment_minutes = ?9, updated_at = ?10
         WHERE id = ?1",
        params![
            id,
            tag,
            keywords,
            min_gift_diamond.max(0),
            account_id,
            record_mode,
            transcribe_mode,
            record_quality,
            segment_minutes.max(0),
            updated_at
        ],
    )?;
    get_live_room(conn, id)
}

fn map_recording(row: &rusqlite::Row<'_>) -> rusqlite::Result<LiveRecordingRow> {
    Ok(LiveRecordingRow {
        id: row.get(0)?,
        room_key: row.get(1)?,
        anchor_name: row.get(2)?,
        title: row.get(3)?,
        file_path: row.get(4)?,
        record_mode: row.get(5)?,
        quality: row.get(6)?,
        duration_sec: row.get(7)?,
        file_size: row.get(8)?,
        status: row.get(9)?,
        started_at: row.get(10)?,
        ended_at: row.get(11)?,
    })
}

pub fn list_live_recordings(
    conn: &Connection,
    room_key: Option<&str>,
    limit: usize,
) -> Result<Vec<LiveRecordingRow>, DbError> {
    let cap = limit.clamp(1, 2000) as i64;
    let mut out = Vec::new();
    if let Some(rk) = room_key.filter(|s| !s.is_empty()) {
        let mut stmt = conn.prepare(
            "SELECT id, room_key, anchor_name, title, file_path, record_mode, quality,
                    duration_sec, file_size, status, started_at, ended_at
             FROM live_recordings
             WHERE room_key = ?1
             ORDER BY started_at DESC, id DESC
             LIMIT ?2",
        )?;
        for item in stmt.query_map(params![rk, cap], map_recording)? {
            out.push(item?);
        }
    } else {
        let mut stmt = conn.prepare(
            "SELECT id, room_key, anchor_name, title, file_path, record_mode, quality,
                    duration_sec, file_size, status, started_at, ended_at
             FROM live_recordings
             ORDER BY started_at DESC, id DESC
             LIMIT ?1",
        )?;
        for item in stmt.query_map(params![cap], map_recording)? {
            out.push(item?);
        }
    }
    Ok(out)
}

pub fn upsert_live_recording(conn: &Connection, rec: &LiveRecordingRow) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO live_recordings (
            id, room_key, anchor_name, title, file_path, record_mode, quality,
            duration_sec, file_size, status, started_at, ended_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
        ON CONFLICT(id) DO UPDATE SET
            anchor_name = excluded.anchor_name,
            title = excluded.title,
            file_path = excluded.file_path,
            duration_sec = excluded.duration_sec,
            file_size = excluded.file_size,
            status = excluded.status,
            ended_at = excluded.ended_at",
        params![
            rec.id,
            rec.room_key,
            rec.anchor_name,
            rec.title,
            rec.file_path,
            rec.record_mode,
            rec.quality,
            rec.duration_sec,
            rec.file_size,
            rec.status,
            rec.started_at,
            rec.ended_at,
        ],
    )?;
    Ok(())
}

pub fn delete_live_recording(conn: &Connection, id: &str) -> Result<Option<String>, DbError> {
    let mut stmt = conn.prepare("SELECT file_path FROM live_recordings WHERE id = ?1")?;
    let path: Option<String> = stmt.query_row(params![id], |r| r.get(0)).ok();
    conn.execute("DELETE FROM live_recordings WHERE id = ?1", params![id])?;
    Ok(path)
}

pub fn get_live_record_prefs(conn: &Connection) -> Result<LiveRecordPrefs, DbError> {
    let mut stmt = conn.prepare(
        "SELECT save_dir, default_quality, default_segment_minutes, safe_ts_remux,
                min_free_gb, notify_desktop, notify_webhook_url, notify_on_live, notify_on_end
         FROM live_record_prefs WHERE id = 1",
    )?;
    let mut rows = stmt.query_map([], |row| {
        Ok(LiveRecordPrefs {
            save_dir: row.get(0)?,
            default_quality: row.get(1)?,
            default_segment_minutes: row.get(2)?,
            safe_ts_remux: row.get::<_, i64>(3)? != 0,
            min_free_gb: row.get(4)?,
            notify_desktop: row.get::<_, i64>(5)? != 0,
            notify_webhook_url: row.get(6)?,
            notify_on_live: row.get::<_, i64>(7)? != 0,
            notify_on_end: row.get::<_, i64>(8)? != 0,
        })
    })?;
    match rows.next() {
        Some(row) => Ok(row?),
        None => Ok(LiveRecordPrefs::default()),
    }
}

pub fn save_live_record_prefs(conn: &Connection, prefs: &LiveRecordPrefs) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO live_record_prefs (
            id, save_dir, default_quality, default_segment_minutes, safe_ts_remux,
            min_free_gb, notify_desktop, notify_webhook_url, notify_on_live, notify_on_end
        ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        ON CONFLICT(id) DO UPDATE SET
            save_dir = excluded.save_dir,
            default_quality = excluded.default_quality,
            default_segment_minutes = excluded.default_segment_minutes,
            safe_ts_remux = excluded.safe_ts_remux,
            min_free_gb = excluded.min_free_gb,
            notify_desktop = excluded.notify_desktop,
            notify_webhook_url = excluded.notify_webhook_url,
            notify_on_live = excluded.notify_on_live,
            notify_on_end = excluded.notify_on_end",
        params![
            prefs.save_dir,
            prefs.default_quality,
            prefs.default_segment_minutes.max(0),
            if prefs.safe_ts_remux { 1 } else { 0 },
            prefs.min_free_gb.max(0),
            if prefs.notify_desktop { 1 } else { 0 },
            prefs.notify_webhook_url,
            if prefs.notify_on_live { 1 } else { 0 },
            if prefs.notify_on_end { 1 } else { 0 },
        ],
    )?;
    Ok(())
}

pub fn list_douyin_accounts(conn: &Connection) -> Result<Vec<DouyinAccountRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, nickname, cookie, status, created_at, updated_at
         FROM douyin_accounts
         ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], map_account)?;
    let mut out = Vec::new();
    for item in rows {
        out.push(item?);
    }
    Ok(out)
}

pub fn get_douyin_account(conn: &Connection, id: &str) -> Result<Option<DouyinAccountRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, nickname, cookie, status, created_at, updated_at
         FROM douyin_accounts WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map(params![id], map_account)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

pub fn upsert_douyin_account(conn: &Connection, acc: &DouyinAccountRow) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO douyin_accounts (id, nickname, cookie, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
           nickname = excluded.nickname,
           cookie = excluded.cookie,
           status = excluded.status,
           updated_at = excluded.updated_at",
        params![
            acc.id,
            acc.nickname,
            acc.cookie,
            acc.status,
            acc.created_at,
            acc.updated_at,
        ],
    )?;
    Ok(())
}

pub fn rename_douyin_account(
    conn: &Connection,
    id: &str,
    nickname: &str,
    updated_at: i64,
) -> Result<Option<DouyinAccountRow>, DbError> {
    conn.execute(
        "UPDATE douyin_accounts SET nickname = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, nickname, updated_at],
    )?;
    get_douyin_account(conn, id)
}

pub fn delete_douyin_account(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute(
        "UPDATE live_rooms SET account_id = '' WHERE account_id = ?1",
        params![id],
    )?;
    conn.execute("DELETE FROM douyin_accounts WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn delete_live_room(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute("DELETE FROM live_events WHERE room_key = ?1", params![id])?;
    conn.execute("DELETE FROM live_rooms WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn insert_live_events_batch(conn: &mut Connection, events: &[NewLiveEvent]) -> Result<usize, DbError> {
    if events.is_empty() {
        return Ok(0);
    }
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO live_events (
                room_key, event_type, user_id, user_name, content,
                gift_id, gift_name, gift_count, diamond_count, is_alert, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        for ev in events {
            stmt.execute(params![
                ev.room_key,
                ev.event_type,
                ev.user_id,
                ev.user_name,
                ev.content,
                ev.gift_id,
                ev.gift_name,
                ev.gift_count,
                ev.diamond_count,
                if ev.is_alert { 1 } else { 0 },
                ev.created_at,
            ])?;
        }
    }
    tx.commit()?;
    Ok(events.len())
}

pub fn list_live_events(
    conn: &Connection,
    room_key: Option<&str>,
    event_type: Option<&str>,
    alerts_only: bool,
    limit: usize,
) -> Result<Vec<LiveEventRow>, DbError> {
    let cap = limit.clamp(1, 5000) as i64;
    let mut sql = String::from(
        "SELECT id, room_key, event_type, user_id, user_name, content,
                gift_id, gift_name, gift_count, diamond_count, is_alert, created_at
         FROM live_events WHERE 1=1",
    );
    let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(rk) = room_key.filter(|s| !s.is_empty()) {
        sql.push_str(" AND room_key = ?");
        bind_values.push(rusqlite::types::Value::Text(rk.to_string()));
    }
    if let Some(et) = event_type.filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" AND event_type = ?");
        bind_values.push(rusqlite::types::Value::Text(et.to_string()));
    }
    if alerts_only {
        sql.push_str(" AND is_alert = 1");
    }
    sql.push_str(" ORDER BY id DESC LIMIT ?");
    bind_values.push(rusqlite::types::Value::Integer(cap));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(bind_values), map_event)?;
    let mut out = Vec::new();
    for item in rows {
        out.push(item?);
    }
    Ok(out)
}

pub fn clear_live_events(conn: &Connection, room_key: Option<&str>) -> Result<usize, DbError> {
    let n = if let Some(rk) = room_key.filter(|s| !s.is_empty()) {
        conn.execute("DELETE FROM live_events WHERE room_key = ?1", params![rk])?
    } else {
        conn.execute("DELETE FROM live_events", [])?
    };
    Ok(n)
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// 全量无上限流式导出 CSV（直接写到磁盘 Writer，十万级记录不占内存）。
pub fn export_live_events_csv<W: std::io::Write>(
    conn: &Connection,
    room_key: Option<&str>,
    event_type: Option<&str>,
    alerts_only: bool,
    writer: &mut W,
) -> Result<usize, DbError> {
    let mut sql = String::from(
        "SELECT id, room_key, event_type, user_id, user_name, content,
                gift_id, gift_name, gift_count, diamond_count, is_alert, created_at
         FROM live_events WHERE 1=1",
    );
    let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(rk) = room_key.filter(|s| !s.is_empty()) {
        sql.push_str(" AND room_key = ?");
        bind_values.push(rusqlite::types::Value::Text(rk.to_string()));
    }
    if let Some(et) = event_type.filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" AND event_type = ?");
        bind_values.push(rusqlite::types::Value::Text(et.to_string()));
    }
    if alerts_only {
        sql.push_str(" AND is_alert = 1");
    }
    sql.push_str(" ORDER BY id ASC");

    writer.write_all(
        "\u{feff}ID,房间Key,类型,用户ID,用户昵称,内容,礼物名称,礼物数量,抖币,是否告警,时间戳(ms)\n"
            .as_bytes(),
    )?;

    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(bind_values))?;
    let mut count = 0usize;
    while let Some(row) = rows.next()? {
        let ev = map_event(row)?;
        writeln!(
            writer,
            "{},{},{},{},{},{},{},{},{},{},{}",
            ev.id,
            csv_escape(&ev.room_key),
            csv_escape(&ev.event_type),
            csv_escape(&ev.user_id),
            csv_escape(&ev.user_name),
            csv_escape(&ev.content),
            csv_escape(&ev.gift_name),
            ev.gift_count,
            ev.diamond_count,
            if ev.is_alert { "是" } else { "否" },
            ev.created_at
        )?;
        count += 1;
    }
    writer.flush()?;
    Ok(count)
}
