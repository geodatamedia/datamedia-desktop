use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dm_db::DownloadSource;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_LENGTH, RANGE, USER_AGENT};
use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use crate::error::DownloadError;
use crate::headers::filter_download_headers;
use crate::plan::{ByteRange, merge_ranges, plan_segments};

/// 与 `--split=4` 相同。
pub const MAX_CONNECTIONS: usize = 4;
/// 与 `--min-split-size=8M` 相同。
pub const MIN_SPLIT_SIZE: u64 = 8 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);
const USER_AGENT_VALUE: &str = "datamedia/0.1.0";
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    pub max_connections: usize,
    pub min_split_size: u64,
    pub idle_timeout: Duration,
    pub max_tries: u32,
    pub retry_wait: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            max_connections: MAX_CONNECTIONS,
            min_split_size: MIN_SPLIT_SIZE,
            idle_timeout: Duration::from_secs(60),
            max_tries: 5,
            retry_wait: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProgressTick {
    pub completed: u64,
    pub total: u64,
    pub connections: u64,
}

pub type ProgressCallback = Arc<dyn Fn(ProgressTick) + Send + Sync>;

/// 一次 HTTP 下载。代理地址应先由 `dm-net` 解析，空字符串表示直连。
/// `url` + `headers` 始终优先直连；失败时按 `fallbacks` 顺序自动回退（例如备用直连 → 服务端签名代理地址）。
pub struct DownloadRequest {
    pub url: String,
    pub dest: PathBuf,
    pub headers: Vec<(String, String)>,
    pub fallbacks: Vec<DownloadSource>,
    pub proxy: Option<String>,
    pub config: EngineConfig,
    pub stop: Arc<AtomicBool>,
    pub on_progress: ProgressCallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStop {
    Completed,
    Paused,
}

#[derive(Debug, Serialize, Deserialize)]
struct PartialFile {
    total: u64,
    ranges: Vec<[u64; 2]>,
}

struct Shared {
    dest: PathBuf,
    sidecar: PathBuf,
    total: u64,
    ranges: tokio::sync::Mutex<Vec<ByteRange>>,
    connections: AtomicU64,
    external_stop: Arc<AtomicBool>,
    internal_stop: AtomicBool,
    fail: Mutex<Option<String>>,
    on_progress: ProgressCallback,
}

enum Probe {
    Range { total: u64 },
    Full,
}

enum SegmentEnd {
    Done,
    Stopped,
}

/**
 * 下载到 `dest`。
 * 优先使用 `request.url` + `request.headers` 直连下载；失败时按 `request.fallbacks` 依次回退。
 * 服务器支持 Range 时按连接数分段，已写入的区间记在 `dest` 加 `.dmpart` 的文件里。
 * 不支持 Range 时单连接重下。暂停不是错误。
 */
pub async fn download_file(request: DownloadRequest) -> Result<DownloadStop, DownloadError> {
    validate_config(&request.config)?;
    create_parent(&request.dest).await?;
    let client = build_client(request.proxy.as_deref())?;
    let candidates = build_candidates(&request);

    let mut last_error: Option<DownloadError> = None;
    for (idx, candidate) in candidates.iter().enumerate() {
        if request.stop.load(Ordering::Relaxed) {
            return Ok(DownloadStop::Paused);
        }
        match download_candidate(&request, &client, &candidate.url, &candidate.headers, idx > 0).await {
            Ok(stop) => return Ok(stop),
            Err(error) => {
                if request.stop.load(Ordering::Relaxed) {
                    return Ok(DownloadStop::Paused);
                }
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or(DownloadError::EmptyUrl))
}

fn build_candidates(request: &DownloadRequest) -> Vec<DownloadSource> {
    let mut out = Vec::with_capacity(1 + request.fallbacks.len());
    let primary = request.url.trim().to_string();
    if !primary.is_empty() {
        out.push(DownloadSource {
            url: primary,
            headers: filter_download_headers(&request.headers),
        });
    }
    for fb in &request.fallbacks {
        let trimmed = fb.url.trim();
        if trimmed.is_empty() || out.iter().any(|item| item.url == trimmed) {
            continue;
        }
        out.push(DownloadSource {
            url: trimmed.to_string(),
            headers: filter_download_headers(&fb.headers),
        });
    }
    out
}

async fn download_candidate(
    request: &DownloadRequest,
    client: &Client,
    url: &str,
    headers: &[(String, String)],
    is_fallback: bool,
) -> Result<DownloadStop, DownloadError> {
    let sidecar = sidecar_path(&request.dest);

    if let Some(state) = load_state(&request.dest, &sidecar).await? {
        if covered(&state) {
            remove_if_exists(&sidecar).await?;
            return Ok(DownloadStop::Completed);
        }
        if !is_fallback {
            return download_ranges(request, client, url, headers, state).await;
        }
        match request_probe(client, url, headers).await? {
            Probe::Range { total } if total == state.total => {
                return download_ranges(request, client, url, headers, state).await;
            }
            Probe::Range { total } => {
                remove_partial_files(&request.dest).await?;
                let fresh = PartialFile {
                    total,
                    ranges: Vec::new(),
                };
                return download_ranges(request, client, url, headers, fresh).await;
            }
            Probe::Full => {
                remove_partial_files(&request.dest).await?;
                return download_single(request, client, url, headers).await;
            }
        }
    }

    match request_probe(client, url, headers).await? {
        Probe::Range { total } => {
            let state = PartialFile {
                total,
                ranges: Vec::new(),
            };
            download_ranges(request, client, url, headers, state).await
        }
        Probe::Full => download_single(request, client, url, headers).await,
    }
}

/// 续传记录路径。扩展名保留，后缀是 `.dmpart`。
pub fn sidecar_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".dmpart");
    dest.with_file_name(name)
}

/// 删除目标文件和续传记录。文件本来就不存在时不算失败。
pub async fn remove_partial_files(dest: &Path) -> Result<(), DownloadError> {
    remove_if_exists(dest).await?;
    remove_if_exists(&sidecar_path(dest)).await
}

fn validate_config(config: &EngineConfig) -> Result<(), DownloadError> {
    if config.max_connections == 0 || config.min_split_size == 0 || config.max_tries == 0 {
        return Err(DownloadError::InvalidConfig("分段和重试参数必须大于 0".into()));
    }
    if config.idle_timeout.is_zero() {
        return Err(DownloadError::InvalidConfig("空闲超时必须大于 0".into()));
    }
    Ok(())
}

async fn download_ranges(
    request: &DownloadRequest,
    client: &Client,
    url: &str,
    headers: &[(String, String)],
    state: PartialFile,
) -> Result<DownloadStop, DownloadError> {
    let done = pairs_to_ranges(&state.ranges)?;
    let planned = plan_segments(
        state.total,
        request.config.min_split_size,
        request.config.max_connections,
        &done,
    )?;
    if planned.is_empty() {
        remove_if_exists(&sidecar_path(&request.dest)).await?;
        return Ok(DownloadStop::Completed);
    }
    prepare_file(&request.dest, state.total).await?;
    let shared = Arc::new(Shared {
        dest: request.dest.clone(),
        sidecar: sidecar_path(&request.dest),
        total: state.total,
        ranges: tokio::sync::Mutex::new(done),
        connections: AtomicU64::new(0),
        external_stop: request.stop.clone(),
        internal_stop: AtomicBool::new(false),
        fail: Mutex::new(None),
        on_progress: Arc::clone(&request.on_progress),
    });
    save_state(&shared).await?;
    emit_progress(&shared).await;

    let mut tasks = Vec::new();
    for range in planned {
        let shared = Arc::clone(&shared);
        let client = client.clone();
        let headers = headers.to_vec();
        let url = url.to_string();
        let config = request.config.clone();
        tasks.push(tokio::spawn(async move {
            download_range(shared, client, headers, url, range, config).await
        }));
    }
    for task in tasks {
        match task.await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => note_failure(&shared, &error),
            Err(error) => note_failure(&shared, &DownloadError::Message(error.to_string())),
        }
    }
    if let Some(message) = shared.fail.lock().map_err(|_| DownloadError::Poisoned)?.clone() {
        if !request.stop.load(Ordering::Relaxed) {
            return Err(DownloadError::Message(message));
        }
    }
    if request.stop.load(Ordering::Relaxed) {
        return Ok(DownloadStop::Paused);
    }
    remove_if_exists(&shared.sidecar).await?;
    Ok(DownloadStop::Completed)
}

