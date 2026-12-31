//! JSON handlers for the admin interface.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::response::IntoResponse;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::Config;
use crate::error::Error;
use crate::lists::ListStatus;
use crate::state::AppState;

use super::extract::JsonBody;

// ---------------------------------------------------------------- API types

#[derive(Debug, Serialize)]
pub(super) struct Status {
    version: &'static str,
    uptime_seconds: i64,
    counters: crate::stats::Counters,
    blocked_domains: usize,
    allowed_domains: usize,
    filter_sources: Vec<String>,
    dns_lists: Vec<ListStatus>,
    filter_lists: Vec<ListStatus>,
    resource_library: Option<ListStatus>,
    ca_fingerprint: String,
    ca_cached_hosts: u64,
    config: Arc<Config>,
}

pub(super) async fn status(State(state): State<Arc<AppState>>) -> Json<Status> {
    let domains = state.domains();
    let filter = state.filter();
    let lists = state.list_status();

    Json(Status {
        version: env!("CARGO_PKG_VERSION"),
        uptime_seconds: (state.clock.now_utc() - state.started).whole_seconds(),
        counters: state.stats.snapshot(),
        blocked_domains: domains.blocked_count(),
        allowed_domains: domains.allowed_count(),
        filter_sources: filter.sources.clone(),
        dns_lists: lists.dns,
        filter_lists: lists.filters,
        resource_library: lists.resource_library,
        ca_fingerprint: state.ca.fingerprint(),
        ca_cached_hosts: state.ca.cached_hosts(),
        config: state.config(),
    })
}

pub(super) async fn get_config(State(state): State<Arc<AppState>>) -> Json<Arc<Config>> {
    Json(state.config())
}

#[derive(Debug, Serialize)]
pub(super) struct ConfigSaved {
    ok: bool,
    /// Listener addresses and admin TLS are applied at startup, so changing
    /// either needs a restart before it takes effect.
    restart_required: bool,
}

pub(super) async fn healthz() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

pub(super) async fn put_config(
    State(state): State<Arc<AppState>>,
    JsonBody(config): JsonBody<Config>,
) -> Result<Json<ConfigSaved>, Error> {
    let mut needs_restart = false;
    state
        .update_config(|current| {
            needs_restart = restart_required(current, &config);
            *current = config;
        })
        .await?;

    Ok(Json(ConfigSaved {
        ok: true,
        restart_required: needs_restart,
    }))
}

/// Bound at process start: listen addresses, whether a service is running,
/// and the admin listener's TLS certificate.
fn restart_required(previous: &Config, next: &Config) -> bool {
    previous.proxy.listen != next.proxy.listen
        || previous.dns.listen != next.dns.listen
        || previous.admin.listen != next.admin.listen
        || previous.proxy.enabled != next.proxy.enabled
        || previous.dns.enabled != next.dns.enabled
        || previous.admin.tls_enabled != next.admin.tls_enabled
        || previous.admin.tls_hostname != next.admin.tls_hostname
}

pub(super) async fn reload(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    state.reload().await;
    Json(json!({ "ok": true }))
}

pub(super) async fn refresh_lists(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    state.refresh_lists().await;
    let lists = state.list_status();
    Json(json!({
        "ok": true,
        "dns_lists": lists.dns,
        "filter_lists": lists.filters,
        "resource_library": lists.resource_library,
    }))
}

#[derive(Debug, Deserialize)]
pub(super) struct EventQuery {
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    crate::config::DEFAULT_EVENT_LIMIT
}

pub(super) async fn events(
    State(state): State<Arc<AppState>>,
    Query(query): Query<EventQuery>,
) -> impl IntoResponse {
    Json(
        state
            .stats
            .recent(query.limit.min(state.config().limits.max_events)),
    )
}

pub(super) async fn clear_events(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    state.stats.clear();
    Json(json!({ "ok": true }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum DomainList {
    Blocked,
    Allowed,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum DomainAction {
    Add,
    Remove,
}

#[derive(Debug, Deserialize)]
pub(super) struct DomainEdit {
    list: DomainList,
    action: DomainAction,
    domain: String,
}

/// Adds or removes a single domain. Kept separate from the whole-config PUT so
/// the common case does not have to round-trip every setting.
pub(super) async fn edit_domain(
    State(state): State<Arc<AppState>>,
    JsonBody(edit): JsonBody<DomainEdit>,
) -> Result<Json<serde_json::Value>, Error> {
    let Some(domain) = crate::domains::normalise(&edit.domain) else {
        return Err(Error::invalid_input("domain is not a valid host name"));
    };
    let domain = domain.into_owned();
    let list = edit.list;
    let action = edit.action;
    let saved = domain.clone();

    state
        .update_config(|config| {
            let target = match list {
                DomainList::Blocked => &mut config.dns.blocked_domains,
                DomainList::Allowed => &mut config.dns.allowed_domains,
            };

            match action {
                DomainAction::Add => {
                    if !target.contains(&saved) {
                        target.push(saved.clone());
                        target.sort();
                    }
                }
                DomainAction::Remove => target.retain(|existing| existing != &saved),
            }
        })
        .await?;
    Ok(Json(json!({ "ok": true, "domain": domain })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_changes_need_a_restart_and_auth_required_does_not() {
        let previous = Config::default();

        let mut enabled = previous.clone();
        enabled.admin.tls_enabled = true;
        assert!(restart_required(&previous, &enabled));

        let mut named = previous.clone();
        named.admin.tls_hostname = Some("admin.example".into());
        assert!(restart_required(&previous, &named));

        let mut cleared = named.clone();
        cleared.admin.tls_hostname = None;
        assert!(restart_required(&named, &cleared));

        let mut auth = previous.clone();
        auth.admin.auth_required = false;
        assert!(!restart_required(&previous, &auth));
    }
}
