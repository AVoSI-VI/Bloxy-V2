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
mod rewrite;
mod target;
#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
mod tests;
mod upstream;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use crate::state::AppState;
use crate::stats::Source;

pub(super) use body::{full_body, ProxyBody};
use target::Origin;
use upstream::Upstream;

struct Proxy {
    state: Arc<AppState>,
    tls: tokio_rustls::TlsConnector,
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

    let proxy = Arc::new(Proxy {
        state,
        tls: upstream::tls_connector(),
    });

    loop {
        let (stream, client) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::warn!(%error, "proxy accept failed");
                continue;
            }
        };
        stream.set_nodelay(true).ok();

        let session = Arc::new(Session {
            upstream: Arc::new(Upstream::new(proxy.tls.clone())),
            proxy: proxy.clone(),
            client,
            intercepted: None,
        });

        tokio::spawn(async move {
            let service = service_fn(move |req| {
                let session = session.clone();
                async move { Ok::<_, Infallible>(handle(req, session).await) }
            });

            let result = http1_server()
                .serve_connection(TokioIo::new(stream), service)
                // Required for CONNECT and WebSocket upgrades.
                .with_upgrades()
                .await;

            if let Err(error) = result {
                tracing::debug!(%client, %error, "proxy connection ended");
            }
        });
    }
}

fn http1_server() -> http1::Builder {
    let mut builder = http1::Builder::new();
    builder.preserve_header_case(true).title_case_headers(true);
    builder
}

async fn handle(req: Request<Incoming>, session: Arc<Session>) -> Response<ProxyBody> {
    if req.method() == Method::CONNECT {
        return connect::handle_connect(req, session).await;
    }
    forward::forward(req, session).await
}

fn blocked_by_domain(session: &Session, client_ip: &str, target: &str) -> Response<ProxyBody> {
    session
        .proxy
        .state
        .stats
        .record_blocked(Source::Proxy, client_ip, target, "domain blocklist");
    body::simple(
        hyper::StatusCode::FORBIDDEN,
        "blocked by bloxy (domain blocklist)",
    )
}

fn blocked_by_policy(session: &Session, target: &str) -> Response<ProxyBody> {
    session.proxy.state.stats.record_blocked(
        Source::Proxy,
        &session.client.ip().to_string(),
        target,
        "destination policy",
    );
    body::simple(
        hyper::StatusCode::FORBIDDEN,
        "blocked by bloxy (destination policy)",
    )
}
