use std::sync::Arc;

use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::header::{ACCEPT, ACCEPT_ENCODING, ORIGIN, REFERER, UPGRADE};
use hyper::upgrade::OnUpgrade;
use hyper::{Method, Request, Response, StatusCode};

use super::body::{simple, ProxyBody};
use super::headers::{append_csp, header_contains, header_str, sanitise_response};
use super::outbound::{build_outbound, relay_upgrade};
use super::target::{resolve_target, websocket_url};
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
    let origin = header_str(&req, ORIGIN.as_str());
    let method_is_head = req.method() == Method::HEAD;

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
                return super::blocked_by_filter(session.as_ref(), &url, &rule);
            }
            redirect @ Decision::Redirect { .. } => {
                return super::serve_redirect(
                    session.as_ref(),
                    &url,
                    redirect,
                    origin.as_deref(),
                    method_is_head,
                );
            }
            Decision::Rewrite { url: rewritten } => {
                tracing::debug!(from = %url, to = %rewritten, "removeparam rewrote a URL");
                url = rewritten;
            }
            Decision::Allow => {}
        }
    }

    let added_csp = if config.filtering.enabled {
        state
            .filter()
            .csp_directives(&url, &source_url, request_type, req.method().as_str())
    } else {
        None
    };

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

    let mut response = response;
    if let Some(directives) = added_csp.as_deref() {
        append_csp(&mut response, directives);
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
