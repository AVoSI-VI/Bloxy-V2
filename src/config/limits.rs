//! Operational limits and compile-time constants.
//!
//! Runtime limits live in `config.json` under `limits` and are read at startup.
//! Values that are part of a contract stay as named constants here.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Same minimum the password-change API enforces.
pub const MIN_PASSWORD_CHARS: usize = 8;
/// Longest password accepted, in bytes.
pub const MAX_PASSWORD_BYTES: usize = 1024;

/// Largest admin JSON body accepted on auth routes.
pub const AUTH_BODY_LIMIT: usize = 16 * 1024;
/// How long a password check waits for a verification permit.
pub const ATTEMPT_PERMIT_WAIT_MS: u64 = 250;
/// Largest admin JSON body accepted on non-auth routes.
pub const API_BODY_LIMIT: usize = 2 * 1024 * 1024;

pub const COOKIE_NAME: &str = "bloxy_session";
pub const TOKEN_PREFIX: &str = "bloxy_";

/// How long minted leaf certificates stay valid.
pub const LEAF_VALIDITY_DAYS: i64 = 365;
/// How long the CA itself stays valid.
pub const CA_VALIDITY_DAYS: i64 = 3650;
/// Backdated slightly to tolerate clock skew between the proxy and clients.
pub const LEAF_BACKDATE_HOURS: i64 = 24;

pub const DEFAULT_EVENT_LIMIT: usize = 200;
pub const EVENT_TARGET_MAX: usize = 512;
pub const EVENT_REASON_MAX: usize = 256;

/// The largest DNS message accepted over UDP. Beyond this, clients retry over TCP.
pub const DNS_UDP_QUERY_BUFFER: usize = 4096;
/// Read buffer for the brotli decoder.
pub const BROTLI_BUFFER: usize = 32 * 1024;
/// Decode and splice leave the async worker above this many bytes.
pub const REWRITE_BLOCKING_THRESHOLD: usize = 64 * 1024;
/// Class and id names collected from one page.
pub const MAX_PAGE_NAMES: usize = 20_000;
/// Longest class or id name kept from a page, in bytes.
pub const MAX_NAME_BYTES: usize = 256;
/// Smallest rewritten body that is compressed again.
pub const RECOMPRESS_MIN_BYTES: usize = 1024;
/// Brotli quality used when recompressing a rewritten page.
pub const BROTLI_QUALITY: u32 = 4;
/// Gzip level used when recompressing a rewritten page.
pub const GZIP_LEVEL: u32 = 6;
/// Fewest entries a resource library may hold before it is treated as broken.
pub const MIN_RESOURCES: usize = 50;
/// Most `!#include` files followed for one root filter list, nested includes included.
pub const MAX_INCLUDES: usize = 32;
/// Default download URL of the published resource library.
pub const DEFAULT_RESOURCES_URL: &str =
    "https://github.com/AVoSI-VI/Bloxy-V2/releases/download/resources/resources.json";

