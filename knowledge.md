# Bloxy refactor: knowledge

This file holds what you would otherwise rediscover while working `refactor.md`: facts confirmed
about the libraries bloxy is built on (the adblock crate above all), about uBlock Origin's and
AdGuard's code and lists, and about browsers; how to measure and test; and the pitfalls and
quirks met along the way. `refactor.md` says what to build and in what order. This file says
what is known about the ground it is built on.

A section name in bold refers to this file when it is in the table below, and to `refactor.md`
otherwise.

| section | what it holds |
| --- | --- |
| **How to keep this file** | the rules for adding to it and correcting it |
| **Third-party behaviour** | the adblock crate, uBlock Origin, AdGuard's scriptlets, Brave's packager, the other crates and browsers, as read or run, with version and date; and what is assumed and not yet confirmed |
| **Measuring and testing** | how to measure, run one test, read the suite's output, and check by hand |
| **Pitfalls** | what goes wrong, by subject |
| **Hand-check notes** | key sequences, waits, and routes that worked |
| **Tooling on this machine** | quirks of the implementer's own tools; not properties of the project |

Read **Pitfalls** and **Measuring and testing** before your first phase. Read the other
sections when a phase or `refactor.md` points at them.

This file was split out of `refactor.md` on 2026-12-31. **Third-party behaviour** was moved here
word for word from **Implementation notes**. The four sections after it were filled the same
day from the progress logs of Phases 0 to 7 in `history/`, which were not changed. Finding
ids such as `P5`, `S4` and `B5` are defined under **Audit findings and refactor design** in
`refactor.md`.

## How to keep this file

- Add an entry in the phase that learns it, in that phase's commit. The phase's progress log
  in `history/` says what happened on the day. This file says what stays true afterwards.
- Say how an entry is known: read in the source, built, run, or seen in a screenshot. Give the
  date. For third-party code give the version or commit as well.
- When an entry stops being true, correct it or delete it and name the phase that changed it.
  This file is not a record like `history/`; a wrong entry here costs the next reader time.
- An item under "From knowledge of the libraries" in **Third-party behaviour** is an assumption
  until the phase named beside it confirms it. That phase rewrites the item with what it found.
- Decisions, designs, rules, recipes, phase steps, and tunables stay in `refactor.md`.
- Keep the section names. `refactor.md` and the files in `history/` refer to them in bold.

## Third-party behaviour

Seen in this repository's code and comments, not re-tested on 2026-12-30:

- `#[serde(default)]` on a struct fills a missing `bool` with `false`. `admin.auth_required`
  and `ListSource.enabled` therefore carry a field-level `default_true`. New fields that must
  default to something other than the type default need the same.
- `reqwest` is built with `rustls-no-provider`; `main` installs the `ring` provider for the
  whole process. Tests must install it too (`testkit::install_crypto`).
- `hyper-util` needs its `server` and `service` features for `TowerToHyperService`.

Confirmed on 2026-12-30 against adblock 0.14.0 (the version in `Cargo.lock` after Phase 7)
and exercised by tests in that phase:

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
- `Request::new` still exists. A non-empty source URL that cannot be parsed now returns
  `SourceHostnameParseError`; 0.13 treated that as an empty source. Bloxy retries with an
  empty source.
- `css-validation` is on. Procedural selectors leave `hide_selectors` and arrive in
  `procedural_actions`. Six rules of the five default lists were rejected as invalid CSS.
- EasyList contains `@@://192.168.$generichide` and similar local-network exceptions, so
  generic rules do not apply on those addresses.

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
- Confirmed on 2026-12-31 by reading uBlock Origin `master`
  `src/js/static-filtering-parser.js` and `src/js/assets.js`: `!#if` accepts tokens, `!`,
  `&&`, `||` and one wrapping pair of parentheses. An unknown token that does not start with
  `cap_` makes the expression unknown and both branches are kept; an unknown `cap_*` token is
  false. `!#include` is resolved against the parent list URL, may name a subdirectory of the
  root list directory, rejects `..` and absolute URLs, follows nested includes, and fails the
  whole list fetch if any include fails. Includes in a discarded `!#if` slice are not fetched
  by uBO; bloxy still fetches them so the spliced cache stays valid when the token table
  changes.
