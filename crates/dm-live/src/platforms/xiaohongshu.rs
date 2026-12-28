//! 小红书（Xiaohongshu）直播分享链接解析。

use std::collections::HashMap;

use regex::Regex;
use reqwest::header::{REFERER, USER_AGENT};

use super::{empty_resolved, extract_js_object, pick_default_stream, Platform, MOBILE_UA};
use crate::douyin::{LiveError, ResolvedRoom};

pub async fn resolve(
    client: &reqwest::Client,
    source_url: &str,
    existing_rid: &str,
) -> Result<ResolvedRoom, LiveError> {
    if !source_url.starts_with("http") {
        return Err(LiveError::Parse("请粘贴小红书直播分享链接".into()));
    }
    let resp = client
        .get(source_url)
        .header(USER_AGENT, MOBILE_UA)
        .header(REFERER, Platform::Xiaohongshu.referer())
        .send()
        .await?;
    let final_url = resp.url().as_str().to_string();
    let html = resp.text().await?;

    let mut rid = if !existing_rid.trim().is_empty() {
        existing_rid.trim().to_string()
    } else {
        Platform::Xiaohongshu.extract_room_key(&final_url)
    };
    if rid.is_empty() {
        rid = Platform::Xiaohongshu.extract_room_key(source_url);
    }

    let mut out = empty_resolved(rid.clone());
    out.room_id = rid;

    if let Some(state) = extract_js_object(&html, "window.__INITIAL_STATE__=")
        .or_else(|| extract_js_object(&html, "window.__INITIAL_STATE__ = "))
    {
        let room_info = state
            .pointer("/liveStream/roomData/roomInfo")
            .or_else(|| state.pointer("/live/roomData/roomInfo"))
            .unwrap_or(&serde_json::Value::Null);
        let host_info = state
            .pointer("/liveStream/roomData/hostInfo")
            .or_else(|| state.pointer("/live/roomData/hostInfo"))
            .unwrap_or(&serde_json::Value::Null);

        out.anchor_name = host_info
            .get("nickname")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.title = room_info
            .get("roomTitle")
            .or_else(|| room_info.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let status = room_info.get("status").and_then(|v| v.as_i64()).unwrap_or(0);

        let mut stream_urls = HashMap::new();
        for ptr in [
            "/liveStream/roomData/roomInfo/pullConfig/flvUrl",
            "/liveStream/roomData/roomInfo/pullConfig/hlsUrl",
            "/liveStream/roomData/roomInfo/flvUrl",
            "/liveStream/roomData/roomInfo/hlsUrl",
        ] {
            if let Some(u) = state.pointer(ptr).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                stream_urls.entry("origin".into()).or_insert_with(|| u.to_string());
            }
        }
        out.is_live = !stream_urls.is_empty() || status == 1;
        out.status_code = if out.is_live { 2 } else { 0 };
        out.stream_url = pick_default_stream(&stream_urls);
        out.stream_urls = stream_urls;
        return Ok(out);
    }

    let mut stream_urls = HashMap::new();
    if let Ok(re) = Regex::new(r#"https?://[^"'\s\\]+\.(?:flv|m3u8)(?:\?[^"'\s\\]*)?"#) {
        if let Some(m) = re.find(&html) {
            let u = m.as_str().replace("\\u002F", "/").replace("\\/", "/");
            stream_urls.insert("origin".into(), u);
        }
    }
    out.is_live = !stream_urls.is_empty();
    out.status_code = if out.is_live { 2 } else { 0 };
    out.stream_url = pick_default_stream(&stream_urls);
    out.stream_urls = stream_urls;
    Ok(out)
}
