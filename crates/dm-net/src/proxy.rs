use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::error::NetError;

/// 设置页的三种模式。无法识别的值不默默改成直连。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyMode {
    None,
    System,
    Manual,
}

/// 手动代理协议。reqwest 直接说 SOCKS，不再架本地 HTTP 桥。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualProxyKind {
    Http,
    Socks5,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    pub kind: ManualProxyKind,
    pub host: String,
    pub port: String,
    pub username: String,
    pub password: String,
}

pub fn proxy_settings_from_columns(
    mode: &str,
    kind: &str,
    host: &str,
    port: &str,
    username: &str,
    password: &str,
) -> Result<ProxySettings, NetError> {
    let mode = match mode {
        "none" => ProxyMode::None,
        "system" => ProxyMode::System,
        "manual" => ProxyMode::Manual,
        _ => return Err(NetError::InvalidProxy(format!("代理模式无效: {mode}"))),
    };
    let kind = match kind {
        "http" => ManualProxyKind::Http,
        "socks5" => ManualProxyKind::Socks5,
        _ => return Err(NetError::InvalidProxy(format!("代理协议无效: {kind}"))),
    };
    Ok(ProxySettings {
        mode,
        kind,
        host: host.trim().to_string(),
        port: port.trim().to_string(),
        username: username.trim().to_string(),
        password: password.to_string(),
    })
}

/// 手动代理的 URL。主机或端口为空时返回空字符串，不编一个残缺地址。
pub fn build_manual_proxy_url(settings: &ProxySettings) -> String {
    if settings.host.is_empty() || settings.port.is_empty() {
        return String::new();
    }
    let protocol = match settings.kind {
        ManualProxyKind::Socks5 => "socks5",
        ManualProxyKind::Http => "http",
    };
    let auth = if settings.username.is_empty() {
        String::new()
    } else {
        let username = encode_userinfo(&settings.username);
        let password = if settings.password.is_empty() {
            String::new()
        } else {
            format!(":{}", encode_userinfo(&settings.password))
        };
        format!("{username}{password}@")
    };
    format!("{protocol}://{auth}{}:{}", settings.host, settings.port)
}

/// 只保留带协议的代理。其它文本视为没有代理。
pub fn normalize_proxy_url(raw: &str) -> String {
    let proxy_url = raw.trim();
    if proxy_url.starts_with("http://")
        || proxy_url.starts_with("https://")
        || proxy_url.starts_with("socks4://")
        || proxy_url.starts_with("socks5://")
    {
        proxy_url.to_string()
    } else {
        String::new()
    }
}

pub fn is_socks_proxy_url(proxy_url: &str) -> bool {
    proxy_url.starts_with("socks4://") || proxy_url.starts_with("socks5://")
}

/// `none` 直连，`system` 用已经探测到的地址，`manual` 用手动地址。
pub fn effective_proxy_url(settings: &ProxySettings, system_proxy: &str) -> String {
    match settings.mode {
        ProxyMode::None => String::new(),
        ProxyMode::System => normalize_proxy_url(system_proxy),
        ProxyMode::Manual => normalize_proxy_url(&build_manual_proxy_url(settings)),
    }
}

fn encode_userinfo(value: &str) -> String {
    utf8_percent_encode(value, NON_ALPHANUMERIC).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_socks_url_encodes_userinfo() {
        let settings = ProxySettings {
            mode: ProxyMode::Manual,
            kind: ManualProxyKind::Socks5,
            host: "127.0.0.1".into(),
            port: "7890".into(),
            username: "a b".into(),
            password: "p@ss".into(),
            };
        let url = build_manual_proxy_url(&settings);
        assert_eq!(url, "socks5://a%20b:p%40ss@127.0.0.1:7890");
        assert!(is_socks_proxy_url(&url));
    }

    #[test]
    fn none_ignores_system_proxy() {
        let settings = ProxySettings {
            mode: ProxyMode::None,
            kind: ManualProxyKind::Http,
            host: String::new(),
            port: String::new(),
            username: String::new(),
            password: String::new(),
        };
        assert_eq!(effective_proxy_url(&settings, "http://127.0.0.1:1"), "");
    }

    #[test]
    fn system_keeps_only_schemed_proxy() {
        let settings = ProxySettings {
            mode: ProxyMode::System,
            kind: ManualProxyKind::Http,
            host: String::new(),
            port: String::new(),
            username: String::new(),
            password: String::new(),
        };
        assert_eq!(
            effective_proxy_url(&settings, "http://127.0.0.1:7890"),
            "http://127.0.0.1:7890"
        );
        assert_eq!(effective_proxy_url(&settings, "127.0.0.1:7890"), "");
    }
}
