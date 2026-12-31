# Admin authentication: implementation handoff

This file is a work plan for adding **authentication to the admin web interface** of bloxy. It is written so another agent can pick it up cold. Read [README.md](README.md) first for how the existing system works (the "Layout" section maps the source tree); this file only covers the new work. When code and this file disagree, trust the code and fix this file.

Status legend used below: `[ ]` not started, `[~]` in progress, `[x]` done. Update the boxes as you go and add a dated line to the **Progress log** at the bottom.

## Rules for this work

- Every source file stays under 500 lines. If a file you touch is already near or over 500, split it in the same phase before adding to it. Nothing may reach 1000; if a file does, stop and split it before anything else. Counts below are from 2026-11-05, before this work.
- Order of operations for every change: **reuse** an existing function, else **refactor** one so it can be reused, else add new code. Phase 0 exists to make reuse possible.
- `cargo test` and `cargo build` must pass at the end of every phase. Each phase is a separate commit.
- CI runs `cargo test --locked` and `cargo build --release --locked` on Linux, macOS, and Windows (`.github/workflows/release.yml`). Every phase that adds a dependency commits the updated `Cargo.lock` in the same commit. Nothing may be Unix-only: no `libc`, no file-mode calls outside `#[cfg(unix)]`.
- The proxy and DNS services do not change. Nothing in `src/proxy/`, `src/dns.rs`, `src/domains.rs`, `src/filter.rs`, `src/lists.rs`, or `src/stats.rs` is touched by this work.
- Secrets never appear in a log line, in `GET /api/status`, in `GET /api/config`, or in `config.json`. Credentials live in their own file (see Decisions).

## Decisions (already made, do not reopen)

| Topic | Decision |
| --- | --- |
| Who authenticates | One admin identity. No usernames, no roles, no multiple users. |
| Browser auth | Password login on a page served by the interface itself, then an `HttpOnly` session cookie named `bloxy_session`. |
| Script auth | A static API token sent as `Authorization: Bearer <token>`. One token at a time; generating a new one replaces the old one. |
| Token scope | The bearer token may call every protected route **except** credential management (`/api/auth/password`, `/api/auth/token`) and `/api/auth/logout`. Those need a session cookie. |
| Bootstrap | `bloxy --set-admin-password` sets the password and exits. Until a password exists, and `auth_required` is on, the interface is locked: the login page says to run that command. There is no first-run setup page. |
| API token bootstrap | `bloxy --new-api-token` prints a fresh token once and exits. The UI can also generate or revoke it (session only). |
| Password hashing | `argon2` crate, Argon2id, `Argon2::default()` parameters, PHC string stored. Verification runs in `spawn_blocking`. |
| Token hashing | SHA-256 hex of the token, compared in constant time with `subtle::ConstantTimeEq`. Reuses `sha256` from `src/ca.rs`. Token text is `bloxy_` plus 32 random bytes as lowercase hex. |
| Where credentials live | `data/admin-auth.json` (`Paths::admin_auth()`), struct `Credentials { password_hash: Option<String>, api_token_hash: Option<String> }`. **Not** in `config.json`, because the config round-trips through `GET /api/status`, `GET /api/config`, and `PUT /api/config` and is edited whole in the UI. Written with the same temp-file-then-rename pattern as `Config::save`. |
| Sessions | Random 32-byte token, lowercase hex, kept in memory on `AppState`. A restart logs everyone out. Idle expiry 24 hours, sliding (`last_seen` updated on each authenticated request). At most 64 sessions; the oldest is evicted. |
| Cookie attributes | `bloxy_session=<token>; Path=/; HttpOnly; SameSite=Strict`, plus `Secure` when the admin listener is TLS. Expiry is server-side only; the cookie itself is a browser-session cookie. |
| CSRF | `SameSite=Strict` plus every mutating endpoint takes JSON only. No CSRF token. No HTML form posts anywhere in the UI. |
| Brute force | Every failed password or token check sleeps `LOGIN_FAILURE_DELAY` (500 ms) before answering `401`. Per client IP, 5 failures within 15 minutes answers `429` with `Retry-After` until the window passes. In memory, keyed by `IpAddr`. |
| Public routes | `GET /`, `/app.js`, `/panels.js`, `/auth.js`, `/style.css`, `/ca.crt`, `GET /api/auth/state`, `POST /api/auth/login`. Everything else under `/api/` requires a session or a token. |
| Config toggle | `admin.auth_required: bool`, default `true`. When `false` the gate passes every request and the UI shows a warning banner. Startup logs a warning when it is `false` and `admin.listen` is not loopback. |
| TLS for the admin listener | `admin.tls_enabled: bool`, default `false`, and `admin.tls_hostname: Option<String>`. When on, the listener terminates TLS with a certificate minted by the existing CA via `CertAuthority::server_config_for`, for `tls_hostname` or, when that is `None`, the IP of `admin.listen`. Changing either field is `restart_required`. |
| Password change | Needs the current password. On success every other session is dropped; the caller's session is kept. |
| What `GET /api/auth/state` reveals | `{ auth_required, password_set, authenticated, tls }`. `password_set` is public on purpose: a locked interface has to be able to say why. |

