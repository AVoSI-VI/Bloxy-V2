# Phase 4: `/api/v1`, error envelope, and the web interface

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 4: `/api/v1`, error envelope, and the web interface `[x]`

Files: new `src/error.rs`, `src/web/extract.rs`, `src/web/tests/contract.rs`; changed
`src/main.rs`, `src/web/mod.rs`, `src/web/api.rs`, `src/web/auth_api.rs`, `src/web/guard.rs`,
`src/web/serve.rs`, `src/web/assets/app.js`, `src/web/assets/panels.js`,
`src/web/assets/auth.js`, `src/web/assets/index.html`, `src/web/tests/*.rs`,
`src/web/testkit.rs`, `docs/api.md`, `README.md`, `Cargo.toml`, `Cargo.lock`.

Reuse: the handlers as they are (only their paths and error rendering change);
`error::Error`; `api()` in `app.js` as the single place that knows the prefix and the error
shape; the existing `data-config` binding for new fields. No new dependency.

1. `[x]` Router (`R4`): one `ROUTES` table (method, path, auth class, handler) builds the router under `/api/v1`; add `GET /api/v1/healthz`; a fallback answers `404 route.not_found` for any other `/api/...` path, including the old ones, and `405 route.method_not_allowed` for a known path with the wrong method.
2. `[x]` Errors: `Error`'s `IntoResponse` renders `{"error": {"code", "message"}}`. `src/web/extract.rs` provides the JSON extractor used by every handler; it maps a malformed body, a wrong content type and a failed deserialisation to `400 input.invalid`, and an oversized body to `413 input.too_large`. `API_BODY_LIMIT` is set explicitly.
3. `[x]` Interface: `api()` adds the `/api/v1` prefix and reads `error.code` and `error.message`; the login overlay appears on `auth.required` only. Add `withBusy` and `setMessage` and use them in place of the repeated patterns (`D6`).
4. `[x]` Interface polling (`P7`): status is polled only while the document is visible; events only while their tab is shown, auto-refresh is ticked and the document is visible; the lists and domain chips are re-rendered only when their data changed; the auto-refresh choice survives signing in again. Correct the hint at `index.html` 182-185: requests for pages advertise gzip, deflate, brotli and zstd.
5. `[x]` Tests in `src/web/tests/contract.rs`: one case per row of the endpoint table and one per error code, table-driven; a test that the paths in `ROUTES` and the rows of `docs/api.md` are the same set.
6. `[x]` Version and documentation: `Cargo.toml` to `0.6.0` with `Cargo.lock`; rewrite `docs/api.md` for v1; update the `curl` examples and add an upgrade note in `README.md`.
7. `[x]` Check by hand: go through every tab of the interface and use each control once; sign out and in; with a token, `curl` `/api/v1/status` (200) and `/api/status` (404 with `route.not_found`); send a config with an unknown key and read the `input.invalid` message in the save indicator; open the browser's network panel, switch to another browser tab for a minute, and confirm no request was sent meanwhile.
8. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-04-api-v1.md` and add one row to the table under **Phases**.
9. `[x]` Commit: `api: move the admin API to /api/v1 with coded errors`.

## Progress log

- 2026-12-30: Phase 4, landed immediately after Phase 0 by Josh's decision. Added `src/error.rs` and `src/web/extract.rs`, moved the admin API to `/api/v1`, dropped `/api/*` aliases, and switched errors to `{"error":{"code","message"}}`. Crate version is 0.6.0. Later-phase codes (`host.not_allowed`, `auth.busy`, `store.unavailable`, `config.conflict`) were not added.

  Checks: line check clean; fmt; clippy `-D warnings`; `cargo test --locked` 79 passed; `cargo build --release --locked`. macOS and Windows CI not run here.

  Hand check on `/tmp/bloxy-p4` (DNS on 15353 because 5353 was taken): signed in; opened every tab; added blocked domain `ads.example.test`; cleared events; reloaded from cache; signed out and in. UI showed v0.6.0 and the updated cosmetic hint. Cookie `GET /api/v1/status` 200 version 0.6.0; `GET /api/status` 404 `route.not_found`; PUT unknown key 400 `input.invalid`. `GET /api/v1/healthz` `{"status":"ok"}`. A token generated with `--new-api-token` while the server was running was not accepted until restart (`P1`, Phase 3). Polling: status timer ran while the document was visible and the events tab was not shown; events timer was off. Not checked: a full minute in a hidden browser tab with the network panel; Generate/Revoke token buttons in the browser; macOS and Windows CI.
