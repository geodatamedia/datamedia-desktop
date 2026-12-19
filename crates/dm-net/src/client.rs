use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, RANGE};

use dm_db::Settings;

use crate::error::NetError;
use crate::proxy::{effective_proxy_url, proxy_settings_from_columns};
use crate::system_proxy::detect_system_proxy;

/// 解析直链时的上限。下载引擎另有自己的空闲超时，不走这个值。
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeInfo {
    pub url: String,
    pub final_url: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub resumable: bool,
    pub content_type: Option<String>,
}

/// 按代理地址创建客户端。空地址表示直连，并且不读取 `HTTP_PROXY`。
pub struct NetClient {
    http: reqwest::Client,
}

impl NetClient {
    pub fn new(proxy_url: &str, timeout: Duration) -> Result<Self, NetError> {
        Ok(Self {
            http: build_http_client(proxy_url, Some(timeout), Some(Duration::from_secs(10)))?,
        })
    }

    pub async fn get_text(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, NetError> {
        self.send_text(self.http.get(url), headers).await
    }

    pub async fn post_text(
        &self,
        url: &str,
        content_type: &str,
        body: &str,
        headers: &[(&str, &str)],
    ) -> Result<String, NetError> {
        self.send_text(
            self.http.post(url).header("content-type", content_type).body(body.to_string()),
            headers,
        )
        .await
    }

    pub async fn post_bytes(
        &self,
        url: &str,
        content_type: &str,
        body: &[u8],
        headers: &[(&str, &str)],
    ) -> Result<Vec<u8>, NetError> {
        self.send_bytes(
            self.http.post(url).header("content-type", content_type).body(body.to_vec()),
            headers,
        )
        .await
    }

    pub async fn request_json_raw(
        &self,
        method: &str,
        url: &str,
        bearer_token: Option<&str>,
        body_json: Option<&str>,
    ) -> Result<(u16, String), NetError> {
        let parsed_method = reqwest::Method::from_bytes(method.trim().to_ascii_uppercase().as_bytes())
            .map_err(|error| NetError::Message(format!("不支持的请求方法: {error}")))?;
        let mut request = self.http.request(parsed_method, url);
        if let Some(token) = bearer_token {
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                request = request.header(reqwest::header::AUTHORIZATION, format!("Bearer {trimmed}"));
            }
        }
        if let Some(body) = body_json {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body.to_string());
        }
        let response = request.send().await.map_err(transport_error)?;
        let status = response.status().as_u16();
        let bytes = response.bytes().await.map_err(transport_error)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(NetError::Message("响应过大".into()));
        }
        let text = String::from_utf8(bytes.to_vec())
            .map_err(|_| NetError::Message("响应不是文本".into()))?;
        Ok((status, text))
    }

    async fn send_bytes(
        &self,
        mut request: reqwest::RequestBuilder,
        headers: &[(&str, &str)],
    ) -> Result<Vec<u8>, NetError> {
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.send().await.map_err(transport_error)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(transport_error)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(NetError::Message("响应过大".into()));
        }
        if status.is_client_error() || status.is_server_error() {
            return Err(NetError::Http {
                status: status.as_u16(),
                message: status.canonical_reason().unwrap_or("请求失败").to_string(),
            });
        }
        Ok(bytes.to_vec())
    }

    async fn send_text(
        &self,
        mut request: reqwest::RequestBuilder,
        headers: &[(&str, &str)],
    ) -> Result<String, NetError> {
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.send().await.map_err(transport_error)?;
        let status = response.status();
        if status.is_client_error() || status.is_server_error() {
            return Err(NetError::Http {
                status: status.as_u16(),
                message: status.canonical_reason().unwrap_or("请求失败").to_string(),
            });
        }
        let bytes = response.bytes().await.map_err(transport_error)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(NetError::Message("响应过大".into()));
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| NetError::Message("响应不是文本".into()))
    }
}

pub async fn http_json_raw(
    settings: &Settings,
    method: &str,
    url: &str,
    bearer_token: Option<&str>,
    body_json: Option<&str>,
) -> Result<(u16, String), NetError> {
    let url = url.trim();
    if !absolute_http_url(url) {
        return Err(NetError::InvalidUrl);
    }
    let proxy = resolve_effective_proxy(settings)?;
    let client = NetClient::new(&proxy, PROBE_TIMEOUT)?;
    client
        .request_json_raw(method, url, bearer_token, body_json)
        .await
}

