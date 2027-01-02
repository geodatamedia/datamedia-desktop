//! 多平台直播间并发监控与自动录制引擎（抖音 / B站 / 快手 / 虎牙 / 小红书 / TikTok）。

pub mod douyin;
pub mod hub;
pub mod platforms;
pub mod proto;
pub mod recorder;
pub mod session;
pub mod ws;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub use douyin::LiveError;
pub use hub::{
    LiveDashboardSnapshot, LiveEventPush, LiveHubEvent, LiveMonitorHub, LiveRecordReady,
    LiveRoomSnapshot, SignFuture, WsSigner,
};
pub use session::{send_webhook_notice_result, RealtimeAsrHandler, RealtimeStreamRequest};

static PRNG_STATE: AtomicU64 = AtomicU64::new(0);

pub(crate) fn next_u64() -> u64 {
    let mut x = PRNG_STATE.load(Ordering::Relaxed);
    if x == 0 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        x = nanos ^ (std::process::id() as u64).wrapping_mul(0x517c_c1b7_2722_0a95) ^ 0x2545_f491_4f6c_dd1d;
        if x == 0 {
            x = 0x9e37_79b9_7f4a_7c15;
        }
    }
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    PRNG_STATE.store(x, Ordering::Relaxed);
    x.wrapping_mul(0x2545_f491_4f6c_dd1d)
}

pub(crate) fn fill_random_bytes(buf: &mut [u8]) {
    let mut i = 0;
    while i < buf.len() {
        let bytes = next_u64().to_le_bytes();
        for b in bytes {
            if i < buf.len() {
                buf[i] = b;
                i += 1;
            }
        }
    }
}

pub(crate) fn random_range_u64(min_inclusive: u64, max_inclusive: u64) -> u64 {
    if max_inclusive <= min_inclusive {
        return min_inclusive;
    }
    let span = max_inclusive - min_inclusive + 1;
    min_inclusive + (next_u64() % span)
}
