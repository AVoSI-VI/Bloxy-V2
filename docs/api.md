# Admin API and command line

This is the contract as the code is today. Routes are under `/api`, not `/api/v1`.
Errors are `{"error": "<message>"}`. A row marked `no test` has no router test yet.

## Static and public routes

| method and path | auth | success | test |
| --- | --- | --- | --- |
| `GET /` | none | `200` `index.html` | yes |
| `GET /app.js` | none | `200` JavaScript | no test |
| `GET /panels.js` | none | `200` JavaScript | no test |
| `GET /auth.js` | none | `200` JavaScript | yes |
| `GET /style.css` | none | `200` CSS | no test |
| `GET /ca.crt` | none | `200` PEM, `application/x-x509-ca-cert` | yes |
| `GET /api/auth/state` | none; cookie or bearer is looked at | `200 {auth_required, password_set, authenticated, tls}` | yes |
| `POST /api/auth/login` | none | `204` and `Set-Cookie` | yes |

## Session-only routes

| method and path | auth | request | success | test |
| --- | --- | --- | --- | --- |
| `POST /api/auth/logout` | session | | `204` and a clearing `Set-Cookie` | yes |
| `POST /api/auth/password` | session | `{current, new}` | `204` | yes |
| `POST /api/auth/token` | session | | `200 {token}` | yes |
| `DELETE /api/auth/token` | session | | `204` | yes |

## Session or token

| method and path | auth | request | success | test |
| --- | --- | --- | --- | --- |
| `GET /api/status` | session or token | | `200 Status` | yes |
| `GET /api/config` | session or token | | `200 Config` | no test |
| `PUT /api/config` | session or token | `Config` | `200 {ok, restart_required}` | no test |
| `POST /api/reload` | session or token | | `200 {ok}` | no test |
| `POST /api/lists/refresh` | session or token | | `200 {ok, dns_lists, filter_lists}` | no test |
| `GET /api/events` | session or token | query `limit`, default 200, capped at 2000 | `200 [Event]` | no test |
| `DELETE /api/events` | session or token | | `200 {ok}` | no test |
| `POST /api/domains` | session or token | `{list, action, domain}` | `200 {ok, domain}` | no test |

Unknown paths are `404`. When `admin.auth_required` is false, protected routes need nothing.

## Error shape and messages

Handlers that fail return JSON `{"error": "<message>"}`. A body that fails to
deserialise currently gets axum's plain-text rejection.

| status | message | when | test |
| --- | --- | --- | --- |
| 401 | `authentication required` | no usable session or token | yes |
| 401 | `invalid credentials` | wrong password or token | yes |
| 403 | `this endpoint requires a session` | token or open access on a session-only route | yes |
| 403 | `no admin password is set` | login or password change before a password exists | yes |
| 400 | `password must be at least 8 characters` | new password too short | yes |
| 400 | `domain must not be empty` | `POST /api/domains` with a blank domain | no test |
| 429 | `too many attempts; try again in N seconds` | lockout; `Retry-After` is set | no test |
| 500 | `password change failed` | hashing task failed | no test |
| 500 | the `anyhow` error text | `set_credentials` or similar failed | no test |

## Command line

| flag | effect | exit | test |
| --- | --- | --- | --- |
| `--data-dir <DIR>` | data directory, default `data` | | no test |
| `--update-lists` | download every enabled list before serving | | no test |
| `--log <FILTER>` | `tracing` filter, default `info`; `RUST_LOG` overrides it | | no test |
| `--set-admin-password` | prompt twice, or read one line when stdin is not a terminal; store the hash; exit | 0, or 1 on mismatch or a rejected password | partial: short password rejected |
| `--new-api-token` | print a new token on stdout once; store its hash; exit | 0 | partial: token replace |
