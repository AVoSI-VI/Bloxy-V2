# Phase 10: `$redirect` and `$csp`

Worked on 2026-12-31. Section names in bold refer to `refactor.md` or `knowledge.md`.

## Plan

### Phase 10: `$redirect` and `$csp` `[x]`

Files: new `src/filter/request.rs`, `src/filter/network.rs`, `src/filter/check_tests.rs`,
`src/proxy/outbound.rs`, `src/proxy/tests_redirect.rs`; changed `src/filter/mod.rs`,
`src/filter/resources.rs`, `src/filter/resources_tests.rs`, `src/proxy/forward.rs`,
`src/proxy/connect.rs`, `src/proxy/body.rs`, `src/proxy/headers.rs`, `src/proxy/mod.rs`,
`src/proxy/rewrite/mod.rs`, `src/state.rs`, `src/state_status.rs`, `docs/proxy.md`,
`docs/filtering.md`, `README.md`.

Josh chose on 2026-12-31 to widen the file set as needed, to follow the Fetch CORS
rules rather than `*` with credentials, and to keep the existing compatibility shims.

1. `[x]` Confirmed adblock 0.14 redirect and `$csp` results against the fixture library. Written into **Third-party behaviour** in `knowledge.md`. A standalone `redirect-rule` fills `redirect` without blocking; a replacement is served only when `should_block` is true.
2. `[x]` `Decision::Redirect` with rule, replacement name, content type and bytes. Shared `Request::new` retry. `csp_directives` for documents and sub-frames.
3. `[x]` `forward` answers a replacement `200` with `Cache-Control: no-store` and Fetch CORS. `handle_connect` treats a redirect match as `403`.
4. `[x]` `$csp` directives are appended before cosmetic hash amendment.
5. `[x]` Tests for the replacement, CORS, HEAD, missing resource, tunnelled CONNECT, document versus script CSP, exception, and injected-block hashes.
6. `[x]` Documentation, **Interface contract**, **Gaps**, and **Decisions**.
7. `[x]` Hand checks recorded below.
8. `[x]` Line check, fmt, clippy, 263 tests, and release build. macOS and Windows CI were not run on this machine.
9. `[x]` Commit: `proxy: serve $redirect replacements and apply $csp rules`.

## Progress log

- 2026-12-31: Phase 10 step 1. `BlockerResult.redirect` is a `data:{mime};base64,...` URL. `$redirect=noop.js` blocks and fills redirect. A standalone `redirect-rule=noop.js` does not block but still fills redirect. The same redirect-rule plus a block names the block rule. An exception clears redirect. A missing or `permission: 1` resource leaves redirect empty and still blocks. `get_csp_directives` joins two values with a comma in unspecified order; `@@$csp=value` and `@@$csp` return none; a script request returns none.
- 2026-12-31: uBlock Origin 1.78.2 marks `google-ima-dai.js` `requiresTrust` and `click2load.html` with `params`. The Phase 9 cache of the five default lists had neither name.
- 2026-12-31: `||adnxs.com/*/sport1.js$script,redirect=noopjs` was `403` domain blocklist. `curl -x` of `http://twnmm.com/js/x/adobe_audience_manager` with `Sec-Fetch-Dest: script` returned `200` `application/javascript` and `(function() { 'use strict'; })();` for `||twnmm.com/js/*/adobe_audience_manager$script,redirect=noopjs`. Headless Chrome on `http://192.168.9.168:18088/` reported `script-loaded` with `--ignore-certificate-errors`. `curl -I` of `http://goodnewsnetwork.org/` showed the list `$csp` header on the `301`.
- 2026-12-31: Suite 263 tests. Not checked: macOS and Windows CI; a browser that trusts the CA without `--ignore-certificate-errors`.
