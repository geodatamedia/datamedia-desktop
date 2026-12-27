//! 抖音直播间信息解析、ttwid 获取与 WebSocket 握手参数构建。

use std::time::Duration;

use regex::Regex;
use reqwest::header::{COOKIE, REFERER, USER_AGENT};

pub const DEFAULT_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, thiserror::Error)]
pub enum LiveError {
    #[error("数据库错误: {0}")]
    Db(#[from] dm_db::DbError),
    #[error("网络请求失败: {0}")]
    Http(#[from] reqwest::Error),
    #[error("解析直播间失败: {0}")]
    Parse(String),
    #[error("WebSocket 错误: {0}")]
    Ws(#[from] crate::ws::WsError),
}

#[derive(Debug, Clone)]
pub struct ResolvedRoom {
    pub web_rid: String,
    pub room_id: String,
    pub is_live: bool,
    pub status_code: i64,
    pub title: String,
    pub anchor_name: String,
    pub viewer_count: i64,
    pub user_unique_id: String,
    pub ttwid: String,
    pub cookie_header: String,
    pub stream_url: String,
    pub stream_urls: std::collections::HashMap<String, String>,
}

impl ResolvedRoom {
    /// 按用户选择的清晰度档位选流（origin/hd/sd/ld），缺档自动优雅降级。
    pub fn select_stream_url(&self, quality: &str) -> &str {
        let order: &[&str] = match quality.trim().to_ascii_lowercase().as_str() {
            "hd" => &["hd", "origin", "sd", "ld", "default"],
            "sd" => &["sd", "ld", "hd", "origin", "default"],
            "ld" => &["ld", "sd", "hd", "origin", "default"],
            _ => &["origin", "hd", "sd", "ld", "default"],
        };
        for key in order {
            if let Some(u) = self.stream_urls.get(*key) {
                if !u.trim().is_empty() {
                    return u.as_str();
                }
            }
        }
        self.stream_url.as_str()
    }
}

/// 从用户输入（直播间 URL / 分享文案 / 纯房间号）提取 web_rid。
pub fn extract_web_rid(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return trimmed.to_string();
    }
    if let Ok(re) = Regex::new(r"live\.douyin\.com/([0-9A-Za-z_-]+)") {
        if let Some(caps) = re.captures(trimmed) {
            if let Some(m) = caps.get(1) {
                return m.as_str().to_string();
            }
        }
    }
    String::new()
}

/// 提取分享文案中的第一条 URL。
pub fn extract_first_url(input: &str) -> String {
    let trimmed = input.trim();
    if let Ok(re) = Regex::new(r#"https?://[^\s\u4e00-\u9fa5，。？！、“”‘’（）《》【】]+"#) {
        if let Some(m) = re.find(trimmed) {
            return m.as_str().to_string();
        }
    }
    trimmed.to_string()
}

pub fn build_http_client(proxy_url: Option<&str>) -> Result<reqwest::Client, LiveError> {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(8));
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        if let Ok(proxy) = reqwest::Proxy::all(p) {
            builder = builder.proxy(proxy);
        }
    }
    Ok(builder.build()?)
}

