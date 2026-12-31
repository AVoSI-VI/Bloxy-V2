use std::collections::BTreeSet;

use crate::config::{MAX_NAME_BYTES, MAX_PAGE_NAMES};
use crate::filter::PageNames;

use super::splice::tags;

/// Collects distinct UTF-8 class and id names from decoded HTML.
///
/// Values that are not UTF-8, empty, or longer than [`MAX_NAME_BYTES`] are
/// skipped. Collection stops at [`MAX_PAGE_NAMES`] names and never fails.
pub(super) fn collect(html: &[u8]) -> PageNames {
    let mut classes = BTreeSet::new();
    let mut ids = BTreeSet::new();

    for tag in tags(html) {
        if classes.len() + ids.len() >= MAX_PAGE_NAMES {
            break;
        }
        for attr in &tag.attrs {
            if attr.name.eq_ignore_ascii_case(b"class") {
                collect_classes(attr.value, &mut classes, &ids);
            } else if attr.name.eq_ignore_ascii_case(b"id") {
                push_name(attr.value, &mut ids, classes.len());
            }
            if classes.len() + ids.len() >= MAX_PAGE_NAMES {
                break;
            }
        }
    }

    PageNames {
        classes: classes.into_iter().collect(),
        ids: ids.into_iter().collect(),
    }
}

fn collect_classes(value: &[u8], classes: &mut BTreeSet<String>, ids: &BTreeSet<String>) {
    let Ok(text) = std::str::from_utf8(value) else {
        return;
    };
    for token in text.split_whitespace() {
        if classes.len() + ids.len() >= MAX_PAGE_NAMES {
            return;
        }
        push_name(token.as_bytes(), classes, ids.len());
    }
}

fn push_name(value: &[u8], into: &mut BTreeSet<String>, other_len: usize) {
    if into.len() + other_len >= MAX_PAGE_NAMES {
        return;
    }
    if value.is_empty() || value.len() > MAX_NAME_BYTES {
        return;
    }
    let Ok(name) = std::str::from_utf8(value) else {
        return;
    };
    into.insert(name.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_split_classes_and_ids() {
        let html = br#"<html><body class="ad box" id="main"><div class="ad"></div></body></html>"#;
        let names = collect(html);
        assert_eq!(names.classes, vec!["ad".to_string(), "box".to_string()]);
        assert_eq!(names.ids, vec!["main".to_string()]);
    }

    #[test]
    fn skips_non_utf8_and_overlong_names() {
        let mut html = b"<div class=\"".to_vec();
        html.extend_from_slice(&[0xff, 0xfe]);
        html.extend_from_slice(b"\" id=\"");
        html.extend(std::iter::repeat_n(b'a', MAX_NAME_BYTES + 1));
        html.extend_from_slice(b"\"></div>");
        let names = collect(&html);
        assert!(names.classes.is_empty());
        assert!(names.ids.is_empty());
    }

    #[test]
    fn more_than_max_page_names_does_not_fail() {
        let mut html = String::from("<html><body>");
        for i in 0..(MAX_PAGE_NAMES + 50) {
            html.push_str(&format!("<i class=\"c{i}\"></i>"));
        }
        html.push_str("</body></html>");
        let names = collect(html.as_bytes());
        assert_eq!(names.classes.len() + names.ids.len(), MAX_PAGE_NAMES);
    }
}
