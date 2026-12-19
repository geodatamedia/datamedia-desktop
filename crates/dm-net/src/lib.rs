//! HTTP、代理和重试。空代理显式直连，不读取 `HTTP_PROXY`。
//! SOCKS 由 reqwest 直接连接，不在本机再架 HTTP 桥。

mod client;
mod error;
mod proxy;
mod retry;
mod system_proxy;

pub use client::{
    NetClient, PROBE_TIMEOUT, ProbeInfo, absolute_http_url, build_http_client,
    content_disposition_filename, filename_from_url, http_json_raw, inspect_headers,
    parse_content_range, probe_url, resolve_effective_proxy, upload_file_put,
};
pub use error::NetError;
pub use proxy::{
    ManualProxyKind, ProxyMode, ProxySettings, build_manual_proxy_url, effective_proxy_url,
    is_socks_proxy_url, normalize_proxy_url, proxy_settings_from_columns,
};
pub use retry::{RetryPolicy, RetryableError, is_retryable_status, retry_delay, with_retry};
pub use system_proxy::{detect_system_proxy, parse_scutil_proxy, parse_windows_proxy};
