/// 短于这个窗口不更新速度，避免一块缓冲被当成整秒。
pub const SPEED_MIN_WINDOW_SECS: f64 = 0.5;

/// 用累计字节算速度。第一笔只当起点，之后不满半秒沿用上次结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedState {
    pub bytes: u64,
    pub speed: u64,
    primed: bool,
}

impl SpeedState {
    pub fn new(bytes: u64) -> Self {
        Self {
            bytes,
            speed: 0,
            primed: false,
        }
    }

    /// 返回当前应展示的速度（字节/秒），以及调用方是否该把计时起点拨到现在。
    pub fn observe(&mut self, downloaded: u64, elapsed_secs: f64) -> (u64, bool) {
        if !self.primed {
            self.primed = true;
            self.bytes = downloaded;
            return (0, true);
        }
        if downloaded < self.bytes {
            self.bytes = downloaded;
            return (self.speed, true);
        }
        if elapsed_secs < SPEED_MIN_WINDOW_SECS {
            return (self.speed, false);
        }
        let delta = downloaded - self.bytes;
        self.speed = if elapsed_secs > 0.0 {
            (delta as f64 / elapsed_secs) as u64
        } else {
            0
        };
        self.bytes = downloaded;
        (self.speed, true)
    }
}

/// `floor(completed / total * 1000) / 1000`。总大小未知时返回 0。
pub fn progress_ratio(completed: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let scaled = (completed as f64) / (total as f64) * 1000.0;
    scaled.floor() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_keeps_three_decimals() {
        assert_eq!(progress_ratio(1, 3), 0.333);
        assert_eq!(progress_ratio(0, 0), 0.0);
    }

    #[test]
    fn speed_ignores_sub_window() {
        let mut state = SpeedState::new(0);
        assert_eq!(state.observe(0, 0.0), (0, true));
        assert_eq!(state.observe(100, 0.1), (0, false));
        let (speed, reset) = state.observe(1000, 0.5);
        assert!(reset);
        assert_eq!(speed, 2000);
    }
}
