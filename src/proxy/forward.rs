use std::sync::Arc;

use anyhow::{Context, Result};
use http_body_util::BodyExt;
use hyper::body::{Body, Incoming};
use hyper::header::{
    HeaderValue, ACCEPT, ACCEPT_ENCODING, HOST, IF_RANGE, RANGE, REFERER, UPGRADE,
};
use hyper::upgrade::OnUpgrade;
use hyper::{Method, Request, Response, StatusCode, Uri};

use super::body::{empty_body, simple, ProxyBody};
use super::headers::{header_contains, header_str, sanitise_response, strip_hop_by_hop};
use super::target::{host_header, resolve_target, websocket_url, Target};
use super::upstream::SendOpts;
use super::Session;
use crate::filter::{request_type_for, Decision};
use crate::net_guard::ConnectFailure;

// ---------------------------------------------------------------- forwarding

pub(super) async fn forward(
    mut req: Request<Incoming>,
    session: Arc<Session>,
) -> Response<ProxyBody> {
    let state = session.proxy.state.clone();

    if let Some(response) = super::via_loop(&req, session.as_ref()) {
        return response;
    }

    let Some(target) = resolve_target(&req, session.intercepted.as_ref()) else {
        return simple(
            StatusCode::BAD_REQUEST,
            "could not determine the request target",
        );
    };

    if state.domains().is_blocked(&target.host) {
        return super::blocked_by_domain(session.as_ref(), &target.url);
    }

    let is_websocket = header_contains(&req, UPGRADE, "websocket");
    let request_type = request_type_for(
        header_str(&req, "sec-fetch-dest").as_deref(),
        header_str(&req, ACCEPT.as_str()).as_deref(),
        is_websocket,
        req.uri().path(),
    );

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
                return super::refuse(
                    session.as_ref(),
                    &url,
                    &rule,
                    "blocked by bloxy (filter list)",
                );
            }
            Decision::Rewrite { url: rewritten } => {
                tracing::debug!(from = %url, to = %rewritten, "removeparam rewrote a URL");
                url = rewritten;
            }
            Decision::Allow => {}
        }
    }

    state.stats.record_allowed(crate::stats::Source::Proxy);

    let wants_cosmetics = config.filtering.enabled
        && config.filtering.cosmetic_filtering
        && req.method() == Method::GET
        && matches!(request_type, "document" | "sub_frame");

    let client_upgrade = if is_websocket {
        req.extensions_mut().remove::<OnUpgrade>()
    } else {
        None
    };

    let method = req.method().clone();
    let client_encoding = header_str(&req, ACCEPT_ENCODING.as_str());
    let pin_encodings = wants_cosmetics;
    let (outbound, bodiless) = match build_outbound(
        req,
        &url,
        &target,
        pin_encodings,
        is_websocket,
        &state.via_token,
    ) {
        Ok(built) => built,
        Err(error) => {
            tracing::debug!(%error, "could not build the upstream request");
            return simple(StatusCode::BAD_REQUEST, "malformed request");
        }
    };

    let opts = SendOpts {
        policy: state.proxy_policy(),
        connect_timeout: config.limits.connect_timeout(),
        handshake_timeout: config.limits.proxy_handshake_timeout(),
        response_timeout: config.limits.proxy_response_timeout(),
    };

    let retry_parts = bodiless.then(|| outbound.headers().clone());
    let retry_uri = outbound.uri().clone();
    let response = match session.upstream.send(&target, outbound, &opts).await {
        Ok(response) => response,
        Err(error) if bodiless && matches!(error, ConnectFailure::Failed(_)) => {
            session.upstream.clear().await;
            let mut retry = Request::new(super::body::empty_body());
            *retry.method_mut() = method.clone();
            *retry.uri_mut() = retry_uri;
            *retry.headers_mut() = retry_parts.expect("bodiless retry headers");
            match session.upstream.send(&target, retry, &opts).await {
                Ok(response) => response,
                Err(ConnectFailure::Refused) => {
                    return super::blocked_by_policy(session.as_ref(), &url);
                }
                Err(error) => {
                    tracing::debug!(url = %url, %error, "upstream request failed");
                    return super::origin_failure(error);
                }
            }
        }
        Err(ConnectFailure::Refused) => {
            return super::blocked_by_policy(session.as_ref(), &url);
        }
        Err(error) => {
            tracing::debug!(url = %url, %error, "upstream request failed");
            return super::origin_failure(error);
        }
    };

    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        return relay_upgrade(response, client_upgrade, config.limits.proxy_tunnel_idle());
    }

    let max_buffered = config.limits.max_buffered_body_bytes;
    if wants_cosmetics && super::rewrite::may_rewrite(&method, &response, max_buffered) {
        let permit = session
            .proxy
            .rewrites
            .clone()
            .acquire_owned()
            .await
            .expect("rewrite semaphore closed");
        match super::rewrite::inject(
            response,
            state.filter(),
            url.clone(),
            client_encoding.clone(),
            max_buffered,
        )
        .await
        {
            Ok(rewritten) => {
                drop(permit);
                return sanitise_response(rewritten);
            }
            Err(error) => {
                tracing::debug!(%error, "cosmetic injection failed");
                return simple(
                    StatusCode::BAD_GATEWAY,
                    "bloxy could not filter the response",
                );
            }
        }
    }

    if pin_encodings {
        match super::rewrite::decode_passthrough(response, client_encoding.as_deref(), max_buffered)
            .await
        {
            Ok(decoded) => return sanitise_response(decoded),
            Err(error) => {
                tracing::debug!(%error, "could not decode a pinned response");
                return simple(
                    StatusCode::BAD_GATEWAY,
                    "bloxy could not filter the response",
                );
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
    target: &Target,
    pin_encodings: bool,
    is_websocket: bool,
    via_token: &str,
) -> Result<(Request<ProxyBody>, bool)> {
    let (mut parts, body) = req.into_parts();
    let bodiless = body.is_end_stream();

    let parsed: Uri = url.parse().context("re-parsing the target URL")?;
    let path = parsed
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| String::from("/"));
    parts.uri = path.parse().context("building the origin-form URI")?;

    strip_hop_by_hop(&mut parts.headers, is_websocket);
    super::headers::append_via(&mut parts.headers, via_token);

    let host = host_header(&target.host, target.port, target.tls);
    parts.headers.insert(
        HOST,
        HeaderValue::from_str(&host).context("building the Host header")?,
    );

    if pin_encodings {
        parts.headers.remove(RANGE);
        parts.headers.remove(IF_RANGE);
        parts.headers.insert(
            ACCEPT_ENCODING,
            HeaderValue::from_static(super::rewrite::ACCEPTED_ENCODINGS),
        );
    }

    Ok((Request::from_parts(parts, body.boxed()), bodiless))
}

fn relay_upgrade(
    mut response: Response<Incoming>,
    client_upgrade: Option<OnUpgrade>,
    idle: std::time::Duration,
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
                let client = hyper_util::rt::TokioIo::new(client);
                let origin = hyper_util::rt::TokioIo::new(origin);
                if let Err(error) = super::connect::copy_idle(client, origin, idle).await {
                    tracing::debug!(%error, "upgraded stream ended");
                }
            }
            Err(error) => tracing::debug!(%error, "protocol upgrade failed"),
        }
    });

    let (parts, _) = response.into_parts();
    Response::from_parts(parts, empty_body())
}
