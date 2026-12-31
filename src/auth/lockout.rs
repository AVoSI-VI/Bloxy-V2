//! Per-client failure window for password and API-token checks.
//!
//! IPv4 clients are keyed by address. IPv6 clients share a bucket per /64, and
//! an IPv4-mapped IPv6 address is keyed as its IPv4 address.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::clock::Clock;
#[cfg(test)]
use crate::config::{
    DEFAULT_LOCKOUT_FAILURES, DEFAULT_LOCKOUT_MAX_TRACKED, DEFAULT_LOCKOUT_WINDOW_SECS,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Key {
    V4(Ipv4Addr),
    V6Prefix([u8; 8]),
}

fn key_for(ip: IpAddr) -> Key {
    match ip {
        IpAddr::V4(v4) => Key::V4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                Key::V4(v4)
            } else {
                let octets = v6.octets();
                let mut prefix = [0u8; 8];
                prefix.copy_from_slice(&octets[..8]);
                Key::V6Prefix(prefix)
            }
        }
    }
}

pub struct Tracker {
    inner: Mutex<HashMap<Key, Failures>>,
    clock: Arc<dyn Clock>,
    failures_needed: u32,
    window: Duration,
    max_tracked: usize,
}

struct Failures {
    attempts: Vec<Instant>,
    inflight: u32,
    last_seen: Instant,
}

impl Failures {
    fn new(now: Instant) -> Self {
        Self {
            attempts: Vec::new(),
            inflight: 0,
            last_seen: now,
        }
    }

    fn prune(&mut self, now: Instant, window: Duration) {
        self.attempts
            .retain(|at| now.saturating_duration_since(*at) < window);
    }

    fn occupied(&self) -> usize {
        self.attempts.len() + self.inflight as usize
    }

    fn idle(&self) -> bool {
        self.attempts.is_empty() && self.inflight == 0
    }

    fn retry_after(&self, now: Instant, window: Duration) -> Duration {
        if let Some(oldest) = self.attempts.iter().min() {
            window
                .saturating_sub(now.saturating_duration_since(*oldest))
                .max(Duration::from_millis(1))
        } else {
            Duration::from_secs(1)
        }
    }
}

