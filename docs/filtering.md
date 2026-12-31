# Filtering

What bloxy matches, and from which phase each kind of rule works. A row
marked with a future phase is loaded today only if the engine already
understands it; it does not yet change a response.

| kind | works from | notes |
| --- | --- | --- |
| Network block and exception rules | already | `FilterEngine::check`; `403` with the matching rule |
| `removeparam` | already | Rewrites the request URL |
| Site cosmetic rules (`example.com##.ad`) | already | Injected as CSS on matching HTML |
| Generic cosmetic rules that do not start with a class or id | already | Returned in `hide_selectors` |
| Generic class and id rules (`##.ad`, `###banner`) | Phase 7 | Matched against names in the served HTML |
| Procedural cosmetic rules (`:has-text` and friends) | Phase 11 | Rejected as CSS from Phase 7 so they cannot void a stylesheet |
| Scriptlets (`##+js`) | Phase 8 | Need the resource library; a host is required |
| Restricted `trusted-` scriptlets | Phase 9 | Only from a trusted list or the custom rules |
| `!#if` / `!#include` | Phase 9 | Directives evaluated at engine build; includes spliced at download |
| `$redirect` | Phase 10 | Working: serves a replacement from the resource library |
| `$csp` | Phase 10 | Working: adds a policy header to document and sub_frame responses |
| HTML filters and `replace=` | Phase 14 | |
| Remaining uBlock Origin rule kinds adblock drops | Phase 15 | |
| AdGuard syntax in filter lists | Phase 16 | |
| Browser-profile rule sets | Phase 17 | |

## Redirect replacements and policy rules (Phase 10)

A `$redirect` rule whose named resource is in the loaded library answers `200` with that
resource's content type and bytes instead of the usual `403`. If the resource is missing,
the request remains blocked with `403`. A standalone `redirect-rule=` does not itself
replace a response.

For `document` and `sub_frame` requests, matching `$csp` rules add their directives as an
extra `Content-Security-Policy` response header. The header is added before cosmetic
rewriting amends policies with hashes for bloxy's injected style and script blocks.

## Cosmetic rewriting (Phase 7)

With interception and cosmetic filtering on, every eligible HTML `GET` is
buffered and decoded. Class and id names are collected from the markup, up
to `MAX_PAGE_NAMES` names of at most `MAX_NAME_BYTES` each. Site rules and
matching generic rules are combined, unless the page is `generichide`. Each
selector becomes its own `{display:none !important}` rule. A selector that
contains `<` or `</style` is left out.

If nothing would be injected, the original bytes and headers are sent. If a
style block is injected, each `Content-Security-Policy` header is amended
with the SHA-256 hash of that block's contents when the governing directive
would otherwise block it. A rewritten body of at least
`RECOMPRESS_MIN_BYTES` is sent as Brotli or gzip when the client accepts
that coding.

Generic rules apply only to names present in the HTML bloxy served. Names
that appear later are not hidden until Phase 11.

## Resource library (Phase 8)

Scriptlets and, from Phase 10, `$redirect` replacements come from one JSON
array of adblock `Resource` objects. `tools/resources/build.mjs` builds that
file from a uBlock Origin checkout by importing its scriptlet modules. The
published copy is meant to live at
`https://github.com/AVoSI-VI/Bloxy-V2/releases/download/resources/resources.json`.
uBlock Origin's code is GPLv3: it is not committed here and not embedded in
the binary. The release carries `LICENSE.txt` and `resources.meta.json`
naming the tag and commit.

Build one locally:

```sh
git clone --depth 1 --branch 1.78.2 https://github.com/gorhill/uBlock.git /tmp/uBlock
node tools/resources/build.mjs /tmp/uBlock /tmp/bloxy-resources
bloxy --import-resources /tmp/bloxy-resources/resources.json
```

An installation that wants a fixed library hosts that `resources.json` and
points `filtering.resources_url` at it. Setting the key to `null` turns
scriptlets and redirect replacements off. A missing, short, or unreadable
library is reported on `Status.resource_library` and the engine is built
without resources.

When a library is loaded, a matching `+js(...)` rule injects
`<script id="bloxy-scriptlets">`. The `<` of `<!--`, `<script` and
`</script` is written as `\x3C`. The script hash is added to a page policy
the same way as the style hash. adblock 0.14 rejects a generic `##+js(...)`
rule, so a scriptlet rule needs a host. The five default lists measured on
2026-12-31 held 2732 `+js(...)` rules, and every one named a scriptlet or
alias in the 1.78.2 library.

## List directives and trust (Phase 9)

Filter lists are downloaded, then every allowed `!#include` is fetched and spliced
into the cache. An include must stay on the list's host and in or below the
list's directory. Nested includes are followed, up to `MAX_INCLUDES` (32). A
failed include fails that refresh and keeps the previous cache. DNS blocklists
and the resource library are not expanded.

At engine build, `!#if` / `!#else` / `!#endif` are evaluated. In this phase
`ext_ublock` and `env_chromium` are true and every other known token is false.
An unknown token keeps both branches. Custom rules use the same evaluator.

Each filter list has a `trusted` flag. When the key is absent, the three default
uBlock Origin list URLs are trusted and every other URL is not. Only a trusted
list or the custom rules may run a scriptlet whose library entry has
`permission: 1`.

## Engine

Lists are compiled with adblock 0.14 and its `css-validation` feature.
Invalid selectors are dropped when the list is loaded. A non-empty `Referer`
that cannot be parsed is treated as missing, matching adblock 0.13: the
request is still filtered and judged third-party.
