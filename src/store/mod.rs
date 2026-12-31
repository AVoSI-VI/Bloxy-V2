//! Persistence seam. Nothing outside this module calls `std::fs`.

#[cfg(test)]
mod contract;
pub(crate) mod fs;
#[cfg(test)]
mod mem;

use time::OffsetDateTime;

use crate::auth::Credentials;
use crate::config::Config;
use crate::error::StoreError;

pub use fs::{read_file, FsStore};
#[cfg(test)]
pub use mem::MemStore;

/// PEM certificate and PKCS#8 key of the local CA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaMaterial {
    pub cert_pem: String,
    pub key_pem: String,
}

/// Cached-list size and modification time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListMeta {
    pub bytes: u64,
    pub modified: OffsetDateTime,
}

/// Synchronous persistence. Async callers wrap content reads and writes in
/// `spawn_blocking` from Phase 2.
pub trait Store: Send + Sync + 'static {
    fn load_config(&self) -> Result<Option<Config>, StoreError>;
    fn save_config(&self, config: &Config) -> Result<(), StoreError>;
    fn load_credentials(&self) -> Result<Credentials, StoreError>;
    fn save_credentials(&self, credentials: &Credentials) -> Result<(), StoreError>;
    #[allow(dead_code)] // Phase 3 re-reads credentials when this value changes.
    fn credentials_revision(&self) -> Result<u64, StoreError>;
    fn load_ca(&self) -> Result<Option<CaMaterial>, StoreError>;
    fn save_ca(&self, material: &CaMaterial) -> Result<(), StoreError>;
    fn read_list(&self, url: &str) -> Result<Option<String>, StoreError>;
    fn write_list(&self, url: &str, body: &[u8]) -> Result<(), StoreError>;
    fn list_meta(&self, url: &str) -> Result<Option<ListMeta>, StoreError>;
    fn prune_lists(&self, keep: &[&str]) -> Result<usize, StoreError>;
    fn describe(&self) -> String;
}

pub(crate) fn hash_revision(bytes: &[u8]) -> u64 {
    let digest = crate::ca::sha256(bytes);
    u64::from_be_bytes(digest[..8].try_into().expect("sha256 is 32 bytes"))
}

pub(crate) fn parse_config_bytes(bytes: &[u8]) -> Result<Config, StoreError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| StoreError::new(format!("config is not UTF-8: {error}")))?;
    Config::parse(text).map_err(|error| StoreError::new(error.to_string()))
}

pub(crate) fn parse_credentials_bytes(bytes: &[u8]) -> Result<Credentials, StoreError> {
    serde_json::from_slice(bytes)
        .map_err(|error| StoreError::new(format!("parsing credentials: {error}")))
}

pub(crate) fn json_bytes<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, StoreError> {
    serde_json::to_vec_pretty(value).map_err(|error| StoreError::new(error.to_string()))
}
