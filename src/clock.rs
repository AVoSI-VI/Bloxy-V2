//! Injectable clock. Production uses the system clock; tests advance a manual one.

#[cfg(test)]
use std::time::Duration;
use std::time::Instant;

use time::OffsetDateTime;

/// Time source for sessions, lockout, stats, certificates, and uptime.
pub trait Clock: Send + Sync + 'static {
    fn now(&self) -> Instant;
    fn now_utc(&self) -> OffsetDateTime;
}

/// Wall clock and monotonic clock of the process.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn now_utc(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
}

/// Test clock. `Instant` has no public constructor, so monotonic time is a
/// start instant plus an offset that [`advance`](Self::advance) grows.
#[cfg(test)]
pub struct ManualClock {
    start: Instant,
    offset: parking_lot::Mutex<Duration>,
    utc: parking_lot::Mutex<OffsetDateTime>,
}

#[cfg(test)]
impl ManualClock {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            offset: parking_lot::Mutex::new(Duration::ZERO),
            utc: parking_lot::Mutex::new(OffsetDateTime::now_utc()),
        }
    }

    pub fn advance(&self, duration: Duration) {
        *self.offset.lock() += duration;
        *self.utc.lock() += duration;
    }
}

#[cfg(test)]
impl Default for ManualClock {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
impl Clock for ManualClock {
    fn now(&self) -> Instant {
        self.start + *self.offset.lock()
    }

    fn now_utc(&self) -> OffsetDateTime {
        *self.utc.lock()
    }
}

/// RFC 3339 UTC timestamp, or `"unknown"` if formatting fails.
pub fn rfc3339(time: OffsetDateTime) -> String {
    time.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| String::from("unknown"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_formats_utc() {
        let stamp = rfc3339(OffsetDateTime::from_unix_timestamp(0).unwrap());
        assert!(stamp.starts_with("1970-01-01T00:00:00"));
    }

    #[test]
    fn manual_clock_advances_both_clocks() {
        let clock = ManualClock::new();
        let before = clock.now();
        let before_utc = clock.now_utc();
        clock.advance(Duration::from_secs(5));
        assert!(clock.now().saturating_duration_since(before) >= Duration::from_secs(5));
        assert_eq!((clock.now_utc() - before_utc).whole_seconds(), 5);
    }
}
