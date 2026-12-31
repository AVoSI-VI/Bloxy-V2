//! uBlock Origin / Adblock Plus filter list matching, backed by Brave's
//! `adblock` engine.

mod cosmetic;
mod request_type;
mod resources;

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::InMemoryResourceStorage;
use adblock::Engine;

pub use cosmetic::{CosmeticPayload, PageNames};
pub use request_type::request_type_for;
pub use resources::load_library;

/// What the proxy should do with a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Blocked, with the matching rule for the event log.
    Block {
        rule: String,
    },
    /// Allowed, but a `removeparam` rule stripped query parameters.
    Rewrite {
        url: String,
    },
}

pub struct FilterEngine {
    engine: Engine,
    /// Names of the lists compiled into this engine, for the admin UI.
    pub sources: Vec<String>,
}

impl FilterEngine {
    /// Compiles `lists` (raw filter list text, paired with a display name) plus
    /// any freeform `custom_rules` into a matching engine.
    pub fn build(
        lists: Vec<(String, String)>,
        custom_rules: &[String],
        resources: Option<InMemoryResourceStorage>,
    ) -> Self {
        // Debug mode keeps the original rule text so the UI can explain why a
        // request was blocked.
        let mut set = FilterSet::new(true);
        let mut sources = Vec::with_capacity(lists.len());

        for (name, text) in lists {
            set.add_filter_list(text, ParseOptions::default());
            sources.push(name);
        }

        if !custom_rules.is_empty() {
            set.add_filter_list(custom_rules.join("\n"), ParseOptions::default());
            sources.push(format!("custom ({} rules)", custom_rules.len()));
        }

        let mut engine = Engine::new_with_filter_set(set);
        if let Some(resources) = resources {
            engine.use_resource_storage(resources);
        }

        Self { engine, sources }
    }

    pub fn empty() -> Self {
        Self {
            engine: Engine::new_with_filter_set(FilterSet::new(true)),
            sources: Vec::new(),
        }
    }

    /// `source_url` is the page the request originated from, used for
    /// first/third-party and domain-scoped rules. Pass the request URL itself
    /// for top-level navigations.
    pub fn check(&self, url: &str, source_url: &str, request_type: &str, method: &str) -> Decision {
        let request = match Request::new(url, source_url, request_type, method) {
            Ok(request) => request,
            // adblock 0.14 rejects a non-empty source URL it cannot parse.
            // 0.13 treated that as an empty source and still matched, so retry
            // the same way: keep filtering, and treat the request as third-party.
            Err(adblock::request::RequestError::SourceHostnameParseError) => {
                match Request::new(url, "", request_type, method) {
                    Ok(request) => request,
                    Err(_) => return Decision::Allow,
                }
            }
            // An unparseable request URL is not something the filter lists can
            // express an opinion about.
            Err(_) => return Decision::Allow,
        };

        let result = self.engine.check_network_request(&request);

        if result.should_block() {
            let rule = result
                .filter
                .as_ref()
                .and_then(|info| info.raw_line.clone())
                .unwrap_or_else(|| String::from("network filter"));
            return Decision::Block { rule };
        }

        match result.rewritten_url {
            Some(rewritten) if rewritten != url => Decision::Rewrite { url: rewritten },
            _ => Decision::Allow,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_a_matching_network_rule() {
        let engine = FilterEngine::build(
            vec![("test".into(), "||ads.example.com^\n".into())],
            &[],
            None,
        );

        let decision = engine.check(
            "https://ads.example.com/banner.png",
            "https://news.example/",
            "image",
            "GET",
        );
        assert!(matches!(decision, Decision::Block { .. }));

        let allowed = engine.check(
            "https://cdn.example.com/banner.png",
            "https://news.example/",
            "image",
            "GET",
        );
        assert_eq!(allowed, Decision::Allow);
    }

    #[test]
    fn exception_rules_win() {
        let engine = FilterEngine::build(
            vec![(
                "test".into(),
                "||ads.example.com^\n@@||ads.example.com/allowed.png\n".into(),
            )],
            &[],
            None,
        );

        assert!(matches!(
            engine.check(
                "https://ads.example.com/blocked.png",
                "https://news.example/",
                "image",
                "GET"
            ),
            Decision::Block { .. }
        ));
        assert_eq!(
            engine.check(
                "https://ads.example.com/allowed.png",
                "https://news.example/",
                "image",
                "GET"
            ),
            Decision::Allow
        );
    }

    #[test]
    fn custom_rules_are_applied() {
        let engine = FilterEngine::build(Vec::new(), &["||tracker.test^".to_string()], None);
        assert!(matches!(
            engine.check(
                "https://tracker.test/pixel.gif",
                "https://news.example/",
                "image",
                "GET"
            ),
            Decision::Block { .. }
        ));
    }

    #[test]
    fn invalid_referer_still_matches_network_rules() {
        let engine = FilterEngine::build(
            vec![("test".into(), "||ads.example.com^\n".into())],
            &[],
            None,
        );
        assert!(matches!(
            engine.check(
                "https://ads.example.com/banner.png",
                "not a url",
                "image",
                "GET"
            ),
            Decision::Block { .. }
        ));
    }

    #[test]
    fn unparseable_urls_are_allowed() {
        let engine = FilterEngine::build(
            vec![("test".into(), "||ads.example.com^\n".into())],
            &[],
            None,
        );
        assert_eq!(
            engine.check("not a url", "https://news.example/", "image", "GET"),
            Decision::Allow
        );
    }
}
