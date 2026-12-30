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

Phases 0 to 6 were added on 2026-12-30. Phase 7 was added later the same day, when Josh put
fixing cosmetic filtering in scope. Phases 8 to 13 were added that day too, when he asked for
everything bloxy needs to keep pace with current filter lists; Phase 7 was cut back to the part
that needs no resource library, and the rest moved into the new phases. Phases 14 to 21 were
added that day as well, after Josh put HTML filters and `$replace` in scope and ruled on every
other item the plan had left out.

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
- Scope is Josh's. Neither the planner nor an implementing agent puts anything out of scope,
  drops it, or defers it. When a phase meets something it cannot or should not do (a rule
  kind, an operator, a case, a platform), the agent writes it under **Open** in **Gaps** with
  what was measured, and asks Josh before that phase's commit. Only his answer moves it into a
  phase or into **Out of scope**. Limits that no proxy can remove are listed separately in
  **Gaps** and are not decisions.
- No new runtime dependency or framework is added without recording it in **Status** and in a
  **Decisions** row. The ones the plan needs are listed in the `dependencies` row there. Node is
  used only in CI and on a developer's machine (Phases 8, 11 and 16), never by the running
  binary. `thiserror` and `url` are already in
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
- JavaScript that bloxy puts into pages comes from three places only: the resource library,
  which is uBlock Origin's and AdGuard's code and is downloaded; `src/proxy/assets/`, which is
  written for this project; and JavaScript rules of a list the admin marked trusted (Phase 16).
  Nothing from uBlock Origin or AdGuard is copied into this repository or embedded in the
  binary: their code is GPL-licensed and bloxy is MIT. Where bloxy re-implements their
  behaviour in Rust, it is written from their documentation and from tests of ours, not
  translated from their source.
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
documentation only: it wrote this file and changed no code. Added on 2026-12-30: the audit
found that generic cosmetic rules and scriptlets are never applied; Josh put fixing cosmetic
filtering in scope. Added later on 2026-12-30: Josh asked what the project needs so that its
ad blocking keeps pace with current filter lists, said the code base may grow for it, and had
the answer added as Phases 8 to 13. Added later still on 2026-12-30: Josh put HTML filters and
`$replace` in scope and said he is to be asked before anything is left out. He was then asked
about every exclusion the plan contained; what he put in scope is Phases 14 to 21 and what he
left out is listed under **Gaps**.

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
| filtering scope | Filtering is made to do what a current uBlock Origin or AdGuard list expects, as far as a proxy can: generic cosmetic rules, scriptlets, procedural rules, rules for names that appear after load, `$redirect` and `$csp`, list directives, trusted lists, injected blocks that survive a page's `Content-Security-Policy`, HTML filters, `$replace`, and every other rule kind the adblock crate drops. The code base may grow for it. | request 2026-12-30 |
| HTML filters and `$replace` | Bloxy parses, matches and applies `##^` rules, `##^responseheader()` and `replace=` itself, in the proxy, because the adblock crate rejects them. `replace=` runs first, then HTML filters, as in uBlock Origin. | request 2026-12-30 |
| rule kinds adblock drops | Bloxy handles all of them: `denyallow`, `elemhide`, `specifichide`, `inline-script`, `inline-font`, `header`, `permissions`, `removeparam` with a regular expression or without a value, `uritransform`, `urlskip`, `strict1p`, `strict3p`, regular expressions in `domain=`, regular-expression hostnames on cosmetic rules, and network rules whose pattern adblock cannot compile. | asked 2026-12-30 |
| rule regular expressions | A pattern from a list is compiled with the `regex` crate; when it uses lookaround or backreferences, with `fancy-regex` under a backtrack limit. | asked 2026-12-30, default |
| `:xpath()` in HTML filters | In scope. The proxy evaluates XPath 1.0, which is what a browser's `document.evaluate` implements, over the parsed page. | asked 2026-12-30 |
| AdGuard syntax | In scope for filter lists: `#%#` scriptlets and JavaScript rules, `#$#`, `#?#`, `#$?#`, `$$`, `[$path=...]` and `[$domain=...]`, AdGuard's scriptlet and redirect names, and the network modifiers a proxy can act on, including `$hls`, `$xmlprune` and `$jsonprune`. In scope for DNS blocklists: `@@` exceptions, wildcards, regular expressions, `$important`, `$badfilter`, `$denyallow`, `$dnstype`, `$dnsrewrite`, and `$client` with an address or range. | asked 2026-12-30 |
| AdGuard scriptlets | AdGuard-syntax scriptlet rules run AdGuard's own scriptlets, taken by the library builder from the `@adguard/scriptlets` package and stored under an `adg-` prefix beside uBlock Origin's. A list has a `dialect`, `ublock` by default; `adguard` makes the `adguard` directive tokens true for it. | default |
| rule sets per browser | One filter engine per browser profile (Chromium, Edge, Firefox or Safari, each desktop or mobile), so a list's `!#if env_firefox` branch reaches Firefox clients. Chromium desktop is built at start and serves unknown clients; another profile is built the first time such a client appears and dropped after an hour without one. | asked 2026-12-30, default |
| first and third party | The page a request belongs to is taken from `Referer`, else `Origin`, else judged from `Sec-Fetch-Site`. | asked 2026-12-30 |
| HTTP/2 | Spoken to intercepted clients and to origins when ALPN selects it. The plain proxy listener stays HTTP/1.1, which is what browsers speak to a proxy. WebSocket over HTTP/2 (RFC 8441) is supported on both sides and bridged to HTTP/1.1 when one side lacks it. | asked 2026-12-30, default |
| encrypted DNS upstreams | Plain UDP and TCP as before, and DNS over TLS and DNS over HTTPS. `dns.upstreams` entries may be `ip:port`, `tls://host[:port]` or `https://host/path`. Plain stays the default. Names of encrypted upstreams are resolved through `dns.bootstrap`, never through bloxy itself. | asked 2026-12-30, default |
| encrypted DNS for clients | Bloxy also serves DNS over TLS (`dns.tls_listen`) and DNS over HTTPS (`dns.https_listen`, path `/dns-query`), off unless configured, with a certificate from the local CA or one the admin supplies. | asked 2026-12-30, default |
| HTTP/3 hints in DNS | `h3` entries are removed from the `alpn` of HTTPS and SVCB answers, so a client is not steered to QUIC, which bloxy cannot filter. `dns.strip_http3_hints`, default `true`. Everything else in those records is kept. | asked 2026-12-30, default |
| response compression | A response bloxy rewrote is compressed again before it is sent, with Brotli or gzip, whichever the client accepts. | asked 2026-12-30, default |
| shutdown | On Ctrl-C or SIGTERM bloxy stops accepting, lets requests in flight finish for up to `limits.shutdown_grace_secs` (10), then closes what is left. | asked 2026-12-30, default |
| metrics | `GET /api/v1/metrics` in the Prometheus text format, behind the same session or token as the rest of the API. | asked 2026-12-30, default |
| config edit conflicts | The config has a revision. `GET /api/v1/config` returns it as `ETag`; a `PUT` that sends `If-Match` with an old revision is refused with `409 config.conflict`. The web interface always sends it. A `PUT` without it saves unconditionally, so scripts keep working. | asked 2026-12-30, default |
| secrets on Windows | When the data directory is opened, its access list is reduced to the current user, with inheritance, by running `icacls`. Files created later inherit it. | asked 2026-12-30, default |
| generic cosmetic rules | The proxy applies them itself: the rewriter collects the class and id names in the HTML it is about to rewrite and asks the engine which generic rules match them (Phase 7). Names that appear after the page loads are reported by the in-page runtime (Phase 11). | default |
| resource library | Scriptlets and `$redirect` replacements come from one JSON file of adblock `Resource` objects. A Node script in this repository, `tools/resources/build.mjs`, builds it by importing uBlock Origin's own modules, so the scriptlets are the ones the lists were written for. A scheduled workflow builds it once a week from uBlock Origin's latest release tag, checks it, and publishes it as an asset of a rolling GitHub release named `resources`. Bloxy downloads it from `filtering.resources_url` and caches it like a list. This replaces the earlier choice of adblock's `resource-assembler`, which can only read uBlock Origin's format from before March 2023. | request 2026-12-30 |
| library licence | uBlock Origin's code is GPLv3. It is never committed here and never embedded in the binary. The published `resources.json` is a separate GPLv3 artifact: the release carries uBlock Origin's licence text and names the tag and commit it was built from. | default |
| scriptlets on by default | `filtering.resources_url` defaults to `https://github.com/AVoSI-VI/Bloxy-V2/releases/download/resources/resources.json`, so scriptlets are on for new and for upgraded installations from Phase 8. Setting the key to `null` turns them off. | default |
| list directives | `!#if`, `!#else` and `!#endif` are evaluated with a table of tokens. From Phase 9: `ext_ublock` and `env_chromium` are true and every other token is false. From Phase 14 `cap_html_filtering` is true as well, because bloxy then applies HTML filters and `replace=`. From Phase 17 the `env_` tokens follow the client's browser profile. `cap_user_stylesheet`, `env_mv3` and `ext_ubol` stay false. `!#include` is followed for a path below the list's own URL. | default |
| list trust | Each list has a `trusted` flag. Only trusted lists and the custom rules may use the scriptlets uBlock Origin marks as requiring trust, `replace=`, `uritransform` and JavaScript rules. A new installation trusts the three uBlock Origin lists. In an existing configuration, an entry with one of those three URLs and no `trusted` key is trusted as well. | default, asked 2026-12-30 |
| `$redirect` and `$csp` | A request matched by a `$redirect` rule is answered `200` with the replacement from the library. Directives from `$csp` rules are added to document responses as one more policy header. | request 2026-12-30 |
| in-page runtime | `src/proxy/assets/runtime.js`, written for this project, is injected inline into rewritten pages. It runs procedural rules and reports new class and id names to `/.well-known/bloxy/`, a path the proxy answers itself on every host and never forwards. It runs in the page's own JavaScript world. | default |
| automatic updates | Lists refresh on their own when they are older than their `! Expires:` value, five days when they give none; the resource library refreshes daily. `updates.enabled`, default `true`, turns this off. | default |
| coverage report | Each filter engine build is followed by a report of what was loaded but cannot work: rejected rules, scriptlets the library lacks, procedural operators the runtime lacks, directives it did not understand. It is shown in the interface, served at `GET /api/v1/coverage`, printed by `--coverage-report`, and checked weekly in CI against a stored baseline. | default |
| adblock version | Phase 7 begins by moving the adblock crate to its newest release (0.14.0 on 2026-12-30; `Cargo.lock` has 0.13.3). Dependabot keeps it and the other dependencies current from Phase 12. | default |
| injected blocks and page policy | When a rewritten page's `Content-Security-Policy` would block an injected block, the SHA-256 hash of that exact block is added to the directive that governs it. From Phase 11 the runtime's reporting path is added to the directive that governs `fetch`. Nothing else in the policy changes, and `Content-Security-Policy-Report-Only` is left alone. | default |
| dependencies | Added to the binary, each in the phase named: `base64`, direct (7; already in `Cargo.lock`); adblock's `css-validation` feature, which brings `cssparser` and `selectors` (7); `scraper`, which brings `html5ever`, for HTML filters (14); `encoding_rs`, direct (14; already in `Cargo.lock` through reqwest); `fancy-regex` (14); an XPath 1.0 crate, `sxd-xpath` with `sxd-document` unless step 1 of Phase 14 finds a better one (14); the `http2` feature of hyper and the `http2`, `server-auto` and `server-graceful` features of hyper-util (18, 21; `h2` is already in `Cargo.lock` through reqwest). Node 22 or newer is needed in CI and by a developer who builds the library or runs the runtime tests; its packages, under `tools/`, are `jsdom` (test only, 11) and `@adguard/scriptlets` (library build, 16). | default |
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

Out of scope, each by Josh's decision: more than one admin user, roles, external sign-in, and
sessions that survive a restart (2026-11-05); starting to listen before the filter engines are
built, pinning CI actions by commit and running `cargo audit`, and redacting query strings in
the blocked-events log (asked 2026-12-30). Nothing else is out of scope. What a proxy cannot do
at all, and what is still undecided, is under **Gaps**.

## Architecture

```mermaid
flowchart LR
  clients["Browsers, DNS clients, scripts"] -->|"HTTP/1.1, HTTP/2, CONNECT, DNS, DoT, DoH, /api/v1"| listeners["Listeners: proxy, dns, web"]
  listeners --> core["Domain modules: filter, domains, ca, auth, stats"]
  listeners --> netGuard["net_guard: destination policy"]
  netGuard --> origins["Origins and list hosts"]
  listeners --> dnsUpstream["Upstream DNS resolvers"]
  core --> appState["AppState: Arc config, engines"]
  appState --> storeTrait["Store trait"]
  storeTrait --> memStore["MemStore for tests"]
  storeTrait --> fsStore["FsStore: data directory"]
```

Repository layout at the end of Phase 21. Paths marked new do not exist yet.

| path | role | start here |
| --- | --- | --- |
| `src/` | the `bloxy` binary | `src/main.rs` |
| `src/config/` | configuration schema, limits, validation (new; today `src/config.rs`) | `mod.rs` |
| `src/store/` | `Store` trait, `FsStore`, `MemStore`, contract suite (new) | `mod.rs` |
| `src/auth/` | credentials, sessions, lockout, password attempts | `mod.rs` |
| `src/dns/` | DNS listeners (UDP, TCP, TLS, HTTPS), message policy, DNS rules, answer rewriting, upstreams (new; today `src/dns.rs`) | `mod.rs` |
| `src/filter/` | filter engines per browser profile, list preprocessing and AdGuard translation, rules bloxy matches itself, resource library, cosmetic payload, coverage report (new; today `src/filter.rs`) | `mod.rs` |
| `src/proxy/` | HTTP/1.1 and HTTP/2 proxy, CONNECT, WebSocket bridging, origin connections, response rewriter, the reserved in-page path | `mod.rs` |
| `src/proxy/assets/` | `runtime.js`, `procedural.js`: the code bloxy injects into pages (new) | `runtime.js` |
| `tools/` | `resources/build.mjs` (library builder), `runtime-tests/` (Node tests for the injected code), `coverage-baseline.json` (new) | `resources/build.mjs` |
| `src/web/` | admin router, handlers, middleware, accept loop | `mod.rs` |
| `src/web/assets/` | `index.html`, `style.css`, `app.js`, `panels.js`, `auth.js` | `app.js` |
| `src/web/tests/` | router integration tests, one file per area (new) | `gate.rs` |
| `scripts/` | `check-lines.sh` (new) | |
| `docs/` | `api.md`, `deploy.md`, `proxy.md`, `dns.md`, `filtering.md` (new) | `api.md` |
| `history/` | finished phases, one file each; `plan-log.md`; `auth-plan.md` (new) | `plan-log.md` |
| `.github/` | `workflows/ci.yml`, `workflows/resources.yml`, `dependabot.yml` (new); `workflows/release.yml` | `workflows/ci.yml` |

Modules at the end of Phase 21:

| module | file(s) | what it owns |
| --- | --- | --- |
| entry | `src/main.rs`, `src/clock.rs`, `src/shutdown.rs`, `src/metrics.rs` | command-line flags, runtime, service supervision; `Clock`, `SystemClock`, test `ManualClock`; the shutdown signal and grace period; the metrics text |
| errors | `src/error.rs` | one error type mapped to HTTP status, machine code and message; `StoreError` |
| config | `src/config/mod.rs`, `limits.rs`, `validate.rs` | `Config` and its sections, `LimitsConfig`, fixed constants, `Config::validate`, `Config::list_sources` |
| store | `src/store/mod.rs`, `fs.rs`, `mem.rs`, `contract.rs` | every read and write of persistent state; file names, atomic writes, file modes |
| state | `src/state.rs` | `AppState`: `Arc<Config>`, engines, bypass set, serialised config updates, partial rebuilds |
| domain | `src/domains.rs`, `src/lists.rs`, `src/updates.rs`, `src/ca.rs`, `src/stats.rs` | host normalisation and matching; list and resource-library download, `!#include`; the update schedule; certificate minting; counters and events |
| filter | `src/filter/mod.rs`, `profiles.rs`, `preprocess.rs`, `adguard.rs`, `split.rs`, `modifiers.rs`, `htmlrules.rs`, `jsregex.rs`, `jsonpath.rs`, `resources.rs`, `cosmetic.rs`, `request_type.rs`, `coverage.rs` | engine build with lists, trust, custom rules and the resource library; one engine set per browser profile; `!#if` evaluation; AdGuard syntax translated to uBlock Origin's; routing each line to adblock or to bloxy's own tables; rules with options adblock lacks, and how they are matched; HTML filter rules; list regular expressions; JSON paths; reading the library JSON; network checks with redirect and policy results; the cosmetic payload for a page; request-type mapping; the coverage report |
| network policy | `src/net_guard.rs` | address classes, `NetPolicy`, resolve-check-connect |
| auth | `src/auth/mod.rs`, `verify.rs`, `session.rs`, `lockout.rs`, `cli.rs` | credentials, the one password-attempt flow, sessions, failure tracking, the two credential flags |
| dns | `src/dns/mod.rs`, `handle.rs`, `rules.rs`, `rewrite.rs`, `forward.rs`, `upstream/` (`udp.rs`, `tcp.rs`, `tls.rs`, `https.rs`), `bootstrap.rs`, `serve_tls.rs`, `serve_https.rs` | UDP and TCP listeners and limits; message policy and local answers; AdGuard-syntax DNS rules; `$dnsrewrite` answers and HTTP/3 hint removal; choosing and trying upstreams; one file per upstream transport; resolving upstream names; the DNS-over-TLS and DNS-over-HTTPS listeners |
| proxy | `src/proxy/mod.rs`, `connect.rs`, `forward.rs`, `context.rs`, `target.rs`, `headers.rs`, `body.rs`, `upstream.rs`, `pool.rs`, `websocket.rs`, `inpage.rs`, `rewrite/` (`mod.rs`, `coding.rs`, `encode.rs`, `text.rs`, `replace.rs`, `prune.rs`, `htmlfilter.rs`, `xpath.rs`, `splice.rs`, `names.rs`, `csp.rs`), `assets/` | accept loop for HTTP/1.1 and HTTP/2; CONNECT and tunnels; request filtering and the answers bloxy gives itself; the browser profile and page of a request; target and host forms; header hygiene; origin connections over either protocol; WebSocket bridging; the reserved path the in-page runtime calls; the response rewriter: content codings in and out, charsets, `replace=`, JSON, XML and playlist pruning, HTML filters, XPath, injection, name collection and policy amendment; the injected runtime |
| tooling | `tools/resources/build.mjs`, `tools/runtime-tests/`, `.github/workflows/resources.yml` | building and publishing the resource library from uBlock Origin and AdGuard; tests for the injected code; the weekly coverage check |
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
| `GET /api/v1/config` | session or token | | `200 Config`; from Phase 21 with `ETag: "<revision>"` |
| `PUT /api/v1/config` | session or token | `Config`; from Phase 21 optionally `If-Match: "<revision>"` | `200 {ok, restart_required}`; `409 config.conflict` when `If-Match` names an older revision |
| `POST /api/v1/reload` | session or token | | `200 {ok}` |
| `POST /api/v1/lists/refresh` | session or token | | `200 {ok, dns_lists, filter_lists}` |
| `GET /api/v1/events` | session or token | query `limit`, default 200, capped at `limits.max_events` | `200 [Event]` |
| `DELETE /api/v1/events` | session or token | | `200 {ok}` |
| `POST /api/v1/domains` | session or token | `{list, action, domain}`; `list` is `blocked` or `allowed`, `action` is `add` or `remove` | `200 {ok, domain}` |
| `GET /api/v1/coverage` (Phase 13) | session or token | from Phase 17 query `profile`, default the Chromium desktop profile | `200 Coverage` |
| `GET /api/v1/metrics` (Phase 21) | session or token | | `200`, `text/plain; version=0.0.4` in the Prometheus text format |

Shapes and limits:

- `Config`: the structure in `src/config/mod.rs`. Unknown keys are rejected. It must pass
  `Config::validate` (rules under **Implementation notes**).
- `Status`: `{version, uptime_seconds, counters, blocked_domains, allowed_domains,
  filter_sources, dns_lists, filter_lists, ca_fingerprint, ca_cached_hosts, config}`. Phase 8
  adds `resource_library`, a `ListStatus` or `null`, and from then on
  `POST /api/v1/lists/refresh` also downloads the library. Phase 13 adds `coverage`, the
  totals of the report.
- `ListStatus`: `{name, url, enabled, bytes, updated, error}`; Phase 9 adds `trusted` and
  Phase 12 adds `next_update`. `Event`: `{time, source, action, client, target, reason}`;
  `target` is cut at 512 bytes and `reason` at 256.
- `Coverage` (Phase 13): `{built, lists: [{name, lines, network_rules, cosmetic_rules,
  rejected}], scriptlets: {rules, unresolved, missing: [{name, rules}]}, procedural: {rules,
  unsupported: [{operator, rules}]}, redirects: {rules, unresolved}, directives: {unknown_tokens,
  failed_includes}}`. `missing` and `unsupported` hold at most 50 entries each, most used
  first. Phases 14 to 16 add `body_filters: {rules, unsupported}`, `modifiers: {rules,
  unsupported: [{option, rules}]}`, `patterns: {rules, uncompilable}` and `adguard: {rules,
  untranslated: [{syntax, rules}]}`; Phase 17 adds `profile`; Phase 19 adds `dns: {rules,
  unsupported}`.
- Phase 17 adds `profiles` to `Status`: the browser profiles that have an engine, with the
  time each was last used. Phase 21 adds `config_revision`.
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
| 409 | `config.conflict` (Phase 21: the config changed since the revision in `If-Match`) |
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
| `--import-resources <FILE>` (Phase 8) | copy this file into the cache as the resource library, after any download and before the engines are built; then continue as usual. For trying a library before it is published | 1 when the file cannot be read or is not a library |
| `--coverage-report` (Phase 13) | build the engines from the cache, after downloading when given with `--update-lists`; print the `Coverage` JSON on stdout; exit without starting a listener | 0, or 1 when nothing is cached |

Proxy answers generated by bloxy itself (`docs/proxy.md`; `text/plain` unless the row says
otherwise):

