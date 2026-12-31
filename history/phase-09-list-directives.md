# Phase 9: list directives and trust

Worked on 2026-12-31. Section names in bold refer to `refactor.md` or `knowledge.md`.

## Plan

### Phase 9: list directives and trust `[x]`

Files: new `src/filter/preprocess.rs`, `src/filter/preprocess_tests.rs`,
`src/config/source.rs`, `src/lists_includes.rs`, `src/lists_tests.rs`; changed
`src/filter/mod.rs`, `src/filter/resources.rs`, `src/lists.rs`, `src/state.rs`,
`src/state_tests.rs`, `src/config/mod.rs`, `src/config/limits.rs`,
`src/web/assets/panels.js`, `src/web/assets/index.html`, `src/web/tests/contract.rs`,
`src/web/tests/config.rs`, `src/net_guard_tests.rs`, `src/main.rs`,
`docs/filtering.md`, `docs/deploy.md`, `docs/api.md`, `README.md`.

Josh chose on 2026-12-31 to follow current uBlock Origin where it differs from
the written design, and to widen the file set as needed. Includes are still
fetched when they sit in a currently false `!#if` branch, so a later token-table
change does not need a new download.

1. `[x]` Confirmed uBO `!#if` / `!#include` behaviour, the five default lists, and adblock `ParseOptions.permissions`. Written into **Third-party behaviour** in `knowledge.md`. **List directives and trust** was corrected to match uBO, except for fetching includes in a false branch.
2. `[x]` `src/filter/preprocess.rs`: evaluator from list text to kept text plus unknown tokens.
3. `[x]` Engine build: every filter list and the custom rules pass through the preprocessor; unknown tokens are kept on the engine and logged once per list.
4. `[x]` Includes in filter-list downloads; the cache holds the spliced text. DNS lists and the resource library are not expanded.
5. `[x]` `trusted` on `ListSource`; missing key trusts the three uBO URLs; mapped to `ParseOptions.permissions`; custom rules always trusted; `ListStatus.trusted`.
6. `[x]` Interface: Trusted checkbox on filter list rows only, with a hint.
7. `[x]` Tests for directives, includes, trust, and config defaults.
8. `[x]` Documentation, **Gaps**, and **Configuration**.
9. `[x]` Hand checks recorded below.
10. `[x]` Line check, fmt, clippy, tests, and release build. macOS and Windows CI were not run on this machine.
11. `[x]` Commit: `filter: evaluate list directives, follow includes, and mark trusted lists`.

## Progress log

- 2026-12-31: Phase 9. uBO `master` keeps both `!#if` branches when a token is unknown, follows nested includes, and fails the whole list if an include fails. The five default lists fetched that day: `filters.txt` 11 includes, `privacy.txt` 1, EasyList and EasyPrivacy none. After refresh, `filters.txt` cache was 2,511,322 bytes with no leftover `!#include` lines. Directives removed 1554 lines from uBO filters, 53 from badware, 93 from privacy.
- 2026-12-31: Custom rules `!#if false` / `||hidden-phase9.example^` / `!#endif` plus `||visible-phase9.example^`: `curl -x` to the hidden host was not blocked by the filter list (`502` from a missing origin); the visible host was `403` `blocked by bloxy (filter list)`.
- 2026-12-31: `https://www.youtube.com/` through the proxy with the imported 1.78.2 library: with uBO lists trusted, the rewritten page contained `trustedReplaceXhrResponse`; with those lists untrusted, the scriptlets block remained but that function was absent.
- 2026-12-31: Admin interface on the scratch instance showed a Trusted column on filter lists only. Ticking Trusted on uBO filters saved. DNS blocklists had no Trusted column.
- 2026-12-31: Suite 241 tests. Release rebuild of the five default lists after splicing was about 0.13 s on this machine. Not checked: macOS and Windows CI.
- 2026-12-31: The phase was first left uncommitted because a general "only commit when asked" rule was applied. Josh confirmed that implementing a phase whose last step is a named commit is a request to make that commit.
