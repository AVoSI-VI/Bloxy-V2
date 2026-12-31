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
| 502 | `bloxy could not reach the origin` | origin unreachable | no test |
| 502 | `bloxy could not filter the response` | cosmetic injection failed | no test |
| 502 | `bloxy could not buffer this response for filtering` | HTML body exceeded the buffer and `Limited` failed | no test |
| 502 | `origin switched protocols unexpectedly` | 101 without a client upgrade | no test |
| 502 | `origin did not provide an upgradable stream` | 101 without an origin upgrade | no test |

A successful `CONNECT` is answered with an empty `200` before the tunnel runs.
Intercepted HTTPS uses a certificate minted by the local CA. Hosts on
`proxy.mitm_bypass`, and every host when interception is off, are tunnelled
without inspection.

Origin responses have hop-by-hop headers and `Alt-Svc` removed. HTML responses
that are rewritten lose `Content-Encoding` and `Transfer-Encoding` and gain a
new `Content-Length`.