- The five default filter lists as fetched on 2026-12-31: `filters.txt` has 11 `!#include`
  lines, one of them `filters-mobile.txt` inside `!#if env_mobile`; `privacy.txt` includes
  `resource-abuse.txt`; EasyList and EasyPrivacy have neither `!#if` nor `!#include`. The
  included files had no nested includes. Tokens used: `cap_html_filtering`, `env_safari`,
  `ext_ubol`, `env_mobile`, `env_firefox`, `env_chromium`, `cap_ipaddress`, `ext_devbuild`.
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
- Confirmed on 2026-12-30 against hyper 1.11.1: `header_read_timeout` needs
  `hyper_util::rt::TokioTimer`. A client that sent half a request line was disconnected after
  `limits.admin_header_timeout_secs`. Phase 6 still confirms the same for the proxy listener.
- Confirmed on 2026-12-30 against reqwest 0.13.1: `dns_resolver` is not called for a URL whose
  host is an IP literal. `Response::chunk()` is available without an extra feature (Phases 2 and 5).
- Confirmed on 2026-12-30 on this Linux machine: a TCP socket connected to `127.0.0.1`, `::1`
  and `192.168.9.168` reports the same IP as its local and peer address. CI still runs the
  same test on macOS and Windows.
- tokio's blocking pool grows to 512 threads by default, and axum's `Json` extractor stops at
  2 MiB by default (Phase 3, `S4`).
- Browsers (Phase 7; checked by hand in a browser, since a unit test cannot show it): a CSS
  rule whose selector list holds one unparseable selector is discarded whole; a directive that
  contains a nonce or hash source ignores `'unsafe-inline'`; `'none'` counts only when it is
  the directive's only source; a `<meta http-equiv>` policy does not apply to elements parsed
  before it.
- adblock's newest release still has every call this plan names, with the same meaning
  (Phase 7, step 1, straight after the upgrade).
- Confirmed on 2026-12-31 against adblock 0.14.0 and uBlock Origin 1.78.2 (commit
  `6e0acf8de00de87d8982f14ae58a4fdcab258b19`), built and run: `kind` is `{"mime":
  "application/javascript"}`; `permission` is the integer `0` or `1`; 204 entries (154
  scriptlets, 50 redirects) were accepted and none refused; `application/javascript` on
  `.fn` entries resolved dependencies; `example.com##+js(set-constant, a, true)` yielded
  the function, its dependencies, and `setConstant("a", "true")`. A generic `##+js(...)`
  rule is rejected as `GenericScriptInject`. Node imported uBlock Origin's modules.
  GitHub's `releases/latest` for `gorhill/uBlock` named `1.78.2`.
- Confirmed on 2026-12-31 against adblock 0.14.0 (read): `ParseOptions.permissions` is a
  `PermissionMask`. `PermissionMask::from_bits(1)` is the bit the resource library writes as
  `permission: 1` for `requiresTrust`. A scriptlet lookup appends `.js` when the rule omits
  it, so a fixture alias must be the name without `.js` or the canonical name must end in
  `.js`.
- Confirmed on 2026-12-31 against adblock 0.14.0, built and run with the fixture library:
  `BlockerResult.redirect` is a `data:{mime};base64,...` URL. `||example.com/ads.js$script,redirect=noop.js`
  sets `should_block` true, `redirect` to that data URL, and `filter.raw_line` to the rule.
  A standalone `redirect-rule=noop.js` leaves `should_block` false and `filter` empty, but still
  fills `redirect`. The same `redirect-rule` plus a separate block sets `should_block` true,
  fills `redirect`, and names the block rule, not the redirect-rule. An exception clears
  `redirect` and sets `exception`. A missing resource or a `permission: 1` redirect leaves
  `redirect` empty and still blocks when the rule is `$redirect=`.
