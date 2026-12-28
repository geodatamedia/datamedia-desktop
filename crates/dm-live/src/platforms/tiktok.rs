//! TikTok 直播间状态与多清晰度拉流解析（支持代理）。

use std::collections::HashMap;

use reqwest::header::{REFERER, USER_AGENT};

use super::{empty_resolved, pick_default_stream, Platform};
use crate::douyin::{LiveError, ResolvedRoom, DEFAULT_UA};

pub async fn resolve(
    client: &reqwest::Client,
    source_url: &str,
    existing_rid: &str,
) -> Result<ResolvedRoom, LiveError> {
    let mut unique_id = if !existing_rid.trim().is_empty() {
        existing_rid.trim().trim_start_matches('@').to_string()
    } else {
        Platform::Tiktok
            .extract_room_key(source_url)
            .trim_start_matches('@')
            .to_string()
    };

    if unique_id.is_empty() && source_url.starts_with("http") {
        let resp = client
            .get(source_url)
            .header(USER_AGENT, DEFAULT_UA)
            .send()
            .await?;
        unique_id = Platform::Tiktok
            .extract_room_key(resp.url().as_str())
            .trim_start_matches('@')
            .to_string();
    }

    if unique_id.is_empty() {
        return Err(LiveError::Parse("无法从链接中识别 TikTok 用户名（如 tiktok.com/@user/live）".into()));
    }

    let api_url = format!(
        "https://www.tiktok.com/api-live/user/room/?aid=1988&sourceType=54&uniqueId={unique_id}"
    );
    let text = client
        .get(&api_url)
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, format!("https://www.tiktok.com/@{unique_id}/live"))
        .send()
        .await?
        .text()
        .await?;

    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| LiveError::Parse("TikTok 直播接口不可达（海外平台请在设置中开启代理）".into()))?;
    let data = json.get("data").unwrap_or(&serde_json::Value::Null);
    let live_room = data.get("liveRoom").unwrap_or(&serde_json::Value::Null);
    let user = data.get("user").unwrap_or(&serde_json::Value::Null);

    let status = live_room.get("status").and_then(|v| v.as_i64()).unwrap_or(4);
    let is_live = status == 2;

    let mut out = empty_resolved(format!("@{unique_id}"));
    out.room_id = user.get("roomId").and_then(|v| v.as_str()).unwrap_or("").to_string();
    out.is_live = is_live;
    out.status_code = status;
    out.anchor_name = user.get("nickname").and_then(|v| v.as_str()).unwrap_or(&unique_id).to_string();
    out.title = live_room.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    out.viewer_count = live_room
        .pointer("/liveRoomStats/userCount")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    if !is_live {
        return Ok(out);
    }

    let mut stream_urls = HashMap::new();
    if let Some(raw_sd) = live_room
        .pointer("/streamData/pull_data/stream_data")
        .and_then(|v| v.as_str())
    {
        if let Ok(sd_json) = serde_json::from_str::<serde_json::Value>(raw_sd) {
            if let Some(dmap) = sd_json.get("data").and_then(|v| v.as_object()) {
                for (src_key, target_key) in [
                    ("origin", "origin"),
                    ("uhd", "origin"),
                    ("hd", "hd"),
                    ("sd", "sd"),
                    ("ld", "ld"),
                ] {
                    if let Some(main) = dmap.get(src_key).and_then(|v| v.get("main")) {
                        let u = main
                            .get("flv")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .or_else(|| main.get("hls").and_then(|v| v.as_str()).filter(|s| !s.is_empty()));
                        if let Some(url) = u {
                            stream_urls.entry(target_key.to_string()).or_insert_with(|| url.to_string());
                        }
                    }
                }
            }
        }
    }

    out.stream_url = pick_default_stream(&stream_urls);
    out.stream_urls = stream_urls;
    Ok(out)
}
