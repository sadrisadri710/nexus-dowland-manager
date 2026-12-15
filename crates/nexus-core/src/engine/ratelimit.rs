//! Borç tabanlı token kovası. Limit 0 ise sınırsızdır. Limit çalışma anında
//! değiştirilebilir (alternatif hız profili, kullanıcı ayarı).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct RateLimiter {
    limit: AtomicU64,
    state: Mutex<(f64, Instant)>,
}

impl RateLimiter {
    pub fn new(bytes_per_sec: u64) -> Self {
        Self { limit: AtomicU64::new(bytes_per_sec), state: Mutex::new((0.0, Instant::now())) }
    }

    pub fn set_limit(&self, bytes_per_sec: u64) {
        self.limit.store(bytes_per_sec, Ordering::Relaxed);
    }

    pub fn limit(&self) -> u64 {
        self.limit.load(Ordering::Relaxed)
    }

    /// `n` bayt için izin bekler.
    pub async fn acquire(&self, n: usize) {
        let limit = self.limit();
        if limit == 0 {
            return;
        }
        let wait = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let rate = limit as f64;
            // En fazla 1/4 saniyelik birikime izin ver: patlamaları sınırlar.
            st.0 = (st.0 + now.duration_since(st.1).as_secs_f64() * rate).min(rate * 0.25);
            st.1 = now;
            st.0 -= n as f64;
            if st.0 < 0.0 { Duration::from_secs_f64(-st.0 / rate) } else { Duration::ZERO }
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn limits_throughput() {
        let rl = RateLimiter::new(200_000);
        let t = Instant::now();
        for _ in 0..40 {
            rl.acquire(10_000).await; // toplam 400 KB @ 200 KB/sn ≈ 2 sn
        }
        let e = t.elapsed().as_secs_f64();
        assert!(e > 1.6 && e < 2.6, "geçen süre {e}");
    }
    #[tokio::test]
    async fn zero_is_unlimited() {
        let rl = RateLimiter::new(0);
        let t = Instant::now();
        rl.acquire(100_000_000).await;
        assert!(t.elapsed() < Duration::from_millis(10));
    }
}
