//! Download control handle, token-bucket rate limiter, and retry backoff.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{Mutex, Notify};

/// External handle to pause, cancel, or adjust the speed limit of an active download.
#[derive(Debug, Clone, Default)]
pub struct DownloadHandle {
    paused: Arc<AtomicBool>,
    canceled: Arc<AtomicBool>,
    aborted: Arc<AtomicBool>,
    speed_limit_bps: Arc<AtomicU64>,
    notify: Arc<Notify>,
}

impl DownloadHandle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets or clears the runtime speed limit in bytes per second (`None` = unlimited).
    pub fn set_speed_limit_bps(&self, limit: Option<u64>) {
        let val = limit.map(|v| v.max(1024)).unwrap_or(0);
        self.speed_limit_bps.store(val, Ordering::SeqCst);
    }

    /// Returns the active speed limit in bytes per second, if any.
    pub fn speed_limit_bps(&self) -> Option<u64> {
        let val = self.speed_limit_bps.load(Ordering::SeqCst);
        (val > 0).then_some(val)
    }

    pub(crate) fn speed_limit_atomic(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.speed_limit_bps)
    }

    /// Requests a graceful pause while preserving partial data and checkpoint state.
    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// Requests cancellation; partial data remains on disk unless removed separately.
    pub fn cancel(&self) {
        self.canceled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn is_canceled(&self) -> bool {
        self.canceled.load(Ordering::SeqCst)
    }

    pub(crate) fn abort_others(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub(crate) fn should_stop(&self) -> bool {
        self.is_paused() || self.is_canceled() || self.aborted.load(Ordering::SeqCst)
    }

    pub(crate) async fn sleep_interruptible(&self, duration: Duration) {
        if self.should_stop() {
            return;
        }
        tokio::select! {
            () = tokio::time::sleep(duration) => {}
            () = self.notify.notified() => {}
        }
    }
}

/// Shared token-bucket limiter dynamically honoring live `rate_bps` updates.
pub(crate) struct TokenBucket {
    rate_bps: Arc<AtomicU64>,
    state: Mutex<(f64, Instant)>,
}

impl TokenBucket {
    pub(crate) fn new(rate_bps: Arc<AtomicU64>) -> Self {
        let initial = rate_bps.load(Ordering::Relaxed).max(1024) as f64;
        Self {
            rate_bps,
            state: Mutex::new((initial, Instant::now())),
        }
    }

    pub(crate) async fn acquire(&self, bytes: usize) {
        let needed = bytes as f64;
        loop {
            let current_rate = self.rate_bps.load(Ordering::Relaxed);
            if current_rate == 0 {
                return;
            }
            let rate = current_rate.max(1024) as f64;
            let wait_dur = {
                let mut guard = self.state.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(guard.1).as_secs_f64();
                let max_burst = rate.max(128.0 * 1024.0);
                guard.0 = (guard.0 + elapsed * rate).min(max_burst);
                guard.1 = now;

                if guard.0 >= needed {
                    guard.0 -= needed;
                    None
                } else {
                    let deficit = needed - guard.0;
                    Some(Duration::from_secs_f64((deficit / rate).min(0.25)))
                }
            };

            match wait_dur {
                None => return,
                Some(dur) => tokio::time::sleep(dur).await,
            }
        }
    }
}

/// Exponential retry backoff capped at 30 seconds.
pub(crate) fn retry_backoff(retries: usize) -> Duration {
    Duration::from_secs((1u64 << retries.min(5)).min(30))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn handle_live_speed_limit_updates() {
        let handle = DownloadHandle::new();
        assert_eq!(handle.speed_limit_bps(), None);

        handle.set_speed_limit_bps(Some(512_000));
        assert_eq!(handle.speed_limit_bps(), Some(512_000));

        let bucket = TokenBucket::new(handle.speed_limit_atomic());
        bucket.acquire(1024).await;

        handle.set_speed_limit_bps(None);
        assert_eq!(handle.speed_limit_bps(), None);
        bucket.acquire(4 * 1024 * 1024).await;
    }

    #[test]
    fn retry_backoff_caps_at_thirty_seconds() {
        assert_eq!(retry_backoff(0), Duration::from_secs(1));
        assert_eq!(retry_backoff(2), Duration::from_secs(4));
        assert_eq!(retry_backoff(5), Duration::from_secs(30));
        assert_eq!(retry_backoff(20), Duration::from_secs(30));
    }
}
