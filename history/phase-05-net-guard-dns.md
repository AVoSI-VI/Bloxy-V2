# Phase 5: destination policy and DNS

Worked on 2026-12-30. Section names in bold refer to `refactor.md`.

## Plan

### Phase 5: destination policy and DNS `[x]`

Files: new `src/net_guard.rs`, `src/net_guard_tests.rs`, `src/proxy/testkit.rs`,
`src/proxy/tests.rs`, `src/dns/mod.rs`, `src/dns/handle.rs`, `src/dns/forward.rs`,
`src/dns/tests.rs`; changed `src/main.rs`, `src/proxy/upstream.rs`, `src/proxy/connect.rs`,
`src/proxy/forward.rs`, `src/proxy/headers.rs`, `src/proxy/mod.rs`, `src/lists.rs`,
`src/state.rs`, `src/stats.rs`, `src/config/mod.rs`, `src/config/limits.rs`,
`src/config/validate.rs`, `src/web/assets/index.html`, `src/web/tests/config.rs`,
`docs/proxy.md`, `docs/dns.md`, `docs/deploy.md`, `README.md`; removed `src/dns.rs`.

Reuse: `Upstream::connect` and `tunnel` as the only two dial sites; `lists::client` as the only
reqwest client; `blocked_response` as the base of `response_skeleton`; `forward_once` for the
UDP path; `proxy::body::simple` for refusals; `Stats::record_blocked` for refused
destinations. New config keys are the Phase 5 rows of **Configuration**. No new dependency.

Widened, by Josh's answers on 2026-12-30: opaque `CONNECT` dials before answering; DNS TCP
goes through `net_guard` with loopback upstreams still allowed. Also touched `src/main.rs`,
`src/stats.rs`, `src/web/tests/config.rs` and `src/proxy/tests.rs` so existing tests and live
config keep working.

1. `[x]` Confirm the assumptions this phase rests on with tests written first: a socket connected to this machine's own address reports equal local and peer IPs; reqwest does not call `dns_resolver` for an IP-literal URL. Record the results in **Progress log**; if either is false, stop and ask Josh.
2. `[x]` `src/net_guard.rs` (`S1`): `classify`, `NetPolicy`, and `connect` as designed, with `limits.connect_timeout_secs`. `Upstream::connect` and `tunnel` call it; a refusal is `403` with a blocked event whose reason is `destination policy`. `rg "TcpStream::connect" src` then finds only `net_guard.rs` and tests.
3. `[x]` Loop guard (`S1`): forwarded requests carry the `Via` token; a request that arrives with it is `508`.
4. `[x]` List downloads (`S1`): `lists::client` gets the resolver that applies `classify` and a redirect policy (HTTP and HTTPS only, IP-literal hosts classified, at most 5 hops).
5. `[x]` `proxy.block_private_networks` in the config, the Proxy tab and `docs/deploy.md`.
6. `[x]` Split `src/dns.rs` into `src/dns/` by moving code: listeners in `mod.rs`, `handle_query`, `blocked_response` and `servfail` in `handle.rs`, `forward` and `forward_once` in `forward.rs`.
7. `[x]` `S6` (DNS), `D5`: drop messages with the response bit; NOTIMP for other opcodes; FORMERR unless there is exactly one question; `response_skeleton(&request, code)` used by the blocked answer, SERVFAIL, NOTIMP and FORMERR, so SERVFAIL echoes EDNS and no longer re-parses the query.
8. `[x]` `P9`: `forward` takes the client's transport; TCP queries go to each upstream over TCP with the two-byte length prefix and the same timeout.
9. `[x]` `B2` (DNS part), `S6`: the UDP receive buffer is sized from the query's EDNS payload size (512 without EDNS); the TCP handler allocates each frame by its length prefix; a semaphore of `limits.dns_max_inflight` covers UDP work (a query that finds it full is dropped and counted); TCP connections are capped and closed after `limits.dns_tcp_idle_secs` without a complete frame.
10. `[x]` Tests: a table for `classify` including mapped and unique-local IPv6; `connect` refuses loopback, `169.254.169.254`, and a name the test resolver points at `127.0.0.1`, and reaches a private address unless the flag is set; the self-connection refusal; `508` on a looped request; a list redirect to loopback fails; each DNS policy row; SERVFAIL carries the OPT record; a TCP client gets a 3000-byte answer from a fake TCP upstream; a truncated UDP answer is relayed; the in-flight cap. Proxy tests use `src/proxy/testkit.rs` (a local origin server and a policy that allows loopback).
11. `[x]` Documentation: `docs/proxy.md`, `docs/dns.md`, `docs/deploy.md`; the README's "Pointing clients at it" and "Limitations" (upstream DNS now also uses TCP); update **Gaps** here.
12. `[x]` Check by hand: `curl -x http://127.0.0.1:8080 http://127.0.0.1:8081/` gives `403`; the same for `http://169.254.169.254/` and, with `proxy.listen` on a LAN address, for that address and port; a host on the LAN is reachable, and is refused after ticking the new box; `dig +tcp @127.0.0.1 -p 5353 DNSKEY org` returns a full answer; `dig @127.0.0.1 -p 5353 example.com` still works; a blocked event with reason `destination policy` appears in the interface.
13. `[x]` Run every applicable check in **How to verify each phase**; update **Status** and **Line budget**; move this phase section (with `[x]`) and its **Progress log** entries into `history/phase-05-net-guard-dns.md` and add one row to the table under **Phases**.
14. `[x]` Commit: `net: outbound destination policy; dns: strict messages and TCP upstream`.

