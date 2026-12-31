use hyper::header::{HeaderValue, ALT_SVC, CONNECTION, CONTENT_SECURITY_POLICY};
use hyper::{Request, Response};

use super::body::ProxyBody;

/// Headers that apply to a single hop and must not be forwarded.
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "proxy-connection",
    "keep-alive",
    "transfer-encoding",
    "te",
    "trailer",
    "upgrade",
    "proxy-authenticate",
    "proxy-authorization",
];

/// Cleans up an origin response before it is handed back to the client.
///
/// As well as the per-hop headers, this drops `Alt-Svc`. That header is how an
/// origin advertises an HTTP/3 endpoint, and a client that took the offer would
/// reach the origin over QUIC on UDP/443 — a path this proxy cannot see, let
/// alone filter. A response that arrived through the proxy should not carry
/// directions for going around it.
pub(super) fn sanitise_response(mut response: Response<ProxyBody>) -> Response<ProxyBody> {
    strip_hop_by_hop(response.headers_mut(), false);
    response.headers_mut().remove(ALT_SVC);
    response
}

/// Removes headers that apply only to the current hop, including any named by
/// the `Connection` header itself. `keep_upgrade` preserves the handshake
/// headers for protocol upgrades, which must be forwarded.
pub(super) fn strip_hop_by_hop(headers: &mut hyper::HeaderMap, keep_upgrade: bool) {
    let tokens = connection_tokens(headers);

    let doomed: Vec<hyper::header::HeaderName> = headers
        .keys()
        .filter(|name| {
            let lower = name.as_str().to_ascii_lowercase();
            if keep_upgrade && (lower == "connection" || lower == "upgrade") {
                return false;
            }
            HOP_BY_HOP.contains(&lower.as_str()) || tokens.contains(&lower)
        })
        .cloned()
        .collect();

    for name in doomed {
        headers.remove(&name);
    }
}

/// Header names listed in `Connection:`, which are hop-by-hop by definition.
fn connection_tokens(headers: &hyper::HeaderMap) -> Vec<String> {
    headers
        .get(CONNECTION)
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            value
                .split(',')
                .map(|token| token.trim().to_ascii_lowercase())
                .filter(|token| !token.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn header_str<T>(req: &Request<T>, name: &str) -> Option<String> {
    req.headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

pub(super) fn header_contains<T>(
    req: &Request<T>,
    name: hyper::header::HeaderName,
    needle: &str,
) -> bool {
    req.headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().contains(needle))
}

/// True when any `Via` header already carries this instance's token.
pub(super) fn has_via_token<T>(req: &Request<T>, token: &str) -> bool {
    req.headers()
        .get_all(hyper::header::VIA)
        .iter()
        .any(|value| {
            value
                .to_str()
                .map(|text| text.split(',').any(|part| part.contains(token)))
                .unwrap_or(false)
        })
}

/// Adds `$csp` directives as one more policy header. Invalid values are dropped.
pub(super) fn append_csp<B>(response: &mut Response<B>, directives: &str) {
    if let Ok(value) = HeaderValue::from_str(directives) {
        response
            .headers_mut()
            .append(CONTENT_SECURITY_POLICY, value);
    }
}

/// Appends this instance's `Via` token, leaving any existing `Via` values.
pub(super) fn append_via(headers: &mut hyper::HeaderMap, token: &str) {
    let value = format!("1.1 {token}");
    if let Ok(parsed) = hyper::header::HeaderValue::from_str(&value) {
        headers.append(hyper::header::VIA, parsed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proxy::body::empty_body;
    use hyper::header::HeaderValue;

    #[test]
    fn connection_tokens_are_parsed() {
        let mut headers = hyper::HeaderMap::new();
        headers.insert(CONNECTION, HeaderValue::from_static("keep-alive, X-Custom"));
        let tokens = connection_tokens(&headers);
        assert_eq!(tokens, vec!["keep-alive", "x-custom"]);
    }

    #[test]
    fn responses_cannot_advertise_a_route_around_the_proxy() {
        let mut response = Response::new(empty_body());
        response.headers_mut().insert(
            ALT_SVC,
            HeaderValue::from_static("h3=\":443\"; ma=86400, h3-29=\":443\""),
        );
        response
            .headers_mut()
            .insert(CONNECTION, HeaderValue::from_static("keep-alive"));
        response.headers_mut().insert(
            hyper::header::CONTENT_TYPE,
            HeaderValue::from_static("text/html"),
        );

        let sanitised = sanitise_response(response);

        assert!(!sanitised.headers().contains_key(ALT_SVC));
        assert!(!sanitised.headers().contains_key(CONNECTION));
        // Unrelated headers must survive the cleanup.
        assert_eq!(
            sanitised
                .headers()
                .get(hyper::header::CONTENT_TYPE)
                .unwrap(),
            "text/html"
        );
    }
}