fn parse_ttwid_from_cookie(cookie: &str) -> Option<String> {
    for part in cookie.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("ttwid=") {
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

async fn fetch_ttwid(client: &reqwest::Client) -> Result<String, LiveError> {
    let resp = client
        .get("https://live.douyin.com/")
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, "https://live.douyin.com/")
        .send()
        .await?;

    for value in resp.headers().get_all(reqwest::header::SET_COOKIE) {
        if let Ok(s) = value.to_str() {
            if let Some(ttwid) = parse_ttwid_from_cookie(s) {
                return Ok(ttwid);
            }
        }
    }
    Ok(String::new())
}

fn random_unique_id() -> String {
    let n = crate::random_range_u64(7_300_000_000_000_000_000u64, 7_999_999_999_999_999_999u64);
    n.to_string()
}

pub async fn resolve_room(
    client: &reqwest::Client,
    source_url: &str,
    existing_web_rid: &str,
    custom_cookie: &str,
) -> Result<ResolvedRoom, LiveError> {
    let mut web_rid = if !existing_web_rid.trim().is_empty() {
        existing_web_rid.trim().to_string()
    } else {
        extract_web_rid(source_url)
    };

    // 短链（如 v.douyin.com）先跟踪重定向提取 web_rid
    if web_rid.is_empty() && source_url.starts_with("http") {
        let resp = client
            .get(source_url)
            .header(USER_AGENT, DEFAULT_UA)
            .send()
            .await?;
        let final_url = resp.url().as_str().to_string();
        web_rid = extract_web_rid(&final_url);
        if web_rid.is_empty() {
            if let Ok(re) = Regex::new(r"web_rid=([0-9A-Za-z_-]+)") {
                if let Some(caps) = re.captures(&final_url) {
                    if let Some(m) = caps.get(1) {
                        web_rid = m.as_str().to_string();
                    }
                }
            }
        }
    }

    if web_rid.is_empty() {
        return Err(LiveError::Parse("无法从链接中解析出抖音直播间号 (web_rid)".into()));
    }

    let mut ttwid = parse_ttwid_from_cookie(custom_cookie).unwrap_or_default();
    if ttwid.is_empty() {
        ttwid = fetch_ttwid(client).await.unwrap_or_default();
    }

    let cookie_header = if !custom_cookie.trim().is_empty() {
        if parse_ttwid_from_cookie(custom_cookie).is_some() || ttwid.is_empty() {
            custom_cookie.trim().to_string()
        } else {
            format!("ttwid={ttwid}; {}", custom_cookie.trim())
        }
    } else if !ttwid.is_empty() {
        format!("ttwid={ttwid}; __ac_nonce=0123456789abcdef01234")
    } else {
        "__ac_nonce=0123456789abcdef01234".to_string()
    };

    // web/enter 接口带完整登录态 Cookie 但缺 a_bogus 时会返回空响应；
    // 因此房间元数据查询只带 ttwid + __ac_nonce，完整登录态 Cookie 专用于 WebSocket 推送握手。
    let enter_cookie = if !ttwid.is_empty() {
        format!("ttwid={ttwid}; __ac_nonce=0123456789abcdef01234")
    } else {
        "__ac_nonce=0123456789abcdef01234".to_string()
    };

    let enter_url = format!(
        "https://live.douyin.com/webcast/room/web/enter/?aid=6383&app_name=douyin_web&live_id=1&device_platform=web&language=zh-CN&enter_from=web_live&cookie_enabled=true&screen_width=1920&screen_height=1080&browser_language=zh-CN&browser_platform=MacIntel&browser_name=Chrome&browser_version=131.0.0.0&web_rid={web_rid}"
    );

    let resp = client
        .get(&enter_url)
        .header(USER_AGENT, DEFAULT_UA)
        .header(REFERER, format!("https://live.douyin.com/{web_rid}"))
        .header(COOKIE, &enter_cookie)
        .send()
        .await?;

    let text = resp.text().await?;
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| LiveError::Parse("直播间接口返回非 JSON，可能触发风控，请尝试配置 Cookie 或代理".into()))?;

    let data = json.get("data").unwrap_or(&serde_json::Value::Null);
    let room_obj = data
        .get("data")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .unwrap_or(&serde_json::Value::Null);

    let room_id = room_obj
        .get("id_str")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| room_obj.get("id").and_then(|v| v.as_i64()).map(|n| n.to_string()))
        .unwrap_or_default();

    let status_code = room_obj
        .get("status")
        .and_then(|v| v.as_i64())
        .or_else(|| data.get("room_status").and_then(|v| v.as_i64()))
        .unwrap_or(4);

    let is_live = status_code == 2 && !room_id.is_empty();

    let title = room_obj
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let anchor_name = room_obj
        .get("owner")
        .and_then(|o| o.get("nickname"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            data.get("user")
                .and_then(|u| u.get("nickname"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("")
        .to_string();

    let viewer_count = room_obj
        .get("user_count_str")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<i64>().ok())
        .or_else(|| {
            room_obj
                .get("room_view_stats")
                .and_then(|s| s.get("display_value"))
                .and_then(|v| v.as_i64())
        })
        .unwrap_or(0);

    let user_unique_id = data
        .get("user")
        .and_then(|u| u.get("id_str"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(random_unique_id);

    let stream_urls = extract_stream_urls(room_obj);
    let stream_url = stream_urls
        .get("origin")
        .or_else(|| stream_urls.get("hd"))
        .or_else(|| stream_urls.get("sd"))
        .or_else(|| stream_urls.get("ld"))
        .or_else(|| stream_urls.get("default"))
        .cloned()
        .unwrap_or_default();

    Ok(ResolvedRoom {
        web_rid,
        room_id,
        is_live,
        status_code,
        title,
        anchor_name,
        viewer_count,
        user_unique_id,
        ttwid,
        cookie_header,
        stream_url,
        stream_urls,
    })
}

fn pick_quality_url(map: &serde_json::Value) -> String {
    let Some(obj) = map.as_object() else {
        return String::new();
    };
    for key in ["FULL_HD1", "HD1", "SD1", "SD2", "ORIGIN"] {
        if let Some(url) = obj
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.starts_with("http"))
        {
            return url.to_string();
        }
    }
    for value in obj.values() {
        if let Some(url) = value
            .as_str()
            .map(str::trim)
            .filter(|s| s.starts_with("http"))
        {
            return url.to_string();
        }
    }
    String::new()
}

fn insert_quality_map(
    out: &mut std::collections::HashMap<String, String>,
    map_val: &serde_json::Value,
) {
    let Some(obj) = map_val.as_object() else {
        return;
    };
    let mappings: &[(&str, &[&str])] = &[
        ("origin", &["FULL_HD1", "ORIGIN", "UHD"]),
        ("hd", &["HD1"]),
        ("sd", &["SD2"]),
        ("ld", &["SD1"]),
    ];
    for (norm_key, raw_keys) in mappings {
        if out.contains_key(*norm_key) {
            continue;
        }
        for rk in *raw_keys {
            if let Some(u) = obj
                .get(*rk)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| s.starts_with("http"))
            {
                out.insert((*norm_key).to_string(), u.to_string());
                break;
            }
        }
    }
    if !out.contains_key("default") {
        let fallback = pick_quality_url(map_val);
        if !fallback.is_empty() {
            out.insert("default".to_string(), fallback);
        }
    }
}

fn extract_stream_urls(room_obj: &serde_json::Value) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let Some(su) = room_obj.get("stream_url") else {
        return out;
    };
    if let Some(flv_map) = su.get("flv_pull_url") {
        insert_quality_map(&mut out, flv_map);
    }
    if let Some(hls_map) = su.get("hls_pull_url_map") {
        insert_quality_map(&mut out, hls_map);
    }
    if !out.contains_key("default") {
        if let Some(hls) = su
            .get("hls_pull_url")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.starts_with("http"))
        {
            out.insert("default".to_string(), hls.to_string());
        }
    }
    out
}

