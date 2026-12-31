# DNS answers

Answers bloxy generates itself. Rows for later phases are omitted.

| case | answer | test |
| --- | --- | --- |
| blocked name, `dns.block_response = null-address` | `A 0.0.0.0` or `AAAA ::` with `dns.block_ttl`; other types get NOERROR with no answers | yes: A and NODATA |
| blocked name, `nx-domain` | NXDOMAIN | yes |
| blocked name, `refused` | REFUSED | no test |
| every upstream failed | SERVFAIL | no test |
| malformed message | dropped | no test |
| query that is not a single question | relayed untouched | no test |

Blocked answers echo the question, the transaction id, and any EDNS record from
the query. SERVFAIL today rebuilds the header and question and does not echo
EDNS. Queries that arrive over TCP are forwarded over UDP.

Unblocked names are relayed verbatim to the first upstream that answers within
`dns.upstream_timeout_ms`.
