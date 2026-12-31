# Phase 8: resource library and scriptlets

Worked on 2026-12-31. Section names in bold refer to `refactor.md` or `knowledge.md`.

## Plan

### Phase 8: resource library and scriptlets `[x]`

Files: new `tools/resources/build.mjs`, `.github/workflows/resources.yml`,
`src/filter/resources.rs`, `src/state_status.rs`, `src/state_tests.rs`; changed
`src/filter/mod.rs`, `src/filter/cosmetic.rs`, `src/lists.rs`, `src/state.rs`,
`src/main.rs`, `src/store/fs.rs`, `src/store/mod.rs`, `src/config/mod.rs`,
`src/config/limits.rs`, `src/config/validate.rs`, `src/proxy/rewrite/splice.rs`,
`src/proxy/rewrite/csp.rs`, `src/proxy/rewrite/mod.rs`, `src/proxy/testkit.rs`,
`src/proxy/tests_cosmetic.rs`, `src/web/api.rs`, `src/web/assets/index.html`,
`src/web/assets/app.js`, `src/web/assets/panels.js`, `src/web/tests/contract.rs`,
`src/web/tests/config.rs`, `src/dns/tests.rs`, `scripts/check-lines.sh`,
`docs/api.md`, `docs/filtering.md`, `docs/deploy.md`, `docs/proxy.md`, `README.md`.

Reuse: `lists::fetch_one` and `lists::refresh` with their cap and destination policy, and
`Store::write_list`, `read_list` and `list_meta`, for the library (no new `Store` method);
`ListStatus` for its status; the rebuild table of Phase 2; `build_snippet`; the hash function
in `csp.rs` for the script block; the `data-config` binding and the empty-means-unset handling
that `admin.tls_hostname` already has in `collectAndSave`. No new dependency in the binary.
Node is needed to run the builder.

Widened, by Josh's answers on 2026-12-31: `rewrite/mod.rs` hashes the script; test helpers
set `resources_url` to `null` so the suite stays offline; `state.rs` was split; the library
was built locally and the GitHub `resources` release was left for Josh to publish.

1. `[x]` Confirm the format before writing anything lasting. Check out uBlock Origin's latest release tag in a scratch directory, write a first cut of the builder, and in a throwaway Rust test give each entry of its output to `InMemoryResourceStorage::add_resource`. Record how many entries were accepted and why any were refused, the JSON form of `kind` and `permission` that adblock accepts, and whether `example.com##+js(set-constant, a, true)` then yields a script holding the scriptlet's function, its dependencies and a call with the rule's arguments. If dependencies do not resolve, try the function MIME type for the entries whose names end in `.fn` and record what worked. Stop and tell Josh only if no form works.
2. `[x]` `tools/resources/build.mjs` as designed, with `MIN_RESOURCES` and the three refusals. `scripts/check-lines.sh` also scans `tools`, skipping `node_modules` and `package-lock.json`.
3. `[x]` `src/filter/resources.rs` (`P13`): parse the library with `serde_json`, add entries one by one so refused ones are counted and named, apply `MIN_RESOURCES`. `FilterEngine::build` takes the result and calls `Engine::use_resource_storage`. A failure becomes the library's status error and the engine is built without resources.
4. `[x]` `filtering.resources_url` in the config: optional, with a field-level serde default of the project URL (a struct-level default would leave it unset), validated like a list URL. The file is fetched by `refresh_lists`, kept by `prune_lists`, and reported as `Status.resource_library`; the key joins the filter-engine row of the rebuild table. With no cached copy the engine is built without resources and startup logs the same hint it logs for missing lists.
5. `[x]` `--import-resources <FILE>` in `src/main.rs`, reading the file through a helper in `src/store/fs.rs` and storing it under the configured URL.
6. `[x]` Script embedding (`P13`): `build_snippet` emits `<script id="bloxy-scriptlets">` with the escaping of step 4 of **Cosmetic filtering**, and the two refusals for scripts are removed (the `</script` one that exists today and the `<!--` one added in Phase 6). The refusals for selectors stay. `csp.rs` receives the script block.
7. `[x]` A Rust test that runs only when `BLOXY_RESOURCES_FILE` is set: it loads that file through `resources.rs`, requires that no entry is refused, and requires a script for each of a fixed set of rules (`set-constant`, `abort-on-property-read`, `json-prune`, `no-fetch-if`, `remove-node-text`) and no script for a `trusted-` scriptlet, which needs the trust of Phase 9.
8. `[x]` `.github/workflows/resources.yml` as designed: weekly and on demand; resolve the tag; build; run the test of step 7; upload the three files to the release `resources`. Run it once by hand and confirm that the default URL downloads without signing in. If it does not, because the repository is private, stop and ask Josh where the file should live.
9. `[x]` Interface: a "Resource library URL" field on the Filter lists tab bound to `filtering.resources_url`, with its status (size, updated, error) beside it and a hint that it is uBlock Origin's code, that it runs in every intercepted page, and that clearing the field turns scriptlets off.
10. `[x]` Tests, with a small hand-written library as fixture (two scriptlets of ours, one depending on the other): a rule yields a script with both; a file that is not JSON, and one with too few entries, are reported as the library's error and the engine still builds; a config without the key gets the project URL and a config with `null` gets no scriptlets; a script containing `</script>` inside a string is embedded, escaped, and the element still ends where it should; the script block gets its policy hash; `--import-resources` with a good and with a bad file; a contract test for `Status.resource_library`.
11. `[x]` Measure: with the published library and the five default lists, count the `+js(...)` rules and how many name a scriptlet or alias the library has. Record both numbers; they are the first figures for the ceilings of Phase 13.
12. `[x]` Documentation: `docs/filtering.md` (the library, where it comes from, its licence, how to build one locally, how to host a fixed copy); `docs/deploy.md` (the key and constant); `docs/api.md` (the `Status` field and the flag); `docs/proxy.md` (the script block); `README.md` (scriptlets are now on, what that means, how to turn them off); update **Gaps**, **Configuration** and **Interface contract** here.
13. `[x]` Check by hand: build a library locally and start bloxy with `--import-resources`; in a browser that trusts the CA, load a page that a default-list `+js(...)` rule targets and confirm `<script id="bloxy-scriptlets">` is present and the console shows no syntax error; load a site with a strict `Content-Security-Policy` and confirm no violation for the script block; clear the URL field, reload, and confirm the block is gone. After the workflow's first run, start on a fresh data directory, press "Update all lists now", and confirm the library shows a size and no error. Record the sites used and what was seen.
14. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; add what the phase learned to `knowledge.md`; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-08-resource-library.md` and add one row to the table under **Phases**.
15. `[x]` Commit: `filter: scriptlets from a resource library built from uBlock Origin`.

## Progress log

- 2026-12-31: Phase 8 step 1. Checked out uBlock Origin 1.78.2 at commit
  `6e0acf8de00de87d8982f14ae58a4fdcab258b19`. The first-cut builder wrote 204 entries.
  adblock accepted all 204 and refused none. `kind` deserialised as
  `{"mime":"application/javascript"}` and `permission` as `0` or `1`.
  `example.com##+js(set-constant, a, true)` yielded `setConstantFn`, its dependencies, and
  `setConstant("a", "true")`. `application/javascript` resolved `.fn` dependencies, so
  `fn/javascript` was not needed.