pub const DEFAULT_LIST_FETCH_CONCURRENCY: usize = 6;
pub const DEFAULT_LIST_FETCH_TIMEOUT_SECS: u64 = 60;
pub const DEFAULT_LIST_MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const DEFAULT_MAX_EVENTS: usize = 2000;
pub const DEFAULT_SESSION_IDLE_SECS: u64 = 60 * 60 * 24;
pub const DEFAULT_MAX_SESSIONS: usize = 64;
pub const DEFAULT_LOGIN_FAILURE_DELAY_MS: u64 = 500;
pub const DEFAULT_LOCKOUT_FAILURES: u32 = 5;
pub const DEFAULT_LOCKOUT_WINDOW_SECS: u64 = 15 * 60;
pub const DEFAULT_LOCKOUT_MAX_TRACKED: usize = 4096;
pub const DEFAULT_MAX_PASSWORD_VERIFICATIONS: usize = 4;
pub const DEFAULT_ADMIN_MAX_CONNECTIONS: usize = 64;
pub const DEFAULT_ADMIN_HEADER_TIMEOUT_SECS: u64 = 10;
pub const DEFAULT_MAX_BUFFERED_BODY_BYTES: usize = 16 * 1024 * 1024;
pub const DEFAULT_CERT_CACHE_HOSTS: u64 = 4096;
pub const DEFAULT_CERT_CACHE_TTL_SECS: u64 = 60 * 60 * 24;
pub const DEFAULT_CONNECT_TIMEOUT_SECS: u64 = 10;
pub const DEFAULT_DNS_MAX_INFLIGHT: usize = 1024;
pub const DEFAULT_DNS_TCP_MAX_CONNECTIONS: usize = 256;
pub const DEFAULT_DNS_TCP_IDLE_SECS: u64 = 10;
pub const DEFAULT_PROXY_MAX_CONNECTIONS: usize = 1024;
pub const DEFAULT_PROXY_HEADER_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_PROXY_HANDSHAKE_TIMEOUT_SECS: u64 = 10;
pub const DEFAULT_PROXY_RESPONSE_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_PROXY_TUNNEL_IDLE_SECS: u64 = 1800;
pub const DEFAULT_MAX_CONCURRENT_REWRITES: usize = 8;
pub const DEFAULT_UPSTREAM_IDLE_SECS: u64 = 30;
pub const DEFAULT_UPSTREAM_IDLE_PER_ORIGIN: usize = 6;
pub const DEFAULT_UPSTREAM_IDLE_TOTAL: usize = 256;

/// Inclusive bounds checked by [`super::Config::validate`].
pub const LIST_FETCH_CONCURRENCY_MIN: usize = 1;
pub const LIST_FETCH_CONCURRENCY_MAX: usize = 32;
pub const LIST_FETCH_TIMEOUT_SECS_MIN: u64 = 1;
pub const LIST_FETCH_TIMEOUT_SECS_MAX: u64 = 600;
pub const LIST_MAX_BYTES_MIN: u64 = 1024;
pub const LIST_MAX_BYTES_MAX: u64 = 512 * 1024 * 1024;
pub const MAX_EVENTS_MIN: usize = 1;
pub const MAX_EVENTS_MAX: usize = 100_000;
pub const SESSION_IDLE_SECS_MIN: u64 = 60;
pub const SESSION_IDLE_SECS_MAX: u64 = 30 * 24 * 60 * 60;
pub const MAX_SESSIONS_MIN: usize = 1;
pub const MAX_SESSIONS_MAX: usize = 1024;
pub const LOGIN_FAILURE_DELAY_MS_MAX: u64 = 10_000;
pub const LOCKOUT_FAILURES_MIN: u32 = 1;
pub const LOCKOUT_FAILURES_MAX: u32 = 100;
pub const LOCKOUT_WINDOW_SECS_MIN: u64 = 1;
pub const LOCKOUT_WINDOW_SECS_MAX: u64 = 24 * 60 * 60;
pub const LOCKOUT_MAX_TRACKED_MIN: usize = 1;
pub const LOCKOUT_MAX_TRACKED_MAX: usize = 100_000;
pub const MAX_PASSWORD_VERIFICATIONS_MIN: usize = 1;
pub const MAX_PASSWORD_VERIFICATIONS_MAX: usize = 32;
pub const ADMIN_MAX_CONNECTIONS_MIN: usize = 1;
pub const ADMIN_MAX_CONNECTIONS_MAX: usize = 4096;
pub const ADMIN_HEADER_TIMEOUT_SECS_MIN: u64 = 1;
pub const ADMIN_HEADER_TIMEOUT_SECS_MAX: u64 = 120;
pub const MAX_BUFFERED_BODY_BYTES_MIN: usize = 64 * 1024;
pub const MAX_BUFFERED_BODY_BYTES_MAX: usize = 256 * 1024 * 1024;
pub const CERT_CACHE_HOSTS_MIN: u64 = 1;
pub const CERT_CACHE_HOSTS_MAX: u64 = 100_000;
pub const CERT_CACHE_TTL_SECS_MIN: u64 = 60;
pub const CERT_CACHE_TTL_SECS_MAX: u64 = 7 * 24 * 60 * 60;
pub const UPSTREAM_TIMEOUT_MS_MIN: u64 = 1;
pub const UPSTREAM_TIMEOUT_MS_MAX: u64 = 60_000;
pub const CONNECT_TIMEOUT_SECS_MIN: u64 = 1;
pub const CONNECT_TIMEOUT_SECS_MAX: u64 = 120;
pub const DNS_MAX_INFLIGHT_MIN: usize = 1;
pub const DNS_MAX_INFLIGHT_MAX: usize = 65_536;
pub const DNS_TCP_MAX_CONNECTIONS_MIN: usize = 1;
pub const DNS_TCP_MAX_CONNECTIONS_MAX: usize = 4096;
pub const DNS_TCP_IDLE_SECS_MIN: u64 = 1;
pub const DNS_TCP_IDLE_SECS_MAX: u64 = 300;
pub const PROXY_MAX_CONNECTIONS_MIN: usize = 1;
pub const PROXY_MAX_CONNECTIONS_MAX: usize = 65_536;
pub const PROXY_HEADER_TIMEOUT_SECS_MIN: u64 = 1;
pub const PROXY_HEADER_TIMEOUT_SECS_MAX: u64 = 120;
pub const PROXY_HANDSHAKE_TIMEOUT_SECS_MIN: u64 = 1;
pub const PROXY_HANDSHAKE_TIMEOUT_SECS_MAX: u64 = 120;
pub const PROXY_RESPONSE_TIMEOUT_SECS_MIN: u64 = 1;
pub const PROXY_RESPONSE_TIMEOUT_SECS_MAX: u64 = 600;
pub const PROXY_TUNNEL_IDLE_SECS_MIN: u64 = 1;
pub const PROXY_TUNNEL_IDLE_SECS_MAX: u64 = 86_400;
pub const MAX_CONCURRENT_REWRITES_MIN: usize = 1;
pub const MAX_CONCURRENT_REWRITES_MAX: usize = 64;
pub const UPSTREAM_IDLE_SECS_MIN: u64 = 1;
pub const UPSTREAM_IDLE_SECS_MAX: u64 = 300;
pub const UPSTREAM_IDLE_PER_ORIGIN_MIN: usize = 1;
pub const UPSTREAM_IDLE_PER_ORIGIN_MAX: usize = 64;
pub const UPSTREAM_IDLE_TOTAL_MIN: usize = 1;
pub const UPSTREAM_IDLE_TOTAL_MAX: usize = 4096;

