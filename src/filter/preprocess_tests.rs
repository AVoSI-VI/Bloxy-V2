use super::*;

#[test]
fn directive_table() {
    let cases: &[(&str, &str, &str, usize, &[&str])] = &[
        ("true", "!#if ext_ublock\nA\n!#endif\n", "A\n", 2, &[]),
        ("known false", "!#if env_firefox\nA\n!#endif\n", "", 3, &[]),
        ("negated", "!#if !env_firefox\nA\n!#endif\n", "A\n", 2, &[]),
        (
            "and",
            "!#if ext_ublock && env_chromium\nA\n!#endif\n",
            "A\n",
            2,
            &[],
        ),
        (
            "or",
            "!#if env_firefox || env_chromium\nA\n!#endif\n",
            "A\n",
            2,
            &[],
        ),
        (
            "parentheses",
            "!#if (ext_ublock && !env_firefox)\nA\n!#endif\n",
            "A\n",
            2,
            &[],
        ),
        (
            "else",
            "!#if ext_ublock\nA\n!#else\nB\n!#endif\n",
            "A\n",
            4,
            &[],
        ),
        (
            "nested",
            "!#if ext_ublock\n!#if env_firefox\nA\n!#else\nB\n!#endif\nC\n!#endif\n",
            "B\nC\n",
            6,
            &[],
        ),
        (
            "unknown keeps both",
            "!#if future_token\nA\n!#else\nB\n!#endif\n",
            "A\nB\n",
            3,
            &["future_token"],
        ),
        ("unmatched endif", "A\n!#endif\nB\n", "A\nB\n", 1, &[]),
        ("open at EOF", "!#if ext_ublock\nA\n", "A\n", 1, &[]),
        ("false token", "!#if false\nA\n!#endif\n", "", 3, &[]),
        (
            "firefox else",
            "!#if env_firefox\nA\n!#else\nB\n!#endif\n",
            "B\n",
            4,
            &[],
        ),
        (
            "unknown capability",
            "!#if cap_future\nA\n!#else\nB\n!#endif\n",
            "B\n",
            4,
            &[],
        ),
    ];

    for &(name, input, expected, removed, unknown) in cases {
        let result = preprocess(input, &TokenTable::phase9());
        assert_eq!(result.text, expected, "{}", name);
        assert_eq!(result.lines_removed, removed, "{}", name);
        assert_eq!(
            result
                .unknown_tokens
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            unknown.to_vec(),
            "{}",
            name
        );
    }
}

#[test]
fn unknown_tokens_are_unique_and_ordered() {
    let result = preprocess(
        "!#if z_unknown && cap_future\nA\n!#endif\n!#if a_unknown || z_unknown\nB\n!#endif\n",
        &TokenTable::phase9(),
    );
    assert_eq!(result.text, "A\nB\n");
    assert_eq!(
        result
            .unknown_tokens
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["z_unknown", "a_unknown"]
    );
}

#[test]
fn preserves_crlf() {
    let result = preprocess("!#if ext_ublock\r\nA\r\n!#endif\r\n", &TokenTable::phase9());
    assert_eq!(result.text, "A\r\n");
    assert_eq!(result.lines_removed, 2);
}

#[test]
fn firefox_branch_is_dropped_and_else_is_kept() {
    let engine = crate::filter::FilterEngine::build(
        vec![(
            "test".into(),
            "!#if env_firefox\n||firefox-only.example^\n!#else\n||chromium-else.example^\n!#endif\n"
                .into(),
        )],
        &[],
        None,
    );
    assert_eq!(
        engine.check(
            "https://firefox-only.example/x",
            "https://news.example/",
            "image",
            "GET"
        ),
        crate::filter::Decision::Allow
    );
    assert!(matches!(
        engine.check(
            "https://chromium-else.example/x",
            "https://news.example/",
            "image",
            "GET"
        ),
        crate::filter::Decision::Block { .. }
    ));
}

#[test]
fn custom_rules_inside_if_false_are_not_applied() {
    let engine = crate::filter::FilterEngine::build(
        Vec::<(String, String)>::new(),
        &[
            "!#if false".into(),
            "||hidden.example^".into(),
            "!#endif".into(),
        ],
        None,
    );
    assert_eq!(
        engine.check(
            "https://hidden.example/x",
            "https://news.example/",
            "image",
            "GET"
        ),
        crate::filter::Decision::Allow
    );
}
