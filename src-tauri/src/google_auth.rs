use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

const OAUTH_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Default)]
pub struct GoogleAuthState {
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl GoogleAuthState {
    fn start_session(&self) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut slot) = self.active_cancel.lock() {
            if let Some(prev) = slot.replace(Arc::clone(&cancel)) {
                prev.store(true, Ordering::Relaxed);
            }
        }
        cancel
    }

    pub fn cancel_active(&self) {
        if let Ok(mut slot) = self.active_cancel.lock() {
            if let Some(prev) = slot.take() {
                prev.store(true, Ordering::Relaxed);
            }
        }
    }

    fn clear_if_same(&self, token: &Arc<AtomicBool>) {
        if let Ok(mut slot) = self.active_cancel.lock() {
            if slot.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, token)) {
                *slot = None;
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleOAuthResult {
    pub token: String,
    pub account: String,
}

pub fn run_google_oauth(
    state: Arc<GoogleAuthState>,
    site_origin: String,
    client_id: String,
) -> Result<GoogleOAuthResult, String> {
    let origin = site_origin.trim().trim_end_matches('/').to_string();
    if !origin.starts_with("http://") && !origin.starts_with("https://") {
        return Err("服务地址无效，无法发起 Google 登录".into());
    }
    let client_id = client_id.trim().to_string();
    if client_id.is_empty() {
        return Err("当前环境暂未配置 Google 登录".into());
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|error| format!("无法启动本地登录回调服务：{error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("读取本地回调端口失败：{error}"))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("初始化本地回调服务失败：{error}"))?;

    let nonce = generate_nonce();
    let redirect_uri = format!("{origin}/auth/google/callback");
    let oauth_state = format!("datamedia_desktop:{port}:{nonce}");
    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&scope={}&response_type=code&state={}",
        percent_encode(&client_id),
        percent_encode(&redirect_uri),
        percent_encode("openid email profile"),
        percent_encode(&oauth_state),
    );

    let cancel = state.start_session();
    if let Err(err) = open_in_system_browser(&auth_url) {
        state.clear_if_same(&cancel);
        return Err(err);
    }

    let deadline = Instant::now() + OAUTH_TIMEOUT;
    let outcome = loop {
        if cancel.load(Ordering::Relaxed) {
            break Err("已取消 Google 登录".into());
        }
        if Instant::now() >= deadline {
            break Err("Google 登录已超时，请重试".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                if let Some(res) = handle_callback_connection(&mut stream, &nonce) {
                    break res;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(error) => {
                break Err(format!("本地登录回调异常：{error}"));
            }
        }
    };

    state.clear_if_same(&cancel);
    outcome
}

fn handle_callback_connection(
    stream: &mut TcpStream,
    expected_nonce: &str,
) -> Option<Result<GoogleOAuthResult, String>> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf).ok()?;
    if n == 0 {
        return None;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next()?;
    let mut parts = first_line.split_whitespace();
    let _method = parts.next()?;
    let target = parts.next()?;

    let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        write_html_response(stream, "404 Not Found", "未找到页面", "无效的回调路径。");
        return None;
    }

    let query = parse_query(raw_query);
    let got_nonce = query.get("nonce").map(String::as_str).unwrap_or("");
    if got_nonce != expected_nonce {
        write_html_response(stream, "403 Forbidden", "校验失败", "登录回调校验失败，请回到客户端重试。");
        return None;
    }

    if let Some(err) = query.get("error").filter(|v| !v.trim().is_empty()) {
        write_html_response(
            stream,
            "200 OK",
            "Google 登录未完成",
            &format!("{}，请返回 DataMedia 桌面端重试。", html_escape(err)),
        );
        return Some(Err(err.clone()));
    }

    let token = query.get("token").map(|v| v.trim().to_string()).unwrap_or_default();
    if token.is_empty() {
        let msg = "Google 登录未返回有效会话".to_string();
        write_html_response(stream, "200 OK", "Google 登录失败", &msg);
        return Some(Err(msg));
    }

    let account = query.get("account").map(|v| v.trim().to_string()).unwrap_or_default();
    write_html_response(
        stream,
        "200 OK",
        "Google 登录成功",
        "已完成授权，请返回 DataMedia 桌面端继续使用（此标签页可直接关闭）。",
    );
    Some(Ok(GoogleOAuthResult { token, account }))
}

fn write_html_response(stream: &mut TcpStream, status: &str, title: &str, body: &str) {
    let html = format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"/><title>{title}</title>\
        <style>body{{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0;background:#f8f9fb;color:#1f2329;}}\
        .card{{background:#fff;border:1px solid #e5e7eb;border-radius:16px;padding:28px 32px;max-width:420px;text-align:center;box-shadow:0 8px 30px rgba(0,0,0,.06);}}\
        h1{{margin:0 0 10px;font-size:18px;}}p{{margin:0;font-size:14px;color:#555e6d;line-height:1.6;}}</style></head>\
        <body><div class=\"card\"><h1>{title}</h1><p>{body}</p></div>\
        <script>setTimeout(function(){{try{{window.close();}}catch(e){{}}}},1200);</script></body></html>"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn open_in_system_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(url).status();

    #[cfg(target_os = "windows")]
    let status = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    };

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let status = Command::new("xdg-open").arg(url).status();

    match status {
        Ok(exit) if exit.success() => Ok(()),
        Ok(exit) => Err(format!("无法打开系统浏览器（退出码 {}）", exit.code().unwrap_or(-1))),
        Err(error) => Err(format!("无法打开系统浏览器：{error}")),
    }
}

fn generate_nonce() -> String {
    let mut h1 = RandomState::new().build_hasher();
    h1.write_u32(std::process::id());
    let a = h1.finish();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(a);
    let b = h2.finish();
    format!("{a:016x}{b:016x}")
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

fn html_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_roundtrip_and_query_parse() {
        let encoded = percent_encode("https://www.geodatamedia.com/auth/google/callback");
        assert_eq!(
            percent_decode(&encoded),
            "https://www.geodatamedia.com/auth/google/callback"
        );
        let q = parse_query("nonce=abc123&token=tok.1.2&account=alice%40gmail.com");
        assert_eq!(q.get("nonce").map(String::as_str), Some("abc123"));
        assert_eq!(q.get("token").map(String::as_str), Some("tok.1.2"));
        assert_eq!(q.get("account").map(String::as_str), Some("alice@gmail.com"));
    }

    #[test]
    fn generates_32_hex_nonce() {
        let n = generate_nonce();
        assert_eq!(n.len(), 32);
        assert!(n.bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
