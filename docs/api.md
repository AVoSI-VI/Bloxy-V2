# Admin API and command line

JSON routes are under `/api/v1`. Errors are `{"error": {"code", "message"}}`.
A row marked `no test` has no dedicated assertion yet. Later phases add more
routes and codes; those are listed at the end.

Every `/api/*` request is refused with `403 host.not_allowed` unless the
`Host` header is an IP literal, `localhost`, `admin.tls_hostname`, or an
entry of `admin.allowed_hosts`. Auth routes accept bodies up to 16 KiB;
other JSON routes accept up to 2 MiB.

## Static and public routes

| method and path | auth | success | test |
| --- | --- | --- | --- |
| `GET /` | none | `200` `index.html` | yes |
| `GET /app.js` | none | `200` JavaScript | no test |
| `GET /panels.js` | none | `200` JavaScript | no test |
| `GET /auth.js` | none | `200` JavaScript | yes |
| `GET /style.css` | none | `200` CSS | no test |
| `GET /ca.crt` | none | `200` PEM, `application/x-x509-ca-cert` | yes |
| `GET /api/v1/healthz` | none | `200 {"status":"ok"}` | yes |
| `GET /api/v1/auth/state` | none; only the cookie is looked at | `200 {auth_required, password_set, authenticated, tls}` | yes |
| `POST /api/v1/auth/login` | none | `204` and `Set-Cookie` | yes |

## Session-only routes

| method and path | auth | request | success | test |
| --- | --- | --- | --- | --- |
| `POST /api/v1/auth/logout` | session | | `204` and a clearing `Set-Cookie` | yes |
| `POST /api/v1/auth/password` | session | `{current, new}` | `204` | yes |
| `POST /api/v1/auth/token` | session | | `200 {token}` | yes |
| `DELETE /api/v1/auth/token` | session | | `204` | yes |

## Session or token

| method and path | auth | request | success | test |
| --- | --- | --- | --- | --- |
| `GET /api/v1/status` | session or token | | `200 Status`, including `resource_library` (`ListStatus` or `null`). Each `ListStatus` has `trusted` | yes |
| `GET /api/v1/config` | session or token | | `200 Config` | yes |
| `PUT /api/v1/config` | session or token | `Config` that passes `Config::validate` | `200 {ok, restart_required}` | yes |
| `POST /api/v1/reload` | session or token | | `200 {ok}` | yes |
| `POST /api/v1/lists/refresh` | session or token | | `200 {ok, dns_lists, filter_lists, resource_library}`; a failed URL keeps its `error` until that URL refreshes or leaves the config | yes |
| `GET /api/v1/events` | session or token | query `limit`, default 200, capped at `limits.max_events` | `200 [Event]` | yes |
| `DELETE /api/v1/events` | session or token | | `200 {ok}` | yes |
| `POST /api/v1/domains` | session or token | `{list, action, domain}`; `domain` must pass host normalisation, including IPv6 literals | `200 {ok, domain}` | yes |

Old `/api/*` paths answer `404 route.not_found`. A known path with the wrong
method answers `405 route.method_not_allowed`. Unknown non-API paths stay `404`.

## Error codes

| status | code | when | test |
| --- | --- | --- | --- |
| 400 | `input.invalid` | malformed JSON, wrong content type, unknown key, failed `Config::validate` (including a duplicate list URL), invalid domain, short or oversized new password | yes |
| 401 | `auth.required` | no usable session or token | yes |
| 401 | `auth.invalid` | wrong password or token | yes |
| 403 | `auth.session_required` | token or open access on a session-only route | yes |
| 403 | `auth.no_password` | login before a password exists | yes |
| 403 | `host.not_allowed` | `Host` header refused on `/api/*` | yes |
| 404 | `route.not_found` | unknown `/api/...` path, including old `/api/*` | yes |
| 405 | `route.method_not_allowed` | known path, wrong method | yes |
| 413 | `input.too_large` | body over 16 KiB on auth routes, or over 2 MiB elsewhere | yes |
| 429 | `rate.limited` | lockout; `Retry-After` is set | yes |
| 500 | `internal` | handler failed | no test |
| 503 | `auth.busy` | too many password checks in flight; `Retry-After` is set | yes |
| 503 | `store.unavailable` | a read or write of the data directory failed | no test |

Messages stay human-readable. The interface branches on `code`, never on
`message`.

## Command line

| flag | effect | exit | test |
| --- | --- | --- | --- |
| `--data-dir <DIR>` | data directory, default `data` | | no test |
| `--update-lists` | download every enabled list before serving | | no test |
| `--log <FILTER>` | `tracing` filter, default `info`; `RUST_LOG` overrides it | | no test |
| `--set-admin-password` | prompt twice, or read one line when stdin is not a terminal; store the hash; a running server picks it up without a restart | 0, or 1 on mismatch or a rejected password | partial: short password rejected |
| `--new-api-token` | print a new token on stdout once; store its hash; exit | 0 | partial: token replace |
| `--import-resources <FILE>` | store a resource library under `filtering.resources_url` before the engines are built | 0, or 1 if the file is missing or the library is refused | yes |

## Forthcoming

`GET /api/v1/coverage` (Phase 13), `GET /api/v1/metrics` (Phase 21),
`config.conflict` (Phase 21).
