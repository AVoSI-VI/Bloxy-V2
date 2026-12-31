//! Remote list entries and the default trust of the uBlock Origin lists.

use serde::{Deserialize, Serialize};

/// The three uBlock Origin lists a new installation trusts.
pub const UBO_LIST_URLS: [&str; 3] = [
    "https://ublockorigin.github.io/uAssets/filters/filters.txt",
    "https://ublockorigin.github.io/uAssets/filters/badware.txt",
    "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
];

/// A remote filter list or hosts list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListSource {
    pub name: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// When absent, filter lists use [`default_trusted`]. DNS blocklists ignore
    /// the key. Serialised only when set, so an old file stays readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted: Option<bool>,
}

impl ListSource {
    pub fn new(name: impl Into<String>, url: impl Into<String>, enabled: bool) -> Self {
        Self {
            name: name.into(),
            url: url.into(),
            enabled,
            trusted: None,
        }
    }

    /// Effective trust for a filter list. An explicit key wins; otherwise the
    /// three default uBlock Origin URLs are trusted and every other URL is not.
    pub fn is_trusted(&self) -> bool {
        self.trusted.unwrap_or_else(|| default_trusted(&self.url))
    }
}

pub fn default_trusted(url: &str) -> bool {
    UBO_LIST_URLS.contains(&url)
}

/// Fill a missing `trusted` key so `GET /config` and the interface see the
/// same value the engine uses.
pub fn resolve_filter_trust(lists: &mut [ListSource]) {
    for list in lists {
        if list.trusted.is_none() {
            list.trusted = Some(default_trusted(&list.url));
        }
    }
}

fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use crate::config::Config;

    #[test]
    fn missing_trusted_follows_the_ubo_urls() {
        let loaded = Config::parse(
            r#"{
                "filtering": {
                    "lists": [
                        {"name":"uBO","url":"https://ublockorigin.github.io/uAssets/filters/filters.txt","enabled":true},
                        {"name":"EasyList","url":"https://easylist.to/easylist/easylist.txt","enabled":true},
                        {"name":"uBO off","url":"https://ublockorigin.github.io/uAssets/filters/privacy.txt","enabled":true,"trusted":false}
                    ]
                }
            }"#,
        )
        .unwrap();
        assert_eq!(loaded.filtering.lists[0].trusted, Some(true));
        assert_eq!(loaded.filtering.lists[1].trusted, Some(false));
        assert_eq!(loaded.filtering.lists[2].trusted, Some(false));
        assert!(loaded.filtering.lists[0].is_trusted());
        assert!(!loaded.filtering.lists[1].is_trusted());
        assert!(!loaded.filtering.lists[2].is_trusted());
    }
}
