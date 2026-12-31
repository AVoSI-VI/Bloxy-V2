//! Destination policy for outbound connections.
//!
//! Every proxy dial and every list lookup classifies the address that will
//! actually be connected to, then connects to that address so a second DNS
//! answer cannot differ from the one that was checked.

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use parking_lot::RwLock;
use tokio::net::{TcpStream, UdpSocket};

/// Address classes the destination policy distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddrClass {
    Public,
    Private,
    Loopback,
    Unspecified,
    LinkLocal,
    Multicast,
    Broadcast,
}

/// Live destination policy. `block_private` is updated when the config is saved.
pub struct NetPolicy {
    block_private: AtomicBool,
    allow_loopback: AtomicBool,
    listener_ports: RwLock<Vec<u16>>,
    resolver: Arc<dyn HostResolver>,
}

/// Resolves a host name to addresses. Tests inject a map.
pub trait HostResolver: Send + Sync {
    fn resolve<'a>(
        &'a self,
        host: &'a str,
        port: u16,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SocketAddr>>> + Send + 'a>>;
}

struct SystemResolver;

impl HostResolver for SystemResolver {
    fn resolve<'a>(
        &'a self,
        host: &'a str,
        port: u16,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SocketAddr>>> + Send + 'a>> {
        Box::pin(async move {
            let addrs = tokio::net::lookup_host((host, port))
                .await
                .with_context(|| format!("resolving {host}"))?
                .collect();
            Ok(addrs)
        })
    }
}

/// Why a connect failed. Policy refusals become HTTP 403; timeouts become 504;
/// the rest become 502.
#[derive(Debug)]
pub enum ConnectFailure {
    Refused,
    TimedOut,
    Failed(anyhow::Error),
}

impl std::fmt::Display for ConnectFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused => write!(f, "destination policy"),
            Self::TimedOut => write!(f, "connect timed out"),
            Self::Failed(error) => write!(f, "{error}"),
        }
    }
}

impl NetPolicy {
    pub fn new(block_private: bool, listener_ports: Vec<u16>) -> Arc<Self> {
        Self::with_resolver(
            block_private,
            false,
            listener_ports,
            Arc::new(SystemResolver),
        )
    }

    pub fn with_resolver(
        block_private: bool,
        allow_loopback: bool,
        listener_ports: Vec<u16>,
        resolver: Arc<dyn HostResolver>,
    ) -> Arc<Self> {
        Arc::new(Self {
            block_private: AtomicBool::new(block_private),
            allow_loopback: AtomicBool::new(allow_loopback),
            listener_ports: RwLock::new(listener_ports),
            resolver,
        })
    }

    /// DNS upstreams may be a local resolver, so loopback is allowed. Own
    /// listeners, unspecified, link-local, multicast and broadcast stay refused.
    pub fn for_dns(listener_ports: Vec<u16>) -> Arc<Self> {
        Self::with_resolver(false, true, listener_ports, Arc::new(SystemResolver))
    }

    #[cfg(test)]
    pub fn allowing_loopback(listener_ports: Vec<u16>) -> Arc<Self> {
        Self::with_resolver(false, true, listener_ports, Arc::new(SystemResolver))
    }

    #[cfg(test)]
    pub fn with_map(
        block_private: bool,
        allow_loopback: bool,
        listener_ports: Vec<u16>,
        map: std::collections::HashMap<String, Vec<IpAddr>>,
    ) -> Arc<Self> {
        Self::with_resolver(
            block_private,
            allow_loopback,
            listener_ports,
            Arc::new(MapResolver(map)),
        )
    }

