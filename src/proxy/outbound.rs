use anyhow::{Context, Result};
use http_body_util::BodyExt;
use hyper::body::{Body, Incoming};
use hyper::header::{HeaderValue, ACCEPT_ENCODING, HOST, IF_RANGE, RANGE};
use hyper::upgrade::OnUpgrade;
use hyper::{Request, Response, StatusCode, Uri};

use super::body::{empty_body, simple, ProxyBody};
use super::headers::strip_hop_by_hop;
use super::target::{host_header, Target};

/// Rebuilds the request for the origin: origin-form URI, hop-by-hop headers
/// removed, and `Accept-Encoding` narrowed when the body must be rewritten.
pub(super) fn build_outbound(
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

pub(super) fn relay_upgrade(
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
