/// 丢掉 hop-by-hop 和会跟正文长度冲突的头。空值也丢掉。
pub fn filter_download_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, value)| {
            let name = name.trim();
            let value = value.trim();
            if name.is_empty() || value.is_empty() {
                return false;
            }
            !matches!(
                name.to_ascii_lowercase().as_str(),
                "connection"
                    | "keep-alive"
                    | "proxy-authenticate"
                    | "proxy-authorization"
                    | "te"
                    | "trailer"
                    | "transfer-encoding"
                    | "upgrade"
                    | "host"
                    | "content-length"
                    | "range"
            )
        })
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect()
}

pub fn ensure_download_url(url: &str) -> Result<(), crate::error::DownloadError> {
    use crate::error::DownloadError;
    let url = url.trim();
    if url.is_empty() {
        return Err(DownloadError::EmptyUrl);
    }
    if url.to_ascii_lowercase().starts_with("magnet:") {
        return Err(DownloadError::MagnetUnsupported);
    }
    let parsed = reqwest::Url::parse(url).map_err(|_| DownloadError::InvalidUrl)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(DownloadError::InvalidUrl);
    }
    let path = parsed.path().to_ascii_lowercase();
    if path.ends_with(".m3u8") {
        return Err(DownloadError::M3u8Unsupported);
    }
    Ok(())
}
