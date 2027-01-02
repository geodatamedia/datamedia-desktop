//! 多直播间并发调度中心（支持数百房间同时监控、礼物连击去重、规则告警、批量落盘与节流快照）。

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dm_db::{now_ms, Database, LiveRoomRow, NewLiveEvent};
use serde::Serialize;
use tokio::sync::{mpsc, Mutex, RwLock, Semaphore};
use tokio::task::JoinHandle;

use crate::douyin::{
    build_http_client, build_ws_push_url, build_x_ms_stub, extract_first_url, fetch_im_init,
    LiveError, ResolvedRoom, DEFAULT_UA,
};
use crate::platforms::{resolve_platform_room, Platform};
use crate::session::{
    send_webhook_notice, RealtimeAsrHandler, RecordingSession, RecordingStateDelta,
};

pub type SignFuture<'a> = Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;

/// WebSocket 握手签名器（由桌面壳注入单共享隐藏 WebView 实现，不绑定具体 GUI 框架）。
pub trait WsSigner: Send + Sync {
    fn sign<'a>(&'a self, x_ms_stub: &'a str) -> SignFuture<'a>;
}
use crate::proto::{
    decode_live_message, decode_push_frame, decode_response, decompress_frame_payload,
    encode_ack_frame, encode_heartbeat_frame, DecodedLiveMessage,
};
use crate::recorder::{
    disk_free_bytes, normalize_record_mode, normalize_record_quality, normalize_transcribe_mode,
};
use crate::ws::{WsClient, WsFrame};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRoomSnapshot {
    pub id: String,
    pub platform: String,
    pub web_rid: String,
    pub source_url: String,
    pub room_id: String,
    pub anchor_name: String,
    pub title: String,
    pub tag: String,
    pub keywords: String,
    pub min_gift_diamond: i64,
    pub account_id: String,
    pub account_name: String,
    pub record_mode: String, // none | video | audio
    pub transcribe_mode: String, // none | after_live | realtime
    pub record_quality: String, // origin | hd | sd | ld
    pub segment_minutes: i64, // 0 | 30 | 60
    pub recording: bool,
    pub record_path: Option<String>,
    pub record_duration_sec: u64,
    pub record_bytes: u64,
    pub status: String, // idle | polling | connecting | live | offline | error
    pub error: Option<String>,
    pub viewer_count: i64,
    pub chat_count: i64,
    pub gift_count: i64,
    pub diamond_total: i64,
    pub like_total: i64,
    pub alert_count: i64,
    pub last_event_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEventPush {
    pub room_key: String,
    pub anchor_name: String,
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDashboardSnapshot {
    pub rooms: Vec<LiveRoomSnapshot>,
    pub total_rooms: usize,
    pub live_rooms: usize,
    pub recording_rooms: usize,
    pub polling_rooms: usize,
    pub total_chats: i64,
    pub total_diamonds: i64,
    pub total_alerts: i64,
    pub disk_free_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRecordReady {
    pub room_key: String,
    pub anchor_name: String,
    pub title: String,
    pub file_path: String,
    pub mode: String, // after_live | realtime
}

#[derive(Debug, Clone)]
pub enum LiveHubEvent {
    Snapshot(LiveDashboardSnapshot),
    Event(LiveEventPush),
    RecordReady(LiveRecordReady),
}

#[derive(Debug, Clone)]
struct RoomRuntime {
    row: LiveRoomRow,
    status: String,
    error: Option<String>,
    viewer_count: i64,
    chat_count: i64,
    gift_count: i64,
    diamond_total: i64,
    like_total: i64,
    alert_count: i64,
    last_event_at: i64,
    recording: bool,
    record_path: Option<String>,
    record_duration_sec: u64,
    record_bytes: u64,
    manual_record_override: Option<String>,
}

impl RoomRuntime {
    fn from_row(row: LiveRoomRow) -> Self {
        Self {
            row,
            status: "idle".into(),
            error: None,
            viewer_count: 0,
            chat_count: 0,
            gift_count: 0,
            diamond_total: 0,
            like_total: 0,
            alert_count: 0,
            last_event_at: 0,
            recording: false,
            record_path: None,
            record_duration_sec: 0,
            record_bytes: 0,
            manual_record_override: None,
        }
    }

    fn snapshot(&self, account_names: &HashMap<String, String>) -> LiveRoomSnapshot {
        let account_name = account_names
            .get(&self.row.account_id)
            .cloned()
            .unwrap_or_default();
        LiveRoomSnapshot {
            id: self.row.id.clone(),
            platform: Platform::parse(&self.row.platform).as_str().to_string(),
            web_rid: self.row.web_rid.clone(),
            source_url: self.row.source_url.clone(),
            room_id: self.row.room_id.clone(),
            anchor_name: self.row.anchor_name.clone(),
            title: self.row.title.clone(),
            tag: self.row.tag.clone(),
            keywords: self.row.keywords.clone(),
            min_gift_diamond: self.row.min_gift_diamond,
            account_id: self.row.account_id.clone(),
            account_name,
            record_mode: normalize_record_mode(&self.row.record_mode).to_string(),
            transcribe_mode: normalize_transcribe_mode(&self.row.transcribe_mode).to_string(),
            record_quality: normalize_record_quality(&self.row.record_quality).to_string(),
            segment_minutes: self.row.segment_minutes.max(0),
            recording: self.recording,
            record_path: self.record_path.clone(),
            record_duration_sec: self.record_duration_sec,
            record_bytes: self.record_bytes,
            status: self.status.clone(),
            error: self.error.clone(),
            viewer_count: self.viewer_count,
            chat_count: self.chat_count,
            gift_count: self.gift_count,
            diamond_total: self.diamond_total,
            like_total: self.like_total,
            alert_count: self.alert_count,
            last_event_at: self.last_event_at,
            created_at: self.row.created_at,
        }
    }
}

struct PendingGift {
    user_id: String,
    user_name: String,
    gift_id: u64,
    gift_name: String,
    unit_diamond: i64,
    max_combo: i64,
    last_seen: Instant,
}

#[derive(Clone)]
pub struct LiveMonitorHub {
    db: Arc<Database>,
    runtimes: Arc<RwLock<HashMap<String, RoomRuntime>>>,
    tasks: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
    focused_room: Arc<RwLock<Option<String>>>,
    signer: Arc<RwLock<Option<Arc<dyn WsSigner>>>>,
    global_cookie: Arc<RwLock<String>>,
    ffmpeg_path: Arc<RwLock<PathBuf>>,
    realtime_asr: Arc<RwLock<Option<Arc<dyn RealtimeAsrHandler>>>>,
    ramp_sem: Arc<Semaphore>,
    alert_webhook_cd: Arc<Mutex<HashMap<String, Instant>>>,
    writer_tx: mpsc::Sender<NewLiveEvent>,
    ui_tx: mpsc::UnboundedSender<LiveHubEvent>,
}

impl LiveMonitorHub {
    pub fn new(db: Arc<Database>) -> (Self, mpsc::UnboundedReceiver<LiveHubEvent>) {
        let (ui_tx, ui_rx) = mpsc::unbounded_channel();
        let (writer_tx, writer_rx) = mpsc::channel::<NewLiveEvent>(8192);

        let initial_rows = db.list_live_rooms().unwrap_or_default();
        let mut map = HashMap::with_capacity(initial_rows.len());
        for row in initial_rows {
            map.insert(row.id.clone(), RoomRuntime::from_row(row));
        }

        let hub = Self {
            db: db.clone(),
            runtimes: Arc::new(RwLock::new(map)),
            tasks: Arc::new(Mutex::new(HashMap::new())),
            focused_room: Arc::new(RwLock::new(None)),
            signer: Arc::new(RwLock::new(None)),
            global_cookie: Arc::new(RwLock::new(String::new())),
            ffmpeg_path: Arc::new(RwLock::new(PathBuf::from("ffmpeg"))),
            realtime_asr: Arc::new(RwLock::new(None)),
            ramp_sem: Arc::new(Semaphore::new(4)),
            alert_webhook_cd: Arc::new(Mutex::new(HashMap::new())),
            writer_tx,
            ui_tx,
        };

        // 后台 SQLite 批量落盘协程：每秒或每 200 条合并一个 WAL 事务写入
        tokio::spawn(run_batch_writer(db, writer_rx));

        // 后台大盘节流快照协程：每秒推送 1 次大盘汇总，避免高频 IPC 卡顿
        let hub_tick = hub.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(1));
            loop {
                ticker.tick().await;
                let snap = hub_tick.dashboard_snapshot().await;
                if hub_tick.ui_tx.send(LiveHubEvent::Snapshot(snap)).is_err() {
                    break;
                }
            }
        });

        (hub, ui_rx)
    }

    fn account_name_map(&self) -> HashMap<String, String> {
        self.db
            .list_douyin_accounts()
            .unwrap_or_default()
            .into_iter()
            .map(|a| (a.id, a.nickname))
            .collect()
    }

    pub async fn dashboard_snapshot(&self) -> LiveDashboardSnapshot {
        let account_names = self.account_name_map();
        let guard = self.runtimes.read().await;
        let mut rooms: Vec<LiveRoomSnapshot> = guard
            .values()
            .map(|rt| rt.snapshot(&account_names))
            .collect();
        rooms.sort_by(|a, b| {
            let rank = |s: &str| match s {
                "live" => 0,
                "connecting" => 1,
                "polling" => 2,
                "offline" => 3,
                "error" => 4,
                _ => 5,
            };
            rank(&a.status)
                .cmp(&rank(&b.status))
                .then_with(|| b.viewer_count.cmp(&a.viewer_count))
                .then_with(|| b.created_at.cmp(&a.created_at))
        });

        let total_rooms = rooms.len();
        let live_rooms = rooms.iter().filter(|r| r.status == "live").count();
        let recording_rooms = rooms.iter().filter(|r| r.recording).count();
        let polling_rooms = rooms
            .iter()
            .filter(|r| matches!(r.status.as_str(), "polling" | "connecting" | "offline"))
            .count();
        let total_chats: i64 = rooms.iter().map(|r| r.chat_count).sum();
        let total_diamonds: i64 = rooms.iter().map(|r| r.diamond_total).sum();
        let total_alerts: i64 = rooms.iter().map(|r| r.alert_count).sum();
        let base_dir = self.effective_record_base_dir();
        let disk_free = disk_free_bytes(&base_dir).unwrap_or(0);

        LiveDashboardSnapshot {
            rooms,
            total_rooms,
            live_rooms,
            recording_rooms,
            polling_rooms,
            total_chats,
            total_diamonds,
            total_alerts,
            disk_free_bytes: disk_free,
        }
    }

    fn effective_record_base_dir(&self) -> PathBuf {
        if let Ok(prefs) = self.db.get_live_record_prefs() {
            if !prefs.save_dir.trim().is_empty() {
                return PathBuf::from(prefs.save_dir.trim());
            }
        }
        self.db
            .settings()
            .map(|s| PathBuf::from(s.download_dir))
            .unwrap_or_else(|_| PathBuf::from("."))
    }

    pub async fn set_focused_room(&self, room_key: Option<String>) {
        let mut guard = self.focused_room.write().await;
        *guard = room_key.filter(|s| !s.trim().is_empty());
    }

    pub async fn set_signer(&self, signer: Arc<dyn WsSigner>) {
        let mut guard = self.signer.write().await;
        *guard = Some(signer);
    }

    pub async fn set_ffmpeg_path(&self, path: PathBuf) {
        let mut guard = self.ffmpeg_path.write().await;
        *guard = path;
    }

    pub async fn set_realtime_asr_handler(&self, handler: Arc<dyn RealtimeAsrHandler>) {
        let mut guard = self.realtime_asr.write().await;
        *guard = Some(handler);
    }

    pub async fn set_global_cookie(&self, cookie: String) {
        let mut guard = self.global_cookie.write().await;
        *guard = cookie.trim().to_string();
    }

    pub async fn global_cookie(&self) -> String {
        self.global_cookie.read().await.clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn add_rooms(
        &self,
        inputs: Vec<String>,
        tag: String,
        keywords: String,
        min_gift_diamond: i64,
        account_id: String,
        record_mode: String,
        transcribe_mode: String,
        record_quality: String,
        segment_minutes: i64,
        auto_start: bool,
    ) -> Result<Vec<LiveRoomSnapshot>, LiveError> {
        let mut created = Vec::new();
        let tag_clean = tag.trim().to_string();
        let kw_clean = keywords.trim().to_string();
        let account_id_clean = account_id.trim().to_string();
        let rec_mode = normalize_record_mode(&record_mode).to_string();
        let tr_mode = normalize_transcribe_mode(&transcribe_mode).to_string();
        let rec_quality = normalize_record_quality(&record_quality).to_string();
        let seg_mins = segment_minutes.max(0);
        let account_names = self.account_name_map();

        for raw in inputs {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let source_url = extract_first_url(trimmed);
            let platform = Platform::detect(&source_url);
            let web_rid = platform.extract_room_key(&source_url);
            if web_rid.is_empty() && !source_url.starts_with("http") {
                continue;
            }

            // 去重：同平台同房间号或同 source_url 不重复添加
            {
                let guard = self.runtimes.read().await;
                let exists = guard.values().any(|rt| {
                    (!web_rid.is_empty()
                        && Platform::parse(&rt.row.platform) == platform
                        && rt.row.web_rid == web_rid)
                        || rt.row.source_url == source_url
                });
                if exists {
                    continue;
                }
            }

            let now = now_ms();
            let suffix = crate::next_u64() as u32;
            let id = format!("live-{now}-{suffix:08x}");
            let row = LiveRoomRow {
                id: id.clone(),
                platform: platform.as_str().to_string(),
                web_rid: web_rid.clone(),
                source_url: if source_url.starts_with("http") {
                    source_url
                } else {
                    format!("https://live.douyin.com/{web_rid}")
                },
                room_id: String::new(),
                anchor_name: String::new(),
                title: String::new(),
                tag: tag_clean.clone(),
                keywords: kw_clean.clone(),
                min_gift_diamond: min_gift_diamond.max(0),
                cookie: String::new(),
                account_id: account_id_clean.clone(),
                record_mode: rec_mode.clone(),
                transcribe_mode: tr_mode.clone(),
                record_quality: rec_quality.clone(),
                segment_minutes: seg_mins,
                auto_start,
                created_at: now,
                updated_at: now,
            };
            self.db.insert_live_room(&row)?;
            let rt = RoomRuntime::from_row(row);
            let snap = rt.snapshot(&account_names);
            self.runtimes.write().await.insert(id.clone(), rt);
            created.push(snap);
            if auto_start {
                self.start_room(&id).await;
            }
        }
        Ok(created)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_room_rules(
        &self,
        id: &str,
        tag: &str,
        keywords: &str,
        min_gift_diamond: i64,
        account_id: &str,
        record_mode: &str,
        transcribe_mode: &str,
        record_quality: &str,
        segment_minutes: i64,
    ) -> Result<Option<LiveRoomSnapshot>, LiveError> {
        let rec_mode = normalize_record_mode(record_mode);
        let tr_mode = normalize_transcribe_mode(transcribe_mode);
        let rec_quality = normalize_record_quality(record_quality);
        let updated = self.db.update_live_room_rules(
            id,
            tag.trim(),
            keywords.trim(),
            min_gift_diamond,
            account_id.trim(),
            rec_mode,
            tr_mode,
            rec_quality,
            segment_minutes.max(0),
        )?;
        if let Some(row) = updated {
            let account_names = self.account_name_map();
            let mut guard = self.runtimes.write().await;
            if let Some(rt) = guard.get_mut(id) {
                rt.row = row;
                return Ok(Some(rt.snapshot(&account_names)));
            }
        }
        Ok(None)
    }

    /// 独立手动启停某个直播间的录制（不中断当前弹幕监控连接）。
    pub async fn toggle_room_recording(&self, id: &str, enable: bool, mode: Option<String>) {
        let mut guard = self.runtimes.write().await;
        if let Some(rt) = guard.get_mut(id) {
            if enable {
                let target_mode = mode
                    .as_deref()
                    .map(normalize_record_mode)
                    .filter(|m| *m != "none")
                    .or_else(|| {
                        let m = normalize_record_mode(&rt.row.record_mode);
                        if m != "none" { Some(m) } else { Some("video") }
                    })
                    .unwrap_or("video");
                rt.manual_record_override = Some(target_mode.to_string());
            } else {
                rt.manual_record_override = Some("none".to_string());
            }
        }
    }

    pub async fn clear_account_binding(&self, account_id: &str) {
        let mut guard = self.runtimes.write().await;
        for rt in guard.values_mut() {
            if rt.row.account_id == account_id {
                rt.row.account_id.clear();
            }
        }
    }

    pub async fn remove_room(&self, id: &str) -> Result<(), LiveError> {
        self.stop_room(id).await;
        self.db.delete_live_room(id)?;
        self.runtimes.write().await.remove(id);
        Ok(())
    }

    pub async fn start_room(&self, id: &str) {
        let mut tasks = self.tasks.lock().await;
        if let Some(handle) = tasks.get(id) {
            if !handle.is_finished() {
                return;
            }
        }
        let hub = self.clone();
        let room_key = id.to_string();
        let handle = tokio::spawn(async move {
            hub.run_room_loop(room_key).await;
        });
        tasks.insert(id.to_string(), handle);
    }

    pub async fn stop_room(&self, id: &str) {
        let mut tasks = self.tasks.lock().await;
        if let Some(handle) = tasks.remove(id) {
            handle.abort();
        }
        let mut guard = self.runtimes.write().await;
        if let Some(rt) = guard.get_mut(id) {
            rt.status = "idle".into();
            rt.error = None;
            rt.recording = false;
        }
    }

    pub async fn start_all(&self) {
        let ids: Vec<String> = self.runtimes.read().await.keys().cloned().collect();
        for id in ids {
            self.start_room(&id).await;
        }
    }

    pub async fn stop_all(&self) {
        let mut tasks = self.tasks.lock().await;
        for (_, handle) in tasks.drain() {
            handle.abort();
        }
        let mut guard = self.runtimes.write().await;
        for rt in guard.values_mut() {
            rt.status = "idle".into();
            rt.error = None;
            rt.recording = false;
        }
    }

    fn resolve_proxy(&self) -> Option<String> {
        let settings = self.db.settings().ok()?;
        match settings.proxy_mode.as_str() {
            "manual" if !settings.proxy_host.trim().is_empty() && !settings.proxy_port.trim().is_empty() => {
                let scheme = if settings.proxy_type.trim().is_empty() {
                    "http"
                } else {
                    settings.proxy_type.trim()
                };
                if !settings.proxy_username.trim().is_empty() {
                    Some(format!(
                        "{scheme}://{}:{}@{}:{}",
                        settings.proxy_username.trim(),
                        settings.proxy_password.trim(),
                        settings.proxy_host.trim(),
                        settings.proxy_port.trim()
                    ))
                } else {
                    Some(format!(
                        "{scheme}://{}:{}",
                        settings.proxy_host.trim(),
                        settings.proxy_port.trim()
                    ))
                }
            }
            _ => None,
        }
    }

    async fn run_room_loop(&self, room_key: String) {
        let mut backoff_secs = 3u64;
        let mut last_room_id = String::new();
        let mut last_cursor = String::new();
        let mut last_internal_ext = String::new();

        loop {
            let row = {
                let guard = self.runtimes.read().await;
                match guard.get(&room_key) {
                    Some(rt) => rt.row.clone(),
                    None => return,
                }
            };

            self.set_room_status(&room_key, "polling", None).await;

            // 平滑建连限速（支持数百房间同时启动而不触发瞬时风控）
            let resolved = {
                let _permit = match self.ramp_sem.acquire().await {
                    Ok(p) => p,
                    Err(_) => return,
                };
                let proxy = self.resolve_proxy();
                let client = match build_http_client(proxy.as_deref()) {
                    Ok(c) => c,
                    Err(e) => {
                        self.set_room_status(&room_key, "error", Some(e.to_string()))
                            .await;
                        tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                        backoff_secs = (backoff_secs * 2).min(60);
                        continue;
                    }
                };
                let effective_cookie = if !row.account_id.trim().is_empty() {
                    self.db
                        .get_douyin_account(&row.account_id)
                        .ok()
                        .flatten()
                        .map(|a| a.cookie)
                        .unwrap_or_default()
                } else if !row.cookie.trim().is_empty() {
                    row.cookie.clone()
                } else {
                    let fallback_acc = self
                        .db
                        .list_douyin_accounts()
                        .ok()
                        .and_then(|list| list.into_iter().find(|a| !a.cookie.trim().is_empty()))
                        .map(|a| a.cookie);
                    match fallback_acc {
                        Some(c) => c,
                        None => self.global_cookie.read().await.clone(),
                    }
                };
                let platform = Platform::parse(&row.platform);
                let res = resolve_platform_room(
                    &client,
                    platform,
                    &row.source_url,
                    &row.web_rid,
                    &effective_cookie,
                )
                .await;
                tokio::time::sleep(Duration::from_millis(250)).await;
                res
            };

            let room = match resolved {
                Ok(r) => r,
                Err(e) => {
                    self.set_room_status(&room_key, "error", Some(e.to_string()))
                        .await;
                    let jitter = crate::random_range_u64(0, 3);
                    tokio::time::sleep(Duration::from_secs(backoff_secs + jitter)).await;
                    backoff_secs = (backoff_secs * 2).min(60);
                    continue;
                }
            };

            // 更新房间元数据到内存和 SQLite
            let _ = self.db.update_live_room_meta(
                &room_key,
                &room.web_rid,
                &room.room_id,
                &room.anchor_name,
                &room.title,
            );
            {
                let mut guard = self.runtimes.write().await;
                if let Some(rt) = guard.get_mut(&room_key) {
                    if !room.web_rid.is_empty() {
                        rt.row.web_rid = room.web_rid.clone();
                    }
                    if !room.room_id.is_empty() {
                        rt.row.room_id = room.room_id.clone();
                    }
                    if !room.anchor_name.is_empty() {
                        rt.row.anchor_name = room.anchor_name.clone();
                    }
                    if !room.title.is_empty() {
                        rt.row.title = room.title.clone();
                    }
                    if room.viewer_count > 0 {
                        rt.viewer_count = room.viewer_count;
                    }
                }
            }

            if !room.is_live {
                last_room_id.clear();
                last_cursor.clear();
                last_internal_ext.clear();
                self.set_room_status(&room_key, "offline", None).await;
                backoff_secs = 3;
                let jitter = crate::random_range_u64(0, 20);
                tokio::time::sleep(Duration::from_secs(45 + jitter)).await;
                continue;
            }

            // 非弹幕推送平台（快手 / 虎牙 / 小红书 / TikTok）：
            // 直接进入统一开播值守与录制会话
            let platform = Platform::parse(&row.platform);
            if !platform.supports_danmaku() {
                backoff_secs = 3;
                self.run_polling_live_session(&room_key, &row, &room).await;
                let jitter = crate::random_range_u64(2, 8);
                tokio::time::sleep(Duration::from_secs(10 + jitter)).await;
                continue;
            }

            // B站直播：接入 B站 WebSocket 实时弹幕/礼物 + 录制/实时字幕
            if platform == Platform::Bilibili {
                backoff_secs = 3;
                self.run_bilibili_live_session(&room_key, &row, &room, &row.cookie)
                    .await;
                let jitter = crate::random_range_u64(2, 6);
                tokio::time::sleep(Duration::from_secs(8 + jitter)).await;
                continue;
            }

            // 换了新场次（room_id 变化）时清空旧 cursor，同场次断线则携带 cursor 续传
            if last_room_id != room.room_id {
                last_room_id = room.room_id.clone();
                last_cursor.clear();
                last_internal_ext.clear();
            }

            self.set_room_status(&room_key, "connecting", None).await;
            let signer_opt = self.signer.read().await.clone();
            let signature = if let Some(signer) = signer_opt {
                let stub = build_x_ms_stub(&room.room_id, &room.user_unique_id);
                match signer.sign(&stub).await {
                    Ok(sig) => sig,
                    Err(e) => {
                        self.set_room_status(&room_key, "error", Some(format!("签名失败: {e}")))
                            .await;
                        let jitter = crate::random_range_u64(0, 4);
                        tokio::time::sleep(Duration::from_secs(backoff_secs + jitter)).await;
                        backoff_secs = (backoff_secs * 2).min(60);
                        continue;
                    }
                }
            } else {
                String::new()
            };
            let proxy = self.resolve_proxy();
            let im_init = match build_http_client(proxy.as_deref()) {
                Ok(c) => fetch_im_init(&c, &room, &last_cursor, &last_internal_ext).await,
                Err(_) => crate::douyin::ImFetchInit {
                    cursor: last_cursor.clone(),
                    internal_ext: last_internal_ext.clone(),
                },
            };
            if !im_init.cursor.is_empty() {
                last_cursor = im_init.cursor.clone();
            }
            if !im_init.internal_ext.is_empty() {
                last_internal_ext = im_init.internal_ext.clone();
            }
            let ws_url = build_ws_push_url(
                &room,
                &signature,
                &im_init.cursor,
                &im_init.internal_ext,
            );
            let headers = [
                ("Cookie", room.cookie_header.as_str()),
                ("User-Agent", DEFAULT_UA),
                ("Origin", "https://live.douyin.com"),
            ];

            let ws = match WsClient::connect(&ws_url, &headers, proxy.as_deref()).await {
                Ok(c) => c,
                Err(e) => {
                    self.set_room_status(&room_key, "error", Some(e.to_string()))
                        .await;
                    let jitter = crate::random_range_u64(0, 4);
                    tokio::time::sleep(Duration::from_secs(backoff_secs + jitter)).await;
                    backoff_secs = (backoff_secs * 2).min(60);
                    continue;
                }
            };

            backoff_secs = 3;
            self.set_room_status(&room_key, "live", None).await;

            let ffmpeg = self.ffmpeg_path.read().await.clone();
            let dl_dir = self.effective_record_base_dir();
            let realtime_asr = self.realtime_asr.read().await.clone();
            let (mut rec_session, init_delta) = RecordingSession::start(
                self.db.clone(),
                self.ui_tx.clone(),
                room_key.clone(),
                &row,
                &room,
                ffmpeg,
                dl_dir,
                realtime_asr,
            );
            self.apply_recording_delta(&room_key, init_delta, true).await;

            // 读写分离：独立读协程永远不会被 select! 中途取消，避免半帧数据丢失或流错位
            let (mut ws_reader, mut ws_writer) = ws.split();
            let (frame_tx, mut frame_rx) = mpsc::channel::<Result<WsFrame, crate::ws::WsError>>(256);
            let reader_task = tokio::spawn(async move {
                loop {
                    let res = ws_reader.next_frame().await;
                    let is_end = matches!(res, Ok(WsFrame::Close) | Err(_));
                    if frame_tx.send(res).await.is_err() || is_end {
                        break;
                    }
                }
            });

            let mut hb_interval = tokio::time::interval(Duration::from_secs(10));
            let mut gift_flush_interval = tokio::time::interval(Duration::from_secs(2));
            let mut pending_gifts: HashMap<(String, u64, u64), PendingGift> = HashMap::new();
            let mut recent_badge_gifts: HashMap<String, Instant> = HashMap::new();
            let mut method_counts: HashMap<String, usize> = HashMap::new();
            let mut stream_ended = false;

            loop {
                tokio::select! {
                    _ = hb_interval.tick() => {
                        if cfg!(debug_assertions) && !method_counts.is_empty() {
                            let mut items: Vec<_> = method_counts.drain().collect();
                            items.sort_by(|a, b| b.1.cmp(&a.1));
                            let summary = items
                                .into_iter()
                                .map(|(k, v)| format!("{k}={v}"))
                                .collect::<Vec<_>>()
                                .join(", ");
                            eprintln!("[dm-live] room={} methods(10s): {summary}", room.web_rid);
                        }
                        let hb = encode_heartbeat_frame();
                        if ws_writer.send_binary(&hb).await.is_err() {
                            break;
                        }
                        if let Some(warn) = rec_session.tick_maintenance() {
                            let mut guard = self.runtimes.write().await;
                            if let Some(rt) = guard.get_mut(&room_key) {
                                rt.recording = rec_session.is_recording();
                                rt.error = Some(warn);
                            }
                        }
                    }
                    _ = gift_flush_interval.tick() => {
                        self.flush_expired_gifts(&room_key, &mut pending_gifts, &mut recent_badge_gifts, false).await;
                        let now = Instant::now();
                        recent_badge_gifts.retain(|_, t| now.duration_since(*t) < Duration::from_secs(10));
                        self.sync_recording_controls(&room_key, &mut rec_session).await;
                    }
                    maybe_frame = frame_rx.recv() => {
                        let Some(frame_res) = maybe_frame else {
                            break;
                        };
                        match frame_res {
                            Ok(WsFrame::Binary(bytes)) => {
                                if let Some(push_frame) = decode_push_frame(&bytes) {
                                    let raw = decompress_frame_payload(&push_frame);
                                    if let Some(resp) = decode_response(&raw) {
                                        if !resp.cursor.is_empty() {
                                            last_cursor = resp.cursor.clone();
                                        }
                                        if !resp.internal_ext.is_empty() {
                                            last_internal_ext = resp.internal_ext.clone();
                                        }
                                        if resp.need_ack {
                                            let ack = encode_ack_frame(push_frame.log_id, &resp.internal_ext);
                                            let _ = ws_writer.send_binary(&ack).await;
                                        }
                                        for msg in &resp.messages {
                                            if cfg!(debug_assertions) {
                                                *method_counts.entry(msg.method.clone()).or_insert(0) += 1;
                                            }
                                            if let Some(decoded) = decode_live_message(msg) {
                                                if matches!(decoded, DecodedLiveMessage::Control { status: 3 }) {
                                                    stream_ended = true;
                                                    break;
                                                }
                                                self.handle_decoded_message(
                                                    &room_key,
                                                    decoded,
                                                    &mut pending_gifts,
                                                    &mut recent_badge_gifts,
                                                )
                                                .await;
                                            }
                                        }
                                        if stream_ended {
                                            let _ = ws_writer.send_close().await;
                                            break;
                                        }
                                    } else if cfg!(debug_assertions) && push_frame.payload_type != "hb" {
                                        eprintln!(
                                            "[dm-live] decode_response failed type={} enc={} raw_len={}",
                                            push_frame.payload_type,
                                            push_frame.payload_encoding,
                                            raw.len()
                                        );
                                    }
                                } else if cfg!(debug_assertions) {
                                    eprintln!("[dm-live] decode_push_frame failed bytes_len={}", bytes.len());
                                }
                            }
                            Ok(WsFrame::Ping(data)) => {
                                let _ = ws_writer.send_pong(&data).await;
                            }
                            Ok(WsFrame::Close) | Err(_) => {
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
            reader_task.abort();
            let last_path = rec_session.finish(stream_ended);
            self.clear_recording_runtime(&room_key, last_path).await;

            // 断线/下播时结算所有未完结的连击礼物
            self.flush_expired_gifts(&room_key, &mut pending_gifts, &mut recent_badge_gifts, true)
                .await;

            if stream_ended {
                last_room_id.clear();
                last_cursor.clear();
                last_internal_ext.clear();
                self.set_room_status(&room_key, "offline", None).await;
                tokio::time::sleep(Duration::from_secs(30)).await;
            } else {
                self.set_room_status(&room_key, "polling", Some("连接断开，正在重连".into()))
                    .await;
                let jitter = crate::random_range_u64(1, 4);
                tokio::time::sleep(Duration::from_secs(backoff_secs + jitter)).await;
                backoff_secs = (backoff_secs * 2).min(30);
            }
        }
    }

    /// B站直播：WebSocket 实时弹幕/礼物/醒目留言/大航海 + 录制/实时字幕；
    /// 若弹幕 WS 暂时连接失败，自动降级为轮询值守会话，保证录制与实时字幕不中断。
    async fn run_bilibili_live_session(
        &self,
        room_key: &str,
        row: &LiveRoomRow,
        room: &ResolvedRoom,
        custom_cookie: &str,
    ) {
        self.set_room_status(room_key, "connecting", None).await;
        let proxy = self.resolve_proxy();
        let Ok(client) = build_http_client(proxy.as_deref()) else {
            self.run_polling_live_session(room_key, row, room).await;
            return;
        };
        let Ok(server) =
            crate::platforms::bilibili::fetch_danmu_server(&client, &room.room_id, custom_cookie)
                .await
        else {
            self.run_polling_live_session(room_key, row, room).await;
            return;
        };

        let headers = [
            ("User-Agent", DEFAULT_UA),
            ("Origin", "https://live.bilibili.com"),
        ];
        let ws = match WsClient::connect(&server.ws_url, &headers, proxy.as_deref()).await {
            Ok(c) => c,
            Err(_) => {
                self.run_polling_live_session(room_key, row, room).await;
                return;
            }
        };

        let (mut ws_reader, mut ws_writer) = ws.split();
        let auth_pkt = crate::platforms::bilibili::encode_auth_packet(&server);
        if ws_writer.send_binary(&auth_pkt).await.is_err() {
            self.run_polling_live_session(room_key, row, room).await;
            return;
        }

        self.set_room_status(room_key, "live", None).await;
        let ffmpeg = self.ffmpeg_path.read().await.clone();
        let dl_dir = self.effective_record_base_dir();
        let realtime_asr = self.realtime_asr.read().await.clone();
        let (mut rec_session, init_delta) = RecordingSession::start(
            self.db.clone(),
            self.ui_tx.clone(),
            room_key.to_string(),
            row,
            room,
            ffmpeg,
            dl_dir,
            realtime_asr,
        );
        self.apply_recording_delta(room_key, init_delta, true).await;

        let (frame_tx, mut frame_rx) = mpsc::channel::<Result<WsFrame, crate::ws::WsError>>(256);
        let reader_task = tokio::spawn(async move {
            loop {
                let res = ws_reader.next_frame().await;
                let is_end = matches!(res, Ok(WsFrame::Close) | Err(_));
                if frame_tx.send(res).await.is_err() || is_end {
                    break;
                }
            }
        });

        let mut hb_interval = tokio::time::interval(Duration::from_secs(30));
        let mut maint_interval = tokio::time::interval(Duration::from_secs(3));
        let mut pending_gifts: HashMap<(String, u64, u64), PendingGift> = HashMap::new();
        let mut recent_badge_gifts: HashMap<String, Instant> = HashMap::new();
        let mut stream_ended = false;

        loop {
            tokio::select! {
                _ = hb_interval.tick() => {
                    let hb = crate::platforms::bilibili::encode_heartbeat_packet();
                    if ws_writer.send_binary(&hb).await.is_err() {
                        break;
                    }
                }
                _ = maint_interval.tick() => {
                    if let Some(warn) = rec_session.tick_maintenance() {
                        let mut guard = self.runtimes.write().await;
                        if let Some(rt) = guard.get_mut(room_key) {
                            rt.recording = rec_session.is_recording();
                            rt.error = Some(warn);
                        }
                    }
                    self.sync_recording_controls(room_key, &mut rec_session).await;
                }
                maybe_frame = frame_rx.recv() => {
                    let Some(frame_res) = maybe_frame else {
                        break;
                    };
                    match frame_res {
                        Ok(WsFrame::Binary(bytes)) => {
                            let msgs = crate::platforms::bilibili::decode_packets(&bytes);
                            for decoded in msgs {
                                if matches!(decoded, DecodedLiveMessage::Control { status: 3 }) {
                                    stream_ended = true;
                                    break;
                                }
                                self.handle_decoded_message(
                                    room_key,
                                    decoded,
                                    &mut pending_gifts,
                                    &mut recent_badge_gifts,
                                )
                                .await;
                            }
                            if stream_ended {
                                let _ = ws_writer.send_close().await;
                                break;
                            }
                        }
                        Ok(WsFrame::Ping(data)) => {
                            let _ = ws_writer.send_pong(&data).await;
                        }
                        Ok(WsFrame::Close) | Err(_) => {
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        reader_task.abort();
        let last_path = rec_session.finish(stream_ended);
        self.clear_recording_runtime(room_key, last_path).await;
        self.flush_expired_gifts(room_key, &mut pending_gifts, &mut recent_badge_gifts, true)
            .await;

        if stream_ended {
            self.set_room_status(room_key, "offline", None).await;
        }
    }

    /// 非弹幕推送平台（快手 / 虎牙 / 小红书 / TikTok）统一开播值守与录制会话。
    async fn run_polling_live_session(
        &self,
        room_key: &str,
        row: &LiveRoomRow,
        room: &ResolvedRoom,
    ) {
        self.set_room_status(room_key, "live", None).await;
        let ffmpeg = self.ffmpeg_path.read().await.clone();
        let dl_dir = self.effective_record_base_dir();
        let realtime_asr = self.realtime_asr.read().await.clone();
        let (mut rec_session, init_delta) = RecordingSession::start(
            self.db.clone(),
            self.ui_tx.clone(),
            room_key.to_string(),
            row,
            room,
            ffmpeg,
            dl_dir,
            realtime_asr,
        );
        self.apply_recording_delta(room_key, init_delta, true).await;

        let mut fast_tick = tokio::time::interval(Duration::from_secs(2));
        let mut seg_tick = tokio::time::interval(Duration::from_secs(10));
        let mut status_tick = tokio::time::interval(Duration::from_secs(20));
        status_tick.tick().await;
        let platform = Platform::parse(&row.platform);
        let mut stream_ended = false;
        let mut consecutive_poll_errors = 0u32;

        loop {
            tokio::select! {
                _ = fast_tick.tick() => {
                    if !self.sync_recording_controls(room_key, &mut rec_session).await {
                        break;
                    }
                }
                _ = seg_tick.tick() => {
                    if let Some(warn) = rec_session.tick_maintenance() {
                        let mut guard = self.runtimes.write().await;
                        if let Some(rt) = guard.get_mut(room_key) {
                            rt.recording = rec_session.is_recording();
                            rt.error = Some(warn);
                        }
                    }
                }
                _ = status_tick.tick() => {
                    let proxy = self.resolve_proxy();
                    if let Ok(client) = build_http_client(proxy.as_deref()) {
                        match resolve_platform_room(
                            &client,
                            platform,
                            &row.source_url,
                            &row.web_rid,
                            &row.cookie,
                        )
                        .await
                        {
                            Ok(fresh) => {
                                consecutive_poll_errors = 0;
                                if !fresh.is_live {
                                    stream_ended = true;
                                    break;
                                }
                                let mut guard = self.runtimes.write().await;
                                if let Some(rt) = guard.get_mut(room_key) {
                                    if fresh.viewer_count > 0 {
                                        rt.viewer_count = fresh.viewer_count;
                                    }
                                    if !fresh.title.is_empty() {
                                        rt.row.title = fresh.title;
                                    }
                                }
                            }
                            Err(_) => {
                                consecutive_poll_errors += 1;
                                if consecutive_poll_errors >= 5 && !rec_session.is_recording() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        let last_path = rec_session.finish(stream_ended);
        self.clear_recording_runtime(room_key, last_path).await;
        self.set_room_status(room_key, if stream_ended { "offline" } else { "polling" }, None)
            .await;
    }

    async fn apply_recording_delta(
        &self,
        room_key: &str,
        delta: RecordingStateDelta,
        reset_override: bool,
    ) {
        let mut guard = self.runtimes.write().await;
        if let Some(rt) = guard.get_mut(room_key) {
            rt.recording = delta.recording;
            if let Some(path) = delta.record_path {
                rt.record_path = Some(path);
            }
            if delta.recording {
                rt.record_duration_sec = 0;
                rt.record_bytes = 0;
            }
            if let Some(warn) = delta.warning {
                rt.error = Some(warn);
            }
            if reset_override {
                rt.manual_record_override = None;
            }
        }
    }

    /// 同步手动「开录/停录」按钮、动态「边播边转」配置并刷新实时录制时长与体积；返回 `false` 表示录制进程已退出。
    async fn sync_recording_controls(&self, room_key: &str, session: &mut RecordingSession) -> bool {
        let (manual_req, desired_tr_mode) = {
            let mut guard = self.runtimes.write().await;
            let req = guard
                .get_mut(room_key)
                .and_then(|rt| rt.manual_record_override.take());
            let tr = guard
                .get(room_key)
                .map(|rt| rt.row.transcribe_mode.clone())
                .unwrap_or_default();
            (req, tr)
        };
        if let Some(req_mode) = manual_req {
            let delta = session.apply_manual_toggle(&req_mode);
            self.apply_recording_delta(room_key, delta, false).await;
        }
        if let Some(warn) = session.sync_transcribe_mode(&desired_tr_mode) {
            let mut guard = self.runtimes.write().await;
            if let Some(rt) = guard.get_mut(room_key) {
                rt.error = Some(warn);
            }
        }
        match session.poll_telemetry() {
            Ok(Some((dur_sec, bytes))) => {
                let mut guard = self.runtimes.write().await;
                if let Some(rt) = guard.get_mut(room_key) {
                    rt.recording = true;
                    rt.record_duration_sec = dur_sec;
                    rt.record_bytes = bytes;
                }
                true
            }
            Ok(None) => true,
            Err(()) => false,
        }
    }

    async fn clear_recording_runtime(&self, room_key: &str, last_path: Option<String>) {
        let mut guard = self.runtimes.write().await;
        if let Some(rt) = guard.get_mut(room_key) {
            rt.recording = false;
            rt.record_duration_sec = 0;
            rt.record_bytes = 0;
            if let Some(p) = last_path {
                rt.record_path = Some(p);
            }
        }
    }

    async fn set_room_status(&self, room_key: &str, status: &str, error: Option<String>) {
        let mut guard = self.runtimes.write().await;
        if let Some(rt) = guard.get_mut(room_key) {
            rt.status = status.to_string();
            rt.error = error;
        }
    }

    async fn handle_decoded_message(
        &self,
        room_key: &str,
        decoded: DecodedLiveMessage,
        pending_gifts: &mut HashMap<(String, u64, u64), PendingGift>,
        recent_badge_gifts: &mut HashMap<String, Instant>,
    ) {
        let ts = now_ms();
        match decoded {
            DecodedLiveMessage::RoomUserSeq { total_viewers } => {
                let mut guard = self.runtimes.write().await;
                if let Some(rt) = guard.get_mut(room_key) {
                    rt.viewer_count = total_viewers;
                }
            }
            DecodedLiveMessage::Like { count, total, .. } => {
                let mut guard = self.runtimes.write().await;
                if let Some(rt) = guard.get_mut(room_key) {
                    rt.like_total = if total > 0 { total } else { rt.like_total + count };
                }
            }
            DecodedLiveMessage::Member { member_count, .. } => {
                if member_count > 0 {
                    let mut guard = self.runtimes.write().await;
                    if let Some(rt) = guard.get_mut(room_key) {
                        rt.viewer_count = member_count;
                    }
                }
            }
            DecodedLiveMessage::Chat { user, content } => {
                let (anchor_name, is_alert) = {
                    let mut guard = self.runtimes.write().await;
                    if let Some(rt) = guard.get_mut(room_key) {
                        rt.chat_count += 1;
                        rt.last_event_at = ts;
                        let matched = matches_keywords(&rt.row.keywords, &content);
                        if matched {
                            rt.alert_count += 1;
                        }
                        (rt.row.anchor_name.clone(), matched)
                    } else {
                        return;
                    }
                };
                self.record_and_emit(
                    NewLiveEvent {
                        room_key: room_key.to_string(),
                        event_type: "chat".into(),
                        user_id: user.id,
                        user_name: user.nickname,
                        content,
                        gift_id: String::new(),
                        gift_name: String::new(),
                        gift_count: 0,
                        diamond_count: 0,
                        is_alert,
                        created_at: ts,
                    },
                    anchor_name,
                )
                .await;
            }
            DecodedLiveMessage::Gift {
                user,
                gift_id,
                gift_name,
                diamond_count,
                combo_count,
                group_id,
                repeat_end,
                combo,
            } => {
                let key = (user.id.clone(), gift_id, group_id);
                // 非连击礼物（如粉丝团灯牌）或已结束连击的礼物立即结算，不等待超时
                if !combo || repeat_end || group_id == 0 {
                    let final_combo = pending_gifts
                        .remove(&key)
                        .map(|p| p.max_combo.max(combo_count))
                        .unwrap_or(combo_count);
                    self.settle_gift(
                        room_key,
                        user.id,
                        user.nickname,
                        gift_id,
                        gift_name,
                        diamond_count,
                        final_combo,
                        ts,
                        recent_badge_gifts,
                    )
                    .await;
                } else {
                    pending_gifts
                        .entry(key)
                        .and_modify(|p| {
                            p.max_combo = p.max_combo.max(combo_count);
                            p.last_seen = Instant::now();
                        })
                        .or_insert(PendingGift {
                            user_id: user.id,
                            user_name: user.nickname,
                            gift_id,
                            gift_name,
                            unit_diamond: diamond_count,
                            max_combo: combo_count,
                            last_seen: Instant::now(),
                        });
                }
            }
            DecodedLiveMessage::Fansclub {
                user,
                action_type,
                content,
            } => {
                // action_type == 1 通常是粉丝团升级，不计入礼物和抖币；仅记为社交互动动态
                // action_type == 2 或明确为送灯牌/入团时，做 3 秒跨消息去重后才计入 1 抖币礼物
                let is_upgrade = action_type == 1 || content.contains("升级");
                let is_join_or_badge =
                    !is_upgrade && (action_type == 2 || content.contains("灯牌") || content.contains("成为第"));

                if is_upgrade {
                    let anchor_name = {
                        let guard = self.runtimes.read().await;
                        guard
                            .get(room_key)
                            .map(|rt| rt.row.anchor_name.clone())
                            .unwrap_or_default()
                    };
                    self.record_and_emit(
                        NewLiveEvent {
                            room_key: room_key.to_string(),
                            event_type: "social".into(),
                            user_id: user.id,
                            user_name: user.nickname,
                            content,
                            gift_id: String::new(),
                            gift_name: String::new(),
                            gift_count: 0,
                            diamond_count: 0,
                            is_alert: false,
                            created_at: ts,
                        },
                        anchor_name,
                    )
                    .await;
                } else if is_join_or_badge {
                    let dedup_key = if !user.id.is_empty() {
                        user.id.clone()
                    } else {
                        user.nickname.clone()
                    };
                    let now = Instant::now();
                    if let Some(prev) = recent_badge_gifts.get(&dedup_key) {
                        if now.duration_since(*prev) < Duration::from_secs(3) {
                            return;
                        }
                    }
                    recent_badge_gifts.insert(dedup_key, now);

                    let display = if content.is_empty() {
                        "送粉丝团灯牌".to_string()
                    } else {
                        content
                    };
                    let (anchor_name, is_alert) = {
                        let mut guard = self.runtimes.write().await;
                        if let Some(rt) = guard.get_mut(room_key) {
                            rt.gift_count += 1;
                            rt.diamond_total += 1;
                            rt.last_event_at = ts;
                            let alert = rt.row.min_gift_diamond > 0 && 1 >= rt.row.min_gift_diamond;
                            if alert {
                                rt.alert_count += 1;
                            }
                            (rt.row.anchor_name.clone(), alert)
                        } else {
                            return;
                        }
                    };
                    self.record_and_emit(
                        NewLiveEvent {
                            room_key: room_key.to_string(),
                            event_type: "gift".into(),
                            user_id: user.id,
                            user_name: user.nickname,
                            content: display,
                            gift_id: "fansclub_badge".into(),
                            gift_name: "粉丝团灯牌".into(),
                            gift_count: 1,
                            diamond_count: 1,
                            is_alert,
                            created_at: ts,
                        },
                        anchor_name,
                    )
                    .await;
                }
            }
            DecodedLiveMessage::Social { user, action } => {
                if action == 1 {
                    let anchor_name = {
                        let guard = self.runtimes.read().await;
                        guard
                            .get(room_key)
                            .map(|rt| rt.row.anchor_name.clone())
                            .unwrap_or_default()
                    };
                    self.record_and_emit(
                        NewLiveEvent {
                            room_key: room_key.to_string(),
                            event_type: "social".into(),
                            user_id: user.id,
                            user_name: user.nickname,
                            content: "关注了主播".into(),
                            gift_id: String::new(),
                            gift_name: String::new(),
                            gift_count: 0,
                            diamond_count: 0,
                            is_alert: false,
                            created_at: ts,
                        },
                        anchor_name,
                    )
                    .await;
                }
            }
            DecodedLiveMessage::Control { .. } => {}
        }
    }

    async fn flush_expired_gifts(
        &self,
        room_key: &str,
        pending_gifts: &mut HashMap<(String, u64, u64), PendingGift>,
        recent_badge_gifts: &mut HashMap<String, Instant>,
        flush_all: bool,
    ) {
        let now = Instant::now();
        let keys: Vec<(String, u64, u64)> = pending_gifts
            .iter()
            .filter(|(_, g)| flush_all || now.duration_since(g.last_seen) >= Duration::from_secs(3))
            .map(|(k, _)| k.clone())
            .collect();
        let ts = now_ms();
        for key in keys {
            if let Some(g) = pending_gifts.remove(&key) {
                self.settle_gift(
                    room_key,
                    g.user_id,
                    g.user_name,
                    g.gift_id,
                    g.gift_name,
                    g.unit_diamond,
                    g.max_combo,
                    ts,
                    recent_badge_gifts,
                )
                .await;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn settle_gift(
        &self,
        room_key: &str,
        user_id: String,
        user_name: String,
        gift_id: u64,
        gift_name: String,
        unit_diamond: i64,
        combo_count: i64,
        ts: i64,
        recent_badge_gifts: &mut HashMap<String, Instant>,
    ) {
        if gift_name.contains("灯牌") {
            let dedup_key = if !user_id.is_empty() {
                user_id.clone()
            } else {
                user_name.clone()
            };
            let now = Instant::now();
            if let Some(prev) = recent_badge_gifts.get(&dedup_key) {
                if now.duration_since(*prev) < Duration::from_secs(3) {
                    return;
                }
            }
            recent_badge_gifts.insert(dedup_key, now);
        }
        let total_diamonds = unit_diamond.saturating_mul(combo_count.max(1));
        let (anchor_name, is_alert) = {
            let mut guard = self.runtimes.write().await;
            if let Some(rt) = guard.get_mut(room_key) {
                rt.gift_count += combo_count.max(1);
                rt.diamond_total += total_diamonds;
                rt.last_event_at = ts;
                let alert = rt.row.min_gift_diamond > 0 && total_diamonds >= rt.row.min_gift_diamond;
                if alert {
                    rt.alert_count += 1;
                }
                (rt.row.anchor_name.clone(), alert)
            } else {
                return;
            }
        };

        let content = format!("送出 {gift_name} × {combo_count}（{total_diamonds} 抖币）");
        self.record_and_emit(
            NewLiveEvent {
                room_key: room_key.to_string(),
                event_type: "gift".into(),
                user_id,
                user_name,
                content,
                gift_id: gift_id.to_string(),
                gift_name,
                gift_count: combo_count,
                diamond_count: total_diamonds,
                is_alert,
                created_at: ts,
            },
            anchor_name,
        )
        .await;
    }

    async fn record_and_emit(&self, ev: NewLiveEvent, anchor_name: String) {
        let should_push_ui = ev.is_alert
            || self
                .focused_room
                .read()
                .await
                .as_deref()
                == Some(ev.room_key.as_str());

        if ev.is_alert {
            if let Ok(prefs) = self.db.get_live_record_prefs() {
                let wh = prefs.notify_webhook_url.trim().to_string();
                if !wh.is_empty() {
                    let should_send = {
                        let mut cd = self.alert_webhook_cd.lock().await;
                        let now = Instant::now();
                        match cd.get(&ev.room_key) {
                            Some(prev) if now.duration_since(*prev) < Duration::from_secs(20) => false,
                            _ => {
                                cd.insert(ev.room_key.clone(), now);
                                true
                            }
                        }
                    };
                    if should_send {
                        let title = if ev.event_type == "gift" {
                            "🎁 大额礼物提醒"
                        } else {
                            "🔔 直播关键词提醒"
                        };
                        let msg = format!(
                            "{title}\n主播：{anchor_name}\n观众：{}\n内容：{}",
                            ev.user_name, ev.content
                        );
                        tokio::spawn(async move {
                            send_webhook_notice(&wh, &msg).await;
                        });
                    }
                }
            }
        }

        if should_push_ui {
            let _ = self.ui_tx.send(LiveHubEvent::Event(LiveEventPush {
                room_key: ev.room_key.clone(),
                anchor_name,
                event_type: ev.event_type.clone(),
                user_id: ev.user_id.clone(),
                user_name: ev.user_name.clone(),
                content: ev.content.clone(),
                gift_id: ev.gift_id.clone(),
                gift_name: ev.gift_name.clone(),
                gift_count: ev.gift_count,
                diamond_count: ev.diamond_count,
                is_alert: ev.is_alert,
                created_at: ev.created_at,
            }));
        }

        let _ = self.writer_tx.try_send(ev);
    }
}

fn matches_keywords(raw_keywords: &str, content: &str) -> bool {
    let trimmed = raw_keywords.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower_content = content.to_lowercase();
    trimmed
        .split(|c: char| c == ',' || c == '，' || c == ';' || c == '；' || c == '\n')
        .map(str::trim)
        .filter(|kw| !kw.is_empty())
        .any(|kw| lower_content.contains(&kw.to_lowercase()))
}

async fn run_batch_writer(db: Arc<Database>, mut rx: mpsc::Receiver<NewLiveEvent>) {
    let mut buf: Vec<NewLiveEvent> = Vec::with_capacity(256);
    let mut flush_tick = tokio::time::interval(Duration::from_secs(1));

    loop {
        tokio::select! {
            maybe_ev = rx.recv() => {
                match maybe_ev {
                    Some(ev) => {
                        buf.push(ev);
                        if buf.len() >= 200 {
                            let batch = std::mem::take(&mut buf);
                            let db_clone = db.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = db_clone.insert_live_events_batch(&batch);
                            }).await;
                        }
                    }
                    None => {
                        if !buf.is_empty() {
                            let batch = std::mem::take(&mut buf);
                            let _ = db.insert_live_events_batch(&batch);
                        }
                        break;
                    }
                }
            }
            _ = flush_tick.tick() => {
                if !buf.is_empty() {
                    let batch = std::mem::take(&mut buf);
                    let db_clone = db.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = db_clone.insert_live_events_batch(&batch);
                    }).await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_matcher_handles_cn_and_en_separators() {
        assert!(matches_keywords("挂号，预约, 价格", "请问怎么预约医生？"));
        assert!(matches_keywords("VIP;优惠", "有vip优惠吗"));
        assert!(!matches_keywords("挂号,预约", "主播讲得真好"));
        assert!(!matches_keywords("", "任意内容"));
    }
}
