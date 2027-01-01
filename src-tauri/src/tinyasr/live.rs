//! 直播「边播边转」实时流式字幕引擎：
//! - 实现 `dm_live::RealtimeAsrHandler`，当用户选择 TinyASR 且模型就绪时自动接管直播流；
//! - ffmpeg 直接从直播流抽取 16kHz f32le PCM 喂入 `tinyasr::Session`，秒级推送 `live://asr-caption`；
//! - 实时落盘到 SQLite 单条 `TranscribeTaskRow`（无需每分钟裂变任务），下播自动归档为已完成。

use std::io::Read;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dm_db::{now_ms, Database, TranscribeTaskRow};
use dm_live::douyin::DEFAULT_UA;
use dm_live::{RealtimeAsrHandler, RealtimeStreamRequest};
use tauri::{AppHandle, Emitter};

use crate::whisper::runner::build_hidden_command;

use super::config::{
    effective_threads, get_status, load_config, resolve_language_for_model, tinyasr_models_dir,
    vad_model_path,
};
use super::runner::{format_words_to_text, group_words_to_segments};
use super::types::{LiveAsrCaptionEvent, TinyAsrManagerState};

pub struct TinyAsrLiveHandler {
    app: AppHandle,
    db: Arc<Database>,
    state: Arc<TinyAsrManagerState>,
}

impl TinyAsrLiveHandler {
    pub fn new(app: AppHandle, db: Arc<Database>, state: Arc<TinyAsrManagerState>) -> Self {
        Self { app, db, state }
    }
}

fn current_hhmm_cn() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cn = secs + 8 * 3600;
    let rem = cn % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    format!("{h:02}:{m:02}")
}

impl RealtimeAsrHandler for TinyAsrLiveHandler {
    fn start_stream(&self, req: RealtimeStreamRequest) -> bool {
        // 仅当用户当前引擎选择了 TinyASR 且模型已下载就绪时接管；否则返回 false 回退到 60 秒切片
        let whisper_cfg = crate::whisper::load_config();
        if whisper_cfg.provider != "tinyasr" {
            return false;
        }
        let Ok(status) = get_status() else {
            return false;
        };
        if !status.ready {
            return false;
        }

        let stop_flag = self.state.register_live_stop(&req.room_key);
        let app = self.app.clone();
        let db = self.db.clone();
        let state = self.state.clone();

        let _ = std::thread::Builder::new()
            .name(format!("tinyasr-live-{}", req.room_key))
            .spawn(move || {
                run_live_stream_loop(app, db, state, req, stop_flag);
            });
        true
    }

    fn stop_stream(&self, room_key: &str) {
        self.state.stop_live_room(room_key);
    }
}

fn emit_caption(app: &AppHandle, state: &TinyAsrManagerState, ev: LiveAsrCaptionEvent) {
    state.set_live_snapshot(ev.clone());
    let _ = app.emit("live://asr-caption", &ev);
}

