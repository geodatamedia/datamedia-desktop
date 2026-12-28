//! 快手（Kuaishou）直播间状态与多码率拉流解析。

use std::collections::HashMap;

use reqwest::header::{COOKIE, REFERER, USER_AGENT};

use super::{empty_resolved, extract_js_object, pick_default_stream, Platform};
use crate::douyin::{LiveError, ResolvedRoom, DEFAULT_UA};

pub async fn resolve(
    client: &reqwest::Client,
    source_url: &str,
    existing_rid: &str,
    custom_cookie: &str,
) -> Result<ResolvedRoom, LiveError> {
    let target_url = if source_url.starts_with("http") {
        source_url.to_string()
    } else if !existing_rid.is_empty() {
        format!("https://live.kuaishou.com/u/{existing_rid}")
    } else {
        return Err(LiveError::Parse("请填写有效的快手直播间链接".into()));
    };

    let mut req = client
        .get(&target_url)
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, Platform::Kuaishou.referer());
    if !custom_cookie.trim().is_empty() {
        req = req.header(COOKIE, custom_cookie.trim());
    }
    let resp = req.send().await?;
    let final_url = resp.url().as_str().to_string();
    let html = resp.text().await?;

    let mut rid = if !existing_rid.trim().is_empty() {
        existing_rid.trim().to_string()
    } else {
        Platform::Kuaishou.extract_room_key(&final_url)
    };
    if rid.is_empty() {
        rid = Platform::Kuaishou.extract_room_key(source_url);
    }

    let state = extract_js_object(&html, "window.__INITIAL_STATE__=")
        .or_else(|| extract_js_object(&html, "window.__INITIAL_STATE__ = "))
        .ok_or_else(|| {
            LiveError::Parse("未能从快手页面提取直播间信息（可能触发验证，请稍后重试）".into())
        })?;

    let play_item = state
        .pointer("/liveroom/playList/0")
        .unwrap_or(&serde_json::Value::Null);
    let is_living = play_item
        .get("isLiving")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut out = empty_resolved(rid);
    out.is_live = is_living;
    out.status_code = if is_living { 2 } else { 0 };
    out.anchor_name = play_item
        .pointer("/author/name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    out.title = play_item
        .pointer("/liveStream/caption")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    out.room_id = play_item
        .pointer("/liveStream/id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if !is_living {
        return Ok(out);
    }

    let mut stream_urls = HashMap::new();
    if let Some(reps) = play_item
        .pointer("/liveStream/playUrls/h264/adaptationSet/representation")
        .and_then(|v| v.as_array())
        .or_else(|| {
            play_item
                .pointer("/liveStream/playUrls/0/adaptationSet/representation")
                .and_then(|v| v.as_array())
        })
    {
        let mut items: Vec<(i64, String)> = reps
            .iter()
            .filter_map(|r| {
                let u = r.get("url").and_then(|v| v.as_str())?.trim();
                if u.is_empty() {
                    return None;
                }
                let br = r.get("bitrate").and_then(|v| v.as_i64()).unwrap_or(0);
                Some((br, u.to_string()))
            })
            .collect();
        items.sort_by(|a, b| b.0.cmp(&a.0));
        for (idx, key) in [(0, "origin"), (1, "hd"), (2, "sd")] {
            if let Some((_, u)) = items.get(idx) {
                stream_urls.insert(key.into(), u.clone());
            }
        }
        if let Some((_, u)) = items.last() {
            stream_urls.entry("ld".into()).or_insert_with(|| u.clone());
        }
    }

    out.stream_url = pick_default_stream(&stream_urls);
    out.stream_urls = stream_urls;
    Ok(out)
}