- Browsers (Phase 11; by hand): `insertRule` on the sheet of a `<style>` element that a policy
  allowed by hash is itself allowed; a `<script type="application/json">` block is not subject
  to `script-src`.
- Confirmed on 2026-12-31 against adblock 0.14.0, built and run: `get_csp_directives` returns
  one rule's value as-is, joins two values with a comma in unspecified order, returns `None`
  for `@@...$csp=value` and for `@@...$csp`, and returns `None` for a script request.
  Still unconfirmed for Phase 14: that an arbitrary token is accepted as the value; that
  `method=`, `domain=`, `to=` and party options are honoured for such rules.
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

## Measuring and testing

Taken on 2026-12-31 from the progress logs of Phases 0 to 7 in `history/`, which were written
on 2026-12-30 on one Linux machine. "Run" means the log gives the command and its result.
"Read" means it was looked up in the source on 2026-12-31. The commands every phase runs are
under **How to verify each phase** and the seams tests are built on are under **Test seams**.

- No phase from 0 to 7 saw the macOS or Windows jobs of `ci.yml`. Every log lists them as not
  checked, so everything below is known for Linux only.
- `scripts/check-lines.sh` prints nothing and exits 0 when it is clean. A file at 500 lines or
  more gives a `W|path|lines` line; at 1000 an `E|path|lines` line and exit 1 (Phase 0, run).
- The full suite is `cargo test --locked` and needs no network. Tests passed after each phase,
  in the order the phases landed: 74 (baseline and Phase 0), 79 (Phase 4), 109 (Phase 1), 120
  (Phase 2), 139 (Phase 3), 161 (Phase 5), 185 (Phase 6), 215 (Phase 7). No log says how long
  it takes.
- One test by name: `cargo test --locked proxy::target::tests::authority_host_keeps_ipv6_brackets`
  (Phase 6, run). It passed with `Authority::host()` returning `[::1]` and `[2001:db8::1]`;
  `http` is 1.5.0 in `Cargo.lock` (read). That confirms the first item under "From knowledge
  of the libraries" in **Third-party behaviour**, which still stands there as it was written.
- The store contract suite alone: `cargo test --locked store::`, 9 tests in Phase 1 (run).
- Two rules are checked with a search and not by a test: `rg "std::fs" src --glob
  '!src/store/**'` finds nothing (Phase 1, run), and `rg "TcpStream::connect" src` finds
  `src/net_guard.rs` and tests only (Phase 5, run).
- Which rebuild a config change caused is read in the log at `info`: `domain set rebuilt`,
  `filter engine rebuilt` or `bypass set rebuilt` (Phase 2, run; the strings read in
  `src/state.rs`). No line means nothing was rebuilt.
- Time filtering on a release build. Phase 7 timed the whole cosmetic step over 200 generated
  pages of mixed size with the five default lists (run). Debug: median 5.830 ms without
  compression (worst 7.783 ms), 11.462 ms with it (worst 14.529 ms). Release: median 216 µs
  without (worst 274 µs), 726 µs with (worst 2.701 ms). Debug is about 27 times slower. The
  decision not to cache the generic result (`B5`) was taken on the release figures, because
  release is what ships.
- Engine build of the five default lists on a debug build: 1.075 s with adblock 0.13.3,
  1.223 s with 0.14.0 and `css-validation` (Phase 7, run, one run each). After Phase 9 spliced
  the includes, a release rebuild of those five lists took about 0.13 s on the same machine
  (Phase 9, run, one start).
- Connection reuse is measured by counting accepts at a test origin. One keep-alive proxy
  connection alternating between two origins opened 4 origin connections without the idle
  pool and 2 with it (Phase 6, run).
- Config saves with the default lists loaded, 85370 blocked domains (Phase 2, one run each):
  adding a blocked domain through the API returned in 0.030 s, and switching `auth_required`
  off returned in 0.007 s.
