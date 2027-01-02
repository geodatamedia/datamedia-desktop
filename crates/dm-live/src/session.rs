//! 统一的直播录制与实时转写会话控制器。
//! 封装自动录制、手动启停、磁盘空间守护、分段无损转 MP4、素材库归档、
//! 实时转写切片推送与飞书/企微/钉钉 Webhook 通知，供抖音与所有其他平台共享。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use dm_db::{now_ms, Database, LiveRecordPrefs, LiveRecordingRow, LiveRoomRow};
use tokio::sync::mpsc;

use crate::douyin::ResolvedRoom;
use crate::hub::{LiveHubEvent, LiveRecordReady};
use crate::platforms::Platform;
use crate::recorder::{
    disk_free_bytes, normalize_record_mode, normalize_record_quality, normalize_transcribe_mode,
    LiveRecorder, RecordStartOptions,
};

#[derive(Debug, Clone)]
pub struct RealtimeStreamRequest {
    pub room_key: String,
    pub anchor_name: String,
    pub title: String,
    pub stream_url: String,
    pub referer: String,
    pub ffmpeg_path: PathBuf,
}

/// 实时流式语音转写接管接口（如内置 TinyASR 秒级实时字幕）。
/// 返回 `true` 表示已接管直播音频流，无需再启动 60 秒音频切片；
/// 返回 `false` 时自动回退到传统 60 秒切片转写。
pub trait RealtimeAsrHandler: Send + Sync {
    fn start_stream(&self, req: RealtimeStreamRequest) -> bool;
    fn stop_stream(&self, room_key: &str);
}

#[derive(Debug, Default)]
pub struct RecordingStateDelta {
    pub recording: bool,
    pub record_path: Option<String>,
    pub warning: Option<String>,
}

pub struct RecordingSession {
    db: Arc<Database>,
    ui_tx: mpsc::UnboundedSender<LiveHubEvent>,
    room_key: String,
    platform: Platform,
    anchor_label: String,
    title: String,
    stream_url: String,
    ffmpeg_path: PathBuf,
    dl_dir: PathBuf,
    prefs: LiveRecordPrefs,
    rec_quality: String,
    seg_minutes: i64,
    tr_mode: String,
    recorder: Option<LiveRecorder>,
    seg_recorder: Option<LiveRecorder>,
    realtime_asr: Option<Arc<dyn RealtimeAsrHandler>>,
    streaming_asr_active: bool,
}

