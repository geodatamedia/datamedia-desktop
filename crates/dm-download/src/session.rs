use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dm_core::{STATUS_COMPLETED, STATUS_DOWNLOADING, STATUS_FAILED, STATUS_PAUSED};
use dm_db::{Database, DownloadRow, DownloadSource, Settings};
use serde::Serialize;
use tokio::sync::{Notify, mpsc};

use crate::engine::{DownloadRequest, DownloadStop, EngineConfig, ProgressTick, download_file, remove_partial_files};
use crate::error::DownloadError;
use crate::headers::ensure_download_url;
use crate::naming::{sanitize_filename, unique_filename};
use crate::progress::SpeedState;

static IDS: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DownloadEvent {
    Progress {
        id: String,
        completed: u64,
        total: u64,
        speed: u64,
        connections: u64,
    },
    Status {
        row: DownloadRow,
    },
    Removed {
        id: String,
    },
}

struct Job {
    stop: Arc<AtomicBool>,
    done: Arc<Notify>,
}

struct HubInner {
    db: Arc<Database>,
    jobs: Mutex<HashMap<String, Job>>,
    removed: Mutex<HashSet<String>>,
    events: mpsc::UnboundedSender<DownloadEvent>,
    finisher: Mutex<Option<Finisher>>,
}

pub type Finisher = Arc<dyn Fn(&Path, &str) -> Result<(), String> + Send + Sync>;

/// 进程内的下载调度。事件从 `new` 返回的通道送出，由壳转发到页面。
#[derive(Clone)]
pub struct DownloadHub {
    inner: Arc<HubInner>,
}

impl DownloadHub {
    pub fn new(db: Arc<Database>) -> (Self, mpsc::UnboundedReceiver<DownloadEvent>) {
        let (events, receiver) = mpsc::unbounded_channel();
        let hub = Self {
            inner: Arc::new(HubInner {
                db,
                jobs: Mutex::new(HashMap::new()),
                removed: Mutex::new(HashSet::new()),
                events,
                finisher: Mutex::new(None),
            }),
        };
        (hub, receiver)
    }

    pub fn db(&self) -> &Arc<Database> {
        &self.inner.db
    }

    pub fn set_finisher(&self, finisher: Finisher) {
        if let Ok(mut slot) = self.inner.finisher.lock() {
            *slot = Some(finisher);
        }
    }

