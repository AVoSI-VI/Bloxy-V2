//! Relay a query to the configured upstreams.

use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{Context, Result};
use hickory_proto::op::Message;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UdpSocket;

use super::handle::{servfail, udp_answer_buffer};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Transport {
    Udp,
    Tcp,
}

/// Relays the original query bytes to each upstream in turn, returning the
/// first answer. Returns SERVFAIL if every upstream fails.
pub(super) async fn forward(
    state: &AppState,
    query: &[u8],
    request: &Message,
    transport: Transport,
) -> Option<Vec<u8>> {
    let config = state.config();
    let timeout = Duration::from_millis(config.dns.upstream_timeout_ms);
    let policy = state.dns_policy();

    for upstream in &config.dns.upstreams {
        if let Err(error) = policy.check_upstream(*upstream).await {
            tracing::debug!(%upstream, %error, "upstream DNS destination refused");
            continue;
        }

        let result = match transport {
            Transport::Udp => tokio::time::timeout(timeout, forward_once(*upstream, query)).await,
            Transport::Tcp => {
                tokio::time::timeout(timeout, forward_tcp(state, *upstream, query)).await
            }
        };

        match result {
            Ok(Ok(response)) => return Some(response),
            Ok(Err(error)) => {
                tracing::debug!(%upstream, %error, "upstream DNS query failed");
            }
            Err(_) => {
                tracing::debug!(%upstream, "upstream DNS query timed out");
            }
        }
    }

    tracing::warn!("all upstream DNS servers failed");
    servfail(request)
}

pub(super) async fn forward_once(upstream: SocketAddr, query: &[u8]) -> Result<Vec<u8>> {
    let bind: SocketAddr = if upstream.is_ipv4() {
        "0.0.0.0:0".parse().unwrap()
    } else {
        "[::]:0".parse().unwrap()
    };

    let socket = UdpSocket::bind(bind).await?;
    socket.connect(upstream).await?;
    socket.send(query).await?;

    let mut buffer = vec![0u8; udp_answer_buffer(query)];
    loop {
        let len = socket.recv(&mut buffer).await?;
        anyhow::ensure!(len >= 2, "upstream returned a runt DNS response");

        if buffer[..2] == query[..2] {
            buffer.truncate(len);
            return Ok(buffer);
        }
    }
}

async fn forward_tcp(state: &AppState, upstream: SocketAddr, query: &[u8]) -> Result<Vec<u8>> {
    let timeout = state.config().limits.connect_timeout();
    let mut stream = state
        .dns_policy()
        .connect(&upstream.ip().to_string(), upstream.port(), timeout)
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))?;

    let length = u16::try_from(query.len()).context("DNS query too large for TCP")?;
    stream.write_all(&length.to_be_bytes()).await?;
    stream.write_all(query).await?;
    stream.flush().await?;

    let mut prefix = [0u8; 2];
    stream.read_exact(&mut prefix).await?;
    let length = u16::from_be_bytes(prefix) as usize;
    let mut response = vec![0u8; length];
    stream.read_exact(&mut response).await?;
    anyhow::ensure!(response.len() >= 2, "upstream returned a runt DNS response");
    anyhow::ensure!(
        response[..2] == query[..2],
        "upstream TCP answer had the wrong transaction id"
    );
    Ok(response)
}