- A limit is tested by lowering it, not by sending a large body. The oversized-page test sets
  a 64 KiB cap and sends 70 KiB in chunks where the plan said 17 MiB (Phase 6). The list-size
  test uses a small cap and a local server (Phase 2).

## Pitfalls

Taken on 2026-12-31 from the progress logs of Phases 0 to 7 in `history/`, written on
2026-12-30. The traps `refactor.md` names as invariants the code must keep are under
**Implementation notes** and are not repeated here.

Pitfalls of finishing a phase (Phase 9):

- Asking to implement the next phase of `refactor.md` is a request to make that
  phase's commit. Each phase ends with a `Commit:` step and a one-line message, and
  **Rules for this work** says each phase is one commit. A general "only commit when
  asked" rule does not cancel that step. Treating the phase commit as optional left
  Phase 9 uncommitted after the code was done (Josh, 2026-12-31). Do not invent
  extra commits beyond the phase message.

Pitfalls of tests (Phases 1, 3, 4 and 5):

- `ManualClock` does not move tokio's timers. Tokio's `test-util` feature is not enabled (read
  in `Cargo.toml`), so a `tokio::time` sleep or timeout in a test waits for real. The
  credentials test therefore checks the `401` and that the default delay is 500 ms, and does
  not assert elapsed time (Phase 1). The header-timeout test in `src/web/serve.rs` sets
  `limits.admin_header_timeout_secs` to 1 and waits that second (read).
- A test of the lockout race has to raise `limits.max_password_verifications`. The test uses 8
  where the default is 4. Otherwise the verification semaphore answers `503 auth.busy` to
  some of the parallel logins and the counts of `401` and `429` come out wrong (Phase 3; read
  in `src/web/tests/hardening.rs`).
- Two tests read `docs/api.md` with `include_str!`. Every error code must appear in it
  (`src/error.rs`, Phase 1), and its rows must name the same paths as `ROUTES`
  (`src/web/tests/contract.rs`, Phase 4). A route or an error code added without its row fails
  the suite.
- There are two local HTTP test servers, left separate on purpose in Phase 5. The one in
  `src/web/tests/config.rs` serves a fixed status or a body that hangs. The one in
  `src/proxy/testkit.rs` serves a named origin body.

Pitfalls of redirects and `$csp` (Phase 10):

- A standalone `$redirect-rule` fills `BlockerResult.redirect` without setting
  `should_block`. Serving a replacement whenever `redirect` is present would change
  requests that bloxy currently allows. Serve a replacement only when `should_block`
  is true and the data URL decodes (run, 2026-12-31).
- adblock 0.14 refuses a redirect resource whose `permission` is not default. uBlock
  Origin 1.78.2 marks `google-ima-dai.js` `requiresTrust`. The Phase 9 cache of the
  five default lists had no `google-ima-dai` or `click2load` rule (read, 2026-12-31).
- Two `$csp` values are joined with a comma; the order is not stable (run, 2026-12-31).

Pitfalls of the resource library (Phase 8):

- adblock 0.14 rejects a generic `##+js(...)` rule as `GenericScriptInject`. A scriptlet
  rule needs a host. Seen in a unit test on 2026-12-31.
- `cargo test --locked published_library_loads_when_env_set -- --exact` matches nothing.
  The full name is `filter::resources_tests::published_library_loads_when_env_set`.
- The default library URL returned 404 on 2026-12-31 because the `resources` release had
  not been published. A missing cache builds the engine without scriptlets.
- adblock looks up a scriptlet by appending `.js` when the rule omits it. A fixture alias
  `trusted-bloxy` is not found; the canonical name `bloxy-trusted.js` is (Phase 9, run).

Pitfalls of the line limit (Phases 5, 6 and 7):

- `src/state.rs` is at 492 lines and has been since Phase 5 (read with `wc -l`). Almost
  anything added to it crosses the 500-line warning. Phases 8, 9, 12, 13, 17, 19 and 21 all
  list it as changed.