    pub async fn start(
        &self,
        url: String,
        filename: Option<String>,
        headers: Vec<(String, String)>,
        fallbacks: Vec<DownloadSource>,
        content_key: Option<String>,
    ) -> Result<DownloadRow, DownloadError> {
        let url = url.trim().to_string();
        ensure_download_url(&url)?;
        let clean_fallbacks = sanitize_fallbacks(&url, fallbacks);
        let settings = self.inner.db.settings().map_err(db_err)?;
        let dir = PathBuf::from(&settings.download_dir);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|error| DownloadError::Io(error.to_string()))?;
        let raw_name = match filename.filter(|value| !value.trim().is_empty()) {
            Some(name) => name,
            None => probe_filename_with_fallbacks(&settings, &url, &headers, &clean_fallbacks).await?,
        };
        let filename = unique_filename(&dir, &sanitize_filename(&raw_name))?;
        let dest = dir.join(&filename);
        let id = new_id();
        let row = self
            .inner
            .db
            .insert_download(
                &id,
                &url,
                &filename,
                &dest.to_string_lossy(),
                &headers,
                &clean_fallbacks,
                content_key.as_deref(),
            )
            .map_err(db_err)?;
        self.spawn(row.clone(), headers, clean_fallbacks, settings);
        self.emit(DownloadEvent::Status { row: row.clone() });
        Ok(row)
    }

    pub fn pause(&self, id: &str) -> Result<(), DownloadError> {
        if let Some(stop) = self.stop_flag(id) {
            stop.store(true, Ordering::Relaxed);
            return Ok(());
        }
        let Some(row) = self.inner.db.get_download(id).map_err(db_err)? else {
            return Err(DownloadError::Message("任务不存在".into()));
        };
        if row.status == STATUS_DOWNLOADING {
            if let Some(updated) = self
                .inner
                .db
                .set_status(id, STATUS_PAUSED, None, None, None)
                .map_err(db_err)?
            {
                self.emit(DownloadEvent::Status { row: updated });
            }
        }
        Ok(())
    }

    pub async fn resume(&self, id: &str) -> Result<(), DownloadError> {
        if self.stop_flag(id).is_some() {
            return Ok(());
        }
        let Some(row) = self.inner.db.get_download(id).map_err(db_err)? else {
            return Err(DownloadError::Message("任务不存在".into()));
        };
        if row.status == STATUS_COMPLETED {
            return Err(DownloadError::Message("任务已完成".into()));
        }
        let headers = self.inner.db.download_headers(id).map_err(db_err)?;
        let fallbacks = self.inner.db.download_fallbacks(id).unwrap_or_default();
        let settings = self.inner.db.settings().map_err(db_err)?;
        let Some(row) = self
            .inner
            .db
            .set_status(id, STATUS_DOWNLOADING, None, None, None)
            .map_err(db_err)?
        else {
            return Err(DownloadError::Message("任务不存在".into()));
        };
        self.spawn(row.clone(), headers, fallbacks, settings);
        self.emit(DownloadEvent::Status { row });
        Ok(())
    }

    pub async fn remove(&self, id: &str, delete_file: bool) -> Result<(), DownloadError> {
        {
            let mut removed = self.inner.removed.lock().map_err(|_| DownloadError::Poisoned)?;
            removed.insert(id.to_string());
        }
        let job = {
            let mut jobs = self.inner.jobs.lock().map_err(|_| DownloadError::Poisoned)?;
            jobs.remove(id)
        };
        let row = self.inner.db.get_download(id).map_err(db_err)?;
        if let Some(job) = job {
            job.stop.store(true, Ordering::Relaxed);
            let _ = tokio::time::timeout(Duration::from_secs(2), job.done.notified()).await;
        }
        self.inner.db.delete_download(id).map_err(db_err)?;
        if delete_file {
            if let Some(row) = row {
                remove_partial_files(PathBuf::from(row.dest).as_path()).await?;
            }
        }
        self.emit(DownloadEvent::Removed { id: id.to_string() });
        Ok(())
    }

    fn spawn(
        &self,
        row: DownloadRow,
        headers: Vec<(String, String)>,
        fallbacks: Vec<DownloadSource>,
        settings: Settings,
    ) {
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(Notify::new());
        if let Ok(mut jobs) = self.inner.jobs.lock() {
            jobs.insert(
                row.id.clone(),
                Job {
                    stop: stop.clone(),
                    done: done.clone(),
                },
            );
        }
        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            let _guard = DoneGuard(done);
            if is_removed(&inner, &row.id) || stop.load(Ordering::Relaxed) {
                return;
            }
            let proxy = dm_net::resolve_effective_proxy(&settings)
                .unwrap_or_default();
            let speed = Arc::new(Mutex::new(SpeedState::new(row.completed_bytes)));
            let window = Arc::new(Mutex::new(Instant::now()));
            let id = row.id.clone();
            let db = Arc::clone(&inner.db);
            let events = inner.events.clone();
            let on_progress = Arc::new(move |tick: ProgressTick| {
                let elapsed = window
                    .lock()
                    .map(|guard| guard.elapsed().as_secs_f64())
                    .unwrap_or(0.0);
                let (bps, reset) = match speed.lock() {
                    Ok(mut state) => state.observe(tick.completed, elapsed),
                    Err(_) => (0, false),
                };
                if reset {
                    if let Ok(mut start) = window.lock() {
                        *start = Instant::now();
                    }
                }
                let _ = db.update_progress(&id, tick.completed, tick.total);
                let _ = events.send(DownloadEvent::Progress {
                    id: id.clone(),
                    completed: tick.completed,
                    total: tick.total,
                    speed: bps,
                    connections: tick.connections,
                });
            });
            let request = DownloadRequest {
                url: row.url.clone(),
                dest: PathBuf::from(&row.dest),
                headers,
                fallbacks,
                proxy: if proxy.is_empty() { None } else { Some(proxy) },
                config: EngineConfig {
                    max_connections: settings.max_connections.max(1) as usize,
                    ..EngineConfig::default()
                },
                stop,
                on_progress,
            };
            let outcome = download_file(request).await;
            if is_removed(&inner, &row.id) {
                return;
            }
            let updated = match outcome {
                Ok(DownloadStop::Completed) => match finish_media(&inner, &row).await {
                    Ok(()) => inner.db.set_status(&row.id, STATUS_COMPLETED, None, None, None),
                    Err(error) => inner.db.set_status(&row.id, STATUS_FAILED, Some(&error), None, None),
                },
                Ok(DownloadStop::Paused) => inner.db.set_status(&row.id, STATUS_PAUSED, None, None, None),
                Err(error) => inner.db.set_status(
                    &row.id,
                    STATUS_FAILED,
                    Some(&error.to_string()),
                    None,
                    None,
                ),
            };
            if is_removed(&inner, &row.id) {
                return;
            }
            if let Ok(Some(updated)) = updated {
                let _ = inner.events.send(DownloadEvent::Status { row: updated });
            }
            if let Ok(mut jobs) = inner.jobs.lock() {
                jobs.remove(&row.id);
            }
        });
    }

    fn stop_flag(&self, id: &str) -> Option<Arc<AtomicBool>> {
        self.inner
            .jobs
            .lock()
            .ok()?
            .get(id)
            .map(|job| job.stop.clone())
    }

    fn emit(&self, event: DownloadEvent) {
        let _ = self.inner.events.send(event);
    }
}

