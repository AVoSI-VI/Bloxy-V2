//! Bounds checks for `LimitsConfig`.

use anyhow::{bail, Result};

use super::limits::*;

impl LimitsConfig {
    pub(super) fn validate(&self) -> Result<()> {
        bound_usize(
            "limits.list_fetch_concurrency",
            self.list_fetch_concurrency,
            LIST_FETCH_CONCURRENCY_MIN,
            LIST_FETCH_CONCURRENCY_MAX,
        )?;
        bound_u64(
            "limits.list_fetch_timeout_secs",
            self.list_fetch_timeout_secs,
            LIST_FETCH_TIMEOUT_SECS_MIN,
            LIST_FETCH_TIMEOUT_SECS_MAX,
        )?;
        bound_u64(
            "limits.list_max_bytes",
            self.list_max_bytes,
            LIST_MAX_BYTES_MIN,
            LIST_MAX_BYTES_MAX,
        )?;
        bound_usize(
            "limits.max_events",
            self.max_events,
            MAX_EVENTS_MIN,
            MAX_EVENTS_MAX,
        )?;
        bound_u64(
            "limits.session_idle_secs",
            self.session_idle_secs,
            SESSION_IDLE_SECS_MIN,
            SESSION_IDLE_SECS_MAX,
        )?;
        bound_usize(
            "limits.max_sessions",
            self.max_sessions,
            MAX_SESSIONS_MIN,
            MAX_SESSIONS_MAX,
        )?;
        if self.login_failure_delay_ms > LOGIN_FAILURE_DELAY_MS_MAX {
            bail!("limits.login_failure_delay_ms must be at most {LOGIN_FAILURE_DELAY_MS_MAX}");
        }
        if !(LOCKOUT_FAILURES_MIN..=LOCKOUT_FAILURES_MAX).contains(&self.lockout_failures) {
            bail!(
                "limits.lockout_failures must be between {LOCKOUT_FAILURES_MIN} and {LOCKOUT_FAILURES_MAX}"
            );
        }
        bound_u64(
            "limits.lockout_window_secs",
            self.lockout_window_secs,
            LOCKOUT_WINDOW_SECS_MIN,
            LOCKOUT_WINDOW_SECS_MAX,
        )?;
        bound_usize(
            "limits.lockout_max_tracked",
            self.lockout_max_tracked,
            LOCKOUT_MAX_TRACKED_MIN,
            LOCKOUT_MAX_TRACKED_MAX,
        )?;
        bound_usize(
            "limits.max_password_verifications",
            self.max_password_verifications,
            MAX_PASSWORD_VERIFICATIONS_MIN,
            MAX_PASSWORD_VERIFICATIONS_MAX,
        )?;
        bound_usize(
            "limits.admin_max_connections",
            self.admin_max_connections,
            ADMIN_MAX_CONNECTIONS_MIN,
            ADMIN_MAX_CONNECTIONS_MAX,
        )?;
        bound_u64(
            "limits.admin_header_timeout_secs",
            self.admin_header_timeout_secs,
            ADMIN_HEADER_TIMEOUT_SECS_MIN,
            ADMIN_HEADER_TIMEOUT_SECS_MAX,
        )?;
        bound_usize(
            "limits.max_buffered_body_bytes",
            self.max_buffered_body_bytes,
            MAX_BUFFERED_BODY_BYTES_MIN,
            MAX_BUFFERED_BODY_BYTES_MAX,
        )?;
        bound_u64(
            "limits.cert_cache_hosts",
            self.cert_cache_hosts,
            CERT_CACHE_HOSTS_MIN,
            CERT_CACHE_HOSTS_MAX,
        )?;
        bound_u64(
            "limits.cert_cache_ttl_secs",
            self.cert_cache_ttl_secs,
            CERT_CACHE_TTL_SECS_MIN,
            CERT_CACHE_TTL_SECS_MAX,
        )?;
        bound_u64(
            "limits.connect_timeout_secs",
            self.connect_timeout_secs,
            CONNECT_TIMEOUT_SECS_MIN,
            CONNECT_TIMEOUT_SECS_MAX,
        )?;
        bound_usize(
            "limits.dns_max_inflight",
            self.dns_max_inflight,
            DNS_MAX_INFLIGHT_MIN,
            DNS_MAX_INFLIGHT_MAX,
        )?;
        bound_usize(
            "limits.dns_tcp_max_connections",
            self.dns_tcp_max_connections,
            DNS_TCP_MAX_CONNECTIONS_MIN,
            DNS_TCP_MAX_CONNECTIONS_MAX,
        )?;
        bound_u64(
            "limits.dns_tcp_idle_secs",
            self.dns_tcp_idle_secs,
            DNS_TCP_IDLE_SECS_MIN,
            DNS_TCP_IDLE_SECS_MAX,
        )?;
        bound_usize(
            "limits.proxy_max_connections",
            self.proxy_max_connections,
            PROXY_MAX_CONNECTIONS_MIN,
            PROXY_MAX_CONNECTIONS_MAX,
        )?;
        bound_u64(
            "limits.proxy_header_timeout_secs",
            self.proxy_header_timeout_secs,
            PROXY_HEADER_TIMEOUT_SECS_MIN,
            PROXY_HEADER_TIMEOUT_SECS_MAX,
        )?;
        bound_u64(
            "limits.proxy_handshake_timeout_secs",
            self.proxy_handshake_timeout_secs,
            PROXY_HANDSHAKE_TIMEOUT_SECS_MIN,
            PROXY_HANDSHAKE_TIMEOUT_SECS_MAX,
        )?;
        bound_u64(
            "limits.proxy_response_timeout_secs",
            self.proxy_response_timeout_secs,
            PROXY_RESPONSE_TIMEOUT_SECS_MIN,
            PROXY_RESPONSE_TIMEOUT_SECS_MAX,
        )?;
        bound_u64(
            "limits.proxy_tunnel_idle_secs",
            self.proxy_tunnel_idle_secs,
            PROXY_TUNNEL_IDLE_SECS_MIN,
            PROXY_TUNNEL_IDLE_SECS_MAX,
        )?;
        bound_usize(
            "limits.max_concurrent_rewrites",
            self.max_concurrent_rewrites,
            MAX_CONCURRENT_REWRITES_MIN,
            MAX_CONCURRENT_REWRITES_MAX,
        )?;
        bound_u64(
            "limits.upstream_idle_secs",
            self.upstream_idle_secs,
            UPSTREAM_IDLE_SECS_MIN,
            UPSTREAM_IDLE_SECS_MAX,
        )?;
        bound_usize(
            "limits.upstream_idle_per_origin",
            self.upstream_idle_per_origin,
            UPSTREAM_IDLE_PER_ORIGIN_MIN,
            UPSTREAM_IDLE_PER_ORIGIN_MAX,
        )?;
        bound_usize(
            "limits.upstream_idle_total",
            self.upstream_idle_total,
            UPSTREAM_IDLE_TOTAL_MIN,
            UPSTREAM_IDLE_TOTAL_MAX,
        )?;
        Ok(())
    }
}

fn bound_usize(key: &str, value: usize, min: usize, max: usize) -> Result<()> {
    if !(min..=max).contains(&value) {
        bail!("{key} must be between {min} and {max}");
    }
    Ok(())
}

fn bound_u64(key: &str, value: u64, min: u64, max: u64) -> Result<()> {
    if !(min..=max).contains(&value) {
        bail!("{key} must be between {min} and {max}");
    }
    Ok(())
}