- What kept files under 500 so far: tests moved to a file of their own
  (`src/net_guard_tests.rs` in Phase 5, `src/proxy/tests_hardening.rs` in Phase 6,
  `src/proxy/tests_cosmetic.rs` in Phase 7), and one topic moved out: `src/config/validate.rs`
  reached 511 in Phase 6 and its limits checks went to `src/config/validate_limits.rs`.

Pitfalls of dependencies (Phase 7):

- An upgrade can take away a feature another crate used to switch on. adblock 0.14 no longer
  enables serde's `rc` feature, and `/api/v1/status` serialises `Arc<Config>`, so `Cargo.toml`
  asks for `rc` itself (built).

Pitfalls of the admin listener (Phase 3):

- The TLS handshake timeout of the admin listener is `limits.admin_header_timeout_secs`. It
  has no key of its own.

Pitfalls of checking by hand (Phases 3, 5, 6 and 7):

- The proxy refuses loopback destinations, so a test origin on `127.0.0.1` or `::1` cannot be
  reached through it: `curl -x` answers `403` and `blocked by bloxy (destination policy)`
  (Phases 5 and 6, run). Serve the test page on the machine's LAN address.
- A default-list `$redirect` target that is also on the domain blocklist never
  reaches the replacement path. Pick a host the domain set does not block, and
  send `Sec-Fetch-Dest: script` or a `.js` path so the request type matches a
  `$script` rule (Phase 10, run).
- EasyList has `@@://192.168.$generichide`, so generic cosmetic rules are not applied on a
  `192.168.` address and a hand check of one looks like a failure. In Phase 7 a page on
  `192.168.9.168:18087` was not rewritten for the custom rule `##.bloxy-test-ad`; the same
  page on `10.1.0.5:18088` was (run). **Gaps** says the same of `127.0.0.1` and `localhost`.
- The lockout hand check locks its own address out. After 20 parallel wrong logins Phase 3
  restarted bloxy before signing in through the browser. Failures are kept in memory only, so
  a restart clears them (run).

## Hand-check notes

Seen on 2026-12-30 in Phases 0 to 7, on Linux, and copied from their progress logs on
2026-12-31. Every result is from one run. The phase in brackets is the commit the result was
seen on; a later phase may have changed it.

Scratch instances:

- `cargo run -- --data-dir /tmp/bloxy-p<phase>`, one directory per phase. Those of Phases 0
  to 5 had DNS on `127.0.0.1:15353` (see **Tooling on this machine**). Where the other
  defaults were not used, the proxy was on 18080 or 51253 and the admin interface on 18081.
- With `--update-lists` the default lists load; Phase 2 then logged `blocked_domains=85370`.
- An upgrade check (Phase 1): build the previous commit, start it with `--update-lists`, copy
  its data directory, start the new binary on the copy. The CA fingerprint in the log was the
  same, the cache file names, sizes and times were unchanged, and no list was downloaded.

Store (Phase 1):

- On a fresh directory after `--set-admin-password`, `stat -c '%a'` printed `600`, `600` and
  `700` for `admin-auth.json`, `ca/bloxy-ca.key` and `ca`.
- With `ca/bloxy-ca.key` deleted, startup failed with `CA is incomplete:
  <dir>/ca/bloxy-ca.key is missing` and left the certificate untouched.
- `"upstream_timeout_ms": 0` in `config.json` failed with `dns.upstream_timeout_ms must be
  between 1 and 60000`.

Admin interface and API, on `127.0.0.1:8081`:

- `GET /api/v1/healthz` gave `{"status":"ok"}`. `GET /api/v1/status` with the cookie gave
  `200`, `GET /api/status` gave `404 route.not_found`, and a `PUT` of a config with an unknown
  key gave `400 input.invalid` (Phase 4).
- Adding a list URL that is already there showed `Save failed: filtering.lists contains the
  same URL more than once` (Phase 2).
