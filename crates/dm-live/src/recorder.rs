//! 直播画面 / 音频后台录制器：
//! - 支持按主播自动建文件夹、过滤表情/非法字符
//! - 支持 TS 防断电坏片安全录制 + 自动无损秒转 MP4
//! - 支持按 30/60 分钟自动分段录制，以及 60 秒实时转文本切片
//! - 支持实时上报已录时长、文件体积与磁盘剩余空间守护

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

pub fn normalize_record_quality(q: &str) -> &'static str {
    match q.trim().to_ascii_lowercase().as_str() {
        "hd" => "hd",
        "sd" => "sd",
        "ld" => "ld",
        _ => "origin",
    }
}

/// 清理文件名/文件夹名中的非法字符与 Emoji，保持跨平台安全整洁。
pub fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !is_emoji(*c))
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

fn is_emoji(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x1F300..=0x1FAFF | 0x2600..=0x27BF | 0xFE00..=0xFE0F | 0x200D
    )
}

fn timestamp_slug() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cn_secs = secs + 8 * 3600;
    let days = cn_secs / 86400;
    let rem = cn_secs % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}{month:02}{day:02}_{hour:02}{min:02}{sec:02}")
}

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

/// 查询目标目录所在磁盘的剩余可用字节数（无外部依赖，跨平台支持 macOS / Linux / Windows）。
pub fn disk_free_bytes(path: &Path) -> Option<u64> {
    let probe = if path.exists() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    #[cfg(unix)]
    {
        let out = Command::new("df").arg("-k").arg(probe).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text.lines().nth(1)?;
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4 {
            let kb: u64 = cols[3].parse().ok()?;
            return Some(kb * 1024);
        }
        None
    }
    #[cfg(windows)]
    {
        let drive = probe.to_string_lossy();
        let letter = drive.chars().next()?;
        let script = format!("(Get-PSDrive -Name '{letter}').Free");
        let mut cmd = Command::new("powershell");
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
        let out = cmd.args(["-NoProfile", "-Command", &script]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        text.trim().parse::<u64>().ok()
    }
}

/// 将 TS 录像秒级无损封装为 MP4，成功后自动删除原 TS 文件。
pub fn remux_ts_to_mp4(ffmpeg_path: &Path, ts_path: &Path) -> PathBuf {
    let mp4_path = ts_path.with_extension("mp4");
    let mut cmd = Command::new(ffmpeg_path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let status = cmd
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(ts_path)
        .arg("-c")
        .arg("copy")
        .arg("-movflags")
        .arg("+faststart")
        .arg(&mp4_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    if matches!(status, Ok(s) if s.success())
        && std::fs::metadata(&mp4_path)
            .map(|m| m.len() > 2048)
            .unwrap_or(false)
    {
        let _ = std::fs::remove_file(ts_path);
        mp4_path
    } else {
        ts_path.to_path_buf()
    }
}

#[derive(Debug, Clone)]
pub struct FinishedSegment {
    pub path: PathBuf,
    pub file_size: u64,
}

#[derive(Debug, Clone)]
pub struct RecordStartOptions {
    pub mode: String,
    pub quality: String,
    pub segment_minutes: i64,
    pub safe_ts_remux: bool,
    pub referer: String,
}

pub struct LiveRecorder {
    child: Option<Child>,
    ffmpeg_path: PathBuf,
    pub output_path: PathBuf,
    pub segment_dir: Option<PathBuf>,
    pub segment_prefix: String,
    pub segment_ext: String,
    pub remux_to_mp4: bool,
    pub emitted_segments: HashSet<PathBuf>,
    pub started_instant: Instant,
    pub started_at_ms: i64,
    pub mode: String,
    pub quality: String,
    pub recording_id: String,
}

impl LiveRecorder {
    /// 60 秒实时音频切片（用于「边播边转」）。
    pub fn start_segmented_audio(
        ffmpeg_path: &Path,
        stream_url: &str,
        base_download_dir: &Path,
        room_label: &str,
        referer: &str,
    ) -> Result<Self, String> {
        if stream_url.trim().is_empty() {
            return Err("未获取到直播流地址".into());
        }
        let ref_header = if referer.trim().is_empty() {
            "Referer: https://live.douyin.com/\r\n".to_string()
        } else {
            format!("Referer: {}\r\n", referer.trim())
        };
        let stamp = timestamp_slug();
        let safe_name = sanitize_filename(room_label);
        let seg_dir = base_download_dir
            .join("直播录制")
            .join("实时切片")
            .join(format!("{safe_name}_{stamp}"));
        std::fs::create_dir_all(&seg_dir).map_err(|e| format!("创建切片目录失败: {e}"))?;

        let prefix = format!("{safe_name}_{stamp}_seg_");
        let pattern = seg_dir.join(format!("{prefix}%04d.mp3"));

        let mut cmd = Command::new(ffmpeg_path);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.arg("-y")
            .arg("-hide_banner")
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

        let now_ms = dm_db::now_ms();
        Ok(Self {
            child: Some(child),
            ffmpeg_path: ffmpeg_path.to_path_buf(),
            output_path: seg_dir.clone(),
            segment_dir: Some(seg_dir),
            segment_prefix: prefix,
            segment_ext: ".mp3".to_string(),
            remux_to_mp4: false,
            emitted_segments: HashSet::new(),
            started_instant: Instant::now(),
            started_at_ms: now_ms,
            mode: "audio".into(),
            quality: "origin".into(),
            recording_id: format!("rec-rt-{now_ms}"),
        })
    }

    /// 正式视频 / 音频录制（支持按主播建目录、TS 防断电坏片 + 自动无损转 MP4、30/60 分钟分段）。
    pub fn start_with_options(
        ffmpeg_path: &Path,
        stream_url: &str,
        base_download_dir: &Path,
        anchor_name: &str,
        opts: &RecordStartOptions,
    ) -> Result<Self, String> {
        let mode = normalize_record_mode(&opts.mode);
        if mode == "none" {
            return Err("未开启录制".into());
        }
        if stream_url.trim().is_empty() {
            return Err("未获取到直播流地址".into());
        }

        let safe_anchor = sanitize_filename(anchor_name);
        let anchor_dir = base_download_dir.join("直播录制").join(&safe_anchor);
        std::fs::create_dir_all(&anchor_dir).map_err(|e| format!("创建录制目录失败: {e}"))?;

        let stamp = timestamp_slug();
        let segmented = opts.segment_minutes > 0;
        let use_ts = mode == "video" && opts.safe_ts_remux;
        let ext = if mode == "audio" {
            ".m4a"
        } else if use_ts {
            ".ts"
        } else {
            ".mp4"
        };

        let prefix = format!("{safe_anchor}_{stamp}");
        let (output_path, seg_dir, seg_prefix) = if segmented {
            let pattern = anchor_dir.join(format!("{prefix}_P%03d{ext}"));
            (pattern, Some(anchor_dir.clone()), format!("{prefix}_P"))
        } else {
            (anchor_dir.join(format!("{prefix}{ext}")), None, String::new())
        };

        let mut cmd = Command::new(ffmpeg_path);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let ref_header = if opts.referer.trim().is_empty() {
            "Referer: https://live.douyin.com/\r\n".to_string()
        } else {
            format!("Referer: {}\r\n", opts.referer.trim())
        };

        cmd.arg("-y")
            .arg("-hide_banner")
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
            .arg(stream_url);

        if mode == "audio" {
            cmd.arg("-vn").arg("-c:a").arg("aac").arg("-b:a").arg("96k");
            if segmented {
                cmd.arg("-f")
                    .arg("segment")
                    .arg("-segment_time")
                    .arg((opts.segment_minutes * 60).to_string())
                    .arg("-reset_timestamps")
                    .arg("1");
            } else {
                cmd.arg("-movflags").arg("+frag_keyframe+empty_moov");
            }
        } else {
            cmd.arg("-c").arg("copy");
            if segmented {
                cmd.arg("-f")
                    .arg("segment")
                    .arg("-segment_time")
                    .arg((opts.segment_minutes * 60).to_string())
                    .arg("-reset_timestamps")
                    .arg("1");
                if use_ts {
                    cmd.arg("-segment_format").arg("mpegts");
                }
            } else if use_ts {
                cmd.arg("-f").arg("mpegts");
            } else {
                cmd.arg("-movflags").arg("+frag_keyframe+empty_moov");
            }
        }

        cmd.arg(&output_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let child = cmd
            .spawn()
            .map_err(|e| format!("启动录制进程失败（请检查 ffmpeg）: {e}"))?;

        let now_ms = dm_db::now_ms();
        Ok(Self {
            child: Some(child),
            ffmpeg_path: ffmpeg_path.to_path_buf(),
            output_path,
            segment_dir: seg_dir,
            segment_prefix: seg_prefix,
            segment_ext: ext.to_string(),
            remux_to_mp4: use_ts,
            emitted_segments: HashSet::new(),
            started_instant: Instant::now(),
            started_at_ms: now_ms,
            mode: mode.to_string(),
            quality: normalize_record_quality(&opts.quality).to_string(),
            recording_id: format!("rec-{now_ms}"),
        })
    }

    /// 扫描已完成写入的切片（实时音频切片或分段录像）。
    pub fn collect_ready_segments(&mut self, final_flush: bool) -> Vec<PathBuf> {
        let Some(dir) = &self.segment_dir else {
            if final_flush && !self.emitted_segments.contains(&self.output_path) {
                if std::fs::metadata(&self.output_path)
                    .map(|m| m.len() > 2048)
                    .unwrap_or(false)
                {
                    self.emitted_segments.insert(self.output_path.clone());
                    let final_path = if self.remux_to_mp4 {
                        remux_ts_to_mp4(&self.ffmpeg_path, &self.output_path)
                    } else {
                        self.output_path.clone()
                    };
                    self.output_path = final_path.clone();
                    return vec![final_path];
                }
            }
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
                    .map(|n| n.starts_with(&self.segment_prefix) && n.ends_with(&self.segment_ext))
                    .unwrap_or(false)
            })
            .collect();
        files.sort();
        if files.is_empty() {
            return Vec::new();
        }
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
            if std::fs::metadata(&p)
                .map(|m| m.len() > 2048)
                .unwrap_or(false)
            {
                self.emitted_segments.insert(p.clone());
                let final_path = if self.remux_to_mp4 {
                    remux_ts_to_mp4(&self.ffmpeg_path, &p)
                } else {
                    p
                };
                ready.push(final_path);
            }
        }
        ready
    }

    /// 实时返回 `(已录秒数, 已写入总字节数)`，供前端卡片/列表显示计时与体积。
    pub fn telemetry(&self) -> (u64, u64) {
        let elapsed = self.started_instant.elapsed().as_secs();
        let bytes = if let Some(dir) = &self.segment_dir {
            std::fs::read_dir(dir)
                .ok()
                .map(|entries| {
                    entries
                        .filter_map(|e| e.ok().map(|x| x.path()))
                        .filter(|p| {
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| n.starts_with(&self.segment_prefix))
                                .unwrap_or(false)
                        })
                        .filter_map(|p| std::fs::metadata(&p).ok().map(|m| m.len()))
                        .sum()
                })
                .unwrap_or(0)
        } else {
            std::fs::metadata(&self.output_path)
                .map(|m| m.len())
                .unwrap_or(0)
        };
        (elapsed, bytes)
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
        for _ in 0..12 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(80));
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
