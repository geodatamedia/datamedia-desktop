use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::DbError;

/// 设置页写入的一行。代理模式和手动协议分开，避免四种取值混在一个字段里。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub download_dir: String,
    pub proxy_mode: String,
    pub proxy_type: String,
    pub proxy_host: String,
    pub proxy_port: String,
    pub proxy_username: String,
    pub proxy_password: String,
    pub max_connections: u32,
    pub api_base: String,
    pub account: String,
    pub access_token: String,
    pub refresh_token: String,
    #[serde(default)]
    pub use_cloud_relay: bool,
    #[serde(default)]
    pub device_id: String,
}

impl Settings {
    pub fn default_with_dir(download_dir: String) -> Self {
        Self {
            download_dir,
            proxy_mode: "system".to_string(),
            proxy_type: "http".to_string(),
            proxy_host: String::new(),
            proxy_port: String::new(),
            proxy_username: String::new(),
            proxy_password: String::new(),
            max_connections: 4,
            api_base: option_env!("DATAMEDIA_DEFAULT_API_BASE").unwrap_or("").to_string(),
            account: String::new(),
            access_token: String::new(),
            refresh_token: String::new(),
            use_cloud_relay: false,
            device_id: String::new(),
        }
    }
}

/// 通过 SQLite 内置 OS CSPRNG (`randomblob(16)`) 生成稳定且唯一的设备 ID，零额外依赖。
fn generate_device_id(conn: &Connection) -> Result<String, DbError> {
    let raw: String = conn.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?;
    if raw.len() == 32 {
        Ok(format!(
            "dm-{}-{}-{}-{}-{}",
            &raw[0..8],
            &raw[8..12],
            &raw[12..16],
            &raw[16..20],
            &raw[20..32]
        ))
    } else {
        Ok(format!("dm-{raw}"))
    }
}

pub fn ensure_settings(conn: &Connection, download_dir: &str) -> Result<(), DbError> {
    let existing: Option<String> = conn
        .query_row("SELECT device_id FROM settings WHERE id = 1", [], |row| row.get(0))
        .optional()?;
    match existing {
        Some(device_id) => {
            if device_id.trim().is_empty() {
                let generated = generate_device_id(conn)?;
                conn.execute(
                    "UPDATE settings SET device_id = ?1 WHERE id = 1",
                    params![generated],
                )?;
            }
            Ok(())
        }
        None => {
            let mut settings = Settings::default_with_dir(download_dir.to_string());
            settings.device_id = generate_device_id(conn)?;
            insert_settings(conn, &settings)
        }
    }
}

pub fn load_settings(conn: &Connection) -> Result<Settings, DbError> {
    conn.query_row(
        "SELECT download_dir, proxy_mode, proxy_type, proxy_host, proxy_port,
                proxy_username, proxy_password, max_connections,
                api_base, account, access_token, refresh_token, use_cloud_relay, device_id
         FROM settings WHERE id = 1",
        [],
        |row| {
            Ok(Settings {
                download_dir: row.get(0)?,
                proxy_mode: row.get(1)?,
                proxy_type: row.get(2)?,
                proxy_host: row.get(3)?,
                proxy_port: row.get(4)?,
                proxy_username: row.get(5)?,
                proxy_password: row.get(6)?,
                max_connections: row.get(7)?,
                api_base: row.get(8)?,
                account: row.get(9)?,
                access_token: row.get(10)?,
                refresh_token: row.get(11)?,
                use_cloud_relay: row.get::<_, i64>(12)? != 0,
                device_id: row.get(13)?,
            })
        },
    )
    .map_err(|error| match error {
        rusqlite::Error::QueryReturnedNoRows => {
            DbError::InvalidRow("缺少 settings id=1".to_string())
        }
        other => DbError::Sqlite(other),
    })
}

