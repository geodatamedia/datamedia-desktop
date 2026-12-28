//! 虎牙（Huya）直播间状态与拉流解析。

use std::collections::HashMap;

use reqwest::header::{REFERER, USER_AGENT};

use super::{capture_first, empty_resolved, pick_default_stream, Platform, MOBILE_UA};
use crate::douyin::{LiveError, ResolvedRoom, DEFAULT_UA};

pub async fn resolve(
    client: &reqwest::Client,
    source_url: &str,
    existing_rid: &str,
) -> Result<ResolvedRoom, LiveError> {
    let rid = if !existing_rid.trim().is_empty() {
        existing_rid.trim().to_string()
    } else {
        Platform::Huya.extract_room_key(source_url)
    };
    if rid.is_empty() {
        return Err(LiveError::Parse("无法从链接中识别虎牙房间号".into()));
    }

    let numeric_id = if rid.chars().all(|c| c.is_ascii_digit()) {
        rid.clone()
    } else {
        resolve_numeric_room_id(client, &rid).await?
    };

    let api_url = format!("https://mp.huya.com/cache.php?m=Live&do=profileRoom&roomid={numeric_id}");
    let text = client
        .get(&api_url)
        .header(USER_AGENT, MOBILE_UA)
        .header(REFERER, "https://m.huya.com/")
        .send()
        .await?
        .text()
        .await?;
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| LiveError::Parse("虎牙直播接口返回异常".into()))?;
    let data = json.get("data").unwrap_or(&serde_json::Value::Null);

    let is_live = data
        .get("liveStatus")
        .and_then(|v| v.as_str())
        .map(|s| s.eq_ignore_ascii_case("ON"))
        .unwrap_or(false);

    let mut out = empty_resolved(rid);
    out.room_id = numeric_id;
    out.is_live = is_live;
    out.status_code = if is_live { 2 } else { 0 };
    out.anchor_name = data
        .pointer("/profileInfo/nick")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    out.title = data
        .pointer("/liveData/introduction")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    out.viewer_count = data
        .pointer("/liveData/totalCount")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    if !is_live {
        return Ok(out);
    }

    let mut stream_urls = HashMap::new();
    for item in data
        .pointer("/stream/baseSteamInfoList")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        let s_name = item.get("sStreamName").and_then(|v| v.as_str()).unwrap_or("");
        if s_name.is_empty() {
            continue;
        }
        if let Some(u) = build_stream_url(item, s_name, "sHlsUrl", "sHlsUrlSuffix", "sHlsAntiCode", "m3u8")
            .or_else(|| build_stream_url(item, s_name, "sFlvUrl", "sFlvUrlSuffix", "sFlvAntiCode", "flv"))
        {
            stream_urls.insert("origin".into(), u);
            break;
        }
    }

    out.stream_url = pick_default_stream(&stream_urls);
    out.stream_urls = stream_urls;
    Ok(out)
}

async fn resolve_numeric_room_id(client: &reqwest::Client, slug: &str) -> Result<String, LiveError> {
    let html = client
        .get(format!("https://www.huya.com/{slug}"))
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, Platform::Huya.referer())
        .send()
        .await?
        .text()
        .await?;
    let id = capture_first(r#""profileRoom"\s*:\s*(\d+)"#, &html);
    if !id.is_empty() {
        return Ok(id);
    }
    let lp = capture_first(r#""lp"\s*:\s*(\d+)"#, &html);
    if !lp.is_empty() {
        return Ok(lp);
    }
    Err(LiveError::Parse("无法解析虎牙房间数字 ID".into()))
}

fn build_stream_url(
    item: &serde_json::Value,
    stream_name: &str,
    url_key: &str,
    suffix_key: &str,
    anti_key: &str,
    default_suffix: &str,
) -> Option<String> {
    let base = item.get(url_key).and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
    let suffix = item.get(suffix_key).and_then(|v| v.as_str()).unwrap_or(default_suffix);
    let anti = item.get(anti_key).and_then(|v| v.as_str()).unwrap_or("");
    Some(if anti.is_empty() {
        format!("{base}/{stream_name}.{suffix}")
    } else {
        format!("{base}/{stream_name}.{suffix}?{anti}")
    })
}
