//! B站（Bilibili）直播间状态与多清晰度拉流解析。

use std::collections::HashMap;

use reqwest::header::{COOKIE, REFERER, USER_AGENT};

use super::{empty_resolved, pick_default_stream, Platform};
use crate::douyin::{LiveError, ResolvedRoom, DEFAULT_UA};

pub async fn resolve(
    client: &reqwest::Client,
    source_url: &str,
    existing_rid: &str,
    custom_cookie: &str,
) -> Result<ResolvedRoom, LiveError> {
    let mut rid = if !existing_rid.trim().is_empty() {
        existing_rid.trim().to_string()
    } else {
        Platform::Bilibili.extract_room_key(source_url)
    };

    if rid.is_empty() && source_url.starts_with("http") {
        let resp = client
            .get(source_url)
            .header(USER_AGENT, DEFAULT_UA)
            .send()
            .await?;
        rid = Platform::Bilibili.extract_room_key(resp.url().as_str());
    }

    if rid.is_empty() {
        return Err(LiveError::Parse("无法从链接中识别 B站直播间号".into()));
    }

    let info_url = format!("https://api.live.bilibili.com/room/v1/Room/get_info?room_id={rid}");
    let mut req = client
        .get(&info_url)
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, Platform::Bilibili.referer());
    if !custom_cookie.trim().is_empty() {
        req = req.header(COOKIE, custom_cookie.trim());
    }
    let text = req.send().await?.text().await?;
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| LiveError::Parse("B站直播间接口返回异常，请稍后重试".into()))?;
    if json.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("直播间不存在");
        return Err(LiveError::Parse(format!("B站接口报错: {msg}")));
    }

    let data = json.get("data").unwrap_or(&serde_json::Value::Null);
    let real_room_id = data
        .get("room_id")
        .and_then(|v| v.as_i64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| rid.clone());
    let uid = data.get("uid").and_then(|v| v.as_i64()).unwrap_or(0);
    let live_status = data.get("live_status").and_then(|v| v.as_i64()).unwrap_or(0);

    let mut out = empty_resolved(rid);
    out.room_id = real_room_id.clone();
    out.status_code = live_status;
    out.is_live = live_status == 1;
    out.title = data
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    out.viewer_count = data.get("online").and_then(|v| v.as_i64()).unwrap_or(0);
    if uid > 0 {
        out.anchor_name = fetch_anchor_name(client, uid).await;
    }

    if !out.is_live {
        return Ok(out);
    }

    let stream_urls = fetch_stream_urls(client, &real_room_id, custom_cookie).await;
    out.stream_url = pick_default_stream(&stream_urls);
    out.stream_urls = stream_urls;
    Ok(out)
}

async fn fetch_anchor_name(client: &reqwest::Client, uid: i64) -> String {
    let url = format!("https://api.live.bilibili.com/live_user/v1/Master/info?uid={uid}");
    let Ok(resp) = client
        .get(&url)
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, Platform::Bilibili.referer())
        .send()
        .await
    else {
        return String::new();
    };
    let Ok(text) = resp.text().await else {
        return String::new();
    };
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|j| j.pointer("/data/info/uname").and_then(|v| v.as_str()).map(str::to_string))
        .unwrap_or_default()
}

async fn fetch_stream_urls(
    client: &reqwest::Client,
    real_room_id: &str,
    custom_cookie: &str,
) -> HashMap<String, String> {
    let mut stream_urls = HashMap::new();
    for (label, qn) in [("origin", 10000), ("hd", 400), ("sd", 250), ("ld", 150)] {
        let play_url = format!(
            "https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo?room_id={real_room_id}&protocol=0,1&format=0,1,2&codec=0,1&qn={qn}&platform=web&ptype=8&dolby=5&panorama=1"
        );
        let mut req = client
            .get(&play_url)
            .header(USER_AGENT, DEFAULT_UA)
            .header(REFERER, format!("https://live.bilibili.com/{real_room_id}"));
        if !custom_cookie.trim().is_empty() {
            req = req.header(COOKIE, custom_cookie.trim());
        }
        if let Ok(resp) = req.send().await {
            if let Ok(pt) = resp.text().await {
                if let Ok(pj) = serde_json::from_str::<serde_json::Value>(&pt) {
                    if let Some(u) = extract_v2_url(&pj) {
                        stream_urls.insert(label.to_string(), u);
                    }
                }
            }
        }
        if stream_urls.len() >= 2 {
            break;
        }
    }

    if stream_urls.is_empty() {
        let v1 = format!(
            "https://api.live.bilibili.com/room/v1/Room/playUrl?cid={real_room_id}&qn=10000&platform=web"
        );
        if let Ok(resp) = client
            .get(&v1)
            .header(USER_AGENT, DEFAULT_UA)
            .header(REFERER, Platform::Bilibili.referer())
            .send()
            .await
        {
            if let Ok(pt) = resp.text().await {
                if let Ok(pj) = serde_json::from_str::<serde_json::Value>(&pt) {
                    if let Some(u) = pj
                        .pointer("/data/durl/0/url")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                    {
                        stream_urls.insert("origin".into(), u.to_string());
                    }
                }
            }
        }
    }
    stream_urls
}

fn extract_v2_url(pj: &serde_json::Value) -> Option<String> {
    let streams = pj
        .pointer("/data/playurl_info/playurl/stream")
        .and_then(|v| v.as_array())?;
    for prefer_proto in ["http_stream", "http_hls"] {
        for s in streams {
            if s.get("protocol_name").and_then(|v| v.as_str()) != Some(prefer_proto) {
                continue;
            }
            for f in s.get("format").and_then(|v| v.as_array()).into_iter().flatten() {
                for c in f.get("codec").and_then(|v| v.as_array()).into_iter().flatten() {
                    let base_url = c.get("base_url").and_then(|v| v.as_str()).unwrap_or("");
                    if base_url.is_empty() {
                        continue;
                    }
                    if let Some(first) = c.get("url_info").and_then(|v| v.as_array()).and_then(|a| a.first()) {
                        let host = first.get("host").and_then(|v| v.as_str()).unwrap_or("");
                        let extra = first.get("extra").and_then(|v| v.as_str()).unwrap_or("");
                        if !host.is_empty() {
                            return Some(format!("{host}{base_url}{extra}"));
                        }
                    }
                }
            }
        }
    }
    None
}