| status | when |
| --- | --- |
| 200 | the replacement for a request matched by a `$redirect` rule, with the replacement's own content type (Phase 10); `POST /.well-known/bloxy/generic` on any host, JSON (Phase 11) |
| 307 | a request matched by a `uritransform` or `urlskip` rule, with the new address in `Location` (Phase 15) |
| 400 | `CONNECT` without an authority; no request target; request that cannot be rebuilt |
| 403 | domain blocklist; filter list; destination refused by `net_guard` (Phase 5); `CONNECT` port not allowed (Phase 6); a response whose headers match a `header=` rule, in place of that response (Phase 15) |
| 404 | any other path under `/.well-known/bloxy/` on any host; such a request is never forwarded (Phase 11) |
| 503 | bloxy is shutting down and takes no new request (Phase 21) |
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
| name matched by a `$dnsrewrite` rule | the answer the rule gives: an address, a CNAME, another record, or a response code (Phase 19) |
| HTTPS or SVCB answer from upstream, with `dns.strip_http3_hints` on | the same answer with `h3` entries removed from `alpn` (Phase 19) |

DNS over HTTPS, served on `dns.https_listen` when set (Phase 20; `docs/dns.md`):

| request | answer |
| --- | --- |
| `GET /dns-query?dns=<base64url message>` or `POST /dns-query` with `Content-Type: application/dns-message` | `200`, `application/dns-message`, the same answer the UDP listener would give |
| malformed `dns` parameter or body | `400` |
| other path | `404` |
| other method | `405` |
| body over 65535 bytes | `413` |
| `POST` with another content type | `415` |

### Data model

Everything persistent is a file under the data directory, owned by `FsStore`.

| file | key | contents | notes |
| --- | --- | --- | --- |
| `config.json` | one per data directory | `Config`, pretty JSON | a leading byte order mark is tolerated; unknown keys rejected; written atomically |
| `admin-auth.json` | one | `{password_hash, api_token_hash}`, both optional | mode 0600 from creation on Unix; re-read when it changes on disk |
| `ca/bloxy-ca.crt`, `ca/bloxy-ca.key` | one pair | PEM certificate and PKCS#8 key | directory 0700 and key 0600 on Unix; one file without the other is an error, never a reason to generate a new CA |
| `cache/<fnv1a64(url) as 16 hex>.txt` | list URL, or from Phase 8 the resource library URL | list text with its `!#include` parts spliced in (Phase 9), or the library JSON | file mtime is the "updated" time, moved forward when the server answers "not modified" (Phase 12); files for URLs no longer configured are pruned |

Outside the data directory, read and never written (Phase 20): the files named by
`dns.tls_cert_file` and `dns.tls_key_file`.

In memory only, lost on restart: sessions (token to created and last-seen times), lockout
failures per client key, the event log (bounded ring), counters, the last refresh error per
list URL, the minted-certificate cache, the compiled engines of each browser profile, the
config revision, and cached addresses of encrypted DNS upstreams.

### Audit findings and refactor design (planned, Phases 0 to 13)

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
| P12 | high | `src/filter.rs` 89-114 | `cosmetic_payload` uses only `hide_selectors` from `url_cosmetic_resources`. That holds the rules written for the site and the generic rules that do not begin with a class or an id. Generic rules that do begin with one (`##.ad-banner`, `###ad`), which is most of a general-purpose list, are returned only by `hidden_class_id_selectors`, which needs the page's class and id names and which bloxy never calls. So most element-hiding rules do nothing, although the README (lines 10-11 and 154-156) presents them as working. All selectors are also joined into one CSS rule, and a browser discards a whole rule when it cannot parse one selector in it. | Collect the class and id names from the HTML being rewritten, ask the engine for the matching generic rules, and emit one CSS rule per selector. | 7 |
| P21 | high | `Cargo.toml` 38, `src/filter.rs` 89-114 | adblock is built without its `css-validation` feature. Without it the crate does not check selectors and does not recognise procedural operators: `site.com##div:has-text(Ad)` comes back in `hide_selectors` as if it were CSS. Bloxy joins every selector into one rule, so on any site that has one procedural rule, or one malformed selector in any list, the browser throws the whole rule away and nothing is hidden on that page. No test covers this, and it was not reproduced in a browser. | Enable `css-validation`, so invalid selectors are rejected when the list is loaded and procedural rules arrive separately in `procedural_actions`; one CSS rule per selector (`P12`) removes the shared fate. | 7 |
| P13 | medium | `src/filter.rs` 31-58, `src/proxy/rewrite.rs` 196-204 | The engine is built without a resource library (`Engine::use_resources` is never called), so `##+js(...)` rules produce no script and the scriptlet branch of `build_snippet` has never run with real input. That branch would drop a whole script that contains `</script` inside a string. | Build a resource library from uBlock Origin's current modules, publish it, give it to the engine, and escape the dangerous sequences instead of dropping the script. | 8 |
| P15 | high | `src/filter.rs` 31-51, `src/lists.rs` 87-117 | List directives are not understood. adblock treats every line that starts with `!` as a comment and bloxy hands it list text unchanged, so both branches of every `!#if` ... `!#else` ... `!#endif` block are loaded: rules meant for another browser, for uBlock Origin Lite, or as the fallback for a capability bloxy lacks all apply at once. uBlock Origin's `filters.txt`, as fetched on 2026-12-30, contains such blocks. `!#include` lines are ignored the same way; whether the default lists depend on them was not confirmed. | Evaluate `!#if` before the text reaches the engine; follow `!#include` when a list is downloaded. | 9 |
| P16 | medium | `src/filter.rs` 37-44, `src/config.rs` 173-180 | Every list is parsed with adblock's default permissions and no list can be marked trusted. The scriptlets uBlock Origin restricts to trusted lists, which its current rules for the largest sites use, can never run; and once a library that contains them is loaded, something has to keep them away from untrusted lists. | A `trusted` flag per list, mapped to adblock's permission mask; the library marks the restricted scriptlets. | 9 |
| P17 | medium | `src/filter.rs` 63-85, `src/proxy/mod.rs` 294-309 | `check` looks only at `should_block()` and `rewritten_url`. A request matched by a `$redirect` rule gets `403` where the list intends a harmless replacement, which is how lists block a script without breaking the page that waits for it. `$csp` rules are never applied, because `Engine::get_csp_directives` is never called. | Answer redirects from the library; add `$csp` directives to document responses. | 10 |
| P18 | high | `src/filter.rs` 89-114 | `procedural_actions` from the engine is thrown away, so rules that use `:has-text()`, `:upward()`, `:xpath()`, `:matches-css()`, `:remove()` or `:style()` do nothing; current lists are full of them. Class and id names that scripts add after the page loads are never matched against generic rules, which is the limit Phase 7 leaves. | An in-page runtime that executes procedural rules and reports new names to the proxy. | 11 |
| P19 | medium | `src/main.rs` 88-96, `src/state.rs` 173-179, `Cargo.lock` | Lists are downloaded only by `--update-lists` or the button in the interface, so an installation left alone filters with lists of unlimited age; `filters.txt` asks to be refreshed every 5 days. Nothing prompts dependency upgrades either: `Cargo.lock` has adblock 0.13.3 and 0.14.0 was published on 2026-12-22. | A scheduler that honours `! Expires:`; Dependabot. | 12 |
| P20 | medium | `src/filter.rs` 37-44 | Nothing reports what does not work. adblock drops rules it cannot parse without a word, a `+js(...)` rule that names an unknown scriptlet produces nothing, and bloxy logs only how many lists it loaded. Drift between the lists and what bloxy supports stays invisible until ads appear. | A coverage report after each engine build, shown in the interface, served by the API, and checked in CI. | 13 |
| P22 | high | `src/filter.rs` 37-44 | adblock rejects HTML filters (`##^...`, `HtmlFilteringUnsupported`) and every rule with `replace=` (`UnrecognisedOption`), so both kinds vanish when a list is loaded. uBlock Origin's lists use them where a page has to be changed before the browser parses it, and offer a weaker scriptlet in the other `!#if` branch. | Bloxy parses, matches and applies both in the response rewriter. | 14 |
| P23 | medium | `src/filter.rs` 37-44 | adblock drops a whole rule when it meets an option it does not know. That removes every rule with `denyallow`, `elemhide`, `specifichide`, `inline-script`, `inline-font`, `header`, `permissions`, `uritransform`, `urlskip`, `strict1p` or `strict3p`, every `removeparam` whose value is a regular expression or missing, and the regular-expression entries of `domain=`; cosmetic rules with regular-expression hostnames lose them; and a network rule whose pattern the `regex` crate cannot compile is dropped too. | Bloxy keeps those rules in tables of its own and acts on them. | 15 |
| P24 | medium | `src/filter.rs` 37-44, `src/domains.rs` 88-138 | Rules in AdGuard's syntax are rejected by adblock (`#%#`, `#$#`, `$$`, `[$path=...]`) or unknown to it (AdGuard's modifiers and scriptlet names), so a list written for AdGuard loses much of its content. In DNS blocklists, `parse_domain_list` skips every line with an option, a wildcard, a regular expression or `@@`, so a list's own exceptions are ignored and the names they were meant to free stay blocked. | Translate AdGuard syntax to what bloxy already handles, and add what has no equivalent. A DNS rule engine for the lines a plain domain set cannot express. | 16, 19 |
| P25 | medium | `src/proxy/mod.rs` 280-283, `src/filter.rs` 63-70 | Every client gets the rules meant for one browser. And the page a request belongs to is read from `Referer` alone: without it the request is treated as first-party, so `$third-party` rules do not apply, and many sites suppress `Referer`. | One engine per browser profile; `Origin` and `Sec-Fetch-Site` when `Referer` is missing. | 17 |
| B8 | medium | `src/ca.rs` 137-138, `src/proxy/upstream.rs` 143, `src/proxy/rewrite.rs` 132-146 | Bloxy speaks only HTTP/1.1. An intercepted browser therefore opens up to six connections per site where it would use one, and bloxy does the same towards each origin. A rewritten page is sent uncompressed. | HTTP/2 on both sides; compress rewritten responses again. | 18, 7 |
| S11 | medium | `src/dns.rs` 238-281 | Upstream DNS queries leave in clear text, so the network between bloxy and the resolver sees every name that is looked up, and can alter answers. Clients can only reach bloxy's DNS in clear text too. HTTPS and SVCB answers are relayed unchanged, so a client learns of HTTP/3 endpoints that bypass the proxy. | DNS over TLS and DNS over HTTPS, upstream and as listeners; remove `h3` from those answers. | 19, 20 |
| P26 | medium | `src/main.rs` 117-131, `src/web/api.rs` 65-78, `src/ca.rs` 198-210 | Stopping bloxy cuts every download and request in flight. There is no way to watch it from outside except the status page. Two people editing the configuration overwrite each other without notice. On Windows the CA key and the password hash are readable by whoever can read the directory. | Drain on shutdown; a metrics route; config revisions; restrict the data directory's access list. | 21 |
| P14 | medium | `src/proxy/rewrite.rs` 132-146 | The injected `<style>` and `<script>` are inline elements. A page whose `Content-Security-Policy` does not allow inline style or script makes the browser ignore them without any sign in bloxy. | Add the hash of each injected block to the governing directive of each policy on the response. | 7 |

Bottlenecks:

| id | sev | where | problem | fix | phase |
| --- | --- | --- | --- | --- | --- |
| B1 | high | `src/state.rs` 29 and 82-84; callers at `src/dns.rs` 149 and 239, `src/proxy/mod.rs` 155 and 284, `src/web/guard.rs` 34 | `AppState::config()` deep-copies the whole `Config`, including every custom rule, blocked domain and list entry, for each DNS query, each proxied request and each admin request. | Hold `Arc<Config>`; `config()` clones the `Arc`. | 2 |
| B2 | medium | `src/stats.rs` 55-91 with callers in `src/dns.rs` 150-180 and `src/proxy/mod.rs` 252 and 312-314; `src/dns.rs` 102 and 269 | Callers format the client address and target into strings for every allowed request, and `record` throws them away. Each forwarded query zeroes a 64 KiB buffer; each TCP client holds one for the life of the connection. | `record_allowed(source)` and `record_blocked(source, ip, target, reason)`; size the receive buffer from the query's EDNS payload size (512 bytes without EDNS); allocate TCP frames by their length prefix. | 2, 5 |
| B3 | low | `src/proxy/upstream.rs` 25-83 | A session keeps one origin connection. A plain-HTTP client that alternates origins on one proxy connection reconnects every time, and a usable connection is discarded when its session ends. Intercepted tunnels are one origin each and lose little. | Shared bounded idle pool, built only if measured to help. | 6 |
| B4 | low | `src/ca.rs` 96-125 | A burst of CONNECTs to a new host mints one certificate per connection, because lookup and insert are separate steps. The fingerprint is re-hashed on every status poll. | `moka`'s `try_get_with`; compute the fingerprint once at load. | 6 |
| B5 | unknown until measured | `src/filter.rs` 89-114, `src/domains.rs` 18-28, 41-54 and 67-82, `src/state.rs` 129-135 | Every rewritten page asks the engine for its selectors, sorts them and joins them into a fresh string; the cost depends on the lists and was not measured. Every blocklist lookup allocates a lowercased copy of the host. Building the domain set normalises each list entry twice. | Measure the cosmetic pipeline after Phase 7 has changed it, and add a cache only if it is slow; `normalise` returns `Cow` and borrows when the input is already normal; `parse_domain_list` output is inserted without a second pass. | 2, 7 |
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

Phase 12 adds one method, `touch_list(&self, url)`, which moves a cached file's modification
time to now when the server answers that the file has not changed. Phase 20 adds
`read_external(&self, path)`, which reads a certificate or key the admin keeps outside the data
directory and never writes.

#### Config updates and engine rebuilds (Phase 2)

`AppState::update_config(change)` holds an async mutex for the whole sequence: copy the current
`Config`, apply `change`, run `Config::validate`, save through the store, swap the `Arc`, then
rebuild. `put_config` and `edit_domain` are both callers, so neither can overwrite the other.
The rebuild compares old and new config and does only what changed:

| changed | rebuilt |
| --- | --- |
| `dns.blocklists`, `dns.blocked_domains`, `dns.allowed_domains` | domain set |
| `filtering.enabled`, `filtering.lists` (from Phase 9 including a list's `trusted` flag), `filtering.custom_rules`, and from Phase 8 `filtering.resources_url` | filter engine |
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
| wire body exceeds `limits.max_buffered_body_bytes` while buffering | buffered chunks, then the rest of the stream, original headers |
| decoded body exceeds the cap, or decoding fails | the original bytes and headers |
| origin fails while the body is being read | `502` |
| otherwise | decoded, spliced, sent without `Content-Encoding`, with a new `Content-Length`, a weak `ETag`, and no `Accept-Ranges` |

#### Cosmetic filtering (Phase 7)

Added on 2026-12-30. What the code does today, checked against the adblock 0.13.3 source (the
version in `Cargo.lock`): the rules written for a site are injected, together with the generic
rules that do not begin with a class or an id. Generic rules that do begin with one, which is
most of them, are never looked up (`P12`). Procedural rules and malformed selectors are handed
over as if they were CSS and can void the whole style rule (`P21`). No scriptlet can be
produced (`P13`), and a strict page policy discards whatever is injected (`P14`). Phase 7 fixes
`P12`, `P21` and `P14`. Scriptlets follow in Phase 8, because they need the resource library;
procedural rules and names that appear after load follow in Phase 11.

adblock is built with its `css-validation` feature from Phase 7. With it the crate parses
every selector when a list is loaded, rejects the ones that are not CSS, and splits a rule
with procedural operators into a chain that it returns in `procedural_actions`, not in
`hide_selectors`.

The cosmetic payload for a page is built after the body has been decoded, because generic
rules depend on what the page contains. For a response that passes the **HTML rewriter**
table:

1. `Engine::url_cosmetic_resources(url)` gives `hide_selectors`, `exceptions`, `generichide`
   and `injected_script`. `procedural_actions` goes to the in-page runtime from Phase 11 and is
   ignored until then.
2. Unless `generichide` is set, `src/proxy/rewrite/names.rs` walks the decoded HTML with the
   tag scanner written in Phase 6 and collects the distinct values of `class` (split on
   whitespace) and `id` attributes: valid UTF-8 only, at most `MAX_NAME_BYTES` each, at most
   `MAX_PAGE_NAMES` in total. They go to `Engine::hidden_class_id_selectors(classes, ids,
   &exceptions)`.
3. The stylesheet is the sorted union of both selector sets, one rule per selector
   (`<selector>{display:none !important}`), leaving out any selector that contains `<`. One
   rule per selector means a selector the browser cannot parse costs only itself. Sorting keeps
   the bytes, and so the policy hash, stable.
4. From Phase 8, when a library is loaded: the script is `injected_script`, with the `<` of
   every `<!--`, `<script` and `</script` (any letter case) written as `\x3C`. That form is
   valid inside JavaScript strings, template literals and regular expressions, so the script
   keeps its meaning and cannot close its own element.
5. If there is neither a rule nor a script, the original bytes and headers are sent.
6. `src/proxy/rewrite/csp.rs` then edits each policy in each `Content-Security-Policy` header
   of the response. For the style block the governing directive is the first present of
   `style-src-elem`, `style-src`, `default-src`; for the script block `script-src-elem`,
   `script-src`, `default-src`. No governing directive: nothing to do. A directive that has
   `'unsafe-inline'` and no nonce or hash source already allows the block: nothing to do.
   Otherwise append `'sha256-<base64 of the block's exact bytes>'`, replacing `'none'` if that
   is the directive's only source. Adding a hash to a directive that relied on
   `'unsafe-inline'` would switch that keyword off for the page's own inline code, which is why
   the second case must be left untouched.
7. Steps 1 to 6 run inside the rewriter's `spawn_blocking` section and under its semaphore.
8. `src/proxy/rewrite/encode.rs` compresses the result again when it is at least
   `RECOMPRESS_MIN_BYTES` long: with Brotli if the client's own `Accept-Encoding` (kept from
   before bloxy replaced it on the outbound request) lists `br`, else with gzip if it lists
   `gzip`, else not at all. It sets `Content-Encoding` and `Content-Length` to match and adds
   `Accept-Encoding` to `Vary`. Every later phase that rewrites a body sends it through this
   step.

This changes when a page is buffered. Today a page is buffered only if a site-specific rule
exists for it; after Phase 7 every eligible HTML page is buffered and decoded while cosmetic
filtering is on, because the generic rules cannot be known before the body is read. Phase 7
measures that cost (`B5`).

The snippet is inserted directly after `<head>`, ahead of any `<meta http-equiv>` policy in
the document, so a policy delivered in markup does not apply to it.

#### Resource library (Phase 8)

Added on 2026-12-30. Since March 2023 a uBlock Origin scriptlet is a JavaScript function, and
its text can only be obtained by loading uBlock Origin's modules in a JavaScript engine.
adblock's own assembler cannot do that, so the library is built outside bloxy, the way Brave
builds the one for its browser (`lib/adBlockRustUtils.js` in `brave-core-crx-packager`, read
on 2026-12-30). The builder here is written for this project and copies no code from either.

`tools/resources/build.mjs <uBlock checkout> <output directory>`, Node standard library only:

1. Import `src/js/resources/scriptlets.js` from the checkout and read its exported
   `builtinScriptlets`. For each entry write `{name, aliases, kind: {"mime":
   "application/javascript"}, content: base64 of fn.toString(), dependencies, permission}`,
   where `permission` is 1 when the entry has `requiresTrust` and 0 otherwise.
2. Import `src/js/redirect-resources.js`, whose default export is a `Map` from file name to
   `{alias, data, params, requiresTrust}`. For each entry without `params`, read
   `src/web_accessible_resources/<name>` and write a resource whose MIME type follows the file
   extension, with the same `permission` rule.
3. Refuse to write anything if a dependency names an entry that does not exist, if two entries
   share a name or alias, or if there are fewer than `MIN_RESOURCES` entries.
4. Write `resources.json` (the array, which is what adblock's `Resource` deserialises) and
   `resources.meta.json` (`{ublock_tag, ublock_commit, built, scriptlets, redirects}`).

`.github/workflows/resources.yml` runs weekly and on demand: find uBlock Origin's latest
release tag, check it out, run the builder, run the Rust test that loads the result through
bloxy's own loader and requires adblock to accept every entry and to produce a script for a
set of sample rules, and from Phase 13 run the coverage check. Only if all of that passes does
it upload `resources.json`, `resources.meta.json` and uBlock Origin's `LICENSE.txt` to the
release `resources`, replacing the previous assets. Only this job has `contents: write`.

In bloxy, `filtering.resources_url` is one more cached download: fetched by the list
downloader with the same size cap and destination policy, stored through `Store::write_list`,
refreshed with the lists, and parsed with `serde_json` into `Vec<Resource>` each time the
filter engine is rebuilt, where `Engine::use_resources` receives it. A file that does not
parse, or holds fewer than `MIN_RESOURCES` entries, becomes the library's status error and the
engine is built without resources. Setting the key to `null` turns scriptlets and redirect
replacements off.

Injecting scriptlets means the lists can run JavaScript from the library in every intercepted
page. Lists choose which scriptlet and which arguments; the code comes only from the library.
The default library changes weekly, without review, to whatever uBlock Origin released. What
stands behind it is uBlock Origin's own release process, the checks in the workflow, and
access control on this repository. An installation that wants a fixed library downloads one
`resources.json`, hosts it, and points `filtering.resources_url` at it.

Two things this rests on were not confirmed and are the first step of the phase: the exact
JSON form adblock expects for `kind` and `permission`, and whether adblock resolves the
`dependencies` of function-style scriptlets when every entry is declared
`application/javascript`, as Brave's builder declares them. A release asset can be downloaded
without signing in only from a public repository; whether `AVoSI-VI/Bloxy-V2` is public was
not checked either.

#### List directives and trust (Phase 9)

Added on 2026-12-30. Directives are handled in two places, because one needs the network and
the other depends on a table that may change without a download.

At download, in `lists::fetch_one`: each `!#include <path>` line is resolved against the
list's URL. It is followed only if the result has the list's scheme and host and lies in or
below the list's directory. The included text is fetched with the same cap and destination
policy and spliced in where the line stood. Includes inside included text are not followed.
At most `MAX_INCLUDES` per list, and the spliced list as a whole stays within
`limits.list_max_bytes`. An include that fails is skipped, the rest of the list is kept, and
the failure is reported in the list's status and in the coverage report. The cache holds the
spliced text.

At engine build, in `src/filter/preprocess.rs`: `!#if <expression>`, `!#else` and `!#endif`
are evaluated with a stack, and lines in a false branch are removed before the text goes to
`FilterSet::add_filter_list`. An expression is made of tokens, `!`, `&&`, `||` and
parentheses. The table is the one in **Decisions**; a token that is not in it is false and is
counted. An `!#endif` with nothing open is ignored, and a block still open at the end of the
file is closed there. Custom rules go through the same code. DNS blocklists do not.

In this phase the table says what bloxy is, not what the client is. `env_chromium` is true
because most clients are Chromium-based and one engine serves them all; Phase 17 replaces that
with one table per browser profile. `cap_user_stylesheet` is false because bloxy's styles are
ordinary page styles, which is the case lists write fallbacks for. `cap_html_filtering` is
false until Phase 14, so lists choose their scriptlet alternatives until then. The evaluator
therefore takes the table as an argument.

Trust: `ListSource` gains `trusted`. When the key is absent it is true for the three uBlock
Origin list URLs of the defaults and false for every other URL. A trusted list, and the custom rules,
are added with `ParseOptions.permissions` set to the bit the library uses for uBlock Origin's
restricted scriptlets (bit 0); other lists keep the default. adblock injects a scriptlet only
when the rule's permissions cover the resource's. The restricted scriptlets can rewrite
responses, set cookies and storage, and click elements, which is why a list has to be named
before it may use them.

#### Redirects and policy rules (Phase 10)

Added on 2026-12-30. `FilterEngine::check` returns one more decision: `Redirect { rule,
content_type, body }`, taken from the `redirect` field of adblock's `BlockerResult` when the
library has the named resource. The proxy answers it `200` with that content type and body,
`Cache-Control: no-store`, and, so that a script reading the answer with `fetch` is not
stopped by the browser, `Access-Control-Allow-Origin` set to the request's `Origin` (or `*`
when there is none) with `Access-Control-Allow-Credentials: true`. It is counted and logged as
a blocked request, with the rule and the replacement's name as the reason. A `CONNECT` that is
only tunnelled cannot be given a replacement, so a redirect match there stays a `403`. When
the library lacks the resource the request is blocked as before.