async fn download_range(
    shared: Arc<Shared>,
    client: Client,
    headers: Vec<(String, String)>,
    url: String,
    range: ByteRange,
    config: EngineConfig,
) -> Result<SegmentEnd, DownloadError> {
    shared.connections.fetch_add(1, Ordering::Relaxed);
    struct Dec(Arc<Shared>);
    impl Drop for Dec {
        fn drop(&mut self) {
            self.0.connections.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _dec = Dec(Arc::clone(&shared));

    let offset = range.start;
    for attempt in 1..=config.max_tries {
        if stopped(&shared) {
            return Ok(SegmentEnd::Stopped);
        }
        match pull_range(&shared, &client, &headers, &url, offset, range.end, &config).await {
            Ok(end) => return Ok(end),
            Err(error) if !is_retryable(&error) || attempt == config.max_tries || stopped(&shared) => {
                return Err(error);
            }
            Err(_) => {
                tokio::select! {
                    _ = tokio::time::sleep(config.retry_wait.saturating_mul(attempt)) => {}
                    _ = wait_stop(&shared) => return Ok(SegmentEnd::Stopped),
                }
            }
        }
    }
    Err(DownloadError::Message("分段重试失败".into()))
}



async fn pull_range(
    shared: &Shared,
    client: &Client,
    headers: &[(String, String)],
    url: &str,
    mut offset: u64,
    end: u64,
    config: &EngineConfig,
) -> Result<SegmentEnd, DownloadError> {
    if offset >= end {
        return Ok(SegmentEnd::Done);
    }
    let response = send_get(
        client,
        url,
        headers,
        Some(format!("bytes={}-{}", offset, end - 1)),
    )
    .await?;
    let status = response.status();
    if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && offset >= end {
        return Ok(SegmentEnd::Done);
    }
    if status != reqwest::StatusCode::PARTIAL_CONTENT && !status.is_success() {
        return Err(http_error(response).await);
    }
    if status == reqwest::StatusCode::OK {
        return Err(DownloadError::ResumeUnsupported);
    }
    let mut stream = response.bytes_stream();
    while offset < end {
        if stopped(shared) {
            return Ok(SegmentEnd::Stopped);
        }
        let next = tokio::time::timeout(config.idle_timeout, stream.next()).await;
        let chunk = match next {
            Ok(Some(Ok(chunk))) => chunk,
            Ok(Some(Err(error))) => return Err(DownloadError::Transport(error.to_string())),
            Ok(None) => {
                return Err(DownloadError::Transport("连接提前结束".into()));
            }
            Err(_) => return Err(DownloadError::IdleTimeout(config.idle_timeout.as_secs())),
        };
        let room = (end - offset) as usize;
        let take = chunk.len().min(room);
        if take == 0 {
            continue;
        }
        write_at(&shared.dest, offset, &chunk[..take]).await?;
        let written_end = offset + take as u64;
        mark_range(shared, offset, written_end).await?;
        offset = written_end;
    }
    Ok(SegmentEnd::Done)
}

async fn download_single(
    request: &DownloadRequest,
    client: &Client,
    url: &str,
    headers: &[(String, String)],
) -> Result<DownloadStop, DownloadError> {
    let response = send_get(client, url, headers, None).await?;
    let status = response.status();
    if !status.is_success() {
        return Err(http_error(response).await);
    }
    let total = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if let Some(total) = total {
        prepare_file(&request.dest, total).await?;
    }
    let mut stream = response.bytes_stream();
    let mut offset = 0u64;
    let file_path = request.dest.clone();
    while let Some(next) = tokio::time::timeout(request.config.idle_timeout, stream.next())
        .await
        .map_err(|_| DownloadError::IdleTimeout(request.config.idle_timeout.as_secs()))?
    {
        if request.stop.load(Ordering::Relaxed) {
            return Ok(DownloadStop::Paused);
        }
        let chunk = next.map_err(|error| DownloadError::Transport(error.to_string()))?;
        write_at(&file_path, offset, &chunk).await?;
        offset += chunk.len() as u64;
        (request.on_progress)(ProgressTick {
            completed: offset,
            total: total.unwrap_or(0),
            connections: 1,
        });
    }
    if request.stop.load(Ordering::Relaxed) {
        return Ok(DownloadStop::Paused);
    }
    Ok(DownloadStop::Completed)
}

async fn request_probe(
    client: &Client,
    url: &str,
    headers: &[(String, String)],
) -> Result<Probe, DownloadError> {
    let response = send_get(client, url, headers, Some("bytes=0-0".into())).await?;
    let status = response.status();
    if status == reqwest::StatusCode::PARTIAL_CONTENT {
        let total = response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok())
            .and_then(dm_net::parse_content_range)
            .and_then(|(_, _, total)| total);
        drop(response);
        let Some(total) = total else {
            return Err(DownloadError::UnknownLength);
        };
        if total == 0 {
            return Err(DownloadError::UnknownLength);
        }
        return Ok(Probe::Range { total });
    }
    if status.is_success() {
        drop(response);
        return Ok(Probe::Full);
    }
    Err(http_error(response).await)
}

fn build_client(proxy: Option<&str>) -> Result<Client, DownloadError> {
    let mut builder = Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(10));
    match proxy.map(str::trim).filter(|value| !value.is_empty()) {
        Some(url) => {
            let proxy = reqwest::Proxy::all(url)
                .map_err(|error| DownloadError::Message(error.to_string()))?;
            builder = builder.proxy(proxy);
        }
        None => builder = builder.no_proxy(),
    }
    builder
        .build()
        .map_err(|error| DownloadError::Transport(error.to_string()))
}

