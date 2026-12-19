use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::merge::{resolve_ffmpeg, unique_stamp};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFileInfo {
    pub path: String,
    pub filename: String,
    pub file_size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalConvertResult {
    pub output_path: String,
    pub filename: String,
    pub file_size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedAudioResult {
    pub temp_path: String,
    pub filename: String,
    pub file_size: u64,
    pub content_type: String,
}

pub fn inspect_media_file(path: &Path) -> Result<MediaFileInfo, String> {
    if !path.is_file() {
        return Err(format!("找不到文件：{}", path.display()));
    }
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("media")
        .to_string();
    let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok(MediaFileInfo {
        path: path.display().to_string(),
        filename,
        file_size,
    })
}

pub fn extract_audio_local(
    input_path: String,
    format: String,
    output_dir: String,
) -> Result<LocalConvertResult, String> {
    let input = PathBuf::from(&input_path);
    if !input.is_file() {
        return Err(format!("找不到源文件：{}", input.display()));
    }
    let ext = match format.trim().to_ascii_lowercase().as_str() {
        "m4a" => "m4a",
        "wav" => "wav",
        _ => "mp3",
    };

    let target_dir = resolve_output_dir(&input, &output_dir)?;
    fs::create_dir_all(&target_dir)
        .map_err(|error| format!("创建输出目录失败：{error}"))?;

    let stem = file_stem_or_default(&input, "audio");
    let filename = unique_filename_with_ext(&target_dir, &stem, ext)?;
    let final_path = target_dir.join(&filename);
    let temp_path = target_dir.join(format!(".datamedia-audio-{}.{ext}", unique_stamp()));

    let ffmpeg = resolve_ffmpeg();
    let mut cmd = build_ffmpeg_command(&ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(&input)
        .arg("-vn");

    match ext {
        "m4a" => {
            cmd.arg("-c:a").arg("aac").arg("-b:a").arg("192k");
        }
        "wav" => {
            cmd.arg("-c:a").arg("pcm_s16le").arg("-ar").arg("44100");
        }
        _ => {
            cmd.arg("-c:a").arg("libmp3lame").arg("-q:a").arg("2");
        }
    }
    cmd.arg(&temp_path);

    let result = run_ffmpeg(cmd, "提取音频失败");
    if let Err(err) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, &final_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!("保存音频文件失败：{err}"));
    }

    let file_size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    Ok(LocalConvertResult {
        output_path: final_path.display().to_string(),
        filename,
        file_size,
    })
}

pub fn video_to_gif_local(
    input_path: String,
    start_sec: f64,
    duration_sec: f64,
    fps: u32,
    width: u32,
    output_dir: String,
) -> Result<LocalConvertResult, String> {
    let input = PathBuf::from(&input_path);
    if !input.is_file() {
        return Err(format!("找不到源视频：{}", input.display()));
    }
    let clamped_start = if start_sec.is_finite() && start_sec > 0.0 {
        start_sec
    } else {
        0.0
    };
    let clamped_duration = if duration_sec.is_finite() && duration_sec > 0.2 {
        duration_sec.min(60.0)
    } else {
        10.0
    };
    let clamped_fps = fps.clamp(5, 24);
    let clamped_width = width.clamp(240, 960);

    let target_dir = resolve_output_dir(&input, &output_dir)?;
    fs::create_dir_all(&target_dir)
        .map_err(|error| format!("创建输出目录失败：{error}"))?;

    let stem = file_stem_or_default(&input, "clip");
    let filename = unique_filename_with_ext(&target_dir, &stem, "gif")?;
    let final_path = target_dir.join(&filename);
    let temp_path = target_dir.join(format!(".datamedia-gif-{}.gif", unique_stamp()));

    let filter = format!(
        "fps={clamped_fps},scale={clamped_width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
    );

    let ffmpeg = resolve_ffmpeg();
    let mut cmd = build_ffmpeg_command(&ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error");
    if clamped_start > 0.0 {
        cmd.arg("-ss").arg(format!("{clamped_start:.2}"));
    }
    cmd.arg("-t")
        .arg(format!("{clamped_duration:.2}"))
        .arg("-i")
        .arg(&input)
        .arg("-vf")
        .arg(filter)
        .arg("-loop")
        .arg("0")
        .arg(&temp_path);

    let result = run_ffmpeg(cmd, "转换 GIF 失败");
    if let Err(err) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, &final_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!("保存 GIF 文件失败：{err}"));
    }

    let file_size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    Ok(LocalConvertResult {
        output_path: final_path.display().to_string(),
        filename,
        file_size,
    })
}

pub fn prepare_audio_for_transcribe(input_path: String) -> Result<PreparedAudioResult, String> {
    let input = PathBuf::from(&input_path);
    if !input.is_file() {
        return Err(format!("找不到音视频文件：{}", input.display()));
    }
    let filename = format!("asr-{}.mp3", unique_stamp());
    let temp_path = std::env::temp_dir().join(&filename);

    let ffmpeg = resolve_ffmpeg();
    let mut cmd = build_ffmpeg_command(&ffmpeg);
    cmd.arg("-y")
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
        .arg("libmp3lame")
        .arg("-b:a")
        .arg("48k")
        .arg(&temp_path);

    if let Err(err) = run_ffmpeg(cmd, "本地抽取转写音频失败") {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    let file_size = fs::metadata(&temp_path).map(|m| m.len()).unwrap_or(0);
    Ok(PreparedAudioResult {
        temp_path: temp_path.display().to_string(),
        filename,
        file_size,
        content_type: "audio/mpeg".to_string(),
    })
}

fn build_ffmpeg_command(ffmpeg: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn run_ffmpeg(mut cmd: Command, prefix: &str) -> Result<(), String> {
    let output = cmd.output().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "未找到 ffmpeg，请确认内置 ffmpeg 存在或系统已安装 ffmpeg".to_string()
        } else {
            format!("启动 ffmpeg 失败：{error}")
        }
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            format!("ffmpeg 退出码 {}", output.status.code().unwrap_or(-1))
        } else {
            stderr
        };
        return Err(format!("{prefix}：{detail}"));
    }
    Ok(())
}

fn resolve_output_dir(input: &Path, configured: &str) -> Result<PathBuf, String> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        return Ok(PathBuf::from(trimmed));
    }
    input
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "无法确定输出目录".to_string())
}

fn file_stem_or_default(path: &Path, fallback: &str) -> String {
    let raw = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(fallback);
    let cleaned: String = raw
        .chars()
        .map(|ch| {
            if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (ch as u32) < 32 {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn unique_filename_with_ext(dir: &Path, stem: &str, ext: &str) -> Result<String, String> {
    let first = format!("{stem}.{ext}");
    if !dir.join(&first).exists() {
        return Ok(first);
    }
    for idx in 1..1000 {
        let candidate = format!("{stem} ({idx}).{ext}");
        if !dir.join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err("输出文件名冲突过多，请清理目录后重试".into())
}
