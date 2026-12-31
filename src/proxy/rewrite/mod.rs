//! Injection of element-hiding CSS and scriptlets into HTML responses.
//!
//! Everything here works on bytes rather than `String`. HTML is not guaranteed
//! to be UTF-8, and the markup we insert is pure ASCII, so it splices safely
//! into any ASCII-compatible encoding without needing to decode the page.

mod coding;
mod splice;

use bytes::{Bytes, BytesMut};
use futures::StreamExt;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::header::{
    HeaderValue, ACCEPT_RANGES, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE,
    ETAG, TRANSFER_ENCODING,
};
use hyper::{Method, Response, StatusCode};

use crate::config::REWRITE_BLOCKING_THRESHOLD;
use crate::filter::CosmeticPayload;

use super::body::ProxyBody;
use coding::{decode, Coding};
use splice::{build_snippet, splice};

/// Read buffer for the brotli decoder.
pub(super) const BROTLI_BUFFER: usize = crate::config::BROTLI_BUFFER;

/// The content codings [`decode`] understands, as an `Accept-Encoding` value.
pub const ACCEPTED_ENCODINGS: &str = "gzip, deflate, br, zstd, identity";

/// True when this request and response may be rewritten.
pub fn may_rewrite(method: &Method, response: &Response<Incoming>, max_buffered: usize) -> bool {
    method == Method::GET
        && response.status() == StatusCode::OK
        && !response.headers().contains_key(CONTENT_RANGE)
        && is_rewritable_html(response, max_buffered)
}

/// True when the response looks like HTML we can safely rewrite.
pub fn is_rewritable_html(response: &Response<Incoming>, max_buffered: usize) -> bool {
    let is_html = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            let value = value.to_ascii_lowercase();
            value.starts_with("text/html") || value.starts_with("application/xhtml+xml")
        });

    if !is_html {
        return false;
    }

    let encoding_ok = Coding::of(response.headers()).is_some();

    let small_enough = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        .is_none_or(|length| length <= max_buffered);

    encoding_ok && small_enough
}

enum Buffered {
    Complete(Bytes),
    Overflow { prefix: Bytes, rest: Incoming },
}

/// Buffers an HTML response, injects `payload`, and returns it decompressed.
pub async fn inject(
    response: Response<Incoming>,
    payload: &CosmeticPayload,
    max_buffered: usize,
) -> Result<Response<ProxyBody>, hyper::Error> {
    let (mut parts, body) = response.into_parts();

    let collected = match buffer_body(body, max_buffered).await? {
        Buffered::Complete(bytes) => bytes,
        Buffered::Overflow { prefix, rest } => {
            return Ok(Response::from_parts(parts, prefixed_body(prefix, rest)));
        }
    };

    let headers = parts.headers.clone();
    let payload = payload.clone();
    let for_rewrite = collected.clone();
    let rewritten = if collected.len() > REWRITE_BLOCKING_THRESHOLD {
        tokio::task::spawn_blocking(move || {
            rewrite_bytes(&for_rewrite, &headers, &payload, max_buffered)
        })
        .await
        .unwrap_or(None)
    } else {
        rewrite_bytes(&collected, &parts.headers, &payload, max_buffered)
    };

    let Some(injected) = rewritten else {
        return Ok(Response::from_parts(parts, super::full_body(collected)));
    };

    parts.headers.remove(CONTENT_ENCODING);
    parts.headers.remove(TRANSFER_ENCODING);
    parts.headers.remove(ACCEPT_RANGES);
    weaken_etag(&mut parts.headers);
    parts.headers.insert(
        CONTENT_LENGTH,
        HeaderValue::from_str(&injected.len().to_string())
            .expect("a decimal length is a valid header value"),
    );

    Ok(Response::from_parts(
        parts,
        super::full_body(Bytes::from(injected)),
    ))
}

fn rewrite_bytes(
    collected: &Bytes,
    headers: &hyper::HeaderMap,
    payload: &CosmeticPayload,
    max_buffered: usize,
) -> Option<Vec<u8>> {
    let decoded = Coding::of(headers).and_then(|coding| decode(collected, coding, max_buffered))?;
    Some(splice(&decoded, &build_snippet(payload)))
}

async fn buffer_body(mut body: Incoming, max_buffered: usize) -> Result<Buffered, hyper::Error> {
    let mut collected = BytesMut::new();
    while let Some(frame) = body.frame().await {
        let frame = frame?;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        if collected.len() + data.len() > max_buffered {
            collected.extend_from_slice(&data);
            return Ok(Buffered::Overflow {
                prefix: collected.freeze(),
                rest: body,
            });
        }
        collected.extend_from_slice(&data);
    }
    Ok(Buffered::Complete(collected.freeze()))
}

fn prefixed_body(prefix: Bytes, rest: Incoming) -> ProxyBody {
    let prefix_stream =
        futures::stream::once(
            async move { Ok::<_, hyper::Error>(hyper::body::Frame::data(prefix)) },
        );
    let rest_stream =
        BodyExt::into_data_stream(rest).map(|chunk| chunk.map(hyper::body::Frame::data));
    BodyExt::boxed(http_body_util::StreamBody::new(
        prefix_stream.chain(rest_stream),
    ))
}

fn weaken_etag(headers: &mut hyper::HeaderMap) {
    let Some(value) = headers.get(ETAG).and_then(|value| value.to_str().ok()) else {
        return;
    };
    if value.starts_with("W/") || value.starts_with("w/") {
        return;
    }
    if let Ok(weak) = HeaderValue::from_str(&format!("W/{value}")) {
        headers.insert(ETAG, weak);
    }
}
