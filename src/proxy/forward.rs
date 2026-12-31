use std::sync::Arc;

use anyhow::{Context, Result};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::header::{HeaderValue, ACCEPT, ACCEPT_ENCODING, REFERER, UPGRADE};
use hyper::upgrade::OnUpgrade;
use hyper::{Request, Response, StatusCode, Uri};

use super::body::{empty_body, simple, ProxyBody};
use super::headers::{header_contains, header_str, sanitise_response, strip_hop_by_hop};
use super::target::{resolve_target, websocket_url};
use super::Session;
use crate::filter::{request_type_for, Decision};
use crate::stats::Source;

// ---------------------------------------------------------------- forwarding

pub(super) async fn forward(
    mut req: Request<Incoming>,
    session: Arc<Session>,
) -> Response<ProxyBody> {
    let state = session.proxy.state.clone();

    if super::headers::has_via_token(&req, &state.via_token) {
        return simple(
            StatusCode::LOOP_DETECTED,
            "bloxy refused a request that already passed through this instance",
        );
    }

    let Some(target) = resolve_target(&req, session.intercepted.as_ref()) else {
        return simple(
            StatusCode::BAD_REQUEST,
            "could not determine the request target",
        );
    };

    if state.domains().is_blocked(&target.host) {
        return super::blocked_by_domain(
            session.as_ref(),
            &session.client.ip().to_string(),
            &target.url,
        );
    }

    let is_websocket = header_contains(&req, UPGRADE, "websocket");
    let request_type = request_type_for(
        header_str(&req, "sec-fetch-dest").as_deref(),
        header_str(&req, ACCEPT.as_str()).as_deref(),
        is_websocket,
        req.uri().path(),
    );

    // Without a Referer the request is treated as first-party, which is the
    // conservative choice: `$third-party` rules will not fire on it.
    let source_url = header_str(&req, REFERER.as_str()).unwrap_or_else(|| target.url.clone());

    let config = state.config();
    let mut url = target.url.clone();

    if config.filtering.enabled {
        let match_url = if is_websocket {
            websocket_url(&target)
        } else {
            target.url.clone()
        };

        match state
            .filter()
            .check(&match_url, &source_url, request_type, req.method().as_str())
        {
            Decision::Block { rule } => {
                state.stats.record_blocked(
                    Source::Proxy,
                    &session.client.ip().to_string(),
                    &url,
                    &rule,
                );
                return simple(StatusCode::FORBIDDEN, "blocked by bloxy (filter list)");
            }
            Decision::Rewrite { url: rewritten } => {
                tracing::debug!(from = %url, to = %rewritten, "removeparam rewrote a URL");
                url = rewritten;
            }
            Decision::Allow => {}
        }
    }

    state.stats.record_allowed(Source::Proxy);

    // Cosmetic filtering needs a body it can decompress and splice.
    let wants_cosmetics = config.filtering.enabled
        && config.filtering.cosmetic_filtering
        && matches!(request_type, "document" | "sub_frame");

    let client_upgrade = if is_websocket {
        req.extensions_mut().remove::<OnUpgrade>()
    } else {
        None
    };

    let outbound = match build_outbound(req, &url, wants_cosmetics, is_websocket, &state.via_token)
    {
        Ok(outbound) => outbound,
        Err(error) => {
            tracing::debug!(%error, "could not build the upstream request");
            return simple(StatusCode::BAD_REQUEST, "malformed request");
        }
    };

    let timeout = config.limits.connect_timeout();
    let response = match session
        .upstream
        .send(
            target.tls,
            &target.host,
            target.port,
            outbound,
            &state.proxy_policy(),
            timeout,
        )
        .await
    {
        Ok(response) => response,
        Err(crate::net_guard::ConnectFailure::Refused) => {
            return super::blocked_by_policy(session.as_ref(), &url);
        }
        Err(error) => {
            tracing::debug!(url = %url, %error, "upstream request failed");
            return simple(StatusCode::BAD_GATEWAY, "bloxy could not reach the origin");
        }
    };

    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        return relay_upgrade(response, client_upgrade);
    }

    let max_buffered = config.limits.max_buffered_body_bytes;
    if wants_cosmetics && super::rewrite::is_rewritable_html(&response, max_buffered) {
        if let Some(payload) = state.filter().cosmetic_payload(&url) {
            match super::rewrite::inject(response, &payload, max_buffered).await {
                Ok(rewritten) => return sanitise_response(rewritten),
                Err(error) => {
                    tracing::debug!(%error, "cosmetic injection failed");
                    return simple(
                        StatusCode::BAD_GATEWAY,
                        "bloxy could not filter the response",
                    );
                }
            }
        }
    }

    sanitise_response(response.map(|body| body.boxed()))
}

/// Rebuilds the request for the origin: origin-form URI, hop-by-hop headers
/// removed, and `Accept-Encoding` narrowed when the body must be rewritten.
fn build_outbound(
    req: Request<Incoming>,
    url: &str,
    wants_cosmetics: bool,
    is_websocket: bool,
    via_token: &str,
) -> Result<Request<ProxyBody>> {
    let (mut parts, body) = req.into_parts();

    let parsed: Uri = url.parse().context("re-parsing the target URL")?;
    let path = parsed
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| String::from("/"));
    parts.uri = path.parse().context("building the origin-form URI")?;

    // Upgrade requests need Connection and Upgrade to survive the hop.
    strip_hop_by_hop(&mut parts.headers, is_websocket);
    super::headers::append_via(&mut parts.headers, via_token);

    if wants_cosmetics {
        // Pin the response to a coding the rewriter can undo, so an origin
        // cannot pick something exotic and push the page through unfiltered.
        parts.headers.insert(
            ACCEPT_ENCODING,
            HeaderValue::from_static(super::rewrite::ACCEPTED_ENCODINGS),
        );
    }

    Ok(Request::from_parts(parts, body.boxed()))
}

/// Wires a 101 response's upgraded stream to the client's, so WebSocket
/// traffic flows through the tunnel unchanged.
fn relay_upgrade(
    mut response: Response<Incoming>,
    client_upgrade: Option<OnUpgrade>,
) -> Response<ProxyBody> {
    let Some(client_upgrade) = client_upgrade else {
        return simple(
            StatusCode::BAD_GATEWAY,
            "origin switched protocols unexpectedly",
        );
    };
    let Some(origin_upgrade) = response.extensions_mut().remove::<OnUpgrade>() else {
        return simple(
            StatusCode::BAD_GATEWAY,
            "origin did not provide an upgradable stream",
        );
    };

    tokio::spawn(async move {
        match tokio::try_join!(client_upgrade, origin_upgrade) {
            Ok((client, origin)) => {
                let mut client = hyper_util::rt::TokioIo::new(client);
                let mut origin = hyper_util::rt::TokioIo::new(origin);
                if let Err(error) = tokio::io::copy_bidirectional(&mut client, &mut origin).await {
                    tracing::debug!(%error, "upgraded stream ended");
                }
            }
            Err(error) => tracing::debug!(%error, "protocol upgrade failed"),
        }
    });

    let (parts, _) = response.into_parts();
    Response::from_parts(parts, empty_body())
}
