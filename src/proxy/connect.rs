use std::sync::Arc;

use anyhow::{Context, Result};
use hyper::body::Incoming;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;
use tokio_rustls::TlsAcceptor;

use super::body::{empty_body, simple, ProxyBody};
use super::target::{host_matches_any, Origin};
use super::Session;

// ---------------------------------------------------------------- CONNECT

pub(super) async fn handle_connect(
    req: Request<Incoming>,
    session: Arc<Session>,
) -> Response<ProxyBody> {
    let Some(authority) = req.uri().authority().cloned() else {
        return simple(StatusCode::BAD_REQUEST, "CONNECT requires an authority");
    };

    let host = authority.host().to_ascii_lowercase();
    let port = authority.port_u16().unwrap_or(443);
    let state = &session.proxy.state;

    if state.domains().is_blocked(&host) {
        return super::blocked_by_domain(
            session.as_ref(),
            &session.client.ip().to_string(),
            &format!("CONNECT {host}:{port}"),
        );
    }

    let config = state.config();
    let intercept = config.proxy.mitm_enabled
        && port == 443
        && !host_matches_any(&host, &config.proxy.mitm_bypass);

    // The tunnel only exists after this response is written, so the rest runs
    // on the upgraded connection.
    tokio::spawn(async move {
        let upgraded = match hyper::upgrade::on(req).await {
            Ok(upgraded) => upgraded,
            Err(error) => {
                tracing::debug!(%host, %error, "CONNECT upgrade failed");
                return;
            }
        };
        let io = TokioIo::new(upgraded);

        let result = if intercept {
            intercept_tls(
                io,
                Origin {
                    host: host.clone(),
                    port,
                },
                session,
            )
            .await
        } else {
            tunnel(io, &host, port).await
        };

        if let Err(error) = result {
            tracing::debug!(%host, %error, "tunnel ended");
        }
    });

    Response::new(empty_body())
}

/// Relays bytes between the client and the origin without inspecting them.
async fn tunnel<I>(mut io: I, host: &str, port: u16) -> Result<()>
where
    I: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut origin = TcpStream::connect((host, port))
        .await
        .with_context(|| format!("connecting to {host}:{port}"))?;
    origin.set_nodelay(true).ok();

    tokio::io::copy_bidirectional(&mut io, &mut origin)
        .await
        .context("relaying tunnel bytes")?;
    Ok(())
}

/// Terminates TLS with a minted certificate and serves the requests inside.
async fn intercept_tls<I>(io: I, origin: Origin, session: Arc<Session>) -> Result<()>
where
    I: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let server_config = session.proxy.state.ca.server_config_for(&origin.host)?;
    let stream = TlsAcceptor::from(server_config)
        .accept(io)
        .await
        .with_context(|| format!("TLS handshake with client for {}", origin.host))?;

    // A fresh upstream so the tunnel's origin connection is not shared with
    // the outer plain-HTTP session.
    let inner = Arc::new(Session {
        upstream: Arc::new(super::upstream::Upstream::new(session.proxy.tls.clone())),
        proxy: session.proxy.clone(),
        client: session.client,
        intercepted: Some(origin),
    });

    // Calls `forward` rather than `handle`: a CONNECT inside an established
    // tunnel is meaningless, and avoiding the recursion keeps the handler
    // future a plain `impl Future`.
    let service = hyper::service::service_fn(move |req| {
        let inner = inner.clone();
        async move { Ok::<_, std::convert::Infallible>(super::forward::forward(req, inner).await) }
    });

    super::http1_server()
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades()
        .await
        .context("serving intercepted connection")?;
    Ok(())
}
