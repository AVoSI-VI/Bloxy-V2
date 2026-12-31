//! Shared runtime state.
//!
//! The compiled engines are held behind `RwLock<Arc<..>>` and swapped
//! wholesale on reload, so request handling never blocks on a rebuild and
//! in-flight requests finish against the engine they started with.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use parking_lot::RwLock;
use time::OffsetDateTime;

use crate::auth::AuthState;
use crate::ca::CertAuthority;
use crate::clock::Clock;
use crate::config::Config;
use crate::domains::{self, DomainSet};
use crate::error::Error;
use crate::filter::FilterEngine;
use crate::lists::{self, ListStatus};
use crate::stats::Stats;
use crate::store::Store;

pub struct AppState {
    pub store: Arc<dyn Store>,
    pub clock: Arc<dyn Clock>,
    pub ca: Arc<CertAuthority>,
    pub stats: Stats,
    pub http: reqwest::Client,
    pub started: OffsetDateTime,
    pub auth: AuthState,
    pub via_token: String,
    proxy_policy: Arc<crate::net_guard::NetPolicy>,
    dns_policy: Arc<crate::net_guard::NetPolicy>,

    config: RwLock<Arc<Config>>,
    filter: RwLock<Arc<FilterEngine>>,
    domains: RwLock<Arc<DomainSet>>,
    bypass: RwLock<Arc<DomainSet>>,
    list_status: RwLock<ListStatuses>,
    list_errors: RwLock<HashMap<String, String>>,

    update_lock: tokio::sync::Mutex<()>,
    rebuild_lock: tokio::sync::Mutex<()>,

    #[cfg(test)]
    rebuilds: RebuildCounts,
}

#[derive(Debug, Clone, Default)]
pub struct ListStatuses {
    pub dns: Vec<ListStatus>,
    pub filters: Vec<ListStatus>,
}

#[derive(Debug, Clone, Copy)]
struct RebuildPlan {
    domains: bool,
    filter: bool,
    bypass: bool,
}

impl RebuildPlan {
    fn all() -> Self {
        Self {
            domains: true,
            filter: true,
            bypass: true,
        }
    }

    fn from_diff(previous: &Config, next: &Config) -> Self {
        Self {
            domains: previous.dns.blocklists != next.dns.blocklists
                || previous.dns.blocked_domains != next.dns.blocked_domains
                || previous.dns.allowed_domains != next.dns.allowed_domains,
            filter: previous.filtering.enabled != next.filtering.enabled
                || previous.filtering.lists != next.filtering.lists
                || previous.filtering.custom_rules != next.filtering.custom_rules,
            bypass: previous.proxy.mitm_bypass != next.proxy.mitm_bypass,
        }
    }

    fn any(self) -> bool {
        self.domains || self.filter || self.bypass
    }
}

#[cfg(test)]
#[derive(Default)]
struct RebuildCounts {
    domains: std::sync::atomic::AtomicUsize,
    filter: std::sync::atomic::AtomicUsize,
    bypass: std::sync::atomic::AtomicUsize,
}

impl AppState {
    pub async fn new(store: Arc<dyn Store>, clock: Arc<dyn Clock>) -> Result<Arc<Self>> {
        let state = Self::create(store, clock)?;
        state.reload().await;
        Ok(state)
    }

    /// Like [`new`](Self::new), but skips the engine rebuild. Router tests use
    /// this so they do not compile filter lists.
    #[cfg(test)]
    pub fn for_tests() -> Result<Arc<Self>> {
        Self::create_for_tests(Arc::new(crate::store::MemStore::new()))
    }

    #[cfg(test)]
    pub fn create_for_tests(store: Arc<crate::store::MemStore>) -> Result<Arc<Self>> {
        Self::create(store, Arc::new(crate::clock::ManualClock::new()))
    }

