# Phase 0: scaffolding, CI gates, and file splits

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 0: scaffolding, CI gates, and file splits `[x]`

Files: new `scripts/check-lines.sh`, `.github/workflows/ci.yml`, `docs/api.md`,
`docs/deploy.md`, `docs/proxy.md`, `docs/dns.md`, `history/plan-log.md`, `history/auth-plan.md`,
`src/testkit.rs`, `src/web/testkit.rs`, `src/web/assets.rs`, `src/web/tests/mod.rs`,
`src/web/tests/gate.rs`, `src/web/tests/credentials.rs`, `src/proxy/body.rs`,
`src/proxy/headers.rs`, `src/proxy/target.rs`, `src/proxy/connect.rs`, `src/proxy/forward.rs`,
`src/proxy/rewrite/mod.rs`, `src/proxy/rewrite/coding.rs`, `src/proxy/rewrite/splice.rs`;
changed `.github/workflows/release.yml`, `.gitignore`, `README.md`, `src/main.rs`,
`src/proxy/mod.rs`, `src/web/mod.rs`, `src/web/auth_api.rs`, `src/web/serve.rs`, `src/ca.rs`;
removed `src/proxy/rewrite.rs`, `AUTH.md`.

Reuse: the reference `check-lines.sh` at the end of `EXTMPLT.md`; the section comments already
in `src/proxy/mod.rs` as split lines; the test helpers in `src/web/auth_api.rs` 223-301 (the
fuller copy) as the body of the testkit. No new dependency, route, or behaviour.