async fn send_get(
    client: &Client,
    url: &str,
    headers: &[(String, String)],
    range: Option<String>,
) -> Result<Response, DownloadError> {
    let mut map = HeaderMap::new();
    map.insert(
        USER_AGENT,
        HeaderValue::from_static(USER_AGENT_VALUE),
    );
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| DownloadError::Message(format!("请求头无效: {error}")))?;
        let value = HeaderValue::from_str(value)
            .map_err(|error| DownloadError::Message(format!("请求头无效: {error}")))?;
        map.insert(name, value);
    }
    if let Some(range) = range {
        map.insert(
            RANGE,
            HeaderValue::from_str(&range)
                .map_err(|error| DownloadError::Message(error.to_string()))?,
        );
    }
    client
        .get(url)
        .headers(map)
        .send()
        .await
        .map_err(|error| DownloadError::Transport(error.to_string()))
}

fn is_retryable(error: &DownloadError) -> bool {
    match error {
        DownloadError::Transport(_) | DownloadError::IdleTimeout(_) => true,
        DownloadError::Http { status, .. } => *status == 408 || *status == 429 || (500..600).contains(status),
        _ => false,
    }
}

async fn http_error(response: Response) -> DownloadError {
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    let message = summarize_error_body(&text);
    let message = if message.is_empty() {
        "请求失败".to_string()
    } else {
        message
    };
    DownloadError::Http { status, message }
}