Out of scope: multiple users, roles, OAuth or external identity, TOTP, password reset by e-mail, persistent sessions across restarts, rate limiting of anything other than login and token failures, auditing beyond `tracing` lines, and auth on the proxy or DNS listeners.

Threat model note for the reviewer: the password hash and token hash file is as sensitive as `config.json`; anyone who can write `data/` already owns the process. The in-memory session store means a stolen cookie is good for at most 24 hours idle and dies on restart. With `tls_enabled` off and `listen` off loopback, the password and cookie cross the network in clear; the startup warning and the README say so, and Phase 4 is the fix.

## Target architecture

```
browser ── GET /, /app.js, /panels.js, /auth.js, /style.css ──> static, no auth
browser ── GET /api/auth/state ─────────────────────────────> public, says whether to show login
browser ── POST /api/auth/login {password} ─────────────────> 204 + Set-Cookie, or 401/429/403(no password set)
browser ── GET/PUT /api/... (cookie) ───────────────────────> require_auth middleware -> existing handlers
script  ── GET/PUT /api/... (Authorization: Bearer) ────────> same middleware, token path
browser ── POST /api/auth/password, /api/auth/token ────────> session only; bearer gets 403
```

Module layout at the end of the work:

```
src/
  auth/
    mod.rs        Credentials file, password set/verify, token new/verify, AuthState
    session.rs    session store, cookie parse and build
    lockout.rs    per-IP failure tracker
  web/
    mod.rs        router assembly, static assets, serve() entry
    api.rs        the existing JSON handlers and ApiError (moved from mod.rs)
    auth_api.rs   /api/auth/* handlers
    guard.rs      require_auth middleware and the Identity extension
    serve.rs      accept loop, optional TLS (Phase 4)
    assets/
      index.html, style.css
      app.js      helpers, status, persistence, init (split in Phase 0)
      panels.js   DNS, lists, events panel rendering (split from app.js in Phase 0)
      auth.js     login overlay and the Admin tab (Phase 3)
```

New routes (all in `src/web/auth_api.rs`):

| Route | Auth | Body |
| --- | --- | --- |
| `GET /api/auth/state` | none | -> `AuthStateResponse { auth_required, password_set, authenticated, tls }` |
| `POST /api/auth/login` | none | `{ password }` -> 204 + `Set-Cookie`; 401 wrong; 403 `no admin password is set`; 429 locked out |
| `POST /api/auth/logout` | session | -> 204 + expired `Set-Cookie` |
| `POST /api/auth/password` | session | `{ current, new }` -> 204; 401 wrong current; 400 new under 8 chars |
| `POST /api/auth/token` | session | -> `{ token }` shown once |
| `DELETE /api/auth/token` | session | -> 204 |

Every existing `/api/*` route keeps its path and body. The only change is that it sits behind `require_auth`.

## Credentials file

`data/admin-auth.json`:

```json
{
  "password_hash": "$argon2id$v=19$m=19456,t=2,p=1$...$...",
  "api_token_hash": "3f1a...64 hex chars"
}
```

Both fields are `Option<String>`; a missing file means both `None`. `Credentials::load_or_default(&Paths)` and `Credentials::save(&Paths)` live in `src/auth/mod.rs`. Saving goes through `config::write_json_atomic`, which Phase 0 extracts from `Config::save`.

```rust
pub struct Credentials {
    pub password_hash: Option<String>,
    pub api_token_hash: Option<String>,
}

pub fn hash_password(password: &str) -> Result<String>;           // argon2 PHC string
pub fn verify_password(hash: &str, password: &str) -> bool;       // false on malformed hash
pub fn new_api_token() -> (String, String);                        // (token text, sha256 hex)
pub fn token_matches(hash_hex: &str, presented: &str) -> bool;    // constant time

pub struct AuthState {                                             // lives on AppState as `auth`
    credentials: RwLock<Credentials>,
    pub sessions: session::Store,
    pub lockout: lockout::Tracker,
}
```

`verify_password` is CPU heavy (tens of milliseconds). Handlers call it through `tokio::task::spawn_blocking`. The argon2 salt comes from `argon2::password_hash::rand_core::OsRng`, not from the `rand 0.9` crate already in the tree; the two `rand_core` versions do not mix.

## Session and lockout

