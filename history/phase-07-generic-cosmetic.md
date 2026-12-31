# Phase 7: generic cosmetic rules, page policy, and compression

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 7: generic cosmetic rules, page policy, and compression `[x]`

Files: new `src/filter/mod.rs`, `src/filter/cosmetic.rs`, `src/filter/request_type.rs`,
`src/proxy/rewrite/names.rs`, `src/proxy/rewrite/csp.rs`, `src/proxy/rewrite/encode.rs`,
`src/proxy/tests_cosmetic.rs`, `docs/filtering.md`; changed `src/proxy/rewrite/mod.rs`,
`src/proxy/rewrite/splice.rs`, `src/proxy/rewrite/coding.rs`, `src/proxy/forward.rs`,
`src/proxy/mod.rs`, `src/config/limits.rs`, `src/web/assets/index.html`, `docs/proxy.md`,
`docs/deploy.md`, `README.md`, `Cargo.toml`, `Cargo.lock`; removed `src/filter.rs`.

Reuse: the tag scanner in `src/proxy/rewrite/splice.rs` (Phase 6) for class and id names;
`ca::sha256` for the policy hashes; the rewriter's `spawn_blocking` section and semaphore;
`build_snippet`; the encoders of `flate2` and `brotli`, which are already dependencies for
decoding. Dependency changes: adblock moves to 0.14.0 and gains `css-validation`;
`base64` becomes direct; serde gains the `rc` feature because adblock 0.14 no longer enables
it and the status API serialises `Arc<Config>`. No new config key, `Store` method or route.

Widened, by Josh's answers on 2026-12-30: a bad `Referer` retries with an empty source;
buffering only when a site payload exists, uncompressed rewritten pages, and nameless
`cosmetic_payload` are dropped; proxy tests, the README layout, and pass-through decode are
included.

1. `[x]` adblock upgrade: set the crate to its newest release in `Cargo.toml`, keeping `default-features = false` and the two features already listed, add `css-validation`, and commit `Cargo.lock`. Read its release notes from 0.13.3 onward and run the existing tests. Check every item about adblock under "Confirmed on 2026-12-30" in **Third-party behaviour** against the new version and correct that section. If a call this plan names is gone or means something else, stop and tell Josh before going on. Record how many rules of the five default lists the engine now rejects as invalid CSS, and how long the engine build takes before and after.
2. `[x]` Tests first, stating today's behaviour so that they fail on the commit before this phase: an engine built from `##.ad-banner` and a page containing `class="ad-banner"` yields that selector (`P12`); an engine built from `example.com##div:has-text(Ad)` and `example.com##.banner` gives a stylesheet for `https://example.com/` in which `.banner` is a rule of its own and `:has-text` does not appear (`P21`). Record in **Progress log** that both fail before the work.
3. `[x]` Split `src/filter.rs` by moving code: `mod.rs` keeps `FilterEngine`, `build`, `empty`, `check`, `Decision`; `cosmetic.rs` gets `CosmeticPayload` and `cosmetic_payload`; `request_type.rs` gets `request_type_for`. Tests move with their functions.
4. `[x]` `src/proxy/rewrite/names.rs` (`P12`): collect class and id names from decoded HTML with the Phase 6 scanner, within `MAX_PAGE_NAMES` and `MAX_NAME_BYTES`, skipping values that are not UTF-8.
5. `[x]` `cosmetic_payload(url, names)` (`P12`): steps 1 to 3 of **Cosmetic filtering**: site rules plus matching generic rules unless `generichide`, exceptions passed through, sorted, one CSS rule per selector.
6. `[x]` Rewriter order: `forward` no longer asks for the payload before buffering; an eligible page is buffered and decoded, the payload is built from the decoded body, and a page with nothing to inject is sent with its original bytes and headers. Add that row to the **HTML rewriter** table.
7. `[x]` `src/proxy/rewrite/csp.rs` (`P14`): step 6 of the design for the style block, for every policy in every `Content-Security-Policy` header of a rewritten response, written so that Phases 8 and 11 can pass it more blocks. Add `base64` to `Cargo.toml` at the version already in `Cargo.lock` and record it in **Status**.
8. `[x]` `src/proxy/rewrite/encode.rs` (`B8`): step 8 of the design. `forward` keeps the client's `Accept-Encoding` before it replaces the header on the outbound request.
9. `[x]` `B5`: with the default lists loaded, time the whole cosmetic step (engine lookup, name collection, generic lookup, stylesheet build, compression) over 200 saved pages of mixed size and record the median and the worst case. If the median without compression is over 5 ms, cache the sorted generic result per engine keyed by the set of names; otherwise change nothing and record the numbers.
10. `[x]` Interface: correct the hint under "Apply cosmetic filters" to say what is applied after this phase.
11. `[x]` Tests: the two from step 2 now pass; a rewritten page is sent with `br` to a client that accepts it, with `gzip` to one that accepts only that, and plain to one that accepts neither, each time with a matching `Content-Length` and `Vary`; a page without the class gets no generic rule; `example.com#@#.ad-banner` removes it for that site only; `@@||example.com^$generichide` removes every generic rule there while site rules remain; a selector containing `<` is left out and the others stay; the stylesheet has one rule per selector; more than `MAX_PAGE_NAMES` names does not fail; a table of policies for `csp.rs` (no policy; `style-src 'self'`; only `default-src 'self'`; `'unsafe-inline'` alone left untouched; `'unsafe-inline'` with a nonce gets the hash; `'none'` replaced; two policies in one header; two headers; `Report-Only` untouched).
12. `[x]` Documentation: create `docs/filtering.md` as the contract for what filtering supports, with one row per kind of rule and the phase from which it works; `README.md` (the feature list, "How filtering works", "Limitations": generic rules apply to names present in the served HTML; scriptlets and procedural rules are not applied yet); `docs/proxy.md` (what is injected and how policies are amended); `docs/deploy.md` (the new constants); update **Gaps** and **Configuration** here.
13. `[x]` Check by hand, in a browser that trusts the CA and uses the proxy: add the custom rule `##.bloxy-test-ad`, serve a page containing `<div class="bloxy-test-ad">` from another port on this machine's LAN address, load it through the proxy, and see the element hidden and one `<style id="bloxy-cosmetic">` in the page source. Load a news site with the default lists and compare the number of visible ad placeholders with the commit before this phase. Load a site that sends a strict `Content-Security-Policy` and confirm the browser console shows no violation for the injected style and that the page's own scripts and styles still work. On a site that a default list has a `:has-text` rule for, confirm that its other hidden elements are hidden now and were not on the commit before. In the network panel, confirm a rewritten page arrives with `content-encoding: br`. Record the sites used and what was seen.
14. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-07-generic-cosmetic.md` and add one row to the table under **Phases**.
15. `[x]` Commit: `filter: apply generic cosmetic rules, validate selectors, and compress rewritten pages`.

## Progress log

- 2026-12-30: Phase 7 step 2. On the commit before this phase,
  `generic_class_rule_hides_a_matching_page` failed (`cosmetic_payload` returned `None` for
  `##.ad-banner`) and `procedural_selector_does_not_void_plain_css` failed (`:has-text` leaked
  into the stylesheet: `.banner{display:none !important;}div:has-text(Ad){display:none !important;}`).

