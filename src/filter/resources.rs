//! Loading of the downloaded adblock resource library.

use adblock::resources::{InMemoryResourceStorage, Resource};

use crate::config::MIN_RESOURCES;

/// Parses `text` into resources adblock accepted. Refused entries and a short
/// library are errors: the caller builds the engine without resources.
pub fn load_library(text: &str) -> Result<InMemoryResourceStorage, String> {
    load_library_at_least(text, MIN_RESOURCES)
}

pub fn load_library_at_least(
    text: &str,
    minimum: usize,
) -> Result<InMemoryResourceStorage, String> {
    let resources: Vec<Resource> = serde_json::from_str(text)
        .map_err(|error| format!("resource library is not JSON: {error}"))?;
    if resources.len() < minimum {
        return Err(format!(
            "resource library has {} entries, fewer than {minimum}",
            resources.len()
        ));
    }

    let mut storage = InMemoryResourceStorage::default();
    let mut refused = Vec::new();
    for resource in resources {
        let name = resource.name.clone();
        if let Err(error) = storage.add_resource(resource) {
            refused.push(format!("{name}: {error:?}"));
        }
    }
    if !refused.is_empty() {
        return Err(format!(
            "resource library refused {} entries: {}",
            refused.len(),
            refused.join("; ")
        ));
    }
    Ok(storage)
}
