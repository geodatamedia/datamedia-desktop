use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeResult {
    pub output_path: String,
    pub filename: String,
    pub file_size: u64,
    pub merged_count: usize,
}

pub fn merge_videos(
    source_paths: Vec<String>,
    output_name: String,
    output_dir: Option<String>,
) -> Result<MergeResult, String> {
    if source_paths.len() < 2 {
        return Err("请至少选择 2 个已完成的分集进行合并".into());
    }

    let mut inputs = Vec::with_capacity(source_paths.len());
    for raw in &source_paths {
        let path = PathBuf::from(raw);
        if !path.is_file() {
            return Err(format!("找不到待合并文件：{}", path.display()));
        }
        inputs.push(path);
    }

    let target_dir = output_dir
        .filter(|dir| !dir.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| inputs.first().and_then(|p| p.parent()).map(Path::to_path_buf))
        .ok_or_else(|| "无法确定合并输出目录".to_string())?;

    fs::create_dir_all(&target_dir)
        .map_err(|error| format!("创建输出目录失败：{error}"))?;

    let final_filename = unique_mp4_filename(&target_dir, &output_name)?;
    let final_path = target_dir.join(&final_filename);
    let stamp = unique_stamp();
    let temp_output_path = target_dir.join(format!(".datamedia-merge-{stamp}.mp4"));
    let concat_list_path = std::env::temp_dir().join(format!("datamedia-concat-{stamp}.txt"));

    write_concat_list(&concat_list_path, &inputs)?;

    let ffmpeg = resolve_ffmpeg();
    let run_result = run_ffmpeg_concat(&ffmpeg, &concat_list_path, &temp_output_path);
    let _ = fs::remove_file(&concat_list_path);

    if let Err(err) = run_result {
        let _ = fs::remove_file(&temp_output_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&temp_output_path, &final_path) {
        let _ = fs::remove_file(&temp_output_path);
        return Err(format!("写入合并文件失败：{err}"));
    }

    let file_size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    Ok(MergeResult {
        output_path: final_path.display().to_string(),
        filename: final_filename,
        file_size,
        merged_count: inputs.len(),
    })
}

fn run_ffmpeg_concat(ffmpeg: &Path, list_path: &Path, output_path: &Path) -> Result<(), String> {
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-f")
        .arg("concat")
        .arg("-safe")
        .arg("0")
        .arg("-i")
        .arg(list_path)
        .arg("-c")
        .arg("copy")
        .arg("-movflags")
        .arg("+faststart")
        .arg(output_path)
        .output()
        .map_err(|error| {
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
        return Err(format!("视频合并失败：{detail}"));
    }
    Ok(())
}

fn write_concat_list(list_path: &Path, inputs: &[PathBuf]) -> Result<(), String> {
    let mut file = File::create(list_path)
        .map_err(|error| format!("无法创建合并临时清单：{error}"))?;
    for path in inputs {
        let abs = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        let raw = abs.to_string_lossy();
        let normalized = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        let escaped = normalized.replace('\'', "'\\''");
        writeln!(file, "file '{escaped}'")
            .map_err(|error| format!("写入合并清单失败：{error}"))?;
    }
    Ok(())
}

pub(crate) fn resolve_ffmpeg() -> PathBuf {
    let bin = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let roots = [
                exe_dir.join("extraResources"),
                exe_dir.join("resources").join("extraResources"),
                exe_dir.join("../Resources").join("extraResources"),
                exe_dir.join("../resources").join("extraResources"),
                exe_dir.join("../lib/DataMedia/extraResources"),
                exe_dir.join("../lib/datamedia-desktop/extraResources"),
            ];
            for root in roots {
                if let Some(found) = find_ffmpeg_in_root(&root, bin) {
                    return found;
                }
            }
        }
    }

    let dev_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extraResources");
    if let Some(found) = find_ffmpeg_in_root(&dev_root, bin) {
        return found;
    }

    PathBuf::from(bin)
}

fn find_ffmpeg_in_root(root: &Path, bin: &str) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let darwin = root.join("darwin").join(host_arch()).join(bin);
        if darwin.is_file() {
            return Some(darwin);
        }
    }
    if cfg!(target_os = "linux") {
        let linux = root.join("linux").join(host_arch()).join(bin);
        if linux.is_file() {
            return Some(linux);
        }
    }
    let direct = root.join(bin);
    if direct.is_file() {
        return Some(direct);
    }
    None
}

fn host_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        "unknown"
    }
}

pub(crate) fn unique_stamp() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{}-{}", std::process::id(), millis)
}

fn sanitize_mp4_name(raw: &str) -> String {
    let name = Path::new(raw.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("合集.mp4");
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (ch as u32) < 32 {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    let base = if trimmed.is_empty() {
        "合集.mp4".to_string()
    } else if trimmed.to_ascii_lowercase().ends_with(".mp4") {
        trimmed
    } else {
        format!("{trimmed}.mp4")
    };
    base
}

fn unique_mp4_filename(dir: &Path, raw_name: &str) -> Result<String, String> {
    let base = sanitize_mp4_name(raw_name);
    if !dir.join(&base).exists() {
        return Ok(base);
    }
    let stem = base
        .strip_suffix(".mp4")
        .or_else(|| base.strip_suffix(".MP4"))
        .unwrap_or(&base);
    for idx in 1..1000 {
        let candidate = format!("{stem} ({idx}).mp4");
        if !dir.join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err("输出文件名冲突过多，请更换文件名".into())
}