For requests of type `document` and `sub_frame`, `Engine::get_csp_directives` is asked for the
directives of matching `$csp` rules, and a non-empty answer is added to the response as an
additional `Content-Security-Policy` header; a browser enforces every policy header it
receives. This happens before `csp.rs` amends policies for injected blocks, so an added policy
cannot switch off bloxy's own injection.

#### In-page runtime (Phase 11)

Added on 2026-12-30. Procedural rules have to be executed where the elements are, and names
that appear after load can only be seen there. Both are done by one script of ours.

What a rewritten page receives, directly after `<head>`, in this order:

| block | content | policy hash |
| --- | --- | --- |
| `<style id="bloxy-cosmetic">` | the rules of Phase 7, plus `[data-bloxy-hidden]{display:none !important}`; always present, because the runtime adds rules to this sheet | yes |
| `<script id="bloxy-data" type="application/json">` | `{procedural: [...], generic: true or false}` for this page, with every `<` written as `\u003c` | not needed: a data block is not executed |
| `<script id="bloxy-scriptlets">` | the scriptlets of Phase 8, when there are any | yes |
| `<script id="bloxy-runtime">` | `runtime.js` followed by `procedural.js`, joined at compile time; the same bytes on every page, so its hash is computed once | yes |

The runtime:

- keeps its own references to the DOM functions it uses, taken before any page script runs;
- executes each entry of `procedural`, which is adblock's `procedural_actions` for the page: a
  chain of operators that selects elements, and an action. Operators: `css-selector`,
  `has-text`, `matches-attr`, `matches-css`, `matches-css-before`, `matches-css-after`,
  `matches-path`, `min-text-length`, `upward`, `xpath`. Actions: hide (set
  `data-bloxy-hidden`), `style`, `remove`, `remove-attr`, `remove-class`. An entry with an
  operator or action the runtime does not know is skipped. The list of what it knows is one
  table in `procedural.js`, and a Rust test keeps `src/filter/coverage.rs` in step with it;
- runs once when the document has been parsed and again after changes, through one
  `MutationObserver`, with no more than one pass every `RUNTIME_PASS_MS`;
- when `generic` is true, collects class and id names it has not seen, and sends them in
  batches, at most `INPAGE_MAX_NAMES` at a time, as `POST /.well-known/bloxy/generic` with
  `{url, classes, ids}`. The answer is `{selectors}`. Each selector is added to the
  `bloxy-cosmetic` sheet with `insertRule` inside a `try`, so a selector the browser rejects
  costs only itself. Rules are added through the style sheet object and not by creating a
  `<style>` element, because a page policy that forbids inline styles forbids that too.

`src/proxy/inpage.rs` answers the reserved path. `forward` checks for it before filtering and
before any contact with the origin, for plain HTTP and for intercepted requests alike, and a
request under `/.well-known/bloxy/` is never forwarded. `generic` accepts a JSON body of at
most `INPAGE_BODY_LIMIT`, requires `url` to have the host the request was addressed to, asks
the engine for that URL's exceptions and `generichide`, and returns the matching generic
selectors without any that contain `<`. It keeps no state and is not counted in the request
statistics.

The runtime's `fetch` is governed by the page's `connect-src`, or `default-src` when there is
none. When that directive exists and does not already allow the page's own origin, `csp.rs`
appends `<scheme>://<host>[:port]/.well-known/bloxy/` to it. Nothing at the origin is reachable
through that addition, because the proxy answers the path itself.

Limits that follow from running in the page: page scripts share the runtime's world and can
see or undo what it does; any script on the page can ask the reserved path which generic rules
match a name, which is one more way to detect filtering; and a page that blocks its own
`fetch` breaks late-name lookups, though not procedural rules.

From this phase almost every rewritten page is changed, because the runtime goes in even when
no rule matches yet. The exception is a page for which the engine reports `generichide` and
nothing to inject: nothing can ever apply there, so it is sent with its original bytes, as
step 5 of **Cosmetic filtering** says.

The input format is adblock's. Each entry of `procedural_actions` is a JSON string of
`{"selector": [{"type": "css-selector", "arg": "..."}, {"type": "has-text", "arg": "..."}],
"action": {"type": "style", "arg": "..."}}`, with `action` absent when the rule only hides
(read in the 0.13.3 source). The operators and actions listed above are exactly the ones that
source defines, and adblock produces the chain only when it is built with `css-validation`
(Phase 7). The first step of the phase prints real entries from the version then in use and
fixes the format in `docs/filtering.md`.

#### Automatic updates (Phase 12)

Added on 2026-12-30. `src/updates.rs` is a task `main` starts when `updates.enabled` is true.
It first runs one minute after start and then every `limits.update_check_minutes`.

- A source is due when it has no cached copy, or when its copy is older than its interval. A
  filter list's interval is its `! Expires:` header, which adblock's `read_list_metadata`
  parses as 1 hour to 14 days; without one it is `limits.list_default_expiry_hours`. A DNS
  blocklist uses the default. The resource library uses `limits.resources_expiry_hours`. Each
  interval is stretched or shrunk by up to a tenth, at random, so sources do not all fall due
  together.
- A due source is fetched with `If-Modified-Since` set to the cached copy's time. `304` calls
  `Store::touch_list`; `200` replaces the copy. After the pass, the engines whose inputs
  changed are rebuilt once, through the rebuild plan of Phase 2.
- A failed fetch keeps the cached copy, records the error for the status, and is retried with
  a delay that doubles from 15 minutes to 24 hours. The delays are kept in memory.
- A pass and a manual refresh never run together.

A new installation therefore has its lists about a minute after first start, without
`--update-lists`.

`.github/dependabot.yml` asks for weekly updates of Cargo dependencies, of the actions the
workflows use, and of the npm packages under `tools/`. The CI gates of Phase 0 decide whether
an update can merge.

#### Coverage report (Phase 13)

Added on 2026-12-30. After each filter engine build, and after the new engine is in service,
a blocking task walks the same preprocessed text the engine was built from and fills the
`Coverage` shape under **Interface contract**:

- per list: lines, rules accepted as network or cosmetic, and rules rejected, found by giving
  each line to `adblock::lists::parse_filter` with the list's options;
- scriptlets: for each `+js(...)` rule, whether its first argument is a name or alias in the
  library, with and without the `.js` suffix;
- procedural: for each cosmetic rule, which operators and action it uses, against the table
  the runtime publishes;
- redirects: for each `redirect=` or `redirect-rule=` option, whether the library has the
  resource;
- directives: unknown `!#if` tokens and failed includes, recorded by Phase 9.

Phases 14 to 19 each add the kinds of rule they handle, so that a rule bloxy applies itself
is not counted as rejected, and one it still cannot apply is counted under its own heading.

The report is kept on `AppState`. Its totals are in `Status`, the whole of it is at
`GET /api/v1/coverage` and on a card in the Filter lists tab, and `--coverage-report` prints
it and exits. It parses every rule a second time; that cost is measured in the phase and paid
off the request path.

`tools/coverage-baseline.json` holds three ceilings: the share of `+js(...)` rules that do not
resolve, the share of rules rejected, and the share of procedural rules the runtime cannot
run. The weekly workflow runs
`bloxy --update-lists --import-resources <built file> --coverage-report` on a default
configuration, so the report is about the library it has just built, and fails when a ceiling
is exceeded. A failure that week means the library is not published and someone has to look.
The ceilings are changed only by a commit that says why.

#### Response body filtering (Phase 14)

Added on 2026-12-30. Two kinds of rule change a response before the browser sees it:
`replace=` edits the text of any textual response, and an HTML filter (`site##^selector`)
removes elements from a page. `site##^responseheader(name)` removes a response header. adblock
rejects all three, so bloxy keeps them in tables of its own. A proxy is a good place for them:
they act on every browser alike, and the page cannot see them happen.

Routing. After directives are evaluated, `src/filter/split.rs` looks at each line. A line
adblock can take goes into the text for the engine. A line of a kind bloxy handles goes to the
table for that kind, and is not shown to adblock, which would reject or, worse, misread it.

Rules with an option adblock lacks (`src/filter/modifiers.rs`). `replace=` is the first; Phase
15 adds more. For each such rule bloxy removes the option and the content-type options, and
keeps them in an entry with a number. What is left (pattern, `domain=`, `to=`, party,
`method=`, `match-case`, `important`) is something adblock can match. Its per-rule matcher is
private to the crate, and `check_network_request` names only one matching rule, but a request
may match several `replace=` rules and all of them apply. So the entries of one kind go into
one side `Engine` as `$csp` rules whose value is the entry number, and
`Engine::get_csp_directives` is asked with the request's URL, source and method, presented as
a document request because that is the only kind adblock evaluates `$csp` for. It returns the
values of every matching rule and honours exceptions (`@@...$replace` for all,
`@@...$replace=<value>` for one, which become `@@...$csp` and `@@...$csp=<number>`). Bloxy
then applies each returned entry's content-type test itself, with uBlock Origin's defaults: no
type named means every type but `document`. Whether adblock's `$csp` handling behaves as this
needs is the first step of the phase. If it does not, each entry gets a one-rule `Engine` of
its own, with one more engine in front that says whether any entry matches at all; that is
correct but slower when there are many entries.

Which responses (`src/proxy/rewrite/mod.rs`), following uBlock Origin:

| condition | result |
| --- | --- |
| no `replace=` entry matches the request, and no HTML filter applies to the document | not touched by this phase |
| request method is not `GET` or `POST`, or the request is for a font, image, media or WebSocket | not touched |
| `Content-Disposition` is present and not `inline`, unless the request is for a script | not touched |
| media type is not `text/*` and not one of the JavaScript, JSON, XML, XHTML, DASH and HLS types uBlock Origin lists | not touched |
| charset unknown to `encoding_rs` | not touched |
| body over `limits.max_buffered_body_bytes`, undecodable, or origin failure | as in the **HTML rewriter** table |
| otherwise | buffered, decoded, filtered as below, compressed again |

A request that will be filtered is sent with the `Accept-Encoding` bloxy can decode and
without `Range`, as Phase 6 does for pages.

What happens to the text, in the rewriter's blocking section:

1. `text.rs` turns the bytes into text with `encoding_rs`: the charset of `Content-Type`,
   else the default for the media type, else, for HTML, the one a `<meta>` in the first 1024
   bytes declares.
2. `replace.rs` applies each matching `replace=` entry in list order. A value is
   `/pattern/replacement/flags`, or `json:` or `jsonl:` followed by a JSON path. The first
   form is a JavaScript regular expression, compiled by `src/filter/jsregex.rs`: with the
   `regex` crate, or with `fancy-regex` under `limits.regex_backtrack_limit` when it uses
   lookaround or backreferences; flags and `$1`-style replacements are translated. The other
   two parse the body as JSON, or as one JSON value per line, and remove or edit what the path
   selects, with the evaluator in `src/filter/jsonpath.rs`, written from uBlock Origin's
   documentation of its path syntax. `replace=` is accepted only from trusted lists and the
   custom rules.
3. For an HTML or XHTML document with HTML filters in force, `htmlfilter.rs` parses the text
   with `scraper` (html5ever, the same parsing algorithm browsers use), removes the elements
   each rule selects, and writes the document out again as the doctype followed by the root
   element. That is what uBlock Origin does, so a page with an HTML filter is re-serialised
   there too. A page no HTML filter applies to is never parsed.
4. `text.rs` turns the text back into the charset it came in.
5. If steps 2 and 3 changed nothing, the bytes as decoded in the first place are used.
6. For a page, Phase 7's injection follows; then compression and headers.

HTML filter rules (`src/filter/htmlrules.rs`). A rule is `hosts##^selector`, with `#@#^` for
an exception; it must name at least one host that is not negated, and only an exception may be
global. Bloxy strips the `^` and gives the rule, as an ordinary cosmetic rule, to a side
`Engine` that holds nothing else. For a page URL, that engine's `url_cosmetic_resources` then
returns the plain selectors in force in `hide_selectors` and the procedural ones in
`procedural_actions`, with hostnames, entities, negations and exceptions already applied by
adblock. So the hostname matching, the selector validation and the parsing of operator chains
are adblock's, and only the removal is ours. A global exception is applied when the table is
built.

| operator | how `htmlfilter.rs` runs it |
| --- | --- |
| a CSS selector, including `:has()` and `:not()` | `scraper::Selector` |
| `:has-text(text)` or `:has-text(/regex/)` | the element's text content, tested like uBlock Origin does: a plain string case-insensitively, a regular expression through `jsregex.rs` |
| `:min-text-length(n)` | length of the text content |
| `:matches-attr(...)` | attribute names and values |
| `:upward(n)` or `:upward(selector)` | the n-th ancestor, or the closest ancestor matching the selector |
| `:matches-path(...)` | the page URL's path and query |
| `:xpath(...)` | `xpath.rs`: the parsed page is mirrored into the XPath crate's document, lowercase element names and no namespaces, the expression is evaluated with the current element as context, and result nodes are mapped back |
| `:matches-css(...)` and its `-before` and `-after` forms | never match: there is no layout in a proxy, and uBlock Origin ignores them in HTML filters too |

`responseheader(name)` rules go to the same side engine under a reserved selector name per
header. For a document or frame response, each header named by a rule in force is removed
before anything else reads the headers.

From this phase `cap_html_filtering` is true in the directive table, so lists choose their
`##^` and `replace=` branches and leave the scriptlet fallbacks out. The coverage ceilings are
measured again.

Not confirmed, and the first step of the phase: that `get_csp_directives` behaves as the
matching needs; the exact grammar of a `replace=` value and of uBlock Origin's JSON path;
whether `replace=` and HTML filters need a trusted list in uBlock Origin; which header names
`responseheader()` accepts; that `scraper` supports `:has()` and writes the doctype; and which
XPath crate can evaluate over a tree built from html5ever's.

#### Remaining uBlock Origin rule kinds (Phase 15)

Added on 2026-12-30. Each kind below is dropped by adblock today (`P23`). All but the last two
are entries of `src/filter/modifiers.rs`, matched through the side engines of Phase 14, one
engine per kind so that a blanket exception for one kind leaves the others alone.

| rule | what bloxy does |
| --- | --- |
| `denyallow=a.com\|b.com` | The entry matches as the rule would without the option; the request is then blocked unless its host is one of the listed hosts or below one. |
| `strict1p`, `strict3p` | As above, with the test that the request's host is, or is not, exactly the page's host. |
| a regular expression in `domain=` or `to=` | The entry keeps the plain entries in the option given to adblock and tests the regular expressions itself against the page's or the request's host. |
| a network rule whose pattern is a regular expression adblock cannot compile | The entry's pattern given to adblock is `*`; bloxy tests the URL itself with `jsregex.rs`. |
| `removeparam=/regex/`, `removeparam` without a value, `removeparam=~name` | The query string is rewritten before the request is forwarded: parameters whose `name=value` matches are removed, or all of them, or all but the named one. Plain names stay with adblock. |
| `uritransform=/regex/replacement/` | Trusted lists only. The path and query are rewritten and bloxy answers `307` with the new address, as uBlock Origin redirects. |
| `urlskip=<steps>` | For a top-level navigation, the destination is extracted from the URL by the rule's steps (a named parameter, a regular expression, base64 or URI decoding) and bloxy answers `307` to it. |
| `header=name` or `header=name:value` | Checked when the origin's response headers arrive, for anything but a top-level document: if the named header is present, and its value matches when one is given (a string, a regular expression, or either negated), bloxy discards the response and answers `403`. |
| `permissions=<policy>` | For a document or frame, a `Permissions-Policy` header with the rule's value is added, `\|` written as `, `. |
| `inline-script`, `inline-font` | For a document or frame the rule matches, the policy uBlock Origin uses to forbid inline scripts, or inline fonts, is added through the `$csp` path of Phase 10. |
| `@@...$elemhide` (`ehide`), `@@...$specifichide` (`shide`) | For a matching page, `elemhide` leaves out every hiding rule and the generic lookup, `specifichide` leaves out the rules written for the site. Scriptlets are not affected. |
| a cosmetic rule whose host is a regular expression (`/regex/##.ad`) | The rule is registered in a side cosmetic engine under a reserved host name of its own. For a page, each regular expression is tested against the host; for those that match, that engine is asked as if the page were the reserved host, and its selectors, procedural entries and scriptlets join the page's. |

A rule may carry several of these options; its entry keeps them all. `badfilter` works
because the line with `badfilter` becomes the same side rule with `badfilter`.

Not confirmed, and the first step of the phase: the exact semantics of each option in uBlock
Origin's documentation, in particular the steps of `urlskip`, whether `uritransform` and
`urlskip` need a trusted list, the two policy strings for `inline-script` and `inline-font`,
and whether `elemhide` also stops scriptlets.

#### AdGuard syntax in filter lists (Phase 16)

Added on 2026-12-30. `src/filter/adguard.rs` runs on each line after directives and before
`split.rs`, and rewrites AdGuard-only syntax into the form the rest of bloxy already handles.
A line it cannot rewrite is counted by kind for the coverage report.

| AdGuard rule | becomes |
| --- | --- |
| `hosts#%#//scriptlet('name', 'a', 'b')`, `#@%#` for an exception | `hosts##+js(adg-name, a, b)`: AdGuard's own scriptlet from the library, so the arguments mean what the rule's author meant |
| `hosts#%#<JavaScript>` | trusted lists only: the code is kept in a table and injected in the scriptlets block on matching pages, found through a side cosmetic engine as in Phase 14 |
| `hosts#$#selector { declarations }`, `#@$#` | `hosts##selector:style(declarations)`; `{ remove: true }` becomes `:remove()` |
| `hosts#?#selector`, `#$?#`, and their exceptions | the same rule with `##`, with AdGuard's operator names written as uBlock Origin's (`:contains` as `:has-text`, `:nth-ancestor` as `:upward`, `:if-not(x)` as `:not(:has(x))`) |
| `hosts$$tag[tag-content="x"][min-length="n"]`, `$@$` | `hosts##^tag:has-text(x):min-text-length(n)`, handled by Phase 14 |
| `[$path=/x]hosts##selector` | `hosts##selector:matches-path(/x)` |
| `[$domain=a.com\|b.com]##selector` | `a.com,b.com##selector` |
| `redirect=<AdGuard name>` | unchanged; the library carries AdGuard's redirect resources under their names |
| `$removeheader=name`, `$removeheader=request:name` | a `modifiers.rs` entry: the response header, or the request header, is removed; AdGuard's list of headers that may not be removed is enforced |
| `$cookie`, `$cookie=name`, with `maxAge` and `sameSite` | an entry: matching `Set-Cookie` headers and `Cookie` pairs are removed, or the cookie's lifetime and `SameSite` are rewritten |
| `$referrerpolicy=value` | an entry: a `Referrer-Policy` header is set on documents |
| `$jsonprune=<JSONPath>` | an entry: a body filter of Phase 14; the selected nodes are removed from a JSON response |
| `$xmlprune=<XPath>` | an entry: a body filter; the response is parsed as XML, matching nodes are removed with the XPath crate of Phase 14, and it is written out again |
| `$hls=<pattern>` | an entry: a body filter for HLS playlists; segments or lines matching the pattern are removed as AdGuard's documentation describes |
| `@@...$content`, `$jsinject`, `$urlblock`, `$genericblock` | exceptions: no body filtering; no scriptlets or JavaScript rules; no blocking of the page's requests; no generic network rules |

The library builder adds AdGuard's scriptlets. It reads
`dist/scriptlets.corelibs.json` of the `@adguard/scriptlets` package, which lists each
scriptlet's names and its function as text, and writes one resource per scriptlet named
`adg-<first name>.js` with the other names as `adg-` aliases, wrapped so that it is called the
way adblock calls a scriptlet. Scriptlets whose name begins with `trusted-` get the permission
bit. It adds the package's redirect resources under names uBlock Origin's set does not already
have. `resources.meta.json` records the package's version, and the release carries its
licence.

A list has a `dialect`: `ublock`, the default, or `adguard`. For an `adguard` list the
directive tokens `adguard` and `adguard_ext_chromium` (from Phase 17, the one for the client's
browser) are true and `ext_ublock` is false, so the list's AdGuard branches are the ones
loaded. Translation runs for every list whatever its dialect, because lists mix syntaxes.

Not confirmed, and the first step of the phase: the calling convention of the functions in
`scriptlets.corelibs.json`; the package's licence; the full grammar of each modifier in
AdGuard's knowledge base; and which JSON path notation `$jsonprune` expressions in real lists
use, which decides whether `jsonpath.rs` is extended or a crate is used for them.

#### Browser profiles and the page of a request (Phase 17)

Added on 2026-12-30. `src/proxy/context.rs` derives two things from a request's headers, and
everything that asks a filter engine goes through it.

