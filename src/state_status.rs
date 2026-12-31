//! List and resource-library status helpers used by `AppState`.

use std::collections::HashMap;

use crate::config::Config;
use crate::lists::{self, ListStatus};
use crate::store::Store;

pub(crate) fn merge_errors(statuses: &mut [ListStatus], errors: &HashMap<String, String>) {
    for status in statuses {
        if status.error.is_none() {
            status.error = errors.get(&status.url).cloned();
        }
    }
}

pub(crate) fn library_status(store: &dyn Store, config: &Config) -> Option<ListStatus> {
    let source = config.library_source()?;
    lists::statuses(store, std::slice::from_ref(&source))
        .into_iter()
        .next()
}

pub(crate) fn load_library_storage(
    store: &dyn Store,
    url: Option<&str>,
) -> (
    Option<adblock::resources::InMemoryResourceStorage>,
    Option<String>,
) {
    let Some(url) = url else {
        return (None, None);
    };
    match store.read_list(url) {
        Ok(Some(text)) => match crate::filter::load_library(&text) {
            Ok(storage) => (Some(storage), None),
            Err(error) => {
                tracing::warn!(%error, "resource library failed to load; building without scriptlets");
                (None, Some(error))
            }
        },
        Ok(None) => (None, None),
        Err(error) => {
            tracing::warn!(%error, "could not read cached resource library");
            (None, Some(error.to_string()))
        }
    }
}
