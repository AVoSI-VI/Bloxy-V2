# Deployment

One binary, a data directory, loopback listen addresses by default.

## Data directory

Default `data`, or `--data-dir`. Created on first run.

| path | contents | mode on Unix |
| --- | --- | --- |
| `config.json` | `Config`, pretty JSON; a leading UTF-8 BOM is tolerated; unknown keys rejected | process umask |
| `admin-auth.json` | `{password_hash, api_token_hash}` | `0600` from creation; existing files are tightened at startup |
| `ca/bloxy-ca.crt`, `ca/bloxy-ca.key` | PEM certificate and PKCS#8 key | directory `0700`, key `0600`; one file without the other is an error and bloxy does not generate a replacement CA |
| `cache/<fnv1a64(url) as 16 hex>.txt` | cached list text or resource library JSON; file mtime is the "updated" time | process umask |

On Windows the mode bits above have no effect. Restricting the data directory
to the current user is Phase 21 (`icacls`). Until then, keep the directory
readable only by the account that runs bloxy.

A `config.json` written by this version includes a `limits` object,
`proxy.block_private_networks` and `proxy.allowed_connect_ports`. An older
binary rejects unknown keys, so a downgrade needs those keys removed.

## `config.json` keys

| key | default | notes |
| --- | --- | --- |
| `proxy.enabled` | `true` | |
| `proxy.listen` | `127.0.0.1:8080` | restart to apply |
| `proxy.mitm_enabled` | `true` | intercept HTTPS |
| `proxy.mitm_bypass` | `[]` | hosts never intercepted, subdomains included; a leading dot is ignored |
| `proxy.block_private_networks` | `false` | also refuse private LAN destinations; loopback, link-local and bloxy's own listeners are always refused |
| `proxy.allowed_connect_ports` | `[443]` | ports `CONNECT` may name; each port 1–65535; interception applies to every allowed port |
| `dns.enabled` | `true` | |
| `dns.listen` | `127.0.0.1:5353` | UDP and TCP; restart to apply |
| `dns.upstreams` | `1.1.1.1:53`, `9.9.9.9:53` | tried in order; must not equal `dns.listen`, use port 0, or be unspecified |
| `dns.upstream_timeout_ms` | `3000` | wait per upstream; 1 to 60000 |
| `dns.block_response` | `null-address` | `nx-domain`, `null-address`, or `refused` |
| `dns.block_ttl` | `60` | TTL on blackhole answers |
| `dns.blocklists` | StevenBlack unified hosts | `{name, url, enabled}`; URL must be http or https |
| `dns.blocked_domains` | `[]` | each name also blocks subdomains; saving only this list rebuilds the domain set |
| `dns.allowed_domains` | `[]` | overrides blocklists and blocked domains |
| `filtering.enabled` | `true` | |
| `filtering.cosmetic_filtering` | `true` | inject hiding CSS into HTML |
| `filtering.lists` | five default lists | `{name, url, enabled, trusted}`; a missing `trusted` is true for the three uBlock Origin list URLs and false otherwise |
| `filtering.custom_rules` | `[]` | uBlock Origin / Adblock Plus syntax |
| `filtering.resources_url` | project `resources.json` URL | resource library; `null` turns scriptlets off; field-level default so an existing `filtering` object still gets the project URL |
| `admin.listen` | `127.0.0.1:8081` | restart to apply |
| `admin.auth_required` | `true` | field-level default so an existing `admin` object does not turn auth off |
| `admin.tls_enabled` | `false` | restart to apply |
| `admin.tls_hostname` | unset | certificate name; unset means the listen IP |
| `admin.allowed_hosts` | `[]` | extra names accepted in `Host` on `/api/*`; each entry must normalise as a host name |

Startup refuses a config that fails validation, except invalid domain and
bypass entries, which are logged and ignored. The API rejects those entries.
A save that changes only blocked or allowed domains rebuilds the domain set
and leaves the filter engine alone. Changing `admin.auth_required` rebuilds
nothing.

## Limits

Read at startup from `config.json`. The web interface round-trips them
untouched. Missing keys keep the defaults.

