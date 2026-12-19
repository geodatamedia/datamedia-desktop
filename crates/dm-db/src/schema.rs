use rusqlite::Connection;

use crate::error::DbError;

pub const SCHEMA_VERSION: i64 = 6;

const CREATE_SQL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS settings (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        download_dir TEXT NOT NULL,
        proxy_mode TEXT NOT NULL,
        proxy_type TEXT NOT NULL,
        proxy_host TEXT NOT NULL,
        proxy_port TEXT NOT NULL,
        proxy_username TEXT NOT NULL,
        proxy_password TEXT NOT NULL,
        max_connections INTEGER NOT NULL,
        api_base TEXT NOT NULL,
        account TEXT NOT NULL,
        access_token TEXT NOT NULL,
        refresh_token TEXT NOT NULL,
        use_cloud_relay INTEGER NOT NULL DEFAULT 0,
        device_id TEXT NOT NULL DEFAULT ''
    )",
    "CREATE TABLE IF NOT EXISTS downloads (
        id TEXT PRIMARY KEY,
        url TEXT NOT NULL,
        filename TEXT NOT NULL,
        dest TEXT NOT NULL,
        status TEXT NOT NULL,
        total_bytes INTEGER NOT NULL,
        completed_bytes INTEGER NOT NULL,
        error TEXT,
        headers_json TEXT NOT NULL,
        fallbacks_json TEXT NOT NULL DEFAULT '[]',
        content_key TEXT,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    )",
];

pub fn migrate(conn: &mut Connection) -> Result<(), DbError> {
    let version = user_version(conn)?;
    if version > SCHEMA_VERSION {
        return Err(DbError::FutureVersion {
            version,
            supported: SCHEMA_VERSION,
        });
    }
    if version == SCHEMA_VERSION {
        return Ok(());
    }
    if version == 0 {
        let tx = conn.transaction()?;
        for sql in CREATE_SQL {
            tx.execute(sql, [])?;
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        tx.commit()?;
        return Ok(());
    }
    if version < 2 {
        run_step(conn, 2, ensure_content_key)?;
    }
    if version < 3 {
        run_step(conn, 3, ensure_account_columns)?;
    }
    if version < 4 {
        run_step(conn, 4, ensure_relay_column)?;
    }
    if version < 5 {
        run_step(conn, 5, ensure_device_id_column)?;
    }
    if version < 6 {
        run_step(conn, 6, ensure_fallbacks_column)?;
    }
    Ok(())
}

fn run_step(
    conn: &mut Connection,
    target_version: i64,
    step: impl FnOnce(&Connection) -> Result<(), DbError>,
) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    step(&tx)?;
    tx.pragma_update(None, "user_version", target_version)?;
    tx.commit()?;
    Ok(())
}

pub fn user_version(conn: &Connection) -> Result<i64, DbError> {
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn ensure_account_columns(conn: &Connection) -> Result<(), DbError> {
    for column in ["api_base", "account", "access_token", "refresh_token"] {
        if !column_exists(conn, "settings", column)? {
            conn.execute(
                &format!("ALTER TABLE settings ADD COLUMN {column} TEXT NOT NULL DEFAULT ''"),
                [],
            )?;
        }
    }
    Ok(())
}

fn ensure_relay_column(conn: &Connection) -> Result<(), DbError> {
    if !column_exists(conn, "settings", "use_cloud_relay")? {
        conn.execute(
            "ALTER TABLE settings ADD COLUMN use_cloud_relay INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

fn ensure_device_id_column(conn: &Connection) -> Result<(), DbError> {
    if !column_exists(conn, "settings", "device_id")? {
        conn.execute(
            "ALTER TABLE settings ADD COLUMN device_id TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    Ok(())
}

fn column_exists(conn: &Connection, table: &str, name: &str) -> Result<bool, DbError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
    for column in names {
        if column? == name {
            return Ok(true);
        }
    }
    Ok(false)
}

fn ensure_content_key(conn: &Connection) -> Result<(), DbError> {
    if !column_exists(conn, "downloads", "content_key")? {
        conn.execute("ALTER TABLE downloads ADD COLUMN content_key TEXT", [])?;
    }
    Ok(())
}

fn ensure_fallbacks_column(conn: &Connection) -> Result<(), DbError> {
    if !column_exists(conn, "downloads", "fallbacks_json")? {
        conn.execute(
            "ALTER TABLE downloads ADD COLUMN fallbacks_json TEXT NOT NULL DEFAULT '[]'",
            [],
        )?;
    }
    Ok(())
}