impl RecordingSession {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        db: Arc<Database>,
        ui_tx: mpsc::UnboundedSender<LiveHubEvent>,
        room_key: String,
        row: &LiveRoomRow,
        room: &ResolvedRoom,
        ffmpeg_path: PathBuf,
        dl_dir: PathBuf,
        realtime_asr: Option<Arc<dyn RealtimeAsrHandler>>,
    ) -> (Self, RecordingStateDelta) {
        let platform = Platform::parse(&row.platform);
        let prefs = db.get_live_record_prefs().unwrap_or_default();
        let rec_mode = normalize_record_mode(&row.record_mode);
        let tr_mode = normalize_transcribe_mode(&row.transcribe_mode).to_string();
        let rec_quality = normalize_record_quality(&row.record_quality).to_string();
        let seg_minutes = if row.segment_minutes >= 0 {
            row.segment_minutes
        } else {
            prefs.default_segment_minutes
        };
        let effective_rec_mode = if rec_mode != "none" {
            rec_mode
        } else if tr_mode == "after_live" {
            "audio"
        } else {
            "none"
        };

        let anchor_label = if !room.anchor_name.is_empty() {
            room.anchor_name.clone()
        } else if !room.web_rid.is_empty() {
            room.web_rid.clone()
        } else {
            platform.label().to_string()
        };
        let stream_url = room.select_stream_url(&rec_quality).to_string();

        // 开播 Webhook 推送（飞书 / 企业微信 / 钉钉）
        if prefs.notify_on_live && !prefs.notify_webhook_url.trim().is_empty() {
            let wh = prefs.notify_webhook_url.trim().to_string();
            let link = if row.source_url.starts_with("http") {
                row.source_url.clone()
            } else {
                format!("https://live.douyin.com/{}", room.web_rid)
            };
            let msg = format!(
                "【开播提醒】[{}] {} 已开播\n标题：{}\n链接：{}",
                platform.label(),
                anchor_label,
                if room.title.is_empty() { "直播中" } else { &room.title },
                link
            );
            tokio::spawn(async move { send_webhook_notice(&wh, &msg).await });
        }

        let mut session = Self {
            db,
            ui_tx,
            room_key,
            platform,
            anchor_label,
            title: room.title.clone(),
            stream_url,
            ffmpeg_path,
            dl_dir,
            prefs,
            rec_quality,
            seg_minutes,
            tr_mode,
            recorder: None,
            seg_recorder: None,
            realtime_asr,
            streaming_asr_active: false,
        };

        let mut delta = RecordingStateDelta::default();
        if effective_rec_mode != "none" && !session.stream_url.is_empty() {
            if !session.has_enough_disk() {
                delta.warning = Some(format!(
                    "磁盘剩余空间不足 {} GB，已跳过自动录制",
                    session.prefs.min_free_gb
                ));
            } else if let Some(out_path) = session.spawn_recorder(effective_rec_mode) {
                delta.recording = true;
                delta.record_path = Some(out_path);
            }
        }

        if session.tr_mode == "realtime" && !session.stream_url.is_empty() {
            let _ = session.start_realtime_transcribe();
        }

        (session, delta)
    }

    fn start_realtime_transcribe(&mut self) -> Option<String> {
        if self.streaming_asr_active || self.stream_url.is_empty() {
            return None;
        }
        if let Some(handler) = &self.realtime_asr {
            let req = RealtimeStreamRequest {
                room_key: self.room_key.clone(),
                anchor_name: self.anchor_label.clone(),
                title: self.title.clone(),
                stream_url: self.stream_url.clone(),
                referer: self.platform.referer().to_string(),
                ffmpeg_path: self.ffmpeg_path.clone(),
            };
            if handler.start_stream(req) {
                // 若此前处于 60 秒切片降级模式，无缝升级为 TinyASR 实时流式字幕
                if let Some(mut seg) = self.seg_recorder.take() {
                    seg.stop();
                }
                self.streaming_asr_active = true;
                return None;
            }
        }
        if self.seg_recorder.is_some() {
            return None;
        }
        if !self.has_enough_disk() {
            return Some(format!(
                "磁盘剩余空间不足 {} GB，无法开启边播边转",
                self.prefs.min_free_gb
            ));
        }
        match LiveRecorder::start_segmented_audio(
            &self.ffmpeg_path,
            &self.stream_url,
            &self.dl_dir,
            &self.anchor_label,
            self.platform.referer(),
        ) {
            Ok(seg) => {
                self.seg_recorder = Some(seg);
                None
            }
            Err(e) => Some(format!("开启边播边转失败：{e}")),
        }
    }

    fn stop_realtime_transcribe(&mut self) {
        if self.streaming_asr_active {
            if let Some(handler) = &self.realtime_asr {
                handler.stop_stream(&self.room_key);
            }
            self.streaming_asr_active = false;
        }
        if let Some(mut seg) = self.seg_recorder.take() {
            seg.stop();
            for seg_path in seg.collect_ready_segments(true) {
                self.emit_record_ready(&seg_path, "realtime");
            }
        }
    }

    pub fn has_enough_disk(&self) -> bool {
        let min_bytes = (self.prefs.min_free_gb.max(0) as u64) * 1024 * 1024 * 1024;
        if min_bytes == 0 {
            return true;
        }
        disk_free_bytes(&self.dl_dir)
            .map(|free| free >= min_bytes)
            .unwrap_or(true)
    }

    fn spawn_recorder(&mut self, mode: &str) -> Option<String> {
        let opts = RecordStartOptions {
            mode: mode.to_string(),
            quality: self.rec_quality.clone(),
            segment_minutes: self.seg_minutes,
            safe_ts_remux: self.prefs.safe_ts_remux,
            referer: self.platform.referer().to_string(),
        };
        match LiveRecorder::start_with_options(
            &self.ffmpeg_path,
            &self.stream_url,
            &self.dl_dir,
            &self.anchor_label,
            &opts,
        ) {
            Ok(rec) => {
                let out_str = rec.output_path.display().to_string();
                self.recorder = Some(rec);
                Some(out_str)
            }
            Err(e) => {
                if cfg!(debug_assertions) {
                    eprintln!("[dm-live] recorder start failed: {e}");
                }
                None
            }
        }
    }

    /// 响应用户在前端独立点击「开始/停止录制」按钮。
    pub fn apply_manual_toggle(&mut self, req_mode: &str) -> RecordingStateDelta {
        if req_mode == "none" {
            let last_path = self.stop_and_archive_main_recorder();
            RecordingStateDelta {
                recording: false,
                record_path: last_path,
                warning: None,
            }
        } else if self.recorder.is_none() && !self.stream_url.is_empty() {
            if !self.has_enough_disk() {
                return RecordingStateDelta {
                    recording: false,
                    record_path: None,
                    warning: Some(format!(
                        "磁盘剩余空间不足 {} GB，无法开启录制",
                        self.prefs.min_free_gb
                    )),
                };
            }
            let out = self.spawn_recorder(req_mode);
            RecordingStateDelta {
                recording: out.is_some(),
                record_path: out,
                warning: None,
            }
        } else {
            RecordingStateDelta {
                recording: self.recorder.is_some(),
                record_path: None,
                warning: None,
            }
        }
    }

    /// 同步直播间运行中修改的「语音转文本」配置（如直播中切换为「边播边转」立即生效）。
    pub fn sync_transcribe_mode(&mut self, desired_mode: &str) -> Option<String> {
        let desired = normalize_transcribe_mode(desired_mode);
        self.tr_mode = desired.to_string();

        if desired == "realtime" {
            return self.start_realtime_transcribe();
        } else {
            self.stop_realtime_transcribe();
        }
        None
    }

    pub fn is_recording(&self) -> bool {
        self.recorder.is_some()
    }

    /// 检查主录制进程是否仍在运行；若运行中返回 `Some((已录秒数, 已写字节))`。
    /// 若进程意外退出返回 `Err(())` 以便轮询型平台触发重新探测。
    pub fn poll_telemetry(&mut self) -> Result<Option<(u64, u64)>, ()> {
        let Some(rec) = self.recorder.as_mut() else {
            return Ok(None);
        };
        if !rec.is_running() {
            return Err(());
        }
        Ok(Some(rec.telemetry()))
    }

    /// 定期检查磁盘空间保护、收集已完成分段并推送实时转写切片。
    /// 若因磁盘不足自动停止，返回告警文案。
    pub fn tick_maintenance(&mut self) -> Option<String> {
        let mut disk_warning = None;
        if self.recorder.is_some() && !self.has_enough_disk() {
            self.stop_and_archive_main_recorder();
            disk_warning = Some(format!(
                "磁盘剩余空间不足 {} GB，已自动停止录制",
                self.prefs.min_free_gb
            ));
        } else if let Some(rec) = self.recorder.as_mut() {
            let ready = rec.collect_ready_segments(false);
            let mode = rec.mode.clone();
            let quality = rec.quality.clone();
            let started_at = rec.started_at_ms;
            let est_dur = (self.seg_minutes.max(1) * 60) as i64;
            for p in ready {
                save_finished_recording(
                    &self.db,
                    &self.room_key,
                    &self.anchor_label,
                    &self.title,
                    &p,
                    &mode,
                    &quality,
                    est_dur,
                    started_at,
                );
                if self.tr_mode == "after_live" {
                    self.emit_record_ready(&p, "after_live");
                }
            }
        }

        if let Some(seg) = self.seg_recorder.as_mut() {
            for seg_path in seg.collect_ready_segments(false) {
                self.emit_record_ready(&seg_path, "realtime");
            }
        }

        disk_warning
    }

    /// 会话结束时优雅停录、无损封装所有未完结分段、触发下播转文本与下播通知。
    pub fn finish(mut self, stream_ended: bool) -> Option<String> {
        let mut finished_paths = Vec::new();
        if let Some(mut rec) = self.recorder.take() {
            rec.stop();
            let dur = rec.started_instant.elapsed().as_secs() as i64;
            let started_at = rec.started_at_ms;
            let mode = rec.mode.clone();
            let quality = rec.quality.clone();
            let paths = rec.collect_ready_segments(true);
            for p in &paths {
                save_finished_recording(
                    &self.db,
                    &self.room_key,
                    &self.anchor_label,
                    &self.title,
                    p,
                    &mode,
                    &quality,
                    dur,
                    started_at,
                );
            }
            finished_paths = paths;
        }

        self.stop_realtime_transcribe();

        if self.tr_mode == "after_live" {
            for path in &finished_paths {
                if std::fs::metadata(path).map(|m| m.len() > 2048).unwrap_or(false) {
                    self.emit_record_ready(path, "after_live");
                }
            }
        }

        if stream_ended
            && self.prefs.notify_on_end
            && !self.prefs.notify_webhook_url.trim().is_empty()
        {
            let wh = self.prefs.notify_webhook_url.trim().to_string();
            let msg = format!(
                "【下播提醒】[{}] {} 已下播{}",
                self.platform.label(),
                self.anchor_label,
                if !finished_paths.is_empty() {
                    format!("，已保存 {} 个录制文件", finished_paths.len())
                } else {
                    String::new()
                }
            );
            tokio::spawn(async move { send_webhook_notice(&wh, &msg).await });
        }

        finished_paths.last().map(|p| p.display().to_string())
    }

    fn stop_and_archive_main_recorder(&mut self) -> Option<String> {
        let mut rec = self.recorder.take()?;
        rec.stop();
        let dur = rec.started_instant.elapsed().as_secs() as i64;
        let started_at = rec.started_at_ms;
        let mode = rec.mode.clone();
        let quality = rec.quality.clone();
        let finished = rec.collect_ready_segments(true);
        for p in &finished {
            save_finished_recording(
                &self.db,
                &self.room_key,
                &self.anchor_label,
                &self.title,
                p,
                &mode,
                &quality,
                dur,
                started_at,
            );
        }
        finished.last().map(|p| p.display().to_string())
    }

    fn emit_record_ready(&self, path: &std::path::Path, mode: &str) {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(if mode == "realtime" { "实时片段" } else { "直播录制" })
            .to_string();
        let title = if mode == "realtime" {
            format!("{} · {stem}", self.anchor_label)
        } else {
            stem
        };
        let _ = self.ui_tx.send(LiveHubEvent::RecordReady(LiveRecordReady {
            room_key: self.room_key.clone(),
            anchor_name: self.anchor_label.clone(),
            title,
            file_path: path.display().to_string(),
            mode: mode.to_string(),
        }));
    }
}

