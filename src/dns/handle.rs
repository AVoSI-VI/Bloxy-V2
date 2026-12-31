//! Query policy and the answers bloxy generates itself.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

use hickory_proto::op::{Message, MessageType, OpCode, ResponseCode};
use hickory_proto::rr::rdata::{A, AAAA};
use hickory_proto::rr::{RData, Record, RecordType};
use hickory_proto::serialize::binary::BinDecodable;

use super::forward::{forward, Transport};
use crate::config::BlockResponse;
use crate::state::AppState;
use crate::stats::Source;

/// Returns the bytes to send back, or `None` if the query should be dropped.
pub(super) async fn handle_query(
    state: &AppState,
    query: &[u8],
    client: SocketAddr,
    transport: Transport,
) -> Option<Vec<u8>> {
    let request = match Message::from_bytes(query) {
        Ok(message) => message,
        Err(error) => {
            tracing::debug!(%client, %error, "dropping malformed DNS query");
            return None;
        }
    };

    if request.metadata.message_type == MessageType::Response {
        tracing::debug!(%client, "dropping DNS message with the response bit set");
        return None;
    }

    if request.metadata.op_code != OpCode::Query {
        return encode(&response_skeleton(&request, ResponseCode::NotImp));
    }

    if request.queries.len() != 1 {
        return encode(&response_skeleton(&request, ResponseCode::FormErr));
    }

    let question = &request.queries[0];
    let name = question.name().to_string();
    let host = name.trim_end_matches('.');

    if state.domains().is_blocked(host) {
        let config = state.config();
        state
            .stats
            .record_blocked(Source::Dns, &client.ip().to_string(), host, "DNS blocklist");

        let response = blocked_response(
            &request,
            question.query_type(),
            config.dns.block_response,
            config.dns.block_ttl,
        );
        return encode(&response);
    }

    state.stats.record_allowed(Source::Dns);
    forward(state, query, &request, transport).await
}

/// Shared header, question and EDNS for every answer bloxy builds itself.
pub(super) fn response_skeleton(request: &Message, code: ResponseCode) -> Message {
    let mut response = Message::response(request.metadata.id, request.metadata.op_code);
    response.metadata.message_type = MessageType::Response;
    response.metadata.recursion_desired = request.metadata.recursion_desired;
    response.metadata.recursion_available = true;
    response.metadata.response_code = code;
    response.queries = request.queries.clone();
    if let Some(edns) = request.edns.clone() {
        response.set_edns(edns);
    }
    response
}

pub(super) fn blocked_response(
    request: &Message,
    query_type: RecordType,
    mode: BlockResponse,
    ttl: u32,
) -> Message {
    let mut response = response_skeleton(request, ResponseCode::NoError);

    match mode {
        BlockResponse::NxDomain => {
            response.metadata.response_code = ResponseCode::NXDomain;
        }
        BlockResponse::Refused => {
            response.metadata.response_code = ResponseCode::Refused;
        }
        BlockResponse::NullAddress => {
            let name = request.queries[0].name().clone();
            match query_type {
                RecordType::A => {
                    response.add_answer(Record::from_rdata(
                        name,
                        ttl,
                        RData::A(A(Ipv4Addr::UNSPECIFIED)),
                    ));
                }
                RecordType::AAAA => {
                    response.add_answer(Record::from_rdata(
                        name,
                        ttl,
                        RData::AAAA(AAAA(Ipv6Addr::UNSPECIFIED)),
                    ));
                }
                _ => {}
            }
        }
    }

    response
}

pub(super) fn servfail(request: &Message) -> Option<Vec<u8>> {
    encode(&response_skeleton(request, ResponseCode::ServFail))
}

fn encode(message: &Message) -> Option<Vec<u8>> {
    match message.to_vec() {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            tracing::warn!(%error, "encoding DNS response failed");
            None
        }
    }
}

/// UDP receive size: the query's EDNS payload, 512 without EDNS, capped so a
/// query still fits in `DNS_UDP_QUERY_BUFFER`.
pub(super) fn udp_answer_buffer(query: &[u8]) -> usize {
    let payload = Message::from_bytes(query)
        .map(|message| usize::from(message.max_payload()))
        .unwrap_or(512);
    payload.clamp(512, crate::config::DNS_UDP_QUERY_BUFFER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::op::{Edns, Query};
    use hickory_proto::rr::Name;
    use std::str::FromStr;

    fn query_for(record_type: RecordType) -> Message {
        let mut message = Message::new(1234, MessageType::Query, OpCode::Query);
        message.add_query(Query::query(
            Name::from_str("ads.example.com.").unwrap(),
            record_type,
        ));
        message
    }

    #[test]
    fn null_address_answers_a_with_zeroes() {
        let request = query_for(RecordType::A);
        let response = blocked_response(&request, RecordType::A, BlockResponse::NullAddress, 60);

        assert_eq!(response.metadata.response_code, ResponseCode::NoError);
        assert_eq!(response.answers.len(), 1);
        assert_eq!(response.answers[0].data, RData::A(A(Ipv4Addr::UNSPECIFIED)));
    }

    #[test]
    fn null_address_gives_nodata_for_other_types() {
        let request = query_for(RecordType::MX);
        let response = blocked_response(&request, RecordType::MX, BlockResponse::NullAddress, 60);

        assert_eq!(response.metadata.response_code, ResponseCode::NoError);
        assert!(response.answers.is_empty());
    }

    #[test]
    fn nxdomain_mode_sets_the_response_code() {
        let request = query_for(RecordType::A);
        let response = blocked_response(&request, RecordType::A, BlockResponse::NxDomain, 60);

        assert_eq!(response.metadata.response_code, ResponseCode::NXDomain);
        assert!(response.answers.is_empty());
    }

    #[test]
    fn responses_echo_the_question_and_id() {
        let request = query_for(RecordType::A);
        let response = blocked_response(&request, RecordType::A, BlockResponse::NxDomain, 60);

        assert_eq!(response.metadata.id, 1234);
        assert_eq!(response.queries, request.queries);
        assert_eq!(response.metadata.message_type, MessageType::Response);
        assert!(response.to_vec().is_ok());
    }

    #[test]
    fn servfail_echoes_edns() {
        let mut request = query_for(RecordType::A);
        let mut edns = Edns::new();
        edns.set_max_payload(1232);
        request.set_edns(edns);
        let bytes = servfail(&request).unwrap();
        let parsed = Message::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.metadata.response_code, ResponseCode::ServFail);
        assert_eq!(parsed.edns.as_ref().unwrap().max_payload(), 1232);
    }
}