pub const WEBCAST_SDK_VERSION: &str = "1.0.15";

pub struct ImFetchInit {
    pub cursor: String,
    pub internal_ext: String,
}

/// 模拟抖音网页端建连前先调一次 /webcast/im/fetch/，拿到初始 cursor 与 internal_ext；
/// 若传入断线前保存的 resume_cursor / resume_ext，则用于续传，降低断线重连空窗漏单。
pub async fn fetch_im_init(
    client: &reqwest::Client,
    room: &ResolvedRoom,
    resume_cursor: &str,
    resume_ext: &str,
) -> ImFetchInit {
    let enc_cursor: String = url::form_urlencoded::byte_serialize(resume_cursor.as_bytes()).collect();
    let enc_ext: String = url::form_urlencoded::byte_serialize(resume_ext.as_bytes()).collect();
    let url = format!(
        "https://live.douyin.com/webcast/im/fetch/?aid=6383&app_name=douyin_web&live_id=1&device_platform=web&language=zh-CN&cookie_enabled=true&screen_width=1920&screen_height=1080&browser_language=zh-CN&browser_platform=MacIntel&browser_name=Mozilla&browser_version=5.0&room_id={}&identity=audience&user_unique_id={}&cursor={enc_cursor}&internal_ext={enc_ext}&fetch_rule=1&last_rtt=0&live_reason=&resp_content_type=protobuf&version_code=180800&webcast_sdk_version={WEBCAST_SDK_VERSION}&update_version_code={WEBCAST_SDK_VERSION}",
        room.room_id, room.user_unique_id
    );
    // 优先用完整登录态 Cookie 调 im/fetch（拿到登录态的 cursor/internal_ext），失败再回退轻量 ttwid Cookie
    let enter_cookie = if !room.ttwid.is_empty() {
        format!("ttwid={}; __ac_nonce=0123456789abcdef01234", room.ttwid)
    } else {
        room.cookie_header.clone()
    };

    for (label, ck) in [("full", room.cookie_header.as_str()), ("anon", enter_cookie.as_str())] {
        if let Ok(resp) = client
            .get(&url)
            .header(USER_AGENT, DEFAULT_UA)
            .header(REFERER, format!("https://live.douyin.com/{}", room.web_rid))
            .header(COOKIE, ck)
            .send()
            .await
        {
            if let Ok(bytes) = resp.bytes().await {
                if let Some(parsed) = crate::proto::decode_response(&bytes) {
                    if !parsed.cursor.is_empty() || !parsed.internal_ext.is_empty() {
                        if cfg!(debug_assertions) {
                            eprintln!(
                                "[dm-live] im/fetch ok ({label}) room={} resume={} cursor_len={} ext_len={}",
                                room.web_rid,
                                !resume_cursor.is_empty(),
                                parsed.cursor.len(),
                                parsed.internal_ext.len()
                            );
                        }
                        return ImFetchInit {
                            cursor: if parsed.cursor.is_empty() {
                                resume_cursor.to_string()
                            } else {
                                parsed.cursor
                            },
                            internal_ext: if parsed.internal_ext.is_empty() {
                                resume_ext.to_string()
                            } else {
                                parsed.internal_ext
                            },
                        };
                    }
                }
            }
        }
    }
    ImFetchInit {
        cursor: resume_cursor.to_string(),
        internal_ext: resume_ext.to_string(),
    }
}