```rust
// src/auth/session.rs
pub const COOKIE_NAME: &str = "bloxy_session";
pub const SESSION_IDLE: Duration = Duration::from_secs(60 * 60 * 24);
pub const MAX_SESSIONS: usize = 64;

pub struct Store { inner: parking_lot::Mutex<HashMap<String, Session>> }
pub struct Session { created: Instant, last_seen: Instant }

impl Store {
    pub fn create(&self) -> String;                 // evicts expired, then oldest past MAX_SESSIONS
    pub fn touch(&self, token: &str) -> bool;       // false if missing or idle-expired (removes it)
    pub fn remove(&self, token: &str);
    pub fn clear_except(&self, keep: &str);         // password change
}

pub fn cookie_value(headers: &HeaderMap) -> Option<&str>;   // hand-rolled Cookie header parse
pub fn set_cookie(token: &str, secure: bool) -> HeaderValue;
pub fn clear_cookie(secure: bool) -> HeaderValue;             // Max-Age=0
```

```rust
// src/auth/lockout.rs
pub const LOGIN_FAILURE_DELAY: Duration = Duration::from_millis(500);
pub const LOCKOUT_FAILURES: u32 = 5;
pub const LOCKOUT_WINDOW: Duration = Duration::from_secs(15 * 60);

pub struct Tracker { inner: parking_lot::Mutex<HashMap<IpAddr, Failures>> }

impl Tracker {
    pub fn check(&self, ip: IpAddr) -> Result<(), Duration>;   // Err(retry_after) when locked
    pub fn record_failure(&self, ip: IpAddr);
    pub fn clear(&self, ip: IpAddr);                            // on success
}
```

No `cookie` crate and no `axum-extra`. The `Cookie` header is `name=value` pairs split on `;`; parse it in `cookie_value` and unit test it with two cookies, surrounding spaces, and a missing cookie.

## The gate

`src/web/guard.rs`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity { Session, Token, Open }   // Open = auth_required is false

pub async fn require_auth(State(state), ConnectInfo(addr), mut request, next) -> Response;
pub async fn require_session(request, next) -> Response;   // 403 unless Identity::Session
```

`require_auth`:

1. If `state.config().admin.auth_required` is false, insert `Identity::Open` and continue.
2. If the `Cookie` header carries `bloxy_session` and `sessions.touch` succeeds, insert `Identity::Session` and continue.
3. Else if `Authorization: Bearer <token>` is present: `lockout.check(ip)` first (429 on `Err`), then `token_matches`. Success inserts `Identity::Token` and clears the IP. Failure records it, sleeps `LOGIN_FAILURE_DELAY`, answers 401.
4. Else 401 `{ "error": "authentication required" }`.

Attach it with `Router::route_layer(middleware::from_fn_with_state(state.clone(), require_auth))` on the protected router only, then `merge` with the public router. `route_layer` keeps unmatched paths as 404 instead of 401. `require_session` goes on the three session-only routes the same way.

Client IP comes from `ConnectInfo<SocketAddr>`. Until Phase 4 that means `axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())`. Plain `into_make_service()` makes the extractor fail with a 500, which is the first thing to check if every protected request errors.

## CLI

Two flags on the existing `Args` struct in `src/main.rs`. Both run before the runtime starts any service, against `Paths` and `Credentials` only; they never build `AppState`, so they need neither the CA nor the lists.

```
--set-admin-password   Prompt for a new admin password, store it, and exit
--new-api-token        Generate a new API token, print it once, and exit
```

Password entry: `rpassword::prompt_password` when stdin is a terminal, otherwise read one line from stdin so `echo pw | bloxy --set-admin-password` works in scripts. Prompt twice and require a match. Minimum 8 characters, same rule as the API. `--new-api-token` prints `bloxy_...` on stdout and a one-line reminder on stderr that it will not be shown again.

## Admin over TLS (Phase 4)

`src/web/serve.rs` replaces `axum::serve` with one accept loop used in both modes:

```rust
pub async fn run(state: Arc<AppState>, app: Router) -> Result<()>;
```

1. Bind `admin.listen`.
2. If `tls_enabled`, resolve the certificate once at startup: `state.ca.server_config_for(hostname)` where `hostname` is `tls_hostname` or `listen.ip().to_string()`. `mint_leaf` already handles IP SANs. Wrap in `tokio_rustls::TlsAcceptor`. Hold the `Arc<ServerConfig>`; do not call `server_config_for` per connection.
3. Per accepted socket, `tokio::spawn`: optional `acceptor.accept(stream)`, then `hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(io), service)` where `service` is `hyper_util::service::TowerToHyperService::new(app.clone())` wrapped so each request gets `ConnectInfo(addr)` inserted into its extensions. This is the pattern `intercept_tls` in `src/proxy/mod.rs` already uses; copy from there, do not generalise `intercept_tls`.
4. Log `admin interface listening at http://...` or `https://...`.

`hyper-util` needs the `service` and `server` features for `TowerToHyperService`; axum 0.8 already turns them on, but add them to the `hyper-util` line in `Cargo.toml` so the dependency is explicit. `build_server_config` sets ALPN to `http/1.1` only; that is correct for this listener.

With TLS on, the browser must trust the bloxy CA, which the README already explains. The cookie gets `Secure`. `restart_required` in `put_config` gains `tls_enabled` and `tls_hostname`.

