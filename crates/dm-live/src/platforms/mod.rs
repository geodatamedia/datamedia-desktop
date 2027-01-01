//! 多平台直播适配器模块（抖音 / B站 / 快手 / 虎牙 / 小红书 / TikTok）。
//! 每个平台独立子模块，通过统一的 `Platform` 枚举与 `resolve_platform_room` 调度，
//! 新增平台只需添加一个子模块并注册到 `Platform`。

pub mod bilibili;
mod huya;
mod kuaishou;
mod tiktok;
mod xiaohongshu;

use std::collections::HashMap;

use regex::Regex;

use crate::douyin::{extract_web_rid, resolve_room as resolve_douyin, LiveError, ResolvedRoom};

pub(crate) const MOBILE_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Douyin,
    Bilibili,
    Kuaishou,
    Huya,
    Xiaohongshu,
    Tiktok,
}

impl Platform {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bilibili" | "bili" => Self::Bilibili,
            "kuaishou" | "ks" => Self::Kuaishou,
            "huya" => Self::Huya,
            "xiaohongshu" | "xhs" => Self::Xiaohongshu,
            "tiktok" => Self::Tiktok,
            _ => Self::Douyin,
        }
    }

    pub fn detect(input: &str) -> Self {
        let lower = input.to_ascii_lowercase();
        if lower.contains("bilibili.com") || lower.contains("b23.tv") {
            Self::Bilibili
        } else if lower.contains("kuaishou.com") || lower.contains("chenzhongtech.com") {
            Self::Kuaishou
        } else if lower.contains("huya.com") {
            Self::Huya
        } else if lower.contains("xiaohongshu.com") || lower.contains("xhslink.com") {
            Self::Xiaohongshu
        } else if lower.contains("tiktok.com") {
            Self::Tiktok
        } else {
            Self::Douyin
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Douyin => "douyin",
            Self::Bilibili => "bilibili",
            Self::Kuaishou => "kuaishou",
            Self::Huya => "huya",
            Self::Xiaohongshu => "xiaohongshu",
            Self::Tiktok => "tiktok",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Douyin => "抖音",
            Self::Bilibili => "B站",
            Self::Kuaishou => "快手",
            Self::Huya => "虎牙",
            Self::Xiaohongshu => "小红书",
            Self::Tiktok => "TikTok",
        }
    }

    pub const fn referer(self) -> &'static str {
        match self {
            Self::Douyin => "https://live.douyin.com/",
            Self::Bilibili => "https://live.bilibili.com/",
            Self::Kuaishou => "https://live.kuaishou.com/",
            Self::Huya => "https://www.huya.com/",
            Self::Xiaohongshu => "https://www.xiaohongshu.com/",
            Self::Tiktok => "https://www.tiktok.com/",
        }
    }

    /// 是否支持 WebSocket 实时弹幕/礼物推送。
    pub const fn supports_danmaku(self) -> bool {
        matches!(self, Self::Douyin | Self::Bilibili)
    }

    /// 提取房间标识（用于去重与界面展示）。
    pub fn extract_room_key(self, input: &str) -> String {
        let trimmed = input.trim();
        match self {
            Self::Douyin => extract_web_rid(trimmed),
            Self::Bilibili => capture_first(r"live\.bilibili\.com/(?:blanc/|h5/)?(\d+)", trimmed),
            Self::Kuaishou => capture_first(r"live\.kuaishou\.com/u/([^/?#\s]+)", trimmed),
            Self::Huya => {
                let v = capture_first(r"huya\.com/([0-9A-Za-z_-]+)", trimmed);
                if matches!(v.as_str(), "g" | "l" | "m" | "video") {
                    String::new()
                } else {
                    v
                }
            }
            Self::Xiaohongshu => {
                let id = capture_first(r"livestream/(?:[0-9A-Za-z_-]+/)?(\d+)", trimmed);
                if !id.is_empty() {
                    id
                } else {
                    capture_first(r"room_?[iI]d=(\d+)", trimmed)
                }
            }
            Self::Tiktok => {
                let user = capture_first(r"tiktok\.com/@([^/?#\s]+)", trimmed);
                if user.is_empty() {
                    String::new()
                } else {
                    format!("@{user}")
                }
            }
        }
    }
}

