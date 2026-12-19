use std::path::Path;

use crate::error::DownloadError;

const MAX_FILENAME_CHARS: usize = 120;

/// 去掉文件名里的非法字符。清洗后仍为空时用 `download`。
pub fn sanitize_filename(filename: &str) -> String {
    let mut cleaned: String = filename
        .chars()
        .map(|ch| if is_removed_char(ch) { '_' } else { ch })
        .collect();
    cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() || is_reserved_windows_name(&cleaned) {
        cleaned = "download".to_string();
    }
    let mut chars = cleaned.chars();
    let truncated: String = chars.by_ref().take(MAX_FILENAME_CHARS).collect();
    if truncated.is_empty() {
        "download".to_string()
    } else {
        truncated
    }
}

/// 目录里已有同名文件时追加 ` (n)`。同时避开还没删掉的续传记录。
pub fn unique_filename(dir: &Path, filename: &str) -> Result<String, DownloadError> {
    let filename = sanitize_filename(filename);
    if !occupied(dir, &filename)? {
        return Ok(filename);
    }
    let (stem, ext) = split_ext(&filename);
    for index in 1..1000 {
        let candidate = match ext.as_deref() {
            Some(ext) => format!("{stem} ({index}).{ext}"),
            None => format!("{stem} ({index})"),
        };
        if !occupied(dir, &candidate)? {
            return Ok(candidate);
        }
    }
    Err(DownloadError::Message("无法生成不重复的文件名".into()))
}

fn occupied(dir: &Path, filename: &str) -> Result<bool, DownloadError> {
    let path = dir.join(filename);
    let sidecar = crate::engine::sidecar_path(&path);
    let exists = path
        .try_exists()
        .map_err(|error| DownloadError::Io(format!("{}: {error}", path.display())))?;
    let sidecar_exists = sidecar
        .try_exists()
        .map_err(|error| DownloadError::Io(format!("{}: {error}", sidecar.display())))?;
    Ok(exists || sidecar_exists)
}

fn split_ext(filename: &str) -> (String, Option<String>) {
    match filename.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() && !ext.contains(' ') => {
            (stem.to_string(), Some(ext.to_string()))
        }
        _ => (filename.to_string(), None),
    }
}

fn is_removed_char(ch: char) -> bool {
    matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (ch as u32) < 32
}

fn is_reserved_windows_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name);
    matches!(
        base.to_ascii_uppercase().as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6"
            | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6"
            | "LPT7" | "LPT8" | "LPT9"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_path_separators() {
        assert_eq!(sanitize_filename("a/b:c?.bin"), "a_b_c_.bin");
        assert_eq!(sanitize_filename("..."), "download");
        assert_eq!(sanitize_filename("CON"), "download");
    }
}