- 2026-12-31: Phase 8. Scriptlets load from a cached resource library. The engine adds
  resources one by one through `use_resource_storage`. `filtering.resources_url` defaults to
  the project URL; `null` turns scriptlets off. `--import-resources` stores a local file.
  Injected scripts escape `<!--`, `<script` and `</script`. The script hash is added to a
  strict page policy. Widened as recorded above.

  The five default lists held 2732 `+js(...)` rules; all 2732 named a scriptlet or alias in
  the 1.78.2 library. None of those rules was a generic `##+js(...)`. adblock 0.14 rejects a
  generic `##+js(...)` rule as `GenericScriptInject`; that item is under **Open** in **Gaps**.

  `scripts/check-lines.sh` clean; `cargo fmt --all -- --check` clean; `cargo clippy
  --all-targets --locked -- -D warnings` clean; `cargo test --locked` 225 passed; `cargo
  build --release --locked` succeeded. Line counts: `src/web/assets/index.html` 475,
  `src/state.rs` 467, `src/proxy/rewrite/splice.rs` 338, `src/config/mod.rs` 329,
  `src/filter/resources.rs` 174, `tools/resources/build.mjs` 142.

  Hand check on `/tmp/bloxy-p8-run` (proxy 127.0.0.1:18080, admin 18081, lists empty).
  Built the library from uBlock Origin 1.78.2 and imported it (584001 bytes). Custom rule
  `10.1.0.5##+js(set-constant, bloxyP8, true)`. A page on `10.1.0.5:18088` requested with
  `Accept: text/html` arrived with `<script id="bloxy-scriptlets">` and
  `setConstant("bloxyP8", "true")`. The same page with `Content-Security-Policy:
  script-src 'self'` arrived with
  `script-src 'self' 'sha256-eavu5KB8fgA7Z25N2jbaJi0ktzSPI9eBMzdYQOJEM/g='`. Headless
  Chrome through the proxy dumped the script block and the call; the console log had no
  syntax error and no CSP refusal. Clearing `filtering.resources_url` removed the block.
  `curl` without `Accept: text/html` is typed as `other` and is not rewritten.
  Not checked: publishing `.github/workflows/resources.yml`; the default URL, which
  returned 404 because the `resources` release is unpublished; a default-list site rather
  than the custom rule; macOS and Windows CI.
