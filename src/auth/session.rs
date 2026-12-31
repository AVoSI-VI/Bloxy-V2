//! In-memory admin sessions. A restart drops every one of them.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::{header, HeaderMap, HeaderValue};
use parking_lot::Mutex;

use crate::ca;
use crate::clock::Clock;
use crate::config::COOKIE_NAME;
#[cfg(test)]
use crate::config::{DEFAULT_MAX_SESSIONS, DEFAULT_SESSION_IDLE_SECS};

pub struct Store {
    inner: Mutex<HashMap<String, Session>>,
    clock: Arc<dyn Clock>,
    idle: Duration,
    max_sessions: usize,
}

struct Session {
    created: Instant,
    last_seen: Instant,
}

impl Store {
    pub fn new(clock: Arc<dyn Clock>, idle: Duration, max_sessions: usize) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            clock,
            idle,
            max_sessions,
        }
    }

    #[cfg(test)]
    pub fn for_tests(clock: Arc<dyn Clock>) -> Self {
        Self::new(
            clock,
            Duration::from_secs(DEFAULT_SESSION_IDLE_SECS),
            DEFAULT_MAX_SESSIONS,
        )
    }

    /// Evicts idle sessions, then the oldest if the cap is still full.
    pub fn create(&self) -> String {
        let now = self.clock.now();
        let mut sessions = self.inner.lock();
        sessions.retain(|_, session| now.saturating_duration_since(session.last_seen) < self.idle);
        if sessions.len() >= self.max_sessions {
            if let Some(oldest) = sessions
                .iter()
                .min_by_key(|(_, session)| session.created)
                .map(|(token, _)| token.clone())
            {
                sessions.remove(&oldest);
            }
        }

        let token = ca::hex(&rand::random::<[u8; 32]>());
        sessions.insert(
            token.clone(),
            Session {
                created: now,
                last_seen: now,
            },
        );
        token
    }

    /// Slides the idle window. An unknown or idle session is removed.
    pub fn touch(&self, token: &str) -> bool {
        let now = self.clock.now();
        let mut sessions = self.inner.lock();
        let expired = match sessions.get(token) {
            Some(session) => now.saturating_duration_since(session.last_seen) >= self.idle,
            None => return false,
        };
        if expired {
            sessions.remove(token);
            return false;
        }
        sessions
            .get_mut(token)
            .expect("session still present")
            .last_seen = now;
        true
    }

    pub fn remove(&self, token: &str) {
        self.inner.lock().remove(token);
    }

    /// Password changes keep the caller's session and drop the rest.
    pub fn clear_except(&self, keep: &str) {
        self.inner.lock().retain(|token, _| token == keep);
    }
}

/// Every `bloxy_session` value in the `Cookie` header, in the order sent.
pub fn cookie_values(headers: &HeaderMap) -> Vec<&str> {
    let Some(header) = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
    else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for pair in header.split(';') {
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        if name.trim() == COOKIE_NAME {
            values.push(value.trim());
        }
    }
    values
}

/// The first `bloxy_session` that `sessions` still considers live.
pub fn live_session(sessions: &Store, headers: &HeaderMap) -> Option<String> {
    cookie_values(headers)
        .into_iter()
        .find(|token| sessions.touch(token))
        .map(str::to_owned)
}

pub fn set_cookie(token: &str, secure: bool) -> HeaderValue {
    cookie(token, secure, false)
}

pub fn clear_cookie(secure: bool) -> HeaderValue {
    cookie("", secure, true)
}

fn cookie(token: &str, secure: bool, clear: bool) -> HeaderValue {
    let mut value = format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Strict");
    if clear {
        value.push_str("; Max-Age=0");
    }
    if secure {
        value.push_str("; Secure");
    }
    HeaderValue::from_str(&value).expect("session cookie is ASCII")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    fn store() -> (Arc<ManualClock>, Store) {
        let clock = Arc::new(ManualClock::new());
        let store = Store::for_tests(clock.clone());
        (clock, store)
    }

    #[test]
    fn touch_fails_once_the_session_has_been_idle() {
        let (clock, store) = store();
        let token = store.create();
        clock.advance(store.idle - Duration::from_nanos(1));
        assert!(store.touch(&token));

        let token = store.create();
        clock.advance(store.idle);
        assert!(!store.touch(&token));
        assert!(!store.touch(&token));
    }

    #[test]
    fn creating_past_the_cap_evicts_the_oldest() {
        let (clock, store) = store();
        let mut tokens = Vec::new();
        for _ in 0..=store.max_sessions {
            tokens.push(store.create());
            clock.advance(Duration::from_millis(1));
        }

        clock.advance(Duration::from_secs(1));
        assert!(!store.touch(&tokens[0]));
        assert!(store.touch(&tokens[1]));
        assert!(store.touch(tokens.last().unwrap()));
    }

    #[test]
    fn clear_except_keeps_exactly_one() {
        let (clock, store) = store();
        let first = store.create();
        clock.advance(Duration::from_secs(1));
        let kept = store.create();
        clock.advance(Duration::from_secs(1));
        let third = store.create();

        store.clear_except(&kept);

        clock.advance(Duration::from_secs(1));
        assert!(!store.touch(&first));
        assert!(store.touch(&kept));
        assert!(!store.touch(&third));
    }

    #[test]
    fn cookie_values_finds_every_session_among_other_cookies() {
        let mut headers = HeaderMap::new();
        assert!(cookie_values(&headers).is_empty());

        headers.insert(
            header::COOKIE,
            "theme=dark; bloxy_session=abc".parse().unwrap(),
        );
        assert_eq!(cookie_values(&headers), vec!["abc"]);

        headers.insert(
            header::COOKIE,
            "  bloxy_session=abc  ; other=1".parse().unwrap(),
        );
        assert_eq!(cookie_values(&headers), vec!["abc"]);

        headers.insert(
            header::COOKIE,
            "bloxy_session=dead; bloxy_session=live".parse().unwrap(),
        );
        assert_eq!(cookie_values(&headers), vec!["dead", "live"]);

        headers.insert(header::COOKIE, "theme=dark".parse().unwrap());
        assert!(cookie_values(&headers).is_empty());
    }

    #[test]
    fn secure_is_only_set_when_asked() {
        assert_eq!(
            set_cookie("abc", false).to_str().unwrap(),
            "bloxy_session=abc; Path=/; HttpOnly; SameSite=Strict"
        );
        assert!(set_cookie("abc", true)
            .to_str()
            .unwrap()
            .ends_with("; Secure"));
        assert_eq!(
            clear_cookie(true).to_str().unwrap(),
            "bloxy_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0; Secure"
        );
    }
}
