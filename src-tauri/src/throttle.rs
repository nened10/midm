use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

/// Basit asenkron hız sınırlayıcı (token bucket). Limit 0 ise sınırsızdır.
#[derive(Clone)]
pub struct RateLimiter {
    bytes_per_sec: Arc<AtomicU64>,
    state: Arc<Mutex<BucketState>>,
}

struct BucketState {
    available: f64,
    last_refill: Instant,
}

impl RateLimiter {
    pub fn new(limit_kbps: u64) -> Self {
        let bytes_per_sec = limit_kbps.saturating_mul(1024);
        Self {
            bytes_per_sec: Arc::new(AtomicU64::new(bytes_per_sec)),
            state: Arc::new(Mutex::new(BucketState {
                available: bytes_per_sec as f64,
                last_refill: Instant::now(),
            })),
        }
    }

    pub fn set_limit_kbps(&self, limit_kbps: u64) {
        self.bytes_per_sec
            .store(limit_kbps.saturating_mul(1024), Ordering::Relaxed);
    }

    pub async fn acquire(&self, bytes: usize) {
        let rate = self.bytes_per_sec.load(Ordering::Relaxed);
        if rate == 0 || bytes == 0 {
            return;
        }

        let needed = bytes as f64;
        loop {
            let sleep_for = {
                let mut state = self.state.lock().await;
                let current_rate = self.bytes_per_sec.load(Ordering::Relaxed);
                if current_rate == 0 {
                    return;
                }
                let now = Instant::now();
                let elapsed = now.duration_since(state.last_refill).as_secs_f64();
                state.last_refill = now;

                let rate_f = current_rate as f64;
                // En fazla 1 saniyelik burst biriktir
                state.available = (state.available + elapsed * rate_f).min(rate_f);

                if state.available >= needed {
                    state.available -= needed;
                    return;
                }

                let deficit = needed - state.available;
                state.available = 0.0;
                Duration::from_secs_f64((deficit / rate_f).clamp(0.005, 1.0))
            };

            tokio::time::sleep(sleep_for).await;
        }
    }
}
