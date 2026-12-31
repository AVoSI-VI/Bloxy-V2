use std::collections::BTreeSet;

use super::FilterEngine;

/// Class and id names collected from one HTML page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageNames {
    pub classes: Vec<String>,
    pub ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CosmeticPayload {
    pub css: String,
    pub script: String,
}

impl FilterEngine {
    /// Element-hiding CSS and scriptlets for a page URL. `names` are the class
    /// and id values found in the HTML being rewritten. Returns `None` when
    /// there is nothing to inject.
    pub fn cosmetic_payload(&self, url: &str, names: &PageNames) -> Option<CosmeticPayload> {
        let resources = self.engine.url_cosmetic_resources(url);

        let mut selectors: BTreeSet<String> = resources.hide_selectors.iter().cloned().collect();

        if !resources.generichide {
            selectors.extend(self.engine.hidden_class_id_selectors(
                &names.classes,
                &names.ids,
                &resources.exceptions,
            ));
        }

        selectors.retain(|selector| !selector.contains('<') && !selector.contains("</style"));

        if selectors.is_empty() && resources.injected_script.trim().is_empty() {
            return None;
        }

        // Stable output keeps injected HTML byte-identical across requests,
        // which makes debugging far easier. One rule per selector means a
        // selector the browser cannot parse costs only itself.
        let css = selectors
            .iter()
            .map(|selector| format!("{selector}{{display:none !important;}}"))
            .collect::<Vec<_>>()
            .join("");

        Some(CosmeticPayload {
            css,
            script: resources.injected_script,
        })
        .filter(|payload| !payload.css.is_empty() || !payload.script.trim().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(classes: &[&str], ids: &[&str]) -> PageNames {
        PageNames {
            classes: classes.iter().map(|name| (*name).to_string()).collect(),
            ids: ids.iter().map(|name| (*name).to_string()).collect(),
        }
    }

    #[test]
    fn cosmetic_rules_produce_css() {
        let engine = FilterEngine::build(
            vec![("test".into(), "example.com##.ad-banner\n".into())],
            &[],
            None,
        );
        let payload = engine
            .cosmetic_payload("https://example.com/page", &PageNames::default())
            .unwrap();
        assert!(payload.css.contains(".ad-banner"));
        assert!(payload.css.contains("display:none !important"));
    }

    /// P12: a generic class rule must hide that class when the page contains it.
    #[test]
    fn generic_class_rule_hides_a_matching_page() {
        let engine = FilterEngine::build(vec![("test".into(), "##.ad-banner\n".into())], &[], None);
        let payload = engine
            .cosmetic_payload("https://example.com/page", &names(&["ad-banner"], &[]))
            .expect("generic class rule should yield a stylesheet");
        assert!(
            payload.css.contains(".ad-banner"),
            "expected .ad-banner in {}",
            payload.css
        );
    }

    #[test]
    fn generic_class_rule_matches_an_ip_literal_page() {
        let engine = FilterEngine::build(
            vec![("test".into(), "##.bloxy-test-ad\n".into())],
            &[],
            None,
        );
        let payload = engine
            .cosmetic_payload(
                "http://192.168.9.168:18087/",
                &names(&["bloxy-test-ad"], &[]),
            )
            .expect("generic class rule should match an IP page");
        assert!(payload.css.contains(".bloxy-test-ad"));
    }

    #[test]
    fn generic_class_rule_skips_a_page_without_the_class() {
        let engine = FilterEngine::build(vec![("test".into(), "##.ad-banner\n".into())], &[], None);
        assert!(engine
            .cosmetic_payload("https://example.com/page", &names(&["content"], &[]))
            .is_none());
    }

    /// P21: procedural selectors must not appear as CSS, and each remaining
    /// selector must be its own rule so one bad selector cannot void the rest.
    #[test]
    fn procedural_selector_does_not_void_plain_css() {
        let engine = FilterEngine::build(
            vec![(
                "test".into(),
                "example.com##div:has-text(Ad)\nexample.com##.banner\n".into(),
            )],
            &[],
            None,
        );
        let payload = engine
            .cosmetic_payload("https://example.com/", &PageNames::default())
            .expect("site rule .banner should yield a stylesheet");
        assert!(
            payload.css.contains(".banner{display:none !important;}"),
            "expected .banner as its own rule in {}",
            payload.css
        );
        assert!(
            !payload.css.contains(":has-text"),
            "procedural selector leaked into CSS: {}",
            payload.css
        );
    }

    #[test]
    fn unsafe_selectors_are_dropped_one_by_one() {
        let engine = FilterEngine::build(
            vec![(
                "test".into(),
                "example.com##.ok\nexample.com##.bad<style\n".into(),
            )],
            &[],
            None,
        );
        let payload = engine
            .cosmetic_payload("https://example.com/page", &PageNames::default())
            .unwrap();
        assert!(payload.css.contains(".ok{display:none !important;}"));
        assert!(!payload.css.contains(".bad"));
    }

    #[test]
    fn site_exception_removes_a_generic_rule_only_there() {
        let engine = FilterEngine::build(
            vec![(
                "test".into(),
                "##.ad-banner\nexample.com#@#.ad-banner\n".into(),
            )],
            &[],
            None,
        );
        let page = names(&["ad-banner"], &[]);
        assert!(engine
            .cosmetic_payload("https://example.com/", &page)
            .is_none());
        let other = engine
            .cosmetic_payload("https://other.test/", &page)
            .unwrap();
        assert!(other.css.contains(".ad-banner"));
    }

    #[test]
    fn generichide_keeps_site_rules_and_drops_generic_ones() {
        let engine = FilterEngine::build(
            vec![(
                "test".into(),
                "##.ad-banner\nexample.com##.site-ad\n@@||example.com^$generichide\n".into(),
            )],
            &[],
            None,
        );
        let payload = engine
            .cosmetic_payload(
                "https://example.com/",
                &names(&["ad-banner", "site-ad"], &[]),
            )
            .unwrap();
        assert!(payload.css.contains(".site-ad"));
        assert!(!payload.css.contains(".ad-banner"));
    }

    #[test]
    fn stylesheet_has_one_rule_per_selector() {
        let engine = FilterEngine::build(
            vec![(
                "test".into(),
                "example.com##.one\nexample.com##.two\n".into(),
            )],
            &[],
            None,
        );
        let payload = engine
            .cosmetic_payload("https://example.com/", &PageNames::default())
            .unwrap();
        assert_eq!(
            payload.css,
            ".one{display:none !important;}.two{display:none !important;}"
        );
    }
}
