//! 直播画面 / 音频后台录制器（基于内置 ffmpeg，使用分段 moov 确保随时停止都可播放）。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::douyin::DEFAULT_UA;

pub fn normalize_record_mode(mode: &str) -> &'static str {
    match mode.trim().to_ascii_lowercase().as_str() {
        "video" => "video",
        "audio" => "audio",
        _ => "none",
    }
}

pub fn normalize_transcribe_mode(mode: &str) -> &'static str {
    match mode.trim().to_ascii_lowercase().as_str() {
        "after_live" => "after_live",
        "realtime" => "realtime",
        _ => "none",
    }
}

fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['_', '.', ' ']);
    if trimmed.is_empty() {
        "live_room".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn timestamp_slug() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 转为东八区可读时间戳 YYYYMMDD_HHMMSS
    let cn_secs = secs + 8 * 3600;
    let days = cn_secs / 86400;
    let rem = cn_secs % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}{month:02}{day:02}_{hour:02}{min:02}{sec:02}")
}

/// Howard Hinnant 算法：将 1970-01-01 起的整数天转为 (year, month, day)。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

pub struct LiveRecorder {
    child: Option<Child>,
    pub output_path: PathBuf,
    pub segment_dir: Option<PathBuf>,
    pub segment_prefix: String,
    pub emitted_segments: std::collections::HashSet<PathBuf>,
}

impl LiveRecorder {
    pub fn start_segmented_audio(
        ffmpeg_path: &Path,
        stream_url: &str,
        base_download_dir: &Path,
        room_label: &str,
    ) -> Result<Self, String> {
        if stream_url.trim().is_empty() {
            return Err("未获取到直播流地址".into());
        }
        let stamp = timestamp_slug();
        let safe_name = sanitize_filename(room_label);
        let seg_dir = base_download_dir
            .join("直播录制")
            .join("实时切片")
            .join(format!("{safe_name}_{stamp}"));
        std::fs::create_dir_all(&seg_dir)
            .map_err(|e| format!("创建切片目录失败: {e}"))?;

        let prefix = format!("{safe_name}_{stamp}_seg_");
        let pattern = seg_dir.join(format!("{prefix}%04d.mp3"));

        let mut cmd = Command::new(ffmpeg_path);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.arg("-y")
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-user_agent")
            .arg(DEFAULT_UA)
            .arg("-headers")
            .arg("Referer: https://live.douyin.com/\r\n")
            .arg("-reconnect")
            .arg("1")
            .arg("-reconnect_streamed")
            .arg("1")
            .arg("-reconnect_delay_max")
            .arg("5")
            .arg("-i")
            .arg(stream_url)
            .arg("-vn")
            .arg("-ac")
            .arg("1")
            .arg("-ar")
            .arg("16000")
            .arg("-c:a")
            .arg("libmp3lame")
            .arg("-b:a")
            .arg("48k")
            .arg("-f")
            .arg("segment")
            .arg("-segment_time")
            .arg("60")
            .arg("-reset_timestamps")
            .arg("1")
            .arg(&pattern)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let child = cmd
            .spawn()
            .map_err(|e| format!("启动实时音频切片失败: {e}"))?;

        Ok(Self {
            child: Some(child),
            output_path: seg_dir.clone(),
            segment_dir: Some(seg_dir),
            segment_prefix: prefix,
            emitted_segments: std::collections::HashSet::new(),
        })
    }

    /// 扫描已完成写入的切片（当有更新的切片出现或录制结束时，前一个切片即已完整落盘）。
    pub fn collect_ready_segments(&mut self, final_flush: bool) -> Vec<PathBuf> {
        let Some(dir) = &self.segment_dir else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with(&self.segment_prefix) && n.ends_with(".mp3"))
                    .unwrap_or(false)
            })
            .collect();
        files.sort();
        if files.is_empty() {
            return Vec::new();
        }
        // 未结束时保留最后一个正在写的切片，只发出它之前的已完成切片
        let limit = if final_flush {
            files.len()
        } else {
            files.len().saturating_sub(1)
        };
        let mut ready = Vec::new();
        for p in files.into_iter().take(limit) {
            if self.emitted_segments.contains(&p) {
                continue;
            }
            if std::fs::metadata(&p).map(|m| m.len() > 2048).unwrap_or(false) {
                self.emitted_segments.insert(p.clone());
                ready.push(p);
            }
        }
        ready
    }

    pub fn start(
        ffmpeg_path: &Path,
        stream_url: &str,
        base_download_dir: &Path,
        room_label: &str,
        mode: &str,
    ) -> Result<Self, String> {
        let mode = normalize_record_mode(mode);
        if mode == "none" {
            return Err("未开启录制".into());
        }
        if stream_url.trim().is_empty() {
            return Err("未获取到直播流地址".into());
        }

        let record_dir = base_download_dir.join("直播录制");
        std::fs::create_dir_all(&record_dir)
            .map_err(|e| format!("创建录制目录失败: {e}"))?;

        let safe_name = sanitize_filename(room_label);
        let stamp = timestamp_slug();
        let ext = if mode == "audio" { "m4a" } else { "mp4" };
        let output_path = record_dir.join(format!("{safe_name}_{stamp}.{ext}"));

        let mut cmd = Command::new(ffmpeg_path);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        cmd.arg("-y")
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-user_agent")
            .arg(DEFAULT_UA)
            .arg("-headers")
            .arg("Referer: https://live.douyin.com/\r\n")
            .arg("-reconnect")
            .arg("1")
            .arg("-reconnect_streamed")
            .arg("1")
            .arg("-reconnect_delay_max")
            .arg("5")
            .arg("-i")
            .arg(stream_url);

        if mode == "audio" {
            cmd.arg("-vn")
                .arg("-c:a")
                .arg("aac")
                .arg("-b:a")
                .arg("96k")
                .arg("-movflags")
                .arg("+frag_keyframe+empty_moov");
        } else {
            cmd.arg("-c")
                .arg("copy")
                .arg("-movflags")
                .arg("+frag_keyframe+empty_moov");
        }

        cmd.arg(&output_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let child = cmd
            .spawn()
            .map_err(|e| format!("启动录制进程失败（请检查 ffmpeg）: {e}"))?;

        Ok(Self {
            child: Some(child),
            output_path,
            segment_dir: None,
            segment_prefix: String::new(),
            emitted_segments: std::collections::HashSet::new(),
        })
    }

    pub fn is_running(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else {
            return false;
        };
        matches!(child.try_wait(), Ok(None))
    }

    pub fn stop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
        }
        for _ in 0..10 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for LiveRecorder {
    fn drop(&mut self) {
        self.stop();
    }
}
