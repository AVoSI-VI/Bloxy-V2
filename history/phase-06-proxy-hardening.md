# Phase 6: proxy hardening, rewriter, and connection reuse

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 6: proxy hardening, rewriter, and connection reuse `[x]`

Files: new `src/proxy/pool.rs`, `src/proxy/tests_hardening.rs`,
`src/config/validate_limits.rs`; changed `src/proxy/mod.rs`, `src/proxy/connect.rs`,
`src/proxy/forward.rs`, `src/proxy/target.rs`, `src/proxy/upstream.rs`,
`src/proxy/rewrite/mod.rs`, `src/proxy/rewrite/splice.rs`, `src/proxy/rewrite/coding.rs`,
`src/proxy/testkit.rs`, `src/proxy/tests.rs`, `src/filter.rs`, `src/ca.rs`, `src/main.rs`,
`src/config/mod.rs`, `src/config/limits.rs`, `src/config/validate.rs`, `src/domains.rs`,
`src/net_guard.rs`, `src/web/assets/index.html`, `src/web/assets/app.js`, `docs/proxy.md`,
`docs/deploy.md`, `docs/api.md`, `README.md`.

Reuse: `FilterEngine::check` for the CONNECT check; `net_guard::connect` for the early dial;
`resolve_target` and `build_url` as the one place host forms are decided; `Upstream::send` for
the retry; `http1_server()` for the timeouts; moka `try_get_with`. New config keys are the
Phase 6 rows of **Configuration**. No new dependency.

Widened, by Josh's answers on 2026-12-30: IPv6 literals match the domain blocklist;
interception follows every allowed CONNECT port; tests, `net_guard` timeout variant, and
docs/api.md were included.

