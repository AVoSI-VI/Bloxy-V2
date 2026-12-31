# Phase 1: clock, error type, config module, and the Store seam

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 1: clock, error type, config module, and the Store seam `[x]`

Files: new `src/clock.rs`, `src/config/mod.rs`, `src/config/limits.rs`,
`src/config/validate.rs`, `src/store/mod.rs`, `src/store/fs.rs`, `src/store/mem.rs`,
`src/store/contract.rs`; changed `src/main.rs`, `src/state.rs`, `src/auth/mod.rs`,
`src/auth/cli.rs`, `src/auth/session.rs`, `src/auth/lockout.rs`, `src/lists.rs`, `src/ca.rs`,
`src/stats.rs`, `src/error.rs`, `src/domains.rs`, `src/dns.rs`, `src/proxy/forward.rs`,
`src/proxy/rewrite/mod.rs`, `src/proxy/rewrite/coding.rs`, `src/web/api.rs`,
`src/web/auth_api.rs`, `src/web/guard.rs`, `src/web/mod.rs`, `src/web/serve.rs`,
`src/web/testkit.rs`, `src/web/tests/contract.rs`, `src/web/tests/credentials.rs`,
`src/web/tests/gate.rs`, `docs/api.md`, `docs/deploy.md`, `README.md`; removed
`src/config.rs`.

Reuse: `config::write_json_atomic` becomes the body of `FsStore::write_atomic`; `Paths` moves
into `src/store/fs.rs` and stops being public, keeping `cached_list`'s hash; `Config::load`'s
byte-order-mark handling; `ca::write_private_key` is deleted in favour of `write_atomic`;
existing `error::Error` gains `StoreError` converting into `store.unavailable` and keeps the
coded envelope from Phase 4; the `*_at(now)` functions in `session.rs` and `lockout.rs`
become the only implementations, fed by the clock; `AppState::for_tests`; `thiserror` and
`url`, already in `Cargo.toml`. No new dependency and no route change.

