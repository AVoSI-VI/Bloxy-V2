//! Downloading and caching of remote block/filter lists.
//!
//! Lists are cached on disk so a restart (or an offline start) does not need
//! the network. A failed refresh never discards a good cached copy.

use futures::stream::{self, StreamExt};
use serde::Serialize;

use crate::clock::rfc3339;
use crate::config::{LimitsConfig, ListSource};
use crate::store::Store;

#[derive(Debug, Clone, Serialize)]
pub struct ListStatus {
    pub name: String,
    pub url: String,
    pub enabled: bool,
    /// Size of the cached copy, if there is one.
    pub bytes: u64,
    /// RFC 3339 timestamp of the cached copy.
    pub updated: Option<String>,
    /// Populated when the most recent refresh failed. The cached copy, if any,
    /// is still in use.
    pub error: Option<String>,
}

pub fn client(limits: &LimitsConfig) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(limits.list_fetch_timeout())
        .user_agent(concat!("bloxy/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("static reqwest client configuration is valid")
}

/// Downloads every enabled source into the cache. Disabled sources are left
/// alone but still reported.
pub async fn refresh(
    http: &reqwest::Client,
    store: &dyn Store,
    sources: &[ListSource],
    limits: &LimitsConfig,
) -> Vec<ListStatus> {
    // Built as a plain loop rather than `.map()`: a closure returning a
    // borrowing future cannot be inferred as higher-ranked here.
    let mut pending = Vec::with_capacity(sources.len());
    for source in sources {
        pending.push(refresh_one(http, store, source, limits));
    }

    let results = stream::iter(pending)
        .buffer_unordered(limits.list_fetch_concurrency)
        .collect::<Vec<_>>()
        .await;

    // `buffer_unordered` yields out of order; restore the configured order so
    // the UI is stable.
    let mut by_url: std::collections::HashMap<&str, ListStatus> = results
        .iter()
        .map(|entry| (entry.url.as_str(), entry.clone()))
        .collect();
    sources
        .iter()
        .filter_map(|source| by_url.remove(source.url.as_str()))
        .collect()
}

async fn refresh_one(
    http: &reqwest::Client,
    store: &dyn Store,
    source: &ListSource,
    limits: &LimitsConfig,
) -> ListStatus {
    if !source.enabled {
        return status(store, source, None);
    }

    match fetch_one(http, store, source, limits).await {
        Ok(()) => status(store, source, None),
        Err(error) => {
            tracing::warn!(url = %source.url, %error, "list refresh failed");
            status(store, source, Some(error.to_string()))
        }
    }
}

async fn fetch_one(
    http: &reqwest::Client,
    store: &dyn Store,
    source: &ListSource,
    limits: &LimitsConfig,
) -> anyhow::Result<()> {
    let response = http.get(&source.url).send().await?.error_for_status()?;

    if let Some(length) = response.content_length() {
        anyhow::ensure!(
            length <= limits.list_max_bytes,
            "list is {length} bytes, over the {} byte limit",
            limits.list_max_bytes
        );
    }

    let body = response.text().await?;
    anyhow::ensure!(
        body.len() as u64 <= limits.list_max_bytes,
        "list is over the {} byte limit",
        limits.list_max_bytes
    );

    store.write_list(&source.url, body.as_bytes())?;

    tracing::info!(name = %source.name, bytes = body.len(), "list updated");
    Ok(())
}

/// Reads the cached text of every enabled source, skipping any that have never
/// been downloaded.
pub fn load_cached(store: &dyn Store, sources: &[ListSource]) -> Vec<(String, String)> {
    sources
        .iter()
        .filter(|source| source.enabled)
        .filter_map(|source| match store.read_list(&source.url) {
            Ok(Some(text)) => Some((source.name.clone(), text)),
            Ok(None) => {
                tracing::debug!(name = %source.name, "no cached copy yet");
                None
            }
            Err(error) => {
                tracing::warn!(name = %source.name, %error, "could not read cached list");
                None
            }
        })
        .collect()
}

pub fn statuses(store: &dyn Store, sources: &[ListSource]) -> Vec<ListStatus> {
    sources
        .iter()
        .map(|source| status(store, source, None))
        .collect()
}

fn status(store: &dyn Store, source: &ListSource, error: Option<String>) -> ListStatus {
    let (bytes, updated) = match store.list_meta(&source.url) {
        Ok(Some(meta)) => (meta.bytes, Some(rfc3339(meta.modified))),
        _ => (0, None),
    };

    ListStatus {
        name: source.name.clone(),
        url: source.url.clone(),
        enabled: source.enabled,
        bytes,
        updated,
        error,
    }
}

/// Removes cache files that no longer belong to any configured source.
pub fn prune_cache(store: &dyn Store, sources: &[ListSource]) {
    let keep: Vec<&str> = sources.iter().map(|source| source.url.as_str()).collect();
    if let Err(error) = store.prune_lists(&keep) {
        tracing::warn!(%error, "could not prune the list cache");
    }
}

/// True when the cache holds a copy of this URL.
pub fn is_cached(store: &dyn Store, url: &str) -> bool {
    matches!(store.list_meta(url), Ok(Some(_)))
}
