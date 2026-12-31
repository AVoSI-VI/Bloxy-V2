//! bloxy: a filtering proxy with a DNS blackhole and a small admin interface.

mod auth;
mod ca;
mod clock;
mod config;
mod dns;
mod domains;
mod error;
mod filter;
mod lists;
mod lists_includes;
#[cfg(test)]
mod lists_tests;
mod net_guard;
mod proxy;
mod state;
mod state_status;
#[cfg(test)]
mod state_tests;
mod stats;
mod store;
#[cfg(test)]
mod testkit;
mod web;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;

use crate::clock::SystemClock;
use crate::state::AppState;
use crate::store::{FsStore, Store};

#[derive(Debug, Parser)]
#[command(name = "bloxy", version, about, long_about = None)]
struct Args {
    /// Directory holding the config, the CA, and the list cache.
    #[arg(long, value_name = "DIR", default_value = "data")]
    data_dir: PathBuf,

    /// Download every enabled list on startup instead of using the cache.
    #[arg(long)]
    update_lists: bool,

    /// Log filter, in `tracing` syntax.
    #[arg(long, value_name = "FILTER", default_value = "info")]
    log: String,

    /// Prompt for a new admin password, store it, and exit.
    #[arg(long)]
    set_admin_password: bool,

    /// Generate a new API token, print it once, and exit.
    #[arg(long)]
    new_api_token: bool,

    /// Store a resource library file under `filtering.resources_url`.
    #[arg(long, value_name = "FILE")]
    import_resources: Option<PathBuf>,
}

fn main() -> Result<()> {
    let args = Args::parse();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&args.log)),
        )
        .init();

    if args.set_admin_password || args.new_api_token {
        return store_credentials(&args);
    }

    // Every TLS user in the process shares this provider, including reqwest,
    // which is built with `rustls-no-provider` for exactly this reason.
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("a rustls crypto provider was already installed"))?;

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("building the async runtime")?
        .block_on(run(args))
}

async fn run(args: Args) -> Result<()> {
    let store = Arc::new(FsStore::open(args.data_dir)?);
    if let Some(path) = args.import_resources.as_ref() {
        import_resources(store.as_ref(), path)?;
    }
    let state = AppState::new(store, Arc::new(SystemClock)).await?;
    let config = state.config();

    tracing::info!(
        data_dir = %state.store.describe(),
        "CA fingerprint SHA-256 {}",
        state.ca.fingerprint()
    );

    warn_about_admin_auth(&state);

    if args.update_lists {
        tracing::info!("downloading filter lists");
        state.refresh_lists().await;
    } else if !has_any_cached_list(&state) {
        tracing::warn!(
            "no lists are cached yet; start with --update-lists or use \
             \"Update all lists now\" in the admin interface"
        );
    }
    if let Some(url) = state.config().filtering.resources_url.as_deref() {
        if !lists::is_cached(state.store.as_ref(), url) {
            tracing::warn!(
                "no resource library is cached yet; start with --update-lists, \
                 --import-resources, or use \"Update all lists now\" in the admin interface"
            );
        }
    }

    let mut tasks = tokio::task::JoinSet::new();

    if config.proxy.enabled {
        let state = state.clone();
        tasks.spawn(async move { labelled("proxy", proxy::serve(state).await) });
    }

    if config.dns.enabled {
        let state = state.clone();
        tasks.spawn(async move { labelled("dns", dns::serve(state).await) });
    }

    {
        let state = state.clone();
        tasks.spawn(async move { labelled("admin", web::serve(state).await) });
    }

    tracing::info!("bloxy is running; press Ctrl-C to stop");

    // Any service exiting is a fatal condition: they are all supposed to run
    // until shutdown.
    tokio::select! {
        _ = shutdown_signal() => {
            tracing::info!("shutting down");
            Ok(())
        }
        Some(result) = tasks.join_next() => {
            match result {
                Ok(Err(error)) => Err(error),
                Ok(Ok(())) => Ok(()),
                Err(error) => Err(anyhow::anyhow!("a service task panicked: {error}")),
            }
        }
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Password and token commands stay out of the runtime. Building `AppState`
/// reloads every cached list, and these flags need only the credentials file.
fn store_credentials(args: &Args) -> Result<()> {
    let store = FsStore::open(args.data_dir.clone()).context("preparing the data directory")?;
    if args.set_admin_password {
        auth::cli::set_password(&store)?;
    }
    if args.new_api_token {
        auth::cli::new_token(&store)?;
    }
    Ok(())
}

fn warn_about_admin_auth(state: &AppState) {
    let admin = state.config().admin.clone();
    if !admin.auth_required && !admin.listen.ip().is_loopback() {
        tracing::warn!(
            listen = %admin.listen,
            "admin.auth_required is off and the listener is not loopback; \
             the admin interface accepts every request"
        );
    }
    if admin.auth_required && state.auth.credentials().password_hash.is_none() {
        tracing::warn!(
            "no admin password is set; the admin interface is locked until you run bloxy --set-admin-password"
        );
    }
}

fn labelled(service: &'static str, result: Result<()>) -> Result<()> {
    result.with_context(|| format!("the {service} service failed"))
}

fn import_resources(store: &FsStore, path: &std::path::Path) -> Result<()> {
    let config = store.load_config()?.unwrap_or_default();
    let Some(url) = config.filtering.resources_url.as_deref() else {
        anyhow::bail!("filtering.resources_url is null; set a URL before importing a library");
    };
    let bytes =
        crate::store::read_file(path).with_context(|| format!("reading {}", path.display()))?;
    lists::import_library(store, url, &bytes)?;
    tracing::info!(path = %path.display(), bytes = bytes.len(), "resource library imported");
    Ok(())
}

fn has_any_cached_list(state: &Arc<AppState>) -> bool {
    let config = state.config();
    config
        .list_sources()
        .iter()
        .filter(|source| source.enabled)
        .any(|source| lists::is_cached(state.store.as_ref(), &source.url))
}
