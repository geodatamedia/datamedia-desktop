//! TinyASR 离线音视频转写：ffmpeg 管道直出 16kHz f32le PCM + Transcription 全上下文推理 + 中文友好断句。

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use tauri::{AppHandle, Emitter};

use crate::merge::resolve_ffmpeg;
use crate::whisper::runner::build_hidden_command;
use crate::whisper::types::{LocalTranscribeResult, WhisperTranscribeProgress};

use super::config::{
    effective_threads, load_config, resolve_language_for_model, tinyasr_models_dir, vad_model_path,
};
use super::types::{LiveAsrSegment, TinyAsrManagerState};

fn emit_progress(app: &AppHandle, task_id: &str, percent: i64) {
    let _ = app.emit(
        "whisper://transcribe-progress",
        &WhisperTranscribeProgress {
            task_id: task_id.to_string(),
            percent,
        },
    );
}

/// 将 `tinyasr::Word` 切片按其 `join` 标记还原为自然文本（中文无多余空格，英文词间保留空格）。
pub fn format_words_to_text(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for w in words {
        let t = w.text.as_str();
        if t.is_empty() {
            continue;
        }
        if !out.is_empty() && !w.join && !out.ends_with(['\n', ' ', '（', '(', '“', '「', '《']) {
            out.push(' ');
        }
        out.push_str(t);
    }
    out.trim().to_string()
}

fn ends_sentence(text: &str) -> bool {
    let trimmed = text.trim_end_matches(['"', '\'', '”', '’', '」', '』', '）', ')']);
    trimmed.ends_with(['。', '！', '？', '.', '!', '?', '；', ';', '\n'])
}

/// 将带词级时间戳的 `Word` 列表聚合成适合时间轴预览与 SRT 导出的可读字幕分段。
pub fn group_words_to_segments(words: &[tinyasr::Word]) -> Vec<LiveAsrSegment> {
    let mut segments = Vec::new();
    let mut cur_words: Vec<&tinyasr::Word> = Vec::new();
    let mut cur_chars: usize = 0;

    let flush = |cur: &mut Vec<&tinyasr::Word>, out: &mut Vec<LiveAsrSegment>| {
        if cur.is_empty() {
            return;
        }
        let start = cur.first().map(|w| w.start as f64).unwrap_or(0.0);
        let end = cur.last().map(|w| w.end as f64).unwrap_or(start);
        let owned: Vec<tinyasr::Word> = cur.iter().map(|w| (*w).clone()).collect();
        let text = format_words_to_text(&owned);
        cur.clear();
        if !text.is_empty() {
            out.push(LiveAsrSegment {
                start: (start * 100.0).round() / 100.0,
                end: (end.max(start) * 100.0).round() / 100.0,
                text,
            });
        }
    };

    for w in words {
        if let Some(prev) = cur_words.last() {
            let gap = (w.start - prev.end).max(0.0);
            if gap > 0.85 {
                flush(&mut cur_words, &mut segments);
                cur_chars = 0;
            }
        }
        let w_chars = w.text.chars().count();
        cur_words.push(w);
        cur_chars += w_chars;

        let span = cur_words
            .last()
            .zip(cur_words.first())
            .map(|(l, f)| (l.end - f.start).max(0.0))
            .unwrap_or(0.0);

        let should_break = ends_sentence(&w.text)
            || (cur_chars >= 28 && w.text.ends_with(['，', ',', '、', '：', ':']))
            || cur_chars >= 42
            || span >= 12.0;

        if should_break {
            flush(&mut cur_words, &mut segments);
            cur_chars = 0;
        }
    }

    flush(&mut cur_words, &mut segments);
    segments
}

fn resolve_ffprobe(ffmpeg: &Path) -> PathBuf {
    let probe_name = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    if let Some(parent) = ffmpeg.parent() {
        let sibling = parent.join(probe_name);
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from(probe_name)
}

fn probe_duration_sec(ffmpeg: &Path, input: &Path) -> Option<f64> {
    let ffprobe = resolve_ffprobe(ffmpeg);
    let out = build_hidden_command(&ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(input)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    s.trim().parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0)
}

/// 使用内置 TinyASR 对任意本地音视频文件执行离线高精度语音转文本。
pub async fn run_offline_transcribe(
    app: AppHandle,
    state: Arc<TinyAsrManagerState>,
    task_id: String,
    input_path: String,
) -> Result<LocalTranscribeResult, String> {
    let _permit = state
        .offline_semaphore()
        .acquire_owned()
        .await
        .map_err(|_| "转写调度器不可用".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        run_offline_blocking(&app, &state, &task_id, &input_path)
    })
    .await
    .map_err(|e| format!("TinyASR 推理线程异常：{e}"))?
}

