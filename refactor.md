# Bloxy refactor: implementation handoff

This file is the work plan for refactoring bloxy. It follows the `PLAN.md` format described in
`EXTMPLT.md`; in this repository `refactor.md` plays the role that template calls `PLAN.md`. It
is written so another agent or engineer can pick it up cold. Read it top to bottom once, then
work the first phase that is not `[x]`.

The workspace starts with an existing codebase: bloxy 0.5.0 on branch `refactor`, one Rust
binary (21 source files, about 5,570 lines) with an embedded web interface (5 asset files, about
1,480 lines). `README.md` explains what the product does and maps the source tree. The goal is
to make the code follow the rules below, remove duplicated code, and fix the correctness
pitfalls, security holes and bottlenecks found in an audit on 2026-12-30, without changing what
bloxy does except where **Decisions** or the findings tables say so.

No phase is done yet. The open work is Phase 0 under **Phases**. Read **Audit findings and
refactor design** under **Architecture** before starting it: every phase step cites finding ids
(`R1`, `D3`, `S4`, `P1`, `B2`) that are defined there.

Phases 0 to 6 were added on 2026-12-30.

`docs/api.md` (written in Phase 0 for the API as it is today, rewritten in Phase 4 for
`/api/v1`) becomes the source of truth for the admin API and command-line contract. Until it
exists, the **Interface contract** section here is. When code and this file disagree, trust the
code and fix this file.

Status legend used below: `[ ]` not started, `[~]` in progress, `[x]` done. Update the boxes as
you go and add a dated line to the **Progress log** at the bottom. When a phase is done, move
its section and its log entries to `history/` as the last rule below says.

## Rules for this work

- Every file written for this project stays under 1000 lines. If a file reaches 1000 lines,
  split it in the same phase until every resulting file is under 500 lines. A file that a phase
  touches and that is already at 500 lines or more is split in that phase before anything is
  added to it. The planned sizes in **Line budget** keep each file well below that.
  `scripts/check-lines.sh` fails at 1000 and warns at 500. `refactor.md`, `EXTMPLT.md`,
  `Cargo.lock` and `target/` are not counted.
- Order of operations for every change: **reuse** an existing function or module, else
  **refactor** one so it can be reused, else add new code. Each phase names the seams it must
  reuse. A second copy of a helper is a defect: fold it into the first before the phase commits.
- A refactoring step does not change behaviour. The only behaviour changes allowed are the ones
  listed in **Decisions** and in the findings tables, and each one gets a test in the same
  phase that fails before the change and passes after it.
- No new runtime dependency or framework is added without recording it in **Status** and in a
  **Decisions** row. The plan as written needs none. `thiserror` and `url` are already in
  `Cargo.toml` and unused; use them before reaching for anything else.
- The code builds and passes its tests on Linux, macOS and Windows, which is what CI runs.
  Nothing is Unix-only outside `#[cfg(unix)]`. CI builds with `--locked`, so a phase that
  changes dependencies commits `Cargo.lock` in the same commit.
- Untrusted text is never interpolated into HTML, into a header, or into a shell command. The
  web interface writes server data with `textContent` only. Markup spliced into proxied pages
  goes through the guards in `src/proxy/rewrite/`. Secrets (password, token, session cookie,
  `Authorization` header, CA key) never appear in a log line, an API response, or `config.json`.
- Every outbound TCP connection the proxy or the list downloader makes goes through
  `src/net_guard.rs` once Phase 5 has added it. A direct `TcpStream::connect` anywhere else is a
  defect.
- Every admin endpoint and every command-line flag has a row in `docs/api.md` and an
  integration test. Every error code has a row there. Every `Store` method runs in the contract
  suite against all store implementations. Every tunable lives in `src/config/` and has a row in
  `docs/deploy.md`.
- The proxy and DNS listeners follow every rule above. Their counterparts are: each refusal or
  response code they produce has a row in `docs/proxy.md` or `docs/dns.md` and a test.
- Each phase is one commit with a one-line message (given at the end of the phase). A phase is
  done only when everything in **How to verify each phase** that applies to it passes.
- Rows in **Decisions** are settled. An implementing agent does not reopen them; if one turns
  out to be unworkable, stop and ask Josh.
- No secret, credential, private key, local state file, or downloaded list is committed.
  `/data` and `/target` stay in `.gitignore`.
- When a phase is done, its section and its **Progress log** entries move to one file in
  `history/` in that phase's commit, and the phase keeps one row in the table under **Phases**.
  An entry that belongs to no phase goes to `history/plan-log.md`. A file in `history/` is a
  record of what was planned and observed; later phases do not edit it.

## Decisions (already made, do not reopen)

Original request, condensed: on 2026-12-30 Josh asked for an audit of the codebase for code
duplication, pitfalls, security holes and bottlenecks, each with its fix, written as a phased
refactor plan in `refactor.md` in the format of `EXTMPLT.md`. The implementation rules in that
template apply, and code that does not follow them is refactored until it does. That run was
documentation only: it wrote this file and changed no code.

Source column: `request` is stated in Josh's request or in the plan he approved on 2026-12-30,
`asked` is Josh's answer to a planning question on 2026-12-30, `default` was chosen by the
planner without asking. `request 2026-11-05` rows were settled in the earlier admin
authentication work (`AUTH.md`) and still hold. Josh may change a `default` row; an
implementing agent may not.

| Topic | Decision | Source |
| --- | --- | --- |
| plan file | The plan lives in `refactor.md` and follows `EXTMPLT.md`. Finished phases go to `history/`. | request |
| language and runtime | Rust 2021, `rust-version = "1.85"`, tokio multi-thread runtime, one binary named `bloxy`. No library target is added. | default |
| admin API paths | Every JSON route moves under `/api/v1`. The old `/api/*` paths are removed with no aliases and answer `404 route.not_found`. `GET /api/v1/healthz` is added. Static assets and `/ca.crt` keep their paths. | asked |
| error envelope | Every admin API error is `{"error": {"code": "...", "message": "..."}}`, produced by one error type in `src/error.rs`. The web interface branches on `code`, never on `message`. | asked |
| version | The crate version becomes 0.6.0 in Phase 4, the phase that breaks the API. | default |
| persistence format | Unchanged: `config.json`, `admin-auth.json`, `ca/bloxy-ca.crt`, `ca/bloxy-ca.key`, and `cache/<hash>.txt` under the data directory. An existing 0.5.0 data directory keeps working, including its list cache file names. | default |
| storage seam | All persistence goes through one `Store` trait in `src/store/`, with `FsStore` (disk) and `MemStore` (tests) and one contract suite run against both. Nothing outside `src/store/` calls `std::fs`. | asked |
| outbound destinations | The proxy and the list downloader refuse loopback, unspecified, link-local (including `169.254.169.254`), multicast and broadcast addresses, and bloxy's own listeners. Private LAN ranges stay reachable unless `proxy.block_private_networks` is set; it defaults to `false`. The check runs on the resolved address that is then connected to. | asked |
| CONNECT ports | `CONNECT` is allowed only to ports in `proxy.allowed_connect_ports`, default `[443]`. | asked |
| CONNECT filtering | A `CONNECT` that is tunnelled without interception is checked against the filter engine as `https://<host>[:port]/` with request type `other`, in addition to the domain blocklist. Only host-wide rules can match it. | request |
| tunables | Operational limits become fields of a `limits` section in `config.json` with serde defaults equal to today's constants, bounded by `Config::validate`, read at startup. Values that are part of a contract (minimum password length, cookie name, certificate lifetimes) are named constants in `src/config/limits.rs`. Both kinds have a row in `docs/deploy.md`. | request, default |
| clock | Time comes from an injected `Clock` (`src/clock.rs`). Tests use a manual clock instead of sleeping. | request |
| test layout | Integration tests stay inside the crate as `#[cfg(test)]` modules with a shared `testkit`, because a binary crate cannot be imported from a top-level `tests/` directory. The approved plan said `tests/common/mod.rs`; that does not compile without a library target. | default |
| authentication | One admin identity; Argon2id password with `Argon2::default()` parameters; `bloxy_session` cookie (`HttpOnly`, `SameSite=Strict`, `Secure` under TLS); one bearer token stored as SHA-256; token may not manage credentials or log out; in-memory sessions; 500 ms failure delay; 5 failures in 15 minutes lock an address out. | request 2026-11-05 |
| credentials while running | `--set-admin-password` and `--new-api-token` take effect on a running server without a restart. | default |
| lockout key | An IPv4 client is keyed by address, an IPv6 client by its /64 prefix. | default |
| admin Host check | `/api/*` requests are refused unless the `Host` header is an IP literal, `localhost`, `admin.tls_hostname`, or an entry in `admin.allowed_hosts`. | default |
| DNS message policy | A message with the response bit set is dropped. An opcode other than QUERY gets NOTIMP. A question count other than one gets FORMERR. | default |
| DNS upstream transport | A query that arrived over TCP is forwarded over TCP. A query that arrived over UDP is forwarded over UDP and a truncated answer is relayed as it is. | default |
| upstream connection reuse | Each client session keeps its one origin connection as today. A connection that is still usable when the session switches origin or ends goes to a bounded shared idle pool. This step is built only if the measurement in Phase 6 shows it saves handshakes. | request, default |
| continuous integration | A new workflow runs the line check, `rustfmt`, `clippy` with warnings as errors, and the tests on every push and pull request. `release.yml` keeps publishing from `main`. | default |
| repository | Work happens on branch `refactor`. `refactor.md` and `EXTMPLT.md` are committed. `AUTH.md` is moved unchanged to `history/auth-plan.md` and its `.gitignore` line is removed. | default |
| deployment | Unchanged: one binary, a data directory, loopback listen addresses by default. No container image. | default |

Out of scope: HTTP/2 and HTTP/3 interception; DNS-over-TLS or DNS-over-HTTPS upstreams; more
than one admin user, roles, or external sign-in; sessions that survive a restart; procedural
cosmetic filters; applying generic class and id cosmetic rules; loading a scriptlet resource
library; rewriting a page's `Content-Security-Policy` so injected markup is allowed; access
control lists on Windows; optimistic concurrency for `PUT /api/v1/config`; a metrics endpoint;
draining connections on shutdown; any new product feature.

## Architecture

```mermaid
flowchart LR
  clients["Browsers, DNS clients, scripts"] -->|"HTTP/1.1, CONNECT, DNS, /api/v1"| listeners["Listeners: proxy, dns, web"]
  listeners --> core["Domain modules: filter, domains, ca, auth, stats"]
  listeners --> netGuard["net_guard: destination policy"]
  netGuard --> origins["Origins and list hosts"]
  listeners --> dnsUpstream["Upstream DNS resolvers"]
  core --> appState["AppState: Arc config, engines"]
  appState --> storeTrait["Store trait"]
  storeTrait --> memStore["MemStore for tests"]
  storeTrait --> fsStore["FsStore: data directory"]
```

Repository layout at the end of Phase 6. Paths marked new do not exist yet.

| path | role | start here |
| --- | --- | --- |
| `src/` | the `bloxy` binary | `src/main.rs` |
| `src/config/` | configuration schema, limits, validation (new; today `src/config.rs`) | `mod.rs` |
| `src/store/` | `Store` trait, `FsStore`, `MemStore`, contract suite (new) | `mod.rs` |
| `src/auth/` | credentials, sessions, lockout, password attempts | `mod.rs` |
| `src/dns/` | DNS listeners, message policy, upstream forwarding (new; today `src/dns.rs`) | `mod.rs` |
| `src/proxy/` | HTTP proxy, CONNECT, origin connections, HTML rewriter | `mod.rs` |
| `src/web/` | admin router, handlers, middleware, accept loop | `mod.rs` |
| `src/web/assets/` | `index.html`, `style.css`, `app.js`, `panels.js`, `auth.js` | `app.js` |
| `src/web/tests/` | router integration tests, one file per area (new) | `gate.rs` |
| `scripts/` | `check-lines.sh` (new) | |
| `docs/` | `api.md`, `deploy.md`, `proxy.md`, `dns.md` (new) | `api.md` |
| `history/` | finished phases, one file each; `plan-log.md`; `auth-plan.md` (new) | `plan-log.md` |
| `.github/workflows/` | `ci.yml` (new), `release.yml` | `ci.yml` |

Modules at the end of Phase 6:

| module | file(s) | what it owns |
| --- | --- | --- |
| entry | `src/main.rs`, `src/clock.rs` | command-line flags, runtime, service supervision, shutdown signals; `Clock`, `SystemClock`, test `ManualClock` |
| errors | `src/error.rs` | one error type mapped to HTTP status, machine code and message; `StoreError` |
| config | `src/config/mod.rs`, `limits.rs`, `validate.rs` | `Config` and its sections, `LimitsConfig`, fixed constants, `Config::validate`, `Config::list_sources` |
| store | `src/store/mod.rs`, `fs.rs`, `mem.rs`, `contract.rs` | every read and write of persistent state; file names, atomic writes, file modes |
| state | `src/state.rs` | `AppState`: `Arc<Config>`, engines, bypass set, serialised config updates, partial rebuilds |
| domain | `src/domains.rs`, `src/filter.rs`, `src/lists.rs`, `src/ca.rs`, `src/stats.rs` | host normalisation and matching; filter engine; list download; certificate minting; counters and events |
| network policy | `src/net_guard.rs` | address classes, `NetPolicy`, resolve-check-connect |
| auth | `src/auth/mod.rs`, `verify.rs`, `session.rs`, `lockout.rs`, `cli.rs` | credentials, the one password-attempt flow, sessions, failure tracking, the two credential flags |
| dns | `src/dns/mod.rs`, `handle.rs`, `forward.rs` | listeners and limits; message policy and local answers; UDP and TCP upstream |
| proxy | `src/proxy/mod.rs`, `connect.rs`, `forward.rs`, `target.rs`, `headers.rs`, `body.rs`, `upstream.rs`, `pool.rs`, `rewrite/` | accept loop; CONNECT and tunnels; request filtering; target and host forms; header hygiene; origin connections; HTML injection |
| web | `src/web/mod.rs`, `assets.rs`, `api.rs`, `auth_api.rs`, `guard.rs`, `extract.rs`, `headers.rs`, `serve.rs` | router; static files; JSON handlers; auth gate; JSON extractor; security headers and Host check; accept loop |
| test support | `src/testkit.rs`, `src/web/testkit.rs` | crypto provider init, request builders, router and state builders for tests |