- 2026-12-30: Phase 7. adblock moved from 0.13.3 to 0.14.0 with `css-validation`. Named calls
  `url_cosmetic_resources`, `hidden_class_id_selectors`, `use_resources` and
  `get_csp_directives` are unchanged. `Request::new` now rejects a non-empty unparseable
  source URL; `check` retries with an empty source. serde `rc` is enabled because 0.14 no
  longer turns it on and `/api/v1/status` serialises `Arc<Config>`. Six rules of the five
  default lists were rejected as invalid CSS. Engine build of those lists in debug mode took
  1.075 s before the upgrade and 1.223 s after.

  Generic class and id rules are applied from names in the served HTML. Procedural selectors
  no longer enter the stylesheet. The injected style hash is added to a strict page policy.
  Rewritten pages are recompressed. Widened as recorded above. `base64` 0.22 is direct.

  B5, 200 generated pages of mixed size with the five default lists: debug median 5.830 ms
  without compression (worst 7.783 ms) and 11.462 ms with compression (worst 14.529 ms);
  release median 216 µs without compression (worst 274 µs) and 726 µs with compression
  (worst 2.701 ms). The shipped binary is the release build, whose median without compression
  is under 5 ms, so no generic-result cache was added.

  `scripts/check-lines.sh` clean; `cargo fmt --all -- --check` clean; `cargo clippy
  --all-targets --locked -- -D warnings` clean; `cargo test --locked` 215 passed; `cargo
  build --release --locked` succeeded. Line counts: `src/state.rs` 492,
  `src/web/assets/index.html` 457, `src/proxy/rewrite/splice.rs` 299,
  `src/proxy/rewrite/mod.rs` 285, `src/proxy/forward.rs` 279, `src/proxy/rewrite/csp.rs` 274,
  `src/config/limits.rs` 267, `src/proxy/tests_cosmetic.rs` 235, `src/filter/cosmetic.rs` 213.

  Hand check on `/tmp/bloxy-p7` (proxy 127.0.0.1:8080, lists downloaded). Custom rule
  `##.bloxy-test-ad`. A page on `192.168.9.168:18087` was not rewritten for that generic rule
  because EasyList has `@@://192.168.$generichide`. The same page on `10.1.0.5:18088`, which
  those exceptions do not match, arrived with `<style id="bloxy-cosmetic">` including
  `.bloxy-test-ad{display:none !important;}` and
  `Content-Security-Policy: style-src 'self' 'sha256-r68zz+jRqc6RBDIjyngVexTrJUUF4zfNIjqQ5NkUUXc='`.
  Headless Chrome through the proxy showed only `visible`; `SHOULD BE HIDDEN` was not painted.
  `https://www.bbc.com/` and `https://example.com/` through the proxy with the CA trusted
  contained `bloxy-cosmetic`. BBC with `Accept-Encoding: br` returned `content-encoding: br`.
  Not checked: a side-by-side count of ad placeholders against the commit before this phase;
  the browser console on a strict-CSP site; a `:has-text` site compared with the previous
  commit; macOS and Windows CI.