1. `[x]` Baseline. Run `cargo test --locked`, `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings` and `wc -l` on every file in **Line budget**. Record versions (`rustc --version`, `cargo --version`), pass and fail counts, and the measured line counts in **Progress log**; correct **Status** and **Line budget** where they differ. Fix formatting and lint findings without changing behaviour; where a lint fix would change behaviour, add `#[allow(...)]` with a one-line reason and log it.
2. `[x]` `scripts/check-lines.sh` (`R1`): adapt the reference script. Scan `src`, `scripts`, `docs`, `history`, `.github`. Skip `refactor.md`, `EXTMPLT.md`, `Cargo.lock`, `target/`. Print `E|path|lines` and exit 1 at 1000, `W|path|lines` at 500.
3. `[x]` CI (`R1`): `ci.yml` runs on every push and pull request: the line check and `cargo fmt --all -- --check` on Linux; `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` on the same three-platform matrix `release.yml` uses. In `release.yml` set top-level `permissions: contents: read` and give `contents: write` to the `release` job only.
4. `[x]` Contract documents as the code is today (`R4`, `R5`, `R7`): `docs/api.md` (every route in `web::router`, its auth, request and response, the `{"error": "<message>"}` shape, every message string the handlers return, the five command-line flags); `docs/deploy.md` (data directory layout, every `config.json` key, every constant named in `R5` as a `build` row); `docs/proxy.md` and `docs/dns.md` (the answers bloxy generates itself, from the tables under **Interface contract** minus the rows marked with a later phase). Mark each row that has no test yet.
5. `[x]` `history/` (`R7`): create `history/plan-log.md` from the template in `EXTMPLT.md` and move the 2026-12-30 planning entry from **Progress log** into it. Move `AUTH.md` unchanged to `history/auth-plan.md` and delete the `AUTH.md` line from `.gitignore`.
6. `[x]` Test support (`D1`, `D6`): `src/testkit.rs` (`#[cfg(test)]`) with `install_crypto()` behind a `Once`, used by the tests in `src/ca.rs`, `src/web/` and `src/web/serve.rs` instead of the six inline calls. `src/web/testkit.rs` with `router_with`, `with_peer`, `get`, `post_json`, `delete`, `with_header`, `text`, `login`. Move the tests of `src/web/mod.rs` to `src/web/tests/gate.rs` and those of `src/web/auth_api.rs` to `src/web/tests/credentials.rs`; delete both helper copies.
7. `[x]` Split `src/proxy/mod.rs` by moving code, with `pub(super)` visibility and no edits to bodies (`R2`): `body.rs` gets `ProxyBody`, `full_body`, `empty_body`, `simple`; `headers.rs` gets `HOP_BY_HOP`, `sanitise_response`, `strip_hop_by_hop`, `connection_tokens`, `header_str`, `header_contains`; `target.rs` gets `Origin`, `Target`, `resolve_target`, `build_url`, `websocket_url`, `host_matches_any`; `connect.rs` gets `handle_connect`, `tunnel`, `intercept_tls`; `forward.rs` gets `forward`, `build_outbound`, `relay_upgrade`; `mod.rs` keeps `Proxy`, `Session`, `serve`, `handle`. Each test moves with the function it tests.
8. `[x]` Split `src/proxy/rewrite.rs` the same way (`R2`): `rewrite/mod.rs` gets `is_rewritable_html`, `inject`, the size constants; `coding.rs` gets `Coding`, `decode`, `read_all` and their tests; `splice.rs` gets `build_snippet`, `splice`, `insertion_point`, `find_ascii_ci` and their tests.
9. `[x]` Small duplicates that are pure tidying (`D7`): one `http1_server()` in `src/proxy/mod.rs` used by `serve` and `intercept_tls`; one `blocked_by_domain(...)` used by `handle_connect` and `forward`; delete the `else` branch at `src/proxy/mod.rs` 363-365, which repeats the line after it; `src/web/assets.rs` serves the five static files from one table.
10. `[x]` `README.md`: update **Layout** for the new files; replace the `#TODO` stub at the end with one line pointing to `refactor.md`.
11. `[x]` Check by hand: start `cargo run -- --data-dir /tmp/bloxy-p0`, set a password, sign in to `http://127.0.0.1:8081`, load one HTTP and one HTTPS page through `curl -x http://127.0.0.1:8080` (the HTTPS one with `--cacert /tmp/bloxy-p0/ca/bloxy-ca.crt`), and run `dig @127.0.0.1 -p 5353 example.com`. Expect the same results as on the commit before this phase. Run `scripts/check-lines.sh` and expect no `E` line.
12. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-00-scaffolding.md` and add one row to the table under **Phases**.
13. `[x]` Commit: `chore: line check, CI gates, contract docs, and module splits`.

## Progress log

- 2026-12-30: Baseline. `rustc 1.98.1 (48a229cea 2026-09-01)`, `cargo 1.98.1 (797e8a9bc 2026-08-05)`. `cargo fmt --all -- --check` clean. `cargo clippy --all-targets --locked -- -D warnings` clean. `cargo test --locked`: 74 passed, 0 failed. Measured `wc -l`: `src/proxy/mod.rs` 689, `src/web/auth_api.rs` 477, `src/proxy/rewrite.rs` 449, `src/web/assets/index.html` 411, `src/web/assets/style.css` 408, `src/web/mod.rs` 379, `src/config.rs` 361, `src/dns.rs` 348, `src/web/assets/app.js` 308, `src/filter.rs` 302. Counts matched **Line budget**. No fmt or clippy fixes were needed.

- 2026-12-30: Phase 0. Added the line check, CI workflow, contract docs, `history/`, testkit, and module splits. Moved `AUTH.md` to `history/auth-plan.md`. No new dependency, route, or behaviour. `EXTMPLT.md` was used locally and not committed, by Josh's decision.

  Checks after the work: line check clean (no `E` or `W`); fmt, clippy `-D warnings`, `cargo test --locked` (74 passed), and `cargo build --release --locked` passed on Linux. CI on macOS and Windows was not run here.

  After splits, files at 300 lines or above: `index.html` 411, `style.css` 408, `config.rs` 361, `dns.rs` 348, `app.js` 308, `filter.rs` 302. `history/auth-plan.md` is 375.

  Hand check on `/tmp/bloxy-p0`: password set; signed in at `http://127.0.0.1:8081` (overview showed v0.5.0, proxy intercepting); `curl -x http://127.0.0.1:8080 http://example.com/` 200 size 577; HTTPS with `--cacert` 200 size 577. Port 5353 was already taken by libvirt `dnsmasq`, so DNS was checked on `127.0.0.1:15353`: `dig` for `example.com` returned NOERROR with two A records. Not checked: macOS and Windows CI; a before-phase baseline of the same hand check on the previous commit.
