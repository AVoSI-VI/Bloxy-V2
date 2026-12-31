//! In-memory store for tests. No temporary directory and no disk.

use std::collections::HashMap;

use parking_lot::Mutex;
use time::OffsetDateTime;

use crate::auth::Credentials;
use crate::config::Config;
use crate::error::StoreError;

use super::{CaMaterial, ListMeta, Store};

struct Inner {
    config: Option<Config>,
    credentials: Credentials,
    credentials_revision: u64,
    ca: Option<CaMaterial>,
    lists: HashMap<String, (Vec<u8>, OffsetDateTime)>,
}

/// Test store. `credentials_revision` is a counter that advances on every save.
pub struct MemStore {
    inner: Mutex<Inner>,
}

impl MemStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                config: None,
                credentials: Credentials::default(),
                credentials_revision: 0,
                ca: None,
                lists: HashMap::new(),
            }),
        }
    }
}

impl Default for MemStore {
    fn default() -> Self {
        Self::new()
    }
}

impl Store for MemStore {
    fn load_config(&self) -> Result<Option<Config>, StoreError> {
        Ok(self.inner.lock().config.clone())
    }

    fn save_config(&self, config: &Config) -> Result<(), StoreError> {
        self.inner.lock().config = Some(config.clone());
        Ok(())
    }

    fn load_credentials(&self) -> Result<Credentials, StoreError> {
        Ok(self.inner.lock().credentials.clone())
    }

    fn save_credentials(&self, credentials: &Credentials) -> Result<(), StoreError> {
        let mut inner = self.inner.lock();
        inner.credentials = credentials.clone();
        inner.credentials_revision = inner.credentials_revision.saturating_add(1);
        Ok(())
    }

    fn credentials_revision(&self) -> Result<u64, StoreError> {
        Ok(self.inner.lock().credentials_revision)
    }

    fn load_ca(&self) -> Result<Option<CaMaterial>, StoreError> {
        Ok(self.inner.lock().ca.clone())
    }

    fn save_ca(&self, material: &CaMaterial) -> Result<(), StoreError> {
        self.inner.lock().ca = Some(material.clone());
        Ok(())
    }

    fn read_list(&self, url: &str) -> Result<Option<String>, StoreError> {
        match self.inner.lock().lists.get(url) {
            Some((bytes, _)) => String::from_utf8(bytes.clone())
                .map(Some)
                .map_err(|error| StoreError::new(format!("cached list is not UTF-8: {error}"))),
            None => Ok(None),
        }
    }

    fn write_list(&self, url: &str, body: &[u8]) -> Result<(), StoreError> {
        self.inner
            .lock()
            .lists
            .insert(url.to_string(), (body.to_vec(), OffsetDateTime::now_utc()));
        Ok(())
    }

    fn list_meta(&self, url: &str) -> Result<Option<ListMeta>, StoreError> {
        Ok(self
            .inner
            .lock()
            .lists
            .get(url)
            .map(|(bytes, modified)| ListMeta {
                bytes: bytes.len() as u64,
                modified: *modified,
            }))
    }

    fn prune_lists(&self, keep: &[&str]) -> Result<usize, StoreError> {
        let mut inner = self.inner.lock();
        let before = inner.lists.len();
        inner.lists.retain(|url, _| keep.contains(&url.as_str()));
        Ok(before - inner.lists.len())
    }

    fn describe(&self) -> String {
        "memory".into()
    }
}

/// Used by the contract suite to plant a half-present CA.
#[cfg(test)]
impl MemStore {
    pub fn set_ca_for_test(&self, material: Option<CaMaterial>) {
        self.inner.lock().ca = material;
    }
}
