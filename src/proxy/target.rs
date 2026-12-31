use std::borrow::Cow;

use hyper::body::Incoming;
use hyper::header::HOST;
use hyper::http::uri::Authority;
use hyper::Request;

#[derive(Debug, Clone)]
pub(super) struct Origin {
    pub(super) host: String,
    pub(super) port: u16,
}

/// Where a request is actually going, in the several forms needed downstream.
pub(super) struct Target {
    pub(super) tls: bool,
    pub(super) host: String,
    pub(super) port: u16,
    /// Absolute URL, used for filter matching and logging.
    pub(super) url: String,
}

/// Bare host: IPv6 without brackets, lowercased.
pub(super) fn bare_host(host: &str) -> String {
    crate::net_guard::strip_brackets(host).to_ascii_lowercase()
}

/// Host form for a URL or a `Host` header. IPv6 literals regain brackets.
pub(super) fn host_for_uri(host: &str) -> Cow<'_, str> {
    if host.contains(':') && !host.starts_with('[') {
        Cow::Owned(format!("[{host}]"))
    } else {
        Cow::Borrowed(host)
    }
}

pub(super) fn origin_from_authority(authority: &Authority, default_port: u16) -> Origin {
    Origin {
        host: bare_host(authority.host()),
        port: authority.port_u16().unwrap_or(default_port),
    }
}

pub(super) fn resolve_target(
    req: &Request<Incoming>,
    intercepted: Option<&Origin>,
) -> Option<Target> {
    let path = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");

    // Inside an intercepted tunnel the scheme and authority come from CONNECT,
    // not from the request line.
    if let Some(origin) = intercepted {
        return Some(Target {
            tls: true,
            host: origin.host.clone(),
            port: origin.port,
            url: build_url(true, &origin.host, origin.port, path),
        });
    }

    // Absolute-form, which is what a well-behaved client sends to a proxy.
    if let Some(authority) = req.uri().authority() {
        let tls = req.uri().scheme_str() == Some("https");
        let origin = origin_from_authority(authority, if tls { 443 } else { 80 });
        return Some(Target {
            url: build_url(tls, &origin.host, origin.port, path),
            tls,
            host: origin.host,
            port: origin.port,
        });
    }

    // Origin-form with a Host header, as seen from transparently redirected
    // clients. Only plain HTTP can reach here.
    let host_header = req.headers().get(HOST)?.to_str().ok()?;
    let authority: Authority = host_header.parse().ok()?;
    let origin = origin_from_authority(&authority, 80);
    Some(Target {
        url: build_url(false, &origin.host, origin.port, path),
        tls: false,
        host: origin.host,
        port: origin.port,
    })
}

pub(super) fn build_url(tls: bool, host: &str, port: u16, path: &str) -> String {
    let scheme = if tls { "https" } else { "http" };
    let default_port = if tls { 443 } else { 80 };
    let host = host_for_uri(host);
    if port == default_port {
        format!("{scheme}://{host}{path}")
    } else {
        format!("{scheme}://{host}:{port}{path}")
    }
}

/// `Host` header value for the target. Default ports are omitted.
pub(super) fn host_header(host: &str, port: u16, tls: bool) -> String {
    let host = host_for_uri(host);
    let default_port = if tls { 443 } else { 80 };
    if port == default_port {
        host.into_owned()
    } else {
        format!("{host}:{port}")
    }
}

/// Filter lists match WebSocket requests on `ws://` / `wss://` URLs.
pub(super) fn websocket_url(target: &Target) -> String {
    let http_url = &target.url;
    if target.tls {
        http_url.replacen("https://", "wss://", 1)
    } else {
        http_url.replacen("http://", "ws://", 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls_without_default_ports() {
        assert_eq!(
            build_url(true, "example.com", 443, "/a?b=1"),
            "https://example.com/a?b=1"
        );
        assert_eq!(
            build_url(false, "example.com", 80, "/"),
            "http://example.com/"
        );
        assert_eq!(
            build_url(true, "example.com", 8443, "/"),
            "https://example.com:8443/"
        );
    }

    #[test]
    fn ipv6_urls_and_host_headers_are_bracketed() {
        assert_eq!(build_url(false, "::1", 80, "/"), "http://[::1]/");
        assert_eq!(build_url(true, "::1", 8443, "/"), "https://[::1]:8443/");
        assert_eq!(host_header("::1", 80, false), "[::1]");
        assert_eq!(host_header("::1", 8080, false), "[::1]:8080");
        assert_eq!(bare_host("[::1]"), "::1");
    }

    #[test]
    fn authority_host_keeps_ipv6_brackets() {
        let authority: hyper::http::uri::Authority = "[::1]:443".parse().unwrap();
        assert_eq!(authority.host(), "[::1]");
        let literal: hyper::http::uri::Authority = "[2001:db8::1]".parse().unwrap();
        assert_eq!(literal.host(), "[2001:db8::1]");
    }

    #[test]
    fn websocket_urls_use_the_ws_scheme() {
        let target = Target {
            tls: true,
            host: "example.com".into(),
            port: 443,
            url: "https://example.com/socket".into(),
        };
        assert_eq!(websocket_url(&target), "wss://example.com/socket");
    }
}