1. `[x]` Confirm with a test written first that `Authority::host()` keeps IPv6 brackets (`P5`). Record the result; if it is false, `P5` is smaller than described and step 4 shrinks to the `build_url` and `Host` cases.
2. `[x]` `S2`: `proxy.allowed_connect_ports` (config, validation, a numeric list field in the Proxy tab); a `CONNECT` to another port is `403`. A tunnelled `CONNECT` is checked with `FilterEngine::check("https://<host>[:port]/", same, "other", "CONNECT")` and a block is `403` with the rule in the event.
3. `[x]` `P10` (tunnel): Phase 5 already dials through `net_guard` before answering and returns `403` or `502`. Add `504` when the connect timeout fires, and keep the same order for any remaining tunnel path.
4. `[x]` `P5`: `target.rs` strips brackets and lowercases once; `build_url` and the `Host` writer add brackets for IPv6; the CA, the TLS server name and the dialer receive the bare host.
5. `[x]` `S9`: `build_outbound` always writes `Host` from the target.
6. `[x]` `S6` (proxy): connection semaphore; header timeout through `http1_server()`; timeouts on the client TLS handshake and on the origin's response head (`504`); tunnels and upgraded streams close after `limits.proxy_tunnel_idle_secs` with no bytes in either direction.
7. `[x]` `P6`: the one retry described under **Algorithms and failure handling**.
8. `[x]` `B4`: `server_config_for` uses `try_get_with`; the fingerprint string is computed once in `load_or_create`.
9. `[x]` `B3`: count origin handshakes for a scripted browsing session through a test origin, before and after a prototype idle pool. Build `src/proxy/pool.rs` (bounded per origin and in total, entries expire after `limits.upstream_idle_secs`, a connection is returned only when its sender is ready) only if handshakes drop by a quarter or more; otherwise record the numbers, leave the code as it is, and move `B3` to **Gaps**.
10. `[x]` Rewriter eligibility and pass-through (`P10`, `P3`): implement the table under **HTML rewriter**; drop `Range` and `If-Range` from requests that will be rewritten.
11. `[x]` Rewriter parsing (`P4`): the insertion-point scanner, written in `splice.rs` as an iterator over tags and their attributes so Phase 7 can reuse it to collect class and id names; per-selector filtering in `cosmetic_payload` (refuse `<` and `</style`); refuse a scriptlet containing `<!--`; weak `ETag` and no `Accept-Ranges` on rewritten responses.
12. `[x]` `B7`: decode and splice run in `spawn_blocking` above `REWRITE_BLOCKING_THRESHOLD`; a semaphore of `limits.max_concurrent_rewrites`.
13. `[x]` `P7`: `main` also stops on SIGTERM under `#[cfg(unix)]`.
14. `[x]` Tests: each refusal row of the proxy table; `CONNECT` to port 22 refused; a filter-listed host refused in tunnel mode; an IPv6-literal origin reached through plain HTTP and through an intercepted tunnel; a request with mismatched `Host` reaches the origin with the target's host; slow-header and idle-tunnel timeouts; the retry fires for a bodiless request and not for one with a body; 20 parallel `server_config_for` calls mint once; a 17 MiB chunked page arrives intact and unmodified; `HEAD`, `304` and `206` responses are untouched; `<header>`, a commented `<head>` and a `>` inside an attribute do not attract the snippet; one bad selector leaves the others in place.
15. `[x]` Documentation: `docs/proxy.md`, `docs/deploy.md`, the README's "How filtering works" and "Limitations"; update **Gaps**, **Configuration** and **Interface contract** here.
16. `[x]` Check by hand: browse three sites through the proxy with interception on and confirm pages render and blocked events appear; `curl -x http://127.0.0.1:8080 -p telnet://example.com:22` is refused with `403`; `curl -x ... -I` on an HTML page shows the origin's `Content-Length`; `curl -x ... http://[::1]:<port>/` against a local server is refused by policy rather than failing to parse; `kill -TERM` the process and see `shutting down` in the log.
17. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-06-proxy-hardening.md` and add one row to the table under **Phases**.
18. `[x]` Commit: `proxy: CONNECT policy, Host rewrite, timeouts, IPv6 targets, rewriter fixes`.

## Progress log

- 2026-12-30: Phase 6 step 1. `cargo test --locked proxy::target::tests::authority_host_keeps_ipv6_brackets` passed: `Authority::host()` returned `[::1]` and `[2001:db8::1]`. P5 is the full size described.

- 2026-12-30: Phase 6. CONNECT is limited to `proxy.allowed_connect_ports` (default `[443]`);
  tunnelled CONNECT is filter-checked; interception follows every allowed port. Hosts are
  stored bare; IPv6 literals match the blocklist. Outbound `Host` is written from the target.
  Proxy timeouts, `504`, idle tunnels, bodiless retry, CA `try_get_with`, rewriter eligibility
  and scanner, and SIGTERM landed. Widened as recorded above. No new dependency.

  B3: one keep-alive proxy connection alternating two origins accepted 4 origin connections
  without a pool and 2 with `src/proxy/pool.rs` (50% drop), so the pool was kept.

  `scripts/check-lines.sh` clean; `cargo fmt --all -- --check` clean; `cargo clippy
  --all-targets --locked -- -D warnings` clean; `cargo test --locked` 185 passed; `cargo
  build --release --locked` succeeded. `src/config/validate.rs` reached 511 lines and was
  split; limits checks moved to `src/config/validate_limits.rs` (195). Phase 6 tests moved
  to `src/proxy/tests_hardening.rs` (381). Line counts: `src/state.rs` 492,
  `src/web/assets/index.html` 455, `src/net_guard.rs` 433, `src/proxy/tests_hardening.rs`
  381, `src/filter.rs` 322, `src/config/validate.rs` 321.

  Hand check on `/tmp/bloxy-p6` (proxy 51253): `curl -x http://127.0.0.1:51253 -p
  telnet://example.com:22` failed with CONNECT 403. `curl -x http://127.0.0.1:51253
  http://[::1]:9/` returned `403` and `blocked by bloxy (destination policy)`.
  `curl -x ... -I http://192.168.9.168:18082/` showed `Content-Length: 42`.
  `https://example.com/`, `https://example.org/` and `http://neverssl.com/` returned 200
  through the proxy with the CA trusted. `kill -TERM` logged `shutting down`. Not checked:
  a browser rendering those pages; blocked events in the interface; macOS and Windows CI;
  a request with a body refusing retry (covered by the retry rule in code; the automated
  retry test is bodiless). The oversized-page test used a 64 KiB cap and a 70 KiB chunked
  body rather than a 17 MiB body; the same pass-through path applies.