impl Drop for RecordingSession {
    fn drop(&mut self) {
        if self.streaming_asr_active {
            if let Some(handler) = &self.realtime_asr {
                handler.stop_stream(&self.room_key);
            }
            self.streaming_asr_active = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn save_finished_recording(
    db: &Database,
    room_key: &str,
    anchor_name: &str,
    title: &str,
    path: &std::path::Path,
    record_mode: &str,
    quality: &str,
    duration_sec: i64,
    started_at: i64,
) {
    let file_size = std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
    if file_size <= 2048 {
        return;
    }
    let ended_at = now_ms();
    let suffix = crate::next_u64() as u32;
    let row = LiveRecordingRow {
        id: format!("rec-{ended_at}-{suffix:08x}"),
        room_key: room_key.to_string(),
        anchor_name: anchor_name.to_string(),
        title: if title.trim().is_empty() {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("直播录制")
                .to_string()
        } else {
            title.to_string()
        },
        file_path: path.display().to_string(),
        record_mode: record_mode.to_string(),
        quality: quality.to_string(),
        duration_sec: duration_sec.max(1),
        file_size,
        status: "completed".into(),
        started_at,
        ended_at,
    };
    let _ = db.upsert_live_recording(&row);
}

/// 发送飞书 / 企业微信 / 钉钉 Webhook 文本通知（自动识别格式，返回详细错误供测试按钮反馈）。
pub async fn send_webhook_notice_result(url: &str, text: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("请输入以 http:// 或 https:// 开头的 Webhook 地址".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
    let lower = trimmed.to_ascii_lowercase();
    let payload = if lower.contains("feishu.cn") || lower.contains("larksuite.com") {
        serde_json::json!({
            "msg_type": "text",
            "content": { "text": text }
        })
    } else {
        serde_json::json!({
            "msgtype": "text",
            "text": { "content": text }
        })
    };
    let resp = client
        .post(trimmed)
        .header("Content-Type", "application/json")
        .body(payload.to_string())
        .send()
        .await
        .map_err(|e| format!("请求失败: {e}"))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("Webhook 返回 HTTP {}: {}", status.as_u16(), body.chars().take(120).collect::<String>()));
    }
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
        let code = json
            .get("code")
            .or_else(|| json.get("errcode"))
            .or_else(|| json.get("StatusCode"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        if code != 0 {
            let msg = json
                .get("msg")
                .or_else(|| json.get("errmsg"))
                .or_else(|| json.get("StatusMessage"))
                .and_then(|v| v.as_str())
                .unwrap_or("未知错误");
            return Err(format!("群机器人拒绝推送（{code}）：{msg}"));
        }
    }
    Ok(())
}

/// 静默发送飞书 / 企业微信 / 钉钉 Webhook 文本通知。
pub(crate) async fn send_webhook_notice(url: &str, text: &str) {
    let _ = send_webhook_notice_result(url, text).await;
}
