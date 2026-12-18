//! Retry delay for network and 5xx errors: exponential from 1 s, capped at
//! 5 minutes, with jitter so many devices don't retry in step.

use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct Backoff {
    pub base: Duration,
    pub cap: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            base: Duration::from_secs(1),
            cap: Duration::from_secs(5 * 60),
        }
    }
}

impl Backoff {
    /// Delay before retry number `attempt` (0-based). `jitter` is a random
    /// value in `[0, 1)`; the result lies in `[ceiling / 2, ceiling)` where
    /// `ceiling = min(cap, base * 2^attempt)`.
    pub fn delay(&self, attempt: u32, jitter: f64) -> Duration {
        let factor = 2u32.saturating_pow(attempt.min(31));
        let ceiling = self.base.saturating_mul(factor).min(self.cap);
        let jitter = jitter.clamp(0.0, 1.0);
        ceiling.mul_f64(0.5 + jitter / 2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_then_caps() {
        let b = Backoff::default();
        assert_eq!(b.delay(0, 1.0), Duration::from_secs(1));
        assert_eq!(b.delay(1, 1.0), Duration::from_secs(2));
        assert_eq!(b.delay(5, 1.0), Duration::from_secs(32));
        assert_eq!(b.delay(9, 1.0), Duration::from_secs(300));
        assert_eq!(b.delay(1_000, 1.0), Duration::from_secs(300));
    }

    #[test]
    fn jitter_halves_at_most() {
        let b = Backoff::default();
        assert_eq!(b.delay(3, 0.0), Duration::from_secs(4));
        assert!(b.delay(3, 0.5) > Duration::from_secs(4));
        assert!(b.delay(3, 0.5) < Duration::from_secs(8));
    }
}