/// Runtime tunables. Missing fields keep today's constants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LimitsConfig {
    pub list_fetch_concurrency: usize,
    pub list_fetch_timeout_secs: u64,
    pub list_max_bytes: u64,
    pub max_events: usize,
    pub session_idle_secs: u64,
    pub max_sessions: usize,
    pub login_failure_delay_ms: u64,
    pub lockout_failures: u32,
    pub lockout_window_secs: u64,
    pub lockout_max_tracked: usize,
    pub max_password_verifications: usize,
    pub admin_max_connections: usize,
    pub admin_header_timeout_secs: u64,
    pub max_buffered_body_bytes: usize,
    pub cert_cache_hosts: u64,
    pub cert_cache_ttl_secs: u64,
    pub connect_timeout_secs: u64,
    pub dns_max_inflight: usize,
    pub dns_tcp_max_connections: usize,
    pub dns_tcp_idle_secs: u64,
    pub proxy_max_connections: usize,
    pub proxy_header_timeout_secs: u64,
    pub proxy_handshake_timeout_secs: u64,
    pub proxy_response_timeout_secs: u64,
    pub proxy_tunnel_idle_secs: u64,
    pub max_concurrent_rewrites: usize,
    pub upstream_idle_secs: u64,
    pub upstream_idle_per_origin: usize,
    pub upstream_idle_total: usize,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        Self {
            list_fetch_concurrency: DEFAULT_LIST_FETCH_CONCURRENCY,
            list_fetch_timeout_secs: DEFAULT_LIST_FETCH_TIMEOUT_SECS,
            list_max_bytes: DEFAULT_LIST_MAX_BYTES,
            max_events: DEFAULT_MAX_EVENTS,
            session_idle_secs: DEFAULT_SESSION_IDLE_SECS,
            max_sessions: DEFAULT_MAX_SESSIONS,
            login_failure_delay_ms: DEFAULT_LOGIN_FAILURE_DELAY_MS,
            lockout_failures: DEFAULT_LOCKOUT_FAILURES,
            lockout_window_secs: DEFAULT_LOCKOUT_WINDOW_SECS,
            lockout_max_tracked: DEFAULT_LOCKOUT_MAX_TRACKED,
            max_password_verifications: DEFAULT_MAX_PASSWORD_VERIFICATIONS,
            admin_max_connections: DEFAULT_ADMIN_MAX_CONNECTIONS,
            admin_header_timeout_secs: DEFAULT_ADMIN_HEADER_TIMEOUT_SECS,
            max_buffered_body_bytes: DEFAULT_MAX_BUFFERED_BODY_BYTES,
            cert_cache_hosts: DEFAULT_CERT_CACHE_HOSTS,
            cert_cache_ttl_secs: DEFAULT_CERT_CACHE_TTL_SECS,
            connect_timeout_secs: DEFAULT_CONNECT_TIMEOUT_SECS,
            dns_max_inflight: DEFAULT_DNS_MAX_INFLIGHT,
            dns_tcp_max_connections: DEFAULT_DNS_TCP_MAX_CONNECTIONS,
            dns_tcp_idle_secs: DEFAULT_DNS_TCP_IDLE_SECS,
            proxy_max_connections: DEFAULT_PROXY_MAX_CONNECTIONS,
            proxy_header_timeout_secs: DEFAULT_PROXY_HEADER_TIMEOUT_SECS,
            proxy_handshake_timeout_secs: DEFAULT_PROXY_HANDSHAKE_TIMEOUT_SECS,
            proxy_response_timeout_secs: DEFAULT_PROXY_RESPONSE_TIMEOUT_SECS,
            proxy_tunnel_idle_secs: DEFAULT_PROXY_TUNNEL_IDLE_SECS,
            max_concurrent_rewrites: DEFAULT_MAX_CONCURRENT_REWRITES,
            upstream_idle_secs: DEFAULT_UPSTREAM_IDLE_SECS,
            upstream_idle_per_origin: DEFAULT_UPSTREAM_IDLE_PER_ORIGIN,
            upstream_idle_total: DEFAULT_UPSTREAM_IDLE_TOTAL,
        }
    }
}

