# Proxy answers

Responses bloxy generates itself. Bodies are `text/plain` with a trailing newline.
Rows for later phases are omitted.

| status | body | when | test |
| --- | --- | --- | --- |
| 400 | `CONNECT requires an authority` | `CONNECT` without an authority | no test |
| 400 | `could not determine the request target` | no request target | no test |
| 400 | `malformed request` | request that cannot be rebuilt | no test |
| 403 | `blocked by bloxy (domain blocklist)` | domain blocklist | no test |
| 403 | `blocked by bloxy (filter list)` | filter list | no test |
| 403 | `blocked by bloxy (destination policy)` | loopback, link-local, unspecified, multicast, broadcast, bloxy's own listeners, or a private address when `proxy.block_private_networks` is on | yes |
| 502 | `bloxy could not reach the origin` | origin unreachable | no test |
| 502 | `bloxy could not filter the response` | cosmetic injection failed | no test |
| 502 | `bloxy could not buffer this response for filtering` | HTML body exceeded the buffer and `Limited` failed | no test |
| 502 | `origin switched protocols unexpectedly` | 101 without a client upgrade | no test |
| 502 | `origin did not provide an upgradable stream` | 101 without an origin upgrade | no test |
| 508 | `bloxy refused a request that already passed through this instance` | inbound `Via` already carries this instance's token | yes |

An opaque `CONNECT` is dialled before the tunnel is answered. A refused
destination is `403`; an unreachable origin is `502`. Intercepted HTTPS still
answers `200` first; the inner request is refused when the origin is dialled.
Hosts on `proxy.mitm_bypass`, and every host when interception is off, are
tunnelled without inspection.

The proxy refuses loopback, link-local (including `169.254.169.254`), and
connections back to bloxy's own listeners. Private LAN addresses stay
reachable unless `proxy.block_private_networks` is set. Forwarded requests
carry `Via: 1.1 bloxy-<instance>`.

Origin responses have hop-by-hop headers and `Alt-Svc` removed. HTML responses
that are rewritten lose `Content-Encoding` and `Transfer-Encoding` and gain a
new `Content-Length`.
