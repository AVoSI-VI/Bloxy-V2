use crate::filter::CosmeticPayload;

pub(super) struct Snippet {
    pub bytes: Vec<u8>,
    pub script: String,
}

pub(super) fn build_snippet(payload: &CosmeticPayload) -> Snippet {
    let mut snippet = Vec::new();

    if !payload.css.is_empty() {
        snippet.extend_from_slice(b"<style id=\"bloxy-cosmetic\">");
        snippet.extend_from_slice(payload.css.as_bytes());
        snippet.extend_from_slice(b"</style>");
    }

    let script = escape_script(payload.script.trim());
    if !script.is_empty() {
        snippet.extend_from_slice(b"<script id=\"bloxy-scriptlets\">");
        snippet.extend_from_slice(script.as_bytes());
        snippet.extend_from_slice(b"</script>");
    }

    Snippet {
        bytes: snippet,
        script,
    }
}

/// Writes the `<` of `<!--`, `<script` and `</script` as `\x3C` so the script
/// cannot close its own element. The replacement is valid in JavaScript
/// strings, template literals and regular expressions.
fn escape_script(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut rest = script;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if starts_ignore_ascii_case(tail, "<!--")
            || starts_ignore_ascii_case(tail, "<script")
            || starts_ignore_ascii_case(tail, "</script")
        {
            out.push_str("\\x3C");
            rest = &tail[1..];
        } else {
            out.push('<');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

fn starts_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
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
    let mut html_at = None;
    for tag in tags(html) {
        if tag.name.eq_ignore_ascii_case(b"head") {
            return tag.end;
        }
        if html_at.is_none() && tag.name.eq_ignore_ascii_case(b"html") {
            html_at = Some(tag.end);
        }
    }
    html_at.unwrap_or(0)
}

/// One start tag and the byte range it occupies, including the closing `>`.
pub(super) struct Tag<'a> {
    pub name: &'a [u8],
    pub attrs: Vec<Attr<'a>>,
    pub end: usize,
}

pub(super) struct Attr<'a> {
    pub name: &'a [u8],
    pub value: &'a [u8],
}

/// Walks start tags, skipping comments, doctypes and quoted `>` bytes.
pub(super) fn tags(html: &[u8]) -> TagIter<'_> {
    TagIter { html, at: 0 }
}

pub(super) struct TagIter<'a> {
    html: &'a [u8],
    at: usize,
}

impl<'a> Iterator for TagIter<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let start = find_byte(self.html, self.at, b'<')?;
            if self.html[start..].starts_with(b"<!--") {
                self.at = find_comment_end(self.html, start + 4).unwrap_or(self.html.len());
                continue;
            }
            if self.html.get(start + 1) == Some(&b'!') || self.html.get(start + 1) == Some(&b'/') {
                self.at = start + 1;
                continue;
            }
            let name_start = start + 1;
            let name_end = tag_name_end(self.html, name_start);
            if name_end == name_start {
                self.at = start + 1;
                continue;
            }
            let (attrs, end) = parse_attrs(self.html, name_end)?;
            self.at = end;
            return Some(Tag {
                name: &self.html[name_start..name_end],
                attrs,
                end,
            });
        }
    }
}

fn find_byte(html: &[u8], from: usize, byte: u8) -> Option<usize> {
    html[from..]
        .iter()
        .position(|candidate| *candidate == byte)
        .map(|offset| from + offset)
}

fn find_comment_end(html: &[u8], from: usize) -> Option<usize> {
    html[from..]
        .windows(3)
        .position(|window| window == b"-->")
        .map(|offset| from + offset + 3)
}

fn tag_name_end(html: &[u8], start: usize) -> usize {
    html[start..]
        .iter()
        .position(|byte| !byte.is_ascii_alphanumeric() && *byte != b'-' && *byte != b':')
        .map(|offset| start + offset)
        .unwrap_or(html.len())
}

fn parse_attrs(html: &[u8], mut at: usize) -> Option<(Vec<Attr<'_>>, usize)> {
    let mut attrs = Vec::new();
    loop {
        at = skip_ws(html, at);
        match html.get(at) {
            Some(b'>') => return Some((attrs, at + 1)),
            Some(b'/') if html.get(at + 1) == Some(&b'>') => return Some((attrs, at + 2)),
            None => return None,
            _ => {}
        }
        let name_start = at;
        let name_end = html[at..]
            .iter()
            .position(|byte| {
                byte.is_ascii_whitespace() || *byte == b'=' || *byte == b'>' || *byte == b'/'
            })
            .map(|offset| at + offset)
            .unwrap_or(html.len());
        if name_end == name_start {
            at += 1;
            continue;
        }
        at = skip_ws(html, name_end);
        let mut value = &html[0..0];
        if html.get(at) == Some(&b'=') {
            at = skip_ws(html, at + 1);
            let (parsed, next) = parse_attr_value(html, at)?;
            value = parsed;
            at = next;
        }
        attrs.push(Attr {
            name: &html[name_start..name_end],
            value,
        });
    }
}

