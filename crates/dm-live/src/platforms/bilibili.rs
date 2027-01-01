//! B站（Bilibili）直播间状态与多清晰度拉流解析。

use std::collections::HashMap;
use std::io::Read;

use flate2::read::ZlibDecoder;
use reqwest::header::{COOKIE, REFERER, USER_AGENT};

use super::{empty_resolved, pick_default_stream, Platform};
use crate::douyin::{LiveError, ResolvedRoom, DEFAULT_UA};
use crate::proto::{DecodedLiveMessage, LiveUser};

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

// ─── B站直播 WebSocket 实时弹幕与礼物协议 ─────────────────────────────────

#[derive(Debug, Clone)]
pub struct BiliDanmuServer {
    pub ws_url: String,
    pub token: String,
    pub buvid: String,
    pub room_id: u64,
}

fn extract_buvid_from_cookie(cookie: &str) -> String {
    for part in cookie.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("buvid3=") {
            return val.trim().to_string();
        }
    }
    String::new()
}

async fn fetch_buvid3(client: &reqwest::Client) -> String {
    let Ok(resp) = client
        .get("https://api.bilibili.com/x/frontend/finger/spi")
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
        .and_then(|j| j.pointer("/data/b_3").and_then(|v| v.as_str()).map(str::to_string))
        .unwrap_or_default()
}

pub async fn fetch_danmu_server(
    client: &reqwest::Client,
    real_room_id: &str,
    custom_cookie: &str,
) -> Result<BiliDanmuServer, LiveError> {
    let room_id: u64 = real_room_id
        .trim()
        .parse()
        .map_err(|_| LiveError::Parse("无效的 B站真实房间号".into()))?;

    let mut buvid = extract_buvid_from_cookie(custom_cookie);
    if buvid.is_empty() {
        buvid = fetch_buvid3(client).await;
    }

    let cookie_header = if custom_cookie.trim().is_empty() {
        if buvid.is_empty() {
            String::new()
        } else {
            format!("buvid3={buvid}")
        }
    } else if custom_cookie.contains("buvid3=") || buvid.is_empty() {
        custom_cookie.trim().to_string()
    } else {
        format!("{}; buvid3={buvid}", custom_cookie.trim())
    };

    let url = format!(
        "https://api.live.bilibili.com/xlive/web-room/v1/index/getDanmuInfo?id={room_id}&type=0"
    );
    let mut req = client
        .get(&url)
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, format!("https://live.bilibili.com/{room_id}"));
    if !cookie_header.is_empty() {
        req = req.header(COOKIE, &cookie_header);
    }

    let mut ws_url = "wss://broadcastlv.chat.bilibili.com:443/sub".to_string();
    let mut token = String::new();

    if let Ok(resp) = req.send().await {
        if let Ok(text) = resp.text().await {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(t) = json.pointer("/data/token").and_then(|v| v.as_str()) {
                    token = t.to_string();
                }
                if let Some(hosts) = json.pointer("/data/host_list").and_then(|v| v.as_array()) {
                    if let Some(first) = hosts.first() {
                        let host = first.get("host").and_then(|v| v.as_str()).unwrap_or("");
                        let wss_port = first
                            .get("wss_port")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(443);
                        if !host.is_empty() {
                            ws_url = format!("wss://{host}:{wss_port}/sub");
                        }
                    }
                }
            }
        }
    }

    Ok(BiliDanmuServer {
        ws_url,
        token,
        buvid,
        room_id,
    })
}

pub fn encode_packet(op: u32, body: &[u8]) -> Vec<u8> {
    let total_len = (16 + body.len()) as u32;
    let mut out = Vec::with_capacity(total_len as usize);
    out.extend_from_slice(&total_len.to_be_bytes());
    out.extend_from_slice(&16u16.to_be_bytes()); // header_len
    out.extend_from_slice(&1u16.to_be_bytes()); // proto_ver
    out.extend_from_slice(&op.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes()); // seq
    out.extend_from_slice(body);
    out
}

pub fn encode_auth_packet(server: &BiliDanmuServer) -> Vec<u8> {
    let payload = serde_json::json!({
        "uid": 0,
        "roomid": server.room_id,
        "protover": 2,
        "buvid": server.buvid,
        "platform": "web",
        "type": 2,
        "key": server.token,
    });
    encode_packet(7, payload.to_string().as_bytes())
}

pub fn encode_heartbeat_packet() -> Vec<u8> {
    encode_packet(2, b"[object Object]")
}

/// 解码 B站二进制 WS 帧（支持 proto_ver=0 原始 JSON 与 proto_ver=2 zlib 嵌套压缩包）。
pub fn decode_packets(bytes: &[u8]) -> Vec<DecodedLiveMessage> {
    let mut out = Vec::new();
    decode_packets_inner(bytes, &mut out, 0);
    out
}