impl LimitsConfig {
    pub fn list_fetch_timeout(&self) -> Duration {
        Duration::from_secs(self.list_fetch_timeout_secs)
    }

    pub fn session_idle(&self) -> Duration {
        Duration::from_secs(self.session_idle_secs)
    }

    pub fn login_failure_delay(&self) -> Duration {
        Duration::from_millis(self.login_failure_delay_ms)
    }

    pub fn lockout_window(&self) -> Duration {
        Duration::from_secs(self.lockout_window_secs)
    }

    pub fn admin_header_timeout(&self) -> Duration {
        Duration::from_secs(self.admin_header_timeout_secs)
    }

    pub fn cert_cache_ttl(&self) -> Duration {
        Duration::from_secs(self.cert_cache_ttl_secs)
    }

    pub fn connect_timeout(&self) -> Duration {
        Duration::from_secs(self.connect_timeout_secs)
    }

    pub fn dns_tcp_idle(&self) -> Duration {
        Duration::from_secs(self.dns_tcp_idle_secs)
    }

    pub fn proxy_header_timeout(&self) -> Duration {
        Duration::from_secs(self.proxy_header_timeout_secs)
    }

    pub fn proxy_handshake_timeout(&self) -> Duration {
        Duration::from_secs(self.proxy_handshake_timeout_secs)
    }

    pub fn proxy_response_timeout(&self) -> Duration {
        Duration::from_secs(self.proxy_response_timeout_secs)
    }

    pub fn proxy_tunnel_idle(&self) -> Duration {
        Duration::from_secs(self.proxy_tunnel_idle_secs)
    }

    pub fn upstream_idle(&self) -> Duration {
        Duration::from_secs(self.upstream_idle_secs)
    }
}
