use crate::filter::CosmeticPayload;

pub(super) fn build_snippet(payload: &CosmeticPayload) -> Vec<u8> {
    let mut snippet = Vec::new();

    if !payload.css.is_empty() {
        snippet.extend_from_slice(b"<style id=\"bloxy-cosmetic\">");
        // A selector list cannot legally contain `<`, but a malformed rule
        // could; dropping it is cheaper than escaping and cannot break markup.
        if !payload.css.contains('<') {
            snippet.extend_from_slice(payload.css.as_bytes());
        }
        snippet.extend_from_slice(b"</style>");
    }

    let script = payload.script.trim();
    // A scriptlet containing a closing script tag would terminate the block
    // early and inject arbitrary markup into the page.
    if !script.is_empty() && !script.to_ascii_lowercase().contains("</script") {
        snippet.extend_from_slice(b"<script id=\"bloxy-scriptlets\">");
        snippet.extend_from_slice(script.as_bytes());
        snippet.extend_from_slice(b"</script>");
    }

    snippet
}

/// Inserts `snippet` as early in the document as is valid: immediately after
/// the opening `<head>` tag, else after `<html>`, else at the very start.
pub(super) fn splice(html: &[u8], snippet: &[u8]) -> Vec<u8> {
    if snippet.is_empty() {
        return html.to_vec();
    }

    let at = insertion_point(html);
    let mut out = Vec::with_capacity(html.len() + snippet.len());
    out.extend_from_slice(&html[..at]);
    out.extend_from_slice(snippet);
    out.extend_from_slice(&html[at..]);
    out
}

fn insertion_point(html: &[u8]) -> usize {
    for tag in [b"<head".as_slice(), b"<html".as_slice()] {
        if let Some(start) = find_ascii_ci(html, tag) {
            // Skip past the end of the opening tag itself.
            if let Some(offset) = html[start..].iter().position(|byte| *byte == b'>') {
                return start + offset + 1;
            }
        }
    }
    0
}

/// Case-insensitive subsequence search over ASCII bytes.
fn find_ascii_ci(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> CosmeticPayload {
        CosmeticPayload {
            css: ".ad{display:none !important;}".into(),
            script: "console.log(1)".into(),
        }
    }

    #[test]
    fn inserts_after_the_head_tag() {
        let html = b"<!doctype html><html><head><title>x</title></head><body></body></html>";
        let out = splice(html, &build_snippet(&payload()));
        let text = String::from_utf8(out).unwrap();

        assert!(text.contains("<head><style id=\"bloxy-cosmetic\">"));
        assert!(text.contains("console.log(1)"));
        assert!(text.starts_with("<!doctype html>"));
    }

    #[test]
    fn falls_back_to_the_html_tag() {
        let html = b"<html><body>no head</body></html>";
        let text = String::from_utf8(splice(html, &build_snippet(&payload()))).unwrap();
        assert!(text.starts_with("<html><style"));
    }

    #[test]
    fn falls_back_to_the_start_of_the_document() {
        let html = b"just a fragment";
        let text = String::from_utf8(splice(html, &build_snippet(&payload()))).unwrap();
        assert!(text.starts_with("<style"));
        assert!(text.ends_with("just a fragment"));
    }

    #[test]
    fn tag_matching_is_case_insensitive() {
        let html = b"<HTML><HEAD></HEAD></HTML>";
        let text = String::from_utf8(splice(html, &build_snippet(&payload()))).unwrap();
        assert!(text.starts_with("<HTML><HEAD><style"));
    }

    #[test]
    fn drops_scriptlets_that_would_escape_the_script_block() {
        let hostile = CosmeticPayload {
            css: String::new(),
            script: "</script><img src=x onerror=alert(1)>".into(),
        };
        let snippet = String::from_utf8(build_snippet(&hostile)).unwrap();
        assert!(snippet.is_empty());
    }

    #[test]
    fn drops_css_that_would_escape_the_style_block() {
        let hostile = CosmeticPayload {
            css: "</style><script>alert(1)</script>".into(),
            script: String::new(),
        };
        let snippet = String::from_utf8(build_snippet(&hostile)).unwrap();
        assert_eq!(snippet, "<style id=\"bloxy-cosmetic\"></style>");
    }

    #[test]
    fn non_utf8_bytes_survive_injection() {
        // A windows-1252 page with a 0x93 smart quote.
        let html = b"<html><head></head><body>\x93hi\x94</body></html>";
        let out = splice(html, &build_snippet(&payload()));
        assert!(out.windows(2).any(|w| w == [0x93, b'h']));
    }
}