### Interface contract

This is the target contract, in force from Phase 4. Until then the routes are the same without
the `/v1` segment and errors are `{"error": "<message>"}`.

All JSON routes are under `/api/v1`. Bodies are JSON. Errors are
`{"error": {"code": "...", "message": "..."}}` with the status codes below. Times are RFC 3339
UTC strings. "session or token" means the `bloxy_session` cookie or `Authorization: Bearer`;
when `admin.auth_required` is `false` those routes need nothing and session-only routes answer
`403 auth.session_required`.

Old to new: every `/api/<rest>` route becomes `/api/v1/<rest>` with the same method, request
and success body. Nothing else is renamed.

| method and path | auth | request | success |
| --- | --- | --- | --- |
| `GET /`, `/app.js`, `/panels.js`, `/auth.js`, `/style.css` | none | | `200` static file |
| `GET /ca.crt` | none | | `200` PEM, `application/x-x509-ca-cert` |
| `GET /api/v1/healthz` | none | | `200 {"status": "ok"}` |
| `GET /api/v1/auth/state` | none; only the cookie is looked at | | `200 {auth_required, password_set, authenticated, tls}` |
| `POST /api/v1/auth/login` | none | `{password}` | `204` and `Set-Cookie` |
| `POST /api/v1/auth/logout` | session | | `204` and a clearing `Set-Cookie` |
| `POST /api/v1/auth/password` | session | `{current, new}` | `204` |
| `POST /api/v1/auth/token` | session | | `200 {token}` |
| `DELETE /api/v1/auth/token` | session | | `204` |
| `GET /api/v1/status` | session or token | | `200 Status` |
| `GET /api/v1/config` | session or token | | `200 Config` |
| `PUT /api/v1/config` | session or token | `Config` | `200 {ok, restart_required}` |
| `POST /api/v1/reload` | session or token | | `200 {ok}` |
| `POST /api/v1/lists/refresh` | session or token | | `200 {ok, dns_lists, filter_lists}` |
| `GET /api/v1/events` | session or token | query `limit`, default 200, capped at `limits.max_events` | `200 [Event]` |
| `DELETE /api/v1/events` | session or token | | `200 {ok}` |
| `POST /api/v1/domains` | session or token | `{list, action, domain}`; `list` is `blocked` or `allowed`, `action` is `add` or `remove` | `200 {ok, domain}` |

Shapes and limits:

- `Config`: the structure in `src/config/mod.rs`. Unknown keys are rejected. It must pass
  `Config::validate` (rules under **Implementation notes**).
- `Status`: `{version, uptime_seconds, counters, blocked_domains, allowed_domains,
  filter_sources, dns_lists, filter_lists, ca_fingerprint, ca_cached_hosts, config}`.
- `ListStatus`: `{name, url, enabled, bytes, updated, error}`. `Event`: `{time, source, action,
  client, target, reason}`; `target` is cut at 512 bytes and `reason` at 256.
- Password: at least 8 characters, at most 1024 bytes. Token: `bloxy_` plus 64 lowercase hex
  characters, shown once.
- A domain is lowercased, loses a trailing dot, is at most 253 bytes, uses only letters,
  digits, `.`, `-` and `_`, and has no empty label. Anything else is `input.invalid`.
- Request bodies: 16 KiB on `/api/v1/auth/*`, 2 MiB elsewhere.

Error codes:

| status | codes |
| --- | --- |
| 400 | `input.invalid` (malformed JSON, wrong content type, unknown key, failed `Config::validate`, invalid domain, new password too short or too long) |
| 401 | `auth.required` (no usable session or token), `auth.invalid` (wrong password or token) |
| 403 | `auth.session_required` (token or open access on a session-only route), `auth.no_password` (login before a password exists), `host.not_allowed` (`Host` header refused) |
| 404 | `route.not_found` |
| 405 | `route.method_not_allowed` |
| 413 | `input.too_large` |
| 429 | `rate.limited` (lockout; carries `Retry-After`) |
| 500 | `internal` |
| 503 | `auth.busy` (too many password checks in flight; carries `Retry-After`), `store.unavailable` (a read or write of the data directory failed) |

Command line (documented in `docs/api.md` with a test each):

| flag | effect | exit |
| --- | --- | --- |
| `--data-dir <DIR>` | data directory, default `data` | |
| `--update-lists` | download every enabled list before serving | |
| `--log <FILTER>` | `tracing` filter, default `info`; `RUST_LOG` overrides it | |
| `--set-admin-password` | prompt twice, or read one line when stdin is not a terminal; store the hash; exit | 0, or 1 on mismatch or a rejected password |
| `--new-api-token` | print a new token on stdout once; store its hash; exit | 0 |

Proxy answers generated by bloxy itself (`docs/proxy.md`; all `text/plain`):

| status | when |
| --- | --- |
| 400 | `CONNECT` without an authority; no request target; request that cannot be rebuilt |
| 403 | domain blocklist; filter list; destination refused by `net_guard` (Phase 5); `CONNECT` port not allowed (Phase 6) |
| 502 | origin unreachable; origin switched protocols unexpectedly; response could not be filtered |
| 504 | origin did not connect or answer in time (Phase 6) |
| 508 | request already passed through this bloxy instance (Phase 5) |

DNS answers generated by bloxy itself (`docs/dns.md`):

| case | answer |
| --- | --- |
| blocked name | per `dns.block_response`: `0.0.0.0` or `::` with `dns.block_ttl`, NXDOMAIN, or REFUSED |
| every upstream failed | SERVFAIL, echoing the query's EDNS record (Phase 5) |
| opcode other than QUERY | NOTIMP (Phase 5) |
| question count other than one | FORMERR (Phase 5) |
| unparseable message, message with the response bit set, or in-flight limit reached | dropped (Phase 5) |

### Data model

Everything persistent is a file under the data directory, owned by `FsStore`.

| file | key | contents | notes |
| --- | --- | --- | --- |
| `config.json` | one per data directory | `Config`, pretty JSON | a leading byte order mark is tolerated; unknown keys rejected; written atomically |
| `admin-auth.json` | one | `{password_hash, api_token_hash}`, both optional | mode 0600 from creation on Unix; re-read when it changes on disk |
| `ca/bloxy-ca.crt`, `ca/bloxy-ca.key` | one pair | PEM certificate and PKCS#8 key | directory 0700 and key 0600 on Unix; one file without the other is an error, never a reason to generate a new CA |
| `cache/<fnv1a64(url) as 16 hex>.txt` | list URL | raw list text | file mtime is the "updated" time; files for URLs no longer configured are pruned |

In memory only, lost on restart: sessions (token to created and last-seen times), lockout
failures per client key, the event log (bounded ring), counters, the last refresh error per
list URL, the minted-certificate cache, the compiled engines.

### Audit findings and refactor design (planned, Phases 0 to 6)

Added on 2026-12-30. The audit read every file in `src/`, `src/web/assets/`, `Cargo.toml`,
`.github/workflows/release.yml`, `README.md` and `AUTH.md`. Nothing was compiled or run, so
each finding is from reading the code; line numbers are from the tree as it was that day. Where
a finding depends on third-party behaviour that was not confirmed, it says so and the phase
starts with a test that confirms it.

Ids: `R` is a rule in this file the code does not follow, `D` is duplication, `S` is a security
hole, `P` is a pitfall or correctness bug, `B` is a bottleneck. Severity: `high` means lost
data, an exposure in a configuration the README describes, or a cost paid on every request;
`medium` needs an unusual but realistic condition; `low` is hardening or tidiness.

Rule compliance:

| id | sev | where | problem | fix | phase |
| --- | --- | --- | --- | --- | --- |
| R1 | medium | `.github/workflows/release.yml` | No line check exists. CI runs tests only on a push to `main`, with no `rustfmt` or `clippy` gate. The workflow grants `contents: write` to the build jobs, which do not need it. | Add `scripts/check-lines.sh` and `.github/workflows/ci.yml` (line check, format, lints, tests, on every push and pull request). Give `contents: write` to the release job only. | 0 |
| R2 | medium | `src/proxy/mod.rs` (689 lines), `src/web/auth_api.rs` (477), `src/proxy/rewrite.rs` (449), `src/web/assets/index.html` (411), `src/web/assets/style.css` (408) | One file is over the 500-line split target and later phases add to all of the Rust ones. | Split `proxy/mod.rs` and `proxy/rewrite.rs` along their existing section comments; move the router tests out of `web/mod.rs` and `web/auth_api.rs`. | 0 |
| R3 | medium | `src/config.rs` 188-222 and 269-274, `src/auth/mod.rs` 35-47, `src/lists.rs` 107-113 and 121-190, `src/ca.rs` 48-63 and 200-210 | Persistence is direct `std::fs` calls in four modules, each with its own idea of atomicity, permissions and error text. Tests need a temporary directory. | One `Store` trait with `FsStore` and `MemStore` and a contract suite. | 1 |
| R4 | medium | `src/web/api.rs` 187-219, `src/web/mod.rs` 34-68 | Errors are `{"error": "<message>"}` with no machine code, and the web interface branches on the message text (`src/web/assets/app.js` 29). `GET` and `PUT /api/config`, `/api/reload`, `/api/lists/refresh`, `/api/events` and `/api/domains` have no router test. No endpoint is documented outside the README. A body that fails to deserialise gets axum's plain-text rejection, which the interface shows as "Unprocessable Entity". | `docs/api.md`; `src/error.rs`; a JSON extractor that maps rejections to `input.invalid`; `/api/v1`; one integration test per endpoint row and per error code row. | 0, 1, 4 |
| R5 | medium | `src/lists.rs` 15-18, `src/stats.rs` 10, `src/auth/session.rs` 11-13, `src/auth/lockout.rs` 9-11, `src/proxy/rewrite.rs` 22-25, `src/ca.rs` 23-30, `src/auth/mod.rs` 20, `src/dns.rs` 25-27, `src/web/api.rs` 114 and 121 | Tunables are constants in nine files and none is documented for operators. | `limits` section in `Config` plus fixed constants in `src/config/limits.rs`; a row each in `docs/deploy.md`. | 1 |
| R6 | low | `src/auth/session.rs` 32-81, `src/auth/lockout.rs` 46-74, `src/stats.rs` 120-124, `src/state.rs` 77, `src/ca.rs` 154-155 and 180-181 | Time is read directly. Two modules carry parallel `*_at(now)` functions only so tests can fake it; `src/web/auth_api.rs` 351-366 asserts on real elapsed time. | `Clock` trait injected through `AppState`. | 1 |
| R7 | low | repository root | No `docs/`, `history/` or `scripts/`. `AUTH.md` is a finished plan that is listed in `.gitignore`. `Cargo.toml` declares `thiserror` and `url`, which no source file uses. `README.md` ends with a stub `#TODO` section. | Create the directories; archive `AUTH.md`; use `thiserror` in `src/error.rs` and `url` in `Config::validate`; replace the stub with a pointer to this file. | 0, 1 |

Duplication:

