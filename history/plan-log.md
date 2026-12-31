# Plan log

Progress log entries that belong to no single phase. New entries of this kind are added at the
bottom.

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
- 2026-12-31: Plan split. Nothing built or run, and no code changed. Josh asked for
  `refactor.md` to follow the current `EXTMPLT.md`, which keeps facts, quirks and pitfalls in
  `knowledge.md` beside the plan, and for that file to be filled from what `refactor.md` held.
  Read `EXTMPLT.md`, `refactor.md`, this file, `scripts/check-lines.sh`, and the files of
  Phases 0, 5, 6 and 7 in `history/`. Created `knowledge.md` from the template and moved
  **Third-party behaviour** out of **Implementation notes** into it, as a section of its own.
  Checked with a script against `HEAD`: its 166 lines are in `knowledge.md` unchanged and in
  order, and the only other lines that left `refactor.md` are the 32 that were reworded, its
  heading among them. Stayed in `refactor.md`, because phases are written against them: the
  other subsections of **Implementation notes**, with **Test seams** and **Configuration**;
  the findings tables; and **Gaps**. Changed in `refactor.md`: a paragraph on `knowledge.md`
  in the preamble; a rule that facts, quirks and pitfalls go there; a **Decisions** row
  (`request 2026-12-31`); a row in the repository layout; a pointer paragraph under
  **Implementation notes**, whose heading lost "(things you would otherwise rediscover)"; the
  `unverified` row of **Gaps**; the first step of Phases 9, 10, 14 and 18, which now name the
  file; the close-out step of Phases 8 to 21; the example phase and the archive line; and the
  definition of done. Files in `history/` were not edited; where they name **Third-party
  behaviour**, the pointer paragraph says where it is. `refactor.md` held nothing for
  **Measuring and testing**, **Pitfalls**, **Hand-check notes** and **Tooling on this
  machine** outside the invariants that stay in it. Josh was asked and chose to have them
  filled from the progress logs of Phases 0 to 7, so those four sections hold what the logs
  say that still applies, each entry with its phase. Read in the source to check them:
  `Cargo.toml` (no tokio `test-util`; serde `rc`), `Cargo.lock` (`http` 1.5.0), the log
  strings in `src/state.rs`, the two `include_str!` tests, `src/web/tests/hardening.rs`, and
  `wc -l` of the files named. `scripts/check-lines.sh` ran clean. Not done: two items under
  "From knowledge of the libraries" in **Third-party behaviour** (`Authority::host()`, and
  adblock's calls after the upgrade) were confirmed in Phases 6 and 7 and still stand in that
  list as written, because the section was moved unchanged; **Measuring and testing** says so
  for the first. `scripts/check-lines.sh` was not changed: it scans no file in the repository
  root, so `knowledge.md` is not counted, but its skip list does not name the file.
  `README.md` does not mention `knowledge.md`.