fn run_offline_blocking(
    app: &AppHandle,
    state: &TinyAsrManagerState,
    task_id: &str,
    input_path: &str,
) -> Result<LocalTranscribeResult, String> {
    let cfg = load_config();
    if cfg.active_model.trim().is_empty() {
        return Err("尚未下载 TinyASR 模型，请前往「转录引擎设置」一键下载中文模型（约 35 MB）".to_string());
    }
    let asr_path = tinyasr_models_dir()?.join(&cfg.active_model);
    if !asr_path.is_file() {
        return Err(format!(
            "TinyASR 模型文件 {} 不存在，请前往「转录引擎设置」重新下载",
            cfg.active_model
        ));
    }
    let vad_path = vad_model_path()?;
    if !vad_path.is_file() {
        return Err("缺少 Silero VAD 组件，请前往「转录引擎设置」重新下载模型".to_string());
    }

    let input = PathBuf::from(input_path);
    if !input.is_file() {
        return Err(format!("找不到音视频文件：{}", input.display()));
    }

    emit_progress(app, task_id, 15);

    let threads = effective_threads(&cfg);
    let models = state.get_or_load_models(&asr_path, &vad_path, threads)?;
    let lang = resolve_language_for_model(&models, &cfg.language);

    let ffmpeg = resolve_ffmpeg();
    let total_dur = probe_duration_sec(&ffmpeg, &input);

    emit_progress(app, task_id, 22);

    let mut child = build_hidden_command(&ffmpeg)
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(&input)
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
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 ffmpeg 解码音频失败：{e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 ffmpeg 音频输出管道".to_string())?;

    let mut tr = tinyasr::Transcription::new(&models, &lang, tinyasr::DEFAULT_BEAM)
        .map_err(|e| format!("初始化 TinyASR 识别器失败：{e}"))?;

    let mut all_words: Vec<tinyasr::Word> = Vec::new();
    let mut byte_buf = vec![0u8; 16_000 * 4]; // 每次读约 1 秒 PCM
    let mut leftover: Vec<u8> = Vec::with_capacity(4);
    let mut pcm_chunk: Vec<f32> = Vec::with_capacity(16_000);
    let mut total_samples: u64 = 0;
    let mut last_percent: i64 = 22;

    loop {
        let n = stdout
            .read(&mut byte_buf)
            .map_err(|e| format!("读取音频流失败：{e}"))?;
        if n == 0 {
            break;
        }

        let mut slice = &byte_buf[..n];
        pcm_chunk.clear();

        if !leftover.is_empty() {
            let need = 4 - leftover.len();
            if slice.len() >= need {
                leftover.extend_from_slice(&slice[..need]);
                let sample = f32::from_le_bytes([
                    leftover[0],
                    leftover[1],
                    leftover[2],
                    leftover[3],
                ]);
                pcm_chunk.push(sample);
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

        if !pcm_chunk.is_empty() {
            total_samples += pcm_chunk.len() as u64;
            tr.push(&pcm_chunk);
            for piece in tr.by_ref() {
                all_words.extend(piece);
            }

            if let Some(dur) = total_dur {
                let processed_sec = total_samples as f64 / tinyasr::SAMPLE_RATE as f64;
                let ratio = (processed_sec / dur).clamp(0.0, 1.0);
                let pct = 22 + (ratio * 70.0) as i64;
                if pct > last_percent {
                    last_percent = pct.min(92);
                    emit_progress(app, task_id, last_percent);
                }
            }
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("等待 ffmpeg 结束失败：{e}"))?;
    if !status.success() {
        let mut err_text = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut err_text);
        }
        return Err(format!(
            "音频解码失败：{}",
            if err_text.trim().is_empty() {
                "请检查文件是否损坏".to_string()
            } else {
                err_text.trim().to_string()
            }
        ));
    }

    emit_progress(app, task_id, 94);
    tr.finish();
    for piece in tr {
        all_words.extend(piece);
    }

    let segments = group_words_to_segments(&all_words);
    let text = segments
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let segments_json =
        serde_json::to_string(&segments).unwrap_or_else(|_| "[]".to_string());
    let duration_sec = total_dur
        .map(|d| d.round() as i64)
        .unwrap_or_else(|| (total_samples / tinyasr::SAMPLE_RATE as u64) as i64)
        .max(0);

    Ok(LocalTranscribeResult {
        text,
        segments_json,
        duration_sec,
    })
}