async fn finish_media(inner: &HubInner, row: &DownloadRow) -> Result<(), String> {
    let Some(key) = row.content_key.as_deref().filter(|key| !key.is_empty()) else {
        return Ok(());
    };
    let finisher = inner
        .finisher
        .lock()
        .map_err(|_| "下载状态锁已损坏".to_string())?
        .clone()
        .ok_or_else(|| "没有配置片源解密".to_string())?;
    let dest = PathBuf::from(&row.dest);
    let key = key.to_string();
    tokio::task::spawn_blocking(move || finisher(&dest, &key))
        .await
        .map_err(|error| error.to_string())?
}

struct DoneGuard(Arc<Notify>);

impl Drop for DoneGuard {
    fn drop(&mut self) {
        self.0.notify_waiters();
    }
}

fn is_removed(inner: &HubInner, id: &str) -> bool {
    inner
        .removed
        .lock()
        .map(|removed| removed.contains(id))
        .unwrap_or(false)
}

fn new_id() -> String {
    let millis = dm_db::now_ms();
    let seq = IDS.fetch_add(1, Ordering::Relaxed);
    format!("{millis:x}-{seq:x}")
}

fn db_err(error: dm_db::DbError) -> DownloadError {
    DownloadError::Message(error.to_string())
}

fn sanitize_fallbacks(primary_url: &str, fallbacks: Vec<DownloadSource>) -> Vec<DownloadSource> {
    let mut out = Vec::with_capacity(fallbacks.len());
    for mut item in fallbacks {
        let trimmed = item.url.trim().to_string();
        if trimmed.is_empty()
            || trimmed == primary_url
            || out.iter().any(|existing: &DownloadSource| existing.url == trimmed)
        {
            continue;
        }
        if ensure_download_url(&trimmed).is_err() {
            continue;
        }
        item.url = trimmed;
        out.push(item);
    }
    out
}

async fn probe_filename_with_fallbacks(
    settings: &Settings,
    primary_url: &str,
    primary_headers: &[(String, String)],
    fallbacks: &[DownloadSource],
) -> Result<String, DownloadError> {
    let mut last_err = match dm_net::probe_url(settings, primary_url, primary_headers).await {
        Ok(probe) => return Ok(probe.filename),
        Err(error) => DownloadError::Message(error.to_string()),
    };
    for fb in fallbacks {
        match dm_net::probe_url(settings, &fb.url, &fb.headers).await {
            Ok(probe) => return Ok(probe.filename),
            Err(error) => last_err = DownloadError::Message(error.to_string()),
        }
    }
    Err(last_err)
}