The profile: a browser family and whether it is mobile, read from `User-Agent` in this order:
Firefox by `Firefox/`; Edge by `Edg/`; Chromium by `Chrome/` or `Chromium/`; Safari by
`Safari/`. Mobile is `Mobile`, `Android` or `iPhone`. Anything else is Chromium desktop. `src/filter/profiles.rs` maps a profile to directive tokens: `env_firefox`,
`env_chromium` (also for Edge), `env_edge`, `env_safari`, `env_mobile`, and for `adguard`
lists the matching `adguard_ext_` token.

The engines: `AppState` holds a set of engines per profile in place of one. Everything built
from list text belongs to the set: the main engine, the side engines of Phases 14 to 16, and
the coverage report. Chromium desktop is built at start, as today. The first request of
another profile is answered with the Chromium desktop set and starts that profile's build in
the background; later requests use it. Two profiles whose preprocessed text is identical
share one set. A set not used for `limits.profile_idle_secs` is dropped, and at most
`limits.max_profiles` exist, the least recently used going first; Chromium desktop is never
dropped. A config change or list refresh rebuilds the sets that exist. The reserved in-page
path uses the profile of the request that calls it.

The page: the source URL given to the engine is the `Referer` when there is one; else the
`Origin` header when it holds an origin; else it is decided by `Sec-Fetch-Site`: `cross-site`
gives a placeholder source on another site, so third-party rules apply, and `same-origin`,
`same-site` and `none` give the request's own URL. With none of the three the request counts
as first-party, as today. A rule limited to named sites by `domain=` can only match when the
page is actually known.

The DNS server has no profile: a DNS query carries no browser.

#### HTTP/2 (Phase 18)

Added on 2026-12-30.

Towards clients. The certificate configuration for an intercepted tunnel offers `h2` and
`http/1.1` by ALPN, and the connection is served by hyper-util's automatic builder, which
speaks whichever was chosen. The admin listener keeps HTTP/1.1, and so does the plain proxy
listener, since a browser talks to a proxy in HTTP/1.1 and asks for a tunnel with `CONNECT`.
An HTTP/2 request arrives with its scheme and authority in the URI and without `Host`; the
target code of Phase 6 already takes the authority from the URI, and for an intercepted
tunnel from the `CONNECT`.

Towards origins. The TLS configuration offers both protocols. When the origin chooses `h2`,
the connection is a hyper HTTP/2 client whose sender can be cloned, so every request of a
client session to that origin shares it, and the idle pool of Phase 6 holds one HTTP/2
connection per origin for all sessions. HTTP/1.1 origins work as before. The two sides are
independent: an HTTP/2 client may be served from an HTTP/1.1 origin and the reverse.

Headers. `Connection`, `Keep-Alive`, `Proxy-Connection`, `Transfer-Encoding` and `Upgrade` do
not exist in HTTP/2; `headers.rs` removes them in both directions, and `Host` is written only
for an HTTP/1.1 origin. Header-case preservation applies to HTTP/1.1 only.

WebSocket (`src/proxy/websocket.rs`). Over HTTP/2 a WebSocket is opened with the extended
`CONNECT` of RFC 8441. Bloxy announces support for it to clients and uses it towards an origin
that announces it. When the two sides differ, bloxy bridges: an extended `CONNECT` from the
client becomes an HTTP/1.1 upgrade request to the origin, with a key bloxy generates and an
accept value it checks, and the reverse. Filtering sees a WebSocket the same way in every
case.

`proxy.http2`, default `true`, turns HTTP/2 off on both sides. Limits: concurrent streams per
connection, and the same header and idle timeouts as HTTP/1.1.

#### DNS rules and HTTP/3 hints (Phase 19)

Added on 2026-12-30. A DNS blocklist may be written in AdGuard's DNS syntax. Today only its
plain lines are used (`P24`).

`domains::parse_domain_list` keeps doing what it does for hosts-file lines, bare domains and
`||domain^` without options, and those stay in the `DomainSet`, which is fast and small. Every
other rule line goes to `src/dns/rules.rs`: `@@` exceptions, `|` anchors, wildcards, regular
expressions, and rules with `$important`, `$badfilter`, `$denyallow`, `$dnstype`,
`$dnsrewrite` or `$client`. Those are matched by an adblock `Engine` built from them, asked
with `https://<name>/` as the URL. `$dnstype`, `$dnsrewrite` and `$client` are options adblock
lacks and are entries of the Phase 14 kind: `$dnstype` is tested against the query's record
type, and `$client` against the address the query came from, when the rule gives an address
or a range. A `$client` that names an AdGuard Home client cannot be matched and the rule is
counted as unsupported.

The order for one query, first match decides:

| step | source | result |
| --- | --- | --- |
| 1 | `dns.allowed_domains` in the config | forwarded |
| 2 | a `$dnsrewrite` rule, unless an exception covers it | answered as the rule says |
| 3 | a blocking rule with `$important` | blocked |
| 4 | an exception from a list (`@@`) | forwarded |
| 5 | the `DomainSet`, then the other blocking rules | blocked |
| 6 | nothing | forwarded |

`src/dns/rewrite.rs` builds the answer for a `$dnsrewrite` rule from the response skeleton of
Phase 5: an address, a CNAME, any other record type AdGuard's documentation lists, or a bare
response code.

The same file removes HTTP/3 hints. An answer from upstream is parsed only when the question
was for an HTTPS or SVCB record and `dns.strip_http3_hints` is on. In each such record, `h3`
and `h3-` identifiers are taken out of the `alpn` parameter; if that empties it, the parameter
goes, and the record is otherwise kept, including its address hints and ECH configuration.
The answer is then encoded again. Every other answer is still relayed byte for byte. A client
that validates DNSSEC itself will reject the edited answer; resolvers on end devices do not.

Not confirmed, and the first step of the phase: AdGuard's precedence between `$dnsrewrite`,
`$important` and exceptions; every form `$dnsrewrite` may take; and hickory-proto's types for
SVCB parameters.

#### Encrypted DNS (Phase 20)

Added on 2026-12-30.

Upstreams (`src/dns/upstream/`). `dns.upstreams` becomes a list of strings. `1.1.1.1:53` is
plain, as today, and existing configurations load unchanged. `tls://host[:853]` is DNS over
TLS: the TCP framing of Phase 5 inside a rustls stream checked against the webpki roots, with
one connection per upstream kept open and reopened when it fails. `https://host/path` is DNS
over HTTPS: a `POST` of `application/dns-message` through a reqwest client of its own. Both go
through `net_guard`. `forward` tries upstreams in order whatever their kind.

Bootstrap (`src/dns/bootstrap.rs`). The host of an encrypted upstream may be a name, and it
must not be resolved through bloxy itself or through a system resolver that points at bloxy.
`dns.bootstrap` is a list of plain resolvers by address, `1.1.1.1:53` and `9.9.9.9:53` by
default, used for nothing but those names, with answers cached for their time to live. An
upstream given by address needs no bootstrap, and takes its certificate name from
`#name` after the address: `tls://1.1.1.1#cloudflare-dns.com`.

Listeners. `dns.tls_listen`, when set, serves DNS over TLS: the TCP handler of Phase 5 behind a
TLS acceptor. `dns.https_listen`, when set, serves DNS over HTTPS at `/dns-query` over
HTTP/1.1 and HTTP/2, as in the table under **Interface contract**. Both hand the message to
the same query handler as UDP and TCP, and have connection and idle limits of their own. The
certificate is minted by the local CA for `dns.tls_hostname`, as the admin listener's is,
unless `dns.tls_cert_file` and `dns.tls_key_file` name a certificate the admin obtained
elsewhere; those two files are read through the `Store` and never written.

#### Operations (Phase 21)

Added on 2026-12-30.

Shutdown (`src/shutdown.rs`). A signal (Ctrl-C, or SIGTERM on Unix) is published once on a
watch channel every accept loop listens to. Each loop stops accepting. Connections are
tracked with hyper-util's graceful-shutdown helper, which lets a request in flight finish and
closes idle connections at once. After `limits.shutdown_grace_secs` whatever is left, tunnels
and WebSockets included, is closed and the process exits. A second signal exits at once. DNS
queries in flight are answered; new ones are not read.

Metrics (`src/metrics.rs`). `GET /api/v1/metrics` writes the Prometheus text format by hand:
the counters of `Stats`; rules and domains loaded, per profile; connections and requests in
flight per listener; rewrites running and waiting; upstream connections open; DNS upstream
failures per upstream; list age and last refresh result per list; certificates cached;
sessions; lockouts; uptime and version. Names begin with `bloxy_`. No client address, URL or
host name appears in a label.

Config revisions. `AppState` keeps a counter that `update_config` increments. `GET
/api/v1/config` sends it as `ETag`, `Status` carries it, and `PUT /api/v1/config` compares
`If-Match` with it inside the same lock that saves, answering `409 config.conflict` when they
differ. The web interface sends `If-Match` on every save and, on a conflict, loads the current
config, keeps the user's unsaved field in view, and says that someone else changed the
configuration. `POST /api/v1/domains` needs no revision: it changes one entry on the server.

Windows. `FsStore::open` runs `icacls <data directory> /inheritance:r /grant:r <user>:(OI)(CI)F`
through `std::process::Command`, with the arguments passed separately and no shell, before it
creates or reads any secret. Files and directories created afterwards inherit the list. If the
command fails, bloxy logs a warning that names the directory and goes on, as it does today.

## Status

```
date|2026-12-30
repo|branch refactor|origin git@github.com:AVoSI-VI/Bloxy-V2.git (read from .git/config; visibility not checked)
toolchain|rust-version 1.85 in Cargo.toml; CI uses dtolnay/rust-toolchain@stable; local rustc and cargo versions not recorded
images|none
deps|requirements in Cargo.toml: tokio 1, hyper 1, hyper-util 0.1, axum 0.8, tower 0.5, rustls 0.23 (ring), tokio-rustls 0.26, rcgen 0.14, hickory-proto 0.26, adblock 0.13 (features embedded-domain-resolver, full-regex-handling), reqwest 0.13, moka 0.12, argon2 0.5, subtle 2, clap 4; thiserror 2 and url 2 declared but unused
lock|some pins read in Cargo.lock: adblock 0.13.3, hyper 1.11.1, hyper-util 0.1.20, rustls 0.23.45, reqwest 0.13.1, hickory-proto 0.26.3, regex 1.13.1, h2 0.4.19, encoding_rs 0.8.41, base64 0.22.1 and 0.23.1
code|bloxy 0.5.0: HTTP/1.1 filtering proxy with TLS interception, DNS blackhole, uBlock Origin filter lists, admin web interface with password and token authentication
suite|cargo test --locked; cargo build --release --locked (release.yml, on push to main only)
phases|none done|0 (scaffolding, CI gates, file splits) not started
```

Nothing has been built for this plan. The planning run could not start a shell, so the test
suite, `rustfmt` and `clippy` were not run and the line counts in **Line budget** were taken
from reading each file to its last line rather than from `wc -l`. Phase 0 begins by measuring
all of that. The dependency changes of the plan are in the `dependencies` row of
**Decisions**. `src/proxy/mod.rs` (689 lines) is the only file over the 500-line target today.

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
  Phase 8 stops refusing scripts and escapes them instead (step 4 of **Cosmetic filtering**),
  because a real scriptlet may hold those sequences inside a string.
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

Confirmed on 2026-12-30 against the adblock 0.13.3 documentation on docs.rs (0.13.3 is the
version in `Cargo.lock`); not yet exercised by a test, which Phase 7 step 1 adds:

- `Engine::url_cosmetic_resources` returns `UrlSpecificResources { hide_selectors,
  procedural_actions, exceptions, injected_script, generichide }`. Its documentation says the
  page's classes and ids must then be passed to `Engine::hidden_class_id_selectors(classes,
  ids, &exceptions)` to obtain the generic rules, unless `generichide` is true. The source
  (`src/cosmetic_filter_cache.rs`) shows that `hide_selectors` already holds, besides the
  site's own rules, the generic rules that do not start with a class or an id.
- Scriptlets and `$redirect` need resources supplied through `Engine::use_resources`.
  `Resource { name, aliases, kind, content, dependencies, permission }` implements
  `Deserialize`.
- `Engine::get_csp_directives(&request)` returns the policy text for `$csp` rules, joined by
  commas when several rules match. Bloxy does not call it today.

Confirmed on 2026-12-30 by reading sources on GitHub and crates.io; nothing was run:

- adblock at tag `v0.13.3`, `src/resources/resource_assembler.rs`: the crate's own scriptlet
  assembler is `#[deprecated]` and reads only the text format uBlock Origin used before commit
  `18a84d2819d49444fc31c5350677ecc5b2ec73c6` (2023-03-24). Its doc comment says the newer
  format should be turned into `Resource`s with JavaScript code. This is why the plan does not
  use the `resource-assembler` feature.
- adblock `v0.13.3`, `src/lists.rs`: a line that starts with `!` is never a rule, so list
  directives are invisible to the engine. `ParseOptions` has `format`, `rule_types` and
  `permissions`. `read_list_metadata` reads `Title`, `Homepage`, `Expires` (1 hour to 14 days)
  and `Redirect` from the first 1024 characters of a list. `parse_filter(line, debug, opts)`
  is public and returns what was wrong with a line.
- adblock `v0.13.3`, `src/resources/resource_storage.rs`:
  `InMemoryResourceStorage::from_resources` drops a resource it cannot add without saying so;
  `add_resource` returns the reason (a name or alias already taken, bad base64, dependencies
  on a type that cannot have them). Bloxy's loader and the workflow's check count failures
  with `add_resource`.
- crates.io: adblock 0.14.0 was published on 2026-12-22, after 0.13.4 to 0.13.11. Its feature
  list is the same as 0.13.3's. What else it changes was not read.
- Brave's `brave-core-crx-packager`, `lib/adBlockRustUtils.js` on `master`: it imports
  `builtinScriptlets` from uBlock Origin's `src/js/resources/scriptlets.js` and writes each
  entry as name, aliases, `kind: {mime: 'application/javascript'}`, base64 of
  `fn.toString()`, and dependencies, after checking that every dependency exists. It also
  carries a table of `!#if` tokens and a preprocessing function, which shows that evaluating
  directives is the embedder's job.
- uBlock Origin on `master`: `src/js/resources/` holds `scriptlets.js` and about thirty
  module files. `src/js/redirect-resources.js` is a module whose default export is a `Map`;
  one entry has `requiresTrust: true` and one has `params`.
- uBlock Origin's `filters.txt` as served on 2026-12-30 (last modified 2026-12-28,
  `Expires: 5 days`), first 40 KB only: it has `!#if` blocks on `cap_html_filtering`,
  `env_mobile`, `env_chromium`, `env_firefox` and `ext_ubol`, several with `!#else`; rules
  using `trusted-replace-xhr-response`, `trusted-rpfr`, `json-prune-fetch-response`, `rmnt`
  and `rpnt`; `redirect=` and `redirect-rule=` options; procedural rules with `:has-text`,
  `:upward`, `:xpath`, `:matches-css-before`, `:matches-path`, `:matches-attr`, `:remove()`
  and `:style()`; HTML filters (`##^script:has-text(...)`) and `replace=` rules; and a rule
  with `denyallow=`.
- adblock `v0.13.3`, `src/filters/cosmetic.rs`: a rule whose body starts with `^` fails with
  `HtmlFilteringUnsupported`; `#%#` and `#$#` fail with `UnsupportedSyntax`; a line starting
  with `[` fails with `LocationModifiersUnsupported`; a hostname that is a regular expression
  is ignored; a generic exception (`#@#` without a host) is an error; `#?#` is accepted and
  ABP names are translated. Without the `css-validation` feature `validate_css_selector`
  returns its input unchanged as one `CssSelector`. With it, selectors are parsed with
  `cssparser` and `selectors`, and these procedural operators are recognised: `has-text`,
  `matches-attr`, `matches-css`, `matches-css-before`, `matches-css-after`, `matches-path`,
  `min-text-length`, `upward`, `xpath`. Actions are `remove`, `style`, `remove-attr` and
  `remove-class`, and are parsed with or without the feature. Operators and actions serialise
  as `{"type": "<kebab-case name>", "arg": "..."}`.
- adblock `v0.13.3`, `src/filters/abstract_network.rs`: the options it knows are `domain`
  (`from`), `to`, `badfilter`, `important`, `match-case`, `third-party` (`3p`), `first-party`
  (`1p`), `tag`, `redirect` (`rewrite`), `redirect-rule`, `csp`, `removeparam`, `generichide`
  (`ghide`), `document` (`doc`), the content types, `all` and `method`. Any other option makes
  the whole rule fail with `UnrecognisedOption`. `removeparam` accepts only a value of
  letters, digits, `_` and `-`. Regular-expression entries of `domain=` are filtered out.
  `csp` together with a content type is an error.
- adblock `v0.13.3`, `src/filters/network.rs`: the trait that matches one parsed rule against
  a request, `NetworkMatchable`, is `pub(crate)`. There is no public way to ask whether one
  rule matches.
- uBlock Origin on `master`, `src/js/traffic.js`: a response body is filtered only for `GET`
  and `POST`, not for fonts, images, media or WebSockets, not when `Content-Disposition` is
  other than `inline` (scripts excepted), only for `text/*` and a fixed set of other media
  types, and only up to 10 MiB. `replace=` runs before HTML filtering. A `replace=` value is
  of type `text`, `json` or `jsonl`. HTML filtering parses the text with `DOMParser`, removes
  nodes, and writes back the doctype and `documentElement.outerHTML`; the result is encoded
  in the charset it came in. `responseheader()` and `permissions=` apply to documents and
  frames; `header=` is not applied to the top-level document; `inline-script` and
  `inline-font` are realised as `Content-Security-Policy` headers.
- uBlock Origin on `master`, `src/js/html-filtering.js`: the operators it runs are `has`,
  `has-text`, `if`, `if-not`, `min-text-length`, `not`, `nth-ancestor`, `spath`, `upward`,
  `xpath` and `content`; others are logged as unsupported. Only exceptions may be global.
  `has-text` with a plain string is case-insensitive.
- docs.rs: `scraper` 0.29.0 wraps html5ever and `selectors`, and removes nodes through
  `HtmlTreeSink::remove_from_parent`. `lol_html` 3.0.3 was considered for HTML filters and not
  chosen: its selectors have no `:has()`, no sibling combinators, and an element cannot be
  removed on the strength of its text. hyper-util 0.1.23 has `server::graceful`.
- AdGuard's Scriptlets repository, `README.md` on `master`: the package ships
  `dist/scriptlets.corelibs.json` (`{version, scriptlets: [{names, scriptlet}]}`, the function
  as text, names including `ubo-` and `abp-` aliases) and `dist/redirects.json`.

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
- Browsers (Phase 7; checked by hand in a browser, since a unit test cannot show it): a CSS
  rule whose selector list holds one unparseable selector is discarded whole; a directive that
  contains a nonce or hash source ignores `'unsafe-inline'`; `'none'` counts only when it is
  the directive's only source; a `<meta http-equiv>` policy does not apply to elements parsed
  before it.
- adblock's newest release still has every call this plan names, with the same meaning
  (Phase 7, step 1, straight after the upgrade).
- The library format (Phase 8): the JSON form of `kind` and `permission`; that adblock
  resolves the `dependencies` of a function-style scriptlet when every entry is declared
  `application/javascript`; that such a scriptlet plus a rule's arguments comes out as a call.
- uBlock Origin's importable modules run under Node without a browser, as they do in Brave's
  packager, and GitHub's `releases/latest` for `gorhill/uBlock` names the newest stable tag
  (Phase 8).
- How a permission mask is constructed for `ParseOptions`; what uBlock Origin does with an
  `!#if` token it does not know and with an `!#include` inside an included file; and whether
  the five default filter lists contain `!#include` lines (Phase 9).
- The form of `BlockerResult.redirect`: a `data:` URL or something else (Phase 10).
- Browsers (Phase 11; by hand): `insertRule` on the sheet of a `<style>` element that a policy
  allowed by hash is itself allowed; a `<script type="application/json">` block is not subject
  to `script-src`.
- adblock's `$csp` handling as a carrier (Phase 14): that `get_csp_directives` returns every
  matching rule's value and not only the first; that `@@...$csp` and `@@...$csp=value` except
  all and one; that an arbitrary token is accepted as the value; that `method=`, `domain=`,
  `to=` and party options are honoured for such rules.
- `scraper`: that its selectors accept `:has()` with relative selectors, and that
  `Html::html()` writes the doctype. An XPath 1.0 crate that can be fed a tree built from
  html5ever's (`sxd-xpath` with `sxd-document` is the first to try). `fancy-regex`: that it
  has a backtrack limit (Phase 14).
- The grammar of uBlock Origin's `replace=`, `uritransform=`, `urlskip=`, `header=` and
  `permissions=` values and of its JSON path, the header names `responseheader()` accepts,
  and which of these need a trusted list (Phases 14 and 15).
- The calling convention of AdGuard's scriptlet functions in `scriptlets.corelibs.json`, the
  package's licence, and AdGuard's grammar for each modifier in scope (Phases 16 and 19).
- hyper and hyper-util (Phases 18 and 21): that the automatic server builder serves HTTP/1.1
  and HTTP/2 on one acceptor and supports upgrades on both; that extended `CONNECT` can be
  enabled on the server and sent by the client; that `GracefulShutdown` can watch
  connections from that builder.
- hickory-proto 0.26 (Phases 19 and 20): its types for SVCB and HTTPS parameters, and for
  the record types `$dnsrewrite` can produce.
