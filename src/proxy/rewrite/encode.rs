use std::io::Write;

use hyper::header::{
    HeaderMap, HeaderValue, ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, VARY,
};

use crate::config::{BROTLI_QUALITY, GZIP_LEVEL, RECOMPRESS_MIN_BYTES};

use super::coding::Coding;

/// Picks Brotli, then gzip, from the client's own Accept-Encoding.
pub(super) fn preferred(accept_encoding: Option<&str>) -> Option<Coding> {
    let header = accept_encoding?;
    if accepts(header, "br") {
        Some(Coding::Brotli)
    } else if accepts(header, "gzip") {
        Some(Coding::Gzip)
    } else {
        None
    }
}

/// True when `accept_encoding` lists `coding` with a q-value above zero.
pub(super) fn client_accepts(accept_encoding: Option<&str>, coding: Coding) -> bool {
    match coding {
        Coding::Identity => true,
        Coding::Gzip => accept_encoding.is_some_and(|header| accepts(header, "gzip")),
        Coding::Deflate => accept_encoding.is_some_and(|header| accepts(header, "deflate")),
        Coding::Brotli => accept_encoding.is_some_and(|header| accepts(header, "br")),
        Coding::Zstd => accept_encoding.is_some_and(|header| accepts(header, "zstd")),
    }
}

fn accepts(header: &str, coding: &str) -> bool {
    header.split(',').any(|part| {
        let mut tokens = part.split(';');
        let name = tokens.next().unwrap_or("").trim();
        if !name.eq_ignore_ascii_case(coding) {
            return false;
        }
        let mut quality = 1.0f32;
        for param in tokens {
            let param = param.trim();
            if let Some(value) = param
                .strip_prefix("q=")
                .or_else(|| param.strip_prefix("Q="))
            {
                quality = value.trim().parse().unwrap_or(0.0);
            }
        }
        quality > 0.0
    })
}

/// Compresses `body` when it is large enough and the client accepts a coding.
/// Returns the bytes to send and the coding that was used.
pub(super) fn recompress(body: Vec<u8>, accept_encoding: Option<&str>) -> (Vec<u8>, Coding) {
    if body.len() < RECOMPRESS_MIN_BYTES {
        return (body, Coding::Identity);
    }
    let Some(coding) = preferred(accept_encoding) else {
        return (body, Coding::Identity);
    };
    match compress(&body, coding) {
        Some(compressed) => (compressed, coding),
        None => (body, Coding::Identity),
    }
}

fn compress(body: &[u8], coding: Coding) -> Option<Vec<u8>> {
    match coding {
        Coding::Gzip => {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(GZIP_LEVEL));
            encoder.write_all(body).ok()?;
            encoder.finish().ok()
        }
        Coding::Brotli => {
            let mut encoder = brotli::CompressorWriter::new(Vec::new(), 4096, BROTLI_QUALITY, 22);
            encoder.write_all(body).ok()?;
            Some(encoder.into_inner())
        }
        _ => None,
    }
}

pub(super) fn apply_coding(headers: &mut HeaderMap, coding: Coding, length: usize) {
    match coding {
        Coding::Identity => {
            headers.remove(CONTENT_ENCODING);
        }
        Coding::Gzip => {
            headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        }
        Coding::Brotli => {
            headers.insert(CONTENT_ENCODING, HeaderValue::from_static("br"));
        }
        Coding::Deflate | Coding::Zstd => {}
    }
    headers.insert(
        CONTENT_LENGTH,
        HeaderValue::from_str(&length.to_string())
            .expect("a decimal length is a valid header value"),
    );
    add_accept_encoding_vary(headers);
}

pub(super) fn add_accept_encoding_vary(headers: &mut HeaderMap) {
    let existing = headers
        .get(VARY)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if existing
        .split(',')
        .any(|token| token.trim().eq_ignore_ascii_case(ACCEPT_ENCODING.as_str()))
    {
        return;
    }
    let value = if existing.is_empty() {
        "Accept-Encoding".to_string()
    } else {
        format!("{existing}, Accept-Encoding")
    };
    if let Ok(header) = HeaderValue::from_str(&value) {
        headers.insert(VARY, header);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_brotli_then_gzip() {
        assert_eq!(preferred(Some("gzip, deflate, br")), Some(Coding::Brotli));
        assert_eq!(preferred(Some("gzip, deflate")), Some(Coding::Gzip));
        assert_eq!(preferred(Some("identity")), None);
        assert_eq!(preferred(None), None);
    }

    #[test]
    fn q_zero_is_not_accepted() {
        assert_eq!(preferred(Some("br;q=0, gzip")), Some(Coding::Gzip));
        assert!(!client_accepts(Some("gzip;q=0"), Coding::Gzip));
    }

    #[test]
    fn small_bodies_stay_plain() {
        let (body, coding) = recompress(b"short".to_vec(), Some("br"));
        assert_eq!(coding, Coding::Identity);
        assert_eq!(body, b"short");
    }
}