pub fn build_ws_push_url(
    room: &ResolvedRoom,
    signature: &str,
    cursor: &str,
    internal_ext: &str,
) -> String {
    let base = format!(
        "wss://webcast100-ws-web-lf.douyin.com/webcast/im/push/v2/?app_name=douyin_web&version_code=180800&webcast_sdk_version={WEBCAST_SDK_VERSION}&update_version_code={WEBCAST_SDK_VERSION}&compress=gzip&device_platform=web&cookie_enabled=true&screen_width=1920&screen_height=1080&browser_language=zh-CN&browser_platform=MacIntel&browser_name=Mozilla&browser_version=5.0%20(Macintosh;%20Intel%20Mac%20OS%20X%2010_15_7)%20AppleWebKit/537.36%20(KHTML,%20like%20Gecko)%20Chrome/131.0.0.0%20Safari/537.36&browser_online=true&tz_name=Asia/Shanghai&cursor={cursor}&internal_ext={internal_ext}&host=https://live.douyin.com&aid=6383&live_id=1&did_rule=3&endpoint=live_pc&support_wrds=1&user_unique_id={}&im_path=/webcast/im/fetch/&identity=audience&need_persist_msg_count=15&insert_task_id=&live_reason=&room_id={}&heartbeatDuration=0",
        room.user_unique_id, room.room_id
    );
    if signature.is_empty() {
        return base;
    }
    let encoded: String = url::form_urlencoded::byte_serialize(signature.as_bytes()).collect();
    format!("{base}&signature={encoded}")
}

/// 生成抖音 webmssdk frontierSign 所需的 X-MS-STUB（MD5 32 位小写十六进制）。
pub fn build_x_ms_stub(room_id: &str, user_unique_id: &str) -> String {
    let raw = format!(
        "live_id=1,aid=6383,version_code=180800,webcast_sdk_version={WEBCAST_SDK_VERSION},room_id={room_id},sub_room_id=,sub_channel_id=,did_rule=3,user_unique_id={user_unique_id},device_platform=web,device_type=,ac=,identity=audience"
    );
    md5_hex(raw.as_bytes())
}

/// 零依赖纯 Rust RFC 1321 MD5（用于计算 X-MS-STUB）。
pub fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = input.to_vec();
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            let o = i * 4;
            *word = u32::from_le_bytes([chunk[o], chunk[o + 1], chunk[o + 2], chunk[o + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    digest[0..4].copy_from_slice(&a0.to_le_bytes());
    digest[4..8].copy_from_slice(&b0.to_le_bytes());
    digest[8..12].copy_from_slice(&c0.to_le_bytes());
    digest[12..16].copy_from_slice(&d0.to_le_bytes());
    let mut out = String::with_capacity(32);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_rfc1321_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    }
}