- Windows (Phase 21): the `icacls` arguments that leave exactly the current user with full
  control, on the `windows-latest` CI image.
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
| `proxy.http2` | `true` | interface, restart | 18 | speak HTTP/2 to intercepted clients and to origins |
| `dns.enabled`, `dns.listen` | `true`, `127.0.0.1:5353` | interface, restart | - | DNS listener, UDP and TCP |
| `dns.upstreams` | `1.1.1.1:53`, `9.9.9.9:53` | interface | - | resolvers, tried in order; from Phase 20 also `tls://...` and `https://...` |
| `dns.bootstrap` | `1.1.1.1:53`, `9.9.9.9:53` | interface | 20 | plain resolvers used only to look up the names of encrypted upstreams |
| `dns.strip_http3_hints` | `true` | interface | 19 | remove `h3` from HTTPS and SVCB answers |
| `dns.tls_listen`, `dns.https_listen` | unset, unset | interface, restart | 20 | listeners for DNS over TLS and DNS over HTTPS; unset means off |
| `dns.tls_hostname` | unset | interface, restart | 20 | name on the certificate of those listeners; unset means the listen address |
| `dns.tls_cert_file`, `dns.tls_key_file` | unset, unset | file, restart | 20 | a certificate and key from elsewhere, used in place of one minted by the local CA |
| `dns.upstream_timeout_ms` | `3000` | interface | - | wait per upstream |
| `dns.block_response`, `dns.block_ttl` | `null-address`, `60` | interface | - | answer for a blocked name |
| `dns.blocklists`, `dns.blocked_domains`, `dns.allowed_domains` | one list, `[]`, `[]` | interface | - | what the blackhole blocks and allows |
| `filtering.enabled`, `filtering.cosmetic_filtering` | `true`, `true` | interface | - | network and cosmetic filtering |
| `filtering.lists`, `filtering.custom_rules` | five lists, `[]` | interface | - | filter lists and extra rules |
| `filtering.resources_url` | `https://github.com/AVoSI-VI/Bloxy-V2/releases/download/resources/resources.json` | interface | 8 | the resource library; `null` means no scriptlets and no redirect replacements |
| `trusted` on each entry of `filtering.lists` | `true` for the three uBlock Origin list URLs, otherwise `false` | interface | 9 | whether the list may use restricted scriptlets, `replace=`, `uritransform` and JavaScript rules |
| `dialect` on each entry of `filtering.lists` | `ublock` | interface | 16 | `adguard` makes the `adguard` directive tokens true for the list |
| `updates.enabled` | `true` | interface | 12 | refresh lists and the library on their own |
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
| `limits.max_buffered_body_bytes` | `16777216` | file, restart | 1 | largest response body the rewriter buffers |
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
| `limits.update_check_minutes` | `30` | file, restart | 12 | how often the updater looks for due sources |
| `limits.list_default_expiry_hours`, `limits.resources_expiry_hours` | `120`, `24` | file, restart | 12 | refresh interval of a list without `! Expires:`, and of the library |
| `limits.regex_backtrack_limit` | `1000000` | file, restart | 14 | steps a list's regular expression may take when it needs backtracking |
| `limits.max_profiles`, `limits.profile_idle_secs` | `4`, `3600` | file, restart | 17 | browser profiles with engines of their own, and how long an unused one is kept |
| `limits.h2_max_streams` | `100` | file, restart | 18 | concurrent streams on one HTTP/2 connection |
| `limits.dns_encrypted_max_connections`, `limits.dns_encrypted_idle_secs` | `256`, `30` | file, restart | 20 | ceilings of the DNS-over-TLS and DNS-over-HTTPS listeners |
| `limits.shutdown_grace_secs` | `10` | file, restart | 21 | how long requests in flight may finish after a stop signal |
| `MIN_PASSWORD_CHARS`, `MAX_PASSWORD_BYTES` | `8`, `1024` | build | -, 3 | password length |
| `AUTH_BODY_LIMIT`, `API_BODY_LIMIT` | `16384`, `2097152` | build | 3, 4 | request body sizes |
| `COOKIE_NAME`, `TOKEN_PREFIX` | `bloxy_session`, `bloxy_` | build | - | names scripts and browsers see |
| `LEAF_VALIDITY_DAYS`, `LEAF_BACKDATE_HOURS`, `CA_VALIDITY_DAYS` | `365`, `24`, `3650` | build | - | certificate lifetimes |
| `DEFAULT_EVENT_LIMIT`, `EVENT_TARGET_MAX`, `EVENT_REASON_MAX` | `200`, `512`, `256` | build | - | event query and field sizes |
| `DNS_UDP_QUERY_BUFFER`, `BROTLI_BUFFER` | `4096`, `32768` | build | - | receive and decode buffers |
| `MAX_PAGE_NAMES`, `MAX_NAME_BYTES` | `20000`, `256` | build | 7 | class and id names collected from one page, and the longest one kept |
| `MIN_RESOURCES` | `50` | build, and the same number in `build.mjs` | 8 | fewest entries a library may hold before it is treated as broken |
| `DIRECTIVE_TOKENS`, `MAX_INCLUDES` | the table in **Decisions**, `32` | build | 9 | what `!#if` tokens mean; includes followed per list |
| `INPAGE_BODY_LIMIT`, `INPAGE_MAX_NAMES`, `RUNTIME_PASS_MS` | `65536`, `1000`, `100` | build; the last two also in `runtime.js` | 11 | the reserved path's body size and names per request; least time between runtime passes |
| `COVERAGE_TOP` | `50` | build | 13 | entries kept in each "most used" list of the report |
| `RECOMPRESS_MIN_BYTES`, `BROTLI_QUALITY`, `GZIP_LEVEL` | `1024`, `4`, `6` | build | 7 | smallest rewritten body that is compressed again, and how hard |
| `MODIFIER_VALUE_PREFIX` | `bloxy-` | build | 14 | start of the reserved values and selector names bloxy gives to its side engines |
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
| `src/proxy/rewrite/names.rs`, `csp.rs` | 250, 300 |
| `src/filter/mod.rs`, `preprocess.rs`, `resources.rs`, `cosmetic.rs`, `request_type.rs`, `coverage.rs` | 350, 300, 200, 300, 200, 400 |
| `src/filter/split.rs`, `modifiers.rs`, `htmlrules.rs`, `jsregex.rs`, `jsonpath.rs`, `adguard.rs`, `profiles.rs` | 300, 450, 250, 300, 450, 450, 300 |
| `src/proxy/rewrite/encode.rs`, `text.rs`, `replace.rs`, `prune.rs`, `htmlfilter.rs`, `xpath.rs` | 200, 250, 300, 400, 400, 300 |
| `src/proxy/context.rs`, `websocket.rs` | 250, 400 |
| `src/dns/rules.rs`, `rewrite.rs`, `bootstrap.rs`, `serve_tls.rs`, `serve_https.rs`, `upstream/*.rs` | 400, 400, 250, 250, 300, 300 each |
| `src/shutdown.rs`, `src/metrics.rs` | 200, 350 |
| `src/proxy/inpage.rs`, `src/updates.rs` | 250, 350 |
| `src/proxy/assets/runtime.js`, `procedural.js` | 350, 450 |
| `tools/resources/build.mjs`, `tools/runtime-tests/*.mjs` | 250, 400 each |
| `.github/workflows/*.yml` | 200 each |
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

Four lists. Only the first holds exclusions, and every row in it is Josh's decision. An agent
that wants to add a row to it, or to leave something undone, uses the last list and asks.

### Out of scope by Josh's decision

| item | decided |
| --- | --- |
| More than one admin user, roles, external sign-in, a second factor, password reset by e-mail | 2026-11-05 |
| Sessions that survive a restart | 2026-11-05 |
| A lockout bucket per client behind one address; withholding `PUT /api/v1/config` from the bearer token | 2026-11-05 |
| Refusing private LAN destinations by default (`proxy.block_private_networks` exists and is off) | asked 2026-12-30 |
| Starting to listen before the filter engines are built | asked 2026-12-30 |
| Pinning CI actions by commit and running `cargo audit` | asked 2026-12-30 |
| Redacting query strings in the blocked-events log | asked 2026-12-30 |

### What a proxy cannot do

Not decisions. Each is a limit of standing between the browser and the network.

| item | why |
| --- | --- |
| `$popup` and `$popunder` rules | A proxy sees a request for a document, not whether a script opened it in a new window. |
| An isolated world for injected code | Code bloxy injects runs among the page's own scripts, which can see and undo what it does, and can ask the reserved path which generic rules match a name. |
| Knowing the frame a request came from | Bloxy has the request's headers only. Phase 17 uses all three that say anything about the page. |
| HTTP/3 | QUIC does not pass through an HTTP proxy. Bloxy removes the hints that lead a client to it (Phase 19). |
| Anything inside a connection that is tunnelled and not intercepted | Hosts on the bypass list, and every host when interception is off: only the host name can be filtered. |
| `:matches-css()` in HTML filters | It needs layout. uBlock Origin ignores it there as well. |
| AdGuard modifiers that address AdGuard's own apps: `$app`, `$network`, `$extension`, `$stealth`, `$client` by name, `$ctag` | Bloxy has no such apps or client registry. `$client` with an address is handled (Phase 19). |
| DNS over TLS for a device that accepts only publicly trusted certificates | Such a device does not trust the local CA. The admin has to supply a certificate (Phase 20). |

### Costs and risks of the design

| area | what to know |
| --- | --- |
| filtering until the phases land | Generic cosmetic rules, scriptlets, list directives, trusted scriptlets, `$redirect`, `$csp`, procedural rules, HTML filters, `replace=` and the rule kinds adblock drops do not work until Phases 7 to 16, and the README overstates what filtering does until then. |
| open mode | With `auth_required` off, session-only routes answer `403`, so the password and token are managed with the command-line flags. |
| re-serialised pages | A page an HTML filter applies to is parsed and written out again, as uBlock Origin does. Markup a browser would repair is repaired by bloxy first. |
| memory | Each browser profile in use has its own engines, built in debug mode so a blocked event can name its rule. `limits.max_profiles` bounds how many exist. |
| side engines | Rules bloxy matches itself ride on adblock's `$csp` matching. If a later adblock release changes that, Phase 14's fallback applies and matching gets slower. |
| library without review | The default resource library changes weekly to what uBlock Origin and AdGuard released, and its code runs in every intercepted page. The workflow's checks and the coverage ceilings are the gate; an installation can host a fixed copy. |
| library hosting | The default URL works only if `AVoSI-VI/Bloxy-V2` is public, which was not checked, and other people's installations would depend on this repository's release. |
| Node in CI | Building the library and testing the runtime need Node, a second toolchain beside Rust. The binary itself needs none. |
| event log | A blocked event keeps the full URL, query string included, in memory and shows it in the interface. The log is bounded and behind the admin gate. |
| session lookup | The session token is looked up in a hash map, not compared in constant time. It is 256 random bits. |
| edited DNS answers | An HTTPS or SVCB answer with `h3` removed no longer matches its DNSSEC signature. A client that validates signatures itself rejects it; `dns.strip_http3_hints` turns the edit off. |
| `unverified` | The test suite, `rustfmt` and `clippy` state on this branch, and every item under "From knowledge of the libraries" in **Third-party behaviour**. Each is confirmed in the phase that first depends on it; Phase 0 measures the baseline. |

### Open: not yet decided by Josh

An agent adds a row here when a phase meets something it cannot or should not do, with what
it measured, and asks Josh before that phase's commit. The coverage report is the usual
source: a rule kind, operator, modifier or pattern it counts as unsupported, and that is not
already in one of the lists above, belongs here.

| item | found | what it would take | ask by |
| --- | --- | --- | --- |
| uBlock Origin's CNAME uncloaking: testing a request against the rules again under the name its host is an alias for | planning, 2026-12-30 | Bloxy has a resolver, so it could look up the alias and ask the engine a second time. Not part of any phase. | before Phase 15 is committed |
| AdGuard extended-CSS operators the adblock parser rejects, `:matches-property()` among them | planning, 2026-12-30 | An operator of ours in the in-page runtime, and a way around adblock's parser for those rules. How many rules use them is measured in Phase 16. | before Phase 16 is committed |

## Phases

No phase is finished yet. When one is, it gets a row here and a file in `history/` holding its
plan section as it was worked and its progress log.

| phase | what it covered | record |
| --- | --- | --- |
| | none yet | |

The order follows the reuse rule: Phase 0 makes room and adds the gates, Phase 1 builds the
seams the later phases reuse, Phases 2 to 6 fix findings on top of them, Phases 7 to 17 make
filtering keep pace with current lists, and Phases 18 to 21 add HTTP/2, the DNS work and the
operational items. The fixes that matter most are `P1` and `S4` (Phase 3), `S1` (Phase 5),
`B1` (Phase 2), `S5` (Phase 1), and for filtering `P12` and `P21` (Phase 7), `P15` (Phase 9),
`P18` (Phase 11) and `P22` (Phase 14). Phases 7 to 17 build on the rewriter Phase 6 repairs,
the downloader Phase 5 guards and the `Store` of Phase 1. Within them, each phase leaves
filtering better than it found it and can ship on its own. Phases 18 to 21 do not depend on
Phases 7 to 17, except that Phase 19 uses the rule tables of Phase 14, and may be worked
earlier if Josh says so; Phase 20 needs Phase 18. If Josh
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

1. `[ ]` Confirm with a test written first that `Authority::host()` keeps IPv6 brackets (`P5`). Record the result; if it is false, `P5` is smaller than described and step 4 shrinks to the `build_url` and `Host` cases.
2. `[ ]` `S2`: `proxy.allowed_connect_ports` (config, validation, a numeric list field in the Proxy tab); a `CONNECT` to another port is `403`. A tunnelled `CONNECT` is checked with `FilterEngine::check("https://<host>[:port]/", same, "other", "CONNECT")` and a block is `403` with the rule in the event.
3. `[ ]` `P10` (tunnel): in tunnel mode dial through `net_guard` before answering; answer `200` only after the connection exists, else `403`, `502` or `504`.
4. `[ ]` `P5`: `target.rs` strips brackets and lowercases once; `build_url` and the `Host` writer add brackets for IPv6; the CA, the TLS server name and the dialer receive the bare host.
5. `[ ]` `S9`: `build_outbound` always writes `Host` from the target.
6. `[ ]` `S6` (proxy): connection semaphore; header timeout through `http1_server()`; timeouts on the client TLS handshake and on the origin's response head (`504`); tunnels and upgraded streams close after `limits.proxy_tunnel_idle_secs` with no bytes in either direction.
7. `[ ]` `P6`: the one retry described under **Algorithms and failure handling**.
8. `[ ]` `B4`: `server_config_for` uses `try_get_with`; the fingerprint string is computed once in `load_or_create`.
9. `[ ]` `B3`: count origin handshakes for a scripted browsing session through a test origin, before and after a prototype idle pool. Build `src/proxy/pool.rs` (bounded per origin and in total, entries expire after `limits.upstream_idle_secs`, a connection is returned only when its sender is ready) only if handshakes drop by a quarter or more; otherwise record the numbers, leave the code as it is, and move `B3` to **Gaps**.
10. `[ ]` Rewriter eligibility and pass-through (`P10`, `P3`): implement the table under **HTML rewriter**; drop `Range` and `If-Range` from requests that will be rewritten.
11. `[ ]` Rewriter parsing (`P4`): the insertion-point scanner, written in `splice.rs` as an iterator over tags and their attributes so Phase 7 can reuse it to collect class and id names; per-selector filtering in `cosmetic_payload` (refuse `<` and `</style`); refuse a scriptlet containing `<!--`; weak `ETag` and no `Accept-Ranges` on rewritten responses.
12. `[ ]` `B7`: decode and splice run in `spawn_blocking` above `REWRITE_BLOCKING_THRESHOLD`; a semaphore of `limits.max_concurrent_rewrites`.
13. `[ ]` `P7`: `main` also stops on SIGTERM under `#[cfg(unix)]`.
14. `[ ]` Tests: each refusal row of the proxy table; `CONNECT` to port 22 refused; a filter-listed host refused in tunnel mode; an IPv6-literal origin reached through plain HTTP and through an intercepted tunnel; a request with mismatched `Host` reaches the origin with the target's host; slow-header and idle-tunnel timeouts; the retry fires for a bodiless request and not for one with a body; 20 parallel `server_config_for` calls mint once; a 17 MiB chunked page arrives intact and unmodified; `HEAD`, `304` and `206` responses are untouched; `<header>`, a commented `<head>` and a `>` inside an attribute do not attract the snippet; one bad selector leaves the others in place.
15. `[ ]` Documentation: `docs/proxy.md`, `docs/deploy.md`, the README's "How filtering works" and "Limitations"; update **Gaps**, **Configuration** and **Interface contract** here.
16. `[ ]` Check by hand: browse three sites through the proxy with interception on and confirm pages render and blocked events appear; `curl -x http://127.0.0.1:8080 -p telnet://example.com:22` is refused with `403`; `curl -x ... -I` on an HTML page shows the origin's `Content-Length`; `curl -x ... http://[::1]:<port>/` against a local server is refused by policy rather than failing to parse; `kill -TERM` the process and see `shutting down` in the log.
17. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-06-proxy-hardening.md` and add one row to the table under **Phases**.
18. `[ ]` Commit: `proxy: CONNECT policy, Host rewrite, timeouts, IPv6 targets, rewriter fixes`.

Phases 7 to 17 make filtering keep pace with current lists. Read the design sections from
**Cosmetic filtering** to **Browser profiles and the page of a request** under
**Architecture** before starting any of them; each phase names the one it implements.

Phase 7 makes the cosmetic rules that need no resource library work: generic rules are applied
to the names found in the served HTML, every selector gets its own CSS rule, procedural rules
stop being mistaken for CSS, the injected style block survives a strict page policy, and a
rewritten page is compressed again. It begins by moving adblock to its newest release and
switching on its `css-validation` feature, because Phases 7 to 17 all stand on that crate's
API. It builds on the rewriter as Phase 6 leaves it (eligibility table, tag scanner, blocking
section, semaphore). The design is in **Cosmetic filtering** under **Architecture**. It
touches `src/filter.rs`, `src/proxy/rewrite/` and `src/proxy/forward.rs`.

### Phase 7: generic cosmetic rules, page policy, and compression `[ ]`

Files: new `src/filter/mod.rs`, `src/filter/cosmetic.rs`, `src/filter/request_type.rs`,
`src/proxy/rewrite/names.rs`, `src/proxy/rewrite/csp.rs`, `src/proxy/rewrite/encode.rs`,
`docs/filtering.md`; changed `src/proxy/rewrite/mod.rs`, `src/proxy/rewrite/splice.rs`,
`src/proxy/forward.rs`, `src/config/limits.rs`, `src/web/assets/index.html`, `docs/proxy.md`,
`docs/deploy.md`, `README.md`, `Cargo.toml`, `Cargo.lock`; removed `src/filter.rs`.

Reuse: the tag scanner in `src/proxy/rewrite/splice.rs` (Phase 6) for class and id names;
`ca::sha256` for the policy hashes; the rewriter's `spawn_blocking` section and semaphore;
`build_snippet`; the encoders of `flate2` and `brotli`, which are already dependencies for
decoding. Dependency changes: adblock moves to its newest release and gains `css-validation`;
`base64` becomes direct. No new config key, `Store` method or route.

1. `[ ]` adblock upgrade: set the crate to its newest release in `Cargo.toml`, keeping `default-features = false` and the two features already listed, add `css-validation`, and commit `Cargo.lock`. Read its release notes from 0.13.3 onward and run the existing tests. Check every item about adblock under "Confirmed on 2026-12-30" in **Third-party behaviour** against the new version and correct that section. If a call this plan names is gone or means something else, stop and tell Josh before going on. Record how many rules of the five default lists the engine now rejects as invalid CSS, and how long the engine build takes before and after.
2. `[ ]` Tests first, stating today's behaviour so that they fail on the commit before this phase: an engine built from `##.ad-banner` and a page containing `class="ad-banner"` yields that selector (`P12`); an engine built from `example.com##div:has-text(Ad)` and `example.com##.banner` gives a stylesheet for `https://example.com/` in which `.banner` is a rule of its own and `:has-text` does not appear (`P21`). Record in **Progress log** that both fail before the work.
3. `[ ]` Split `src/filter.rs` by moving code: `mod.rs` keeps `FilterEngine`, `build`, `empty`, `check`, `Decision`; `cosmetic.rs` gets `CosmeticPayload` and `cosmetic_payload`; `request_type.rs` gets `request_type_for`. Tests move with their functions.
4. `[ ]` `src/proxy/rewrite/names.rs` (`P12`): collect class and id names from decoded HTML with the Phase 6 scanner, within `MAX_PAGE_NAMES` and `MAX_NAME_BYTES`, skipping values that are not UTF-8.
5. `[ ]` `cosmetic_payload(url, names)` (`P12`): steps 1 to 3 of **Cosmetic filtering**: site rules plus matching generic rules unless `generichide`, exceptions passed through, sorted, one CSS rule per selector.
6. `[ ]` Rewriter order: `forward` no longer asks for the payload before buffering; an eligible page is buffered and decoded, the payload is built from the decoded body, and a page with nothing to inject is sent with its original bytes and headers. Add that row to the **HTML rewriter** table.
7. `[ ]` `src/proxy/rewrite/csp.rs` (`P14`): step 6 of the design for the style block, for every policy in every `Content-Security-Policy` header of a rewritten response, written so that Phases 8 and 11 can pass it more blocks. Add `base64` to `Cargo.toml` at the version already in `Cargo.lock` and record it in **Status**.
8. `[ ]` `src/proxy/rewrite/encode.rs` (`B8`): step 8 of the design. `forward` keeps the client's `Accept-Encoding` before it replaces the header on the outbound request.
9. `[ ]` `B5`: with the default lists loaded, time the whole cosmetic step (engine lookup, name collection, generic lookup, stylesheet build, compression) over 200 saved pages of mixed size and record the median and the worst case. If the median without compression is over 5 ms, cache the sorted generic result per engine keyed by the set of names; otherwise change nothing and record the numbers.
10. `[ ]` Interface: correct the hint under "Apply cosmetic filters" to say what is applied after this phase.
11. `[ ]` Tests: the two from step 2 now pass; a rewritten page is sent with `br` to a client that accepts it, with `gzip` to one that accepts only that, and plain to one that accepts neither, each time with a matching `Content-Length` and `Vary`; a page without the class gets no generic rule; `example.com#@#.ad-banner` removes it for that site only; `@@||example.com^$generichide` removes every generic rule there while site rules remain; a selector containing `<` is left out and the others stay; the stylesheet has one rule per selector; more than `MAX_PAGE_NAMES` names does not fail; a table of policies for `csp.rs` (no policy; `style-src 'self'`; only `default-src 'self'`; `'unsafe-inline'` alone left untouched; `'unsafe-inline'` with a nonce gets the hash; `'none'` replaced; two policies in one header; two headers; `Report-Only` untouched).
12. `[ ]` Documentation: create `docs/filtering.md` as the contract for what filtering supports, with one row per kind of rule and the phase from which it works; `README.md` (the feature list, "How filtering works", "Limitations": generic rules apply to names present in the served HTML; scriptlets and procedural rules are not applied yet); `docs/proxy.md` (what is injected and how policies are amended); `docs/deploy.md` (the new constants); update **Gaps** and **Configuration** here.
13. `[ ]` Check by hand, in a browser that trusts the CA and uses the proxy: add the custom rule `##.bloxy-test-ad`, serve a page containing `<div class="bloxy-test-ad">` from another port on this machine's LAN address, load it through the proxy, and see the element hidden and one `<style id="bloxy-cosmetic">` in the page source. Load a news site with the default lists and compare the number of visible ad placeholders with the commit before this phase. Load a site that sends a strict `Content-Security-Policy` and confirm the browser console shows no violation for the injected style and that the page's own scripts and styles still work. On a site that a default list has a `:has-text` rule for, confirm that its other hidden elements are hidden now and were not on the commit before. In the network panel, confirm a rewritten page arrives with `content-encoding: br`. Record the sites used and what was seen.
14. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-07-generic-cosmetic.md` and add one row to the table under **Phases**.
15. `[ ]` Commit: `filter: apply generic cosmetic rules, validate selectors, and compress rewritten pages`.

Phase 8 gives the engine a resource library built from uBlock Origin's current code, so that
`+js(...)` rules inject scriptlets. It builds on the list downloader (Phases 2 and 5), the
`Store` list cache (Phase 1), and the filter split and policy hashes of Phase 7. The design is
in **Resource library** under **Architecture**. It adds `tools/` and a workflow, and touches
`src/filter/`, `src/lists.rs`, `src/state.rs`, `src/main.rs`, `src/proxy/rewrite/` and the web
interface.

### Phase 8: resource library and scriptlets `[ ]`

Files: new `tools/resources/build.mjs`, `.github/workflows/resources.yml`,
`src/filter/resources.rs`; changed `src/filter/mod.rs`, `src/filter/cosmetic.rs`,
`src/lists.rs`, `src/state.rs`, `src/main.rs`, `src/store/fs.rs`, `src/config/mod.rs`,
`src/config/limits.rs`, `src/config/validate.rs`, `src/proxy/rewrite/splice.rs`,
`src/proxy/rewrite/csp.rs`, `src/web/api.rs`, `src/web/assets/index.html`,
`src/web/assets/app.js`, `src/web/assets/panels.js`, `src/web/tests/contract.rs`,
`scripts/check-lines.sh`, `docs/api.md`, `docs/filtering.md`, `docs/deploy.md`,
`docs/proxy.md`, `README.md`.

Reuse: `lists::fetch_one` and `lists::refresh` with their cap and destination policy, and
`Store::write_list`, `read_list` and `list_meta`, for the library (no new `Store` method);
`ListStatus` for its status; the rebuild table of Phase 2; `build_snippet`; the hash function
in `csp.rs` for the script block; the `data-config` binding and the empty-means-unset handling
that `admin.tls_hostname` already has in `collectAndSave`. No new dependency in the binary.
Node is needed to run the builder.

1. `[ ]` Confirm the format before writing anything lasting. Check out uBlock Origin's latest release tag in a scratch directory, write a first cut of the builder, and in a throwaway Rust test give each entry of its output to `InMemoryResourceStorage::add_resource`. Record how many entries were accepted and why any were refused, the JSON form of `kind` and `permission` that adblock accepts, and whether `example.com##+js(set-constant, a, true)` then yields a script holding the scriptlet's function, its dependencies and a call with the rule's arguments. If dependencies do not resolve, try the function MIME type for the entries whose names end in `.fn` and record what worked. Stop and tell Josh only if no form works.
2. `[ ]` `tools/resources/build.mjs` as designed, with `MIN_RESOURCES` and the three refusals. `scripts/check-lines.sh` also scans `tools`, skipping `node_modules` and `package-lock.json`.
3. `[ ]` `src/filter/resources.rs` (`P13`): parse the library with `serde_json`, add entries one by one so refused ones are counted and named, apply `MIN_RESOURCES`. `FilterEngine::build` takes the result and calls `Engine::use_resources`. A failure becomes the library's status error and the engine is built without resources.
4. `[ ]` `filtering.resources_url` in the config: optional, with a field-level serde default of the project URL (a struct-level default would leave it unset), validated like a list URL. The file is fetched by `refresh_lists`, kept by `prune_lists`, and reported as `Status.resource_library`; the key joins the filter-engine row of the rebuild table. With no cached copy the engine is built without resources and startup logs the same hint it logs for missing lists.
5. `[ ]` `--import-resources <FILE>` in `src/main.rs`, reading the file through a helper in `src/store/fs.rs` and storing it under the configured URL.
6. `[ ]` Script embedding (`P13`): `build_snippet` emits `<script id="bloxy-scriptlets">` with the escaping of step 4 of **Cosmetic filtering**, and the two refusals for scripts are removed (the `</script` one that exists today and the `<!--` one added in Phase 6). The refusals for selectors stay. `csp.rs` receives the script block.
7. `[ ]` A Rust test that runs only when `BLOXY_RESOURCES_FILE` is set: it loads that file through `resources.rs`, requires that no entry is refused, and requires a script for each of a fixed set of rules (`set-constant`, `abort-on-property-read`, `json-prune`, `no-fetch-if`, `remove-node-text`) and no script for a `trusted-` scriptlet, which needs the trust of Phase 9.
8. `[ ]` `.github/workflows/resources.yml` as designed: weekly and on demand; resolve the tag; build; run the test of step 7; upload the three files to the release `resources`. Run it once by hand and confirm that the default URL downloads without signing in. If it does not, because the repository is private, stop and ask Josh where the file should live.
9. `[ ]` Interface: a "Resource library URL" field on the Filter lists tab bound to `filtering.resources_url`, with its status (size, updated, error) beside it and a hint that it is uBlock Origin's code, that it runs in every intercepted page, and that clearing the field turns scriptlets off.
10. `[ ]` Tests, with a small hand-written library as fixture (two scriptlets of ours, one depending on the other): a rule yields a script with both; a file that is not JSON, and one with too few entries, are reported as the library's error and the engine still builds; a config without the key gets the project URL and a config with `null` gets no scriptlets; a script containing `</script>` inside a string is embedded, escaped, and the element still ends where it should; the script block gets its policy hash; `--import-resources` with a good and with a bad file; a contract test for `Status.resource_library`.
11. `[ ]` Measure: with the published library and the five default lists, count the `+js(...)` rules and how many name a scriptlet or alias the library has. Record both numbers; they are the first figures for the ceilings of Phase 13.
12. `[ ]` Documentation: `docs/filtering.md` (the library, where it comes from, its licence, how to build one locally, how to host a fixed copy); `docs/deploy.md` (the key and constant); `docs/api.md` (the `Status` field and the flag); `docs/proxy.md` (the script block); `README.md` (scriptlets are now on, what that means, how to turn them off); update **Gaps**, **Configuration** and **Interface contract** here.
13. `[ ]` Check by hand: build a library locally and start bloxy with `--import-resources`; in a browser that trusts the CA, load a page that a default-list `+js(...)` rule targets and confirm `<script id="bloxy-scriptlets">` is present and the console shows no syntax error; load a site with a strict `Content-Security-Policy` and confirm no violation for the script block; clear the URL field, reload, and confirm the block is gone. After the workflow's first run, start on a fresh data directory, press "Update all lists now", and confirm the library shows a size and no error. Record the sites used and what was seen.
14. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-08-resource-library.md` and add one row to the table under **Phases**.
15. `[ ]` Commit: `filter: scriptlets from a resource library built from uBlock Origin`.

Phase 9 makes bloxy read lists the way uBlock Origin does: it evaluates `!#if` blocks, follows
`!#include`, and lets the admin mark lists as trusted. It builds on the downloader (Phases 2
and 5) and on the library's permission marks (Phase 8). The design is in **List directives and
trust** under **Architecture**. It touches `src/lists.rs`, `src/filter/`, the config and the
web interface.