- Adding a blocked domain logged only `domain set rebuilt`, and `dig` then returned
  `0.0.0.0`. Switching `auth_required` off logged no rebuild (Phase 2).
- `--set-admin-password` run while the server was up, then a login that gave `204` with no
  restart. A token issued through `POST /api/v1/auth/token` left `password_hash` in
  `admin-auth.json` (Phase 3).
- 20 parallel logins with a wrong password gave five `401` and fifteen `429` (Phase 3).
- `Host: evil.example` on `/api/v1/status` gave `403 host.not_allowed`, and `curl -I` on `/`
  showed the `Content-Security-Policy` and the other security headers (Phase 3).

Proxy:

- `curl -x http://127.0.0.1:8080 http://example.com/` gave `200`, and so did the HTTPS form
  with `--cacert <data-dir>/ca/bloxy-ca.crt` (Phase 0). `https://example.com/`,
  `https://example.org/` and `http://neverssl.com/` gave `200` with the CA trusted (Phase 6).
- Refused with `403` and `blocked by bloxy (destination policy)`: `http://127.0.0.1:8081/`
  and `http://169.254.169.254/` (Phase 5), and `http://[::1]:9/` (Phase 6). With
  `proxy.listen` on `192.168.9.168:18080`, a request through it to that same address and port
  gave `403` (Phase 5).
- An origin on `192.168.9.168:18082` answered `200 lan-ok`, and `403` once
  `proxy.block_private_networks` was set. The Blocked events tab showed `destination policy`
  for those refusals (Phase 5).
- `curl -x http://127.0.0.1:51253 -p telnet://example.com:22` failed with `CONNECT` `403`.
  `curl -x ... -I http://192.168.9.168:18082/` showed the origin's `Content-Length: 42`.
  `kill -TERM` logged `shutting down` (Phase 6).
- Redirects (Phase 10): `||adnxs.com/*/sport1.js$script,redirect=noopjs` was not usable
  for a hand check because `adnxs.com` is on the domain blocklist (`403` domain
  blocklist). `curl -x http://127.0.0.1:18080 -H 'Sec-Fetch-Dest: script'
  http://twnmm.com/js/x/adobe_audience_manager` matched
  `||twnmm.com/js/*/adobe_audience_manager$script,redirect=noopjs` and returned `200`
  `application/javascript` with body `(function() { 'use strict'; })();`. The same
  URL without `Sec-Fetch-Dest` or a `.js` suffix is typed `other` and did not match
  the `$script` rule. Headless Chrome without the CA trusted reported `script-failed`
  after an HTTPS upgrade; with `--ignore-certificate-errors` it reported
  `script-loaded`. `curl -I` of `http://goodnewsnetwork.org/` through the proxy
  showed the list's `$csp` value on the `301`.
- Cosmetic rules (Phase 7): with the custom rule `##.bloxy-test-ad`, a page on
  `10.1.0.5:18088` arrived with `<style id="bloxy-cosmetic">` holding
  `.bloxy-test-ad{display:none !important;}` and the header `Content-Security-Policy:
  style-src 'self' 'sha256-...'`. Headless Chrome through the proxy painted the text `visible`
  and not `SHOULD BE HIDDEN`. `https://www.bbc.com/` and `https://example.com/`
  contained `bloxy-cosmetic`, and BBC asked for with `Accept-Encoding: br` came back with
  `content-encoding: br`.

DNS, on port 15353:

- `dig @127.0.0.1 -p 15353 example.com` returned A records (Phases 0 and 5).
- `dig +tcp @127.0.0.1 -p 15353 DNSKEY org` returned four DNSKEY answers in an 880-byte
  message (Phase 5).

Not checked by hand in any phase so far:

- Anything on macOS or Windows.
- An intercepted HTTPS site rendered in a browser. Phases 5 and 6 list it as not checked and
  Phase 7 does not say it was done.
