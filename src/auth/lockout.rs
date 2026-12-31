//! Per-client-IP failure window for password and API-token checks.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::clock::Clock;
#[cfg(test)]
use crate::config::{DEFAULT_LOCKOUT_FAILURES, DEFAULT_LOCKOUT_WINDOW_SECS};

pub struct Tracker {
    inner: Mutex<HashMap<IpAddr, Failures>>,
    clock: Arc<dyn Clock>,
    failures_needed: u32,
    window: Duration,
}

#[derive(Default)]
struct Failures {
    attempts: Vec<Instant>,
}

impl Failures {
    fn prune(&mut self, now: Instant, window: Duration) {
        self.attempts
            .retain(|at| now.saturating_duration_since(*at) < window);
    }

    fn retry_after(&self, now: Instant, needed: u32, window: Duration) -> Option<Duration> {
        if self.attempts.len() < needed as usize {
            return None;
        }
        let oldest = *self.attempts.iter().min()?;
        let remaining = window.saturating_sub(now.saturating_duration_since(oldest));
        Some(remaining.max(Duration::from_millis(1)))
    }
}

impl Tracker {
    pub fn new(clock: Arc<dyn Clock>, failures_needed: u32, window: Duration) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            clock,
            failures_needed,
            window,
        }
    }

    #[cfg(test)]
    pub fn for_tests(clock: Arc<dyn Clock>) -> Self {
        Self::new(
            clock,
            DEFAULT_LOCKOUT_FAILURES,
            Duration::from_secs(DEFAULT_LOCKOUT_WINDOW_SECS),
        )
    }

    /// `Err(retry_after)` once this address has failed too often in the window.
    pub fn check(&self, ip: IpAddr) -> Result<(), Duration> {
        let now = self.clock.now();
        let mut guard = self.inner.lock();
        let Some(failures) = guard.get_mut(&ip) else {
            return Ok(());
        };
        failures.prune(now, self.window);
        if let Some(retry_after) = failures.retry_after(now, self.failures_needed, self.window) {
            return Err(retry_after);
        }
        if failures.attempts.is_empty() {
            guard.remove(&ip);
        }
        Ok(())
    }

    pub fn record_failure(&self, ip: IpAddr) {
        let now = self.clock.now();
        let mut guard = self.inner.lock();
        let failures = guard.entry(ip).or_default();
        failures.prune(now, self.window);
        failures.attempts.push(now);
    }

    pub fn clear(&self, ip: IpAddr) {
        self.inner.lock().remove(&ip);
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;
    use crate::clock::ManualClock;

    fn ip(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(192, 0, 2, last))
    }

    fn tracker() -> (Arc<ManualClock>, Tracker) {
        let clock = Arc::new(ManualClock::new());
        (clock.clone(), Tracker::for_tests(clock))
    }

    #[test]
    fn five_failures_lock_until_cleared() {
        let (_clock, tracker) = tracker();
        let client = ip(1);
        for _ in 0..4 {
            tracker.record_failure(client);
            assert!(tracker.check(client).is_ok());
        }
        tracker.record_failure(client);

        let retry_after = tracker.check(client).unwrap_err();
        assert!(retry_after > Duration::ZERO);
        assert!(retry_after <= tracker.window);

        tracker.clear(client);
        assert!(tracker.check(client).is_ok());
    }

    #[test]
    fn failures_outside_the_window_do_not_count() {
        let (clock, tracker) = tracker();
        let client = ip(2);
        for _ in 0..tracker.failures_needed {
            tracker.record_failure(client);
            clock.advance(Duration::from_secs(1));
        }
        assert!(tracker.check(client).is_err());

        clock.advance(tracker.window);
        assert!(tracker.check(client).is_ok());
        assert!(tracker.check(ip(3)).is_ok());
    }
}