fn run_live_stream_loop(
    app: AppHandle,
    db: Arc<Database>,
    state: Arc<TinyAsrManagerState>,
    req: RealtimeStreamRequest,
    stop_flag: Arc<AtomicBool>,
) {
    let cfg = load_config();
    let asr_path = match tinyasr_models_dir() {
        Ok(dir) => dir.join(&cfg.active_model),
        Err(e) => {
            emit_caption(
                &app,
                &state,
                LiveAsrCaptionEvent {
                    room_key: req.room_key.clone(),
                    task_id: String::new(),
                    anchor_name: req.anchor_name.clone(),
                    active: false,
                    committed_segments: vec![],
                    partial_text: String::new(),
                    duration_sec: 0,
                    error: Some(e),
                },
            );
            state.clear_live_stop_if_same(&req.room_key, &stop_flag);
            return;
        }
    };
    let vad_path = match vad_model_path() {
        Ok(p) => p,
        Err(e) => {
            emit_caption(
                &app,
                &state,
                LiveAsrCaptionEvent {
                    room_key: req.room_key.clone(),
                    task_id: String::new(),
                    anchor_name: req.anchor_name.clone(),
                    active: false,
                    committed_segments: vec![],
                    partial_text: String::new(),
                    duration_sec: 0,
                    error: Some(e),
                },
            );
            state.clear_live_stop_if_same(&req.room_key, &stop_flag);
            return;
        }
    };

    let threads = effective_threads(&cfg).min(2);
    let models = match state.get_or_load_models(&asr_path, &vad_path, threads) {
        Ok(m) => m,
        Err(e) => {
            emit_caption(
                &app,
                &state,
                LiveAsrCaptionEvent {
                    room_key: req.room_key.clone(),
                    task_id: String::new(),
                    anchor_name: req.anchor_name.clone(),
                    active: false,
                    committed_segments: vec![],
                    partial_text: String::new(),
                    duration_sec: 0,
                    error: Some(e),
                },
            );
            state.clear_live_stop_if_same(&req.room_key, &stop_flag);
            return;
        }
    };

    let lang = resolve_language_for_model(&models, &cfg.language);
    let mut session = match tinyasr::Session::new(
        &models,
        &lang,
        tinyasr::Options {
            beam: 1,
            low_cpu: true,
            ..Default::default()
        },
    ) {
        Ok(s) => s,
        Err(e) => {
            emit_caption(
                &app,
                &state,
                LiveAsrCaptionEvent {
                    room_key: req.room_key.clone(),
                    task_id: String::new(),
                    anchor_name: req.anchor_name.clone(),
                    active: false,
                    committed_segments: vec![],
                    partial_text: String::new(),
                    duration_sec: 0,
                    error: Some(format!("初始化实时字幕会话失败：{e}")),
                },
            );
            state.clear_live_stop_if_same(&req.room_key, &stop_flag);
            return;
        }
    };

    let now = now_ms();
    let task_id = format!("tr-live-{now}");
    let title = format!("{} · 实时口播 {}", req.anchor_name, current_hhmm_cn());
    let init_row = TranscribeTaskRow {
        id: task_id.clone(),
        source_type: "live".to_string(),
        source_ref: req.room_key.clone(),
        title,
        file_path: String::new(),
        duration_sec: 0,
        status: "transcribing".to_string(),
        percent: 10,
        transcript: String::new(),
        segments_json: "[]".to_string(),
        error: None,
        created_at: now,
        updated_at: now,
    };
    let _ = db.insert_transcribe_task(&init_row);
    let _ = app.emit("transcribe://live-updated", &task_id);

    emit_caption(
        &app,
        &state,
        LiveAsrCaptionEvent {
            room_key: req.room_key.clone(),
            task_id: task_id.clone(),
            anchor_name: req.anchor_name.clone(),
            active: true,
            committed_segments: vec![],
            partial_text: String::new(),
            duration_sec: 0,
            error: None,
        },
    );

    let ref_header = if req.referer.trim().is_empty() {
        "Referer: https://live.douyin.com/\r\n".to_string()
    } else {
        format!("Referer: {}\r\n", req.referer.trim())
    };

    let mut cmd = build_hidden_command(&req.ffmpeg_path);
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-user_agent")
        .arg(DEFAULT_UA)
        .arg("-headers")
        .arg(&ref_header)
        .arg("-reconnect")
        .arg("1")
        .arg("-reconnect_streamed")
        .arg("1")
        .arg("-reconnect_delay_max")
        .arg("5")
        .arg("-i")
        .arg(&req.stream_url)
        .arg("-vn")
        .arg("-ac")
        .arg("1")
        .arg("-ar")
        .arg(tinyasr::SAMPLE_RATE.to_string())
        .arg("-f")
        .arg("f32le")
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let err_msg = format!("启动实时音频拉流失败：{e}");
            let _ = db.update_transcribe_task(&task_id, "failed", 0, None, None, None, Some(&err_msg));
            let _ = app.emit("transcribe://live-updated", &task_id);
            emit_caption(
                &app,
                &state,
                LiveAsrCaptionEvent {
                    room_key: req.room_key.clone(),
                    task_id,
                    anchor_name: req.anchor_name.clone(),
                    active: false,
                    committed_segments: vec![],
                    partial_text: String::new(),
                    duration_sec: 0,
                    error: Some(err_msg),
                },
            );
            state.clear_live_stop_if_same(&req.room_key, &stop_flag);
            return;
        }
    };

    let mut stdout = match child.stdout.take() {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            state.clear_live_stop_if_same(&req.room_key, &stop_flag);
            return;
        }
    };

    // 守护线程：一旦 stop_flag 置 true，立即终止 ffmpeg，解除 stdout.read 阻塞
    let child_arc = Arc::new(Mutex::new(Some(child)));
    let stop_watcher = stop_flag.clone();
    let child_for_watcher = child_arc.clone();
    let watcher_done = Arc::new(AtomicBool::new(false));
    let watcher_done_clone = watcher_done.clone();
    let _ = std::thread::Builder::new()
        .name("tinyasr-live-watch".to_string())
        .spawn(move || {
            while !watcher_done_clone.load(Ordering::Relaxed) {
                if stop_watcher.load(Ordering::Relaxed) {
                    if let Ok(mut guard) = child_for_watcher.lock() {
                        if let Some(c) = guard.as_mut() {
                            let _ = c.kill();
                        }
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        });

    let mut committed_words: Vec<tinyasr::Word> = Vec::new();
    let mut cached_segments = Vec::new();
    let mut partial_text = String::new();
    let mut byte_buf = vec![0u8; 8000 * 4]; // 约 500ms 音频块，降低调度开销
    let mut leftover: Vec<u8> = Vec::with_capacity(4);
    let mut pcm_chunk: Vec<f32> = Vec::with_capacity(8000);
    let mut total_samples: u64 = 0;
    let mut last_partial_emit = Instant::now() - Duration::from_secs(1);
    let mut last_db_persist = Instant::now() - Duration::from_secs(10);

    let persist_and_emit = |segs: &[super::types::LiveAsrSegment],
                            partial: &str,
                            active: bool,
                            samples: u64,
                            persist_db: bool| {
        let dur_sec = (samples / tinyasr::SAMPLE_RATE as u64) as i64;
        if persist_db {
            let text = segs
                .iter()
                .map(|s| s.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let segs_json = serde_json::to_string(segs).unwrap_or_else(|_| "[]".to_string());
            let status_str = if active { "transcribing" } else { "completed" };
            let pct = if active { 50 } else { 100 };
            let final_text = if !active && text.is_empty() {
                "直播已结束，未检测到有效语音内容。".to_string()
            } else {
                text
            };
            let _ = db.update_transcribe_task(
                &task_id,
                status_str,
                pct,
                Some(dur_sec),
                Some(&final_text),
                Some(&segs_json),
                None,
            );
            let _ = app.emit("transcribe://live-updated", &task_id);
        }
        emit_caption(
            &app,
            &state,
            LiveAsrCaptionEvent {
                room_key: req.room_key.clone(),
                task_id: task_id.clone(),
                anchor_name: req.anchor_name.clone(),
                active,
                committed_segments: segs.to_vec(),
                partial_text: partial.to_string(),
                duration_sec: dur_sec,
                error: None,
            },
        );
    };

    while !stop_flag.load(Ordering::Relaxed) {
        let n = match stdout.read(&mut byte_buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };

        let mut slice = &byte_buf[..n];
        pcm_chunk.clear();

        if !leftover.is_empty() {
            let need = 4 - leftover.len();
            if slice.len() >= need {
                leftover.extend_from_slice(&slice[..need]);
                pcm_chunk.push(f32::from_le_bytes([
                    leftover[0],
                    leftover[1],
                    leftover[2],
                    leftover[3],
                ]));
                leftover.clear();
                slice = &slice[need..];
            } else {
                leftover.extend_from_slice(slice);
                continue;
            }
        }

        let full_bytes = (slice.len() / 4) * 4;
        for chunk in slice[..full_bytes].chunks_exact(4) {
            pcm_chunk.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        if full_bytes < slice.len() {
            leftover.extend_from_slice(&slice[full_bytes..]);
        }

        if pcm_chunk.is_empty() {
            continue;
        }
        total_samples += pcm_chunk.len() as u64;

        let mut committed_changed = false;
        let mut partial_changed = false;

        for ev in session.push(&pcm_chunk) {
            match ev {
                tinyasr::Event::Commit(words) => {
                    if !words.is_empty() {
                        committed_words.extend(words);
                        partial_text.clear();
                        committed_changed = true;
                    }
                }
                tinyasr::Event::Replace(words) => {
                    committed_words = words;
                    partial_text.clear();
                    committed_changed = true;
                }
                tinyasr::Event::Partial { open, tail } => {
                    let mut combined = Vec::with_capacity(open.len() + tail.len());
                    combined.extend(open);
                    combined.extend(tail);
                    let next_partial = format_words_to_text(&combined);
                    if next_partial != partial_text {
                        partial_text = next_partial;
                        partial_changed = true;
                    }
                }
                tinyasr::Event::Eou { .. } => {}
            }
        }

        if committed_changed {
            cached_segments = group_words_to_segments(&committed_words);
            last_partial_emit = Instant::now();
            let should_persist = last_db_persist.elapsed() >= Duration::from_secs(3);
            if should_persist {
                last_db_persist = Instant::now();
            }
            persist_and_emit(&cached_segments, &partial_text, true, total_samples, should_persist);
        } else if partial_changed && last_partial_emit.elapsed() >= Duration::from_millis(450) {
            last_partial_emit = Instant::now();
            persist_and_emit(&cached_segments, &partial_text, true, total_samples, false);
        }
    }

    watcher_done.store(true, Ordering::Relaxed);
    if let Ok(mut guard) = child_arc.lock() {
        if let Some(mut c) = guard.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    // 刷出会话尾部未提交的词
    for ev in session.finish() {
        match ev {
            tinyasr::Event::Commit(words) => committed_words.extend(words),
            tinyasr::Event::Replace(words) => committed_words = words,
            _ => {}
        }
    }

    cached_segments = group_words_to_segments(&committed_words);
    persist_and_emit(&cached_segments, "", false, total_samples, true);
    state.clear_live_stop_if_same(&req.room_key, &stop_flag);
}
