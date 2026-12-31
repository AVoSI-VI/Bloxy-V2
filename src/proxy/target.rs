use hyper::body::Incoming;
use hyper::header::HOST;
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
        let port = authority.port_u16().unwrap_or(if tls { 443 } else { 80 });
        let host = authority.host().to_ascii_lowercase();
        return Some(Target {
            url: build_url(tls, &host, port, path),
            tls,
            host,
            port,
        });
    }

    // Origin-form with a Host header, as seen from transparently redirected
    // clients. Only plain HTTP can reach here.
    let host_header = req.headers().get(HOST)?.to_str().ok()?;
    let authority: hyper::http::uri::Authority = host_header.parse().ok()?;
    let host = authority.host().to_ascii_lowercase();
    let port = authority.port_u16().unwrap_or(80);
    Some(Target {
        url: build_url(false, &host, port, path),
        tls: false,
        host,
        port,
    })
}

pub(super) fn build_url(tls: bool, host: &str, port: u16, path: &str) -> String {
    let scheme = if tls { "https" } else { "http" };
    let default_port = if tls { 443 } else { 80 };
    if port == default_port {
        format!("{scheme}://{host}{path}")
    } else {
        format!("{scheme}://{host}:{port}{path}")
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

pub(super) fn host_matches_any(host: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        let pattern = pattern.trim().trim_start_matches('.').to_ascii_lowercase();
        !pattern.is_empty() && (host == pattern || host.ends_with(&format!(".{pattern}")))
    })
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
    fn bypass_patterns_cover_subdomains_only() {
        let patterns = vec!["example.com".to_string(), ".pinned.test".to_string()];
        assert!(host_matches_any("example.com", &patterns));
        assert!(host_matches_any("api.example.com", &patterns));
        assert!(host_matches_any("pinned.test", &patterns));
        assert!(!host_matches_any("notexample.com", &patterns));
        assert!(!host_matches_any("example.com.evil.test", &patterns));
    }

    #[test]
    fn empty_bypass_patterns_match_nothing() {
        assert!(!host_matches_any("example.com", &[String::new()]));
        assert!(!host_matches_any("example.com", &[]));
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