## Frontend

`app.js` is 468 lines and splits in Phase 0 before anything is added. `index.html` loads `app.js`, `panels.js`, and (from Phase 3) `auth.js` as separate `<script>` tags in that order; they share the global scope the way `app.js` does today (`"use strict"`, top-level `let config`, `const $`). Each is served by its own route and `include_str!`.

Phase 3 adds to `index.html`:

- `<section id="login" class="overlay hidden">` with a password field, a submit button, an error line, and a `locked` message that says `Run bloxy --set-admin-password on the server, then reload.` Shown by `auth.js` when `state.authenticated` is false and `auth_required` is true.
- A banner `<div id="auth-warning" class="banner hidden">` shown when `auth_required` is false.
- An **Admin** tab (`data-panel="admin"`): Sign out button; change password form (current, new, confirm); API token row with Generate and Revoke buttons and a one-time display box; `auth_required` checkbox and `tls_enabled` checkbox plus `tls_hostname` text, all bound through the existing `data-config` mechanism in `wireConfigFields`.

`auth.js`:

- `checkAuth()` calls `GET /api/auth/state` and shows or hides the overlay and banner. `init()` in `app.js` calls it first and only starts the status and events timers when `authenticated || !auth_required`.
- `api()` in `app.js` gains one branch: on `401` it calls `showLogin()` (defined in `auth.js`) and throws. On `429` it surfaces the `error` message, which includes the retry time.
- Login submit posts JSON, then calls `init()`'s post-login half to load the page. Sign out posts logout and shows the overlay.
- The Generate button shows the token once in a read-only input with a Copy button; it is never re-fetched.

Style: reuse existing classes (`.card`, `.facts`, `button`, `input`). Add `.overlay`, `.banner`, `.hidden`, and `.token-once` to `style.css` (363 lines today, room for ~40).

## Phases

### Phase 0: make reuse possible `[x]`

Files: `src/config.rs`, `src/ca.rs`, `src/web/mod.rs` -> `src/web/mod.rs` + `src/web/api.rs`, `src/web/assets/app.js` -> `app.js` + `panels.js`, `src/web/assets/index.html`, `Cargo.toml` (dev-dependency only).

No behaviour change in this phase. The UI must look and act exactly as before.

1. `[x]` `config.rs`: extract `pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()>` from `Config::save` (create parent, write `.tmp`, rename). `Config::save` becomes a call to it. Add `Paths::admin_auth()` returning `root.join("admin-auth.json")`. Existing tests stay green.
2. `[x]` `ca.rs`: make `sha256` `pub(crate)` and add `pub(crate) fn hex(bytes: &[u8]) -> String` (lowercase, no separators). `fingerprint` keeps its colon-joined output; do not change what the UI shows.
3. `[x]` Split `web/mod.rs`: `api.rs` takes everything from `// ---- API types` down (`Status`, `status`, `get_config`, `put_config`, `reload`, `refresh_lists`, `events`, `clear_events`, `edit_domain`, their request and response types, and `ApiError`). `mod.rs` keeps `serve`, the router, and the static asset handlers. `ApiError` and its constructors become `pub(super)` so `auth_api.rs` can use them in Phase 2.
4. `[x]` Split `app.js`: `panels.js` takes the `domains`, `lists`, and `events` sections (`renderDomains` through `refreshEvents`, and `wireAddList`, `wireDomainForms`). `app.js` keeps helpers, persistence, status, actions, and init. Add `.route("/panels.js", ...)` in `mod.rs` and the second `<script>` tag in `index.html`. Load order: `app.js` then `panels.js`; `init` runs on `DOMContentLoaded`, so order only matters for definitions, not calls.
5. `[x]` Add `tower = { version = "0.5", features = ["util"] }` under `[dev-dependencies]` so router tests can use `ServiceExt::oneshot`. Write one test in `web/mod.rs` that builds the router with a temp-dir `AppState` and asserts `GET /api/status` is 200, to prove the harness works before it has to prove auth. If `AppState::new` is too heavy for a test (it runs `reload`), add a `#[cfg(test)] AppState::for_tests(paths)` that skips `reload`; keep it in `state.rs`.
6. `[x]` Commit: `web: split the admin module and app.js ahead of auth`.

### Phase 1: credentials file and CLI `[x]`

Files: `src/auth/mod.rs` (new), `src/main.rs`, `src/config.rs` (`AdminConfig` fields), `Cargo.toml`, `Cargo.lock`.

