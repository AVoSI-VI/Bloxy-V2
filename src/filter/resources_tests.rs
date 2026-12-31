use super::resources::{load_library, load_library_at_least};
use crate::filter::FilterEngine;
use adblock::resources::InMemoryResourceStorage;

fn b64(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

pub(crate) fn fixture_library() -> String {
    serde_json::json!([
        {
            "name": "bloxy-dep.js",
            "aliases": [],
            "kind": { "mime": "application/javascript" },
            "content": b64("function bloxyDep() {\n  return 1;\n}\n"),
            "dependencies": [],
            "permission": 0
        },
        {
            "name": "bloxy-main.js",
            "aliases": ["bloxy-main"],
            "kind": { "mime": "application/javascript" },
            "content": b64("function bloxyMain(value) {\n  return bloxyDep() + value;\n}\n"),
            "dependencies": ["bloxy-dep.js"],
            "permission": 0
        },
        {
            "name": "bloxy-trusted.js",
            "aliases": ["trusted-bloxy"],
            "kind": { "mime": "application/javascript" },
            "content": b64("function bloxyTrusted() {\n  return 1;\n}\n"),
            "dependencies": [],
            "permission": 1
        }
    ])
    .to_string()
}

#[test]
fn fixture_library_injects_both_scriptlets() {
    let storage = load_library_at_least(&fixture_library(), 1).unwrap();
    let engine = FilterEngine::build(
        vec![("test".into(), "example.com##+js(bloxy-main, 2)\n".into())],
        &[],
        Some(storage),
    );
    let payload = engine
        .cosmetic_payload("https://example.com/", &Default::default())
        .expect("scriptlet rule should yield a script");
    let hosted = FilterEngine::build(
        vec![("test".into(), "127.0.0.1##+js(bloxy-main, 2)\n".into())],
        &[],
        Some(load_library_at_least(&fixture_library(), 1).unwrap()),
    );
    let hosted_payload = hosted
        .cosmetic_payload("http://127.0.0.1/", &Default::default())
        .expect("host scriptlet rule should inject on an IP page");
    assert!(hosted_payload.script.contains("bloxyMain"));
    assert!(
        payload.script.contains("function bloxyDep"),
        "{}",
        payload.script
    );
    assert!(
        payload.script.contains("function bloxyMain"),
        "{}",
        payload.script
    );
    assert!(payload.script.contains("bloxyMain("), "{}", payload.script);
}

#[test]
fn invalid_json_is_an_error() {
    let error = load_library("not json").err().expect("invalid JSON");
    assert!(error.contains("not JSON"), "{error}");
}

#[test]
fn too_few_entries_are_an_error() {
    let error = load_library(&fixture_library())
        .err()
        .expect("short library");
    assert!(error.contains("fewer than"), "{error}");
}

#[test]
fn published_library_loads_when_env_set() {
    let Ok(path) = std::env::var("BLOXY_RESOURCES_FILE") else {
        return;
    };
    let text = crate::store::read_file(std::path::Path::new(&path)).expect("read library");
    let text = String::from_utf8(text).expect("library is UTF-8");
    let storage = load_library(&text).expect("published library loads");
    let rules = [
        "example.com##+js(set-constant, a, true)",
        "example.com##+js(abort-on-property-read, alert)",
        "example.com##+js(json-prune, a)",
        "example.com##+js(no-fetch-if, a)",
        "example.com##+js(remove-node-text, script, a)",
    ];
    for rule in rules {
        let engine = FilterEngine::build(
            vec![("test".into(), format!("{rule}\n"))],
            &[],
            Some(storage_clone_via_reload(&text)),
        );
        let payload = engine
            .cosmetic_payload("https://example.com/", &Default::default())
            .unwrap_or_else(|| panic!("{rule} should yield a script"));
        assert!(
            !payload.script.trim().is_empty(),
            "{rule} produced an empty script"
        );
    }
    let trusted = FilterEngine::build(
        vec![(
            "test".into(),
            "example.com##+js(trusted-set-constant, a, true)\n".into(),
        )],
        &[],
        Some(storage),
    );
    let payload = trusted.cosmetic_payload("https://example.com/", &Default::default());
    assert!(
        payload
            .as_ref()
            .map(|payload| payload.script.trim().is_empty())
            .unwrap_or(true),
        "trusted scriptlet ran without Phase 9 trust: {:?}",
        payload.map(|payload| payload.script)
    );
}

fn storage_clone_via_reload(text: &str) -> InMemoryResourceStorage {
    load_library(text).expect("reload library")
}

#[test]
fn restricted_scriptlet_runs_only_for_trusted_lists_and_custom_rules() {
    let rule = "example.com##+js(bloxy-trusted)\n";
    let untrusted = FilterEngine::build(
        vec![("test".into(), rule.into())],
        &[],
        Some(load_library_at_least(&fixture_library(), 1).unwrap()),
    );
    assert!(
        untrusted
            .cosmetic_payload("https://example.com/", &Default::default())
            .map(|payload| payload.script.trim().is_empty())
            .unwrap_or(true),
        "untrusted list injected a restricted scriptlet"
    );

    let trusted = FilterEngine::build(
        vec![crate::filter::FilterList {
            name: "test".into(),
            text: rule.into(),
            trusted: true,
        }],
        &[],
        Some(load_library_at_least(&fixture_library(), 1).unwrap()),
    );
    let payload = trusted
        .cosmetic_payload("https://example.com/", &Default::default())
        .expect("trusted list should inject the restricted scriptlet");
    assert!(
        payload.script.contains("bloxyTrusted"),
        "{}",
        payload.script
    );

    let custom = FilterEngine::build(
        Vec::<(String, String)>::new(),
        &[rule.trim().to_string()],
        Some(load_library_at_least(&fixture_library(), 1).unwrap()),
    );
    let payload = custom
        .cosmetic_payload("https://example.com/", &Default::default())
        .expect("custom rules should inject the restricted scriptlet");
    assert!(
        payload.script.contains("bloxyTrusted"),
        "{}",
        payload.script
    );
}