## Progress log

- 2026-12-30: Phase 5 assumption tests. A TCP socket connected to `127.0.0.1`, `[::1]` and
  `192.168.9.168` reported equal local and peer IPs. reqwest 0.13.1 did not call
  `dns_resolver` for `http://127.0.0.1:<port>/`. Both assumptions held.

- 2026-12-30: Phase 5. Added `src/net_guard.rs`, split DNS, refused loopback and metadata
  destinations, added the `Via` loop guard, and forwarded TCP DNS over TCP. Opaque `CONNECT`
  now dials before answering. DNS upstreams may still be loopback. Widened the file list as
  recorded above. No new dependency.

  `scripts/check-lines.sh` clean; `cargo fmt --all -- --check` clean; `cargo clippy
  --all-targets --locked -- -D warnings` clean; `cargo test --locked` 161 passed; `cargo
  build --release --locked` succeeded. `rg "TcpStream::connect" src` found `net_guard.rs` and
  tests only. Line counts: `src/state.rs` 492, `src/web/assets/index.html` 439,
  `src/config/validate.rs` 434, `src/net_guard.rs` 430. Tests for `net_guard` moved to
  `src/net_guard_tests.rs` so the implementation stays under 500 lines. Local HTTP test
  servers in `src/web/tests/config.rs` and `src/proxy/testkit.rs` stayed separate: one serves
  a fixed status or a hanging body, the other serves a named origin body.

  Hand check on `/tmp/bloxy-p5`: DNS port 5353 was already bound (`0.0.0.0:5353` and
  `[::]:5353`), so the scratch instance used `127.0.0.1:15353`. `curl -x
  http://127.0.0.1:8080 http://127.0.0.1:8081/` returned `403` and `blocked by bloxy
  (destination policy)`. The same for `http://169.254.169.254/`. `dig @127.0.0.1 -p 15353
  example.com` returned A records. `dig +tcp @127.0.0.1 -p 15353 DNSKEY org` returned four
  DNSKEY answers, 880-byte message. With `proxy.listen` on `192.168.9.168:18080`, `curl -x
  http://192.168.9.168:18080 http://192.168.9.168:18080/` returned `403`. A LAN origin on
  `192.168.9.168:18082` returned `200 lan-ok`, then `403` after `proxy.block_private_networks`
  was set. The Blocked events tab showed `destination policy` for those refusals. The Proxy
  tab showed the new **Block private networks** box, checked after the save. Not checked:
  macOS and Windows CI; a browser through an intercepted HTTPS site.