1. `[x]` Dependencies: `argon2 = "0.5"`, `subtle = "2"`, `rpassword = "7"`. Commit the lock file.
2. `[x]` `src/auth/mod.rs`: `Credentials` with `load_or_default` and `save` (via `write_json_atomic`), `hash_password`, `verify_password`, `new_api_token`, `token_matches`. `new_api_token` uses `rand::random::<[u8; 32]>()` and `ca::hex`; the hash is `ca::hex(&ca::sha256(token.as_bytes()))`. Tests: hash then verify succeeds, wrong password fails, malformed hash returns false and does not panic, token hash matches and a one-character change does not, `Credentials` round-trips through a temp dir, a missing file loads as both `None`.
3. `[x]` `AdminConfig` gains `auth_required: bool` (default `true`), `tls_enabled: bool` (default `false`), `tls_hostname: Option<String>` (default `None`). `#[serde(default)]` is already on the struct, so an existing `config.json` loads unchanged. Extend `missing_sections_fall_back_to_defaults` to assert `auth_required`.
4. `[x]` `main.rs`: the two flags. Handle them in `main` after logging is set up and before the runtime is built; they call into `auth::cli::set_password(&paths)` and `auth::cli::new_token(&paths)` (put these in `src/auth/cli.rs` if `auth/mod.rs` would pass 300 lines with them, otherwise keep them in `mod.rs`). `Paths::ensure()` first so `data/` exists on a fresh machine.
5. `[x]` Nothing is enforced yet. The interface is still open. Commit: `auth: store an admin password and API token`.

### Phase 2: sessions, lockout, and the gate `[x]`

Files: `src/auth/session.rs` (new), `src/auth/lockout.rs` (new), `src/auth/mod.rs` (`AuthState`), `src/state.rs`, `src/web/guard.rs` (new), `src/web/auth_api.rs` (new), `src/web/mod.rs`, `src/main.rs` (startup warning).

1. `[x]` `session.rs` and `lockout.rs` as specified above. Tests: `touch` after `SESSION_IDLE` fails (make `Store` take a `now: Instant` parameter internally, or use a `#[cfg(test)]` clock, so the test does not sleep 24 hours); creating `MAX_SESSIONS + 1` evicts the oldest; `clear_except` keeps exactly one; five failures lock and `check` returns a positive `Duration`; `clear` unlocks; `cookie_value` parsing cases listed above.
2. `[x]` `AuthState` on `AppState` as `pub auth`. `AppState::new` loads `Credentials::load_or_default(&paths)`. Add `AuthState::credentials() -> Credentials` (clone) and `set_credentials(Credentials) -> Result<()>` (save then swap), mirroring `config()` / `set_config`.
3. `[x]` `guard.rs` as specified. Insert `Identity` as a request extension.
4. `[x]` `auth_api.rs`: `state`, `login`, `logout`. `login` with `password_hash == None` answers 403 and the message from the routes table. Successful login calls `lockout.clear(ip)`. `logout` removes the session and sets the clearing cookie.
5. `[x]` `mod.rs`: build `public` (assets, `/ca.crt`, `/api/auth/state`, `/api/auth/login`) and `protected` (everything else, plus `/api/auth/logout` under `require_session`) routers, apply `route_layer`, `merge`, and switch to `into_make_service_with_connect_info::<SocketAddr>()`.
6. `[x]` Startup warning in `run`: `auth_required == false` and `admin.listen.ip()` not loopback logs `tracing::warn!`; `auth_required == true` and no password set logs `tracing::warn!("no admin password is set; the admin interface is locked until you run bloxy --set-admin-password")`.
7. `[x]` Router tests with `oneshot`: unauthenticated `GET /api/status` is 401; `GET /` and `/ca.crt` are 200; login with the right password returns 204 and a `Set-Cookie` starting with `bloxy_session=`; that cookie makes `GET /api/status` 200; a bearer token makes `GET /api/status` 200 and `POST /api/auth/logout` 403; a wrong token is 401; `auth_required: false` makes `GET /api/status` 200 with no credentials; login with no password set is 403. Use a short `LOGIN_FAILURE_DELAY` in tests by making it a `const` that a `#[cfg(test)]` block overrides, or accept the 500 ms per failing case (there are three; that is fine).
8. `[x]` The UI is now broken for anyone with `auth_required` on, because `app.js` cannot log in yet. That is expected between Phase 2 and Phase 3; do both before calling the interface usable. Commit: `admin: require a session or API token on the JSON API`.

### Phase 3: credential management and the login UI `[x]`

Files: `src/web/auth_api.rs`, `src/web/mod.rs` (routes and `/auth.js`), `src/web/assets/auth.js` (new), `src/web/assets/app.js`, `src/web/assets/index.html`, `src/web/assets/style.css`.

1. `[x]` `POST /api/auth/password`, `POST /api/auth/token`, `DELETE /api/auth/token` under `require_session`. Password change verifies `current` in `spawn_blocking`, hashes `new`, saves, then `sessions.clear_except(own token)`. Token routes save the new hash or `None`. Router tests for each, including bearer getting 403.
2. `[x]` `auth.js`, overlay, banner, Admin tab, and the `api()` 401 branch as described under **Frontend**. `app.js` and `panels.js` each stay under 500; if `app.js` does not have room for the `init` changes, move `formatBytes`, `formatWhen`, `formatDuration`, `percent` into `panels.js` first.
3. `[x]` Manual check in a browser with `auth_required` on: fresh load shows the overlay; wrong password shows an error and takes about half a second; right password loads the page; reload keeps you in; Sign out shows the overlay; Generate token shows a `bloxy_` string once; `curl -H "Authorization: Bearer <token>" http://127.0.0.1:8081/api/status` returns JSON; change password, then an old cookie in a second browser profile is 401. Write the result into the progress log.
4. `[x]` Commit: `admin: login page, sign out, and credential management`.