    fn create(store: Arc<dyn Store>, clock: Arc<dyn Clock>) -> Result<Arc<Self>> {
        let config = match store.load_config()? {
            Some(config) => config,
            None => {
                let config = Config::default();
                store.save_config(&config)?;
                config
            }
        };
        config.validate_startup()?;
        let auth = AuthState::load(store.clone(), clock.clone(), &config.limits)?;
        let ca = Arc::new(CertAuthority::load_or_create(
            store.as_ref(),
            clock.clone(),
            &config.limits,
        )?);
        let bypass = domains::compile_bypass(&config.proxy.mitm_bypass);
        let ports = crate::net_guard::listener_ports(&config);
        #[cfg(not(test))]
        let proxy_policy =
            crate::net_guard::NetPolicy::new(config.proxy.block_private_networks, ports.clone());
        #[cfg(test)]
        let proxy_policy = crate::net_guard::NetPolicy::allowing_loopback(ports.clone());
        let dns_policy = crate::net_guard::NetPolicy::for_dns(ports);
        let http = lists::client(&config.limits, proxy_policy.clone());

        Ok(Arc::new(Self {
            list_status: RwLock::new(ListStatuses {
                dns: lists::statuses(store.as_ref(), &config.dns.blocklists),
                filters: lists::statuses(store.as_ref(), &config.filtering.lists),
            }),
            http,
            stats: Stats::new(clock.clone(), config.limits.max_events),
            started: clock.now_utc(),
            via_token: format!("bloxy-{}", crate::ca::hex(&rand::random::<[u8; 8]>())),
            proxy_policy,
            dns_policy,
            bypass: RwLock::new(Arc::new(bypass)),
            config: RwLock::new(Arc::new(config)),
            filter: RwLock::new(Arc::new(FilterEngine::empty())),
            domains: RwLock::new(Arc::new(DomainSet::new())),
            list_errors: RwLock::new(HashMap::new()),
            update_lock: tokio::sync::Mutex::new(()),
            rebuild_lock: tokio::sync::Mutex::new(()),
            store,
            clock,
            ca,
            auth,
            #[cfg(test)]
            rebuilds: RebuildCounts::default(),
        }))
    }

    pub fn config(&self) -> Arc<Config> {
        self.config.read().clone()
    }

    pub fn proxy_policy(&self) -> Arc<crate::net_guard::NetPolicy> {
        self.proxy_policy.clone()
    }

    pub fn dns_policy(&self) -> Arc<crate::net_guard::NetPolicy> {
        self.dns_policy.clone()
    }

    pub fn filter(&self) -> Arc<FilterEngine> {
        self.filter.read().clone()
    }

    pub fn domains(&self) -> Arc<DomainSet> {
        self.domains.read().clone()
    }

    pub fn bypass(&self) -> Arc<DomainSet> {
        self.bypass.read().clone()
    }

    pub fn list_status(&self) -> ListStatuses {
        self.list_status.read().clone()
    }

    /// Applies `change` to a copy of the current config, validates, saves,
    /// swaps the `Arc`, then rebuilds only what the diff requires.
    pub async fn update_config(
        &self,
        change: impl FnOnce(&mut Config),
    ) -> Result<Arc<Config>, Error> {
        let _update = self.update_lock.lock().await;
        let previous = self.config();
        let mut next = (*previous).clone();
        change(&mut next);
        next.validate()
            .map_err(|error| Error::invalid_input(error.to_string()))?;

        let store = self.store.clone();
        let to_save = next.clone();
        tokio::task::spawn_blocking(move || store.save_config(&to_save))
            .await
            .map_err(|error| Error::internal(format!("config save task panicked: {error}")))?
            .map_err(Error::from)?;

        let sources = next.list_sources();
        let next = Arc::new(next);
        self.proxy_policy
            .set_block_private(next.proxy.block_private_networks);
        let ports = crate::net_guard::listener_ports(&next);
        self.proxy_policy.set_listener_ports(ports.clone());
        self.dns_policy.set_listener_ports(ports);
        *self.config.write() = next.clone();

        let store = self.store.clone();
        let prune_sources = sources.clone();
        tokio::task::spawn_blocking(move || lists::prune_cache(store.as_ref(), &prune_sources))
            .await
            .map_err(|error| Error::internal(format!("cache prune task panicked: {error}")))?;

        self.drop_errors_outside(&sources);
        let plan = RebuildPlan::from_diff(&previous, &next);
        if plan.any() {
            self.rebuild(plan).await;
        }
        self.refresh_statuses();
        Ok(next)
    }