### Phase 9: list directives and trust `[ ]`

Files: new `src/filter/preprocess.rs`; changed `src/filter/mod.rs`, `src/lists.rs`,
`src/state.rs`, `src/config/mod.rs`, `src/config/limits.rs`, `src/web/api.rs`,
`src/web/assets/panels.js`, `src/web/assets/index.html`, `src/web/tests/contract.rs`,
`docs/filtering.md`, `docs/deploy.md`, `docs/api.md`, `README.md`.

Reuse: `lists::fetch_one` for included files, with the same cap and destination policy; the
`url` crate for resolving an include against the list's URL; `ListStatus.error` for a failed
include; the rebuild table (a changed `trusted` flag rebuilds the filter engine); the list
rows that `renderLists` already draws, for the checkbox. No new dependency, `Store` method or
route.

1. `[ ]` Confirm first, and write what was found into **Third-party behaviour**: read uBlock Origin's preprocessor for what it does with an unknown token, with an `!#include` inside an included file, and which operators an `!#if` expression may hold; download the five default filter lists and record which tokens and how many `!#include` lines each has; find how adblock builds a permission mask for `ParseOptions`. Where uBlock Origin behaves differently from **List directives and trust**, follow uBlock Origin and correct that section.
2. `[ ]` `src/filter/preprocess.rs` (`P15`): the evaluator as designed, a pure function from list text to kept text plus the tokens it did not know.
3. `[ ]` Engine build (`P15`): every filter list and the custom rules pass through it before `add_filter_list`; unknown tokens are kept with the build result for Phase 13 and logged once per list.
4. `[ ]` Includes (`P15`) in `lists::fetch_one`, with the rules and limits of the design; the cache holds the spliced text.
5. `[ ]` Trust (`P16`): `trusted` on `ListSource` as an optional key; when absent it is true for the three uBlock Origin list URLs of the defaults and false otherwise, so an existing configuration gets the same trust as a new one; mapped to `ParseOptions.permissions`; the custom rules are always trusted; `ListStatus.trusted`.
6. `[ ]` Interface: a "Trusted" checkbox on each filter list row, not on DNS blocklists, with a hint saying what a trusted list may do.
7. `[ ]` Tests: a table of directive cases (plain, negated, `&&`, `||`, parentheses, `!#else`, nested blocks, an unknown token, an `!#endif` with nothing open, a block left open); a list with `!#if env_firefox` A `!#else` B `!#endif` loads B only; includes: same directory accepted, another host refused, a parent directory refused, a nested include not followed, a failed include keeps the list and is reported, the count cap; a restricted scriptlet yields a script from a trusted list and from the custom rules and none from an untrusted list; a config entry without `trusted` is trusted when its URL is one of the three uBlock Origin lists and not otherwise; an explicit `false` on such a list is kept.
8. `[ ]` Documentation: `docs/filtering.md` (the token table, the include rule, trust); `docs/deploy.md`; `docs/api.md` (`ListStatus.trusted`); `README.md` (an upgrade note saying that the uBlock Origin lists are trusted and how to change that); update **Gaps** and **Configuration** here.
9. `[ ]` Check by hand: refresh the default lists and read in the log how many lines directives removed from each; put a custom rule between `!#if false` and `!#endif` and confirm it is not applied; on a site whose uBlock Origin rules use a `trusted-` scriptlet, confirm the scriptlet is in the page when the list is ticked as trusted and absent when it is not. Record the site and what was seen.
10. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-09-list-directives.md` and add one row to the table under **Phases**.
11. `[ ]` Commit: `filter: evaluate list directives, follow includes, and mark trusted lists`.

Phase 10 makes the proxy act on two more results the engine already computes: replacements
for `$redirect` rules and policies from `$csp` rules. It builds on the library (Phase 8) and
on `csp.rs` (Phase 7). The design is in **Redirects and policy rules** under **Architecture**.
It touches `src/filter/mod.rs` and `src/proxy/`.

### Phase 10: `$redirect` and `$csp` `[ ]`

Files: changed `src/filter/mod.rs`, `src/proxy/forward.rs`, `src/proxy/connect.rs`,
`src/proxy/body.rs`, `src/proxy/rewrite/mod.rs`, `docs/proxy.md`, `docs/filtering.md`,
`README.md`.

Reuse: `Decision` and `FilterEngine::check`; `proxy::body::full_body`; `Stats::record_blocked`;
`base64`, direct since Phase 7; the library of Phase 8; the place in `forward` where response
headers are cleaned, for the added policy header. No new dependency, config key, `Store`
method or route.

1. `[ ]` Confirm first, with tests against the fixture library: what `BlockerResult.redirect` holds for `||example.com/ads.js$script,redirect=noop.js`, for a `redirect-rule=` that stands alone and one that accompanies a block, and for an exception; and what `get_csp_directives` returns for one rule, for two, and for an exception. Record it in **Third-party behaviour**.
2. `[ ]` `Decision::Redirect` (`P17`): `check` returns it with the replacement's content type and bytes.
3. `[ ]` `forward` answers it as designed: `200`, the headers listed in the design, counted and logged as blocked. `handle_connect` treats it as a block.
4. `[ ]` `$csp` (`P17`): `FilterEngine::csp_directives` for `document` and `sub_frame` requests; `forward` adds the header before the rewriter amends policies.
5. `[ ]` Tests: the replacement is served with its type and body; the cross-origin headers with and without an `Origin`; the event names the rule and the replacement; a rule naming a resource the library lacks blocks with `403`; a tunnelled `CONNECT` gets `403`; the policy header appears on a document and not on a script; an exception removes it; with an added policy that forbids inline script, bloxy's own blocks still carry a hash that allows them.
6. `[ ]` Documentation: the `200` row in `docs/proxy.md`; `docs/filtering.md`; `README.md`; update **Interface contract** and **Gaps** here.
7. `[ ]` Check by hand: find a default-list rule with `redirect=` (the lists have them for analytics and ad loaders), request its target with `curl -x http://127.0.0.1:8080 -i`, and see `200` with the neutral replacement where the commit before gave `403`; load a page that uses that script in a browser and confirm the console no longer reports it as failed. Record the rule and the site.
8. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-10-redirect-csp.md` and add one row to the table under **Phases**.
9. `[ ]` Commit: `proxy: serve $redirect replacements and apply $csp rules`.

Phase 11 puts a small script of bloxy's own into rewritten pages, which runs procedural rules
and reports class and id names that appear after load. It builds on the cosmetic payload and
`csp.rs` (Phase 7) and the block order of Phase 8. The design is in **In-page runtime** under
**Architecture**. It adds `src/proxy/assets/` and Node tests, and touches `src/filter/` and
`src/proxy/`.

### Phase 11: in-page runtime `[ ]`

Files: new `src/proxy/assets/runtime.js`, `src/proxy/assets/procedural.js`,
`src/proxy/inpage.rs`, `tools/package.json`, `tools/package-lock.json`,
`tools/runtime-tests/procedural.test.mjs`, `tools/runtime-tests/names.test.mjs`; changed
`src/filter/cosmetic.rs`, `src/proxy/mod.rs`, `src/proxy/forward.rs`,
`src/proxy/rewrite/mod.rs`, `src/proxy/rewrite/splice.rs`, `src/proxy/rewrite/csp.rs`,
`src/config/limits.rs`, `.github/workflows/ci.yml`, `docs/filtering.md`, `docs/proxy.md`,
`docs/deploy.md`, `README.md`.

Reuse: `cosmetic_payload`, which gains the procedural entries and the `generic` flag; the
generic lookup written in Phase 7, called again by the reserved path; `build_snippet` for the
block order; `csp.rs` for the runtime's hash and the reporting path; `proxy::body` for the
answers; the Node setup of the Phase 8 workflow. One new test-only package, `jsdom`, pinned in
`tools/package-lock.json`. No new dependency in the binary, no config key, no `Store` method.

1. `[ ]` Confirm first: a Rust test prints `procedural_actions` for one rule per operator and per action. Record the JSON, write it into `docs/filtering.md` as the runtime's input format, and correct the operator and action lists in **In-page runtime** to what adblock emits.
2. `[ ]` `procedural.js` (`P18`): one table of operators and one of actions, each entry a small function; an entry the table lacks makes the rule skip. `runtime.js`: start-up with its own references to DOM functions, the observer, the pass timer, and name reporting.
3. `[ ]` The binary embeds both files with `include_str!`, joined. `src/filter/coverage.rs` does not exist yet, so the list of supported operators lives in `src/filter/cosmetic.rs` for now, with a test that reads the table out of `procedural.js` and fails when the two differ.
4. `[ ]` Payload and snippet: the data block with `<` escaped; the style block always present, with the `[data-bloxy-hidden]` rule; the four blocks in the order of the design.
5. `[ ]` `src/proxy/inpage.rs` (`P18`): the reserved path, checked in `forward` before filtering and before any contact with the origin; `generic` as designed; every other path under it `404`.
6. `[ ]` `csp.rs`: the runtime's hash, computed once; the reporting path added to the directive that governs `fetch`.
7. `[ ]` Node tests under `tools/runtime-tests/` with `jsdom`: each operator and action on a small document; a rule with an unknown operator is skipped and the others run; passes are spaced by `RUNTIME_PASS_MS`; new names are reported once, in batches of at most `INPAGE_MAX_NAMES`, and returned selectors are inserted; a selector the sheet rejects does not stop the rest; no report is sent when `generic` is false. `ci.yml` gains a job that runs `npm ci` in `tools/` and `node --test tools/runtime-tests`.
8. `[ ]` Rust tests: the reserved path is answered while the test origin sees no request; a `url` on another host is `400`; an oversized body is refused; an unknown path under it is `404`; a page with `generichide` gets an empty answer; the block order; the data block's escaping; the policy cases for `connect-src` (absent, `'self'` present, a host list, only `default-src`); the runtime's hash is the same on two pages.
9. `[ ]` Documentation: `docs/filtering.md` (operators and actions supported, the reserved path, what running in the page means); the `200` and `404` rows in `docs/proxy.md`; `docs/deploy.md` (constants); `README.md` ("Limitations": procedural rules now work, HTML filters not yet); update **Gaps**, **Configuration** and **Interface contract** here.
10. `[ ]` Check by hand, in a browser that trusts the CA and uses the proxy: add the custom rule `example.com##h1:has-text(Example)` and see the heading hidden on `example.com`; add `##.bloxy-late-ad`, serve a page from this machine's LAN address whose script adds an element with that class after two seconds, and see it hidden; in the network panel see the `POST` to `/.well-known/bloxy/generic` answered, and in the test server's log see that it never arrived there; load a site with a strict `Content-Security-Policy` and confirm no violation from any of the four blocks; on a heavy site, record the runtime's share of scripting time from the browser's profiler.
11. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-11-inpage-runtime.md` and add one row to the table under **Phases**.
12. `[ ]` Commit: `proxy: in-page runtime for procedural rules and names that appear after load`.

Phase 12 makes lists and the resource library refresh on their own, and has dependency
updates proposed automatically. It builds on the downloader, the rebuild plan (Phase 2), the
`Clock` and the `Store` (Phase 1). The design is in **Automatic updates** under
**Architecture**. It adds `src/updates.rs` and touches `src/lists.rs`, `src/store/`,
`src/main.rs` and the web interface.

### Phase 12: automatic updates `[ ]`

Files: new `src/updates.rs`, `.github/dependabot.yml`; changed `src/main.rs`, `src/state.rs`,
`src/lists.rs`, `src/store/mod.rs`, `src/store/fs.rs`, `src/store/mem.rs`,
`src/store/contract.rs`, `src/config/mod.rs`, `src/config/limits.rs`,
`src/config/validate.rs`, `src/web/api.rs`, `src/web/assets/index.html`,
`src/web/assets/panels.js`, `src/web/tests/contract.rs`, `docs/deploy.md`, `docs/api.md`,
`docs/filtering.md`, `README.md`.

Reuse: `lists::fetch_one` and `lists::refresh`; the rebuild plan of Phase 2, so a pass
rebuilds only what changed; the `Clock`, so schedule tests use `ManualClock`; `ListStatus` and
the per-URL refresh errors; `adblock::lists::read_list_metadata` for `! Expires:`, rather than
a parser of ours. One new `Store` method (`touch_list`). No new dependency or route.

1. `[ ]` Store: `touch_list` in the trait, both implementations and the contract suite (the modification time moves forward, the content does not change, an unknown URL is an error).
2. `[ ]` `lists::fetch_one` sends `If-Modified-Since` when there is a cached copy and returns whether the copy was replaced or confirmed.
3. `[ ]` `src/updates.rs` (`P19`): the rule for "due" as a pure function of now, the copy's time, the interval and the jitter; the interval per source; the backoff; the task, sharing one mutex with the manual refresh.
4. `[ ]` Config: `updates.enabled` and the three limits, with bounds in `Config::validate`; `main` starts the task and the startup hint about missing lists changes to say they will be fetched shortly.
5. `[ ]` `ListStatus.next_update`; in the interface, when each list will next be checked, and an "Update automatically" checkbox bound to `updates.enabled`.
6. `[ ]` `.github/dependabot.yml`: weekly for Cargo, for GitHub Actions, and for npm in `tools/`.
7. `[ ]` Tests, driven by `ManualClock` and a local test server: a list with `! Expires: 1 days` is due after a day and not before; one without the header uses the default; the library uses its own interval; `304` touches the copy and rebuilds nothing; `200` rebuilds only the engine that list feeds; a failure keeps the copy, shows the error, and retries after 15 minutes, then 30; with `updates.enabled` false nothing is fetched; a pass and a manual refresh do not overlap; a fresh store gets every list on the first pass.
8. `[ ]` Documentation: `docs/deploy.md` (the keys and how intervals are chosen); `docs/api.md` (`next_update`); `docs/filtering.md`; `README.md` (`--update-lists` is no longer needed on first run); update **Gaps**, **Configuration** and **Data model** here.
9. `[ ]` Check by hand: start on a fresh data directory without flags and, about a minute later, see the lists arrive and the engines rebuild in the log; set one cache file's time back six days with `touch -d` and see it refreshed at the next check; disconnect the network, see the error in the interface with the cached copy still in use, reconnect and see it clear.
10. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-12-automatic-updates.md` and add one row to the table under **Phases**.
11. `[ ]` Commit: `lists: refresh lists and the resource library on their own`.

Phase 13 reports what bloxy loaded but cannot apply, and makes the weekly workflow fail when
that gets worse. It builds on the preprocessor (Phase 9), the library's names (Phase 8), the
runtime's operator table (Phase 11) and the route table (Phase 4). The design is in **Coverage
report** under **Architecture**. It adds `src/filter/coverage.rs` and touches `src/state.rs`,
`src/main.rs`, `src/web/` and the resources workflow.

### Phase 13: coverage report `[ ]`

Files: new `src/filter/coverage.rs`, `tools/coverage-baseline.json`,
`tools/check-coverage.mjs`, `src/web/tests/coverage.rs`; changed `src/filter/mod.rs`,
`src/filter/cosmetic.rs`, `src/state.rs`, `src/main.rs`, `src/web/mod.rs`, `src/web/api.rs`,
`src/web/assets/index.html`, `src/web/assets/panels.js`, `src/web/assets/style.css`,
`.github/workflows/resources.yml`, `docs/api.md`, `docs/filtering.md`, `README.md`.

