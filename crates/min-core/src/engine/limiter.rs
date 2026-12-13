use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const SLICE_MS: u64 = 35;

/// Fair FIFO GCRA (Generic Cell Rate Algorithm) pacer state.
/// Each caller reserves an exact wake slot (`next_allowed`) in arrival order so 32 concurrent
/// workers NEVER starve under tight bandwidth caps (fixes H-07), while slicing keeps dynamic
/// limit changes and cancellation responsive within ~35ms!
struct PacerState {
    next_allowed: Instant,
}

/// Thread-safe async rate limiter supporting fair FIFO pacing and live dynamic reconfiguration.
/// Used hierarchically across Global, Queue, and Per-Task speed ceilings.
pub struct SpeedLimiter {
    /// `0` denotes unlimited bandwidth.
    limit_bps: AtomicU64,
    pacer: Mutex<PacerState>,
}

impl SpeedLimiter {
    pub fn new(limit_bps: Option<u64>) -> Self {
        let initial = limit_bps.unwrap_or(0);
        Self {
            limit_bps: AtomicU64::new(initial),
            pacer: Mutex::new(PacerState {
                next_allowed: Instant::now(),
            }),
        }
    }

    /// Dynamically updates the rate limit in bytes/sec (`None` or `Some(0)` disables throttling).
    pub fn set_limit_bps(&self, limit_bps: Option<u64>) {
        let val = limit_bps.unwrap_or(0);
        self.limit_bps.store(val, Ordering::Release);
        let mut state = self.pacer.lock();
        state.next_allowed = Instant::now();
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

    /// Fair FIFO bandwidth reservation in small ~35ms slices so 32 workers share bandwidth evenly
    /// with zero starvation, never holding the mutex across `.await`.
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
            let slice_cap = (rate * (SLICE_MS as f64 / 1000.0)).max(256.0);
            let want = remaining.min(slice_cap);
            let cost = Duration::from_secs_f64((want / rate).max(0.0001));
            // Allow ~50ms burst tolerance so initial/bursty chunks aren't over-penalized
            let burst_window = Duration::from_millis(50);
            // Cap max queue lead time to 150ms so cancelled workers leave minimal phantom debt
            let max_lead = Duration::from_millis(150);

            let (wait_dur, granted) = {
                let mut state = self.pacer.lock();
                let now = Instant::now();
                let floor = now.checked_sub(burst_window).unwrap_or(now);
                if state.next_allowed < floor {
                    state.next_allowed = floor;
                }

                if state.next_allowed > now + max_lead {
                    // Queue is already saturated >150ms ahead; sleep briefly before reserving
                    (Duration::from_millis(20), false)
                } else {
                    let scheduled = state.next_allowed + cost;
                    state.next_allowed = scheduled;
                    let sleep = scheduled.saturating_duration_since(now);
                    (sleep, true)
                }
            };

            if granted {
                remaining -= want;
            }
            if !wait_dur.is_zero() {
                tokio::time::sleep(wait_dur).await;
            }
        }
    }

    /// Acquires bandwidth concurrently across Global and Per-Task limiters.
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
    use std::sync::Arc;

    #[tokio::test]
    async fn test_speed_limiter_pacing_and_dynamic_reconfig() {
        let limiter = SpeedLimiter::new(Some(100_000));
        let start = Instant::now();
        limiter.acquire(30_000).await;
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(150),
            "Expected throttled wait >= 150ms, got {:?}",
            elapsed
        );

        limiter.set_limit_bps(None);
        let fast_start = Instant::now();
        limiter.acquire(10_000_000).await;
        assert!(fast_start.elapsed() < Duration::from_millis(20));
    }

    #[tokio::test]
    async fn test_hierarchical_speed_limiter_low_rate_no_bandwidth_loss() {
        let global = SpeedLimiter::new(Some(40_000));
        let task = SpeedLimiter::new(Some(40_000));
        let start = Instant::now();
        SpeedLimiter::acquire_hierarchical(&global, &task, 24_000).await;
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(400) && elapsed <= Duration::from_millis(950),
            "Expected concurrent hierarchical pacing around ~600ms, got {:?}",
            elapsed
        );
    }

    #[tokio::test]
    async fn test_fair_fifo_no_worker_starvation() {
        let limiter = Arc::new(SpeedLimiter::new(Some(160_000)));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let l = Arc::clone(&limiter);
            handles.push(tokio::spawn(async move {
                for _ in 0..4 {
                    l.acquire(1_000).await;
                }
            }));
        }
        for h in handles {
            tokio::time::timeout(Duration::from_secs(3), h)
                .await
                .expect("worker must not starve")
                .unwrap();
        }
    }
}