| id | sev | where | problem | fix | phase |
| --- | --- | --- | --- | --- | --- |
| D1 | medium | `src/web/mod.rs` 123-169, `src/web/auth_api.rs` 223-301 | `router_with`, `with_peer`, `get`, `post_json`, `with_header` and `text` exist twice, about 50 lines each. | One `src/web/testkit.rs`; tests move to `src/web/tests/`. | 0 |
| D2 | medium | `src/config.rs` 188-196, `src/lists.rs` 107-113, `src/ca.rs` 60-63 and 200-210 | Two copies of write-to-temp-then-rename, both with a fixed temp name, neither syncing the file before the rename; the CA files are written in place with a third routine. | `FsStore::write_atomic` (unique temp name, optional 0600 mode at creation, `sync_all`, rename) is the only writer. | 1 |
| D3 | medium | `src/domains.rs` 58-82, `src/web/api.rs` 156-163, `src/proxy/mod.rs` 564-569 | Three host normalisers and two subdomain matchers with different rules. `edit_domain` accepts text that `DomainSet` later discards without a word, so the interface can list a "blocked" domain that is not blocked. `host_matches_any` allocates a string per pattern per request. | `domains::normalise` is the only normaliser; `edit_domain` rejects what it rejects; the bypass list is compiled into a `DomainSet`. | 2 |
| D4 | medium | `src/web/auth_api.rs` 58-81 and 126-148; `src/auth/cli.rs` 23-30 and 40-46 against `src/web/auth_api.rs` 150-172 and 184-194 | The lockout check, blocking Argon2 call, failure recording and delay are written out in `login` and again in `change_password`. Setting a password and issuing a token are implemented once for the command line and once for the API. | `AuthState::attempt_password`; `auth::set_password` and `auth::issue_token` used by both callers. | 3 |
| D5 | low | `src/dns.rs` 190-195 and 284-292 | `blocked_response` and `servfail` each build the response header by hand. `servfail` parses the query a second time and does not echo EDNS. | `response_skeleton(&request, code)`; `servfail` takes the parsed request. | 5 |
| D6 | low | `src/ca.rs` 241, 262 and 277; `src/web/mod.rs` 124; `src/web/auth_api.rs` 224; `src/web/serve.rs` 142; `src/web/assets/panels.js` 81 and 142; `src/web/assets/auth.js` 47-149; `src/web/assets/app.js` 211-228 | Six copies of the crypto provider install line in tests. In the assets: the list-section lookup twice, the disable-button-run-restore pattern four times, the set-message-and-class pair eight times. | `testkit::install_crypto` (a `Once`); `listSources(section)`, `withBusy(button, task)`, `setMessage(element, text, isError)` in `app.js`. | 0, 4 |
| D7 | low | `src/main.rs` 168-177 and `src/state.rs` 103-109; `src/lists.rs` 166-171 and `src/stats.rs` 120-124; `src/proxy/mod.rs` 111-117 and 238-243, 144-153 and 261-270, 363-368; `src/web/mod.rs` 72-90 | Small repeats: chaining the two list arrays; RFC 3339 formatting; the hyper server builder settings; the blocked-by-domain answer; an `else` branch identical to the code after it; five one-line static handlers. | `Config::list_sources`; one `clock::rfc3339`; `http1_server()`; `blocked_by_domain(...)`; delete the branch; one asset table. | 0, 1 |

Security:

| id | sev | where | problem | fix | phase |
| --- | --- | --- | --- | --- | --- |
| S1 | high when `proxy.listen` is not loopback, else low | `src/proxy/upstream.rs` 85-108, `src/proxy/mod.rs` 194-208, `src/lists.rs` 34-40 | The proxy connects to any host and port a client names. A LAN client reaches the bloxy host's loopback services, including the admin interface on `127.0.0.1:8081`: every such client then shares the lockout bucket of `127.0.0.1`, and has full control when `auth_required` is off, which the README allows on loopback. It also reaches `169.254.169.254`, and the proxy's own port, where a request recurses until file descriptors run out. A public name that resolves to `127.0.0.1` gives a web page the same reach through a proxied browser. The list downloader follows redirects to any address. | `src/net_guard.rs`: resolve, refuse by address class, connect to the address that was checked, then refuse a connection to this host on one of bloxy's ports. A `Via` token stops request loops. The list client gets the same resolver check and a redirect policy. | 5 |
| S2 | medium | `src/proxy/mod.rs` 155-184 | `CONNECT` to any port other than 443 is tunnelled raw, so the proxy relays SMTP, SSH or anything else. A tunnel that is not intercepted is checked against the domain blocklist only, never the filter lists. | `proxy.allowed_connect_ports`; filter check on the CONNECT authority. | 6 |
| S3 | low | `src/web/auth_api.rs` 26-45 | The public `GET /api/auth/state` evaluates `Authorization: Bearer` with no lockout and no delay, so it is an unthrottled oracle for the token. The token is 256 random bits, so guessing is not practical; the route simply bypasses the throttle every other token check has. | `auth/state` looks at the session cookie only. | 3 |
| S4 | high when `admin.listen` is not loopback, else medium | `src/web/auth_api.rs` 52-92 and 112-177, `src/auth/lockout.rs` 13-74 | (a) The lockout is checked before the Argon2 call and recorded after it, so N parallel logins all pass the check: N guesses per window instead of 5. (b) Each guess runs Argon2id (19 MiB) on the blocking pool, which tokio lets grow to 512 threads: an unauthenticated client can hold up to about 9.5 GiB. (c) A password may be as long as axum's 2 MiB body limit. (d) The failure map grows by one entry per address and is pruned only when that address comes back. (e) An IPv6 client can use a fresh address from its /64 for every guess. | Count in-flight attempts against the limit before hashing; a semaphore bounds concurrent Argon2 calls and answers `503 auth.busy` when full; 1024-byte password cap and 16 KiB auth body limit; bounded map with a sweep; key IPv6 by /64. | 3 |
| S5 | medium | `src/config.rs` 188-196 through `src/auth/mod.rs` 45-47; `src/ca.rs` 57-63 and 200-210 | `admin-auth.json` is created with the process umask, usually world-readable, and holds the Argon2 hash. The CA key is written first and restricted to 0600 afterwards, and its directory is created with default permissions. | `FsStore` creates secret files with mode 0600 and `ca/` with 0700, and tightens existing ones at startup. No effect on Windows (see **Gaps**). | 1 |
| S6 | medium | `src/dns.rs` 51-127 and 130-183, `src/proxy/mod.rs` 88-123 and 210-246, `src/web/serve.rs` 49-112, `src/proxy/upstream.rs` 91 | DNS: a message with the response bit set is parsed and answered, so two servers can be made to bounce packets off each other; only the first question of a multi-question message is checked; every UDP packet spawns a task with its own socket and no ceiling; a TCP client can hold a 64 KiB buffer open forever. HTTP listeners: no connection ceiling, no header timeout (hyper needs a timer to be set for one), no TLS handshake timeout, no connect or response timeout to origins, no idle timeout on tunnels. | Message policy from **Decisions**; semaphores on in-flight DNS work and on connections; `TokioTimer` with a header timeout; timeouts on handshake, connect, response head and idle tunnels. | 3 (admin), 5 (DNS), 6 (proxy) |
| S7 | low | `src/web/mod.rs` 72-106, `src/auth/session.rs` 94-105 | The admin interface sends no `Content-Security-Policy`, `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy` or `Cache-Control`. `cookie_value` returns the first `bloxy_session` cookie, so a stale or planted one hides a valid one sent after it. | Header middleware; try every `bloxy_session` value. | 3 |
| S8 | medium when `auth_required` is off, else low | `src/web/mod.rs` 34-68 | The admin interface never looks at the `Host` header. A web page can rebind its own name to `127.0.0.1` and then call the API as same-origin; with authentication off that is full control of the configuration. | Host check on `/api/*` as in **Decisions**. | 3 |
| S9 | medium | `src/proxy/mod.rs` 380-423 and 447-475 | Filtering uses the host from the request line or the CONNECT, but the client's own `Host` header is forwarded untouched. A client can name an allowed host in the URL and a blocked one in `Host`, and an origin that serves both returns the blocked site. | The outbound `Host` is always written from the target. | 6 |
| S10 | medium | `src/lists.rs` 92-105 | The 64 MiB cap is compared with `Content-Length`, which for a compressed response is absent or the compressed size, and then with the body after all of it has been decompressed into memory. A hostile or compromised list host can make bloxy allocate far past the cap. | Read the body in chunks and stop at the cap. | 2 |

Pitfalls and correctness:

| id | sev | where | problem | fix | phase |
| --- | --- | --- | --- | --- | --- |
| P1 | high | `src/auth/mod.rs` 67-86, `src/auth/cli.rs` 23-46, `src/web/auth_api.rs` 168-204 | Credentials are read once at startup. Running `bloxy --set-admin-password` while the server is up, which is what the locked page (`src/web/assets/index.html` 403) and the README (lines 54-55) tell the user to do, changes nothing until a restart. Worse, the next credential change from the interface writes the stale in-memory copy back and erases what the command line stored. Two API credential changes at once can also lose one, because each reads, edits and writes without a lock. | `AuthState` re-reads when the store's credentials revision changes; every change is reload, mutate, save, swap under one mutex. | 3 |
| P2 | medium | `src/web/api.rs` 65-78 and 152-183, `src/state.rs` 101-115 and 183-189, `src/lists.rs` 61-70, `src/web/assets/panels.js` 83-133 | Two config writes at once each read the config, edit it and save; the later save discards the earlier edit, and both use the temp file `config.json.tmp`. Any rebuild clears the list errors from the last refresh. `refresh` rebuilds its result through a map keyed by URL, so two lists with the same URL collapse into one status row, and the interface, which pairs statuses with config entries by position, then toggles or deletes the wrong list. | `AppState::update_config` under a mutex; errors kept per URL; `buffered` keeps order without a map; duplicate URLs rejected; the interface finds a list by URL. | 2 |
| P3 | medium | `src/proxy/rewrite.rs` 102-118 | A chunked HTML response larger than 16 MiB on the wire fails inside `Limited::collect` and the client gets `502`, although the README (lines 161-162) says large pages are served as they arrived. | Buffer chunk by chunk; past the cap, send the buffered chunks followed by the rest of the stream with the original headers. | 6 |
| P4 | low | `src/proxy/rewrite.rs` 184-246, `src/filter.rs` 89-114 | The insertion point is the first `<head` in the bytes, which also matches `<header>`, a `<head>` inside a comment, and stops at a `>` inside a quoted attribute. One selector containing `<` discards every selector. A scriptlet containing `<!--` can swallow the rest of the page. The rewritten response keeps its strong `ETag` and `Accept-Ranges`. | A small scanner that skips comments and quoted attribute values and requires a tag-name boundary; drop unsafe selectors one by one in `cosmetic_payload`; refuse scriptlets containing `<!--`; weaken the `ETag` and drop `Accept-Ranges` on rewritten responses. | 6 |
| P5 | medium | `src/proxy/mod.rs` 140 and 399-416, `src/ca.rs` 142-150, `src/proxy/upstream.rs` 91-98 | `Authority::host()` keeps the brackets of an IPv6 literal (to be confirmed by the first test of the phase). `"[::1]"` then fails as an IP address, as a DNS name and as a TLS server name, and cannot match the blocklist, so IPv6-literal targets do not work at all. | `target.rs` stores the bare host and adds brackets only when building a URL or a `Host` header. | 6 |
| P6 | low | `src/proxy/upstream.rs` 45-83 | A kept-alive origin connection that the origin closed between requests is found out only when the next request fails, and the client gets `502`. | Retry once on a new connection when the request has no body and no response bytes arrived. | 6 |
| P7 | low | `src/web/api.rs` 65-78, `src/main.rs` 119-131, `src/web/assets/index.html` 182-185, `src/config.rs` 96-98, `src/web/assets/app.js` 157-207 and 272-295 | `PUT /api/config` accepts any well-typed config: a zero upstream timeout, no upstreams, a list URL that is not HTTP. Only Ctrl-C is handled, so as process 1 in a container bloxy ignores SIGTERM. A hint and a doc comment still say HTML requests ask for gzip only. The interface polls status every 5 seconds and events every 3, rebuilds every list row each time, and keeps polling in a hidden tab; unticking auto-refresh does not survive signing in again. | `Config::validate`; a SIGTERM arm; correct the two texts; poll only what is visible and re-render only what changed. | 1, 4, 6 |
| P8 | medium | `src/ca.rs` 47-66, `src/config.rs` 188-196 | If either CA file is missing, a new CA is generated over the remaining one, and every client that trusted the old CA breaks. Atomic writes do not sync the temp file before the rename, so a power loss can leave a complete rename of an empty file. | `Store::load_ca` fails when exactly one file exists; `write_atomic` syncs. | 1 |
| P9 | medium | `src/dns.rs` 97-127 and 238-281, `src/config.rs` 56-69 | A query that arrives over TCP is forwarded over UDP. When the answer does not fit, the upstream truncates it and the TCP client receives a truncated answer it cannot retry, so large answers never resolve. Nothing stops `dns.upstreams` from naming bloxy's own DNS listener, which forwards to itself until the timeouts pile up. | TCP in, TCP out; `Config::validate` refuses an upstream equal to `dns.listen`. | 1, 5 |
| P10 | medium | `src/proxy/mod.rs` 160-191 and 351-368, `src/proxy/rewrite.rs` 69-95 | A tunnelled `CONNECT` is answered `200` before the origin is dialled, so an unreachable or refused origin looks like a connection that opened and died. The rewriter runs on any HTML response: a `HEAD` or `304` gets its `Content-Length` replaced by the snippet's, and a `206` gets markup spliced into a byte range. | Dial first in tunnel mode and answer with the real outcome. Rewrite only a `200` to a `GET` with no `Content-Range`, and drop `Range` from requests that will be rewritten. | 6 |
| P11 | medium | `src/state.rs` 101-170, `src/web/api.rs` 65-78 | Every config save recompiles both engines, which takes seconds with the default lists, even when the change is `auth_required` or one blocked domain, and the API call waits for it. Two rebuilds can overlap and the older result can land last. | Rebuild only what the config diff touches; one rebuild at a time. | 2 |

Bottlenecks:

