//! uBlock Origin / Adblock Plus filter list matching, backed by Brave's
//! `adblock` engine.

mod cosmetic;
mod preprocess;
mod request_type;
mod resources;
#[cfg(test)]
#[path = "resources_tests.rs"]
mod resources_tests;

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::{InMemoryResourceStorage, PermissionMask};
use adblock::Engine;

pub use cosmetic::{CosmeticPayload, PageNames};
use preprocess::preprocess;
pub use preprocess::TokenTable;
pub use request_type::request_type_for;
pub use resources::load_library;

/// Bit 0 is the permission uBlock Origin uses for scriptlets marked
/// `requiresTrust`. The resource library writes `permission: 1` for those.
const TRUSTED_LIST_PERMISSIONS: PermissionMask = PermissionMask::from_bits(1);

/// One filter list ready to compile. Tests may pass `(name, text)`, which is
/// treated as untrusted.
#[derive(Debug, Clone)]
pub struct FilterList {
    pub name: String,
    pub text: String,
    pub trusted: bool,
}

impl From<(String, String)> for FilterList {
    fn from((name, text): (String, String)) -> Self {
        Self {
            name,
            text,
            trusted: false,
        }
    }
}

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
    /// Unknown `!#if` tokens seen while building, first appearance first.
    pub unknown_tokens: Vec<String>,
}

impl FilterEngine {
    /// Compiles `lists` plus any freeform `custom_rules` into a matching engine.
    /// Each list and the custom rules pass through the `!#if` preprocessor.
    /// Trusted lists and the custom rules receive the restricted-scriptlet bit.
    pub fn build<L>(
        lists: Vec<L>,
        custom_rules: &[String],
        resources: Option<InMemoryResourceStorage>,
    ) -> Self
    where
        L: Into<FilterList>,
    {
        // Debug mode keeps the original rule text so the UI can explain why a
        // request was blocked.
        let mut set = FilterSet::new(true);
        let mut sources = Vec::with_capacity(lists.len());
        let mut unknown_tokens = Vec::new();
        let tokens = TokenTable::phase9();

        for list in lists {
            let list = list.into();
            let processed = preprocess(&list.text, &tokens);
            if processed.lines_removed > 0 || !processed.unknown_tokens.is_empty() {
                tracing::info!(
                    list = %list.name,
                    lines_removed = processed.lines_removed,
                    unknown_tokens = processed.unknown_tokens.len(),
                    "list directives applied"
                );
            }
            remember_unknown(&mut unknown_tokens, processed.unknown_tokens);
            set.add_filter_list(processed.text, parse_options(list.trusted));
            sources.push(list.name);
        }

        if !custom_rules.is_empty() {
            let processed = preprocess(&custom_rules.join("\n"), &tokens);
            if processed.lines_removed > 0 || !processed.unknown_tokens.is_empty() {
                tracing::info!(
                    list = "custom",
                    lines_removed = processed.lines_removed,
                    unknown_tokens = processed.unknown_tokens.len(),
                    "list directives applied"
                );
            }
            remember_unknown(&mut unknown_tokens, processed.unknown_tokens);
            set.add_filter_list(processed.text, parse_options(true));
            sources.push(format!("custom ({} rules)", custom_rules.len()));
        }

        let mut engine = Engine::new_with_filter_set(set);
        if let Some(resources) = resources {
            engine.use_resource_storage(resources);
        }

        Self {
            engine,
            sources,
            unknown_tokens,
        }
    }

    pub fn empty() -> Self {
        Self {
            engine: Engine::new_with_filter_set(FilterSet::new(true)),
            sources: Vec::new(),
            unknown_tokens: Vec::new(),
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

fn parse_options(trusted: bool) -> ParseOptions {
    ParseOptions {
        permissions: if trusted {
            TRUSTED_LIST_PERMISSIONS
        } else {
            PermissionMask::default()
        },
        ..ParseOptions::default()
    }
}

fn remember_unknown(into: &mut Vec<String>, tokens: Vec<String>) {
    for token in tokens {
        if !into.iter().any(|seen| seen == &token) {
            into.push(token);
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
        let engine = FilterEngine::build(
            Vec::<(String, String)>::new(),
            &["||tracker.test^".to_string()],
            None,
        );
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
