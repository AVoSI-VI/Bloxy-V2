# DNS answers

Answers bloxy generates itself. Rows for later phases are omitted.

| case | answer | test |
| --- | --- | --- |
| blocked name, `dns.block_response = null-address` | `A 0.0.0.0` or `AAAA ::` with `dns.block_ttl`; other types get NOERROR with no answers | yes: A and NODATA |
| blocked name, `nx-domain` | NXDOMAIN | yes |
| blocked name, `refused` | REFUSED | no test |
| every upstream failed | SERVFAIL, echoing the query's EDNS record | yes |
| malformed message | dropped | no test |
| message with the response bit set | dropped | yes |
| opcode other than QUERY | NOTIMP | yes |
| question count other than one | FORMERR | yes |
| in-flight limit reached | dropped and counted | yes |

Blocked answers, SERVFAIL, NOTIMP and FORMERR echo the question, the
transaction id, and any EDNS record from the query. Queries that arrive over
TCP are forwarded over TCP; UDP queries are forwarded over UDP. A truncated
UDP answer is relayed so the client can retry over TCP.

Unblocked names are relayed to the first upstream that answers within
`dns.upstream_timeout_ms`. A local resolver on loopback is allowed as an
upstream. Unspecified, link-local, multicast, broadcast, and bloxy's own DNS
listener are refused.

The UDP receive buffer for an upstream answer is the query's EDNS payload
size, or 512 bytes without EDNS. TCP frames are allocated by their length
prefix. At most `limits.dns_max_inflight` UDP queries are answered at once;
at most `limits.dns_tcp_max_connections` TCP clients are accepted, and a TCP
connection that does not finish a frame within `limits.dns_tcp_idle_secs` is
closed.
