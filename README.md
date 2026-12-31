# Bloxy

A filtering proxy in Rust. It does four things:

- **Inspects and filters HTTPS** by terminating TLS with certificates minted by
  a local certificate authority, so requests inside an encrypted connection can
  be matched against filter rules.
- **Blackholes domains over DNS** with its own DNS server, fed by downloaded
  blocklists and by individually blocked domains.
- **Filters web traffic with uBlock Origin filter lists**, including
  network rules, cosmetic (element-hiding) rules, and scriptlets from a
  downloaded resource library. Generic class and id rules apply to names
  present in the served HTML.
- **Ships a small web interface** — for administering all of the above.

## Building and running

```sh
cargo build --release
./target/release/bloxy --update-lists
```

On the first run bloxy creates a `data/` directory holding `config.json`, the
generated CA under `data/ca/`, and a cache of downloaded lists. The admin
password and API token hashes go in `data/admin-auth.json` once you set them
(see [Admin authentication](#admin-authentication)). `--update-lists`
downloads every enabled list; without it, bloxy starts from whatever is already
cached.

The defaults bind everything to loopback:

| Service          | Default address     |
| ---------------- | ------------------- |
| Proxy            | `127.0.0.1:8080`    |
| DNS              | `127.0.0.1:5353`    |
| Admin interface  | `127.0.0.1:8081`    |

Open <http://127.0.0.1:8081> to administer it. The interface asks for the admin
password, which you set once from the command line (see
[Admin authentication](#admin-authentication)). To serve other machines on the
network, change the listen addresses to `0.0.0.0` and turn on TLS for the admin
interface so the password and session cookie do not cross the network in clear.

Options:

```
--data-dir <DIR>        Config, CA, and list cache location (default: data)
--update-lists          Download every enabled list on startup
--log <FILTER>          tracing filter, e.g. "debug" or "bloxy::proxy=trace"
--set-admin-password    Prompt for a new admin password, store it, and exit
--new-api-token         Generate a new API token, print it once, and exit
--import-resources FILE Store a resource library under filtering.resources_url
```

## Admin authentication

The admin interface is locked until an admin password exists. Set one on the
server, then reload the page and sign in:

```sh
./target/release/bloxy --set-admin-password
```

It prompts twice without echo; when stdin is not a terminal it reads one line
instead, so `echo "$PW" | bloxy --set-admin-password` works in scripts. The
minimum is 8 characters. Only an Argon2id hash is stored, in
`data/admin-auth.json`. A password set while bloxy is running takes effect
without a restart. Signing in sets an `HttpOnly`, `SameSite=Strict`
session cookie. Sessions live in memory, expire after 24 hours idle, and do not
survive a restart. Five failed attempts from one address within 15 minutes lock
that address out until the window passes. The **Admin** tab has Sign out and a
change-password form; changing the password signs every other session out.

Scripts use a bearer token instead of a password. Generate one from the
**Admin** tab or from the command line:

```sh
./target/release/bloxy --new-api-token
```

The token is printed once and only its SHA-256 is kept, so copy it then. There
is one token at a time; generating a new one replaces the old one, and the Admin
tab can revoke it. The token works on every `/api/v1/` route except credential
management and logout, which need a browser session:

```sh
curl -H "Authorization: Bearer bloxy_..." http://127.0.0.1:8081/api/v1/status
```

## Upgrade from 0.5.0

The admin JSON API moved from `/api/*` to `/api/v1/*`. The old paths answer
`404`. Errors are now `{"error": {"code", "message"}}` instead of
`{"error": "<message>"}`. Scripts and bookmarks that called the old paths
must be updated. The data directory layout is unchanged.

Two settings on the **Admin** tab control the listener itself, and are also in
`config.json` under `admin`:

- `auth_required` (default `true`). Off, every request passes without
  credentials and the interface shows a warning banner. Leave it on unless the
  listener is on loopback and nobody else can reach the machine; bloxy logs a
  warning at startup when it is off on a non-loopback address.
- `tls_enabled` (default `false`) and `tls_hostname`. On, the admin listener
  serves HTTPS with a certificate minted by bloxy's own CA for `tls_hostname`,
  or for the listen IP when that is blank. The browser has to trust the CA
  (see [Trusting the CA](#trusting-the-ca)); `curl` needs
  `--cacert data/ca/bloxy-ca.crt`. The session cookie gains `Secure`. Changing
  either setting needs a restart.
- `allowed_hosts` (default `[]`). Extra names accepted in the `Host` header
  on `/api/*`. IP addresses and `localhost` are always accepted. A request
  whose `Host` is anything else is refused, which stops a web page from
  reaching the API by rebinding its own name to this machine.

## Trusting the CA

HTTPS interception only works once clients trust bloxy's CA. Download it from
the **Proxy & CA** tab, or straight from `http://127.0.0.1:8081/ca.crt`, then
compare the SHA-256 shown in the interface against the certificate you
installed before trusting it.

- **Windows**: `certutil -addstore -f Root bloxy-ca.crt` (as administrator).
- **macOS**: add to the System keychain and set it to *Always Trust*.
- **Linux**: copy to `/usr/local/share/ca-certificates/` and run
  `update-ca-certificates`.
- **Firefox** keeps its own store: Settings → Privacy & Security →
  Certificates → View Certificates → Authorities → Import.
- **Android/iOS** require installing it as a user CA, and recent Android
  versions no longer let apps trust user CAs by default.

The CA private key sits in `data/ca/bloxy-ca.key`. Anyone holding it can
impersonate any site to a machine that trusts the CA, so treat it as a secret
and generate a separate CA per deployment.

## Pointing clients at it

Set the proxy to `http://<host>:8080` for HTTP and HTTPS, and DNS to
`<host>:5353`. Using port 53 instead needs elevated privileges and a free port —
on desktop machines something is usually already bound to it.

The two halves work independently. DNS blocking alone stops connections from
being made at all, and is what protects devices that cannot use a proxy. Proxy
filtering alone gives per-URL and per-element precision. Running both means a
blocked domain is refused at whichever layer the client reaches first.

The proxy will not open a connection to loopback, link-local addresses such as
`169.254.169.254`, or bloxy's own listeners. Private LAN hosts stay reachable
unless **Block private networks** is ticked on the Proxy tab. A list URL that
points at loopback is refused the same way.

## How filtering works

**DNS.** Each query is checked against the merged blocklists. Blocking a domain
also blocks its subdomains; the allowlist overrides both blocklists and
individual blocks, and is checked at each level, so allowing
`cdn.example.com` leaves `example.com` blocked. Blocked names are answered
locally as `0.0.0.0` / `::`, NXDOMAIN, or REFUSED. Everything else is relayed
verbatim to an upstream resolver, which preserves record types and EDNS options
bloxy does not need to understand.

**Proxy.** Plain HTTP arrives as absolute-form requests. HTTPS arrives as
`CONNECT`, and only to ports in `proxy.allowed_connect_ports` (default 443).
When interception is on and the host is not bypassed, bloxy answers
the tunnel itself with a minted certificate, then filters the requests inside.
When interception is off, or the host is on the bypass list, bloxy dials the
origin first and answers the tunnel only after that connection exists; the
bytes are then relayed without inspection. A tunnelled `CONNECT` is also
checked against the filter lists. Use the bypass list for apps that
pin certificates. Upstream certificates are always verified against the
webpki root store, so interception does not weaken the connection to the
origin. WebSocket upgrades are relayed through the tunnel. The outbound
`Host` is written from the request target.

Requests are matched against the filter lists using the resource type from
`Sec-Fetch-Dest`, falling back to `Accept` and the URL's file extension.
Blocked requests still get a `403`, except when a `$redirect` rule has a
replacement available in the resource library: that request gets a `200` with
the library replacement. Matching `$csp` rules add a
`Content-Security-Policy` header on document responses. The admin interface
records what was blocked and which rule did it.

**Cosmetic filters.** With interception on, HTML `GET` responses with status
`200` are buffered and decompressed. Class and id names in that HTML are
matched against generic hiding rules, and a `<style>` block of the matching
selectors is spliced in right after `<head>`. gzip, deflate, brotli, and zstd
are all understood. Document requests advertise exactly that set, so an origin
cannot pick a coding that would push the page through unfiltered. Matching
scriptlets from the resource library are injected in the same snippet.
A rewritten page is compressed again with Brotli or gzip when the browser
accepts it. If nothing needs hiding or injecting, the original bytes and
headers are sent.

**Scriptlets.** From Phase 8, `filtering.resources_url` defaults to this
project's published library. That file is uBlock Origin's code and runs in
intercepted pages that a list targets. Clear the URL, or set it to `null`,
to turn scriptlets off. Until the `resources` release is published, build a
library with `tools/resources/build.mjs` and pass it to
`--import-resources`.

Pages above 16 MB on the wire, or whose decoded body exceeds that cap, are
served as they arrived rather than rewritten, which caps what a compression
bomb can cost. `HEAD`, `304` and `206` responses are left untouched.

## Configuration

`data/config.json` is written on first run and is fully editable from the web
interface. Editing it by hand works too, but bloxy only reads it at startup.
Operational limits live under `limits` and take effect after a restart. Bloxy
refuses to start if `config.json` fails validation, or if only one of the two
CA files is present.

On upgrade from a build before list trust existed, a filter list with no
`trusted` key is trusted when its URL is one of the three default uBlock Origin
lists and untrusted otherwise. Set `"trusted": false` on such a list to keep
restricted scriptlets off. Refresh lists once so `!#include` files are spliced
into the cache.

Most changes apply immediately: adding a domain, editing rules, or toggling a
list rebuilds the engines in the background while requests keep being served.
Changing a listen address, or enabling a service that was off, needs a restart —
the interface says so when you save.

## Limitations

- The admin interface has one admin identity: no users, roles, or external
  sign-in. Sessions are in memory, so a restart signs everyone out.
- The proxy speaks HTTP/1.1 only, and negotiates it via ALPN with both the
  client and the origin. HTTP/2 and HTTP/3 are not intercepted.
- QUIC is not handled at all, because a proxy is a TCP construct and HTTP/3 runs
  over UDP. Responses have their `Alt-Svc` header stripped so origins cannot
  steer clients onto an HTTP/3 endpoint, but a client can still discover one
  from a DNS `HTTPS`/`SVCB` record, which bloxy forwards untouched. Block
  UDP/443 if you need interception to be complete.
- Upstream DNS is plain UDP and TCP. A query that arrives over TCP is forwarded
  over TCP so a large answer is not truncated. There is no DNS-over-TLS or
  DNS-over-HTTPS.
- The proxy and the list downloader refuse loopback destinations. Reaching a
  service on `127.0.0.1` through the proxy, including the admin interface, is
  no longer possible.
- Responses using a content coding other than gzip, deflate, brotli, or zstd —
  or stacking several of them — pass through without cosmetic filtering.
- Generic cosmetic rules apply only to class and id names present in the
  HTML bloxy served. Names that appear after the page loads are not hidden
  yet.
- Procedural cosmetic filters (`:has-text()` and friends) are not applied.
- Scriptlets need a cached resource library. The default download URL works
  only after the `resources` release is published. A generic `##+js(...)`
  rule is rejected by adblock; a scriptlet rule needs a host.
- Restricted `trusted-` scriptlets run only for a trusted list or the custom
  rules. The three default uBlock Origin lists are trusted; uncheck Trusted on
  a list to turn those scriptlets off for it.
- An existing cache from before Phase 9 does not yet contain spliced
  `!#include` files. Refresh the lists once after upgrading.
- Clients that pin certificates will fail while intercepted. Add them to the
  bypass list.

## Layout

```
src/
  main.rs       startup, CLI, service supervision
  clock.rs      injectable clock
  config/       configuration schema, limits, validation
  store/        Store trait, disk and in-memory backends
  state.rs      shared state; hot-swaps the engines on reload
  ca.rs         CA generation and per-host certificate minting
  dns/          DNS listeners, blackhole responses, upstream forwarding
  net_guard.rs  outbound destination policy
  domains.rs    domain matching and hosts-file parsing
  filter/       uBlock Origin filter matching and !#if preprocessing
  lists.rs      list downloads, caching, and !#include splicing
tools/
  resources/    Node builder for the uBlock Origin resource library
  auth/
    mod.rs      credentials file, password and token hashing, AuthState
    cli.rs      --set-admin-password and --new-api-token
    session.rs  in-memory session store, cookie parse and build
    lockout.rs  per-IP login failure tracker
  proxy/
    mod.rs      listener and session dispatch
    connect.rs  CONNECT handling and tunnels
    forward.rs  request filtering and origin forwarding
    target.rs   request target and host forms
    headers.rs  hop-by-hop header hygiene
    body.rs     proxy response bodies
    upstream.rs origin connections and reuse
    rewrite/    cosmetic filter injection
  web/
    mod.rs      router assembly
    assets.rs   static files
    api.rs      admin JSON API
    auth_api.rs /api/v1/auth/* handlers
    extract.rs  JSON extractor
    guard.rs    require_auth middleware
    serve.rs    accept loop, optional TLS
    assets/     index.html, style.css, app.js, panels.js, auth.js
```

Run the tests with `cargo test`.

The refactor plan lives in [refactor.md](refactor.md).
