# Proxy answers

Responses bloxy generates itself. Unless a row says otherwise, bodies are `text/plain`
with a trailing newline. Rows for later phases are omitted.

| status | body | when | test |
| --- | --- | --- | --- |
| 200 | library replacement bytes | a `$redirect` match whose resource is in the library; uses the replacement's content type | yes |
| 400 | `CONNECT requires an authority` | `CONNECT` without an authority | no test |
| 400 | `could not determine the request target` | no request target | no test |
| 400 | `malformed request` | request that cannot be rebuilt | no test |
| 403 | `blocked by bloxy (domain blocklist)` | domain blocklist | yes |
| 403 | `blocked by bloxy (filter list)` | filter list | yes |
| 403 | `blocked by bloxy (destination policy)` | loopback, link-local, unspecified, multicast, broadcast, bloxy's own listeners, or a private address when `proxy.block_private_networks` is on | yes |
| 403 | `blocked by bloxy (CONNECT port)` | `CONNECT` to a port not in `proxy.allowed_connect_ports` | yes |
| 502 | `bloxy could not reach the origin` | origin unreachable | no test |
| 502 | `bloxy could not filter the response` | cosmetic injection failed | no test |
| 502 | `origin switched protocols unexpectedly` | 101 without a client upgrade | no test |
| 502 | `origin did not provide an upgradable stream` | 101 without an origin upgrade | no test |
| 504 | `bloxy timed out waiting for the origin` | connect, TLS handshake, or origin response head timed out | no test |
| 508 | `bloxy refused a request that already passed through this instance` | inbound `Via` already carries this instance's token | yes |

A serviceable `$redirect` replacement is sent with `Cache-Control: no-store`. If the
request has an `Origin` header, the response echoes that value in
`Access-Control-Allow-Origin` and sets `Access-Control-Allow-Credentials: true`; without
`Origin`, it omits the CORS headers. A `HEAD` redirect has an empty body. A tunnelled
`CONNECT` that matches a redirect rule still answers `403`, because the opaque tunnel
cannot be given a replacement.

An opaque `CONNECT` is dialled before the tunnel is answered. A refused
destination is `403`; a connect timeout is `504`; an unreachable origin is
`502`. `CONNECT` is allowed only to ports in `proxy.allowed_connect_ports`
(default `[443]`). A tunnelled `CONNECT` is also checked against the filter
lists as `https://<host>[:port]/`. Intercepted HTTPS still answers `200`
first; the inner request is refused when the origin is dialled. Interception
applies to every allowed `CONNECT` port, not only 443. Hosts on
`proxy.mitm_bypass`, and every host when interception is off, are tunnelled
without inspection.

The proxy refuses loopback, link-local (including `169.254.169.254`), and
connections back to bloxy's own listeners. Private LAN addresses stay
reachable unless `proxy.block_private_networks` is set. Forwarded requests
carry `Via: 1.1 bloxy-<instance>`. The outbound `Host` is always written
from the request target. IPv6 literals are stored without brackets and
bracketed again in URLs and `Host` headers.

Origin responses have hop-by-hop headers and `Alt-Svc` removed. Only a
`200` to a `GET` with no `Content-Range` is rewritten. `HEAD`, `304` and
`206` pass through. Every eligible HTML document is buffered while cosmetic
filtering is on, because generic rules depend on names in the body. A
`<style id="bloxy-cosmetic">` block is spliced in after `<head>` when there
is at least one selector to hide. When a resource library is loaded and a
`+js(...)` rule matches, `<script id="bloxy-scriptlets">` follows the style.
The `<` of `<!--`, `<script` and `</script` in that script is written as
`\x3C`. For `document` and `sub_frame` responses, matching `$csp` rules add an
extra `Content-Security-Policy` header before cosmetic hashes are added. If a
`Content-Security-Policy` would block an injected block, the SHA-256 hash of
that block's contents is added to the governing directive. A rewritten HTML
response loses `Transfer-Encoding`, gains a new `Content-Length`, gets a weak
`ETag`, drops `Accept-Ranges`, and is compressed again with Brotli or gzip when
the client accepts that coding. `Accept-Encoding` is added to `Vary`. If nothing needs injecting,
the original bytes and headers are sent. A chunked HTML body over the
buffer cap is sent as it arrived. When bloxy asked the origin for encodings
the client did not accept and then did not rewrite the page, the body is
decoded before it is sent.
