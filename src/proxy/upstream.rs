//! Outbound connections to origin servers.
//!
//! Each client connection owns one `Upstream`, which keeps a single origin
//! connection alive and reuses it. Because HTTP/1.1 exchanges on a connection
//! are ordered anyway, serialising through one mutex costs nothing and saves a
//! TCP and TLS handshake per request.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use hyper::body::Incoming;
use hyper::client::conn::http1::SendRequest;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use rustls::{ClientConfig, RootCertStore};
use rustls_pki_types::ServerName;
use tokio_rustls::TlsConnector;

use super::pool::{ConnectionKey, IdlePool};
use super::target::Target;
use super::ProxyBody;
use crate::net_guard::{ConnectFailure, NetPolicy};

pub struct Upstream {
    tls: TlsConnector,
    pool: Arc<IdlePool>,
    active: tokio::sync::Mutex<Option<Active>>,
}

struct Active {
    key: ConnectionKey,
    sender: SendRequest<ProxyBody>,
}

pub(super) struct SendOpts {
    pub policy: Arc<NetPolicy>,
    pub connect_timeout: Duration,
    pub handshake_timeout: Duration,
    pub response_timeout: Duration,
}

impl Upstream {
    pub fn new(tls: TlsConnector, pool: Arc<IdlePool>) -> Self {
        Self {
            tls,
            pool,
            active: tokio::sync::Mutex::new(None),
        }
    }

    /// Sends `request` to the target, reusing the pooled connection when it
    /// targets the same origin and is still usable.
    pub async fn clear(&self) {
        if let Some(active) = self.active.lock().await.take() {
            self.pool.put(active.key, active.sender);
        }
    }

    pub async fn send(
        &self,
        target: &Target,
        request: Request<ProxyBody>,
        opts: &SendOpts,
    ) -> std::result::Result<Response<Incoming>, ConnectFailure> {
        self.send_once(target, request, opts).await
    }

    async fn send_once(
        &self,
        target: &Target,
        request: Request<ProxyBody>,
        opts: &SendOpts,
    ) -> std::result::Result<Response<Incoming>, ConnectFailure> {
        let key: ConnectionKey = (target.tls, target.host.clone(), target.port);
        let mut active = self.active.lock().await;

        let reusable = active
            .as_ref()
            .is_some_and(|conn| conn.key == key && !conn.sender.is_closed());

        if !reusable {
            if let Some(previous) = active.take() {
                self.pool.put(previous.key, previous.sender);
            }
            let sender = if let Some(sender) = self.pool.take(&key) {
                sender
            } else {
                self.connect(target, opts).await?
            };
            *active = Some(Active {
                key: key.clone(),
                sender,
            });
        }

        let conn = active.as_mut().expect("connection was just established");
        conn.sender.ready().await.map_err(|error| {
            ConnectFailure::Failed(anyhow::anyhow!(
                "upstream {}:{} closed before the request: {error}",
                target.host,
                target.port
            ))
        })?;

        let response =
            tokio::time::timeout(opts.response_timeout, conn.sender.send_request(request))
                .await
                .map_err(|_| ConnectFailure::TimedOut)?
                .map_err(|error| {
                    ConnectFailure::Failed(anyhow::anyhow!(
                        "sending request to {}:{}: {error}",
                        target.host,
                        target.port
                    ))
                })?;

        drop(active);
        Ok(response)
    }

    async fn connect(
        &self,
        target: &Target,
        opts: &SendOpts,
    ) -> std::result::Result<SendRequest<ProxyBody>, ConnectFailure> {
        let tcp = opts
            .policy
            .connect(&target.host, target.port, opts.connect_timeout)
            .await?;

        if target.tls {
            let name = ServerName::try_from(target.host.clone()).map_err(|error| {
                ConnectFailure::Failed(anyhow::anyhow!(
                    "{} is not a valid TLS server name: {error}",
                    target.host
                ))
            })?;
            let stream = tokio::time::timeout(opts.handshake_timeout, self.tls.connect(name, tcp))
                .await
                .map_err(|_| ConnectFailure::TimedOut)?
                .map_err(|error| {
                    ConnectFailure::Failed(anyhow::anyhow!(
                        "TLS handshake with {}:{}: {error}",
                        target.host,
                        target.port
                    ))
                })?;
            handshake(TokioIo::new(stream))
                .await
                .map_err(ConnectFailure::Failed)
        } else {
            handshake(TokioIo::new(tcp))
                .await
                .map_err(ConnectFailure::Failed)
        }
    }
}

impl Drop for Upstream {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active.try_lock() {
            if let Some(conn) = active.take() {
                self.pool.put(conn.key, conn.sender);
            }
        }
    }
}

async fn handshake<I>(io: I) -> Result<SendRequest<ProxyBody>>
where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let (sender, connection) = hyper::client::conn::http1::Builder::new()
        .preserve_header_case(true)
        .title_case_headers(true)
        .handshake(io)
        .await
        .context("HTTP handshake with upstream")?;

    tokio::spawn(async move {
        if let Err(error) = connection.with_upgrades().await {
            tracing::debug!(%error, "upstream connection ended");
        }
    });

    Ok(sender)
}

/// A TLS client configuration that validates origin certificates against the
/// webpki root store. Interception must not weaken upstream verification.
pub fn tls_connector() -> TlsConnector {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[cfg(test)]
    for cert in test_roots() {
        let _ = roots.add(cert);
    }

    let mut config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];

    TlsConnector::from(Arc::new(config))
}

#[cfg(test)]
static TEST_ROOTS: std::sync::Mutex<Vec<rustls_pki_types::CertificateDer<'static>>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub fn add_test_root(cert: rustls_pki_types::CertificateDer<'static>) {
    TEST_ROOTS.lock().unwrap().push(cert);
}

#[cfg(test)]
fn test_roots() -> Vec<rustls_pki_types::CertificateDer<'static>> {
    TEST_ROOTS.lock().unwrap().clone()
}
