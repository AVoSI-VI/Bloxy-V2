use hyper::header::{HeaderMap, HeaderValue, CONTENT_SECURITY_POLICY};

use crate::ca;

/// One inline block whose hash may need to be added to a page policy.
pub(super) struct InjectedBlock<'a> {
    pub kind: BlockKind,
    /// Exact bytes between the element's start and end tags.
    pub contents: &'a [u8],
}

#[derive(Clone, Copy)]
pub(super) enum BlockKind {
    Style,
    Script,
}

/// Adds a SHA-256 hash of each injected block to every Content-Security-Policy
/// header that would otherwise block it. Report-Only policies are left alone.
pub(super) fn amend_headers(headers: &mut HeaderMap, blocks: &[InjectedBlock<'_>]) {
    if blocks.is_empty() {
        return;
    }

    let hashes: Vec<(BlockKind, String)> = blocks
        .iter()
        .map(|block| (block.kind, hash_source(block.contents)))
        .collect();

    let policies: Vec<String> = headers
        .get_all(CONTENT_SECURITY_POLICY)
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_string))
        .collect();

    if policies.is_empty() {
        return;
    }

    headers.remove(CONTENT_SECURITY_POLICY);
    for header in policies {
        let amended = header
            .split(',')
            .map(|policy| amend_policy(policy.trim(), &hashes))
            .collect::<Vec<_>>()
            .join(", ");
        if let Ok(value) = HeaderValue::from_str(&amended) {
            headers.append(CONTENT_SECURITY_POLICY, value);
        }
    }
}

fn hash_source(contents: &[u8]) -> String {
    use base64::Engine;
    format!(
        "'sha256-{}'",
        base64::engine::general_purpose::STANDARD.encode(ca::sha256(contents))
    )
}

fn amend_policy(policy: &str, hashes: &[(BlockKind, String)]) -> String {
    if policy.is_empty() {
        return String::new();
    }

    let mut directives: Vec<(String, Vec<String>)> = policy
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut tokens = part.split_whitespace();
            let name = tokens.next().unwrap_or("").to_ascii_lowercase();
            let sources = tokens.map(str::to_string).collect();
            (name, sources)
        })
        .collect();

    for (kind, hash) in hashes {
        let Some(index) = governing_index(&directives, *kind) else {
            continue;
        };
        amend_directive(&mut directives[index].1, hash);
    }

    directives
        .into_iter()
        .map(|(name, sources)| {
            if sources.is_empty() {
                name
            } else {
                format!("{name} {}", sources.join(" "))
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn governing_index(directives: &[(String, Vec<String>)], kind: BlockKind) -> Option<usize> {
    let order: &[&str] = match kind {
        BlockKind::Style => &["style-src-elem", "style-src", "default-src"],
        BlockKind::Script => &["script-src-elem", "script-src", "default-src"],
    };
    for name in order {
        if let Some(index) = directives
            .iter()
            .position(|(directive, _)| directive == name)
        {
            return Some(index);
        }
    }
    None
}

fn amend_directive(sources: &mut Vec<String>, hash: &str) {
    let has_unsafe_inline = sources.iter().any(|source| source == "'unsafe-inline'");
    let has_nonce_or_hash = sources.iter().any(|source| {
        source.starts_with("'nonce-")
            || source.starts_with("'sha256-")
            || source.starts_with("'sha384-")
            || source.starts_with("'sha512-")
    });
    if has_unsafe_inline && !has_nonce_or_hash {
        return;
    }
    if sources.len() == 1 && sources[0] == "'none'" {
        sources.clear();
        sources.push(hash.to_string());
        return;
    }
    if !sources.iter().any(|source| source == hash) {
        sources.push(hash.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::header::HeaderValue;

    const CSS: &[u8] = b".ad{display:none !important;}";

    fn hash() -> String {
        hash_source(CSS)
    }

    fn headers_with(policy: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_str(policy).unwrap(),
        );
        headers
    }

    fn amended(policy: &str) -> String {
        let mut headers = headers_with(policy);
        amend_headers(
            &mut headers,
            &[InjectedBlock {
                kind: BlockKind::Style,
                contents: CSS,
            }],
        );
        headers
            .get(CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn no_policy_is_left_alone() {
        let mut headers = HeaderMap::new();
        amend_headers(
            &mut headers,
            &[InjectedBlock {
                kind: BlockKind::Style,
                contents: CSS,
            }],
        );
        assert!(headers.get(CONTENT_SECURITY_POLICY).is_none());
    }

    #[test]
    fn style_src_self_gets_the_hash() {
        let out = amended("style-src 'self'");
        assert!(out.contains(&hash()), "{out}");
        assert!(out.contains("'self'"), "{out}");
    }

    #[test]
    fn default_src_is_used_when_style_src_is_absent() {
        let out = amended("default-src 'self'");
        assert!(out.contains(&hash()), "{out}");
    }

    #[test]
    fn unsafe_inline_alone_is_left_untouched() {
        let out = amended("style-src 'unsafe-inline'");
        assert_eq!(out, "style-src 'unsafe-inline'");
    }

    #[test]
    fn unsafe_inline_with_a_nonce_gets_the_hash() {
        let out = amended("style-src 'unsafe-inline' 'nonce-abc'");
        assert!(out.contains(&hash()), "{out}");
        assert!(out.contains("'unsafe-inline'"), "{out}");
    }

    #[test]
    fn none_is_replaced_by_the_hash() {
        let out = amended("style-src 'none'");
        assert!(out.contains(&hash()), "{out}");
        assert!(!out.contains("'none'"), "{out}");
    }

    #[test]
    fn two_policies_in_one_header_are_both_amended() {
        let out = amended("style-src 'self', default-src 'none'");
        assert_eq!(out.matches(&hash()).count(), 2, "{out}");
    }

    #[test]
    fn two_headers_are_both_amended() {
        let mut headers = HeaderMap::new();
        headers.append(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("style-src 'self'"),
        );
        headers.append(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'self'"),
        );
        amend_headers(
            &mut headers,
            &[InjectedBlock {
                kind: BlockKind::Style,
                contents: CSS,
            }],
        );
        let values: Vec<_> = headers
            .get_all(CONTENT_SECURITY_POLICY)
            .iter()
            .map(|value| value.to_str().unwrap().to_string())
            .collect();
        assert_eq!(values.len(), 2);
        assert!(values.iter().all(|value| value.contains(&hash())));
    }

    #[test]
    fn script_block_gets_its_own_hash() {
        let script = b"bloxyMain(\"2\")";
        let mut headers = headers_with("script-src 'self'");
        amend_headers(
            &mut headers,
            &[InjectedBlock {
                kind: BlockKind::Script,
                contents: script,
            }],
        );
        let policy = headers
            .get(CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(policy.contains(&hash_source(script)), "{policy}");
        assert!(policy.contains("script-src"), "{policy}");
    }

    #[test]
    fn report_only_is_untouched() {
        let mut headers = HeaderMap::new();
        headers.insert(
            hyper::header::CONTENT_SECURITY_POLICY_REPORT_ONLY,
            HeaderValue::from_static("style-src 'self'"),
        );
        amend_headers(
            &mut headers,
            &[InjectedBlock {
                kind: BlockKind::Style,
                contents: CSS,
            }],
        );
        assert_eq!(
            headers
                .get(hyper::header::CONTENT_SECURITY_POLICY_REPORT_ONLY)
                .unwrap(),
            "style-src 'self'"
        );
        assert!(headers.get(CONTENT_SECURITY_POLICY).is_none());
    }
}
