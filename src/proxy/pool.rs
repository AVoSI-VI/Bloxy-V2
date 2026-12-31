//! Shared idle origin connections.
//!
//! A session still keeps one active connection. When that connection is still
//! usable and the session switches origin, or when the session ends, the
//! connection is offered to this pool if the sender is ready.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hyper::client::conn::http1::SendRequest;
use parking_lot::Mutex;

use super::ProxyBody;

pub(super) type ConnectionKey = (bool, String, u16);

struct Idle {
    key: ConnectionKey,
    sender: SendRequest<ProxyBody>,
    expires: Instant,
}

pub(super) struct IdlePool {
    idle: Duration,
    per_origin: usize,
    total: usize,
    entries: Mutex<VecDeque<Idle>>,
}

impl IdlePool {
    pub fn new(idle: Duration, per_origin: usize, total: usize) -> Arc<Self> {
        Arc::new(Self {
            idle,
            per_origin,
            total,
            entries: Mutex::new(VecDeque::new()),
        })
    }

    pub fn take(&self, key: &ConnectionKey) -> Option<SendRequest<ProxyBody>> {
        let mut entries = self.entries.lock();
        Self::evict(&mut entries);
        let index = entries
            .iter()
            .position(|entry| entry.key == *key && !entry.sender.is_closed())?;
        let entry = entries.remove(index)?;
        if entry.sender.is_ready() {
            Some(entry.sender)
        } else {
            None
        }
    }

    pub fn put(&self, key: ConnectionKey, sender: SendRequest<ProxyBody>) {
        if sender.is_closed() || !sender.is_ready() {
            return;
        }
        let mut entries = self.entries.lock();
        Self::evict(&mut entries);
        let same = entries.iter().filter(|entry| entry.key == key).count();
        if same >= self.per_origin || entries.len() >= self.total {
            return;
        }
        entries.push_back(Idle {
            key,
            sender,
            expires: Instant::now() + self.idle,
        });
    }

    fn evict(entries: &mut VecDeque<Idle>) {
        let now = Instant::now();
        entries.retain(|entry| entry.expires > now && !entry.sender.is_closed());
    }
}
