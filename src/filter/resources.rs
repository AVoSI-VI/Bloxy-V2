//! Loading of the downloaded adblock resource library.

use std::collections::HashMap;

use adblock::resources::{InMemoryResourceStorage, Resource, ResourceType};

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

/// Maps each decoded redirect body to the library name that supplied it.
pub fn redirect_names(text: &str) -> HashMap<Vec<u8>, String> {
    let Ok(resources) = serde_json::from_str::<Vec<Resource>>(text) else {
        return HashMap::new();
    };
    let mut names = HashMap::new();
    for resource in resources {
        if resource.permission.to_bits() != 0 {
            continue;
        }
        if !resource.kind.supports_redirect() {
            continue;
        }
        if !matches!(resource.kind, ResourceType::Mime(_)) {
            continue;
        }
        use base64::Engine;
        let Ok(body) = base64::engine::general_purpose::STANDARD.decode(&resource.content) else {
            continue;
        };
        names.entry(body).or_insert(resource.name);
    }
    names
}