fn decode_packets_inner(bytes: &[u8], out: &mut Vec<DecodedLiveMessage>, depth: u8) {
    if depth > 3 {
        return;
    }
    let mut offset = 0usize;
    while offset + 16 <= bytes.len() {
        let pkt_len = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let header_len = u16::from_be_bytes([bytes[offset + 4], bytes[offset + 5]]) as usize;
        let proto_ver = u16::from_be_bytes([bytes[offset + 6], bytes[offset + 7]]);
        let op = u32::from_be_bytes([
            bytes[offset + 8],
            bytes[offset + 9],
            bytes[offset + 10],
            bytes[offset + 11],
        ]);

        if pkt_len < header_len || header_len < 16 || offset + pkt_len > bytes.len() {
            break;
        }
        let body = &bytes[offset + header_len..offset + pkt_len];
        offset += pkt_len;

        match proto_ver {
            2 => {
                let mut decoder = ZlibDecoder::new(body);
                let mut inflated = Vec::new();
                if decoder.read_to_end(&mut inflated).is_ok() {
                    decode_packets_inner(&inflated, out, depth + 1);
                }
            }
            0 | 1 => {
                if op == 5 {
                    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) {
                        if let Some(msg) = parse_bili_cmd(&json) {
                            out.push(msg);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_bili_cmd(json: &serde_json::Value) -> Option<DecodedLiveMessage> {
    let cmd = json.get("cmd").and_then(|v| v.as_str())?;
    let base_cmd = cmd.split(':').next().unwrap_or(cmd);

    match base_cmd {
        "DANMU_MSG" => {
            let info = json.get("info")?.as_array()?;
            let content = info.get(1)?.as_str()?.trim().to_string();
            if content.is_empty() {
                return None;
            }
            let user_arr = info.get(2).and_then(|v| v.as_array());
            let uid = user_arr
                .and_then(|a| a.first())
                .and_then(|v| v.as_i64())
                .map(|n| n.to_string())
                .unwrap_or_default();
            let uname = user_arr
                .and_then(|a| a.get(1))
                .and_then(|v| v.as_str())
                .unwrap_or("B站观众")
                .to_string();
            Some(DecodedLiveMessage::Chat {
                user: LiveUser {
                    id: uid,
                    nickname: uname,
                    display_id: String::new(),
                },
                content,
            })
        }
        "SEND_GIFT" => {
            let d = json.get("data")?;
            let uid = d
                .get("uid")
                .and_then(|v| v.as_i64())
                .map(|n| n.to_string())
                .unwrap_or_default();
            let uname = d
                .get("uname")
                .and_then(|v| v.as_str())
                .unwrap_or("B站观众")
                .to_string();
            let gift_id = d.get("giftId").and_then(|v| v.as_u64()).unwrap_or(0);
            let gift_name = d
                .get("giftName")
                .and_then(|v| v.as_str())
                .unwrap_or("礼物")
                .to_string();
            let num = d.get("num").and_then(|v| v.as_i64()).unwrap_or(1).max(1);
            let coin_type = d.get("coin_type").and_then(|v| v.as_str()).unwrap_or("");
            let total_coin = d.get("total_coin").and_then(|v| v.as_i64()).unwrap_or(0);
            // 金瓜子 100 = 1 电池（0.1元），与抖币同量级便于统一统计与大额提醒
            let unit_val = if coin_type == "gold" && total_coin > 0 {
                (total_coin / 100 / num).max(1)
            } else {
                0
            };
            Some(DecodedLiveMessage::Gift {
                user: LiveUser {
                    id: uid,
                    nickname: uname,
                    display_id: String::new(),
                },
                gift_id,
                gift_name,
                diamond_count: unit_val,
                combo_count: num,
                group_id: 0,
                repeat_end: true,
                combo: false,
            })
        }
        "SUPER_CHAT_MESSAGE" | "SUPER_CHAT_MESSAGE_JPN" => {
            let d = json.get("data")?;
            let uid = d
                .get("uid")
                .and_then(|v| v.as_i64())
                .map(|n| n.to_string())
                .unwrap_or_default();
            let uname = d
                .pointer("/user_info/uname")
                .and_then(|v| v.as_str())
                .unwrap_or("B站观众")
                .to_string();
            let price = d.get("price").and_then(|v| v.as_i64()).unwrap_or(0);
            let message = d
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let gift_name = if message.is_empty() {
                format!("醒目留言(¥{price})")
            } else {
                format!("醒目留言(¥{price}): {message}")
            };
            Some(DecodedLiveMessage::Gift {
                user: LiveUser {
                    id: uid,
                    nickname: uname,
                    display_id: String::new(),
                },
                gift_id: 0,
                gift_name,
                diamond_count: (price * 10).max(0),
                combo_count: 1,
                group_id: 0,
                repeat_end: true,
                combo: false,
            })
        }
        "GUARD_BUY" => {
            let d = json.get("data")?;
            let uid = d
                .get("uid")
                .and_then(|v| v.as_i64())
                .map(|n| n.to_string())
                .unwrap_or_default();
            let uname = d
                .get("username")
                .and_then(|v| v.as_str())
                .unwrap_or("B站观众")
                .to_string();
            let gift_name = d
                .get("gift_name")
                .and_then(|v| v.as_str())
                .unwrap_or("大航海")
                .to_string();
            let num = d.get("num").and_then(|v| v.as_i64()).unwrap_or(1).max(1);
            let price = d.get("price").and_then(|v| v.as_i64()).unwrap_or(0);
            Some(DecodedLiveMessage::Gift {
                user: LiveUser {
                    id: uid,
                    nickname: uname,
                    display_id: String::new(),
                },
                gift_id: 0,
                gift_name,
                diamond_count: (price / 100).max(0),
                combo_count: num,
                group_id: 0,
                repeat_end: true,
                combo: false,
            })
        }
        "ONLINE_RANK_COUNT" => {
            let count = json.pointer("/data/count").and_then(|v| v.as_i64())?;
            Some(DecodedLiveMessage::RoomUserSeq {
                total_viewers: count,
            })
        }
        "WATCHED_CHANGE" => {
            let count = json.pointer("/data/num").and_then(|v| v.as_i64())?;
            Some(DecodedLiveMessage::RoomUserSeq {
                total_viewers: count,
            })
        }
        "PREPARING" => Some(DecodedLiveMessage::Control { status: 3 }),
        _ => None,
    }
}