    pub fn set_block_private(&self, block: bool) {
        self.block_private.store(block, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub fn set_allow_loopback(&self, allow: bool) {
        self.allow_loopback.store(allow, Ordering::Relaxed);
    }

    pub fn set_listener_ports(&self, ports: Vec<u16>) {
        *self.listener_ports.write() = ports;
    }

    pub fn allows(&self, ip: IpAddr) -> bool {
        allows_class(
            classify(ip),
            self.allow_loopback.load(Ordering::Relaxed),
            self.block_private.load(Ordering::Relaxed),
        )
    }

    /// Resolve, refuse by class, connect to the first allowed address, then
    /// refuse a connection to this host on one of bloxy's ports.
    pub async fn connect(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> std::result::Result<TcpStream, ConnectFailure> {
        let addr = self
            .first_allowed(host, port)
            .await
            .map_err(|error| match error {
                LookupError::Refused => ConnectFailure::Refused,
                LookupError::Failed(error) => ConnectFailure::Failed(error),
            })?;

        let stream = tokio::time::timeout(timeout, TcpStream::connect(addr))
            .await
            .map_err(|_| ConnectFailure::TimedOut)?
            .map_err(|error| {
                ConnectFailure::Failed(anyhow!("connecting to {host}:{port}: {error}"))
            })?;
        stream.set_nodelay(true).ok();

        if self.is_self_connection(&stream, port) {
            return Err(ConnectFailure::Refused);
        }
        Ok(stream)
    }

    /// Same class check for a DNS upstream that is already an address.
    pub async fn check_upstream(&self, upstream: SocketAddr) -> Result<()> {
        if !self.allows(upstream.ip()) {
            bail!("destination policy");
        }
        if self.listener_ports.read().contains(&upstream.port()) && is_local_ip(upstream.ip()).await
        {
            bail!("destination policy");
        }
        Ok(())
    }

    pub async fn first_allowed(
        &self,
        host: &str,
        port: u16,
    ) -> std::result::Result<SocketAddr, LookupError> {
        let host = strip_brackets(host);
        let addrs = if let Ok(ip) = host.parse::<IpAddr>() {
            vec![SocketAddr::new(ip, port)]
        } else {
            self.resolver
                .resolve(host, port)
                .await
                .map_err(LookupError::Failed)?
        };

        if addrs.is_empty() {
            return Err(LookupError::Failed(anyhow!(
                "{host} resolved to no addresses"
            )));
        }

        addrs
            .into_iter()
            .find(|addr| self.allows(addr.ip()))
            .ok_or(LookupError::Refused)
    }

    fn is_self_connection(&self, stream: &TcpStream, port: u16) -> bool {
        if !self.listener_ports.read().contains(&port) {
            return false;
        }
        match (stream.local_addr(), stream.peer_addr()) {
            (Ok(local), Ok(peer)) => local.ip() == peer.ip(),
            _ => false,
        }
    }
}

#[derive(Debug)]
pub enum LookupError {
    Refused,
    Failed(anyhow::Error),
}

/// Classifies `ip`. An IPv4-mapped IPv6 address is classified as its IPv4 address.
pub fn classify(ip: IpAddr) -> AddrClass {
    let ip = match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        other => other,
    };

    match ip {
        IpAddr::V4(v4) => classify_v4(v4),
        IpAddr::V6(v6) => classify_v6(v6),
    }
}

fn classify_v4(ip: Ipv4Addr) -> AddrClass {
    if ip.is_loopback() {
        AddrClass::Loopback
    } else if ip.is_unspecified() {
        AddrClass::Unspecified
    } else if ip.is_link_local() {
        AddrClass::LinkLocal
    } else if ip.is_multicast() {
        AddrClass::Multicast
    } else if ip.is_broadcast() {
        AddrClass::Broadcast
    } else if ip.is_private() || is_cgnat(ip) {
        AddrClass::Private
    } else {
        AddrClass::Public
    }
}

fn classify_v6(ip: Ipv6Addr) -> AddrClass {
    if ip.is_loopback() {
        AddrClass::Loopback
    } else if ip.is_unspecified() {
        AddrClass::Unspecified
    } else if ip.is_unicast_link_local() {
        AddrClass::LinkLocal
    } else if ip.is_multicast() {
        AddrClass::Multicast
    } else if is_unique_local(ip) {
        AddrClass::Private
    } else {
        AddrClass::Public
    }
}

fn is_cgnat(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 100 && (ip.octets()[1] & 0xc0) == 64
}

fn is_unique_local(ip: Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xfe00) == 0xfc00
}

fn allows_class(class: AddrClass, allow_loopback: bool, block_private: bool) -> bool {
    match class {
        AddrClass::Public => true,
        AddrClass::Private => !block_private,
        AddrClass::Loopback => allow_loopback,
        AddrClass::Unspecified
        | AddrClass::LinkLocal
        | AddrClass::Multicast
        | AddrClass::Broadcast => false,
    }
}

pub fn strip_brackets(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host)
}