### Phase 4: admin interface over TLS `[x]`

Files: `src/web/serve.rs` (new), `src/web/mod.rs`, `src/web/api.rs` (`restart_required`), `src/web/auth_api.rs` (`Secure` cookie, `tls` in state), `Cargo.toml` (`hyper-util` features).

1. `[x]` `serve.rs` as specified under **Admin over TLS**. `web::serve` becomes: build router, call `serve::run`. Remove the `axum::serve` call.
2. `[x]` `set_cookie` and `clear_cookie` get `secure = config.admin.tls_enabled`. `AuthStateResponse.tls` reflects it so the UI can show `https://` in the Admin tab hint.
3. `[x]` `restart_required` covers `tls_enabled` and `tls_hostname`.
4. `[x]` Test: with `tls_enabled` and a temp-dir CA, the loop accepts a `tokio_rustls` client connection that trusts `state.ca` and gets 200 on `GET /`. If building that client in a test is more than ~40 lines, do it as the manual check instead and say so in the progress log. Plain mode keeps the Phase 2 and 3 router tests green unchanged, since they use `oneshot` and not the listener.
5. `[x]` Manual check: enable TLS in the Admin tab, restart, open `https://127.0.0.1:8081` in a browser that trusts the CA, log in, confirm the cookie shows `Secure` in dev tools. Write the result into the progress log.
6. `[x]` Commit: `admin: serve the interface over TLS with a CA-minted certificate`.

### Phase 5: docs `[x]`

Files: `README.md`, this file.

1. `[x]` README: replace the two "no authentication" sentences (in **Building and running** and **Limitations**) with a short **Admin authentication** section: `--set-admin-password`, `--new-api-token`, the `curl` bearer example, `auth_required`, and `tls_enabled`. Add the two flags to the **Options** block. Add `admin-auth.json` to the first-run description. Add `auth/` and the new `web/` files to **Layout**.
2. `[x]` Final line counts into the **Line budget** table below, and the closing progress log entry.
3. `[x]` Commit: `docs: admin authentication`.

## Line budget

Split before adding if a file is already near 500.

| File | Lines on 2026-11-05 | Lines on 2026-11-08 | Note |
| --- | --- | --- | --- |
| `src/proxy/mod.rs` | 689 | 689 | Not touched. Over budget already; out of scope for this work, flag it in the final summary. |
| `src/web/assets/app.js` | 468 | 308 | Split in Phase 0 into `app.js` + `panels.js` before anything is added |
| `src/proxy/rewrite.rs` | 449 | 449 | Not touched |
| `src/web/assets/style.css` | 363 | 408 | About 40 lines of overlay, banner, token styles |
| `src/config.rs` | 309 | 361 | `write_json_atomic`, `admin_auth()`, three `AdminConfig` fields; stays under 400 |
| `src/web/assets/index.html` | 299 | 411 | Overlay, banner, Admin tab; roughly +80 |
| `src/web/mod.rs` | 273 | 379 | Lost the handlers in Phase 0; the router tests from Phases 2 to 4 live here, which is why it is over the 200 target. Under 500, so no split. |
| `src/ca.rs` | 261 | 285 | `pub(crate) sha256` and `hex` only |
| `src/state.rs` | 176 | 190 | `auth` field, `for_tests` |
| `src/main.rs` | 132 | 177 | Two flags, two warnings |
| `src/web/api.rs` | new | 245 | Handlers moved from `mod.rs` |
| `src/web/auth_api.rs` | new | 477 | Six handlers and tests. Closest to the 500 limit; split the tests out before adding another handler. |
| `src/web/guard.rs` | new | 106 | |
| `src/web/serve.rs` | new | 225 | Includes the TLS listener test |
| `src/auth/mod.rs` | new | 207 | CLI prompts moved to `auth/cli.rs` in Phase 2 |
| `src/auth/cli.rs` | new | 113 | `--set-admin-password` and `--new-api-token` |
| `src/auth/session.rs` | new | 210 | |
| `src/auth/lockout.rs` | new | 123 | |
| `src/web/assets/panels.js` | new | 194 | Split from `app.js` in Phase 0 |
| `src/web/assets/auth.js` | new | 162 | |

## Things that are easy to get wrong