| key | default | bounds | meaning |
| --- | --- | --- | --- |
| `limits.list_fetch_concurrency` | `6` | 1–32 | parallel list downloads |
| `limits.list_fetch_timeout_secs` | `60` | 1–600 | whole-download timeout |
| `limits.list_max_bytes` | `67108864` | 1024–536870912 | largest list, counted while the decompressed body is read |
| `limits.max_events` | `2000` | 1–100000 | event log length |
| `limits.session_idle_secs` | `86400` | 60–2592000 | session expiry |
| `limits.max_sessions` | `64` | 1–1024 | session count |
| `limits.login_failure_delay_ms` | `500` | 0–10000 | wait before a `401 auth.invalid` |
| `limits.lockout_failures` | `5` | 1–100 | lockout threshold |
| `limits.lockout_window_secs` | `900` | 1–86400 | lockout window |
| `limits.lockout_max_tracked` | `4096` | 1–100000 | client keys the lockout remembers |
| `limits.max_password_verifications` | `4` | 1–32 | Argon2 checks running at once |
| `limits.admin_max_connections` | `64` | 1–4096 | admin listener connection ceiling |
| `limits.admin_header_timeout_secs` | `10` | 1–120 | admin request-head and TLS handshake timeout |
| `limits.max_buffered_body_bytes` | `16777216` | 65536–268435456 | largest response body the rewriter buffers |
| `limits.cert_cache_hosts` | `4096` | 1–100000 | minted-certificate cache |
| `limits.cert_cache_ttl_secs` | `86400` | 60–604800 | minted-certificate cache lifetime |
| `limits.connect_timeout_secs` | `10` | 1–120 | outbound TCP connect |
| `limits.dns_max_inflight` | `1024` | 1–65536 | DNS queries being answered at once |
| `limits.dns_tcp_max_connections` | `256` | 1–4096 | DNS TCP client ceiling |
| `limits.dns_tcp_idle_secs` | `10` | 1–300 | DNS TCP idle timeout without a complete frame |
| `limits.proxy_max_connections` | `1024` | 1–65536 | client connections to the proxy |
| `limits.proxy_header_timeout_secs` | `30` | 1–120 | proxy request-head timeout |
| `limits.proxy_handshake_timeout_secs` | `10` | 1–120 | client TLS handshake and origin TLS handshake |
| `limits.proxy_response_timeout_secs` | `120` | 1–600 | wait for an origin's response head |
| `limits.proxy_tunnel_idle_secs` | `1800` | 1–86400 | idle tunnel or upgraded stream |
| `limits.max_concurrent_rewrites` | `8` | 1–64 | pages buffered for injection at once |
| `limits.upstream_idle_secs` | `30` | 1–300 | shared idle origin connection lifetime |
| `limits.upstream_idle_per_origin` | `6` | 1–64 | idle connections kept per origin |
| `limits.upstream_idle_total` | `256` | 1–4096 | idle connections kept in total |

## Build constants

These are compile-time constants, not `config.json` keys.

| name | value | where |
| --- | --- | --- |
| brotli decode buffer | `32 KiB` | `src/config/limits.rs` |
| leaf / CA validity | `365` / `3650` days | `src/config/limits.rs` |
| leaf backdate | `24h` | `src/config/limits.rs` |
| minimum password length | `8` | `src/config/limits.rs` |
| maximum password length | `1024` bytes | `src/config/limits.rs` |
| cookie name | `bloxy_session` | `src/config/limits.rs` |
| DNS UDP buffer | `4096` | `src/config/limits.rs` |
| default event query limit | `200` | `src/config/limits.rs` |
| event target / reason max | `512` / `256` | `src/config/limits.rs` |
| API body limit | `2 MiB` | `src/config/limits.rs` |
| auth body limit | `16 KiB` | `src/config/limits.rs` |
| password permit wait | `250` ms | `src/config/limits.rs` |
| rewrite blocking threshold | `64 KiB` | `src/config/limits.rs` |
| `MAX_PAGE_NAMES` | `20000` | `src/config/limits.rs` |
| `MAX_NAME_BYTES` | `256` | `src/config/limits.rs` |
| `RECOMPRESS_MIN_BYTES` | `1024` | `src/config/limits.rs` |
| `BROTLI_QUALITY` | `4` | `src/config/limits.rs` |
| `GZIP_LEVEL` | `6` | `src/config/limits.rs` |
| `MIN_RESOURCES` | `50` | `src/config/limits.rs` |
| `MAX_INCLUDES` | `32` | `src/config/limits.rs` |
