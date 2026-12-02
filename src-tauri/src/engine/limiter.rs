use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const SLICE_MS: u64 = 35;

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

/// Thread-safe async token-bucket rate limiter supporting live dynamic reconfiguration.
/// Used hierarchically across Global, Queue, and Per-Task speed ceilings.
pub struct SpeedLimiter {
    /// `0` denotes unlimited bandwidth.
    limit_bps: AtomicU64,
    bucket: Mutex<BucketState>,
}

impl SpeedLimiter {
    pub fn new(limit_bps: Option<u64>) -> Self {
        let initial = limit_bps.unwrap_or(0);
        let initial_burst = if initial > 0 {
            ((initial as f64) * 0.05).clamp(1.0, 1024.0).min(initial as f64)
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
            let max_burst = ((val as f64) * 0.10).max(2048.0).min(val as f64);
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
            // Max burst ~100ms worth of bandwidth (minimum 2 KiB, capped at 1s at very low rates)
            let max_burst = (rate * 0.10).max(2048.0).min(rate.max(256.0));
            // Max slice per iteration ~35ms so dynamic changes take effect nearly instantaneously
            let slice_cap = (rate * (SLICE_MS as f64 / 1000.0)).max(256.0).min(max_burst);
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

    /// Acquires bandwidth concurrently across Global and Per-Task limiters (avoiding sequential token overflow).
    pub async fn acquire_hierarchical(global: &SpeedLimiter, task: &SpeedLimiter, bytes: usize) {
        Self::acquire_hierarchical_all(global, None, task, bytes).await;
    }

    /// Acquires bandwidth concurrently across Global, optional Queue, and Per-Task limiters.
    pub async fn acquire_hierarchical_all(
        global: &SpeedLimiter,
        queue: Option<&SpeedLimiter>,
        task: &SpeedLimiter,
        bytes: usize,
    ) {
        if bytes == 0 {
            return;
        }
        let g_lim = global.limit_bps.load(Ordering::Relaxed);
        let q_lim = queue
            .map(|q| q.limit_bps.load(Ordering::Relaxed))
            .unwrap_or(0);
        let t_lim = task.limit_bps.load(Ordering::Relaxed);
        if g_lim == 0 && q_lim == 0 && t_lim == 0 {
            return;
        }

        // Choose step size proportional to the tightest active rate (~50ms worth) so no bucket
        // overflows its burst capacity while waiting on another bucket.
        let min_active = [g_lim, q_lim, t_lim]
            .into_iter()
            .filter(|&v| v > 0)
            .min()
            .unwrap_or(u64::MAX);
        let step_size = ((min_active as f64) * 0.05).clamp(256.0, 16_384.0) as usize;

        let mut left = bytes;
        while left > 0 {
            let step = left.min(step_size);
            match queue {
                Some(q) => {
                    tokio::join!(task.acquire(step), q.acquire(step), global.acquire(step));
                }
                None => {
                    tokio::join!(task.acquire(step), global.acquire(step));
                }
            }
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
        // 100 KB/s limit -> acquiring 30 KB should take >= 150ms (accounting for initial burst)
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

    #[tokio::test]
    async fn test_hierarchical_speed_limiter_low_rate_no_bandwidth_loss() {
        // Equal 40 KB/s global + task limits: acquiring 24 KB should take ~550-750ms, NOT ~1.1s
        let global = SpeedLimiter::new(Some(40_000));
        let task = SpeedLimiter::new(Some(40_000));
        let start = Instant::now();
        SpeedLimiter::acquire_hierarchical(&global, &task, 24_000).await;
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(450) && elapsed <= Duration::from_millis(900),
            "Expected concurrent hierarchical pacing around ~600ms, got {:?}",
            elapsed
        );
    }
}