/// 统一入口：根据平台分发到对应适配器解析开播状态与多清晰度流地址。
pub async fn resolve_platform_room(
    client: &reqwest::Client,
    platform: Platform,
    source_url: &str,
    existing_rid: &str,
    custom_cookie: &str,
) -> Result<ResolvedRoom, LiveError> {
    match platform {
        Platform::Douyin => resolve_douyin(client, source_url, existing_rid, custom_cookie).await,
        Platform::Bilibili => bilibili::resolve(client, source_url, existing_rid, custom_cookie).await,
        Platform::Kuaishou => kuaishou::resolve(client, source_url, existing_rid, custom_cookie).await,
        Platform::Huya => huya::resolve(client, source_url, existing_rid).await,
        Platform::Xiaohongshu => xiaohongshu::resolve(client, source_url, existing_rid).await,
        Platform::Tiktok => tiktok::resolve(client, source_url, existing_rid).await,
    }
}

pub(crate) fn capture_first(pattern: &str, text: &str) -> String {
    Regex::new(pattern)
        .ok()
        .and_then(|re| re.captures(text))
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

pub(crate) fn empty_resolved(web_rid: String) -> ResolvedRoom {
    ResolvedRoom {
        web_rid,
        room_id: String::new(),
        is_live: false,
        status_code: 0,
        title: String::new(),
        anchor_name: String::new(),
        viewer_count: 0,
        user_unique_id: String::new(),
        ttwid: String::new(),
        cookie_header: String::new(),
        stream_url: String::new(),
        stream_urls: HashMap::new(),
    }
}

pub(crate) fn pick_default_stream(urls: &HashMap<String, String>) -> String {
    urls.get("origin")
        .or_else(|| urls.get("hd"))
        .or_else(|| urls.get("sd"))
        .or_else(|| urls.get("ld"))
        .or_else(|| urls.get("default"))
        .cloned()
        .unwrap_or_default()
}

/// 从 HTML 中提取类似 `window.__INITIAL_STATE__={...};` 的完整 JSON 对象。
pub(crate) fn extract_js_object(html: &str, marker: &str) -> Option<serde_json::Value> {
    let idx = html.find(marker)?;
    let rest = &html[idx + marker.len()..];
    let start = rest.find('{')?;
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    let slice = &rest[start..=i];
                    let sanitized = slice.replace(":undefined", ":null");
                    return serde_json::from_str(&sanitized).ok();
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_major_platforms() {
        assert_eq!(Platform::detect("https://live.douyin.com/123456"), Platform::Douyin);
        assert_eq!(Platform::detect("https://live.bilibili.com/21452505"), Platform::Bilibili);
        assert_eq!(Platform::detect("https://live.kuaishou.com/u/3xabc123"), Platform::Kuaishou);
        assert_eq!(Platform::detect("https://www.huya.com/660000"), Platform::Huya);
        assert_eq!(Platform::detect("https://xhslink.com/a/abc123"), Platform::Xiaohongshu);
        assert_eq!(Platform::detect("https://www.tiktok.com/@creator/live"), Platform::Tiktok);
    }

    #[test]
    fn extracts_room_keys() {
        assert_eq!(
            Platform::Bilibili.extract_room_key("https://live.bilibili.com/blanc/21452505?from=web"),
            "21452505"
        );
        assert_eq!(
            Platform::Kuaishou.extract_room_key("https://live.kuaishou.com/u/test_user?foo=1"),
            "test_user"
        );
        assert_eq!(
            Platform::Huya.extract_room_key("https://www.huya.com/660000"),
            "660000"
        );
        assert_eq!(
            Platform::Tiktok.extract_room_key("https://www.tiktok.com/@demo_host/live"),
            "@demo_host"
        );
    }
}
