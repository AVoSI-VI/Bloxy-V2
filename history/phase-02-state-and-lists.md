# Phase 2: shared state, host matching, stats, and lists

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 2: shared state, host matching, stats, and lists `[x]`

Files: changed `src/state.rs`, `src/domains.rs`, `src/stats.rs`, `src/lists.rs`, `src/dns.rs`,
`src/proxy/connect.rs`, `src/proxy/forward.rs`, `src/proxy/target.rs`, `src/proxy/mod.rs`,
`src/web/api.rs`, `src/web/guard.rs`, `src/web/auth_api.rs`, `src/web/serve.rs`, `src/main.rs`,
`src/config/validate.rs`, `src/web/assets/panels.js`, `src/web/assets/app.js`,
`src/web/testkit.rs`, `src/web/tests/`, `docs/api.md`, `docs/deploy.md`; new
`src/web/tests/config.rs`; removed leftover `src/config.rs`.

Reuse: `domains::normalise`, `DomainSet` and `suffixes` (for the bypass list and for
`edit_domain`); `AppState::set_config` becomes `update_config`; `lists::refresh` keeps its
shape with `buffered` in place of `buffer_unordered`; the two bypass tests move to the new
matcher unchanged. No new dependency or route.

1. `[x]` `B1`: `AppState` holds `RwLock<Arc<Config>>` and `config()` returns the `Arc`. Update every caller; none may clone the `Config` on a request path.
2. `[x]` `P2`, `P11`: `AppState::update_config` as designed, with the rebuild table; `put_config` and `edit_domain` call it; rebuilds are serialised by their own mutex; `reload` still rebuilds everything.
3. `[x]` `D3`: `edit_domain` uses `domains::normalise` and answers `400` for a host it rejects. `proxy.mitm_bypass` is compiled into an `Arc<DomainSet>` on `AppState` (leading dot trimmed first) and `host_matches_any` is deleted.
4. `[x]` `B5` (domain part): `normalise` returns `Cow<str>` and borrows when the input is already normal; `parse_domain_list` output goes into the set through an insert that does not normalise again.
5. `[x]` `B2` (stats part): `Stats::record_allowed(source)` and `Stats::record_blocked(source, ip, target, reason)`; callers stop building strings for allowed requests. The event JSON is unchanged.
6. `[x]` `S10`, `B6`: `fetch_one` reads the body with `Response::chunk()` and stops with an error once `limits.list_max_bytes` is passed; list reads for a rebuild, list writes and config saves go through the store inside `spawn_blocking`.
7. `[x]` `P2` (lists): `refresh` keeps order with `buffered`, so the URL map goes; the last refresh error of each URL is kept on `AppState` until that URL refreshes successfully or leaves the config, and `statuses` merges it in. In `panels.js`, a list row finds its config entry by URL at click time, through one `listSources(section)` helper (`D6`).
8. `[x]` Tests: 50 concurrent `POST /api/domains` adds all survive; a rebuild-plan test per row of the table, using the test-only rebuild counter (toggling `auth_required` rebuilds nothing); an invalid domain is `400` and not saved; a duplicate list URL is `400`; a refresh error is still reported after a later config save; a list body over the cap fails without being buffered whole (local test server, small cap); router tests for `GET` and `PUT /api/config`, `/api/reload`, `/api/events`.
9. `[x]` Documentation: `docs/api.md` (the new `400` cases), `docs/deploy.md`; update **Implementation notes** here if the rebuild table changed.
10. `[x]` Check by hand: with the default lists loaded, add a blocked domain in the interface and confirm the log shows a domain-set rebuild only and the save returns in well under a second; untick "Require a password" and confirm no rebuild is logged; `dig` a name under the new domain and get `0.0.0.0`; add the same list URL twice and see the error message.
11. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-02-state-and-lists.md` and add one row to the table under **Phases**.
12. `[x]` Commit: `state: shared config, serialised updates, partial rebuilds, one host matcher`.

## Progress log

- 2026-12-30: Phase 2. `AppState` now holds `Arc<Config>` and serialises updates through
  `update_config`. Rebuilds follow the table: a blocked-domain save rebuilds only the domain
  set. Bypass matching uses a compiled `DomainSet`. List downloads stop at
  `limits.list_max_bytes` while reading chunks, and refresh errors survive a later config
  save. Josh widened the phase to `src/proxy/mod.rs`, `src/web/serve.rs`,
  `src/config/validate.rs`, `src/web/mod.rs`/`app.js`, and deletion of leftover
  `src/config.rs`, and kept the startup exception for invalid stored domain and bypass
  entries. A failed list-add no longer leaves a duplicate URL in the in-memory config or
  hides the error behind "Lists updated".

  Checks: `scripts/check-lines.sh` clean; `cargo fmt --all -- --check`; `cargo clippy
  --all-targets --locked -- -D warnings`; `cargo test --locked` 120 passed; `cargo build
  --release --locked`. macOS and Windows CI not run here.

  After the phase, files at 300 lines or above: `index.html` 411, `style.css` 408,
  `history/auth-plan.md` 375, `app.js` 373, `src/config/validate.rs` 372,
  `src/store/fs.rs` 357, `src/web/tests/config.rs` 348, `src/dns.rs` 338,
  `src/web/tests/contract.rs` 324, `src/filter.rs` 302. `src/state.rs` is 462.

  Hand check on `/tmp/bloxy-p2` with DNS on 15353 because 5353 was taken: `--update-lists`
  loaded the default lists. Adding `phase2-handcheck.test` by API returned in 0.030 s and
  logged only `domain set rebuilt blocked_domains=85370`. Adding `ui-handcheck.test` in the
  interface logged only a domain-set rebuild and `dig` returned `0.0.0.0`. Setting
  `auth_required` to false returned in 0.007 s and logged no rebuild. Adding the uBO filters
  URL a second time showed `Save failed: filtering.lists contains the same URL more than
  once`. Not checked: macOS and Windows CI; signing in through the browser login form.