impl Tracker {
    pub fn new(
        clock: Arc<dyn Clock>,
        failures_needed: u32,
        window: Duration,
        max_tracked: usize,
    ) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            clock,
            failures_needed,
            window,
            max_tracked: max_tracked.max(1),
        }
    }

    #[cfg(test)]
    pub fn for_tests(clock: Arc<dyn Clock>) -> Self {
        Self::new(
            clock,
            DEFAULT_LOCKOUT_FAILURES,
            Duration::from_secs(DEFAULT_LOCKOUT_WINDOW_SECS),
            DEFAULT_LOCKOUT_MAX_TRACKED,
        )
    }

    /// Counts this attempt as in flight. `Err(retry_after)` once recorded
    /// failures plus attempts already in flight reach the limit.
    pub fn begin(&self, ip: IpAddr) -> Result<(), Duration> {
        let now = self.clock.now();
        let key = key_for(ip);
        let mut guard = self.inner.lock();
        self.evict_if_needed(&mut guard, now, key);
        let failures = guard.entry(key).or_insert_with(|| Failures::new(now));
        failures.prune(now, self.window);
        failures.last_seen = now;
        if failures.occupied() >= self.failures_needed as usize {
            return Err(failures.retry_after(now, self.window));
        }
        failures.inflight += 1;
        Ok(())
    }

    /// Drops the in-flight count and clears the key.
    pub fn finish_success(&self, ip: IpAddr) {
        let key = key_for(ip);
        let mut guard = self.inner.lock();
        if let Some(failures) = guard.get_mut(&key) {
            failures.inflight = failures.inflight.saturating_sub(1);
        }
        guard.remove(&key);
    }

    /// Drops the in-flight count and records a failure.
    pub fn finish_failure(&self, ip: IpAddr) {
        let now = self.clock.now();
        let key = key_for(ip);
        let mut guard = self.inner.lock();
        let failures = guard.entry(key).or_insert_with(|| Failures::new(now));
        failures.inflight = failures.inflight.saturating_sub(1);
        failures.prune(now, self.window);
        failures.attempts.push(now);
        failures.last_seen = now;
    }

    /// Drops the in-flight count without recording a failure.
    pub fn finish_cancel(&self, ip: IpAddr) {
        let now = self.clock.now();
        let key = key_for(ip);
        let mut guard = self.inner.lock();
        let Some(failures) = guard.get_mut(&key) else {
            return;
        };
        failures.inflight = failures.inflight.saturating_sub(1);
        failures.prune(now, self.window);
        if failures.idle() {
            guard.remove(&key);
        }
    }

    #[cfg(test)]
    pub fn tracked(&self) -> usize {
        self.inner.lock().len()
    }

    fn evict_if_needed(&self, guard: &mut HashMap<Key, Failures>, now: Instant, incoming: Key) {
        if guard.contains_key(&incoming) || guard.len() < self.max_tracked {
            return;
        }
        guard.retain(|_, failures| {
            failures.prune(now, self.window);
            !failures.idle()
        });
        while guard.len() >= self.max_tracked {
            let Some(oldest) = guard
                .iter()
                .min_by_key(|(_, failures)| failures.last_seen)
                .map(|(key, _)| *key)
            else {
                break;
            };
            guard.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::*;
    use crate::clock::ManualClock;

    fn ip(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(192, 0, 2, last))
    }

    fn tracker() -> (Arc<ManualClock>, Tracker) {
        let clock = Arc::new(ManualClock::new());
        (clock.clone(), Tracker::for_tests(clock))
    }

    fn fail(tracker: &Tracker, client: IpAddr) {
        tracker.begin(client).unwrap();
        tracker.finish_failure(client);
    }

    #[test]
    fn five_failures_lock_until_cleared() {
        let (_clock, tracker) = tracker();
        let client = ip(1);
        for _ in 0..4 {
            fail(&tracker, client);
            assert!(tracker.begin(client).is_ok());
            tracker.finish_cancel(client);
        }
        fail(&tracker, client);

        let retry_after = tracker.begin(client).unwrap_err();
        assert!(retry_after > Duration::ZERO);
        assert!(retry_after <= tracker.window);

        tracker.finish_success(client);
        assert!(tracker.begin(client).is_ok());
        tracker.finish_cancel(client);
    }

    #[test]
    fn failures_outside_the_window_do_not_count() {
        let (clock, tracker) = tracker();
        let client = ip(2);
        for _ in 0..tracker.failures_needed {
            fail(&tracker, client);
            clock.advance(Duration::from_secs(1));
        }
        assert!(tracker.begin(client).is_err());

        clock.advance(tracker.window);
        assert!(tracker.begin(client).is_ok());
        tracker.finish_cancel(client);
        assert!(tracker.begin(ip(3)).is_ok());
        tracker.finish_cancel(ip(3));
    }

    #[test]
    fn in_flight_attempts_count_toward_the_limit() {
        let (_clock, tracker) = tracker();
        let client = ip(4);
        for _ in 0..tracker.failures_needed {
            tracker.begin(client).unwrap();
        }
        assert!(tracker.begin(client).is_err());
        tracker.finish_cancel(client);
        assert!(tracker.begin(client).is_ok());
        tracker.finish_cancel(client);
    }

    #[test]
    fn ipv6_addresses_in_one_slash_64_share_a_bucket() {
        let (_clock, tracker) = tracker();
        let first = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 1, 0, 0, 0, 1));
        let second = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 1, 0, 0, 0, 2));
        for _ in 0..tracker.failures_needed {
            fail(&tracker, first);
        }
        assert!(tracker.begin(second).is_err());
    }

    #[test]
    fn mapped_ipv6_is_keyed_as_ipv4() {
        let (_clock, tracker) = tracker();
        let v4 = ip(5);
        let mapped = IpAddr::V6(Ipv4Addr::new(192, 0, 2, 5).to_ipv6_mapped());
        for _ in 0..tracker.failures_needed {
            fail(&tracker, v4);
        }
        assert!(tracker.begin(mapped).is_err());
    }

    #[test]
    fn tracker_never_exceeds_its_cap() {
        let clock = Arc::new(ManualClock::new());
        let tracker = Tracker::new(
            clock,
            DEFAULT_LOCKOUT_FAILURES,
            Duration::from_secs(DEFAULT_LOCKOUT_WINDOW_SECS),
            2,
        );
        fail(&tracker, ip(1));
        fail(&tracker, ip(2));
        fail(&tracker, ip(3));
        assert!(tracker.tracked() <= 2);
        fail(&tracker, ip(4));
        assert!(tracker.tracked() <= 2);
    }
}
