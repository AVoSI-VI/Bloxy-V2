use std::io::Read;

use hyper::header::CONTENT_ENCODING;

use super::{BROTLI_BUFFER, MAX_BUFFERED_HTML};

/// A `Content-Encoding` this module can undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Coding {
    Identity,
    Gzip,
    Deflate,
    Brotli,
    Zstd,
}

impl Coding {
    /// Returns `None` for anything that cannot be decoded, which includes
    /// multi-coding values such as `gzip, br`: those would have to be unwrapped
    /// in sequence, and no real origin sends them.
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "identity" => Some(Self::Identity),
            "gzip" | "x-gzip" => Some(Self::Gzip),
            "deflate" => Some(Self::Deflate),
            "br" => Some(Self::Brotli),
            "zstd" => Some(Self::Zstd),
            _ => None,
        }
    }

    /// Reads the coding of a response, treating an absent header as identity
    /// and an unreadable one as undecodable.
    pub(super) fn of(headers: &hyper::HeaderMap) -> Option<Self> {
        match headers.get(CONTENT_ENCODING) {
            None => Some(Self::Identity),
            Some(value) => Self::parse(value.to_str().ok()?),
        }
    }
}

pub(super) fn decode(body: &[u8], coding: Coding) -> Option<Vec<u8>> {
    match coding {
        Coding::Identity => Some(body.to_vec()),
        Coding::Gzip => read_all(flate2::read::GzDecoder::new(body)),
        // Servers disagree on whether "deflate" means zlib or raw; try zlib
        // first since that is what the specification requires.
        Coding::Deflate => read_all(flate2::read::ZlibDecoder::new(body))
            .or_else(|| read_all(flate2::read::DeflateDecoder::new(body))),
        Coding::Brotli => read_all(brotli::Decompressor::new(body, BROTLI_BUFFER)),
        Coding::Zstd => read_all(ruzstd::decoding::StreamingDecoder::new(body).ok()?),
    }
}

/// Decompresses a reader fully, giving up if the result would exceed the
/// buffering cap.
///
/// Reading one byte past the cap is what distinguishes "this page is too big"
/// from "this page is exactly at the limit"; without it an oversized page would
/// be silently truncated and served as broken HTML. Bailing out instead sends
/// the original bytes through unmodified. The cap also bounds the damage a
/// compression bomb can do, which matters more for brotli and zstd than it did
/// for gzip.
fn read_all(reader: impl Read) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    reader
        .take(MAX_BUFFERED_HTML as u64 + 1)
        .read_to_end(&mut out)
        .ok()?;

    if out.len() > MAX_BUFFERED_HTML {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proxy::rewrite::ACCEPTED_ENCODINGS;

    const PAGE: &[u8] = b"<html><head></head><body>hello</body></html>";

    #[test]
    fn round_trips_gzip() {
        use flate2::write::GzEncoder;
        use std::io::Write;

        let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(PAGE).unwrap();
        let compressed = encoder.finish().unwrap();

        assert_eq!(decode(&compressed, Coding::Gzip).unwrap(), PAGE);
    }

    #[test]
    fn round_trips_zlib_and_raw_deflate() {
        use flate2::write::{DeflateEncoder, ZlibEncoder};
        use std::io::Write;

        let mut zlib = ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        zlib.write_all(PAGE).unwrap();
        assert_eq!(
            decode(&zlib.finish().unwrap(), Coding::Deflate).unwrap(),
            PAGE
        );

        let mut raw = DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        raw.write_all(PAGE).unwrap();
        assert_eq!(
            decode(&raw.finish().unwrap(), Coding::Deflate).unwrap(),
            PAGE
        );
    }

    #[test]
    fn round_trips_brotli() {
        use std::io::Write;

        let mut encoder = brotli::CompressorWriter::new(Vec::new(), 4096, 5, 22);
        encoder.write_all(PAGE).unwrap();
        let compressed = encoder.into_inner();

        assert_eq!(decode(&compressed, Coding::Brotli).unwrap(), PAGE);
    }

    #[test]
    fn round_trips_zstd() {
        let compressed =
            ruzstd::encoding::compress_to_vec(PAGE, ruzstd::encoding::CompressionLevel::Fastest);

        assert_eq!(decode(&compressed, Coding::Zstd).unwrap(), PAGE);
    }

    #[test]
    fn identity_passes_bytes_straight_through() {
        assert_eq!(decode(b"plain", Coding::Identity).unwrap(), b"plain");
    }

    #[test]
    fn corrupt_bodies_are_rejected_rather_than_panicking() {
        for coding in [Coding::Gzip, Coding::Deflate, Coding::Brotli, Coding::Zstd] {
            assert!(
                decode(b"not actually compressed", coding).is_none(),
                "{coding:?} accepted garbage"
            );
        }
    }

    #[test]
    fn recognises_every_supported_coding() {
        assert_eq!(Coding::parse(""), Some(Coding::Identity));
        assert_eq!(Coding::parse("identity"), Some(Coding::Identity));
        assert_eq!(Coding::parse("gzip"), Some(Coding::Gzip));
        assert_eq!(Coding::parse("x-gzip"), Some(Coding::Gzip));
        assert_eq!(Coding::parse("deflate"), Some(Coding::Deflate));
        assert_eq!(Coding::parse("br"), Some(Coding::Brotli));
        assert_eq!(Coding::parse("zstd"), Some(Coding::Zstd));
        assert_eq!(Coding::parse("  BR  "), Some(Coding::Brotli));
    }

    #[test]
    fn rejects_unknown_and_stacked_codings() {
        assert_eq!(Coding::parse("compress"), None);
        assert_eq!(Coding::parse("gzip, br"), None);
    }

    /// Every coding advertised to origins must be one the decoder can undo,
    /// otherwise the proxy would invite responses it cannot rewrite.
    #[test]
    fn advertised_encodings_are_all_decodable() {
        for coding in ACCEPTED_ENCODINGS.split(',') {
            assert!(
                Coding::parse(coding).is_some(),
                "advertised {coding:?} but cannot decode it"
            );
        }
    }

    #[test]
    fn oversized_output_is_rejected_instead_of_truncated() {
        use flate2::write::GzEncoder;
        use std::io::Write;

        // Compresses to a few kilobytes but expands past the buffering cap.
        let bomb = vec![b'a'; MAX_BUFFERED_HTML + 1024];
        let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&bomb).unwrap();
        let compressed = encoder.finish().unwrap();
        assert!(compressed.len() < 100 * 1024);

        assert!(decode(&compressed, Coding::Gzip).is_none());
    }

    #[test]
    fn output_exactly_at_the_cap_is_still_accepted() {
        use flate2::write::GzEncoder;
        use std::io::Write;

        let exact = vec![b'a'; MAX_BUFFERED_HTML];
        let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&exact).unwrap();
        let compressed = encoder.finish().unwrap();

        assert_eq!(
            decode(&compressed, Coding::Gzip).unwrap().len(),
            MAX_BUFFERED_HTML
        );
    }
}
