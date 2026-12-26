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
    pub auto_start: bool,
    pub created_at: i64,
    pub updated_at: i64,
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
        web_rid: row.get(1)?,
        source_url: row.get(2)?,
        room_id: row.get(3)?,
        anchor_name: row.get(4)?,
        title: row.get(5)?,
        tag: row.get(6)?,
        keywords: row.get(7)?,
        min_gift_diamond: row.get(8)?,
        cookie: row.get(9)?,
        account_id: row.get(10)?,
        record_mode: row.get(11)?,
        transcribe_mode: row.get(12)?,
        auto_start: row.get::<_, i64>(13)? != 0,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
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
        "SELECT id, web_rid, source_url, room_id, anchor_name, title, tag, keywords,
                min_gift_diamond, cookie, account_id, record_mode, transcribe_mode, auto_start, created_at, updated_at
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
        "SELECT id, web_rid, source_url, room_id, anchor_name, title, tag, keywords,
                min_gift_diamond, cookie, account_id, record_mode, transcribe_mode, auto_start, created_at, updated_at
         FROM live_rooms WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map(params![id], map_room)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

pub fn insert_live_room(conn: &Connection, room: &LiveRoomRow) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO live_rooms (
            id, web_rid, source_url, room_id, anchor_name, title, tag, keywords,
            min_gift_diamond, cookie, account_id, record_mode, transcribe_mode, auto_start, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            room.id,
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
    updated_at: i64,
) -> Result<Option<LiveRoomRow>, DbError> {
    conn.execute(
        "UPDATE live_rooms
         SET tag = ?2, keywords = ?3, min_gift_diamond = ?4, account_id = ?5,
             record_mode = ?6, transcribe_mode = ?7, updated_at = ?8
         WHERE id = ?1",
        params![
            id,
            tag,
            keywords,
            min_gift_diamond.max(0),
            account_id,
            record_mode,
            transcribe_mode,
            updated_at
        ],
    )?;
    get_live_room(conn, id)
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