pub fn listener_ports(config: &crate::config::Config) -> Vec<u16> {
    let mut ports = vec![config.admin.listen.port()];
    if config.proxy.enabled {
        ports.push(config.proxy.listen.port());
    }
    if config.dns.enabled {
        ports.push(config.dns.listen.port());
    }
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// True when a UDP or TCP socket bound for `ip` would stay on this machine.
async fn is_local_ip(ip: IpAddr) -> bool {
    if ip.is_loopback() {
        return true;
    }
    let bind: SocketAddr = if ip.is_ipv4() {
        "0.0.0.0:0".parse().unwrap()
    } else {
        "[::]:0".parse().unwrap()
    };
    let Ok(socket) = UdpSocket::bind(bind).await else {
        return false;
    };
    if socket.connect(SocketAddr::new(ip, 9)).await.is_err() {
        return false;
    }
    socket
        .local_addr()
        .map(|local| local.ip() == ip)
        .unwrap_or(false)
}

#[cfg(test)]
struct MapResolver(std::collections::HashMap<String, Vec<IpAddr>>);

#[cfg(test)]
impl HostResolver for MapResolver {
    fn resolve<'a>(
        &'a self,
        host: &'a str,
        port: u16,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SocketAddr>>> + Send + 'a>> {
        let addrs = self
            .0
            .get(host)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|ip| SocketAddr::new(ip, port))
            .collect();
        Box::pin(async move { Ok(addrs) })
    }
}

/// A resolver reqwest can use. IP-literal URLs skip this hook, so callers
/// still classify those hosts themselves.
pub struct PolicyResolver {
    policy: Arc<NetPolicy>,
}

impl PolicyResolver {
    pub fn new(policy: Arc<NetPolicy>) -> Self {
        Self { policy }
    }
}

impl reqwest::dns::Resolve for PolicyResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let policy = self.policy.clone();
        let host = name.as_str().to_string();
        Box::pin(async move {
            let host = strip_brackets(&host);
            let addrs = if let Ok(ip) = host.parse::<IpAddr>() {
                vec![SocketAddr::new(ip, 0)]
            } else {
                policy.resolver.resolve(host, 0).await.map_err(
                    |error| -> Box<dyn std::error::Error + Send + Sync> {
                        error.to_string().into()
                    },
                )?
            };
            let allowed: Vec<SocketAddr> = addrs
                .into_iter()
                .filter(|addr| policy.allows(addr.ip()))
                .collect();
            if allowed.is_empty() {
                return Err("destination policy".into());
            }
            let iter: reqwest::dns::Addrs = Box::new(allowed.into_iter());
            Ok(iter)
        })
    }
}

/// Classifies an HTTP(S) URL host when it is an IP literal. Names are left
/// to the resolver.
pub fn check_url_literal(policy: &NetPolicy, url: &url::Url) -> Result<()> {
    if url.scheme() != "http" && url.scheme() != "https" {
        bail!("destination policy");
    }
    let Some(host) = url.host_str() else {
        bail!("destination policy");
    };
    if let Ok(ip) = strip_brackets(host).parse::<IpAddr>() {
        if !policy.allows(ip) {
            bail!("destination policy");
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "net_guard_tests.rs"]
mod tests;
