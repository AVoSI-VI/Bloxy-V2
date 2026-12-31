//! The filtering HTTP/HTTPS proxy.
//!
//! Plain HTTP arrives as absolute-form requests and is filtered directly.
//! HTTPS arrives as `CONNECT`; when interception is enabled the proxy answers
//! the tunnel itself with a certificate minted by the local CA, then filters
//! the requests inside it. When interception is off, or the host is on the
//! bypass list, the bytes are relayed opaquely and only the hostname can be
//! filtered.

mod body;
mod connect;
mod forward;
mod headers;
mod outbound;
mod pool;
mod rewrite;
mod target;
#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cosmetic;
#[cfg(test)]
mod tests_hardening;
#[cfg(test)]
mod tests_redirect;
mod upstream;

use pool::IdlePool;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use crate::state::AppState;
use crate::stats::Source;

pub(super) use body::{full_body, ProxyBody};
use target::Origin;
use upstream::Upstream;

struct Proxy {
    state: Arc<AppState>,
    tls: tokio_rustls::TlsConnector,
    rewrites: Arc<Semaphore>,
    pool: Arc<IdlePool>,
}

/// One client connection. An intercepted CONNECT creates a nested session for
/// the requests inside the tunnel.
struct Session {
    proxy: Arc<Proxy>,
    client: SocketAddr,
    upstream: Arc<Upstream>,
    /// `Some` when this session is the inside of an intercepted TLS tunnel.
    intercepted: Option<Origin>,
}

pub async fn serve(state: Arc<AppState>) -> Result<()> {
    let listen = state.config().proxy.listen;
    let listener = TcpListener::bind(listen)
        .await
        .with_context(|| format!("binding proxy listener on {listen}"))?;
    serve_on(listener, state).await
}

pub async fn serve_on(listener: TcpListener, state: Arc<AppState>) -> Result<()> {
    let listen = listener.local_addr().unwrap_or(state.config().proxy.listen);
    tracing::info!(address = %listen, "proxy listening");

    let limits = &state.config().limits;
    let connections = Arc::new(Semaphore::new(limits.proxy_max_connections));
    let proxy = Arc::new(Proxy {
        rewrites: Arc::new(Semaphore::new(limits.max_concurrent_rewrites)),
        pool: IdlePool::new(
            limits.upstream_idle(),
            limits.upstream_idle_per_origin,
            limits.upstream_idle_total,
        ),
        tls: upstream::tls_connector(),
        state,
    });

    loop {
        let permit = connections
            .clone()
            .acquire_owned()
            .await
            .expect("proxy connection semaphore closed");
        let (stream, client) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::warn!(%error, "proxy accept failed");
                continue;
            }
        };
        stream.set_nodelay(true).ok();

        let session = Arc::new(Session {
            upstream: Arc::new(Upstream::new(proxy.tls.clone(), proxy.pool.clone())),
            proxy: proxy.clone(),
            client,
            intercepted: None,
        });

        let timeout = proxy.state.config().limits.proxy_header_timeout();
        tokio::spawn(async move {
            let _permit = permit;
            let service = service_fn(move |req| {
                let session = session.clone();
                async move { Ok::<_, Infallible>(handle(req, session).await) }
            });

            let result = http1_server(timeout)
                .serve_connection(TokioIo::new(stream), service)
                .with_upgrades()
                .await;

            if let Err(error) = result {
                tracing::debug!(%client, %error, "proxy connection ended");
            }
        });
    }
}

fn http1_server(timeout: Duration) -> http1::Builder {
    let mut builder = http1::Builder::new();
    builder.preserve_header_case(true).title_case_headers(true);
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(timeout);
    builder
}

async fn handle(req: Request<Incoming>, session: Arc<Session>) -> Response<ProxyBody> {
    if req.method() == Method::CONNECT {
        return connect::handle_connect(req, session).await;
    }
    forward::forward(req, session).await
}

fn blocked_by_filter(session: &Session, target: &str, rule: &str) -> Response<ProxyBody> {
    refuse(session, target, rule, "blocked by bloxy (filter list)")
}

fn serve_redirect(
    session: &Session,
    target: &str,
    redirect: crate::filter::Decision,
    origin: Option<&str>,
    head: bool,
) -> Response<ProxyBody> {
    let crate::filter::Decision::Redirect {
        rule,
        name,
        content_type,
        body,
    } = redirect
    else {
        unreachable!("serve_redirect is only called for Decision::Redirect");
    };
    let reason = format!("{rule} {name}");
    session.proxy.state.stats.record_blocked(
        Source::Proxy,
        &session.client.ip().to_string(),
        target,
        &reason,
    );
    body::redirect_response(&content_type, body, origin, head)
}

fn refuse(session: &Session, target: &str, reason: &str, message: &str) -> Response<ProxyBody> {
    session.proxy.state.stats.record_blocked(
        Source::Proxy,
        &session.client.ip().to_string(),
        target,
        reason,
    );
    body::simple(hyper::StatusCode::FORBIDDEN, message)
}

fn blocked_by_domain(session: &Session, target: &str) -> Response<ProxyBody> {
    refuse(
        session,
        target,
        "domain blocklist",
        "blocked by bloxy (domain blocklist)",
    )
}

fn blocked_by_policy(session: &Session, target: &str) -> Response<ProxyBody> {
    refuse(
        session,
        target,
        "destination policy",
        "blocked by bloxy (destination policy)",
    )
}

fn origin_failure(error: crate::net_guard::ConnectFailure) -> Response<ProxyBody> {
    match error {
        crate::net_guard::ConnectFailure::Refused => body::simple(
            hyper::StatusCode::FORBIDDEN,
            "blocked by bloxy (destination policy)",
        ),
        crate::net_guard::ConnectFailure::TimedOut => body::simple(
            hyper::StatusCode::GATEWAY_TIMEOUT,
            "bloxy timed out waiting for the origin",
        ),
        crate::net_guard::ConnectFailure::Failed(_) => body::simple(
            hyper::StatusCode::BAD_GATEWAY,
            "bloxy could not reach the origin",
        ),
    }
}

fn via_loop<T>(req: &Request<T>, session: &Session) -> Option<Response<ProxyBody>> {
    if headers::has_via_token(req, &session.proxy.state.via_token) {
        Some(body::simple(
            hyper::StatusCode::LOOP_DETECTED,
            "bloxy refused a request that already passed through this instance",
        ))
    } else {
        None
    }
}
