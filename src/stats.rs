//! Counters and a bounded event log for the admin UI.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;

use crate::clock::{rfc3339, Clock};
use crate::config::{EVENT_REASON_MAX, EVENT_TARGET_MAX};

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Dns,
    Proxy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// Kept so the event schema stays `{action: "allowed"|"blocked"}`.
    /// Allowed requests are counted and never written to the log.
    #[allow(dead_code)]
    Allowed,
    Blocked,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    /// RFC 3339 UTC timestamp.
    pub time: String,
    pub source: Source,
    pub action: Action,
    pub client: String,
    pub target: String,
    /// Which rule or list caused the decision, when known.
    pub reason: String,
}

pub struct Stats {
    pub dns_queries: AtomicU64,
    pub dns_blocked: AtomicU64,
    pub http_requests: AtomicU64,
    pub http_blocked: AtomicU64,
    pub dns_dropped: AtomicU64,
    events: Mutex<VecDeque<Event>>,
    clock: Arc<dyn Clock>,
    max_events: usize,
}

impl Stats {
    pub fn new(clock: Arc<dyn Clock>, max_events: usize) -> Self {
        Self {
            dns_queries: AtomicU64::new(0),
            dns_blocked: AtomicU64::new(0),
            http_requests: AtomicU64::new(0),
            http_blocked: AtomicU64::new(0),
            dns_dropped: AtomicU64::new(0),
            events: Mutex::new(VecDeque::new()),
            clock,
            max_events,
        }
    }

    /// Counts an allowed request. Callers must not format the client address
    /// or target: allowed events are not logged.
    pub fn record_dns_drop(&self) {
        self.dns_dropped.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_allowed(&self, source: Source) {
        match source {
            Source::Dns => {
                self.dns_queries.fetch_add(1, Ordering::Relaxed);
            }
            Source::Proxy => {
                self.http_requests.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Counts a blocked request and appends it to the event log, dropping the
    /// oldest once the log is full.
    pub fn record_blocked(&self, source: Source, client: &str, target: &str, reason: &str) {
        match source {
            Source::Dns => {
                self.dns_queries.fetch_add(1, Ordering::Relaxed);
                self.dns_blocked.fetch_add(1, Ordering::Relaxed);
            }
            Source::Proxy => {
                self.http_requests.fetch_add(1, Ordering::Relaxed);
                self.http_blocked.fetch_add(1, Ordering::Relaxed);
            }
        }

        let event = Event {
            time: rfc3339(self.clock.now_utc()),
            source,
            action: Action::Blocked,
            client: client.to_string(),
            target: truncate(target, EVENT_TARGET_MAX),
            reason: truncate(reason, EVENT_REASON_MAX),
        };

        let mut events = self.events.lock();
        if events.len() == self.max_events {
            events.pop_front();
        }
        events.push_back(event);
    }

    pub fn recent(&self, limit: usize) -> Vec<Event> {
        let events = self.events.lock();
        events.iter().rev().take(limit).cloned().collect()
    }

    pub fn clear(&self) {
        self.events.lock().clear();
    }

    pub fn snapshot(&self) -> Counters {
        Counters {
            dns_queries: self.dns_queries.load(Ordering::Relaxed),
            dns_blocked: self.dns_blocked.load(Ordering::Relaxed),
            http_requests: self.http_requests.load(Ordering::Relaxed),
            http_blocked: self.http_blocked.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Counters {
    pub dns_queries: u64,
    pub dns_blocked: u64,
    pub http_requests: u64,
    pub http_blocked: u64,
}

fn truncate(value: &str, max: usize) -> String {
    if value.len() <= max {
        return value.to_string();
    }
    let mut end = max;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &value[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    #[test]
    fn allowed_events_are_counted_and_not_logged() {
        let stats = Stats::new(Arc::new(ManualClock::new()), 10);
        stats.record_allowed(Source::Dns);
        stats.record_allowed(Source::Proxy);
        let counters = stats.snapshot();
        assert_eq!(counters.dns_queries, 1);
        assert_eq!(counters.http_requests, 1);
        assert_eq!(counters.dns_blocked, 0);
        assert_eq!(counters.http_blocked, 0);
        assert!(stats.recent(10).is_empty());
    }

    #[test]
    fn blocked_events_keep_the_json_fields() {
        let stats = Stats::new(Arc::new(ManualClock::new()), 10);
        stats.record_blocked(Source::Dns, "192.0.2.10", "ads.example", "DNS blocklist");
        let events = stats.recent(10);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].client, "192.0.2.10");
        assert_eq!(events[0].target, "ads.example");
        assert_eq!(events[0].reason, "DNS blocklist");
        assert_eq!(events[0].action, Action::Blocked);
        let json = serde_json::to_value(&events[0]).unwrap();
        assert_eq!(json["source"], "dns");
        assert_eq!(json["action"], "blocked");
        assert!(json["time"].as_str().unwrap().contains('T'));
    }
}
