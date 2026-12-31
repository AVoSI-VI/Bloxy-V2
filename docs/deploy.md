# Deployment

One binary, a data directory, loopback listen addresses by default.

## Data directory

Default `data`, or `--data-dir`. Created on first run.

| path | contents |
| --- | --- |
| `config.json` | `Config`, pretty JSON; a leading UTF-8 BOM is tolerated; unknown keys rejected |
| `admin-auth.json` | `{password_hash, api_token_hash}`; created with the process umask today |
| `ca/bloxy-ca.crt`, `ca/bloxy-ca.key` | PEM certificate and PKCS#8 key; if either file is missing a new CA is generated |
| `cache/<fnv1a64(url) as 16 hex>.txt` | cached list text; file mtime is the "updated" time |

## `config.json` keys

| key | default | notes |
| --- | --- | --- |
| `proxy.enabled` | `true` | |
| `proxy.listen` | `127.0.0.1:8080` | restart to apply |
| `proxy.mitm_enabled` | `true` | intercept HTTPS |
| `proxy.mitm_bypass` | `[]` | hosts never intercepted, subdomains included |
| `dns.enabled` | `true` | |
| `dns.listen` | `127.0.0.1:5353` | UDP and TCP; restart to apply |
| `dns.upstreams` | `1.1.1.1:53`, `9.9.9.9:53` | tried in order |
| `dns.upstream_timeout_ms` | `3000` | wait per upstream |
| `dns.block_response` | `null-address` | `nx-domain`, `null-address`, or `refused` |
| `dns.block_ttl` | `60` | TTL on blackhole answers |
| `dns.blocklists` | StevenBlack unified hosts | `{name, url, enabled}` |
| `dns.blocked_domains` | `[]` | each name also blocks subdomains |
| `dns.allowed_domains` | `[]` | overrides blocklists and blocked domains |
| `filtering.enabled` | `true` | |
| `filtering.cosmetic_filtering` | `true` | inject hiding CSS into HTML |
| `filtering.lists` | five default lists | `{name, url, enabled}` |
| `filtering.custom_rules` | `[]` | uBlock Origin / Adblock Plus syntax |
| `admin.listen` | `127.0.0.1:8081` | restart to apply |
| `admin.auth_required` | `true` | field-level default so an existing `admin` object does not turn auth off |
| `admin.tls_enabled` | `false` | restart to apply |
| `admin.tls_hostname` | unset | certificate name; unset means the listen IP |

## Build constants

These are compile-time constants today, not `config.json` keys.

| name | value | where |
| --- | --- | --- |
| list fetch concurrency | `6` | `src/lists.rs` |
| list fetch timeout | `60s` | `src/lists.rs` |
| largest list | `64 MiB` | `src/lists.rs` |
| event log length | `2000` | `src/stats.rs` |
| session idle | `24h` | `src/auth/session.rs` |
| max sessions | `64` | `src/auth/session.rs` |
| login failure delay | `500ms` | `src/auth/lockout.rs` |
| lockout failures / window | `5` / `15 min` | `src/auth/lockout.rs` |
| max buffered HTML | `16 MiB` | `src/proxy/rewrite` |
| brotli decode buffer | `32 KiB` | `src/proxy/rewrite` |
| cert cache hosts / TTL | `4096` / `24h` | `src/ca.rs` |
| leaf / CA validity | `365` / `3650` days | `src/ca.rs` |
| leaf backdate | `24h` | `src/ca.rs` |
| minimum password length | `8` | `src/auth/mod.rs` |
| cookie name | `bloxy_session` | `src/auth/session.rs` |
| DNS UDP / TCP buffers | `4096` / `65535` | `src/dns.rs` |
| default event query limit | `200` | `src/web/api.rs` |
| event query cap | `2000` | `src/web/api.rs` |
