//! Injection of element-hiding CSS and scriptlets into HTML responses.
//!
//! Everything here works on bytes rather than `String`. HTML is not guaranteed
//! to be UTF-8, and the markup we insert is pure ASCII, so it splices safely
//! into any ASCII-compatible encoding without needing to decode the page.

mod coding;
mod splice;

use bytes::Bytes;
use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::header::{
    HeaderValue, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, TRANSFER_ENCODING,
};
use hyper::Response;

use crate::filter::CosmeticPayload;

use super::{full_body, ProxyBody};
use coding::{decode, Coding};
use splice::{build_snippet, splice};

/// Pages larger than this are streamed through untouched rather than buffered.
pub(super) const MAX_BUFFERED_HTML: usize = 16 * 1024 * 1024;

/// Read buffer for the brotli decoder.
pub(super) const BROTLI_BUFFER: usize = 32 * 1024;

/// The content codings [`decode`] understands, as an `Accept-Encoding` value.
///
/// The proxy sends this on requests whose response it intends to rewrite, so an
/// origin cannot pick a coding that would force the page through unfiltered.
pub const ACCEPTED_ENCODINGS: &str = "gzip, deflate, br, zstd, identity";

/// True when the response looks like HTML we can safely rewrite.
pub fn is_rewritable_html(response: &Response<Incoming>) -> bool {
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

    // The proxy narrows the request's Accept-Encoding for HTML, so this should
    // already hold; it is checked here because an origin may ignore that.
    let encoding_ok = Coding::of(response.headers()).is_some();

    let small_enough = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        .is_none_or(|length| length <= MAX_BUFFERED_HTML);

    encoding_ok && small_enough
}

/// Buffers an HTML response, injects `payload`, and returns it decompressed.
///
/// The body is consumed, so this can only be called once `is_rewritable_html`
/// has confirmed the response is a candidate. On any decoding failure the
/// original bytes are passed through unmodified.
pub async fn inject(
    response: Response<Incoming>,
    payload: &CosmeticPayload,
) -> Result<Response<ProxyBody>, hyper::Error> {
    let (mut parts, body) = response.into_parts();

    let collected = match Limited::new(body, MAX_BUFFERED_HTML).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(error) => {
            tracing::debug!(%error, "could not buffer HTML response; serving an error");
            let mut error_response = Response::new(full_body(Bytes::from_static(
                b"bloxy could not buffer this response for filtering",
            )));
            *error_response.status_mut() = hyper::StatusCode::BAD_GATEWAY;
            return Ok(error_response);
        }
    };

    let decoded = match Coding::of(&parts.headers).and_then(|coding| decode(&collected, coding)) {
        Some(decoded) => decoded,
        None => {
            tracing::debug!(
                encoding = ?parts.headers.get(CONTENT_ENCODING),
                "could not decode HTML body; leaving it untouched"
            );
            // Re-emit exactly what arrived, encoding header included.
            return Ok(Response::from_parts(parts, full_body(collected)));
        }
    };

    let injected = splice(&decoded, &build_snippet(payload));

    // The body is now plain bytes of a known length.
    parts.headers.remove(CONTENT_ENCODING);
    parts.headers.remove(TRANSFER_ENCODING);
    parts.headers.insert(
        CONTENT_LENGTH,
        HeaderValue::from_str(&injected.len().to_string())
            .expect("a decimal length is a valid header value"),
    );

    Ok(Response::from_parts(
        parts,
        full_body(Bytes::from(injected)),
    ))
}