| id | sev | where | problem | fix | phase |
| --- | --- | --- | --- | --- | --- |
| B1 | high | `src/state.rs` 29 and 82-84; callers at `src/dns.rs` 149 and 239, `src/proxy/mod.rs` 155 and 284, `src/web/guard.rs` 34 | `AppState::config()` deep-copies the whole `Config`, including every custom rule, blocked domain and list entry, for each DNS query, each proxied request and each admin request. | Hold `Arc<Config>`; `config()` clones the `Arc`. | 2 |
| B2 | medium | `src/stats.rs` 55-91 with callers in `src/dns.rs` 150-180 and `src/proxy/mod.rs` 252 and 312-314; `src/dns.rs` 102 and 269 | Callers format the client address and target into strings for every allowed request, and `record` throws them away. Each forwarded query zeroes a 64 KiB buffer; each TCP client holds one for the life of the connection. | `record_allowed(source)` and `record_blocked(source, ip, target, reason)`; size the receive buffer from the query's EDNS payload size (512 bytes without EDNS); allocate TCP frames by their length prefix. | 2, 5 |
| B3 | low | `src/proxy/upstream.rs` 25-83 | A session keeps one origin connection. A plain-HTTP client that alternates origins on one proxy connection reconnects every time, and a usable connection is discarded when its session ends. Intercepted tunnels are one origin each and lose little. | Shared bounded idle pool, built only if measured to help. | 6 |
| B4 | low | `src/ca.rs` 96-125 | A burst of CONNECTs to a new host mints one certificate per connection, because lookup and insert are separate steps. The fingerprint is re-hashed on every status poll. | `moka`'s `try_get_with`; compute the fingerprint once at load. | 6 |
| B5 | unknown until measured | `src/filter.rs` 89-114, `src/domains.rs` 18-28, 41-54 and 67-82, `src/state.rs` 129-135 | Every rewritten page asks the engine for its selectors, sorts them and joins them into a fresh string; the cost depends on the lists and was not measured. Every blocklist lookup allocates a lowercased copy of the host. Building the domain set normalises each list entry twice. | Measure `cosmetic_payload` and cache the built snippet per engine only if it is slow; `normalise` returns `Cow` and borrows when the input is already normal; `parse_domain_list` output is inserted without a second pass. | 2, 6 |
| B6 | medium | `src/state.rs` 118-123 and 101-103, `src/lists.rs` 107-113 and 142-164 | List files of several megabytes are read, and the config and lists are written, with blocking calls on async worker threads. | Calls into the `Store` that touch more than metadata run in `spawn_blocking`. | 2 |
| B7 | medium | `src/proxy/rewrite.rs` 102-160, `src/proxy/mod.rs` 351-362 | Decompressing and splicing up to 16 MiB of HTML runs on an async worker thread. Nothing limits how many pages are buffered at once; each can hold the compressed body, the decoded body and the spliced copy. | Run decode and splice in `spawn_blocking` above 64 KiB; a semaphore bounds concurrent rewrites. | 6 |

#### Store seam (Phase 1)

The trait is synchronous. Async callers wrap calls that read or write file contents in
`spawn_blocking`. `FsStore` keeps today's file names, including the FNV-1a cache names from
`Paths::cached_list`, so an existing data directory needs no migration.

```rust
pub trait Store: Send + Sync + 'static {
    fn load_config(&self) -> Result<Option<Config>, StoreError>;        // None: first run
    fn save_config(&self, config: &Config) -> Result<(), StoreError>;
    fn load_credentials(&self) -> Result<Credentials, StoreError>;      // missing file: default
    fn save_credentials(&self, credentials: &Credentials) -> Result<(), StoreError>;
    fn credentials_revision(&self) -> Result<u64, StoreError>;          // changes on every save
    fn load_ca(&self) -> Result<Option<CaMaterial>, StoreError>;        // Err if half present
    fn save_ca(&self, material: &CaMaterial) -> Result<(), StoreError>;
    fn read_list(&self, url: &str) -> Result<Option<String>, StoreError>;
    fn write_list(&self, url: &str, body: &[u8]) -> Result<(), StoreError>;
    fn list_meta(&self, url: &str) -> Result<Option<ListMeta>, StoreError>; // bytes, modified
    fn prune_lists(&self, keep: &[&str]) -> Result<usize, StoreError>;
    fn describe(&self) -> String;                                        // for log lines
}
```

`FsStore::write_atomic(path, bytes, secret)` is the only function that writes a file: unique
temp name in the same directory, created with mode 0600 when `secret` (Unix), `sync_all`,
rename. `FsStore::open` creates the directories, removes stale temp files, and tightens the
modes of existing secret files. `credentials_revision` for `FsStore` is derived from the file's
modification time and length; for `MemStore` it is a counter.

#### Config updates and engine rebuilds (Phase 2)

`AppState::update_config(change)` holds an async mutex for the whole sequence: copy the current
`Config`, apply `change`, run `Config::validate`, save through the store, swap the `Arc`, then
rebuild. `put_config` and `edit_domain` are both callers, so neither can overwrite the other.
The rebuild compares old and new config and does only what changed:

| changed | rebuilt |
| --- | --- |
| `dns.blocklists`, `dns.blocked_domains`, `dns.allowed_domains` | domain set |
| `filtering.enabled`, `filtering.lists`, `filtering.custom_rules` | filter engine |
| `proxy.mitm_bypass` | bypass set |
| anything else | nothing |

`reload` (the API route and startup) rebuilds everything. Rebuilds take a second mutex so they
cannot overlap.

#### Password attempts (Phase 3)

`AuthState::attempt_password(ip, password)` is the only path to Argon2 verification:

1. Map `ip` to its lockout key (IPv4 address, or IPv6 /64).
2. `Tracker::begin(key)`: if recorded failures plus attempts in flight reach
   `limits.lockout_failures`, return `rate.limited` with the retry time; otherwise count this
   attempt as in flight.
3. A password longer than 1024 bytes is a failure without hashing.
4. Take a permit from the verification semaphore (`limits.max_password_verifications`); if none
   is free within 250 ms, return `auth.busy`.
5. Verify in `spawn_blocking`.
6. Success clears the key. Failure records it, waits `limits.login_failure_delay_ms`, and
   returns `auth.invalid`. Either way the in-flight count drops.

`login` and `change_password` call it. The bearer-token check in `require_auth` uses `begin`
and the same recording, without the semaphore, because a SHA-256 compare is cheap.

#### Destination policy (Phase 5)

`net_guard::connect(policy, host, port, timeout)`:

1. Resolve `host` (an IP literal resolves to itself).
2. Classify every address; an IPv4-mapped IPv6 address is classified as its IPv4 address.
   Loopback, unspecified, link-local (`169.254.0.0/16`, `fe80::/10`), multicast and broadcast
   are always refused. Private (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`,
   `100.64.0.0/10`, `fc00::/7`) is refused only when `proxy.block_private_networks` is set.
3. Connect to the first allowed address itself, never to the name again, so a second DNS
   answer cannot differ from the one that was checked.
4. After connecting and before sending anything: if the socket's local address equals its peer
   address and the port is one of bloxy's listeners, close it and refuse. A connection to this
   machine's own LAN address is caught this way without listing interfaces.

Requests the proxy forwards carry `Via: 1.1 bloxy-<random instance id>`. An inbound request
that already carries this instance's token is answered `508`.

The list downloader uses the same classifier through reqwest's `dns_resolver` hook. That hook
is not called for an IP-literal URL, so the initial URL and every redirect target are also
checked by a redirect policy (HTTP and HTTPS only, at most 5 hops).

Tests that talk to a local origin construct `NetPolicy` with a test-only switch that allows
loopback. Without it every proxy integration test is refused by the policy.

#### HTML rewriter (Phase 6)

| condition | result |
| --- | --- |
| request is not `GET`, status is not `200`, or the response has `Content-Range` | streamed through untouched |
| not HTML, undecodable `Content-Encoding`, or `Content-Length` over the cap | streamed through untouched |
| wire body exceeds `limits.max_buffered_html_bytes` while buffering | buffered chunks, then the rest of the stream, original headers |
| decoded body exceeds the cap, or decoding fails | the original bytes and headers |
| origin fails while the body is being read | `502` |
| otherwise | decoded, spliced, sent without `Content-Encoding`, with a new `Content-Length`, a weak `ETag`, and no `Accept-Ranges` |

## Status

```
date|2026-12-30
repo|branch refactor|remote not checked
toolchain|rust-version 1.85 in Cargo.toml; CI uses dtolnay/rust-toolchain@stable; local rustc and cargo versions not recorded
images|none
deps|tokio 1, hyper 1, hyper-util 0.1, axum 0.8, tower 0.5, rustls 0.23 (ring), tokio-rustls 0.26, rcgen 0.14, hickory-proto 0.26, adblock 0.13, reqwest 0.13, moka 0.12, argon2 0.5, subtle 2, clap 4 (requirements from Cargo.toml; pins in Cargo.lock not read); thiserror 2 and url 2 declared but unused
code|bloxy 0.5.0: HTTP/1.1 filtering proxy with TLS interception, DNS blackhole, uBlock Origin filter lists, admin web interface with password and token authentication
suite|cargo test --locked; cargo build --release --locked (release.yml, on push to main only)
phases|none done|0 (scaffolding, CI gates, file splits) not started
```

Nothing has been built for this plan. The planning run could not start a shell, so the test
suite, `rustfmt` and `clippy` were not run and the line counts in **Line budget** were taken
from reading each file to its last line rather than from `wc -l`. Phase 0 begins by measuring
all of that. No dependency is added by any phase. `src/proxy/mod.rs` (689 lines) is the only
file over the 500-line target today.

## Implementation notes (things you would otherwise rediscover)

### Hosts, domains, and list identity

- `domains::normalise` is the one definition of a valid host: trim, drop a trailing dot, at
  most 253 bytes, only ASCII letters, digits, `.`, `-` and `_`, no leading dot, no `..`, then
  lowercase. `DomainSet` matches a host and every parent of it, and checks the allowlist at each
  level before the blocklist, so allowing `cdn.example.com` leaves `example.com` blocked.
- Bypass patterns may be written with a leading dot (`.pinned.test`). Trim it before
  normalising, or the pattern is rejected. The two bypass tests in `src/proxy/mod.rs` (lines
  626-640) state the behaviour to keep.
- Inside the proxy a host is stored bare: `::1`, not `[::1]`. Brackets are added only when a
  URL or a `Host` header is built. A `Host` header omits the port when it is the scheme's
  default.
- A list is identified by its exact URL string. The cache file name is the 64-bit FNV-1a hash
  of that string as 16 hex digits plus `.txt`; keep it, or every installation downloads its
  lists again. The same URL may appear once in `dns.blocklists` and once in `filtering.lists`
  and shares one cache file.
- The web interface sends array settings as one entry per line. `proxy.allowed_connect_ports`
  is an array of numbers, so `collectAndSave` in `app.js` needs a numeric case for it; sent as
  strings it fails to deserialise.

### Config validation (Phase 1)

`Config::validate` returns the first violation as a message that names the key. Rules:

- `dns.upstream_timeout_ms` is between 1 and 60000. When `dns.enabled`, `dns.upstreams` is not
  empty. No upstream equals `dns.listen`, has port 0, or is an unspecified address.
- Every list has a non-empty name and a URL that parses with the `url` crate, has scheme
  `http` or `https`, and has a host. No two entries of the same array share a URL.
- Every entry of `dns.blocked_domains`, `dns.allowed_domains` and `proxy.mitm_bypass` passes
  `domains::normalise`. `admin.tls_hostname`, when set, is an IP address or passes it.
- Every `limits` value is inside the bounds listed in `docs/deploy.md`. `lockout_failures` is
  between 1 and 100 and `login_failure_delay_ms` at most 10000, so the API cannot be used to
  switch the throttle off.
- Later phases add: `admin.allowed_hosts` entries normalise (Phase 3);
  `proxy.allowed_connect_ports` holds ports from 1 to 65535 (Phase 6).

The API is strict: a config that fails is `400 input.invalid` and nothing is saved. Startup is
strict about everything except domain and bypass entries, which are logged and ignored as they
are today, because existing files may contain entries the old code accepted. A fresh install
with `auth_required` on and no password is valid; that is the locked state, not an error.

### Security, authentication, and boundaries

- Argon2id with `Argon2::default()` (19456 KiB, 2 passes, 1 lane). Verification and hashing
  always run in `spawn_blocking`. The salt comes from `argon2::password_hash::rand_core::OsRng`;
  the `rand 0.9` generators implement a different `rand_core` and do not compile there.
- The token check compares SHA-256 hex in constant time and compares against a dummy hash when
  no token is stored, so both cases cost the same. Keep both properties when moving the code.
- Cookie: `bloxy_session=<64 hex>; Path=/; HttpOnly; SameSite=Strict`, plus `Secure` when and
  only when `admin.tls_enabled`. `Secure` over plain HTTP makes the browser drop the cookie and
  login loops silently.
- Cross-site request forgery is prevented by `SameSite=Strict` together with the fact that
  every mutating route accepts only `application/json`. The new JSON extractor in Phase 4 must
  keep rejecting other content types, or a cross-site form post becomes possible.
- The gate is attached with `route_layer`, not `layer`, so an unknown path is `404`, not `401`.
  `ConnectInfo` is inserted by hand in `src/web/serve.rs`; without it every protected request
  is a `500`.
- Admin response headers (Phase 3): `Content-Security-Policy: default-src 'none'; script-src
  'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; form-action
  'self'; frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
  `Referrer-Policy: no-referrer`, and `Cache-Control: no-store` on `/api/*`. The interface has
  no inline script and no `style` attribute in its markup today; `panels.js` sets styles
  through the DOM, which this policy allows. Keep it that way.
- Never log the password, the token, the cookie or the `Authorization` header. Log the client
  address and the outcome.
- Markup injected into pages: a selector containing `<` and a scriptlet containing `</script`
  are refused today (`src/proxy/rewrite.rs` 184-207). Phase 6 adds `</style` and `<!--`.
- `CertAuthority::server_config_for` is resolved once for the admin listener at startup. Leaf
  certificates are valid 365 days and backdated 24 hours; the cache entry lives 24 hours.

### Third-party behaviour

Seen in this repository's code and comments, not re-tested on 2026-12-30:

- `#[serde(default)]` on a struct fills a missing `bool` with `false`. `admin.auth_required`
  and `ListSource.enabled` therefore carry a field-level `default_true`. New fields that must
  default to something other than the type default need the same.
- `reqwest` is built with `rustls-no-provider`; `main` installs the `ring` provider for the
  whole process. Tests must install it too (`testkit::install_crypto`).
- `hyper-util` needs its `server` and `service` features for `TowerToHyperService`.

From knowledge of the libraries, not confirmed against the pinned versions. Each is confirmed
by a test at the start of the phase that depends on it:

- `http::uri::Authority::host()` returns an IPv6 literal with its brackets (Phase 6, `P5`).
- hyper's `http1::Builder::header_read_timeout` has no effect until `.timer(...)` is given a
  timer such as `hyper_util::rt::TokioTimer` (Phases 3 and 6, `S6`).
- reqwest's `dns_resolver` hook is not called for a URL whose host is an IP literal, and
  `Response::chunk()` is available without an extra feature (Phases 2 and 5).
- A TCP socket connected to an address of the local machine reports the same IP as its local
  and peer address on Linux, macOS and Windows (Phase 5, step 4 of **Destination policy**).
- tokio's blocking pool grows to 512 threads by default, and axum's `Json` extractor stops at
  2 MiB by default (Phase 3, `S4`).
- adblock 0.13: `Engine::url_cosmetic_resources` returns host-specific selectors but not
  generic class and id rules, which need `hidden_class_id_selectors` with the page's classes
  and ids; and scriptlets are only produced when a resource library has been loaded, which
  bloxy never does (Phase 6, see **Gaps**).
- moka's `entry_count` lags behind inserts, so "Certificates minted" in the interface can be
  briefly stale.

### Algorithms and failure handling

- Engines are held as `RwLock<Arc<...>>` and swapped whole. A request keeps the engine it
  started with. A rebuild that panics keeps the previous engines.
- DNS forwarding tries each upstream in order and returns the first answer that arrives within
  `dns.upstream_timeout_ms` and carries the query's transaction id. Each forwarded query uses
  its own UDP socket, which keeps the source port random; do not pool those sockets.
- Origin request retry (Phase 6): retry once, on a new connection, only if the request had no
  body and the failure happened before any response byte. Never retry a request with a body.
- Sessions: sliding 24-hour idle expiry, at most 64, oldest evicted. Lockout: failures older
  than the window are dropped when the key is next seen, and by the sweep added in Phase 3.
- The event log keeps blocked events only; allowed requests are counted, not stored.

### Test seams

- `MemStore` and `ManualClock` through `AppState::for_tests()`; no temporary directory and no
  sleeping.
- Every listener gets a `serve_on(listener, ...)` entry point, so a test binds `127.0.0.1:0`
  and reads the port from the listener. The bind-drop-rebind probe in `src/web/serve.rs`
  (lines 145-147) goes away.
- `NetPolicy` has a test-only switch that allows loopback, and takes its resolver as a
  parameter so a test can make a name resolve to any address.
- Counters readable only in tests (`#[cfg(test)]`) report how many Argon2 verifications and
  engine rebuilds ran, for the race tests in Phases 2 and 3.

### Configuration

`set by`: `interface` means `config.json`, editable in the web interface, applied at once;
`interface, restart` is the same but needs a restart; `file, restart` is in `config.json` only
(the interface round-trips it untouched) and read at startup; `build` is a constant in
`src/config/limits.rs`. The `phase` column says when a new key appears; `-` means it exists
today. Defaults of new limits were chosen by the planner and may be changed by Josh.

| key | default | set by | phase | meaning |
| --- | --- | --- | --- | --- |
| `--data-dir` | `data` | command line | - | data directory |
| `--log`, `RUST_LOG` | `info` | command line, environment | - | `tracing` filter; the variable wins |
| `proxy.enabled`, `proxy.listen` | `true`, `127.0.0.1:8080` | interface, restart | - | proxy listener |
| `proxy.mitm_enabled` | `true` | interface | - | intercept HTTPS |
| `proxy.mitm_bypass` | `[]` | interface | - | hosts never intercepted, subdomains included |
| `proxy.block_private_networks` | `false` | interface | 5 | also refuse private LAN destinations |
| `proxy.allowed_connect_ports` | `[443]` | interface | 6 | ports `CONNECT` may name |
| `dns.enabled`, `dns.listen` | `true`, `127.0.0.1:5353` | interface, restart | - | DNS listener, UDP and TCP |
| `dns.upstreams` | `1.1.1.1:53`, `9.9.9.9:53` | interface | - | resolvers, tried in order |
| `dns.upstream_timeout_ms` | `3000` | interface | - | wait per upstream |
| `dns.block_response`, `dns.block_ttl` | `null-address`, `60` | interface | - | answer for a blocked name |
| `dns.blocklists`, `dns.blocked_domains`, `dns.allowed_domains` | one list, `[]`, `[]` | interface | - | what the blackhole blocks and allows |
| `filtering.enabled`, `filtering.cosmetic_filtering` | `true`, `true` | interface | - | network and cosmetic filtering |
| `filtering.lists`, `filtering.custom_rules` | five lists, `[]` | interface | - | filter lists and extra rules |
| `admin.listen` | `127.0.0.1:8081` | interface, restart | - | admin listener |
| `admin.auth_required` | `true` | interface | - | require a session or token |
| `admin.tls_enabled`, `admin.tls_hostname` | `false`, unset | interface, restart | - | HTTPS for the admin listener |
| `admin.allowed_hosts` | `[]` | interface | 3 | extra names accepted in `Host` on `/api/*` |
| `limits.list_fetch_concurrency` | `6` | file, restart | 1 | parallel list downloads |
| `limits.list_fetch_timeout_secs` | `60` | file, restart | 1 | whole-download timeout |
| `limits.list_max_bytes` | `67108864` | file, restart | 1 | largest list, after decompression |
| `limits.max_events` | `2000` | file, restart | 1 | event log length |
| `limits.session_idle_secs`, `limits.max_sessions` | `86400`, `64` | file, restart | 1 | session expiry and count |
| `limits.login_failure_delay_ms` | `500` | file, restart | 1 | wait before a `401 auth.invalid` |
| `limits.lockout_failures`, `limits.lockout_window_secs` | `5`, `900` | file, restart | 1 | lockout threshold and window |
| `limits.max_buffered_html_bytes` | `16777216` | file, restart | 1 | largest page the rewriter buffers |
| `limits.cert_cache_hosts`, `limits.cert_cache_ttl_secs` | `4096`, `86400` | file, restart | 1 | minted-certificate cache |
| `limits.lockout_max_tracked` | `4096` | file, restart | 3 | client keys the lockout remembers |
| `limits.max_password_verifications` | `4` | file, restart | 3 | Argon2 checks running at once |
| `limits.admin_max_connections`, `limits.admin_header_timeout_secs` | `64`, `10` | file, restart | 3 | admin listener ceilings |
| `limits.connect_timeout_secs` | `10` | file, restart | 5 | outbound TCP connect |
| `limits.dns_max_inflight` | `1024` | file, restart | 5 | DNS queries being answered at once |
| `limits.dns_tcp_max_connections`, `limits.dns_tcp_idle_secs` | `256`, `10` | file, restart | 5 | DNS over TCP ceilings |
| `limits.proxy_max_connections` | `1024` | file, restart | 6 | client connections to the proxy |
| `limits.proxy_header_timeout_secs`, `limits.proxy_handshake_timeout_secs` | `30`, `10` | file, restart | 6 | request head and TLS handshake |
| `limits.proxy_response_timeout_secs` | `120` | file, restart | 6 | wait for an origin's response head |
| `limits.proxy_tunnel_idle_secs` | `1800` | file, restart | 6 | idle tunnel or upgraded stream |
| `limits.max_concurrent_rewrites` | `8` | file, restart | 6 | pages buffered for injection at once |
| `limits.upstream_idle_secs`, `limits.upstream_idle_per_origin`, `limits.upstream_idle_total` | `30`, `6`, `256` | file, restart | 6, only if the pool is built | shared idle origin connections |
| `MIN_PASSWORD_CHARS`, `MAX_PASSWORD_BYTES` | `8`, `1024` | build | -, 3 | password length |
| `AUTH_BODY_LIMIT`, `API_BODY_LIMIT` | `16384`, `2097152` | build | 3, 4 | request body sizes |
| `COOKIE_NAME`, `TOKEN_PREFIX` | `bloxy_session`, `bloxy_` | build | - | names scripts and browsers see |
| `LEAF_VALIDITY_DAYS`, `LEAF_BACKDATE_HOURS`, `CA_VALIDITY_DAYS` | `365`, `24`, `3650` | build | - | certificate lifetimes |
| `DEFAULT_EVENT_LIMIT`, `EVENT_TARGET_MAX`, `EVENT_REASON_MAX` | `200`, `512`, `256` | build | - | event query and field sizes |
| `DNS_UDP_QUERY_BUFFER`, `BROTLI_BUFFER` | `4096`, `32768` | build | - | receive and decode buffers |
| `REWRITE_BLOCKING_THRESHOLD`, `ATTEMPT_PERMIT_WAIT_MS` | `65536`, `250` | build | 6, 3 | when the rewriter leaves the async thread; wait for an Argon2 permit |

## Line budget

Counted on 2026-12-30 by reading each file to its last line; not yet measured with `wc -l`
(Phase 0 does that). Files at 300 lines or above are listed. The hard limit is 1000; a file
that reaches it is split to under 500. `scripts/check-lines.sh` warns at 500.

| File | Lines |
| --- | --- |
| `src/proxy/mod.rs` | 689 |
| `src/web/auth_api.rs` | 477 |
| `src/proxy/rewrite.rs` | 449 |
| `src/web/assets/index.html` | 411 |
| `src/web/assets/style.css` | 408 |
| `src/web/mod.rs` | 379 |
| `src/config.rs` | 361 |
| `src/dns.rs` | 348 |
| `src/web/assets/app.js` | 308 |
| `src/filter.rs` | 302 |

Planned ceilings, tests included, for files this plan creates or reshapes:

| File | Ceiling |
| --- | --- |
| `src/proxy/mod.rs`, `body.rs` | 150, 80 |
| `src/proxy/connect.rs`, `forward.rs`, `target.rs`, `headers.rs`, `upstream.rs`, `pool.rs` | 300 each |
| `src/proxy/rewrite/mod.rs`, `coding.rs`, `splice.rs` | 250, 300, 400 |
| `src/web/mod.rs`, `assets.rs`, `extract.rs`, `headers.rs` | 150 each |
| `src/web/auth_api.rs`, `api.rs`, `guard.rs`, `serve.rs` | 300 each |
| `src/web/tests/*.rs`, `src/web/testkit.rs` | 400 each, 150 |
| `src/config/mod.rs`, `limits.rs`, `validate.rs` | 300 each |
| `src/store/mod.rs`, `fs.rs`, `mem.rs`, `contract.rs` | 150, 350, 150, 300 |
| `src/dns/mod.rs`, `handle.rs`, `forward.rs` | 250, 300, 300 |
| `src/net_guard.rs`, `src/error.rs`, `src/clock.rs` | 350, 200, 100 |
| `src/auth/verify.rs` | 250 |
| `src/web/assets/index.html`, `style.css`, `app.js`, `panels.js`, `auth.js` | 470, 440, 400, 250, 200 |
| `docs/*.md`, `history/*.md` | 400 each |

## Gaps (2026-12-30)

Known limits of this design. None is scheduled unless a phase below says so.

| area | gap | why it is accepted for now |
| --- | --- | --- |
| Windows | Secret files rely on inherited directory permissions; the 0600 and 0700 modes are Unix only. | No portable equivalent without a new dependency. `docs/deploy.md` tells Windows users to restrict the data directory. |
| LAN reach | With the default policy a proxy client can reach private LAN addresses through bloxy. | Josh's answer on 2026-12-30: a home proxy has to reach LAN hosts. `proxy.block_private_networks` turns it off. |
| token scope | The bearer token can call `PUT /api/v1/config`, so it can switch `auth_required` off. | The token is an admin credential by the 2026-11-05 decision; only credential management is withheld from it. |
| open mode | With `auth_required` off, session-only routes answer `403`, so the password and token cannot be managed from the interface. | Use the command-line flags; documented in `docs/api.md`. |
| config edits | `PUT /api/v1/config` replaces the whole config. Two browser tabs editing at once: the later save wins. | One admin identity. Revisions are out of scope. |
| cosmetic filters and page policy | A page whose `Content-Security-Policy` forbids inline style or script ignores the injected block, so cosmetic filters do not apply there. | Rewriting a site's policy is out of scope. |
| generic cosmetic rules | Probably not applied at all (see `unverified`). | Phase 6 adds a test that states the real behaviour and corrects the README. Applying them needs the page's classes and ids and is out of scope. |
| scriptlets | Probably never injected (see `unverified`). | Same: Phase 6 tests it and corrects the README. |
| event log | A blocked event keeps the full URL, query string included, in memory and shows it in the interface. | The log is bounded, in memory only, and behind the admin gate. |
| session lookup | The session token is looked up in a hash map, not compared in constant time. | 256 random bits; timing gives nothing usable. |
| memory | The filter engine is built in debug mode so a blocked event can name its rule; that keeps every rule's text in memory. | The interface needs the rule text. |
| lockout | Clients behind one address share a lockout bucket and can lock each other out for 15 minutes. | Unchanged from the 2026-11-05 decision. |
| shutdown | Ctrl-C and SIGTERM stop the process without draining connections. | Nothing is lost: every write is atomic. |
| startup | Listeners start only after the engines are built, which takes seconds with the default lists. | Serving unfiltered traffic before the lists load would be worse. |
| DNS | Upstreams are plain UDP and TCP. `HTTPS` and `SVCB` answers are forwarded, so a client can still learn of an HTTP/3 endpoint. | Already in the README's limitations. |
| CI supply chain | Actions are pinned by tag, not commit, and no `cargo audit` runs. | Needs network access to look up the commits; not done in the planning run. |
| `unverified` | The test suite, `rustfmt` and `clippy` state on this branch; exact versions in `Cargo.lock`; and every item under "From knowledge of the libraries" in **Third-party behaviour**. | Confirmed in the phase that first depends on each item; Phase 0 measures the baseline. |

## Phases

No phase is finished yet. When one is, it gets a row here and a file in `history/` holding its
plan section as it was worked and its progress log.

| phase | what it covered | record |
| --- | --- | --- |
| | none yet | |

The order follows the reuse rule: Phase 0 makes room and adds the gates, Phase 1 builds the
seams the later phases reuse, Phases 2 to 6 fix findings on top of them. The fixes that matter
most are `P1` and `S4` (Phase 3), `S1` (Phase 5), `B1` (Phase 2) and `S5` (Phase 1). If Josh
wants them sooner, `P1`, `S3` and `S5` can each be done as a small change on the current code
before Phase 1; that is a change to this plan and goes through him.

Phase 0 adds the line check, the CI gates, the contract documents and the `history/` directory,
and splits the files that are over or near the line target. It changes no behaviour. It touches
`src/proxy/` and `src/web/`, so every check in **How to verify each phase** applies.

### Phase 0: scaffolding, CI gates, and file splits `[ ]`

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

1. `[ ]` Baseline. Run `cargo test --locked`, `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings` and `wc -l` on every file in **Line budget**. Record versions (`rustc --version`, `cargo --version`), pass and fail counts, and the measured line counts in **Progress log**; correct **Status** and **Line budget** where they differ. Fix formatting and lint findings without changing behaviour; where a lint fix would change behaviour, add `#[allow(...)]` with a one-line reason and log it.
2. `[ ]` `scripts/check-lines.sh` (`R1`): adapt the reference script. Scan `src`, `scripts`, `docs`, `history`, `.github`. Skip `refactor.md`, `EXTMPLT.md`, `Cargo.lock`, `target/`. Print `E|path|lines` and exit 1 at 1000, `W|path|lines` at 500.
3. `[ ]` CI (`R1`): `ci.yml` runs on every push and pull request: the line check and `cargo fmt --all -- --check` on Linux; `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` on the same three-platform matrix `release.yml` uses. In `release.yml` set top-level `permissions: contents: read` and give `contents: write` to the `release` job only.
4. `[ ]` Contract documents as the code is today (`R4`, `R5`, `R7`): `docs/api.md` (every route in `web::router`, its auth, request and response, the `{"error": "<message>"}` shape, every message string the handlers return, the five command-line flags); `docs/deploy.md` (data directory layout, every `config.json` key, every constant named in `R5` as a `build` row); `docs/proxy.md` and `docs/dns.md` (the answers bloxy generates itself, from the tables under **Interface contract** minus the rows marked with a later phase). Mark each row that has no test yet.
5. `[ ]` `history/` (`R7`): create `history/plan-log.md` from the template in `EXTMPLT.md` and move the 2026-12-30 planning entry from **Progress log** into it. Move `AUTH.md` unchanged to `history/auth-plan.md` and delete the `AUTH.md` line from `.gitignore`.
6. `[ ]` Test support (`D1`, `D6`): `src/testkit.rs` (`#[cfg(test)]`) with `install_crypto()` behind a `Once`, used by the tests in `src/ca.rs`, `src/web/` and `src/web/serve.rs` instead of the six inline calls. `src/web/testkit.rs` with `router_with`, `with_peer`, `get`, `post_json`, `delete`, `with_header`, `text`, `login`. Move the tests of `src/web/mod.rs` to `src/web/tests/gate.rs` and those of `src/web/auth_api.rs` to `src/web/tests/credentials.rs`; delete both helper copies.
7. `[ ]` Split `src/proxy/mod.rs` by moving code, with `pub(super)` visibility and no edits to bodies (`R2`): `body.rs` gets `ProxyBody`, `full_body`, `empty_body`, `simple`; `headers.rs` gets `HOP_BY_HOP`, `sanitise_response`, `strip_hop_by_hop`, `connection_tokens`, `header_str`, `header_contains`; `target.rs` gets `Origin`, `Target`, `resolve_target`, `build_url`, `websocket_url`, `host_matches_any`; `connect.rs` gets `handle_connect`, `tunnel`, `intercept_tls`; `forward.rs` gets `forward`, `build_outbound`, `relay_upgrade`; `mod.rs` keeps `Proxy`, `Session`, `serve`, `handle`. Each test moves with the function it tests.
8. `[ ]` Split `src/proxy/rewrite.rs` the same way (`R2`): `rewrite/mod.rs` gets `is_rewritable_html`, `inject`, the size constants; `coding.rs` gets `Coding`, `decode`, `read_all` and their tests; `splice.rs` gets `build_snippet`, `splice`, `insertion_point`, `find_ascii_ci` and their tests.
9. `[ ]` Small duplicates that are pure tidying (`D7`): one `http1_server()` in `src/proxy/mod.rs` used by `serve` and `intercept_tls`; one `blocked_by_domain(...)` used by `handle_connect` and `forward`; delete the `else` branch at `src/proxy/mod.rs` 363-365, which repeats the line after it; `src/web/assets.rs` serves the five static files from one table.
10. `[ ]` `README.md`: update **Layout** for the new files; replace the `#TODO` stub at the end with one line pointing to `refactor.md`.
11. `[ ]` Check by hand: start `cargo run -- --data-dir /tmp/bloxy-p0`, set a password, sign in to `http://127.0.0.1:8081`, load one HTTP and one HTTPS page through `curl -x http://127.0.0.1:8080` (the HTTPS one with `--cacert /tmp/bloxy-p0/ca/bloxy-ca.crt`), and run `dig @127.0.0.1 -p 5353 example.com`. Expect the same results as on the commit before this phase. Run `scripts/check-lines.sh` and expect no `E` line.
12. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-00-scaffolding.md` and add one row to the table under **Phases**.
13. `[ ]` Commit: `chore: line check, CI gates, contract docs, and module splits`.

Phase 1 adds the clock, the error type, the `config` module with limits and validation, and the
`Store` seam, and moves every file access behind it. It builds on the splits of Phase 0. The
design is in **Store seam** under **Architecture** and **Config validation** under
**Implementation notes**. It touches every module that reads or writes a file.

### Phase 1: clock, error type, config module, and the Store seam `[ ]`

Files: new `src/clock.rs`, `src/error.rs`, `src/config/mod.rs`, `src/config/limits.rs`,
`src/config/validate.rs`, `src/store/mod.rs`, `src/store/fs.rs`, `src/store/mem.rs`,
`src/store/contract.rs`; changed `src/main.rs`, `src/state.rs`, `src/auth/mod.rs`,
`src/auth/cli.rs`, `src/auth/session.rs`, `src/auth/lockout.rs`, `src/lists.rs`, `src/ca.rs`,
`src/stats.rs`, `src/proxy/rewrite/mod.rs`, `src/web/api.rs`, `src/web/auth_api.rs`,
`src/web/guard.rs`, `src/web/testkit.rs`, `docs/api.md`, `docs/deploy.md`, `README.md`; removed
`src/config.rs`.

Reuse: `config::write_json_atomic` becomes the body of `FsStore::write_atomic`; `Paths` moves
into `src/store/fs.rs` and stops being public, keeping `cached_list`'s hash; `Config::load`'s
byte-order-mark handling; `ca::write_private_key` is deleted in favour of `write_atomic`;
`ApiError` becomes `error::Error`; the `*_at(now)` functions in `session.rs` and `lockout.rs`
become the only implementations, fed by the clock; `AppState::for_tests`; `thiserror` and
`url`, already in `Cargo.toml`. No new dependency and no route change.

1. `[ ]` `src/clock.rs` (`R6`): `Clock` with `now() -> Instant` and `now_utc() -> OffsetDateTime`, `SystemClock`, test-only `ManualClock` with `advance`, and `rfc3339(OffsetDateTime)` (`D7`). Give it to `session::Store`, `lockout::Tracker`, `Stats`, `AppState.started`, the list timestamps and certificate validity in `src/ca.rs`. Replace the elapsed-time assertion in the credentials test with a manual clock.
2. `[ ]` `src/error.rs` (`R4`): one `Error` with a kind per row of the error-code table, each kind giving its status and code; `StoreError` converting into `store.unavailable`. `IntoResponse` still renders `{"error": "<message>"}` in this phase; Phase 4 switches the rendering. Handlers and the gate return it instead of `ApiError` and ad hoc JSON.
3. `[ ]` `src/config/` (`R5`): move the schema to `mod.rs`; add `LimitsConfig` as `Config.limits` with serde defaults equal to the constants it replaces (the Phase 1 rows of **Configuration**); move the `build` constants to `limits.rs`; add `Config::list_sources()` (`D7`) and use it in `src/main.rs` and `src/state.rs`. Consumers take their limits at construction. Fix the stale doc comment on `cosmetic_filtering` (`P7`).
4. `[ ]` `Config::validate` (`P7`, `P9`) in `validate.rs` with the rules under **Config validation**, using the `url` crate for list URLs. Call it on startup and in `put_config` and `edit_domain`.
5. `[ ]` `src/store/` (`R3`, `D2`, `S5`, `P8`): the trait as specified; `FsStore` with `write_atomic` (unique temp name, 0600 at creation for secrets on Unix, `sync_all`, rename), directory creation with `ca/` at 0700, removal of stale temp files and tightening of existing secret files at open, and `load_ca` failing when exactly one CA file exists; `MemStore`.
6. `[ ]` `src/store/contract.rs`: one generic suite run against `MemStore` and against `FsStore` on a temporary directory, with a case for every trait method: round trip, missing state, replace, list write then read then meta then prune, revision changes on every credentials save, half-present CA is an error. `FsStore` alone: secret files are 0600 from creation (Unix), no temp file remains after a write, and a 0.5.0-style directory (fixture written with the old file names) loads.
7. `[ ]` Wire it: `main` builds `FsStore` from `--data-dir`; `AppState::new(store, clock)`; `CertAuthority::load_or_create`, `lists::*`, `Credentials` and `auth::cli` take the store; `AppState::for_tests()` uses `MemStore` and `ManualClock`; `state.paths` is removed and log lines use `store.describe()`. After this step `rg "std::fs" src --glob '!src/store/**'` finds nothing.
8. `[ ]` Tests: one per validation rule; session and lockout tests driven by `ManualClock`; a table test that every error kind has a unique code and that each code appears in `docs/api.md` (read with `include_str!`).
9. `[ ]` Documentation: `docs/deploy.md` gets the `limits` rows, file modes and the Windows note; `README.md` mentions `limits` and the CA-file error; update **Data model**, **Configuration** and **Gaps** here.
10. `[ ]` Check by hand: copy a data directory made by the previous commit, start bloxy on it, and confirm the CA fingerprint in the log is unchanged and no list is downloaded again. On a fresh directory set a password and run `stat -c '%a' data/admin-auth.json data/ca/bloxy-ca.key data/ca` (expect `600 600 700`). Delete `data/ca/bloxy-ca.key` and start: expect an error naming the file and an untouched `bloxy-ca.crt`. Put `"upstream_timeout_ms": 0` in `config.json` and start: expect an error naming the key.
11. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-01-core-seams.md` and add one row to the table under **Phases**.
12. `[ ]` Commit: `core: clock, error type, config limits and validation, Store seam`.

Phase 2 makes the shared state cheap to read and safe to change, unifies host matching, and
fixes list handling. It builds on the `Store` and `Config::validate` of Phase 1. The design is
in **Config updates and engine rebuilds** under **Architecture**. It touches `src/state.rs`
and call sites in the DNS, proxy and web modules.

### Phase 2: shared state, host matching, stats, and lists `[ ]`

Files: changed `src/state.rs`, `src/domains.rs`, `src/stats.rs`, `src/lists.rs`, `src/dns.rs`,
`src/proxy/connect.rs`, `src/proxy/forward.rs`, `src/proxy/target.rs`, `src/web/api.rs`,
`src/web/guard.rs`, `src/web/auth_api.rs`, `src/main.rs`, `src/web/assets/panels.js`,
`src/web/tests/`, `docs/api.md`, `docs/deploy.md`; new `src/web/tests/config.rs`.

Reuse: `domains::normalise`, `DomainSet` and `suffixes` (for the bypass list and for
`edit_domain`); `AppState::set_config` becomes `update_config`; `lists::refresh` keeps its
shape with `buffered` in place of `buffer_unordered`; the two bypass tests move to the new
matcher unchanged. No new dependency or route.

1. `[ ]` `B1`: `AppState` holds `RwLock<Arc<Config>>` and `config()` returns the `Arc`. Update every caller; none may clone the `Config` on a request path.
2. `[ ]` `P2`, `P11`: `AppState::update_config` as designed, with the rebuild table; `put_config` and `edit_domain` call it; rebuilds are serialised by their own mutex; `reload` still rebuilds everything.
3. `[ ]` `D3`: `edit_domain` uses `domains::normalise` and answers `400` for a host it rejects. `proxy.mitm_bypass` is compiled into an `Arc<DomainSet>` on `AppState` (leading dot trimmed first) and `host_matches_any` is deleted.
4. `[ ]` `B5` (domain part): `normalise` returns `Cow<str>` and borrows when the input is already normal; `parse_domain_list` output goes into the set through an insert that does not normalise again.
5. `[ ]` `B2` (stats part): `Stats::record_allowed(source)` and `Stats::record_blocked(source, ip, target, reason)`; callers stop building strings for allowed requests. The event JSON is unchanged.
6. `[ ]` `S10`, `B6`: `fetch_one` reads the body with `Response::chunk()` and stops with an error once `limits.list_max_bytes` is passed; list reads for a rebuild, list writes and config saves go through the store inside `spawn_blocking`.
7. `[ ]` `P2` (lists): `refresh` keeps order with `buffered`, so the URL map goes; the last refresh error of each URL is kept on `AppState` until that URL refreshes successfully or leaves the config, and `statuses` merges it in. In `panels.js`, a list row finds its config entry by URL at click time, through one `listSources(section)` helper (`D6`).
8. `[ ]` Tests: 50 concurrent `POST /api/domains` adds all survive; a rebuild-plan test per row of the table, using the test-only rebuild counter (toggling `auth_required` rebuilds nothing); an invalid domain is `400` and not saved; a duplicate list URL is `400`; a refresh error is still reported after a later config save; a list body over the cap fails without being buffered whole (local test server, small cap); router tests for `GET` and `PUT /api/config`, `/api/reload`, `/api/events`.
9. `[ ]` Documentation: `docs/api.md` (the new `400` cases), `docs/deploy.md`; update **Implementation notes** here if the rebuild table changed.
10. `[ ]` Check by hand: with the default lists loaded, add a blocked domain in the interface and confirm the log shows a domain-set rebuild only and the save returns in well under a second; untick "Require a password" and confirm no rebuild is logged; `dig` a name under the new domain and get `0.0.0.0`; add the same list URL twice and see the error message.
11. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-02-state-and-lists.md` and add one row to the table under **Phases**.
12. `[ ]` Commit: `state: shared config, serialised updates, partial rebuilds, one host matcher`.

Phase 3 fixes credential handling and hardens the admin listener. It builds on the store
revision and clock of Phase 1. The design is in **Password attempts** under **Architecture**
and **Security, authentication, and boundaries** under **Implementation notes**. It touches
`src/auth/` and `src/web/`.

### Phase 3: credentials, lockout, and the admin listener `[ ]`

Files: new `src/auth/verify.rs`, `src/web/headers.rs`, `src/web/tests/hardening.rs`; changed
`src/auth/mod.rs`, `src/auth/cli.rs`, `src/auth/session.rs`, `src/auth/lockout.rs`,
`src/web/auth_api.rs`, `src/web/guard.rs`, `src/web/serve.rs`, `src/web/mod.rs`,
`src/config/mod.rs`, `src/config/limits.rs`, `src/config/validate.rs`,
`src/web/assets/index.html`, `docs/api.md`, `docs/deploy.md`, `README.md`.

Reuse: `hash_password`, `verify_password`, `new_api_token`, `Credentials::accepts_token`;
`lockout::Tracker` and `session::Store` (extended, not replaced); `guard::locked_out` and
`guard::invalid_credentials`; `Store::credentials_revision`; the accept loop in
`src/web/serve.rs`. New config keys are the Phase 3 rows of **Configuration**. No new
dependency or route.

1. `[ ]` `P1`: `AuthState::credentials()` re-reads from the store when `credentials_revision` has changed, checking at most once a second by the clock. `AuthState::update(change)` does reload, mutate, save, swap under one mutex, and every writer uses it.
2. `[ ]` `D4`: `auth::set_password(store, password)` and `auth::issue_token(store)` hold the length rule, hashing and saving once; `auth::cli` and the handlers call them. `src/auth/verify.rs` holds `AuthState::attempt_password` as designed; `login` and `change_password` call it.
3. `[ ]` `S4`: `Tracker::begin` counts in-flight attempts with failures; the verification semaphore answers `503` with `Retry-After` when no permit is free in time; passwords over `MAX_PASSWORD_BYTES` are refused before hashing; `DefaultBodyLimit` of `AUTH_BODY_LIMIT` on the auth routes; the tracker holds at most `limits.lockout_max_tracked` keys, sweeping expired ones and then evicting the oldest; IPv6 addresses are keyed by /64.
4. `[ ]` `S3`: `auth_state` reports `authenticated` from the cookie only.
5. `[ ]` `S7`: `session::cookie_values` yields every `bloxy_session` value and the gate accepts the first that is a live session. `src/web/headers.rs` adds the response headers listed under **Implementation notes** to every response.
6. `[ ]` `S8`: the same middleware refuses `/api/*` requests whose `Host` is not an IP literal, `localhost`, `admin.tls_hostname` or an entry of `admin.allowed_hosts`, with `403`. Add the `admin.allowed_hosts` field to the Admin tab.
7. `[ ]` `S6` (admin): `serve_on(listener, state, app)`; a semaphore of `limits.admin_max_connections` taken before `accept`; a timeout around the TLS handshake; `http1::Builder::timer(TokioTimer::new())` with `header_read_timeout`. First a test that a client which sends half a request line is disconnected after the timeout, to confirm the timer behaviour.
8. `[ ]` Tests: a password stored through `auth::set_password` on the same store after the state was built lets `login` succeed without a restart, and a token issued afterwards from the API leaves that password in place; 20 concurrent wrong logins run at most `lockout_failures` verifications (test counter) and the rest are `429`; a full semaphore gives `503`; an oversized password is refused without a verification; two addresses in one IPv6 /64 share a bucket; the tracker never exceeds its cap; `auth/state` with a valid bearer token says `authenticated: false`; a dead cookie followed by a live one is accepted; the headers are present on `/` and on an API route; `Host: evil.example` is `403` and `Host: 127.0.0.1:8081` is not.
9. `[ ]` Documentation: `docs/api.md` (the `503`, the Host rule, the body limits), `docs/deploy.md` (new keys), `README.md` (a password set while bloxy runs takes effect at once; `admin.allowed_hosts`); update **Gaps** here.
10. `[ ]` Check by hand: start with no password and open the interface (locked page); run `bloxy --set-admin-password` in a second terminal; reload and sign in without restarting. Generate a token in the interface, then confirm `admin-auth.json` still has `password_hash`. Run 20 parallel `curl` logins with a wrong password and count five `401` and fifteen `429`. `curl -H 'Host: evil.example' http://127.0.0.1:8081/api/status` gives `403`. `curl -I http://127.0.0.1:8081/` shows the policy header.
11. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-03-admin-hardening.md` and add one row to the table under **Phases**.
12. `[ ]` Commit: `admin: live credentials, race-free lockout, bounded hashing, headers, Host check`.

Phase 4 moves the admin API to `/api/v1` with coded errors and brings the web interface along.
It builds on `src/error.rs` from Phase 1. The contract is **Interface contract** under
**Architecture**. It touches `src/web/` and its assets. This is the one phase that breaks
existing API clients.

### Phase 4: `/api/v1`, error envelope, and the web interface `[ ]`

Files: new `src/web/extract.rs`, `src/web/tests/contract.rs`; changed `src/web/mod.rs`,
`src/web/api.rs`, `src/web/auth_api.rs`, `src/web/guard.rs`, `src/error.rs`,
`src/web/assets/app.js`, `src/web/assets/panels.js`, `src/web/assets/auth.js`,
`src/web/assets/index.html`, `src/web/tests/*.rs`, `src/web/testkit.rs`, `docs/api.md`,
`README.md`, `Cargo.toml`, `Cargo.lock`.

Reuse: the handlers as they are (only their paths and error rendering change);
`error::Error`; `api()` in `app.js` as the single place that knows the prefix and the error
shape; the existing `data-config` binding for new fields. No new dependency.

1. `[ ]` Router (`R4`): one `ROUTES` table (method, path, auth class, handler) builds the router under `/api/v1`; add `GET /api/v1/healthz`; a fallback answers `404 route.not_found` for any other `/api/...` path, including the old ones, and `405 route.method_not_allowed` for a known path with the wrong method.
2. `[ ]` Errors: `Error`'s `IntoResponse` renders `{"error": {"code", "message"}}`. `src/web/extract.rs` provides the JSON extractor used by every handler; it maps a malformed body, a wrong content type and a failed deserialisation to `400 input.invalid`, and an oversized body to `413 input.too_large`. `API_BODY_LIMIT` is set explicitly.
3. `[ ]` Interface: `api()` adds the `/api/v1` prefix and reads `error.code` and `error.message`; the login overlay appears on `auth.required` only. Add `withBusy` and `setMessage` and use them in place of the repeated patterns (`D6`).
4. `[ ]` Interface polling (`P7`): status is polled only while the document is visible; events only while their tab is shown, auto-refresh is ticked and the document is visible; the lists and domain chips are re-rendered only when their data changed; the auto-refresh choice survives signing in again. Correct the hint at `index.html` 182-185: requests for pages advertise gzip, deflate, brotli and zstd.
5. `[ ]` Tests in `src/web/tests/contract.rs`: one case per row of the endpoint table and one per error code, table-driven; a test that the paths in `ROUTES` and the rows of `docs/api.md` are the same set.
6. `[ ]` Version and documentation: `Cargo.toml` to `0.6.0` with `Cargo.lock`; rewrite `docs/api.md` for v1; update the `curl` examples and add an upgrade note in `README.md`.
7. `[ ]` Check by hand: go through every tab of the interface and use each control once; sign out and in; with a token, `curl` `/api/v1/status` (200) and `/api/status` (404 with `route.not_found`); send a config with an unknown key and read the `input.invalid` message in the save indicator; open the browser's network panel, switch to another browser tab for a minute, and confirm no request was sent meanwhile.
8. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-04-api-v1.md` and add one row to the table under **Phases**.
9. `[ ]` Commit: `api: move the admin API to /api/v1 with coded errors`.

Phase 5 adds the destination policy and makes the DNS server strict. It builds on
`Config::validate` and the limits of Phase 1. The design is in **Destination policy** under
**Architecture** and the DNS rows of **Decisions**. It touches `src/proxy/`, `src/lists.rs`
and `src/dns.rs`.

### Phase 5: destination policy and DNS `[ ]`

Files: new `src/net_guard.rs`, `src/proxy/testkit.rs`, `src/dns/mod.rs`, `src/dns/handle.rs`,
`src/dns/forward.rs`; changed `src/proxy/upstream.rs`, `src/proxy/connect.rs`,
`src/proxy/forward.rs`, `src/proxy/headers.rs`, `src/proxy/mod.rs`, `src/lists.rs`,
`src/state.rs`, `src/config/mod.rs`, `src/config/limits.rs`, `src/config/validate.rs`,
`src/web/assets/index.html`, `docs/proxy.md`, `docs/dns.md`, `docs/deploy.md`, `README.md`;
removed `src/dns.rs`.

Reuse: `Upstream::connect` and `tunnel` as the only two dial sites; `lists::client` as the only
reqwest client; `blocked_response` as the base of `response_skeleton`; `forward_once` for the
UDP path; `proxy::body::simple` for refusals; `Stats::record_blocked` for refused
destinations. New config keys are the Phase 5 rows of **Configuration**. No new dependency.

1. `[ ]` Confirm the assumptions this phase rests on with tests written first: a socket connected to this machine's own address reports equal local and peer IPs; reqwest does not call `dns_resolver` for an IP-literal URL. Record the results in **Progress log**; if either is false, stop and ask Josh.
2. `[ ]` `src/net_guard.rs` (`S1`): `classify`, `NetPolicy`, and `connect` as designed, with `limits.connect_timeout_secs`. `Upstream::connect` and `tunnel` call it; a refusal is `403` with a blocked event whose reason is `destination policy`. `rg "TcpStream::connect" src` then finds only `net_guard.rs` and tests.
3. `[ ]` Loop guard (`S1`): forwarded requests carry the `Via` token; a request that arrives with it is `508`.
4. `[ ]` List downloads (`S1`): `lists::client` gets the resolver that applies `classify` and a redirect policy (HTTP and HTTPS only, IP-literal hosts classified, at most 5 hops).
5. `[ ]` `proxy.block_private_networks` in the config, the Proxy tab and `docs/deploy.md`.
6. `[ ]` Split `src/dns.rs` into `src/dns/` by moving code: listeners in `mod.rs`, `handle_query`, `blocked_response` and `servfail` in `handle.rs`, `forward` and `forward_once` in `forward.rs`.
7. `[ ]` `S6` (DNS), `D5`: drop messages with the response bit; NOTIMP for other opcodes; FORMERR unless there is exactly one question; `response_skeleton(&request, code)` used by the blocked answer, SERVFAIL, NOTIMP and FORMERR, so SERVFAIL echoes EDNS and no longer re-parses the query.
8. `[ ]` `P9`: `forward` takes the client's transport; TCP queries go to each upstream over TCP with the two-byte length prefix and the same timeout.
9. `[ ]` `B2` (DNS part), `S6`: the UDP receive buffer is sized from the query's EDNS payload size (512 without EDNS); the TCP handler allocates each frame by its length prefix; a semaphore of `limits.dns_max_inflight` covers UDP work (a query that finds it full is dropped and counted); TCP connections are capped and closed after `limits.dns_tcp_idle_secs` without a complete frame.
10. `[ ]` Tests: a table for `classify` including mapped and unique-local IPv6; `connect` refuses loopback, `169.254.169.254`, and a name the test resolver points at `127.0.0.1`, and reaches a private address unless the flag is set; the self-connection refusal; `508` on a looped request; a list redirect to loopback fails; each DNS policy row; SERVFAIL carries the OPT record; a TCP client gets a 3000-byte answer from a fake TCP upstream; a truncated UDP answer is relayed; the in-flight cap. Proxy tests use `src/proxy/testkit.rs` (a local origin server and a policy that allows loopback).
11. `[ ]` Documentation: `docs/proxy.md`, `docs/dns.md`, `docs/deploy.md`; the README's "Pointing clients at it" and "Limitations" (upstream DNS now also uses TCP); update **Gaps** here.
12. `[ ]` Check by hand: `curl -x http://127.0.0.1:8080 http://127.0.0.1:8081/` gives `403`; the same for `http://169.254.169.254/` and, with `proxy.listen` on a LAN address, for that address and port; a host on the LAN is reachable, and is refused after ticking the new box; `dig +tcp @127.0.0.1 -p 5353 DNSKEY org` returns a full answer; `dig @127.0.0.1 -p 5353 example.com` still works; a blocked event with reason `destination policy` appears in the interface.
13. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-05-net-guard-dns.md` and add one row to the table under **Phases**.
14. `[ ]` Commit: `net: outbound destination policy; dns: strict messages and TCP upstream`.

Phase 6 hardens the proxy, fixes the HTML rewriter, and removes the remaining bottlenecks. It
builds on `net_guard` (Phase 5), the bypass set (Phase 2) and the limits (Phase 1). The design
is in **HTML rewriter** under **Architecture** and the retry rule under **Algorithms and
failure handling**. It touches `src/proxy/`, `src/ca.rs`, `src/filter.rs` and `src/main.rs`.

### Phase 6: proxy hardening, rewriter, and connection reuse `[ ]`

Files: new `src/proxy/pool.rs` (only if step 9 says so); changed `src/proxy/mod.rs`,
`src/proxy/connect.rs`, `src/proxy/forward.rs`, `src/proxy/target.rs`,
`src/proxy/headers.rs`, `src/proxy/upstream.rs`, `src/proxy/rewrite/mod.rs`,
`src/proxy/rewrite/splice.rs`, `src/filter.rs`, `src/ca.rs`, `src/main.rs`,
`src/config/mod.rs`, `src/config/limits.rs`, `src/config/validate.rs`,
`src/web/assets/index.html`, `src/web/assets/app.js`, `docs/proxy.md`, `docs/deploy.md`,
`README.md`.

Reuse: `FilterEngine::check` for the CONNECT check; `net_guard::connect` for the early dial;
`resolve_target` and `build_url` as the one place host forms are decided; `Upstream::send` for
the retry; `http1_server()` for the timeouts; `read_all`'s cap-plus-one rule for the streaming
buffer; moka, already a dependency, for coalescing. New config keys are the Phase 6 rows of
**Configuration**. No new dependency.

1. `[ ]` Confirm with tests written first: `Authority::host()` keeps IPv6 brackets (`P5`); a generic rule such as `##.ad-banner` does or does not appear in `cosmetic_payload`, and a `+js(...)` rule does or does not produce a script (the two `unverified` rows in **Gaps**). Record the results; correct the README's description of cosmetic filtering to match what the tests show.
2. `[ ]` `S2`: `proxy.allowed_connect_ports` (config, validation, a numeric list field in the Proxy tab); a `CONNECT` to another port is `403`. A tunnelled `CONNECT` is checked with `FilterEngine::check("https://<host>[:port]/", same, "other", "CONNECT")` and a block is `403` with the rule in the event.
3. `[ ]` `P10` (tunnel): in tunnel mode dial through `net_guard` before answering; answer `200` only after the connection exists, else `403`, `502` or `504`.
4. `[ ]` `P5`: `target.rs` strips brackets and lowercases once; `build_url` and the `Host` writer add brackets for IPv6; the CA, the TLS server name and the dialer receive the bare host.
5. `[ ]` `S9`: `build_outbound` always writes `Host` from the target.
6. `[ ]` `S6` (proxy): connection semaphore; header timeout through `http1_server()`; timeouts on the client TLS handshake and on the origin's response head (`504`); tunnels and upgraded streams close after `limits.proxy_tunnel_idle_secs` with no bytes in either direction.
7. `[ ]` `P6`: the one retry described under **Algorithms and failure handling**.
8. `[ ]` `B4`: `server_config_for` uses `try_get_with`; the fingerprint string is computed once in `load_or_create`.
9. `[ ]` `B3`: count origin handshakes for a scripted browsing session through a test origin, before and after a prototype idle pool. Build `src/proxy/pool.rs` (bounded per origin and in total, entries expire after `limits.upstream_idle_secs`, a connection is returned only when its sender is ready) only if handshakes drop by a quarter or more; otherwise record the numbers, leave the code as it is, and move `B3` to **Gaps**.
10. `[ ]` Rewriter eligibility and pass-through (`P10`, `P3`): implement the table under **HTML rewriter**; drop `Range` and `If-Range` from requests that will be rewritten.
11. `[ ]` Rewriter parsing (`P4`): the insertion-point scanner; per-selector filtering in `cosmetic_payload` (refuse `<` and `</style`); refuse a scriptlet containing `<!--`; weak `ETag` and no `Accept-Ranges` on rewritten responses.
12. `[ ]` `B7`, `B5`: decode and splice run in `spawn_blocking` above `REWRITE_BLOCKING_THRESHOLD`; a semaphore of `limits.max_concurrent_rewrites`. Time `cosmetic_payload` over 1000 calls with the default lists loaded and record the median; add a per-engine snippet cache keyed by page URL only if the median is over one millisecond.
13. `[ ]` `P7`: `main` also stops on SIGTERM under `#[cfg(unix)]`.
14. `[ ]` Tests: each refusal row of the proxy table; `CONNECT` to port 22 refused; a filter-listed host refused in tunnel mode; an IPv6-literal origin reached through plain HTTP and through an intercepted tunnel; a request with mismatched `Host` reaches the origin with the target's host; slow-header and idle-tunnel timeouts; the retry fires for a bodiless request and not for one with a body; 20 parallel `server_config_for` calls mint once; a 17 MiB chunked page arrives intact and unmodified; `HEAD`, `304` and `206` responses are untouched; `<header>`, a commented `<head>` and a `>` inside an attribute do not attract the snippet; one bad selector leaves the others in place.
15. `[ ]` Documentation: `docs/proxy.md`, `docs/deploy.md`, the README's "How filtering works" and "Limitations"; update **Gaps**, **Configuration** and **Interface contract** here.
16. `[ ]` Check by hand: browse three sites through the proxy with interception on and confirm pages render and blocked events appear; `curl -x http://127.0.0.1:8080 -p telnet://example.com:22` is refused with `403`; `curl -x ... -I` on an HTML page shows the origin's `Content-Length`; `curl -x ... http://[::1]:<port>/` against a local server is refused by policy rather than failing to parse; `kill -TERM` the process and see `shutting down` in the log.
17. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-06-proxy-hardening.md` and add one row to the table under **Phases**.
18. `[ ]` Commit: `proxy: CONNECT policy, Host rewrite, timeouts, IPv6 targets, rewriter fixes`.

### Example phase (template — do not implement)

This section stays in `refactor.md` permanently so the shape of a phase stays documented here
even after all active phases move to `history/`. Do not implement it, check its boxes, or move
it to `history/`. When adding a new phase, place it above this section with the next phase
number, copy this structure, and omit steps that do not apply.

```markdown
Phase N adds <short summary of the change>. It builds on <earlier phase or module>. The design
is in **<subsection>** under **Architecture** (or **Implementation notes**). It touches
<components, e.g. `src/proxy/` and `src/web/assets/`>, so the matching checks in **How to
verify each phase** apply.

### Phase N: <short descriptive title> `[ ]`

Files: new `<new/file>`, `<new/other>`; changed `<modified/file>`, `docs/api.md`.

Reuse: `<existing helpers, Store methods, routes, or interface helpers to reuse or refactor before adding new code>` (note explicitly if no new Store method, config key, route, or dependency is needed).

1. `[ ]` Store (omit if untouched): update the `Store` trait, `FsStore`, `MemStore`, and the contract suite.
2. `[ ]` Core logic and handlers (omit if untouched): add the logic and validation with unit tests; wire routes, error codes, limits, and log lines as needed. Split any file that would reach 500 lines.
3. `[ ]` Web interface (omit if untouched): update the assets, writing server data with `textContent` only and adding no inline script or style attribute.
4. `[ ]` Automated tests: integration tests for the happy path, invalid input, refusals by the gate or the destination policy, and edge cases; every finding fixed gets a test that failed before the fix.
5. `[ ]` Documentation: rows for new endpoints, error codes, proxy or DNS answers, and tunables in `docs/`; update **Interface contract**, **Data model**, **Configuration**, and **Gaps** in `refactor.md`.
6. `[ ]` Check by hand: run bloxy on a scratch data directory and verify the change end to end; record what was done and what was seen in **Progress log**.
7. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget** with measured `wc -l` counts; move the finished phase section (with `[x]`) and its **Progress log** entries into `history/phase-NN-<slug>.md` and add one row to the table under **Phases**.
8. `[ ]` Commit: `<scope>: <one-line message>`.
```

When a phase is archived to `history/phase-NN-<slug>.md`, that file starts with
`# Phase N: <title>`, a ``Worked on YYYY-MM-DD. Section names in bold refer to `refactor.md`.``
line, a `## Plan` section holding the finished phase (`[x]`), and a `## Progress log` section
holding its dated entries (summary of changes, checks run, measured `wc -l` counts, and
hand-check results).

## How to verify each phase

```sh
scripts/check-lines.sh                                   # E and exit 1 at 1000 lines, W at 500 (from Phase 0)
cargo fmt --all -- --check                               # formatting
cargo clippy --all-targets --locked -- -D warnings       # lints, warnings as errors
cargo test --locked                                      # unit, router, store contract, proxy and DNS tests; no network needed
cargo test --locked store::                              # store contract suite alone, when storage changed
cargo build --release --locked                           # what CI ships
cargo run -- --data-dir /tmp/bloxy-check                 # scratch instance for hand checks
```

Hand-check tools: `curl` (with `-x http://127.0.0.1:8080` for the proxy and
`--cacert <data-dir>/ca/bloxy-ca.crt` for intercepted HTTPS), `dig @127.0.0.1 -p 5353`, and a
browser for the admin interface at `http://127.0.0.1:8081`. Use a scratch data directory, never
the one in daily use.

A phase is done when: the line check passes; formatting, lints and tests are clean on the
machine doing the work and in CI on all three platforms; the store contract suite passes if
the phase touched storage; every finding the phase claims to fix has a test that failed before
the fix; and every "check by hand" item in the phase was done and its result noted in the
**Progress log**, together with anything that was not checked.

## Progress log

Entries for the phase in progress go here, one dated line each. When the phase is done they
move with it to its file in `history/`. Entries that belong to no single phase go in
`history/plan-log.md`; that file does not exist until Phase 0 creates it, so the entry below
waits here and Phase 0 moves it.

- 2026-12-30: Plan written. Nothing built or run, and no code changed. Read every file under
  `src/` and `src/web/assets/`, plus `Cargo.toml`, `.github/workflows/release.yml`,
  `README.md`, `AUTH.md`, `.gitignore` and `EXTMPLT.md`. Josh answered two questions: the admin
  API moves to `/api/v1` with the `{"error": {"code", "message"}}` envelope and a full `Store`
  trait, accepting the break; and the proxy refuses loopback, link-local and its own ports while
  leaving private LAN ranges reachable, with `CONNECT` limited to configurable ports, default
  443. He then approved a plan of Phases 0 to 6. Chosen without asking: everything marked
  `default` in **Decisions**, the defaults of the new limits, and the order of the phases.
  Changed from the approved plan while writing: shared test helpers stay inside the crate
  because a binary crate cannot be used from `tests/`; "`auth_required` with no password" is not
  a validation error because it is the normal locked state; the 256 KiB body limit became 16 KiB
  on the auth routes and 2 MiB elsewhere so large rule sets still save; the cosmetic snippet
  cache and the idle pool are built only if a measurement justifies them. Added while writing:
  findings `R7`, `D7`, `S8`, `S9`, `S10`, `P8` to `P11` and `B7`. Not checked: whether the tests
  pass and `rustfmt` and `clippy` are clean on this branch (no shell was available); line counts
  by `wc -l`; the versions pinned in `Cargo.lock`; the git remote; and each library behaviour
  listed as unconfirmed under **Third-party behaviour**.