Reuse: the preprocessed text and the unknown tokens and failed includes that Phase 9 already
records; the library's name and alias index from `src/filter/resources.rs`; the operator list
that Phase 11 put in `src/filter/cosmetic.rs`, which moves here; `adblock::lists::parse_filter`
to find rejected rules, rather than a parser of ours; the `ROUTES` table and its documentation
test. One new route and one new flag. No new dependency or `Store` method.

1. `[ ]` `src/filter/coverage.rs` (`P20`): compute `Coverage` from the inputs listed in the design; pure, so it is tested on small lists.
2. `[ ]` `AppState` runs it in a blocking task after the new engine is in service and keeps the result; a rebuild that starts meanwhile discards the older report.
3. `[ ]` `GET /api/v1/coverage` through `ROUTES`; the totals in `Status`.
4. `[ ]` `--coverage-report` in `src/main.rs`.
5. `[ ]` Interface: a "Coverage" card on the Filter lists tab with the totals and the two "most used" lists, written with `textContent`.
6. `[ ]` Ceilings: run the report on the five default lists with the published library, record the three shares, and write `tools/coverage-baseline.json` with each ceiling a tenth above what was measured. `tools/check-coverage.mjs` compares a report with the file.
7. `[ ]` `resources.yml`: build bloxy, run it with `--update-lists --import-resources --coverage-report`, run `check-coverage.mjs`, and publish only when it passes.
8. `[ ]` Measure how long the report takes on the default lists and record it. If it is longer than the engine build itself, say so in **Gaps**.
9. `[ ]` Tests: a list with one good rule, one the parser rejects and one comment gives the right counts; a `+js(...)` rule naming a missing scriptlet is counted and listed, an alias resolves; a procedural rule with an operator outside the table is counted; a `redirect=` naming a missing resource is counted; unknown tokens and failed includes from Phase 9 appear; the route needs a session or token; the flag prints the same JSON and exits `1` on an empty cache; the documentation test covers the new route.
10. `[ ]` Documentation: `docs/api.md` (the route, the shape, the flag); `docs/filtering.md` (how to read the report, how the ceilings work and how to raise one); `README.md`; update **Interface contract** and **Gaps** here.
11. `[ ]` Check by hand: open the card with the default lists loaded and compare its totals with `curl` on the route and with the flag's output; add a custom rule `example.com##+js(no-such-scriptlet)` and see it listed; run the workflow by hand and see the coverage step pass; lower a ceiling in a scratch branch and see it fail without publishing.
12. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-13-coverage-report.md` and add one row to the table under **Phases**.
13. `[ ]` Commit: `filter: coverage report in the interface, the API and the weekly workflow`.

Phase 14 applies the rules that change a response before the browser sees it: `replace=`, HTML
filters and `responseheader()`. It builds the tables and the matching that Phases 15, 16 and
19 reuse for every other rule adblock drops. It builds on the rewriter (Phases 6 and 7), list
trust (Phase 9) and the coverage report (Phase 13). The design is in **Response body
filtering** under **Architecture**. It touches `src/filter/` and `src/proxy/rewrite/`.

### Phase 14: `replace=`, HTML filters, and `responseheader()` `[ ]`

Files: new `src/filter/split.rs`, `src/filter/modifiers.rs`, `src/filter/htmlrules.rs`,
`src/filter/jsregex.rs`, `src/filter/jsonpath.rs`, `src/proxy/rewrite/text.rs`,
`src/proxy/rewrite/replace.rs`, `src/proxy/rewrite/htmlfilter.rs`,
`src/proxy/rewrite/xpath.rs`; changed `src/filter/mod.rs`, `src/filter/preprocess.rs`,
`src/filter/coverage.rs`, `src/proxy/forward.rs`, `src/proxy/rewrite/mod.rs`,
`src/config/limits.rs`, `tools/coverage-baseline.json`, `docs/filtering.md`, `docs/proxy.md`,
`docs/deploy.md`, `README.md`, `Cargo.toml`, `Cargo.lock`.

Reuse: adblock itself for everything about where a rule applies (patterns, `domain=`, party,
hostnames, entities, exceptions, `badfilter`), through side engines, so bloxy writes no URL or
hostname matcher; adblock's parsing of procedural chains, through `url_cosmetic_resources` of
the side engine; the rewriter's eligibility, buffering, decoding, blocking section, semaphore
and compression; `encoding_rs`, already in the dependency tree; `ListSource.trusted`. New
dependencies: `scraper`, `fancy-regex`, an XPath 1.0 crate, and `encoding_rs` made direct. No
new config key beyond one limit, no `Store` method, no route.

1. `[ ]` Confirm first, with throwaway tests, and record the results in **Third-party behaviour**: everything listed as unconfirmed at the end of **Response body filtering**. Read uBlock Origin's documentation for `replace=`, HTML filters and `responseheader()` and write the grammar of each into `docs/filtering.md`. Count, in the five default lists with `cap_html_filtering` true: `replace=` rules by value type, HTML filters by operator, `responseheader()` rules, and regular expressions that need `fancy-regex`. If `get_csp_directives` cannot carry the matching, build the fallback described in the design and record what it costs with the counted rules.
2. `[ ]` `src/filter/jsregex.rs`: compile a JavaScript regular expression and its flags with `regex`, else with `fancy-regex` under `limits.regex_backtrack_limit`; translate replacement strings; report a pattern neither accepts.
3. `[ ]` `src/filter/split.rs` and `modifiers.rs` (`P22`): route lines; the entry table; the side engine per kind; `entries_for(kind, request)` returning every entry in force, with bloxy's own content-type test. `replace` is the only kind in this phase; trust is enforced here.
4. `[ ]` `src/filter/htmlrules.rs` (`P22`): the side cosmetic engine for `##^` rules and `responseheader()`; `html_filters_for(url)` returning plain selectors, procedural chains and header names.
5. `[ ]` `src/filter/jsonpath.rs`: the path evaluator for `json:` and `jsonl:` values, written from uBlock Origin's documentation, with the examples there as tests.
6. `[ ]` `src/proxy/rewrite/text.rs`: charset detection, decoding and encoding.
7. `[ ]` `src/proxy/rewrite/replace.rs`: apply entries in order to text.
8. `[ ]` `src/proxy/rewrite/htmlfilter.rs` and `xpath.rs`: parse, run each operator of the design's table, remove, serialise. The parsed page never leaves the blocking closure, so it need not be `Send`.
9. `[ ]` Wire into `forward` and `rewrite/mod.rs`: the eligibility table of the design; the request-side `Accept-Encoding` and `Range` handling for requests that will be filtered; the order replace, HTML filters, injection, compression; `responseheader()` removal on documents and frames.
10. `[ ]` Directive table: `cap_html_filtering` becomes true. Coverage: `body_filters` and `patterns` sections; measure the three ceilings again with the new branches and update `tools/coverage-baseline.json`, saying in the commit what moved.
11. `[ ]` Tests: a `replace=` rule changes a JSON response and leaves a non-matching URL alone; two rules on one URL both apply, in list order; an exception for one value, and a blanket exception; `replace=` from an untrusted list is ignored; `$xhr` limits it to that type; a lookaround pattern works and a pattern that exhausts the backtrack limit leaves the body unchanged; `json:` and `jsonl:` values; a response of a media type outside the set, one with `Content-Disposition: attachment`, and one over the cap are untouched; a windows-1252 page comes back in windows-1252 with its non-ASCII text intact; `##^script:has-text(x)` removes the matching inline script and leaves the others; each operator of the table; an exception; a rule for another host does nothing; a page without HTML filters is byte-identical apart from the injection; `responseheader(set-cookie)` removes the header on a document and not on an image; a page with both an HTML filter and cosmetic rules gets both.
12. `[ ]` Measure: time and peak memory of the body filter on a 5 MiB page and on a 5 MiB JSON response; build time and memory of the side engines. Record them.
13. `[ ]` Documentation: `docs/filtering.md` (the three rule kinds, trust, limits, what re-serialising means); `docs/proxy.md`; `docs/deploy.md` (the limit); `README.md` ("How filtering works" and "Limitations"); update **Gaps** and **Configuration** here.
14. `[ ]` Check by hand: with the default lists trusted, open a site the lists have a `replace=` rule for and one they have a `##^` rule for (step 1 names them), and compare with the commit before: the edited response in the network panel, the removed element absent from the page source. Confirm with `curl -x` that the same URL from an untrusted configuration is unchanged. Record the sites and what was seen.
15. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-14-body-filtering.md` and add one row to the table under **Phases**.
16. `[ ]` Commit: `filter: apply replace= rules, HTML filters and responseheader() in the proxy`.

Phase 15 handles the other uBlock Origin rule kinds adblock drops. It builds on the tables and
side engines of Phase 14, the `$csp` path of Phase 10, the cosmetic payload of Phase 7 and
`jsregex.rs`. The design is in **Remaining uBlock Origin rule kinds** under **Architecture**.
It touches `src/filter/` and `src/proxy/forward.rs`.

### Phase 15: remaining uBlock Origin rule kinds `[ ]`

Files: changed `src/filter/split.rs`, `src/filter/modifiers.rs`, `src/filter/mod.rs`,
`src/filter/cosmetic.rs`, `src/filter/coverage.rs`, `src/proxy/forward.rs`,
`src/proxy/headers.rs`, `src/proxy/body.rs`, `tools/coverage-baseline.json`,
`docs/filtering.md`, `docs/proxy.md`, `README.md`.

Reuse: `modifiers.rs` entries and side engines (one more kind each, no new matching code);
`Decision` for the new outcomes; the `$csp` header path of Phase 10 for `inline-script` and
`inline-font`; `Decision::Rewrite` for `removeparam`; `jsregex.rs`; `domains::normalise` and
`DomainSet` for `denyallow` host lists; the side cosmetic engine of Phase 14 for
regular-expression hostnames. No new dependency, config key, `Store` method or route.

1. `[ ]` Confirm first: read uBlock Origin's documentation for each option in the design's table and write its grammar and meaning into `docs/filtering.md`; settle the four points listed as unconfirmed there. Count how many rules of the five default lists use each kind and record the counts.
2. `[ ]` Ask Josh about the row under **Open** in **Gaps** that names this phase (CNAME uncloaking), with how many requests of a browsing session it would change if that can be measured cheaply, before going further. His answer moves the row.
3. `[ ]` `denyallow`, `strict1p`, `strict3p`, regular expressions in `domain=` and `to=`, and patterns adblock cannot compile (`P23`): entries with a predicate; `FilterEngine::check` consults them after the main engine and returns `Block` with the rule.
4. `[ ]` `removeparam` in the forms adblock rejects: the query is rewritten in `check`'s `Rewrite` outcome, after adblock's own `removeparam` rules have run.
5. `[ ]` `uritransform` and `urlskip`: `Decision::Relocate { location, rule }`; `forward` answers `307`. `uritransform` only from trusted lists.
6. `[ ]` `header=`: entries in force are kept with the request; when the response head arrives `forward` tests them and answers `403` in place of the response, dropping the origin's body.
7. `[ ]` `permissions=`, `inline-script`, `inline-font`: headers added on documents and frames, before `csp.rs` amends policies.
8. `[ ]` `elemhide` and `specifichide`: consulted by `cosmetic_payload` and by the reserved in-page path.
9. `[ ]` Regular-expression hostnames on cosmetic rules: the reserved-host registration and the merge into the payload.
10. `[ ]` Coverage: the `modifiers` section counts each option bloxy handles and each it still does not; re-measure the ceilings.
11. `[ ]` Tests, one group per row of the design's table: the rule takes effect; its exception removes the effect; a rule with two of these options needs both; `badfilter` removes it; `uritransform` from an untrusted list is ignored; `header=` does not apply to a top-level document; `removeparam` without a value empties the query; a cosmetic rule with a regular-expression host applies on a matching host and not on another, including its scriptlet.
12. `[ ]` Documentation: `docs/filtering.md`; the `307` and `403` rows in `docs/proxy.md`; `README.md`; update **Interface contract** and **Gaps** here.
13. `[ ]` Check by hand: for three kinds that the default lists use (step 1 says which), find a rule, visit or `curl` its target through the proxy, and compare with the commit before. Record the rules and what was seen.
14. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-15-rule-kinds.md` and add one row to the table under **Phases**.
15. `[ ]` Commit: `filter: handle the uBlock Origin rule kinds adblock drops`.

Phase 16 makes lists written in AdGuard's syntax work. It builds on everything from Phase 7 to
Phase 15: the translator turns AdGuard rules into forms those phases already apply, and adds
the few that have no equivalent. The design is in **AdGuard syntax in filter lists** under
**Architecture**. It touches `src/filter/`, `src/proxy/rewrite/`, the library builder and the
web interface.

### Phase 16: AdGuard syntax in filter lists `[ ]`

Files: new `src/filter/adguard.rs`, `src/proxy/rewrite/prune.rs`; changed
`src/filter/preprocess.rs`, `src/filter/split.rs`, `src/filter/modifiers.rs`,
`src/filter/cosmetic.rs`, `src/filter/coverage.rs`, `src/filter/jsonpath.rs`,
`src/proxy/forward.rs`, `src/proxy/headers.rs`, `src/proxy/rewrite/mod.rs`,
`src/proxy/rewrite/xpath.rs`, `src/config/mod.rs`, `src/web/assets/panels.js`,
`tools/resources/build.mjs`, `tools/package.json`, `tools/package-lock.json`,
`.github/workflows/resources.yml`, `tools/coverage-baseline.json`, `docs/filtering.md`,
`docs/deploy.md`, `README.md`.

Reuse: every rule form of Phases 7 to 15 as the translation target, so a translated rule needs
no new code; `modifiers.rs` entries for AdGuard's modifiers; the body filter of Phase 14 for
`$jsonprune`, `$xmlprune` and `$hls`; the XPath crate of Phase 14 for `$xmlprune`;
`jsonpath.rs`; the side cosmetic engine for JavaScript rules; the script block and its
escaping from Phase 8; the library builder and its checks; `ListSource` and the list rows of
the interface for `dialect`. One new Node package for the build, `@adguard/scriptlets`. No new
Rust dependency, `Store` method or route.