/// 将本地文件流式/二进制 PUT 上传到预签名直传地址（遵守软件代理设置）。
pub async fn upload_file_put(
    settings: &Settings,
    file_path: &std::path::Path,
    upload_url: &str,
    content_type: &str,
) -> Result<(), NetError> {
    let url = upload_url.trim();
    if !absolute_http_url(url) {
        return Err(NetError::InvalidUrl);
    }
    let bytes = std::fs::read(file_path)
        .map_err(|error| NetError::Message(format!("读取待上传文件失败：{error}")))?;
    let proxy = resolve_effective_proxy(settings)?;
    let client = build_http_client(&proxy, Some(Duration::from_secs(300)), Some(Duration::from_secs(15)))?;
    let mut req = client.put(url).body(bytes);
    if !content_type.trim().is_empty() {
        req = req.header(reqwest::header::CONTENT_TYPE, content_type.trim());
    }
    let resp = req.send().await.map_err(transport_error)?;
    let status = resp.status();
    if status.is_client_error() || status.is_server_error() {
        return Err(NetError::Http {
            status: status.as_u16(),
            message: format!("预签名上传失败：HTTP {}", status.as_u16()),
        });
    }
    Ok(())
}

/// 统一构建 `reqwest::Client`：空代理显式 `.no_proxy()`，非空代理走 `Proxy::all`。
pub fn build_http_client(
    proxy_url: &str,
    timeout: Option<Duration>,
    connect_timeout: Option<Duration>,
) -> Result<reqwest::Client, NetError> {
    let mut builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::limited(10));
    if let Some(timeout) = timeout {
        builder = builder.timeout(timeout);
    }
    if let Some(connect_timeout) = connect_timeout {
        builder = builder.connect_timeout(connect_timeout);
    }
    if proxy_url.is_empty() {
        builder = builder.no_proxy();
    } else {
        let proxy = reqwest::Proxy::all(proxy_url)
            .map_err(|error| NetError::InvalidProxy(error.to_string()))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|error| NetError::Transport(error.to_string()))
}

/// 按设置页解析当前生效的代理。`system` 读本机代理，读不到就是直连。
pub fn resolve_effective_proxy(settings: &Settings) -> Result<String, NetError> {
    let proxy = proxy_settings_from_columns(
        &settings.proxy_mode,
        &settings.proxy_type,
        &settings.proxy_host,
        &settings.proxy_port,
        &settings.proxy_username,
        &settings.proxy_password,
    )?;
    Ok(effective_proxy_url(&proxy, &detect_system_proxy()))
}

/// `http`/`https` 绝对地址。相对路径在这里算无效。
pub fn absolute_http_url(url: &str) -> bool {
    reqwest::Url::parse(url)
        .map(|parsed| matches!(parsed.scheme(), "http" | "https"))
        .unwrap_or(false)
}

/**
 * 探测直链的文件名、大小和是否支持断点。
 * 先发 `Range: bytes=0-0`。206 用 Content-Range 的总长；200 只看 Content-Length，并立刻丢掉正文。
 */
pub async fn probe_url(
    settings: &Settings,
    url: &str,
    headers: &[(String, String)],
) -> Result<ProbeInfo, NetError> {
    let url = url.trim();
    if !absolute_http_url(url) {
        return Err(NetError::InvalidUrl);
    }
    let proxy = resolve_effective_proxy(settings)?;
    let client = NetClient::new(&proxy, PROBE_TIMEOUT)?;
    let response = send_range(&client.http, url, headers, Some("bytes=0-0")).await?;
    let status = response.status();
    if status.is_client_error() || status.is_server_error() {
        return Err(NetError::Http {
            status: status.as_u16(),
            message: status.canonical_reason().unwrap_or("请求失败").to_string(),
        });
    }
    let header_probe = inspect_headers(url, response.headers(), status.as_u16(), response.url());
    drop(response);
    Ok(header_probe)
}

pub fn inspect_headers(
    url: &str,
    headers: &HeaderMap,
    status: u16,
    final_url: &reqwest::Url,
) -> ProbeInfo {
    let disposition = header_str(headers, CONTENT_DISPOSITION.as_str());
    let filename = disposition
        .as_deref()
        .and_then(content_disposition_filename)
        .unwrap_or_else(|| filename_from_url(final_url.as_str()).unwrap_or_else(|| filename_from_url(url).unwrap_or_else(|| "download.bin".into())));
    let content_range = header_str(headers, "content-range");
    let (range_total, resumable) = match content_range.as_deref().and_then(parse_content_range) {
        Some((_start, _end, Some(total))) if status == 206 => (Some(total), true),
        Some((_start, _end, None)) if status == 206 => (None, true),
        _ => (None, false),
    };
    let total_bytes = range_total.or_else(|| {
        header_str(headers, CONTENT_LENGTH.as_str()).and_then(|value| value.parse().ok())
    });
    ProbeInfo {
        url: url.to_string(),
        final_url: final_url.to_string(),
        filename: sanitize_loose(&filename),
        total_bytes,
        resumable,
        content_type: header_str(headers, CONTENT_TYPE.as_str()),
    }
}