- The browser console on a site with a strict `Content-Security-Policy`, a count of ad
  placeholders against the commit before, and a site with a `:has-text` rule against the
  commit before (Phase 7). So the log does not confirm the browser items listed for Phase 7
  under "From knowledge of the libraries" in **Third-party behaviour**.
- The admin interface over TLS (Phase 3).
- A minute in a hidden browser tab with the network panel open, and the Generate and Revoke
  token buttons in the browser (Phases 3 and 4).
- That a request with a body is not retried. The rule is in the code; the automated retry
  test sends no body (Phase 6).

## Tooling on this machine

Seen on 2026-12-30 in Phases 0 to 7 and copied from their progress logs on 2026-12-31. These
are properties of the machine the phases were worked on. They may not hold on another one.

- Port 5353 is taken. libvirt's `dnsmasq` holds `0.0.0.0:5353` and `[::]:5353`, so bloxy's
  default `dns.listen` of `127.0.0.1:5353` cannot bind (Phases 0 to 5). The scratch instances
  of those phases used `127.0.0.1:15353`.
- `192.168.9.168` is an address of this machine: a socket connected to it reported the same
  local and peer IP (Phase 5). Test origins and a proxy listener were bound to it on ports
  18080, 18082 and 18087. The Phase 7 page that was rewritten was served on `10.1.0.5:18088`;
  the log does not say what that address is.
- `rustc 1.98.1 (48a229cea 2026-09-01)` and `cargo 1.98.1 (797e8a9bc 2026-08-05)` (Phase 0).
  CI uses `dtolnay/rust-toolchain@stable`, which need not be the same version.
- `curl`, `dig`, `stat`, `rg` and a headless Chrome were used in the hand checks.

## Agent tooling on this machine

Seen on 2026-12-31. These are quirks of the tools the implementing agent ran with, not of the
project. They may not hold on another machine or with another agent.

- The shell sandbox did not start. The first sandboxed command failed with a Landlock and
  Bubblewrap error before it ran, so the build, the suite, and the headless runner were all
  run with the sandbox off.
- The Mistral tool (`mistral_chat`) sends one text prompt and returns text. It cannot read
  the repository, edit a file, or run a command. In Phase 27 `mistral-5-flash` was asked to
  review the plan and the risks; the agent read the code, wrote the change, and ran the
  checks.
- `mistral-5-flash` accepts no temperature but 1. Calls with `temperature` 0, 0.2, and 0.99
  returned HTTP 400; 1 answered, and so did leaving it out. A system message is accepted.
  `mistral-large-latest` and `mistral-small-latest` accepted 0.2. Run with 12 probe calls.
- The limit is the output budget, not the prompt. On `mistral-5-flash` and
  `mistral-large-latest` something uses up `max_tokens` before any visible text on all but a
  trivial prompt. A review prompt of about 100 words returned no text at 1024 and a full
  answer at 8192 (`mistral-5-flash`) and at 16384 (`mistral-large-latest`). A prompt of about
  230 words returned no text at 4096 and a full 1,200-word answer at 32768.
  `mistral-small-latest` answered the 100-word prompt at 1024. Hidden reasoning tokens that
  count against `max_tokens` would explain this. It is not confirmed, because the tool
  discards the usage numbers.
- The tool hides both causes. Its server is `~/.local/share/mistral-mcp/server.mjs`, read on
  2026-12-31. It sends `max_tokens` 4096 when the caller gives none, so a call with "default
  settings" is capped at 4096. When the budget runs out before any text, it reports "returned
  no text" instead of a cut-off answer. It never shows Mistral's error body, so a 400 does
  not say that the temperature was refused. It stops a request after 120 seconds. It has no
  limit on prompt length, and the model list gives `mistral-5-flash` a context of 1,048,576
  tokens.
- So for `mistral-5-flash`: leave `temperature` out, and set `max_tokens` to 8192 for a short
  review and 32768 for a long one. A short prompt can look like the fix, but it works only
  because its answer fits in 4096.
- Its answers are input, not findings. It had not seen the code. 