1. `[x]` `src/clock.rs` (`R6`): `Clock` with `now() -> Instant` and `now_utc() -> OffsetDateTime`, `SystemClock`, test-only `ManualClock` with `advance`, and `rfc3339(OffsetDateTime)` (`D7`). Give it to `session::Store`, `lockout::Tracker`, `Stats`, `AppState.started`, the list timestamps and certificate validity in `src/ca.rs`. Replace the elapsed-time assertion in the credentials test with a manual clock.
2. `[x]` `src/error.rs` (`R4`): add any missing kinds from the error-code table and `StoreError` converting into `store.unavailable`. Keep the Phase 4 rendering `{"error": {"code", "message"}}`. Do not restore the string envelope.
3. `[x]` `src/config/` (`R5`): move the schema to `mod.rs`; add `LimitsConfig` as `Config.limits` with serde defaults equal to the constants it replaces (the Phase 1 rows of **Configuration**); move the `build` constants to `limits.rs`; add `Config::list_sources()` (`D7`) and use it in `src/main.rs` and `src/state.rs`. Consumers take their limits at construction. Fix the stale doc comment on `cosmetic_filtering` (`P7`).
4. `[x]` `Config::validate` (`P7`, `P9`) in `validate.rs` with the rules under **Config validation**, using the `url` crate for list URLs. Call it on startup and in `put_config` and `edit_domain`.
5. `[x]` `src/store/` (`R3`, `D2`, `S5`, `P8`): the trait as specified; `FsStore` with `write_atomic` (unique temp name, 0600 at creation for secrets on Unix, `sync_all`, rename), directory creation with `ca/` at 0700, removal of stale temp files and tightening of existing secret files at open, and `load_ca` failing when exactly one CA file exists; `MemStore`.
6. `[x]` `src/store/contract.rs`: one generic suite run against `MemStore` and against `FsStore` on a temporary directory, with a case for every trait method: round trip, missing state, replace, list write then read then meta then prune, revision changes on every credentials save, half-present CA is an error. `FsStore` alone: secret files are 0600 from creation (Unix), no temp file remains after a write, and a 0.5.0-style directory (fixture written with the old file names) loads.
7. `[x]` Wire it: `main` builds `FsStore` from `--data-dir`; `AppState::new(store, clock)`; `CertAuthority::load_or_create`, `lists::*`, `Credentials` and `auth::cli` take the store; `AppState::for_tests()` uses `MemStore` and `ManualClock`; `state.paths` is removed and log lines use `store.describe()`. After this step `rg "std::fs" src --glob '!src/store/**'` finds nothing.
8. `[x]` Tests: one per validation rule; session and lockout tests driven by `ManualClock`; a table test that every error kind has a unique code and that each code appears in `docs/api.md` (read with `include_str!`).
9. `[x]` Documentation: `docs/deploy.md` gets the `limits` rows, file modes and the Windows note; `README.md` mentions `limits` and the CA-file error; update **Data model**, **Configuration** and **Gaps** here.
10. `[x]` Check by hand: copy a data directory made by the previous commit, start bloxy on it, and confirm the CA fingerprint in the log is unchanged and no list is downloaded again. On a fresh directory set a password and run `stat -c '%a' data/admin-auth.json data/ca/bloxy-ca.key data/ca` (expect `600 600 700`). Delete `data/ca/bloxy-ca.key` and start: expect an error naming the file and an untouched `bloxy-ca.crt`. Put `"upstream_timeout_ms": 0` in `config.json` and start: expect an error naming the key.
11. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-01-core-seams.md` and add one row to the table under **Phases**.
12. `[x]` Commit: `core: clock, error type, config limits and validation, Store seam`.

## Progress log

- 2026-12-30: Phase 1. Added `Clock`, split `config` into a module with `LimitsConfig` and
  `Config::validate`, and moved every persistent read and write behind `Store`. `FsStore`
  writes atomically with a unique temp name, `sync_all`, and Unix modes 0600/0700.
  `credentials_revision` hashes file contents, by Josh's decision, instead of mtime plus
  length. Startup refuses invalid configs except bad domain and bypass entries. A half-present
  CA is an error. Widened the phase to `src/domains.rs`, rewrite coding, DNS buffer constant,
  and the web tests, also by Josh's decision. `spawn_blocking` around store I/O stays in
  Phase 2. The credentials test no longer asserts elapsed time: Tokio `test-util` is not
  enabled, so the 500 ms delay still sleeps for real and the test checks the 401 and that the
  default delay is 500 ms.

  Checks: `scripts/check-lines.sh` clean; `cargo fmt --all -- --check`; `cargo clippy
  --all-targets --locked -- -D warnings`; `cargo test --locked` 109 passed; `cargo test
  --locked store::` 9 passed; `cargo build --release --locked`. `rg "std::fs" src --glob
  '!src/store/**'` found nothing. macOS and Windows CI not run here.

  After the phase, files at 300 lines or above: `index.html` 411, `style.css` 408,
  `history/auth-plan.md` 375, `src/config/validate.rs` 372, `app.js` 364, `src/store/fs.rs`
  357, `src/dns.rs` 348, `src/web/tests/contract.rs` 324, `src/filter.rs` 302.

  Hand check: built the previous commit (`4d3d380`) and started it on `/tmp/bloxy-p1-prev`
  with `--update-lists`. DNS bind on 5353 failed because libvirt dnsmasq already held the
  port, but the CA and six cached lists were written. Copied that directory to
  `/tmp/bloxy-p1-upgrade`, moved listen ports to 18080/15353/18081, and started the Phase 1
  binary. Log fingerprint `25:04:d5:35:81:30:1b:1e:40:8c:9e:c3:fa:f3:ad:46:ef:40:dc:d6:70:10:62:a0:ac:08:e7:31:77:9e:e2:fc`
  matched the previous run; cache file names, sizes and mtimes were unchanged; no list was
  downloaded. Fresh directory `/tmp/bloxy-p1-fresh2`: first start created the CA, then
  `--set-admin-password`; `stat -c '%a'` printed `600`, `600`, `700` for
  `admin-auth.json`, `ca/bloxy-ca.key` and `ca`. Deleted `bloxy-ca.key` and started:
  `CA is incomplete: /tmp/bloxy-p1-half/ca/bloxy-ca.key is missing`; the cert bytes were
  unchanged and the key stayed absent. `"upstream_timeout_ms": 0` failed with
  `dns.upstream_timeout_ms must be between 1 and 60000`. Not checked: macOS and Windows CI;
  a browser pass of the admin interface.
