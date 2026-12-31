# Phase 3: credentials, lockout, and the admin listener

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 3: credentials, lockout, and the admin listener `[x]`

Files: new `src/auth/verify.rs`, `src/web/headers.rs`, `src/web/tests/hardening.rs`; changed
`src/auth/mod.rs`, `src/auth/cli.rs`, `src/auth/session.rs`, `src/auth/lockout.rs`,
`src/web/auth_api.rs`, `src/web/guard.rs`, `src/web/serve.rs`, `src/web/mod.rs`,
`src/web/testkit.rs`, `src/web/tests/*.rs`, `src/config/mod.rs`, `src/config/limits.rs`,
`src/config/validate.rs`, `src/error.rs`, `src/web/assets/index.html`, `docs/api.md`,
`docs/deploy.md`, `README.md`.

Reuse: `hash_password`, `verify_password`, `new_api_token`, `Credentials::accepts_token`;
`lockout::Tracker` and `session::Store` (extended, not replaced); `guard::locked_out` and
`guard::invalid_credentials`; `Store::credentials_revision`; the accept loop in
`src/web/serve.rs`. New config keys are the Phase 3 rows of **Configuration**. No new
dependency or route. Josh approved widening the file list to `src/error.rs`, the testkit and
the existing web tests, and dropping the old Host-any and bearer-on-`auth/state` behaviours.

1. `[x]` `P1`: `AuthState::credentials()` re-reads from the store when `credentials_revision` has changed, checking at most once a second by the clock. `AuthState::update(change)` does reload, mutate, save, swap under one mutex, and every writer uses it.
2. `[x]` `D4`: `auth::set_password(store, password)` and `auth::issue_token(store)` hold the length rule, hashing and saving once; `auth::cli` and the handlers call them. `src/auth/verify.rs` holds `AuthState::attempt_password` as designed; `login` and `change_password` call it.
3. `[x]` `S4`: `Tracker::begin` counts in-flight attempts with failures; the verification semaphore answers `503` with `Retry-After` when no permit is free in time; passwords over `MAX_PASSWORD_BYTES` are refused before hashing; `DefaultBodyLimit` of `AUTH_BODY_LIMIT` on the auth routes; the tracker holds at most `limits.lockout_max_tracked` keys, sweeping expired ones and then evicting the oldest; IPv6 addresses are keyed by /64.
4. `[x]` `S3`: `auth_state` reports `authenticated` from the cookie only.
5. `[x]` `S7`: `session::cookie_values` yields every `bloxy_session` value and the gate accepts the first that is a live session. `src/web/headers.rs` adds the response headers listed under **Implementation notes** to every response.
6. `[x]` `S8`: the same middleware refuses `/api/*` requests whose `Host` is not an IP literal, `localhost`, `admin.tls_hostname` or an entry of `admin.allowed_hosts`, with `403`. Add the `admin.allowed_hosts` field to the Admin tab.
7. `[x]` `S6` (admin): `serve_on(listener, state, app)`; a semaphore of `limits.admin_max_connections` taken before `accept`; a timeout around the TLS handshake; `http1::Builder::timer(TokioTimer::new())` with `header_read_timeout`. First a test that a client which sends half a request line is disconnected after the timeout, to confirm the timer behaviour.
8. `[x]` Tests: a password stored through `auth::set_password` on the same store after the state was built lets `login` succeed without a restart, and a token issued afterwards from the API leaves that password in place; 20 concurrent wrong logins run at most `lockout_failures` verifications (test counter) and the rest are `429`; a full semaphore gives `503`; an oversized password is refused without a verification; two addresses in one IPv6 /64 share a bucket; the tracker never exceeds its cap; `auth/state` with a valid bearer token says `authenticated: false`; a dead cookie followed by a live one is accepted; the headers are present on `/` and on an API route; `Host: evil.example` is `403` and `Host: 127.0.0.1:8081` is not.
9. `[x]` Documentation: `docs/api.md` (the `503`, the Host rule, the body limits), `docs/deploy.md` (new keys), `README.md` (a password set while bloxy runs takes effect at once; `admin.allowed_hosts`); update **Gaps** here.
10. `[x]` Check by hand: start with no password and open the interface (locked page); run `bloxy --set-admin-password` in a second terminal; reload and sign in without restarting. Generate a token in the interface, then confirm `admin-auth.json` still has `password_hash`. Run 20 parallel `curl` logins with a wrong password and count five `401` and fifteen `429`. `curl -H 'Host: evil.example' http://127.0.0.1:8081/api/status` gives `403`. `curl -I http://127.0.0.1:8081/` shows the policy header.
11. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-03-admin-hardening.md` and add one row to the table under **Phases**.
12. `[x]` Commit: `admin: live credentials, race-free lockout, bounded hashing, headers, Host check`.

## Progress log

- 2026-12-30: Phase 3. Live credentials, race-free lockout, bounded Argon2, cookie-only
  `auth/state`, security headers, Host check, and admin listener limits. No new dependency or
  route. TLS handshake timeout reuses `limits.admin_header_timeout_secs`. The parallel-login
  test raises `limits.max_password_verifications` so the semaphore cannot turn the lockout
  race into `auth.busy`.

  Checks: `scripts/check-lines.sh` clean; `cargo fmt --all -- --check`; `cargo clippy
  --all-targets --locked -- -D warnings`; `cargo test --locked` 139 passed; `cargo build
  --release --locked`. Measured `wc -l`: `src/state.rs` 462, `src/web/assets/index.html` 425,
  `src/config/validate.rs` 410, `src/auth/mod.rs` 368, `src/auth/lockout.rs` 303. macOS and
  Windows CI not run here.

  Hand check on `/tmp/bloxy-p3` (DNS on 15353 because 5353 was taken): locked page shown;
  `--set-admin-password` while the server ran, then login `204` without a restart; token
  issued through `POST /api/v1/auth/token` left `password_hash` in `admin-auth.json` (the
  Admin-tab Generate click was not used); 20 parallel wrong logins gave five `401` and
  fifteen `429`; `Host: evil.example` on `/api/v1/status` gave `403 host.not_allowed`;
  `curl -I /` showed the CSP and related headers. After a restart to clear the lockout from
  that burst, signed in through the browser and saw the Allowed Host names field. Not
  checked: macOS and Windows CI; a TLS admin listener by hand.