fn summarize_error_body(text: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(160).collect()
}

fn covered(state: &PartialFile) -> bool {
    let ranges = pairs_to_ranges(&state.ranges).unwrap_or_default();
    let merged = merge_ranges(ranges);
    merged.len() == 1 && merged[0].start == 0 && merged[0].end == state.total && state.total > 0
}

async fn load_state(dest: &Path, sidecar: &Path) -> Result<Option<PartialFile>, DownloadError> {
    if !sidecar.exists() || !dest.exists() {
        return Ok(None);
    }
    let bytes = tokio::fs::read(sidecar)
        .await
        .map_err(|error| io_err(sidecar, error))?;
    let state: PartialFile = serde_json::from_slice(&bytes)
        .map_err(|_| DownloadError::Message("续传记录损坏".into()))?;
    if state.total == 0 {
        return Err(DownloadError::Message("续传记录损坏".into()));
    }
    Ok(Some(state))
}

fn pairs_to_ranges(pairs: &[[u64; 2]]) -> Result<Vec<ByteRange>, DownloadError> {
    pairs
        .iter()
        .map(|pair| {
            if pair[1] < pair[0] {
                Err(DownloadError::Message("续传记录损坏".into()))
            } else {
                Ok(ByteRange {
                    start: pair[0],
                    end: pair[1],
                })
            }
        })
        .collect()
}