    /// Rebuilds the domain set, filter engine and bypass set from the cache.
    pub async fn reload(&self) {
        self.rebuild(RebuildPlan::all()).await;
        self.refresh_statuses();
    }

    /// Downloads every enabled list, then rebuilds.
    pub async fn refresh_lists(&self) {
        let config = self.config();
        let policy = self.proxy_policy();
        let dns = lists::refresh(
            &self.http,
            self.store.clone(),
            &config.dns.blocklists,
            &config.limits,
            &policy,
        )
        .await;
        let filters = lists::refresh(
            &self.http,
            self.store.clone(),
            &config.filtering.lists,
            &config.limits,
            &policy,
        )
        .await;
        self.remember_refresh_results(&dns);
        self.remember_refresh_results(&filters);
        self.reload().await;
    }

    async fn rebuild(&self, plan: RebuildPlan) {
        if !plan.any() {
            return;
        }
        let _rebuild = self.rebuild_lock.lock().await;
        let config = self.config();

        if plan.domains {
            self.rebuild_domains(&config).await;
        }
        if plan.filter {
            self.rebuild_filter(&config).await;
        }
        if plan.bypass {
            let set = domains::compile_bypass(&config.proxy.mitm_bypass);
            tracing::info!(
                entries = config.proxy.mitm_bypass.len(),
                "bypass set rebuilt"
            );
            *self.bypass.write() = Arc::new(set);
            #[cfg(test)]
            self.rebuilds
                .bypass
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    async fn rebuild_domains(&self, config: &Config) {
        let store = self.store.clone();
        let sources = config.dns.blocklists.clone();
        let dns_lists =
            match tokio::task::spawn_blocking(move || lists::load_cached(store.as_ref(), &sources))
                .await
            {
                Ok(lists) => lists,
                Err(error) => {
                    tracing::error!(%error, "list read task panicked; keeping previous domain set");
                    return;
                }
            };

        let blocked = config.dns.blocked_domains.clone();
        let allowed = config.dns.allowed_domains.clone();
        let built = tokio::task::spawn_blocking(move || {
            let mut set = DomainSet::new();
            for (name, text) in &dns_lists {
                let parsed = domains::parse_domain_list(text);
                tracing::info!(list = %name, domains = parsed.len(), "loaded DNS blocklist");
                for domain in parsed {
                    set.block_normalised(&domain);
                }
            }
            for domain in &blocked {
                set.block(domain);
            }
            for domain in &allowed {
                set.allow(domain);
            }
            set
        })
        .await;

        match built {
            Ok(set) => {
                tracing::info!(
                    blocked_domains = set.blocked_count(),
                    allowed_domains = set.allowed_count(),
                    "domain set rebuilt"
                );
                *self.domains.write() = Arc::new(set);
                #[cfg(test)]
                self.rebuilds
                    .domains
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Err(error) => {
                tracing::error!(%error, "domain set rebuild panicked; keeping previous set");
            }
        }
    }

    async fn rebuild_filter(&self, config: &Config) {
        let store = self.store.clone();
        let sources = config.filtering.lists.clone();
        let filter_lists = match tokio::task::spawn_blocking(move || {
            lists::load_cached(store.as_ref(), &sources)
        })
        .await
        {
            Ok(lists) => lists,
            Err(error) => {
                tracing::error!(%error, "list read task panicked; keeping previous filter engine");
                return;
            }
        };

        let enabled = config.filtering.enabled;
        let custom_rules = config.filtering.custom_rules.clone();
        let built = tokio::task::spawn_blocking(move || {
            if enabled {
                FilterEngine::build(filter_lists, &custom_rules)
            } else {
                FilterEngine::empty()
            }
        })
        .await;

        match built {
            Ok(filter) => {
                tracing::info!(filter_lists = filter.sources.len(), "filter engine rebuilt");
                *self.filter.write() = Arc::new(filter);
                #[cfg(test)]
                self.rebuilds
                    .filter
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Err(error) => {
                tracing::error!(%error, "filter engine rebuild panicked; keeping previous engine");
            }
        }
    }

    fn remember_refresh_results(&self, statuses: &[ListStatus]) {
        let mut errors = self.list_errors.write();
        for status in statuses {
            if let Some(error) = &status.error {
                errors.insert(status.url.clone(), error.clone());
            } else if status.enabled {
                errors.remove(&status.url);
            }
        }
    }

    fn drop_errors_outside(&self, sources: &[crate::config::ListSource]) {
        let keep: HashSet<&str> = sources.iter().map(|source| source.url.as_str()).collect();
        self.list_errors
            .write()
            .retain(|url, _| keep.contains(url.as_str()));
    }

    /// Recomputes cache metadata and merges the last refresh error of each URL.
    fn refresh_statuses(&self) {
        let config = self.config();
        let errors = self.list_errors.read().clone();
        let mut dns = lists::statuses(self.store.as_ref(), &config.dns.blocklists);
        let mut filters = lists::statuses(self.store.as_ref(), &config.filtering.lists);
        merge_errors(&mut dns, &errors);
        merge_errors(&mut filters, &errors);
        *self.list_status.write() = ListStatuses { dns, filters };
    }

    #[cfg(test)]
    pub fn rebuild_counts(&self) -> (usize, usize, usize) {
        use std::sync::atomic::Ordering::SeqCst;
        (
            self.rebuilds.domains.load(SeqCst),
            self.rebuilds.filter.load(SeqCst),
            self.rebuilds.bypass.load(SeqCst),
        )
    }

    #[cfg(test)]
    pub fn reset_rebuild_counts(&self) {
        use std::sync::atomic::Ordering::SeqCst;
        self.rebuilds.domains.store(0, SeqCst);
        self.rebuilds.filter.store(0, SeqCst);
        self.rebuilds.bypass.store(0, SeqCst);
    }
}

fn merge_errors(statuses: &mut [ListStatus], errors: &HashMap<String, String>) {
    for status in statuses {
        if status.error.is_none() {
            status.error = errors.get(&status.url).cloned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_tests_builds_state_on_the_memory_store() {
        crate::testkit::install_crypto();
        let state = AppState::for_tests().unwrap();
        assert_eq!(state.store.describe(), "memory");
        assert!(state.config().limits.max_events > 0);
    }

    #[test]
    fn rebuild_plan_follows_the_table() {
        let previous = Config::default();

        let mut domains = previous.clone();
        domains.dns.blocked_domains.push("ads.example".into());
        let plan = RebuildPlan::from_diff(&previous, &domains);
        assert!(plan.domains && !plan.filter && !plan.bypass);

        let mut lists = previous.clone();
        lists.dns.blocklists[0].enabled = false;
        let plan = RebuildPlan::from_diff(&previous, &lists);
        assert!(plan.domains && !plan.filter && !plan.bypass);

        let mut filter = previous.clone();
        filter.filtering.custom_rules.push("||ads.example^".into());
        let plan = RebuildPlan::from_diff(&previous, &filter);
        assert!(!plan.domains && plan.filter && !plan.bypass);

        let mut bypass = previous.clone();
        bypass.proxy.mitm_bypass.push("pinned.test".into());
        let plan = RebuildPlan::from_diff(&previous, &bypass);
        assert!(!plan.domains && !plan.filter && plan.bypass);

        let mut auth = previous.clone();
        auth.admin.auth_required = false;
        let plan = RebuildPlan::from_diff(&previous, &auth);
        assert!(!plan.any());
    }
}
