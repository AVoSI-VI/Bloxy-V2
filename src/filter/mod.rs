//! uBlock Origin / Adblock Plus filter list matching, backed by Brave's
//! `adblock` engine.

mod cosmetic;
mod network;
mod preprocess;
mod request;
mod request_type;
mod resources;
#[cfg(test)]
#[path = "resources_tests.rs"]
pub(crate) mod resources_tests;

use std::collections::HashMap;

use adblock::lists::{FilterSet, ParseOptions};
use adblock::resources::{InMemoryResourceStorage, PermissionMask};
use adblock::Engine;

pub use cosmetic::{CosmeticPayload, PageNames};
use preprocess::preprocess;
pub use preprocess::TokenTable;
pub use request_type::request_type_for;
pub use resources::{load_library, redirect_names};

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
    /// Blocked, but the library has a replacement to serve instead.
    Redirect {
        rule: String,
        name: String,
        content_type: String,
        body: Vec<u8>,
    },
}

pub struct FilterEngine {
    engine: Engine,
    /// Names of the lists compiled into this engine, for the admin UI.
    pub sources: Vec<String>,
    /// Unknown `!#if` tokens seen while building, first appearance first.
    pub unknown_tokens: Vec<String>,
    /// Decoded redirect bodies to the library name that supplied them.
    redirect_names: HashMap<Vec<u8>, String>,
}

impl FilterEngine {
    pub(crate) fn set_redirect_names(&mut self, redirect_names: HashMap<Vec<u8>, String>) {
        self.redirect_names = redirect_names;
    }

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
            redirect_names: HashMap::new(),
        }
    }

    pub fn empty() -> Self {
        Self {
            engine: Engine::new_with_filter_set(FilterSet::new(true)),
            sources: Vec::new(),
            unknown_tokens: Vec::new(),
            redirect_names: HashMap::new(),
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
#[path = "check_tests.rs"]
mod check_tests;