async fn prepare_file(dest: &Path, total: u64) -> Result<(), DownloadError> {
    let file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dest)
        .await
        .map_err(|error| io_err(dest, error))?;
    file.set_len(total)
        .await
        .map_err(|error| io_err(dest, error))
}

async fn create_parent(path: &Path) -> Result<(), DownloadError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| io_err(parent, error))?;
        }
    }
    Ok(())
}

async fn write_at(path: &Path, offset: u64, bytes: &[u8]) -> Result<(), DownloadError> {
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .open(path)
        .await
        .map_err(|error| io_err(path, error))?;
    file.seek(std::io::SeekFrom::Start(offset))
        .await
        .map_err(|error| io_err(path, error))?;
    file.write_all(bytes)
        .await
        .map_err(|error| io_err(path, error))
}

async fn mark_range(shared: &Shared, start: u64, end: u64) -> Result<(), DownloadError> {
    {
        let mut ranges = shared.ranges.lock().await;
        ranges.push(ByteRange { start, end });
        let merged = merge_ranges(std::mem::take(&mut *ranges));
        *ranges = merged;
        let payload = PartialFile {
            total: shared.total,
            ranges: ranges.iter().map(|range| [range.start, range.end]).collect(),
        };
        let bytes = serde_json::to_vec(&payload)
            .map_err(|error| DownloadError::Io(error.to_string()))?;
        tokio::fs::write(&shared.sidecar, bytes)
            .await
            .map_err(|error| io_err(&shared.sidecar, error))?;
    }
    emit_progress(shared).await;
    Ok(())
}

async fn save_state(shared: &Shared) -> Result<(), DownloadError> {
    let ranges = shared.ranges.lock().await;
    let payload = PartialFile {
        total: shared.total,
        ranges: ranges.iter().map(|range| [range.start, range.end]).collect(),
    };
    let bytes = serde_json::to_vec(&payload).map_err(|error| DownloadError::Io(error.to_string()))?;
    tokio::fs::write(&shared.sidecar, bytes)
        .await
        .map_err(|error| io_err(&shared.sidecar, error))
}

async fn emit_progress(shared: &Shared) {
    let completed = {
        let ranges = shared.ranges.lock().await;
        ranges.iter().map(|range| range.len()).sum::<u64>()
    };
    (shared.on_progress)(ProgressTick {
        completed,
        total: shared.total,
        connections: shared.connections.load(Ordering::Relaxed),
    });
}

fn stopped(shared: &Shared) -> bool {
    shared.external_stop.load(Ordering::Relaxed) || shared.internal_stop.load(Ordering::Relaxed)
}

async fn wait_stop(shared: &Shared) {
    while !stopped(shared) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn note_failure(shared: &Shared, error: &DownloadError) {
    shared.internal_stop.store(true, Ordering::Relaxed);
    if let Ok(mut slot) = shared.fail.lock() {
        if slot.is_none() {
            *slot = Some(error.to_string());
        }
    }
}

async fn remove_if_exists(path: &Path) -> Result<(), DownloadError> {
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_err(path, error)),
    }
}

