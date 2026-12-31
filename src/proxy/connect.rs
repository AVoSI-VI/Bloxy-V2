use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use hyper::body::Incoming;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsAcceptor;

use super::body::{empty_body, simple, ProxyBody};
use super::target::{build_url, origin_from_authority};
use super::Session;
use crate::filter::Decision;
use crate::net_guard::ConnectFailure;

// ---------------------------------------------------------------- CONNECT

pub(super) async fn handle_connect(
    req: Request<Incoming>,
    session: Arc<Session>,
) -> Response<ProxyBody> {
    if let Some(response) = super::via_loop(&req, session.as_ref()) {
        return response;
    }

    let Some(authority) = req.uri().authority().cloned() else {
        return simple(StatusCode::BAD_REQUEST, "CONNECT requires an authority");
    };

    let origin = origin_from_authority(&authority, 443);
    let host = origin.host;
    let port = origin.port;
    let state = &session.proxy.state;
    let target = format!("CONNECT {host}:{port}");

    if !state.config().proxy.allowed_connect_ports.contains(&port) {
        return super::refuse(
            session.as_ref(),
            &target,
            "CONNECT port not allowed",
            "blocked by bloxy (CONNECT port)",
        );
    }

    if state.domains().is_blocked(&host) {
        return super::blocked_by_domain(session.as_ref(), &target);
    }

    let config = state.config();
    let intercept = config.proxy.mitm_enabled && !state.bypass().is_blocked(&host);

    if !intercept && config.filtering.enabled {
        let url = build_url(true, &host, port, "/");
        match state.filter().check(&url, &url, "other", "CONNECT") {
            Decision::Block { rule } | Decision::Redirect { rule, .. } => {
                return super::blocked_by_filter(session.as_ref(), &target, &rule);
            }
            Decision::Rewrite { .. } | Decision::Allow => {}
        }
    }

    // Opaque tunnels dial before answering so a refused destination can be 403.
    // Intercepted HTTPS still answers first; the inner request is checked when
    // `Upstream::connect` runs.
    let tunnel_stream = if intercept {
        None
    } else {
        let timeout = config.limits.connect_timeout();
        match state.proxy_policy().connect(&host, port, timeout).await {
            Ok(stream) => Some(stream),
            Err(ConnectFailure::Refused) => {
                return super::blocked_by_policy(session.as_ref(), &target);
            }
            Err(error) => {
                tracing::debug!(%host, %error, "CONNECT origin dial failed");
                return super::origin_failure(error);
            }
        }
    };

    let idle = config.limits.proxy_tunnel_idle();
    let handshake = config.limits.proxy_handshake_timeout();
    let header_timeout = config.limits.proxy_header_timeout();

    tokio::spawn(async move {
        let upgraded = match tokio::time::timeout(handshake, hyper::upgrade::on(req)).await {
            Ok(Ok(upgraded)) => upgraded,
            Ok(Err(error)) => {
                tracing::debug!(%host, %error, "CONNECT upgrade failed");
                return;
            }
            Err(_) => {
                tracing::debug!(%host, "CONNECT upgrade timed out");
                return;
            }
        };
        let io = TokioIo::new(upgraded);

        let result = if intercept {
            intercept_tls(
                io,
                super::target::Origin {
                    host: host.clone(),
                    port,
                },
                session,
                handshake,
                header_timeout,
                idle,
            )
            .await
        } else {
            tunnel(
                io,
                tunnel_stream.expect("opaque tunnel dialled first"),
                idle,
            )
            .await
        };

        if let Err(error) = result {
            tracing::debug!(%host, %error, "tunnel ended");
        }
    });

    Response::new(empty_body())
}

/// Relays bytes between the client and the origin without inspecting them.
async fn tunnel<I>(io: I, origin: TcpStream, idle: Duration) -> Result<()>
where
    I: AsyncRead + AsyncWrite + Unpin,
{
    copy_idle(io, origin, idle)
        .await
        .context("relaying tunnel bytes")?;
    Ok(())
}

/// Terminates TLS with a minted certificate and serves the requests inside.
async fn intercept_tls<I>(
    io: I,
    origin: super::target::Origin,
    session: Arc<Session>,
    handshake: Duration,
    header_timeout: Duration,
    idle: Duration,
) -> Result<()>
where
    I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let server_config = session.proxy.state.ca.server_config_for(&origin.host)?;
    let stream = tokio::time::timeout(handshake, TlsAcceptor::from(server_config).accept(io))
        .await
        .context("TLS handshake with client timed out")?
        .with_context(|| format!("TLS handshake with client for {}", origin.host))?;

    let inner = Arc::new(Session {
        upstream: Arc::new(super::upstream::Upstream::new(
            session.proxy.tls.clone(),
            session.proxy.pool.clone(),
        )),
        proxy: session.proxy.clone(),
        client: session.client,
        intercepted: Some(origin),
    });

    let service = hyper::service::service_fn(move |req| {
        let inner = inner.clone();
        async move { Ok::<_, std::convert::Infallible>(super::forward::forward(req, inner).await) }
    });

    super::http1_server(header_timeout)
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades()
        .await
        .context("serving intercepted connection")?;
    let _ = idle;
    Ok(())
}

pub(super) async fn copy_idle<A, B>(mut a: A, mut b: B, idle: Duration) -> Result<u64>
where
    A: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    let mut buf_a = [0u8; 8192];
    let mut buf_b = [0u8; 8192];
    let mut copied = 0u64;
    let mut a_open = true;
    let mut b_open = true;
    let idle_sleep = tokio::time::sleep(idle);
    tokio::pin!(idle_sleep);

    while a_open || b_open {
        tokio::select! {
            read = a.read(&mut buf_a), if a_open => {
                match read.context("reading tunnel client")? {
                    0 => {
                        a_open = false;
                        b.shutdown().await.ok();
                    }
                    n => {
                        b.write_all(&buf_a[..n]).await.context("writing tunnel origin")?;
                        copied += n as u64;
                        idle_sleep.as_mut().reset(tokio::time::Instant::now() + idle);
                    }
                }
            }
            read = b.read(&mut buf_b), if b_open => {
                match read.context("reading tunnel origin")? {
                    0 => {
                        b_open = false;
                        a.shutdown().await.ok();
                    }
                    n => {
                        a.write_all(&buf_b[..n]).await.context("writing tunnel client")?;
                        copied += n as u64;
                        idle_sleep.as_mut().reset(tokio::time::Instant::now() + idle);
                    }
                }
            }
            _ = &mut idle_sleep => {
                anyhow::bail!("tunnel idle timeout");
            }
        }
    }
    Ok(copied)
}
