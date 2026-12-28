//! 本地 Whisper 离线转写执行：ffmpeg 抽音 + whisper-cli 推理 + JSON 结果解析。

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use tauri::{AppHandle, Emitter};

use crate::merge::resolve_ffmpeg;

use super::config::{load_config, resolve_whisper_binary, whisper_models_dir};
use super::types::{LocalTranscribeResult, WhisperTranscribeProgress};

pub(crate) fn build_hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn unique_stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn parse_progress_percent(line: &str) -> Option<i64> {
    let idx = line.find("progress =")?;
    let rest = &line[idx + "progress =".len()..];
    let num_str: String = rest
        .chars()
        .skip_while(|c| c.is_whitespace())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num_str.parse::<i64>().ok().map(|v| v.clamp(0, 100))
}

#[derive(Debug, Deserialize)]
struct WhisperJsonOutput {
    #[serde(default)]
    transcription: Vec<WhisperJsonSegment>,
}

#[derive(Debug, Deserialize)]
struct WhisperJsonSegment {
    #[serde(default)]
    offsets: WhisperJsonOffsets,
    #[serde(default)]
    text: String,
}

#[derive(Debug, Default, Deserialize)]
struct WhisperJsonOffsets {
    #[serde(default)]
    from: i64,
    #[serde(default)]
    to: i64,
}

fn emit_progress(app: &AppHandle, task_id: &str, percent: i64) {
    let _ = app.emit(
        "whisper://transcribe-progress",
        &WhisperTranscribeProgress {
            task_id: task_id.to_string(),
            percent,
        },
    );
}

/// 使用本地 whisper-cli 对任意音视频文件执行离线语音转文本
pub fn run_local_transcribe(
    app: &AppHandle,
    task_id: &str,
    input_path: &str,
) -> Result<LocalTranscribeResult, String> {
    let cfg = load_config();
    let Some((whisper_bin, _)) = resolve_whisper_binary(&cfg) else {
        return Err("尚未安装本地 Whisper 引擎，请前往「转录引擎与 Whisper 安装」一键安装".to_string());
    };

    if cfg.active_model.trim().is_empty() {
        return Err("尚未下载本地 Whisper 模型，请前往「转录引擎与 Whisper 安装」下载模型".to_string());
    }
    let model_path = whisper_models_dir()?.join(&cfg.active_model);
    if !model_path.is_file() {
        return Err(format!(
            "模型文件 {} 不存在，请前往「转录引擎与 Whisper 安装」重新下载或切换模型",
            cfg.active_model
        ));
    }

    let input = PathBuf::from(input_path);
    if !input.is_file() {
        return Err(format!("找不到音视频文件：{}", input.display()));
    }

    let stamp = unique_stamp();
    let wav_path = std::env::temp_dir().join(format!("dm-whisper-{stamp}.wav"));
    let out_prefix = std::env::temp_dir().join(format!("dm-whisper-out-{stamp}"));
    let json_path = PathBuf::from(format!("{}.json", out_prefix.display()));

    emit_progress(app, task_id, 15);

    let ffmpeg = resolve_ffmpeg();
    let mut ff = build_hidden_command(&ffmpeg);
    ff.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(&input)
        .arg("-vn")
        .arg("-ac")
        .arg("1")
        .arg("-ar")
        .arg("16000")
        .arg("-c:a")
        .arg("pcm_s16le")
        .arg(&wav_path);

    let ff_out = ff
        .output()
        .map_err(|e| format!("启动 ffmpeg 提取音频失败：{e}"))?;
    if !ff_out.status.success() {
        let _ = fs::remove_file(&wav_path);
        let stderr = String::from_utf8_lossy(&ff_out.stderr).trim().to_string();
        return Err(format!("提取音频失败：{stderr}"));
    }

    emit_progress(app, task_id, 25);

    let mut cmd = build_hidden_command(&whisper_bin);
    if let Some(parent) = whisper_bin.parent() {
        cmd.current_dir(parent);
        #[cfg(target_os = "linux")]
        {
            let existing = std::env::var("LD_LIBRARY_PATH").unwrap_or_default();
            let next = if existing.is_empty() {
                parent.display().to_string()
            } else {
                format!("{}:{existing}", parent.display())
            };
            cmd.env("LD_LIBRARY_PATH", next);
        }
        #[cfg(target_os = "macos")]
        {
            let existing = std::env::var("DYLD_LIBRARY_PATH").unwrap_or_default();
            let next = if existing.is_empty() {
                parent.display().to_string()
            } else {
                format!("{}:{existing}", parent.display())
            };
            cmd.env("DYLD_LIBRARY_PATH", next);
        }
        #[cfg(target_os = "windows")]
        {
            let existing = std::env::var("PATH").unwrap_or_default();
            let next = if existing.is_empty() {
                parent.display().to_string()
            } else {
                format!("{};{existing}", parent.display())
            };
            cmd.env("PATH", next);
        }
    }
    cmd.arg("-m")
        .arg(&model_path)
        .arg("-f")
        .arg(&wav_path)
        .arg("-l")
        .arg(cfg.language.trim())
        .arg("-oj")
        .arg("-of")
        .arg(&out_prefix)
        .arg("--print-progress")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    if cfg.language == "zh" {
        cmd.arg("--prompt")
            .arg("以下是普通话的句子，请使用简体中文和规范标点输出。");
    }

    let mut child = cmd.spawn().map_err(|e| {
        let _ = fs::remove_file(&wav_path);
        format!("启动 whisper-cli 失败：{e}")
    })?;

    let mut last_err_line = String::new();
    if let Some(stderr) = child.stderr.take() {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(p) = parse_progress_percent(&line) {
                let mapped = 25 + ((p * 70) / 100);
                emit_progress(app, task_id, mapped.min(95));
            } else if !line.trim().is_empty() {
                last_err_line = line.trim().to_string();
            }
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("等待 whisper-cli 结束失败：{e}"))?;
    let _ = fs::remove_file(&wav_path);

    if !status.success() {
        let _ = fs::remove_file(&json_path);
        return Err(format!(
            "本地 Whisper 转写失败（退出码 {}）{}",
            status.code().unwrap_or(-1),
            if last_err_line.is_empty() {
                String::new()
            } else {
                format!("：{last_err_line}")
            }
        ));
    }

    let raw_json = fs::read_to_string(&json_path).map_err(|e| {
        let _ = fs::remove_file(&json_path);
        format!("读取 Whisper 转写结果失败：{e}")
    })?;
    let _ = fs::remove_file(&json_path);

    let parsed: WhisperJsonOutput = serde_json::from_str(&raw_json)
        .map_err(|e| format!("解析 Whisper 输出 JSON 失败：{e}"))?;

    let mut segments_out = Vec::new();
    let mut lines = Vec::new();
    let mut max_end_ms: i64 = 0;

    for seg in parsed.transcription {
        let text = seg.text.trim();
        if text.is_empty() {
            continue;
        }
        if seg.offsets.to > max_end_ms {
            max_end_ms = seg.offsets.to;
        }
        lines.push(text.to_string());
        segments_out.push(serde_json::json!({
            "start": (seg.offsets.from as f64) / 1000.0,
            "end": (seg.offsets.to as f64) / 1000.0,
            "text": text,
        }));
    }

    Ok(LocalTranscribeResult {
        text: lines.join("\n"),
        segments_json: serde_json::to_string(&segments_out).unwrap_or_else(|_| "[]".to_string()),
        duration_sec: (max_end_ms / 1000).max(0),
    })
}
