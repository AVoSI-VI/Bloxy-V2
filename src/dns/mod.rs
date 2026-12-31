//! A forwarding DNS server that blackholes blocked domains.
//!
//! Queries for blocked names are answered locally; everything else is relayed
//! to an upstream resolver on the same transport the client used.

mod forward;
mod handle;

use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::Semaphore;

use crate::state::AppState;

use forward::Transport;
use handle::handle_query;

/// The largest DNS message accepted over UDP. Beyond this, clients are
/// expected to retry over TCP.
const UDP_BUFFER: usize = crate::config::DNS_UDP_QUERY_BUFFER;

pub async fn serve(state: Arc<AppState>) -> Result<()> {
    let listen = state.config().dns.listen;

    let udp = UdpSocket::bind(listen)
        .await
        .with_context(|| format!("binding DNS UDP socket on {listen}"))?;
    let tcp = TcpListener::bind(listen)
        .await
        .with_context(|| format!("binding DNS TCP socket on {listen}"))?;

    serve_on(udp, tcp, state).await
}

pub async fn serve_on(udp: UdpSocket, tcp: TcpListener, state: Arc<AppState>) -> Result<()> {
    let listen = udp.local_addr().unwrap_or(state.config().dns.listen);
    tracing::info!(address = %listen, "DNS server listening");

    let udp_state = state.clone();
    let udp_task = tokio::spawn(async move { serve_udp(udp_state, udp).await });
    let tcp_task = tokio::spawn(async move { serve_tcp(state, tcp).await });

    tokio::select! {
        result = udp_task => result.context("DNS UDP task panicked")?,
        result = tcp_task => result.context("DNS TCP task panicked")?,
    }
}

async fn serve_udp(state: Arc<AppState>, socket: UdpSocket) -> Result<()> {
    let socket = Arc::new(socket);
    let inflight = Arc::new(Semaphore::new(state.config().limits.dns_max_inflight));
    let mut buffer = vec![0u8; UDP_BUFFER];

    loop {
        let (len, client) = match socket.recv_from(&mut buffer).await {
            Ok(result) => result,
            Err(error) => {
                tracing::warn!(%error, "DNS UDP receive failed");
                continue;
            }
        };

        let Ok(permit) = inflight.clone().try_acquire_owned() else {
            state.stats.record_dns_drop();
            tracing::debug!(%client, "dropping DNS query: in-flight limit reached");
            continue;
        };

        let query = buffer[..len].to_vec();
        let state = state.clone();
        let socket = socket.clone();

        tokio::spawn(async move {
            let _permit = permit;
            if let Some(response) = handle_query(&state, &query, client, Transport::Udp).await {
                if let Err(error) = socket.send_to(&response, client).await {
                    tracing::debug!(%client, %error, "DNS UDP reply failed");
                }
            }
        });
    }
}

async fn serve_tcp(state: Arc<AppState>, listener: TcpListener) -> Result<()> {
    let connections = Arc::new(Semaphore::new(
        state.config().limits.dns_tcp_max_connections,
    ));

    loop {
        let (stream, client) = match listener.accept().await {
            Ok(result) => result,
            Err(error) => {
                tracing::warn!(%error, "DNS TCP accept failed");
                continue;
            }
        };

        let Ok(permit) = connections.clone().try_acquire_owned() else {
            tracing::debug!(%client, "closing DNS TCP connection: connection limit reached");
            drop(stream);
            continue;
        };

        let state = state.clone();
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = handle_tcp_connection(&state, stream, client).await {
                tracing::debug!(%client, %error, "DNS TCP connection ended");
            }
        });
    }
}

async fn handle_tcp_connection(
    state: &AppState,
    mut stream: TcpStream,
    client: std::net::SocketAddr,
) -> Result<()> {
    let idle = state.config().limits.dns_tcp_idle();

    loop {
        let mut length = [0u8; 2];
        match tokio::time::timeout(idle, stream.read_exact(&mut length)).await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
            Ok(Err(error)) => return Err(error.into()),
            Err(_) => return Ok(()),
        }

        let length = u16::from_be_bytes(length) as usize;
        let mut query = vec![0u8; length];
        match tokio::time::timeout(idle, stream.read_exact(&mut query)).await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => return Err(error.into()),
            Err(_) => return Ok(()),
        }

        let Some(response) = handle_query(state, &query, client, Transport::Tcp).await else {
            return Ok(());
        };

        let response_length = u16::try_from(response.len())
            .context("DNS response too large for a TCP length prefix")?;
        stream.write_all(&response_length.to_be_bytes()).await?;
        stream.write_all(&response).await?;
        stream.flush().await?;
    }
}

#[cfg(test)]
mod tests;
