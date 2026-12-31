//! Downloading and caching of remote block/filter lists.
//!
//! Lists are cached on disk so a restart (or an offline start) does not need
//! the network. A failed refresh never discards a good cached copy.

use std::sync::Arc;

use anyhow::Context;
use futures::stream::{self, StreamExt};
use serde::Serialize;

use crate::clock::rfc3339;
use crate::config::{LimitsConfig, ListSource};
use crate::filter::FilterList;
use crate::net_guard::{check_url_literal, NetPolicy, PolicyResolver};
use crate::store::Store;

use crate::lists_includes::splice_includes;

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
    /// Effective trust of a filter list. Always false for DNS blocklists and
    /// the resource library.
    pub trusted: bool,
}

pub fn client(limits: &LimitsConfig, policy: std::sync::Arc<NetPolicy>) -> reqwest::Client {
    let redirect_policy = policy.clone();
    reqwest::Client::builder()
        .timeout(limits.list_fetch_timeout())
        .user_agent(concat!("bloxy/", env!("CARGO_PKG_VERSION")))
        .dns_resolver(PolicyResolver::new(policy.clone()))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() > 5 {
                return attempt.error("too many redirects");
            }
            if let Err(error) = check_url_literal(&redirect_policy, attempt.url()) {
                return attempt.error(error.to_string());
            }
            attempt.follow()
        }))
        .build()
        .expect("static reqwest client configuration is valid")
}

#[cfg(test)]
pub fn client_for_tests(limits: &LimitsConfig) -> reqwest::Client {
    client(limits, NetPolicy::allowing_loopback(Vec::new()))
}

/// Downloads every enabled source into the cache. Disabled sources are left
/// alone but still reported. Results stay in configuration order.
pub async fn refresh(
    http: &reqwest::Client,
    store: Arc<dyn Store>,
    sources: &[ListSource],
    limits: &LimitsConfig,
    policy: &NetPolicy,
    expand_includes: bool,
) -> Vec<ListStatus> {
    // Built as a plain loop rather than `.map()`: a closure returning a
    // borrowing future cannot be inferred as higher-ranked here.
    let mut pending = Vec::with_capacity(sources.len());
    for source in sources {
        pending.push(refresh_one(
            http,
            store.clone(),
            source,
            limits,
            policy,
            expand_includes,
        ));
    }

    stream::iter(pending)
        .buffered(limits.list_fetch_concurrency)
        .collect::<Vec<_>>()
        .await
}

async fn refresh_one(
    http: &reqwest::Client,
    store: Arc<dyn Store>,
    source: &ListSource,
    limits: &LimitsConfig,
    policy: &NetPolicy,
    expand_includes: bool,
) -> ListStatus {
    if !source.enabled {
        return status(store.as_ref(), source, None);
    }

    match fetch_one(http, store.clone(), source, limits, policy, expand_includes).await {
        Ok(()) => status(store.as_ref(), source, None),
        Err(error) => {
            tracing::warn!(url = %source.url, %error, "list refresh failed");
            status(store.as_ref(), source, Some(error.to_string()))
        }
    }
}

pub(crate) async fn fetch_one(
    http: &reqwest::Client,
    store: Arc<dyn Store>,
    source: &ListSource,
    limits: &LimitsConfig,
    policy: &NetPolicy,
    expand_includes: bool,
) -> anyhow::Result<()> {
    let parsed = url::Url::parse(&source.url).context("list URL")?;
    let mut text = download_text(http, &source.url, limits, policy).await?;
    if expand_includes {
        text = splice_includes(http, &parsed, text, limits, policy).await?;
    }
    let url = source.url.clone();
    let name = source.name.clone();
    let bytes = text.len();
    tokio::task::spawn_blocking(move || store.write_list(&url, text.as_bytes()))
        .await
        .context("list write task panicked")??;

    tracing::info!(name = %name, bytes, "list updated");
    Ok(())
}

/// Downloads one URL under the list cap and destination policy.
pub(crate) async fn download_text(
    http: &reqwest::Client,
    url: &str,
    limits: &LimitsConfig,
    policy: &NetPolicy,
) -> anyhow::Result<String> {
    let parsed = url::Url::parse(url).context("list URL")?;
    // IP-literal URLs skip the resolver, so classify them here as well.
    check_url_literal(policy, &parsed)?;

    let mut response = http.get(url).send().await?.error_for_status()?;

    if let Some(length) = response.content_length() {
        anyhow::ensure!(
            length <= limits.list_max_bytes,
            "list is {length} bytes, over the {} byte limit",
            limits.list_max_bytes
        );
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        let next = body.len() as u64 + chunk.len() as u64;
        anyhow::ensure!(
            next <= limits.list_max_bytes,
            "list is over the {} byte limit",
            limits.list_max_bytes
        );
        body.extend_from_slice(&chunk);
    }

    String::from_utf8(body).context("list is not UTF-8")
}

/// Reads cached filter lists with each source's effective trust.
pub fn load_cached_filters(store: &dyn Store, sources: &[ListSource]) -> Vec<FilterList> {
    sources
        .iter()
        .filter(|source| source.enabled)
        .filter_map(|source| match store.read_list(&source.url) {
            Ok(Some(text)) => Some(FilterList {
                name: source.name.clone(),
                text,
                trusted: source.is_trusted(),
            }),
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
        trusted: source.is_trusted(),
    }
}

/// Removes cache files that no longer belong to any configured source.
pub fn prune_cache(store: &dyn Store, urls: &[String]) {
    let keep: Vec<&str> = urls.iter().map(String::as_str).collect();
    if let Err(error) = store.prune_lists(&keep) {
        tracing::warn!(%error, "could not prune the list cache");
    }
}

/// Writes an imported library under `url` after checking that it loads.
pub fn import_library(store: &dyn Store, url: &str, bytes: &[u8]) -> anyhow::Result<()> {
    let text = std::str::from_utf8(bytes).context("resource library is not UTF-8")?;
    crate::filter::load_library(text).map_err(|error| anyhow::anyhow!(error))?;
    store.write_list(url, bytes)?;
    Ok(())
}

/// True when the cache holds a copy of this URL.
pub fn is_cached(store: &dyn Store, url: &str) -> bool {
    matches!(store.list_meta(url), Ok(Some(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemStore;

    fn library_with(count: usize) -> String {
        let entries: Vec<_> = (0..count)
            .map(|index| {
                serde_json::json!({
                    "name": format!("bloxy-{index}.js"),
                    "aliases": [],
                    "kind": { "mime": "application/javascript" },
                    "content": "Zg==",
                    "dependencies": [],
                    "permission": 0
                })
            })
            .collect();
        serde_json::to_string(&entries).unwrap()
    }

    #[test]
    fn import_library_accepts_a_good_file_and_rejects_a_bad_one() {
        let store = MemStore::new();
        let url = "https://example.test/resources.json";
        import_library(&store, url, library_with(50).as_bytes()).unwrap();
        assert!(store.read_list(url).unwrap().is_some());
        assert!(import_library(&store, url, b"not json").is_err());
        assert!(import_library(&store, url, library_with(2).as_bytes()).is_err());
    }
}