fn parse_attr_value(html: &[u8], at: usize) -> Option<(&[u8], usize)> {
    match html.get(at) {
        Some(quote @ (b'"' | b'\'')) => {
            let end = find_byte(html, at + 1, *quote)?;
            Some((&html[at + 1..end], end + 1))
        }
        Some(_) => {
            let end = html[at..]
                .iter()
                .position(|byte| byte.is_ascii_whitespace() || *byte == b'>')
                .map(|offset| at + offset)
                .unwrap_or(html.len());
            Some((&html[at..end], end))
        }
        None => None,
    }
}

fn skip_ws(html: &[u8], mut at: usize) -> usize {
    while html.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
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
        let out = splice(html, &build_snippet(&payload()).bytes);
        let text = String::from_utf8(out).unwrap();

        assert!(text.contains("<head><style id=\"bloxy-cosmetic\">"));
        assert!(text.contains("console.log(1)"));
        assert!(text.starts_with("<!doctype html>"));
    }

    #[test]
    fn falls_back_to_the_html_tag() {
        let html = b"<html><body>no head</body></html>";
        let text = String::from_utf8(splice(html, &build_snippet(&payload()).bytes)).unwrap();
        assert!(text.starts_with("<html><style"));
    }

    #[test]
    fn falls_back_to_the_start_of_the_document() {
        let html = b"just a fragment";
        let text = String::from_utf8(splice(html, &build_snippet(&payload()).bytes)).unwrap();
        assert!(text.starts_with("<style"));
        assert!(text.ends_with("just a fragment"));
    }

    #[test]
    fn tag_matching_is_case_insensitive() {
        let html = b"<HTML><HEAD></HEAD></HTML>";
        let text = String::from_utf8(splice(html, &build_snippet(&payload()).bytes)).unwrap();
        assert!(text.starts_with("<HTML><HEAD><style"));
    }

    #[test]
    fn header_comment_and_quoted_gt_do_not_attract_the_snippet() {
        let html = b"<html><header title=\"a>b\"></header><!-- <head> --><head></head></html>";
        let text = String::from_utf8(splice(html, &build_snippet(&payload()).bytes)).unwrap();
        assert!(text.contains("<head><style id=\"bloxy-cosmetic\">"));
        assert!(!text.contains("<header title=\"a>b\"><style"));
    }

    #[test]
    fn escapes_scriptlets_that_would_close_the_script_block() {
        let hostile = CosmeticPayload {
            css: String::new(),
            script: "var x = \"</script><img src=x onerror=alert(1)>\";".into(),
        };
        let snippet = build_snippet(&hostile);
        let text = String::from_utf8(snippet.bytes).unwrap();
        assert!(text.starts_with("<script id=\"bloxy-scriptlets\">"));
        assert!(text.ends_with("</script>"));
        assert!(snippet.script.contains("\\x3C/script>"));
        assert!(!snippet.script.to_ascii_lowercase().contains("</script"));
        assert_eq!(text.matches("</script>").count(), 1);
    }

    #[test]
    fn escapes_scriptlets_containing_html_comments() {
        let hostile = CosmeticPayload {
            css: String::new(),
            script: "foo<!--bar".into(),
        };
        let snippet = build_snippet(&hostile);
        assert_eq!(snippet.script, "foo\\x3C!--bar");
        assert!(!snippet.bytes.is_empty());
    }

    #[test]
    fn keeps_safe_css_when_building_the_snippet() {
        let hostile = CosmeticPayload {
            css: ".ok{display:none !important;}".into(),
            script: String::new(),
        };
        let snippet = String::from_utf8(build_snippet(&hostile).bytes).unwrap();
        assert!(snippet.contains(".ok{display:none !important;}"));
    }

    #[test]
    fn collects_class_and_id_attributes() {
        let html = br#"<html><head></head><body class="ad box" id="main"></body></html>"#;
        let body = tags(html)
            .find(|tag| tag.name.eq_ignore_ascii_case(b"body"))
            .unwrap();
        let class = body
            .attrs
            .iter()
            .find(|attr| attr.name.eq_ignore_ascii_case(b"class"))
            .unwrap();
        let id = body
            .attrs
            .iter()
            .find(|attr| attr.name.eq_ignore_ascii_case(b"id"))
            .unwrap();
        assert_eq!(class.value, b"ad box");
        assert_eq!(id.value, b"main");
    }

    #[test]
    fn non_utf8_bytes_survive_injection() {
        let html = b"<html><head></head><body>\x93hi\x94</body></html>";
        let out = splice(html, &build_snippet(&payload()).bytes);
        assert!(out.windows(2).any(|w| w == [0x93, b'h']));
    }
}
