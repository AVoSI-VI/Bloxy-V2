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

fn fixture_engine(rule: &str) -> FilterEngine {
    FilterEngine::build(
        vec![("test".into(), format!("{rule}\n"))],
        &[],
        Some(resources::load_library_at_least(&resources_tests::fixture_library(), 1).unwrap()),
    )
}

#[test]
fn redirect_rule_serves_the_library_replacement() {
    let engine = fixture_engine("||example.com/ads.js$script,redirect=noop.js");
    match engine.check(
        "https://example.com/ads.js",
        "https://example.com/",
        "script",
        "GET",
    ) {
        Decision::Redirect {
            name,
            content_type,
            body,
            ..
        } => {
            assert_eq!(name, "noop.js");
            assert_eq!(content_type, "application/javascript");
            assert_eq!(body, b"// bloxy noop redirect\n");
        }
        other => panic!("expected redirect, got {other:?}"),
    }
}

#[test]
fn standalone_redirect_rule_does_not_replace() {
    let engine = fixture_engine("||example.com/ads.js$script,redirect-rule=noop.js");
    assert_eq!(
        engine.check(
            "https://example.com/ads.js",
            "https://example.com/",
            "script",
            "GET"
        ),
        Decision::Allow
    );
}

#[test]
fn csp_directives_apply_to_documents_only() {
    let engine = FilterEngine::build(
        vec![(
            "test".into(),
            "||example.com^$csp=script-src 'none'\n".into(),
        )],
        &[],
        None,
    );
    assert_eq!(
        engine.csp_directives(
            "https://example.com/",
            "https://example.com/",
            "document",
            "GET"
        ),
        Some("script-src 'none'".into())
    );
    assert_eq!(
        engine.csp_directives(
            "https://example.com/ads.js",
            "https://example.com/",
            "script",
            "GET"
        ),
        None
    );
}
