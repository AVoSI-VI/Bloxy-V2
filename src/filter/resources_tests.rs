use super::resources::{load_library, load_library_at_least};
use crate::filter::FilterEngine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::InMemoryResourceStorage;
use adblock::Engine;

fn b64(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

fn b64_bytes(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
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
        },
        {
            "name": "noop.js",
            "aliases": ["noopjs"],
            "kind": { "mime": "application/javascript" },
            "content": b64("// bloxy noop redirect\n"),
            "dependencies": [],
            "permission": 0
        },
        {
            "name": "bloxy-1x1.gif",
            "aliases": [],
            "kind": { "mime": "image/gif" },
            "content": b64_bytes(&[0x47, 0x49, 0x46, 0x38, 0x00, 0xff, 0x80]),
            "dependencies": [],
            "permission": 0
        },
        {
            "name": "bloxy-trusted-redirect.js",
            "aliases": [],
            "kind": { "mime": "application/javascript" },
            "content": b64("// bloxy trusted redirect\n"),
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

const ADS_URL: &str = "https://example.com/ads.js";
const DOCUMENT_URL: &str = "https://example.com/";
const BLOCK_RULE: &str = "||example.com/ads.js$script";
const REDIRECT_RULE: &str = "||example.com/ads.js$script,redirect=noop.js";
const REDIRECT_RULE_ONLY: &str = "||example.com/ads.js$script,redirect-rule=noop.js";
const REDIRECT_EXCEPTION: &str = "@@||example.com/ads.js$script,redirect=noop.js";
const MISSING_REDIRECT_RULE: &str = "||example.com/ads.js$script,redirect=missing.js";
const TRUSTED_REDIRECT_RULE: &str =
    "||example.com/ads.js$script,redirect=bloxy-trusted-redirect.js";
const CSP_RULE: &str = "||example.com^$csp=script-src 'none'";
const CSP_IMAGE_RULE: &str = "||example.com^$csp=img-src 'self'";

fn adblock_engine(rules: &str) -> Engine {
    let mut set = FilterSet::new(true);
    set.add_filter_list(rules.to_string(), ParseOptions::default());
    let mut engine = Engine::new_with_filter_set(set);
    engine.use_resource_storage(load_library_at_least(&fixture_library(), 1).unwrap());
    engine
}

fn request(url: &str, request_type: &str) -> Request {
    Request::new(url, url, request_type, "GET").expect("valid request")
}

fn assert_redirect_case(
    rules: &str,
    expected_should_block: bool,
    expected_redirect: bool,
    expected_filter: Option<&str>,
    expected_exception: Option<&str>,
) {
    let engine = adblock_engine(rules);
    let result = engine.check_network_request(&request(ADS_URL, "script"));
    let should_block = result.should_block();
    let redirect = result.redirect.as_deref();
    let filter = result
        .filter
        .as_ref()
        .and_then(|filter| filter.raw_line.as_deref());
    let exception = result
        .exception
        .as_ref()
        .and_then(|filter| filter.raw_line.as_deref());
    let details = format!(
        "should_block={should_block}, redirect={redirect:?}, filter.raw_line={filter:?}, exception={exception:?}"
    );
    eprintln!("rules={rules:?}: {details}");
    assert_eq!(should_block, expected_should_block, "{details}");
    assert_eq!(redirect.is_some(), expected_redirect, "{details}");
    assert_eq!(filter, expected_filter, "{details}");
    assert_eq!(exception, expected_exception, "{details}");
}

#[test]
fn redirect_option_blocks_and_selects_a_resource() {
    assert_redirect_case(REDIRECT_RULE, true, true, Some(REDIRECT_RULE), None);
}

#[test]
fn redirect_rule_alone_does_not_block() {
    // adblock still fills `redirect` for a standalone redirect-rule, but
    // should_block is false, so the proxy must not serve a replacement.
    assert_redirect_case(REDIRECT_RULE_ONLY, false, true, None, None);
}

#[test]
fn redirect_rule_applies_to_a_separate_block_rule() {
    let rules = format!("{BLOCK_RULE}\n{REDIRECT_RULE_ONLY}");
    assert_redirect_case(&rules, true, true, Some(BLOCK_RULE), None);
}

#[test]
fn redirect_exception_allows_the_request() {
    let rules = format!("{REDIRECT_RULE}\n{REDIRECT_EXCEPTION}");
    assert_redirect_case(
        &rules,
        false,
        false,
        Some(REDIRECT_RULE),
        Some(REDIRECT_EXCEPTION),
    );
}

#[test]
fn missing_redirect_resource_still_blocks() {
    assert_redirect_case(
        MISSING_REDIRECT_RULE,
        true,
        false,
        Some(MISSING_REDIRECT_RULE),
        None,
    );
}

#[test]
fn trusted_redirect_is_not_used_by_an_untrusted_list() {
    assert_redirect_case(
        TRUSTED_REDIRECT_RULE,
        true,
        false,
        Some(TRUSTED_REDIRECT_RULE),
        None,
    );
}

fn assert_csp_case(
    rules: &str,
    url: &str,
    request_type: &str,
    expected_directives: Option<&[&str]>,
) {
    let engine = adblock_engine(rules);
    let observed = engine.get_csp_directives(&request(url, request_type));
    let details = format!("{observed:?}");
    eprintln!("csp rules={rules:?} type={request_type}: {details}");
    match expected_directives {
        Some(expected) => {
            assert!(observed.is_some(), "{details}");
            for directive in expected {
                assert!(
                    details.contains(directive),
                    "missing {directive:?} in {details}"
                );
            }
        }
        None => assert!(observed.is_none(), "{details}"),
    }
}

#[test]
fn csp_single_rule_produces_its_directive() {
    assert_csp_case(
        CSP_RULE,
        DOCUMENT_URL,
        "document",
        Some(&["script-src 'none'"]),
    );
}

#[test]
fn csp_two_rules_produce_both_directives() {
    let rules = format!("{CSP_RULE}\n{CSP_IMAGE_RULE}");
    assert_csp_case(
        &rules,
        DOCUMENT_URL,
        "document",
        Some(&["script-src 'none'", "img-src 'self'"]),
    );
}

#[test]
fn csp_value_exception_removes_the_matching_directive() {
    let rules = format!("{CSP_RULE}\n@@||example.com^$csp=script-src 'none'");
    assert_csp_case(&rules, DOCUMENT_URL, "document", None);
}

#[test]
fn csp_blanket_exception_removes_all_directives() {
    let rules = format!("{CSP_RULE}\n@@||example.com^$csp");
    assert_csp_case(&rules, DOCUMENT_URL, "document", None);
}

#[test]
fn csp_rule_does_not_apply_to_a_script_request() {
    assert_csp_case(CSP_RULE, ADS_URL, "script", None);
}