- `ConnectInfo<SocketAddr>` only works with `into_make_service_with_connect_info` (Phase 2) or an extension inserted per request (Phase 4). Forgetting it turns every protected request into a 500, not a 401.
- `argon2` verification on a runtime worker thread stalls every other admin request for the duration. Always `spawn_blocking`.
- `argon2`'s `SaltString::generate` wants `password_hash::rand_core::OsRng`. The `rand 0.9` crate's RNGs implement a different `rand_core` and will not compile there.
- `route_layer` not `layer`. With `layer` a request for an unknown path gets 401 instead of 404, and the asset routes would need the gate removed one by one.
- The protected router must not include the public routes, and `merge` must happen after `route_layer`, or the login route ends up behind the gate it is meant to open.
- `Credentials` must never be a field of `Config`. `Config` is serialised into `GET /api/status` and edited whole by `PUT /api/config`.
- `Secure` on the cookie while serving plain HTTP makes the browser drop it and the login silently loops. `secure` follows `tls_enabled`, nothing else.
- `SameSite=Strict` means a link into the admin interface from another site arrives without the cookie and shows the login overlay. That is accepted; do not weaken it to `Lax`.
- Timing: the failure sleep goes before the response in both the password and the token paths, and the token compare is constant time. Do not short-circuit on `api_token_hash == None`; compare against a dummy hash so a missing token takes the same time as a wrong one.
- On password change, keep the caller's own session (`clear_except`), or the UI logs the user out mid-flow and the success message is never seen.
- `--set-admin-password` must not build `AppState`; `AppState::new` runs `reload`, which parses every cached list and can take seconds.
- CI builds with `--locked`. A dependency added without committing `Cargo.lock` fails all three platform jobs.
- `rpassword` prompts need a terminal. Check `std::io::IsTerminal` on stdin and fall back to a line read so pipes work.
- `server_config_for` caches by hostname with a 24-hour TTL. Resolve once at startup and keep the `Arc`; calling it per connection would work but is unnecessary, and the leaf is valid for 365 days anyway.
- Do not log the password, the token, the session cookie, or the `Authorization` header. Log the client IP and the outcome only.

## How to verify each phase

```bash
cargo test
cargo build
wc -l src/*.rs src/*/*.rs src/web/assets/*.js | sort -rn | head -20
```

Hands-on after Phase 3 (plain HTTP, loopback):

```bash
cargo run -- --set-admin-password          # prompts twice
cargo run -- --new-api-token               # prints bloxy_...
cargo run                                  # start normally
curl -i http://127.0.0.1:8081/api/status                                         # 401
curl -i http://127.0.0.1:8081/api/auth/state                                     # 200, password_set true
curl -i -H "Authorization: Bearer bloxy_..." http://127.0.0.1:8081/api/status    # 200
curl -i -H "Authorization: Bearer wrong" http://127.0.0.1:8081/api/status        # 401 after ~500 ms
for i in 1 2 3 4 5 6; do curl -s -o /dev/null -w "%{http_code}\n" -H "Authorization: Bearer wrong" http://127.0.0.1:8081/api/status; done   # 401 x5 then 429
curl -i -c jar -H 'content-type: application/json' -d '{"password":"..."}' http://127.0.0.1:8081/api/auth/login   # 204 + Set-Cookie
curl -i -b jar http://127.0.0.1:8081/api/status                                  # 200
```

After Phase 4, repeat the above with `https://` and `--cacert data/ca/bloxy-ca.crt`.

## Progress log

