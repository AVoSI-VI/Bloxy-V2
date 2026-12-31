//! Response headers and the admin `Host` check.

use std::net::IpAddr;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::config::AdminConfig;
use crate::domains;
use crate::error::Error;
use crate::state::AppState;

const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

pub async fn apply(State(state): State<Arc<AppState>>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    if path.starts_with("/api/") && !host_allowed(&state.config().admin, request.headers()) {
        let mut response = Error::HostNotAllowed.into_response();
        add_headers(&mut response, &path);
        return response;
    }

    let mut response = next.run(request).await;
    add_headers(&mut response, &path);
    response
}

fn add_headers(response: &mut Response, path: &str) {
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if path.starts_with("/api/") {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
}

fn host_allowed(admin: &AdminConfig, headers: &HeaderMap) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(host_name)
    else {
        return false;
    };
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if admin
        .tls_hostname
        .as_deref()
        .is_some_and(|name| host_matches(name, host))
    {
        return true;
    }
    admin
        .allowed_hosts
        .iter()
        .any(|name| host_matches(name, host))
}

fn host_matches(allowed: &str, presented: &str) -> bool {
    if let Some(normalised) = domains::normalise(allowed) {
        presented.eq_ignore_ascii_case(&normalised)
    } else {
        allowed.eq_ignore_ascii_case(presented)
    }
}

/// Host name from a `Host` header, without the port. IPv6 literals keep no
/// brackets.
fn host_name(value: &str) -> Option<&str> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(rest) = value.strip_prefix('[') {
        let end = rest.find(']')?;
        return Some(&rest[..end]);
    }
    if let Some((name, port)) = value.rsplit_once(':') {
        if !name.contains(':') && port.chars().all(|c| c.is_ascii_digit()) {
            return Some(name);
        }
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_name_strips_ports_and_ipv6_brackets() {
        assert_eq!(host_name("127.0.0.1:8081"), Some("127.0.0.1"));
        assert_eq!(host_name("localhost"), Some("localhost"));
        assert_eq!(host_name("[::1]:8081"), Some("::1"));
        assert_eq!(host_name("[::1]"), Some("::1"));
        assert_eq!(host_name("admin.example:443"), Some("admin.example"));
    }
}
