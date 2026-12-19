use std::future::Future;
use std::time::Duration;

/// 默认 3 次，间隔按第几次失败线性增加。
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub delay: Duration,
    pub label: &'static str,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            delay: Duration::from_millis(1000),
            label: "HTTP",
        }
    }
}

pub struct RetryableError<E> {
    pub error: E,
    pub retryable: bool,
}

/// 429 和 5xx 会重试。其它已收到的状态不重试。
pub fn is_retryable_status(status: u16) -> bool {
    status == 429 || (500..=599).contains(&status)
}

/// 第 `attempt` 次失败后的等待时间，从 1 开始。
pub fn retry_delay(policy: &RetryPolicy, attempt: u32) -> Duration {
    policy.delay.saturating_mul(attempt)
}

/**
 * 执行带重试的操作。
 * 不可重试的错误和最后一次失败都会原样返回，不改成成功。
 */
pub async fn with_retry<T, E, F, Fut>(policy: RetryPolicy, mut operation: F) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, RetryableError<E>>>,
{
    if policy.max_attempts == 0 {
        return match operation().await {
            Ok(value) => Ok(value),
            Err(error) => Err(error.error),
        };
    }
    let mut attempt = 1;
    loop {
        match operation().await {
            Ok(value) => return Ok(value),
            Err(error) if !error.retryable || attempt >= policy.max_attempts => {
                return Err(error.error);
            }
            Err(_error) => {
                tokio::time::sleep(retry_delay(&policy, attempt)).await;
                attempt += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[tokio::test]
    async fn retries_then_succeeds() {
        let hits = AtomicU32::new(0);
        let result = with_retry(
            RetryPolicy {
                max_attempts: 3,
                delay: Duration::ZERO,
                label: "test",
            },
            || async {
                let seen = hits.fetch_add(1, Ordering::SeqCst);
                if seen < 2 {
                    Err(RetryableError {
                        error: "no",
                        retryable: true,
                    })
                } else {
                    Ok(7)
                }
            },
        )
        .await;
        assert_eq!(result, Ok(7));
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn stops_on_non_retryable() {
        let result: Result<(), &str> = with_retry(
            RetryPolicy {
                max_attempts: 3,
                delay: Duration::ZERO,
                label: "test",
            },
            || async {
                Err(RetryableError {
                    error: "gone",
                    retryable: false,
                })
            },
        )
        .await;
        assert_eq!(result, Err("gone"));
    }
}