- 2026-11-05: plan written. No auth code yet. Decisions above were confirmed with the project owner: password plus session cookie for the browser, bearer token for scripts, CLI bootstrap with the interface locked until a password exists, argon2, in-memory sessions with a 24-hour sliding idle expiry, assets and `/ca.crt` and login public, failure delay plus per-IP lockout, a TLS phase reusing the existing CA, and a config toggle that defaults to on.
- 2026-11-05: Phase 0 done. `Config::save` now calls `write_json_atomic`, `Paths::admin_auth` is in place, `sha256` and `hex` are `pub(crate)`, the JSON handlers live in `web/api.rs`, and the DNS, list, and events UI lives in `panels.js`. `AppState::for_tests` skips the engine rebuild. `GET /api/status` returns 200 through the router test. No behaviour change.
- 2026-11-05: Phase 1 done. Credentials live in `data/admin-auth.json`. `--set-admin-password` and `--new-api-token` run after logging and before the runtime, so they never build `AppState`. `auth/mod.rs` stayed under 300 lines, so the prompts live there as `set_password` and `new_token` rather than in `auth/cli.rs`. `AdminConfig` gained `auth_required` (default true), `tls_enabled`, and `tls_hostname`. A missing `auth_required` stays true even when the `admin` object is already present, via `#[serde(default = "default_true")]` — struct-level `#[serde(default)]` would fill the bool with `false`. `password-hash` 0.5 with the `getrandom` feature is a direct dependency because argon2 0.5 does not forward it, and without it `argon2::password_hash::rand_core::OsRng` does not exist. Nothing on the interface is enforced yet. `cargo test` (58 passed) and `cargo build` passed. Piped `--set-admin-password` and `--new-api-token` were checked against a temp directory: a short password exits with an error, a long one writes an `$argon2id$` hash, and the token is printed once and is not stored in the file.
- 2026-11-08: Phase 2 done. Sessions are in memory (`bloxy_session`, 24-hour sliding idle, 64 max) and lockout is five failures per IP inside 15 minutes. A failed password or token sleeps 500 ms; a missing token is compared with a dummy hash. `require_auth` is a `route_layer` on the protected router only, and the listener uses `into_make_service_with_connect_info`, so an unknown path stays 404 and the client IP is available. Password checks run in `spawn_blocking`. Logout requires a session; a bearer token gets 403. Startup warns when no password is set, and when `auth_required` is off on a non-loopback listener. Adding `AuthState` would have pushed `auth/mod.rs` past 300 lines, so the prompts moved to `auth/cli.rs` (`auth/mod.rs` is 214 lines). `set_credentials` and `clear_except` wait for phase 3. The admin UI cannot log in yet; that is expected until phase 3. `cargo test` (69 passed) and `cargo build` passed, with no warnings.
- 2026-11-08: Phase 3 done. Password change, token issue, and token revoke require a session; a bearer token gets 403. The change verifies the current password in `spawn_blocking`, hashes the new one, saves, then `clear_except` keeps the caller's session. The login overlay is shown when `auth_required` is on and there is no session. The locked message (`Run bloxy --set-admin-password on the server, then reload.`) is in the overlay and stays hidden once a password is set. A wrong password shows `invalid credentials`; in a debug build that took about a second, which is Argon2 plus the 500 ms failure sleep. The right password loads the page, reload keeps the session, and Sign out brings the overlay back. Generate shows a `bloxy_` token once in a read-only field and does not write the text into `admin-auth.json`. Issuing a token and calling `/api/status` with `Authorization: Bearer` returned the status JSON (version 0.1.0). After a password change in the browser, a cookie jar from a second session got 401 and the browser that changed the password still got 200. Turning `auth_required` off shows the warning banner. An empty TLS hostname is stored as `null`. A status poll was replacing `config` during the save debounce, so a checkbox could say Saved and not stick; polls now leave `config` alone until that save finishes. `app.js` is 308 lines and `panels.js` stayed put. `cargo test` (70 passed) and `cargo build` passed.
- 2026-11-08: Phase 4 done. The admin listener is one accept loop in `web/serve.rs`. With `tls_enabled` it mints a certificate once at startup (`tls_hostname`, or the listen IP when that is blank) and terminates TLS with it. Each request gets `ConnectInfo` inserted, so a missing client address is still a 401 and not a 500. The session cookie is `Secure` only when `tls_enabled` is on. Changing `tls_enabled` or `tls_hostname` sets `restart_required`; changing `auth_required` does not. The Admin hint shows `https://<host>` once TLS is saved. `hyper-util` now lists the `server` and `service` features; `tower` moved to a normal dependency because the accept loop maps the request before it reaches the router. `Cargo.lock` did not change. `cargo test` (74 passed) and `cargo build` passed. Plain HTTP login returned a cookie without `Secure`. After `tls_enabled` was saved, `PUT /api/config` reported `restart_required`, and the page at `http://127.0.0.1:8081` showed `Restart bloxy, then open https://127.0.0.1:8081`. After restart the log said `admin interface listening at https://127.0.0.1:8081`. `curl --cacert` got 200 on `GET /`, 401 on `GET /api/status`, and a login `Set-Cookie` of `HttpOnly; SameSite=Strict; Secure`. Logout sent `Max-Age=0; Secure`. `curl` without the CA failed with `self-signed certificate in certificate chain`. The browser, which does not trust the bloxy CA, stopped on the certificate error page, so the signed-in HTTPS view and the devtools cookie panel were not checked; the `Set-Cookie` header is the `Secure` confirmation. TLS was saved through `PUT /api/config` (the Admin checkbox uses that route) because the browser password field could not be filled from here.
- 2026-11-08: Phase 5 done; the work is complete. The README lost both "no authentication" sentences and gained an **Admin authentication** section covering `--set-admin-password` (terminal prompt twice, or one stdin line when piped), `--new-api-token`, the `curl` bearer example, `auth_required`, and `tls_enabled`/`tls_hostname`; the two flags are in the **Options** block, `admin-auth.json` is in the first-run paragraph, and **Layout** lists `auth/` and the new `web/` files. Final line counts are in the **Line budget** table. Every file touched by this work is under 500; `src/web/auth_api.rs` (477) is the closest, and `src/web/mod.rs` (379) missed its 200 target because the router tests live there. `src/proxy/mod.rs` is still 689 lines, untouched and over the 500 budget, as flagged in the table; it is out of scope for this work and should be split separately. This file is untracked and listed in `.gitignore`, so the Phase 5 commit holds `README.md` only. `cargo test` and `cargo build` passed before the commit.