1. `[ ]` Confirm first: the four points listed as unconfirmed in the design. Read AdGuard's knowledge base for every syntax and modifier in the design's table and write its grammar into `docs/filtering.md`. Download AdGuard Base filter in its native form and count its rules by syntax and modifier; record the counts, and which syntaxes occur that the table does not have. Anything the table lacks goes to **Open** in **Gaps**, and Josh is asked about those rows and about the one already there for this phase (extended-CSS operators the adblock parser rejects), with the counts, before step 2.
2. `[ ]` `src/filter/adguard.rs` (`P24`): the cosmetic translations of the table, each a pure function from a line to a line, or to "not translatable" with a reason.
3. `[ ]` JavaScript rules: the table, the side-engine lookup, injection into the script block for trusted lists only.
4. `[ ]` Library: the builder adds AdGuard's scriptlets and redirect resources as designed and records the package version; the workflow installs the package with `npm ci`; the resource test of Phase 8 also requires a script for three AdGuard-syntax rules.
5. `[ ]` Header modifiers: `$removeheader`, `$cookie`, `$referrerpolicy` as entries applied in `forward` and `headers.rs`.
6. `[ ]` Body modifiers: `$jsonprune`, `$xmlprune` and `$hls` in `src/proxy/rewrite/prune.rs`, run where `replace=` runs.
7. `[ ]` Exception modifiers: `$content`, `$jsinject`, `$urlblock`, `$genericblock`.
8. `[ ]` `dialect` on `ListSource`, in validation, in the directive table, and as a select on each filter list row of the interface.
9. `[ ]` Coverage: the `adguard` section; re-measure the ceilings with AdGuard Base added to a test configuration, and record the figures without changing the ceilings, which stay about the default lists.
10. `[ ]` Tests: each row of the table, by its effect through the proxy and not only by the translated text; a scriptlet rule runs AdGuard's function with the rule's arguments; a JavaScript rule from an untrusted list is ignored; `$removeheader` refuses a header on AdGuard's forbidden list; `$cookie` removes one cookie and leaves another; `$jsonprune` on a JSON response; `$xmlprune` on a DASH manifest; `$hls` on a playlist; each exception modifier; an `adguard`-dialect list loads its `!#if (adguard)` branch and a `ublock` list does not.
11. `[ ]` Documentation: `docs/filtering.md` (what of AdGuard's syntax is handled and how, the dialect setting, JavaScript rules and trust); `docs/deploy.md`; `README.md`; update **Gaps** and **Configuration** here.
12. `[ ]` Check by hand: add AdGuard Base filter in its native form with dialect `adguard`, untrusted; read the coverage card; visit three sites its rules target (one cosmetic, one scriptlet, one `$$` rule, named by step 1) and compare with the list disabled. Mark it trusted and confirm a JavaScript rule now appears in the page. Record the sites and what was seen.
13. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-16-adguard-syntax.md` and add one row to the table under **Phases**.
14. `[ ]` Commit: `filter: AdGuard rule syntax, scriptlets and modifiers`.

Phase 17 gives each browser the rules meant for it and finds the page of a request when
`Referer` is missing. It builds on the directive evaluator (Phase 9), which takes its token
table as an argument, and on everything built from list text since. The design is in
**Browser profiles and the page of a request** under **Architecture**. It touches
`src/state.rs`, `src/filter/` and every caller of the engine in `src/proxy/`.

### Phase 17: browser profiles and the page of a request `[ ]`

Files: new `src/filter/profiles.rs`, `src/proxy/context.rs`; changed `src/state.rs`,
`src/filter/mod.rs`, `src/filter/preprocess.rs`, `src/filter/coverage.rs`,
`src/proxy/forward.rs`, `src/proxy/connect.rs`, `src/proxy/inpage.rs`, `src/updates.rs`,
`src/config/limits.rs`, `src/web/api.rs`, `src/web/assets/index.html`,
`src/web/assets/panels.js`, `src/web/tests/coverage.rs`, `docs/filtering.md`, `docs/api.md`,
`docs/deploy.md`, `README.md`.

Reuse: `FilterEngine::build` unchanged, called once per profile with that profile's token
table; the rebuild plan and its mutex from Phase 2; the `Clock` for idle eviction; the
coverage report as it is, once per built profile; `header_str` for the three headers. No new
dependency, `Store` method or route.

1. `[ ]` `src/proxy/context.rs` (`P25`): `RequestContext { profile, source_url }` from a request's headers, as designed; `forward`, `handle_connect` and `inpage.rs` get the engine and the source from it and from nowhere else.
2. `[ ]` `src/filter/profiles.rs`: `Profile`, its token table, and `EngineSet`, everything built from list text for one profile.
3. `[ ]` `AppState`: the map of sets; Chromium desktop built at start; first use of another profile starts its build and is served by Chromium desktop meanwhile; identical preprocessed text shares a set; idle eviction and the cap; rebuilds cover every set that exists.
4. `[ ]` Coverage per profile: the `profile` field, the `profile` query parameter, and a select on the coverage card. `Status.profiles`.
5. `[ ]` Tests: a table of `User-Agent` strings to profiles, current desktop and mobile releases of the four families and some that are none; a list with `!#if env_firefox` A `!#else` B `!#endif` gives A to a Firefox request and B to a Chrome request; the first Firefox request is answered from the Chromium set and a later one from its own (test counter for builds); two profiles with identical text share one set; eviction after the idle time by `ManualClock`, never of Chromium desktop; the cap; a request with `Origin` and no `Referer` is third-party to a rule on another site; `Sec-Fetch-Site: cross-site` alone makes a `$third-party` rule apply and `same-origin` does not; a `domain=` rule does not match on a placeholder source.
6. `[ ]` Measure: memory of one engine set with the default lists, and the time to build a second profile while the proxy serves traffic. Record both, and adjust the default of `limits.max_profiles` only with Josh's agreement.
7. `[ ]` Documentation: `docs/filtering.md` (profiles, how a browser is recognised, what happens to an unknown one, how the page is found); `docs/api.md`; `docs/deploy.md`; `README.md`; update **Gaps** and **Configuration** here.
8. `[ ]` Check by hand: browse the same site with Firefox and with a Chromium browser through the proxy; on the status page see two profiles; in the log see the second set built on first use; with a custom rule inside `!#if env_firefox`, confirm it applies in Firefox only. With a browser extension or `curl -H` remove `Referer` and confirm a third-party request is still blocked.
9. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-17-profiles.md` and add one row to the table under **Phases**.
10. `[ ]` Commit: `filter: one rule set per browser profile; page from Origin and Sec-Fetch-Site`.

Phase 18 adds HTTP/2 towards intercepted clients and towards origins, with WebSocket over
HTTP/2. It builds on the proxy as Phase 6 leaves it (target handling, header hygiene,
timeouts, the idle pool) and on `net_guard`. The design is in **HTTP/2** under
**Architecture**. It touches `src/proxy/` and `src/ca.rs`.

### Phase 18: HTTP/2 `[ ]`

Files: new `src/proxy/websocket.rs`; changed `src/proxy/mod.rs`, `src/proxy/connect.rs`,
`src/proxy/forward.rs`, `src/proxy/upstream.rs`, `src/proxy/pool.rs`, `src/proxy/headers.rs`,
`src/proxy/target.rs`, `src/proxy/testkit.rs`, `src/ca.rs`, `src/config/mod.rs`,
`src/config/limits.rs`, `src/web/assets/index.html`, `docs/proxy.md`, `docs/deploy.md`,
`README.md`, `Cargo.toml`, `Cargo.lock`.

Reuse: `forward` and everything behind it unchanged, since it works on `http` requests and
responses whatever the wire protocol; `resolve_target`; `strip_hop_by_hop`; `relay_upgrade`
for the HTTP/1.1 half of a bridged WebSocket; the idle pool of Phase 6 for shared HTTP/2
connections; `ring`, already present through rustls, for the SHA-1 of the WebSocket accept
value. Dependency changes: the `http2` feature of hyper and `http2` and `server-auto` of
hyper-util; `h2` is already in `Cargo.lock`. If Phase 6 did not build the idle pool, this
phase builds the part of it that holds HTTP/2 connections.

1. `[ ]` Confirm first, with tests: the hyper and hyper-util points listed as unconfirmed in **Third-party behaviour**. Record what was found.
2. `[ ]` `src/ca.rs`: `server_config_for` takes the list of protocols to offer; the proxy asks for `h2` and `http/1.1` when `proxy.http2` is on; the admin listener keeps `http/1.1`.
3. `[ ]` Client side (`B8`): `intercept_tls` serves the connection with the automatic builder, with the header timeout, the stream limit and upgrades.
4. `[ ]` Origin side: `tls_connector` offers both protocols; `Upstream` holds either an HTTP/1.1 sender or a cloneable HTTP/2 sender; the pool keys connections by origin and protocol.
5. `[ ]` Headers and targets: nothing connection-specific crosses to an HTTP/2 peer; `Host` only to HTTP/1.1; the authority of an HTTP/2 request is checked against the tunnel's host, and a mismatch is `400`.
6. `[ ]` `src/proxy/websocket.rs`: the four combinations of client and origin protocol, as designed.
7. `[ ]` `proxy.http2` in the config, the Proxy tab and `docs/deploy.md`; `limits.h2_max_streams`.
8. `[ ]` Tests, with an HTTP/2-capable test origin in `src/proxy/testkit.rs`: an HTTP/2 client and an HTTP/1.1 origin, and the reverse; ten concurrent requests share one origin connection; a blocked request and a rewritten page over HTTP/2; no connection header reaches an HTTP/2 peer; a WebSocket echo in each of the four combinations; an HTTP/2 request naming another authority is refused; `proxy.http2` off negotiates HTTP/1.1 on both sides.
9. `[ ]` Measure: origin and client connections opened, and time to load, for a scripted session of 100 requests to three origins, before and after. Record the numbers.
10. `[ ]` Documentation: `docs/proxy.md`; `docs/deploy.md`; the README's "How filtering works" and "Limitations", which today say HTTP/1.1 only; update **Gaps** and **Configuration** here.
11. `[ ]` Check by hand: in a browser's network panel see `h2` as the protocol for an intercepted site and confirm blocking, cosmetic filtering and a WebSocket-using site all work; `curl -x http://127.0.0.1:8080 --http2 -I` on an HTTPS URL reports HTTP/2; with `proxy.http2` off it reports HTTP/1.1.
12. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-18-http2.md` and add one row to the table under **Phases**.
13. `[ ]` Commit: `proxy: HTTP/2 to clients and origins, and WebSocket over HTTP/2`.

Phase 19 makes DNS blocklists in AdGuard's DNS syntax work in full and removes HTTP/3 hints
from DNS answers. It builds on the DNS module as Phase 5 leaves it (message policy, response
skeleton, TCP upstream), on `modifiers.rs` (Phase 14) and on `jsregex.rs`. The design is in
**DNS rules and HTTP/3 hints** under **Architecture**. It touches `src/dns/`, `src/domains.rs`
and `src/state.rs`.

### Phase 19: DNS rules and HTTP/3 hints `[ ]`

Files: new `src/dns/rules.rs`, `src/dns/rewrite.rs`; changed `src/dns/handle.rs`,
`src/dns/forward.rs`, `src/domains.rs`, `src/state.rs`, `src/filter/modifiers.rs`,
`src/filter/coverage.rs`, `src/config/mod.rs`, `src/web/assets/index.html`, `docs/dns.md`,
`docs/filtering.md`, `docs/deploy.md`, `README.md`.

Reuse: `parse_domain_list` and `DomainSet` for every line they already understand; an adblock
`Engine` for wildcards, anchors, regular expressions, exceptions, `$important`, `$badfilter`
and `$denyallow`, so bloxy writes no pattern matcher; `modifiers.rs` entries for `$dnstype`,
`$dnsrewrite` and `$client`; `response_skeleton` of Phase 5 for answers; the rebuild plan
(the DNS rules are rebuilt with the domain set); `Stats::record_blocked`. No new dependency,
`Store` method or route.

1. `[ ]` Confirm first: the three points listed as unconfirmed in the design; write AdGuard's DNS rule grammar into `docs/dns.md`. Download AdGuard DNS filter and count its lines by kind: plain, exception, wildcard or regular expression, and each modifier. Record the counts.
2. `[ ]` `parse_domain_list` returns, besides the domains, the lines it did not take; comment and blank lines are not among them (`P24`).
3. `[ ]` `src/dns/rules.rs`: the engine, the entries, and `decide(name, record_type, client) -> Decision` implementing the order of the design's table together with the `DomainSet`.
4. `[ ]` `src/dns/rewrite.rs`: answers for `$dnsrewrite`.
5. `[ ]` HTTP/3 hints (`S11`): `dns.strip_http3_hints`; edit HTTPS and SVCB answers as designed; any answer that fails to parse or encode is relayed unchanged.
6. `[ ]` Coverage: the `dns` section, counting DNS rule lines that are neither in the set nor in the engine, by reason.
7. `[ ]` Tests: `@@||a.example^` frees a name another list blocks; `$important` beats the exception; the config allowlist beats `$important`; `||ads*.example.com^` and a regular expression block what they should and nothing else; `$dnstype=AAAA` blocks only that type; `$dnsrewrite` to an address, to a CNAME and to `REFUSED`; `$client` with a range; `$denyallow`; `$badfilter`; a hosts file is handled exactly as before (the existing tests unchanged); an HTTPS answer with `alpn=h3,h2` comes back with `h2` and its other parameters intact; one with only `h3` loses the parameter; with the setting off the answer is byte-identical; an A answer is byte-identical either way.
8. `[ ]` Measure: queries per second through `decide` with StevenBlack hosts and AdGuard DNS filter loaded, against the commit before with the hosts list alone. Record both.
9. `[ ]` Documentation: `docs/dns.md`; `docs/filtering.md`; `docs/deploy.md`; the README's "How filtering works" (DNS) and "Limitations"; update **Interface contract**, **Gaps** and **Configuration** here.
10. `[ ]` Check by hand: add AdGuard DNS filter as a blocklist; `dig` a name it blocks by wildcard and one it excepts; `dig TYPE65 <a site known to publish h3>` through bloxy and directly, and compare the `alpn` values.
11. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-19-dns-rules.md` and add one row to the table under **Phases**.
12. `[ ]` Commit: `dns: AdGuard DNS rule syntax and HTTP/3 hint removal`.

Phase 20 encrypts DNS on both sides: upstream resolvers over TLS or HTTPS, and listeners that
serve clients over TLS and HTTPS. It builds on the DNS module (Phases 5 and 19), `net_guard`,
the CA and the admin listener's TLS setup (for certificates), and the HTTP/2-capable server
builder of Phase 18. The design is in **Encrypted DNS** under **Architecture**. It touches
`src/dns/`, `src/config/` and the `Store`.

### Phase 20: encrypted DNS `[ ]`

Files: new `src/dns/upstream/mod.rs`, `src/dns/upstream/udp.rs`, `src/dns/upstream/tcp.rs`,
`src/dns/upstream/tls.rs`, `src/dns/upstream/https.rs`, `src/dns/bootstrap.rs`,
`src/dns/serve_tls.rs`, `src/dns/serve_https.rs`; changed `src/dns/mod.rs`,
`src/dns/forward.rs`, `src/dns/handle.rs`, `src/config/mod.rs`, `src/config/limits.rs`,
`src/config/validate.rs`, `src/store/mod.rs`, `src/store/fs.rs`, `src/store/mem.rs`,
`src/store/contract.rs`, `src/main.rs`, `src/web/api.rs`, `src/web/assets/index.html`,
`docs/dns.md`, `docs/deploy.md`, `README.md`.

Reuse: `forward_once` and the TCP upstream of Phase 5, moved into `upstream/udp.rs` and
`upstream/tcp.rs` unchanged; the TCP framing for DNS over TLS; `upstream::tls_connector`'s
root store; `net_guard::connect`; a reqwest client built as `lists::client` is, with the
bootstrap resolver in place of the system's; `handle_query` for every transport;
`CertAuthority::server_config_for` and `certificate_host` from the admin listener; the
automatic server builder of Phase 18; the connection limits pattern of Phase 5. One new
`Store` method, `read_external(path)`, for a certificate and key outside the data directory.
No new dependency.

1. `[ ]` Config: `dns.upstreams` as strings, parsed into `Upstream::{Plain, Tls, Https}`, with an existing configuration of addresses loading unchanged; `dns.bootstrap`; the listener keys; `Config::validate` rules (an encrypted upstream with a name needs a bootstrap resolver; a bootstrap resolver is a plain address and not bloxy's own listener; the two certificate files come together).
2. `[ ]` `src/dns/upstream/` (`S11`): move the two plain transports; add `tls.rs` and `https.rs` as designed; `forward` tries them in order under the one timeout.
3. `[ ]` `src/dns/bootstrap.rs`: resolve and cache upstream names through the bootstrap resolvers only; feed the answers to `net_guard` and to the DNS-over-HTTPS client's resolver hook.
4. `[ ]` Store: `read_external` in the trait, both implementations and the contract suite (reads a file, reports a missing one, never writes).
5. `[ ]` `src/dns/serve_tls.rs` and `serve_https.rs`: the two listeners, off unless their key is set; certificate from the CA or from the two files; `/dns-query` as in **Interface contract**; limits and idle timeouts; both covered by the shutdown path once Phase 21 exists.
6. `[ ]` `restart_required` covers the new listener keys; the DNS tab gains the upstream forms in its hint, the bootstrap list, and the listener fields; startup logs each listener and each upstream's kind.
7. `[ ]` Tests, with local test servers for both upstream kinds: a query answered through DNS over TLS and through DNS over HTTPS; a failing encrypted upstream falls through to the next; a certificate for another name is refused; an upstream name is resolved through the bootstrap and never through bloxy (the test resolver counts queries); a client query over DNS over TLS; `GET` and `POST` `/dns-query`, and each error row of the contract table; a blocked name gives the same answer over every transport; the connection cap; a supplied certificate is served in place of a minted one.
8. `[ ]` Documentation: `docs/dns.md` (upstream forms, bootstrap, the listeners, certificates and which devices need a supplied one); `docs/deploy.md`; the README's "Pointing clients at it" and "Limitations"; update **Interface contract**, **Data model**, **Gaps** and **Configuration** here.
9. `[ ]` Check by hand: set the upstreams to one `tls://` and one `https://` resolver, capture traffic on port 53 while resolving names through bloxy, and see none leave except to the bootstrap resolvers for the upstream names; `kdig +tls @127.0.0.1 -p <port> example.com` and `curl --cacert <ca> -H 'accept: application/dns-message' 'https://127.0.0.1:<port>/dns-query?dns=<query>'` both answer; a blocked name is blocked through both.
10. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-20-encrypted-dns.md` and add one row to the table under **Phases**.
11. `[ ]` Commit: `dns: DNS over TLS and DNS over HTTPS, upstream and as listeners`.

Phase 21 adds the four operational items Josh put in scope: draining on shutdown, a metrics
route, config revisions, and access control for the data directory on Windows. It builds on
the accept loops of Phases 3, 5, 6, 18 and 20, the route table of Phase 4, `update_config` of
Phase 2 and `FsStore::open` of Phase 1. The design is in **Operations** under
**Architecture**. It touches `src/main.rs`, every listener, `src/web/` and `src/store/fs.rs`.

### Phase 21: shutdown, metrics, config revisions, and Windows access control `[ ]`

Files: new `src/shutdown.rs`, `src/metrics.rs`, `src/web/tests/operations.rs`; changed
`src/main.rs`, `src/proxy/mod.rs`, `src/proxy/connect.rs`, `src/dns/mod.rs`,
`src/dns/serve_tls.rs`, `src/dns/serve_https.rs`, `src/web/serve.rs`, `src/web/mod.rs`,
`src/web/api.rs`, `src/state.rs`, `src/stats.rs`, `src/store/fs.rs`, `src/error.rs`,
`src/config/limits.rs`, `src/web/assets/app.js`, `src/web/assets/index.html`, `docs/api.md`,
`docs/deploy.md`, `README.md`, `Cargo.toml`.

Reuse: the signal handling `main` already has, including the SIGTERM arm of Phase 6;
hyper-util's `GracefulShutdown`; the counters in `Stats` and the figures `Status` already
gathers; the `ROUTES` table and its documentation test; `update_config`'s lock for the
revision check; `error::Error` for the new code; `FsStore::open`; `api()` in `app.js` for the
new header and the conflict message. Dependency change: the `server-graceful` feature of
hyper-util. No new crate, no `Store` method.

1. `[ ]` `src/shutdown.rs` (`P26`): the signal, the watch channel, the grace period, the second signal. Every accept loop takes the receiver, stops accepting when it fires, and registers its connections with the graceful helper; tunnels and WebSockets are closed at the deadline; DNS listeners stop reading.
2. `[ ]` `src/metrics.rs` and `GET /api/v1/metrics` through `ROUTES`: the figures of the design, in the Prometheus text format, with a test that no label value is a URL, a host name or an address.
3. `[ ]` Config revisions: the counter in `AppState`; `ETag` on `GET /api/v1/config`; `If-Match` checked inside `update_config`; `409 config.conflict`; `Status.config_revision`.
4. `[ ]` Interface: `api()` sends `If-Match` on config saves and, on `409`, reloads the config, keeps the focused field's unsaved value, and shows "Someone else changed the configuration. Review and save again."
5. `[ ]` Windows: the `icacls` call in `FsStore::open` under `#[cfg(windows)]`, arguments passed separately; a warning, not a failure, when it does not succeed.
6. `[ ]` Tests: a slow request in flight when the signal fires completes and the process-level future resolves after it; a new connection after the signal is refused; an idle tunnel is closed at the deadline, which `ManualClock` reaches; a second signal ends at once; the metrics body parses as the text format and carries the request counters; a token can read it and an anonymous request cannot; `PUT` with the current revision succeeds and increments it; with an old one it is `409` and nothing is saved; without `If-Match` it succeeds; two concurrent `PUT`s with the same revision yield one success and one conflict; on Windows (CI's `windows-latest`), after `FsStore::open` the directory's access list names one account.
7. `[ ]` Documentation: `docs/api.md` (the route, the headers, the error code); `docs/deploy.md` (the grace period, scraping the metrics with a token, what the Windows step does and how to check it); `README.md`; update **Interface contract**, **Gaps** and **Configuration** here.
8. `[ ]` Check by hand: start a large download through the proxy, send SIGTERM, and see it finish before the process exits, with "shutting down" and then "stopped" in the log; send SIGTERM twice and see it exit at once. `curl -H "Authorization: Bearer ..." http://127.0.0.1:8081/api/v1/metrics` and read the counters. Open the interface in two browser profiles, save a change in one, then in the other, and see the conflict message and no lost change. On a Windows machine, run `icacls data` after first start and record its output.
9. `[ ]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-21-operations.md` and add one row to the table under **Phases**.
10. `[ ]` Commit: `ops: drain on shutdown, metrics route, config revisions, Windows access control`.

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
node tools/resources/build.mjs <uBlock checkout> out     # resource library, from Phase 8; Node 22 or newer
(cd tools && npm ci) && node --test tools/runtime-tests  # injected runtime, from Phase 11
cargo run -- --data-dir /tmp/bloxy-check                 # scratch instance for hand checks
```

Hand-check tools: `curl` (with `-x http://127.0.0.1:8080` for the proxy and
`--cacert <data-dir>/ca/bloxy-ca.crt` for intercepted HTTPS, `--http2` from Phase 18),
`dig @127.0.0.1 -p 5353`, `kdig +tls` from Phase 20, and a browser for the admin interface at
`http://127.0.0.1:8081` and for everything that concerns injected code. Use a scratch data directory, never
the one in daily use.

A phase is done when: the line check passes; formatting, lints and tests are clean on the
machine doing the work and in CI on all three platforms; the store contract suite passes if
the phase touched storage; the Node tests pass if the phase touched `src/proxy/assets/` or
`tools/`; every finding the phase claims to fix has a test that failed before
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
- 2026-12-30: Plan changed. Nothing built or run, and no code changed. Josh put fixing cosmetic
  filtering in scope. Read the adblock 0.13.3 documentation on docs.rs (`Engine`,
  `UrlSpecificResources`, the `resources` module, `Resource`); `Cargo.lock` pins 0.13.3. It
  confirms that generic rules come only from `hidden_class_id_selectors` and that scriptlets
  need `use_resources`, neither of which bloxy calls. Added findings `P12`, `P13` and `P14`,
  the **Cosmetic filtering** design, and Phase 7; moved the cosmetic part of `B5` from Phase 6
  to Phase 7; took the cosmetic confirmation tests out of Phase 6 step 1. Chosen without
  asking: generic rules are matched in the proxy against names in the served HTML; the
  resource library is a downloaded, cached file whose URL has no default; policy hashes are
  added for injected blocks; `base64` becomes a direct dependency (0.22.1 and 0.23.1 are
  already in `Cargo.lock`). Not checked: a URL that serves the library in the needed format
  (the Brave repository page gave no file listing and a guessed path was a 404); the browser
  behaviours listed under **Third-party behaviour**; how much buffering every HTML page costs.
- 2026-12-30: Plan changed. Nothing built or run, and no code changed. Josh chose to build the
  scriptlet library from uBlock Origin's files with adblock's `resource-assembler` feature
  instead of looking for a ready-made file. Read `resource_assembler.rs` and `Cargo.toml` of
  adblock at tag `v0.13.3`, uBlock Origin's current `src/js/redirect-resources.js`, and the
  GitHub API record of uBlock Origin commit `18a84d2`. Found that the scriptlet assembler is
  deprecated and reads only the format uBlock Origin dropped on 2023-03-24, that it takes a
  path and panics on bad input, and that the feature adds no dependency. Rewrote the library
  part of **Cosmetic filtering**, the matching **Decisions**, **Configuration**, **Gaps** and
  **Third-party behaviour** entries, and Phase 7 (now 17 steps, with a `Store` method and a
  coverage measurement). Chosen without asking: the file is pinned to commit `56b8201`, the
  parent of the format change; `filtering.scriptlets_url` defaults to it, so scriptlets are on
  by default; only the scriptlet assembler is used, not the one for `$redirect` files. Not
  checked: that the pinned file assembles (it was not downloaded); what share of today's
  `+js(...)` rules a 2023 library satisfies.
- 2026-12-30: Plan changed. Nothing built or run, and no code changed. Josh asked what the
  project needs so that its ad blocking keeps pace with current lists, said the code base may
  grow, and asked for the answer as phases with Phase 7 reworked. Read, on GitHub and
  crates.io: adblock `v0.13.3` `lists.rs`, `resource_storage.rs` and `README.md`; the crate's
  version list; Brave's `brave-core-crx-packager` `lib/adBlockRustUtils.js`; the file listing
  of uBlock Origin's `src/js/resources/`; the first 40 KB of uBlock Origin's `filters.txt`; and
  this repository's `.git/config` for the remote. What they showed is under **Third-party
  behaviour**. Dropped: the `resource-assembler` route of the previous entry, its pinned 2023
  file, `filtering.scriptlets_url` and the `with_list_path` store method. Phase 7 now covers
  generic cosmetic rules and page policy only and starts with the adblock upgrade. Added
  findings `P15` to `P20`, six design sections, and Phases 8 (resource library built with Node
  from uBlock Origin's modules, published weekly), 9 (list directives, includes, trusted
  lists), 10 (`$redirect`, `$csp`), 11 (in-page runtime), 12 (automatic updates, Dependabot)
  and 13 (coverage report). Chosen without asking: every row marked `default` among the new
  **Decisions**, notably the directive table, the weekly unreviewed library from uBlock
  Origin's latest release, hosting it as a release asset of this repository, scriptlets on by
  default, no automatic trust for upgraded configurations, the runtime being inline and in the
  page's world, and `jsdom` for its tests. Not checked: whether the repository is public; what
  adblock 0.14.0 changes; the JSON forms adblock expects for the library and emits for
  procedural rules; whether the default lists use `!#include`; uBlock Origin's exact
  preprocessor rules; and the browser behaviours listed as unconfirmed.
- 2026-12-30: Plan changed. Nothing built or run, and no code changed. Josh put HTML filters
  and `$replace` in scope and said he is to be asked before anything is left out. Read, on
  GitHub and docs.rs: adblock `v0.13.3` `filters/cosmetic.rs`, `filters/network.rs`,
  `filters/abstract_network.rs` and `cosmetic_filter_cache.rs`; uBlock Origin's `traffic.js`,
  `html-filtering.js` and `httpheader-filtering.js`; the documentation of `lol_html`,
  `scraper` and hyper-util; AdGuard's Scriptlets `README.md`; and some pins in `Cargo.lock`.
  What they showed is under **Third-party behaviour**. Two things changed what the plan said
  before: adblock is built without `css-validation`, so procedural rules and bad selectors
  reach the page as CSS and can void the page's whole hiding rule (new finding `P21`, fixed in
  Phase 7); and generic rules that do not begin with a class or id are already applied today
  (`P12` corrected). Josh was then asked, in two forms, about every exclusion in the plan and
  every one the new designs would have made. He put in scope: all rule kinds adblock drops;
  AdGuard syntax in filter lists and in DNS blocklists, with `$hls` and `$xmlprune`; a rule
  set per browser; `Origin` and `Sec-Fetch-Site` for the page of a request; HTTP/2, with
  WebSocket over it; encrypted DNS upstream and for clients; removing HTTP/3 hints from DNS
  answers; compressing rewritten responses; trusting the uBlock Origin lists on upgrade;
  `:xpath()` in HTML filters; regular expressions with lookaround; draining on shutdown;
  metrics; config edit conflicts; Windows access control. He left out: listening before the
  engines are built; pinning CI actions and `cargo audit`; redacting the event log. Added:
  the scope rule under **Rules for this work**; findings `P21` to `P26`, `B8` and `S11`;
  eight design sections; Phases 14 to 21; steps in Phase 7 for `css-validation` and
  compression; the trust default in Phase 9; **Gaps** rewritten as four lists.
  `limits.max_buffered_html_bytes` was renamed `limits.max_buffered_body_bytes`. Chosen
  without asking, all marked `default` in **Decisions**: the crates (`scraper`, `fancy-regex`,
  an XPath crate, `encoding_rs`), matching bloxy's own rules through adblock's `$csp` handling,
  AdGuard scriptlets from `@adguard/scriptlets` under an `adg-` prefix, the `dialect` key,
  lazily built profiles with a cap of four, `dns.strip_http3_hints` on, Brotli or gzip for
  rewritten responses, a ten-second grace period, the Prometheus text format, `If-Match` being
  optional, and `icacls`. Two rows are under **Open** in **Gaps** and have not been put to
  Josh in a form: CNAME uncloaking, and AdGuard extended-CSS operators the adblock parser
  rejects. Not checked: every item newly listed as unconfirmed under **Third-party
  behaviour**; how many rules of each new kind the default lists hold; memory per profile.
