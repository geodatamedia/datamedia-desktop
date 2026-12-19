use std::process::Command;

use crate::proxy::normalize_proxy_url;

/// 读当前系统代理。失败或未启用时返回空字符串，调用方按直连处理。
pub fn detect_system_proxy() -> String {
    if cfg!(target_os = "macos") {
        return detect_scutil_proxy();
    }
    if cfg!(windows) {
        return detect_windows_proxy();
    }
    for key in ["https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY"] {
        if let Ok(value) = std::env::var(key) {
            let normalized = normalize_proxy_url(&value);
            if !normalized.is_empty() {
                return normalized;
            }
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return format!("http://{trimmed}");
            }
        }
    }
    String::new()
}

/// 从 `reg query` 的两段输出判断 Windows 系统代理。未启用时返回空字符串。
pub fn parse_windows_proxy(enable_output: &str, server_output: &str) -> String {
    if reg_dword(enable_output, "ProxyEnable") != Some(1) {
        return String::new();
    }
    let Some(mut address) = reg_sz(server_output, "ProxyServer") else {
        return String::new();
    };
    if address.contains('=') {
        if let Some(endpoint) = http_endpoint(&address) {
            address = endpoint;
        }
    }
    if address.is_empty() {
        String::new()
    } else if address.contains("://") {
        normalize_proxy_url(&address)
    } else {
        format!("http://{address}")
    }
}

#[cfg(windows)]
fn detect_windows_proxy() -> String {
    let enable = reg_query(&[
        "query",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        "/v",
        "ProxyEnable",
    ]);
    let server = reg_query(&[
        "query",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        "/v",
        "ProxyServer",
    ]);
    match (enable, server) {
        (Ok(enable), Ok(server)) => parse_windows_proxy(&enable, &server),
        _ => String::new(),
    }
}

#[cfg(not(windows))]
fn detect_windows_proxy() -> String {
    String::new()
}

#[cfg(windows)]
fn reg_query(args: &[&str]) -> Result<String, String> {
    let output = Command::new("reg")
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// macOS：`scutil --proxy` 的 HTTP/HTTPS 代理。未启用或失败时返回空字符串。
fn detect_scutil_proxy() -> String {
    if !cfg!(target_os = "macos") {
        return String::new();
    }
    match Command::new("scutil").arg("--proxy").output() {
        Ok(output) if output.status.success() => {
            parse_scutil_proxy(&String::from_utf8_lossy(&output.stdout))
        }
        _ => String::new(),
    }
}

pub fn parse_scutil_proxy(text: &str) -> String {
    let value = |name: &str| {
        text.lines().find_map(|line| {
            let (key, value) = line.split_once(" : ")?;
            (key.trim() == name).then(|| value.trim().to_string())
        })
    };
    for prefix in ["HTTP", "HTTPS"] {
        if value(&format!("{prefix}Enable")).as_deref() != Some("1") {
            continue;
        }
        let Some(host) = value(&format!("{prefix}Proxy")).filter(|host| !host.is_empty()) else {
            continue;
        };
        return match value(&format!("{prefix}Port")) {
            Some(port) if !port.is_empty() => format!("http://{host}:{port}"),
            _ => format!("http://{host}"),
        };
    }
    String::new()
}

fn http_endpoint(address: &str) -> Option<String> {
    let mut https = None;
    for part in address.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        if key.eq_ignore_ascii_case("http") && !value.is_empty() {
            return Some(value.to_string());
        }
        if key.eq_ignore_ascii_case("https") && https.is_none() && !value.is_empty() {
            https = Some(value.to_string());
        }
    }
    https
}

fn reg_sz(output: &str, name: &str) -> Option<String> {
    for line in output.lines() {
        let line = line.trim();
        let rest = line.strip_prefix(name)?.trim();
        let mut parts = rest.split_whitespace();
        let kind = parts.next()?;
        if !kind.eq_ignore_ascii_case("REG_SZ") {
            continue;
        }
        let value = parts.collect::<Vec<_>>().join(" ");
        if !value.is_empty() {
            return Some(value);
        }
    }
    None
}

fn reg_dword(output: &str, name: &str) -> Option<u32> {
    for line in output.lines() {
        let line = line.trim();
        let rest = line.strip_prefix(name)?.trim();
        let value = rest.split_whitespace().last()?;
        return if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()
        } else {
            value.parse().ok()
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_disabled_proxy_is_empty() {
        let enable = "    ProxyEnable    REG_DWORD    0x0";
        let server = "    ProxyServer    REG_SZ    127.0.0.1:7890";
        assert_eq!(parse_windows_proxy(enable, server), "");
    }

    #[test]
    fn windows_http_endpoint_is_preferred() {
        let enable = "    ProxyEnable    REG_DWORD    0x1";
        let server = "    ProxyServer    REG_SZ    http=127.0.0.1:7890;https=10.0.0.1:1";
        assert_eq!(
            parse_windows_proxy(enable, server),
            "http://127.0.0.1:7890"
        );
    }

    #[test]
    fn scutil_http_proxy_is_parsed() {
        let text = "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 7890\n  HTTPProxy : 127.0.0.1\n}";
        assert_eq!(parse_scutil_proxy(text), "http://127.0.0.1:7890");
    }

    #[test]
    fn scutil_disabled_is_empty() {
        assert_eq!(parse_scutil_proxy("  HTTPEnable : 0\n"), "");
    }
}
