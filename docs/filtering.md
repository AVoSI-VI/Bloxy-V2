# Filtering

What bloxy matches, and from which phase each kind of rule works. A row
marked later is loaded today only if the engine already understands it; it
does not yet change a response.

| kind | works from | notes |
| --- | --- | --- |
| Network block and exception rules | already | `FilterEngine::check`; `403` with the matching rule |
| `removeparam` | already | Rewrites the request URL |
| Site cosmetic rules (`example.com##.ad`) | already | Injected as CSS on matching HTML |
| Generic cosmetic rules that do not start with a class or id | already | Returned in `hide_selectors` |
| Generic class and id rules (`##.ad`, `###banner`) | Phase 7 | Matched against names in the served HTML |
| Procedural cosmetic rules (`:has-text` and friends) | Phase 11 | Rejected as CSS from Phase 7 so they cannot void a stylesheet |
| Scriptlets (`##+js`) | Phase 8 | Need the resource library |
| `$redirect` and `$csp` | Phase 10 | |
| HTML filters and `replace=` | Phase 14 | |
| Remaining uBlock Origin rule kinds adblock drops | Phase 15 | |
| AdGuard syntax in filter lists | Phase 16 | |
| Browser-profile rule sets | Phase 17 | |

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
that appear later are not hidden until Phase 11. Scriptlets are not injected
yet.

## Engine

Lists are compiled with adblock 0.14 and its `css-validation` feature.
Invalid selectors are dropped when the list is loaded. A non-empty `Referer`
that cannot be parsed is treated as missing, matching adblock 0.13: the
request is still filtered and judged third-party.