fn io_err(path: &Path, error: std::io::Error) -> DownloadError {
    DownloadError::Io(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    #[tokio::test]
    async fn range_download_writes_every_byte() {
        let body = b"0123456789".repeat(800);
        let url = serve(body.clone(), true).await;
        let dir = std::env::temp_dir().join(format!("datamedia-dl-{}", std::process::id()));
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let dest = dir.join("file.bin");
        let request = DownloadRequest {
            url,
            dest: dest.clone(),
            headers: Vec::new(),
            fallbacks: Vec::new(),
            proxy: None,
            config: EngineConfig {
                max_connections: 4,
                min_split_size: 2000,
                idle_timeout: Duration::from_secs(5),
                max_tries: 2,
                retry_wait: Duration::from_millis(10),
            },
            stop: Arc::new(AtomicBool::new(false)),
            on_progress: Arc::new(|_| {}),
        };
        let stop = tokio::time::timeout(Duration::from_secs(10), download_file(request))
            .await
            .expect("download timed out")
            .unwrap();
        assert_eq!(stop, DownloadStop::Completed);
        let written = tokio::fs::read(&dest).await.unwrap();
        assert_eq!(written, body);
        assert!(!sidecar_path(&dest).exists());
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[test]
    fn builds_deduplicated_direct_first_candidates() {
        let request = DownloadRequest {
            url: "https://cdn.example.com/main.mp4".into(),
            dest: PathBuf::from("/tmp/out.mp4"),
            headers: vec![
                ("Referer".into(), "https://origin.example.com/".into()),
                ("Host".into(), "ignored.example.com".into()),
            ],
            fallbacks: vec![
                DownloadSource {
                    url: "https://cdn.example.com/main.mp4".into(),
                    headers: vec![],
                },
                DownloadSource {
                    url: "https://cdn2.example.com/backup.mp4".into(),
                    headers: vec![("Referer".into(), "https://origin.example.com/".into())],
                },
                DownloadSource {
                    url: "https://proxy.example.com/api/drama/download?p=abc&sig=def".into(),
                    headers: vec![],
                },
            ],
            proxy: None,
            config: EngineConfig::default(),
            stop: Arc::new(AtomicBool::new(false)),
            on_progress: Arc::new(|_| {}),
        };
        let candidates = build_candidates(&request);
        assert_eq!(candidates.len(), 3);
        assert_eq!(candidates[0].url, "https://cdn.example.com/main.mp4");
        assert_eq!(
            candidates[0].headers,
            vec![("Referer".to_string(), "https://origin.example.com/".to_string())]
        );
        assert_eq!(candidates[1].url, "https://cdn2.example.com/backup.mp4");
        assert_eq!(candidates[1].headers.len(), 1);
        assert_eq!(
            candidates[2].url,
            "https://proxy.example.com/api/drama/download?p=abc&sig=def"
        );
        assert!(candidates[2].headers.is_empty());
    }

    async fn serve(body: Vec<u8>, ranged: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    break;
                };
                let body = body.clone();
                tokio::spawn(async move {
                    let _ = handle_client(socket, &body, ranged).await;
                });
            }
        });
        format!("http://{addr}/file.bin")
    }

    async fn handle_client(mut socket: TcpStream, body: &[u8], ranged: bool) -> std::io::Result<()> {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        loop {
            let n = socket.read(&mut tmp).await?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if buf.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        let text = String::from_utf8_lossy(&buf);
        let range = text.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("range")
                .then(|| value.trim().to_string())
        });
        let (status, headers, payload) = if ranged {
            if let Some(spec) = range.as_deref().and_then(|value| value.strip_prefix("bytes=")) {
                let (start, end) = spec.split_once('-').unwrap_or(("0", ""));
                let start: usize = start.parse().unwrap_or(0);
                let end_inclusive: usize = if end.is_empty() {
                    body.len().saturating_sub(1)
                } else {
                    end.parse().unwrap_or(body.len().saturating_sub(1))
                };
                let end = (end_inclusive + 1).min(body.len());
                let start = start.min(end);
                let slice = &body[start..end];
                (
                    "206 Partial Content",
                    format!(
                        "Content-Range: bytes {start}-{}/{}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\n",
                        end.saturating_sub(1),
                        body.len(),
                        slice.len()
                    ),
                    slice.to_vec(),
                )
            } else {
                (
                    "200 OK",
                    format!("Content-Length: {}\r\n", body.len()),
                    body.to_vec(),
                )
            }
        } else {
            (
                "200 OK",
                format!("Content-Length: {}\r\n", body.len()),
                body.to_vec(),
            )
        };
        let head = format!(
            "HTTP/1.1 {status}\r\n{headers}Connection: close\r\nContent-Type: application/octet-stream\r\n\r\n"
        );
        socket.write_all(head.as_bytes()).await?;
        socket.write_all(&payload).await?;
        Ok(())
    }
}