pub fn save_settings(conn: &Connection, settings: &Settings) -> Result<Settings, DbError> {
    let existing_device_id: String = conn
        .query_row("SELECT device_id FROM settings WHERE id = 1", [], |row| row.get(0))
        .optional()?
        .unwrap_or_default();
    let mut normalized = normalize_settings(settings)?;
    if !existing_device_id.trim().is_empty() {
        // 设备 ID 一经生成即锁定，不因保存设置、退出登录或前端省略字段而被覆盖。
        normalized.device_id = existing_device_id.trim().to_string();
    } else if normalized.device_id.is_empty() {
        normalized.device_id = generate_device_id(conn)?;
    }
    conn.execute("DELETE FROM settings WHERE id = 1", [])?;
    insert_settings(conn, &normalized)?;
    Ok(normalized)
}

fn insert_settings(conn: &Connection, settings: &Settings) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO settings (
            id, download_dir, proxy_mode, proxy_type, proxy_host, proxy_port,
            proxy_username, proxy_password, max_connections,
            api_base, account, access_token, refresh_token, use_cloud_relay, device_id
         ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            settings.download_dir,
            settings.proxy_mode,
            settings.proxy_type,
            settings.proxy_host,
            settings.proxy_port,
            settings.proxy_username,
            settings.proxy_password,
            settings.max_connections,
            settings.api_base,
            settings.account,
            settings.access_token,
            settings.refresh_token,
            if settings.use_cloud_relay { 1_i64 } else { 0_i64 },
            settings.device_id,
        ],
    )?;
    Ok(())
}

fn normalize_settings(settings: &Settings) -> Result<Settings, DbError> {
    let download_dir = settings.download_dir.trim();
    if download_dir.is_empty() || !Path::new(download_dir).is_absolute() {
        return Err(DbError::InvalidSettings("下载目录必须是绝对路径".into()));
    }
    let proxy_mode = match settings.proxy_mode.as_str() {
        "none" | "system" | "manual" => settings.proxy_mode.clone(),
        _ => return Err(DbError::InvalidSettings("代理模式无效".into())),
    };
    let proxy_type = match settings.proxy_type.as_str() {
        "http" | "socks5" => settings.proxy_type.clone(),
        _ => return Err(DbError::InvalidSettings("代理协议无效".into())),
    };
    let host = settings.proxy_host.trim().to_string();
    let port = settings.proxy_port.trim().to_string();
    if proxy_mode == "manual" {
        if host.is_empty() {
            return Err(DbError::InvalidSettings("手动代理需要主机".into()));
        }
        let parsed: u16 = port
            .parse()
            .map_err(|_| DbError::InvalidSettings("代理端口必须是 1 到 65535".into()))?;
        if parsed == 0 {
            return Err(DbError::InvalidSettings("代理端口必须是 1 到 65535".into()));
        }
    }
    let max_connections = settings.max_connections.clamp(1, 16);
    let api_base = normalize_api_base(&settings.api_base)?;
    Ok(Settings {
        download_dir: download_dir.to_string(),
        proxy_mode,
        proxy_type,
        proxy_host: host,
        proxy_port: port,
        proxy_username: settings.proxy_username.trim().to_string(),
        proxy_password: settings.proxy_password.clone(),
        max_connections,
        api_base,
        account: settings.account.trim().to_string(),
        access_token: settings.access_token.trim().to_string(),
        refresh_token: settings.refresh_token.trim().to_string(),
        use_cloud_relay: settings.use_cloud_relay,
        device_id: settings.device_id.trim().to_string(),
    })
}

fn normalize_api_base(value: &str) -> Result<String, DbError> {
    let value = value.trim().trim_end_matches('/');
    if value.is_empty() {
        return Ok(String::new());
    }
    let Ok(url) = url::Url::parse(value) else {
        return Err(DbError::InvalidSettings("服务地址必须是 http 或 https".into()));
    };
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() || url.host_str().is_none() {
        return Err(DbError::InvalidSettings("服务地址必须是不带账号的 http 或 https".into()));
    }
    Ok(value.to_string())
}
