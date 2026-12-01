use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const SLICE_MS: u64 = 35;

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

/// Thread-safe async token-bucket rate limiter supporting live dynamic reconfiguration.
/// Used hierarchically for both Global speed limiting and Per-Task speed limiting.
pub struct SpeedLimiter {
    /// `0` denotes unlimited bandwidth.
    limit_bps: AtomicU64,
    bucket: Mutex<BucketState>,
}

impl SpeedLimiter {
    pub fn new(limit_bps: Option<u64>) -> Self {
        let initial = limit_bps.unwrap_or(0);
        let initial_burst = if initial > 0 {
            ((initial as f64) * 0.05).max(1024.0)
        } else {
            0.0
        };

        Self {
            limit_bps: AtomicU64::new(initial),
            bucket: Mutex::new(BucketState {
                tokens: initial_burst,
                last_refill: Instant::now(),
            }),
        }
    }

    /// Dynamically updates the rate limit in bytes/sec (`None` or `Some(0)` disables throttling).
    pub fn set_limit_bps(&self, limit_bps: Option<u64>) {
        let val = limit_bps.unwrap_or(0);
        self.limit_bps.store(val, Ordering::Release);
        let mut state = self.bucket.lock();
        let now = Instant::now();
        state.last_refill = now;
        if val > 0 {
            let max_burst = ((val as f64) * 0.10).max(2048.0);
            state.tokens = state.tokens.min(max_burst);
        } else {
            state.tokens = 0.0;
        }
    }

    /// Returns the currently configured speed limit in bytes/sec, or `None` if unlimited.
    pub fn limit_bps(&self) -> Option<u64> {
        let val = self.limit_bps.load(Ordering::Acquire);
        if val == 0 {
            None
        } else {
            Some(val)
        }
    }

    /// Smoothly paces `bytes` in small 25-50ms intervals using a refill-only token bucket.
    /// Never holds the internal mutex across `.await` and leaves zero phantom debt if cancelled.
    pub async fn acquire(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }

        let mut remaining = bytes as f64;

        while remaining > 0.5 {
            let limit = self.limit_bps.load(Ordering::Acquire);
            if limit == 0 {
                return;
            }

            let rate = limit as f64;
            // Max burst ~100ms worth of bandwidth (minimum 2 KiB) for smooth TCP pacing
            let max_burst = (rate * 0.10).max(2048.0);
            // Max slice per iteration ~35ms so dynamic changes take effect nearly instantaneously
            let slice_cap = (rate * (SLICE_MS as f64 / 1000.0)).max(512.0);
            let want = remaining.min(slice_cap);

            let wait_dur = {
                let mut state = self.bucket.lock();
                let now = Instant::now();
                let elapsed = now.duration_since(state.last_refill).as_secs_f64();
                state.last_refill = now;
                state.tokens = (state.tokens + elapsed * rate).min(max_burst);

                if state.tokens >= want {
                    state.tokens -= want;
                    remaining -= want;
                    Duration::ZERO
                } else if state.tokens >= 1.0 {
                    let consumed = state.tokens;
                    state.tokens = 0.0;
                    remaining -= consumed;
                    let next_need = remaining.min(slice_cap);
                    let secs = (next_need / rate).clamp(0.005, SLICE_MS as f64 / 1000.0);
                    Duration::from_secs_f64(secs)
                } else {
                    let secs = (want / rate).clamp(0.005, SLICE_MS as f64 / 1000.0);
                    Duration::from_secs_f64(secs)
                }
            };

            if !wait_dur.is_zero() {
                tokio::time::sleep(wait_dur).await;
            }
        }
    }

    /// Acquires bandwidth hierarchically across both a Per-Task limiter and the Global limiter.
    pub async fn acquire_hierarchical(global: &SpeedLimiter, task: &SpeedLimiter, bytes: usize) {
        if bytes == 0 {
            return;
        }
        let g_lim = global.limit_bps.load(Ordering::Relaxed);
        let t_lim = task.limit_bps.load(Ordering::Relaxed);
        if g_lim == 0 && t_lim == 0 {
            return;
        }

        const CHUNK_STEP: usize = 16 * 1024;
        let mut left = bytes;
        while left > 0 {
            let step = left.min(CHUNK_STEP);
            task.acquire(step).await;
            global.acquire(step).await;
            left -= step;
        }
    }
}

impl Default for SpeedLimiter {
    fn default() -> Self {
        Self::new(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_speed_limiter_pacing_and_dynamic_reconfig() {
        // 100 KB/s limit -> acquiring 30 KB should take >= 150ms (accounting for initial ~5 KB burst)
        let limiter = SpeedLimiter::new(Some(100_000));
        let start = Instant::now();
        limiter.acquire(30_000).await;
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(150),
            "Expected throttled wait >= 150ms, got {:?}",
            elapsed
        );

        // Removing limit makes large acquire instantaneous
        limiter.set_limit_bps(None);
        let fast_start = Instant::now();
        limiter.acquire(10_000_000).await;
        assert!(fast_start.elapsed() < Duration::from_millis(20));
    }
}