/// `bytes START-END/TOTAL` 或 `bytes START-END/*`。END 是包含的。
pub fn parse_content_range(value: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start = start.parse().ok()?;
    let end = end.parse().ok()?;
    if end < start {
        return None;
    }
    let total = if total == "*" {
        None
    } else {
        Some(total.parse().ok()?)
    };
    Some((start, end, total))
}

pub fn filename_from_url(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let segment = parsed.path_segments()?.filter(|part| !part.is_empty()).last()?;
    let decoded = percent_encoding::percent_decode_str(segment)
        .decode_utf8_lossy()
        .to_string();
    let cleaned = sanitize_loose(&decoded);
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

pub fn content_disposition_filename(value: &str) -> Option<String> {
    if let Some(star) = value.split(';').find_map(|part| {
        let part = part.trim();
        part.strip_prefix("filename*=")
            .or_else(|| part.strip_prefix("filename* ="))
    }) {
        let star = star.trim().trim_matches('"');
        let encoded = star
            .split_once("''")
            .map(|(_, name)| name)
            .unwrap_or(star);
        let decoded = percent_encoding::percent_decode_str(encoded)
            .decode_utf8_lossy()
            .to_string();
        let cleaned = sanitize_loose(&decoded);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }
    value.split(';').find_map(|part| {
        let part = part.trim();
        let raw = part.strip_prefix("filename=")?.trim().trim_matches('"');
        let cleaned = sanitize_loose(raw);
        if cleaned.is_empty() { None } else { Some(cleaned) }
    })
}

pub(crate) async fn send_range(
    http: &reqwest::Client,
    url: &str,
    headers: &[(String, String)],
    range: Option<&str>,
) -> Result<reqwest::Response, NetError> {
    let mut request = http.get(url);
    let mut map = HeaderMap::new();
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| NetError::Message(format!("请求头无效: {error}")))?;
        let value = HeaderValue::from_str(value)
            .map_err(|error| NetError::Message(format!("请求头无效: {error}")))?;
        map.insert(name, value);
    }
    if let Some(range) = range {
        map.insert(RANGE, HeaderValue::from_str(range).map_err(|error| NetError::Message(error.to_string()))?);
    }
    request = request.headers(map);
    request.send().await.map_err(transport_error)
}

fn header_str(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_string())
}

fn sanitize_loose(filename: &str) -> String {
    filename
        .chars()
        .map(|ch| {
            if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (ch as u32) < 32 {
                '_'
            } else {
                ch
            }
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string()
}

fn transport_error(error: reqwest::Error) -> NetError {
    if error.is_timeout() {
        NetError::Timeout
    } else {
        NetError::Transport(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_range_total_is_parsed() {
        assert_eq!(parse_content_range("bytes 0-0/120"), Some((0, 0, Some(120))));
        assert_eq!(parse_content_range("bytes 0-9/*"), Some((0, 9, None)));
        assert_eq!(parse_content_range("bytes"), None);
    }

    #[test]
    fn disposition_star_wins() {
        let value = "attachment; filename=\"a.bin\"; filename*=UTF-8''%E4%B8%8B%E8%BD%BD.bin";
        assert_eq!(
            content_disposition_filename(value).as_deref(),
            Some("下载.bin")
        );
    }

    #[tokio::test]
    async fn json_raw_handles_status_and_headers() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                let status_line = if req.contains("authorization: bearer tok123") {
                    "HTTP/1.1 200 OK"
                } else {
                    "HTTP/1.1 401 Unauthorized"
                };
                let body = r#"{"code":200,"success":true,"data":{"ok":1}}"#;
                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let mut settings = Settings::default_with_dir(".".into());
        settings.proxy_mode = "none".into();
        let url = format!("http://{addr}/api/test");
        let (status, text) = http_json_raw(&settings, "POST", &url, Some("tok123"), Some(r#"{"a":1}"#))
            .await
            .unwrap();
        assert_eq!(status, 200);
        assert!(text.contains(r#""ok":1"#));
    }
}
