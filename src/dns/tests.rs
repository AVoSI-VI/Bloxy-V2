use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use hickory_proto::op::{Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::{Name, RecordType};
use hickory_proto::serialize::binary::BinDecodable;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

use crate::config::Config;
use crate::state::AppState;
use crate::store::{MemStore, Store};

struct DnsServer {
    addr: SocketAddr,
    state: Arc<AppState>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for DnsServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn boot_dns(configure: impl FnOnce(&mut Config)) -> DnsServer {
    crate::testkit::install_crypto();
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = udp.local_addr().unwrap();
    let tcp = TcpListener::bind(addr).await.unwrap();

    let store = Arc::new(MemStore::new());
    let mut config = Config::default();
    config.dns.listen = addr;
    config.proxy.enabled = false;
    config.dns.blocked_domains = vec!["ads.example".into()];
    for list in config
        .dns
        .blocklists
        .iter_mut()
        .chain(config.filtering.lists.iter_mut())
    {
        list.enabled = false;
    }
    config.filtering.resources_url = None;
    configure(&mut config);
    store.save_config(&config).unwrap();
    let state = AppState::create_for_tests(store).unwrap();
    state.reload().await;

    let task_state = state.clone();
    let task = tokio::spawn(async move {
        super::serve_on(udp, tcp, task_state)
            .await
            .expect("dns listener");
    });

    DnsServer { addr, state, task }
}

fn query_bytes(name: &str) -> Vec<u8> {
    let mut message = Message::new(0x1234, MessageType::Query, OpCode::Query);
    message.add_query(Query::query(Name::from_ascii(name).unwrap(), RecordType::A));
    message.to_vec().unwrap()
}

async fn udp_exchange(server: SocketAddr, query: &[u8]) -> Option<Vec<u8>> {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    socket.send_to(query, server).await.unwrap();
    let mut buf = vec![0u8; 4096];
    match tokio::time::timeout(Duration::from_millis(400), socket.recv_from(&mut buf)).await {
        Ok(Ok((len, _))) => Some(buf[..len].to_vec()),
        _ => None,
    }
}

#[tokio::test]
async fn response_bit_is_dropped() {
    let server = boot_dns(|_| {}).await;
    let mut message = Message::new(1, MessageType::Response, OpCode::Query);
    message.add_query(Query::query(
        Name::from_ascii("example.com.").unwrap(),
        RecordType::A,
    ));
    assert!(udp_exchange(server.addr, &message.to_vec().unwrap())
        .await
        .is_none());
}

#[tokio::test]
async fn other_opcode_is_notimp() {
    let server = boot_dns(|_| {}).await;
    let mut message = Message::new(1, MessageType::Query, OpCode::Status);
    message.add_query(Query::query(
        Name::from_ascii("example.com.").unwrap(),
        RecordType::A,
    ));
    let bytes = udp_exchange(server.addr, &message.to_vec().unwrap())
        .await
        .unwrap();
    let parsed = Message::from_bytes(&bytes).unwrap();
    assert_eq!(parsed.metadata.response_code, ResponseCode::NotImp);
}

#[tokio::test]
async fn question_count_other_than_one_is_formerr() {
    let server = boot_dns(|_| {}).await;
    let message = Message::new(1, MessageType::Query, OpCode::Query);
    let bytes = udp_exchange(server.addr, &message.to_vec().unwrap())
        .await
        .unwrap();
    let parsed = Message::from_bytes(&bytes).unwrap();
    assert_eq!(parsed.metadata.response_code, ResponseCode::FormErr);
}

#[tokio::test]
async fn tcp_client_gets_large_answer_from_tcp_upstream() {
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = upstream.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = upstream.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut prefix = [0u8; 2];
                if stream.read_exact(&mut prefix).await.is_err() {
                    return;
                }
                let len = u16::from_be_bytes(prefix) as usize;
                let mut query = vec![0u8; len];
                if stream.read_exact(&mut query).await.is_err() {
                    return;
                }
                let mut answer = query.clone();
                answer.resize(3000, b'x');
                if answer.len() >= 4 {
                    answer[2] |= 0x80;
                }
                let out_len = u16::try_from(answer.len()).unwrap();
                let _ = stream.write_all(&out_len.to_be_bytes()).await;
                let _ = stream.write_all(&answer).await;
            });
        }
    });

    let server = boot_dns(|config| {
        config.dns.upstreams = vec![upstream_addr];
        config.dns.blocked_domains.clear();
    })
    .await;

    let query = query_bytes("example.com.");
    let mut stream = TcpStream::connect(server.addr).await.unwrap();
    let len = u16::try_from(query.len()).unwrap();
    stream.write_all(&len.to_be_bytes()).await.unwrap();
    stream.write_all(&query).await.unwrap();

    let mut prefix = [0u8; 2];
    stream.read_exact(&mut prefix).await.unwrap();
    let answer_len = u16::from_be_bytes(prefix) as usize;
    let mut answer = vec![0u8; answer_len];
    stream.read_exact(&mut answer).await.unwrap();
    assert_eq!(answer_len, 3000);
}

#[tokio::test]
async fn truncated_udp_answer_is_relayed() {
    let upstream = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = upstream.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 512];
        let Ok((len, client)) = upstream.recv_from(&mut buf).await else {
            return;
        };
        let mut answer = buf[..len].to_vec();
        if answer.len() >= 4 {
            answer[2] |= 0x80;
            answer[2] |= 0x02;
        }
        let _ = upstream.send_to(&answer, client).await;
    });

    let server = boot_dns(|config| {
        config.dns.upstreams = vec![upstream_addr];
        config.dns.blocked_domains.clear();
    })
    .await;

    let bytes = udp_exchange(server.addr, &query_bytes("example.com."))
        .await
        .unwrap();
    assert!(bytes.len() >= 4);
    assert_eq!(bytes[2] & 0x02, 0x02, "TC bit should be relayed");
}

#[tokio::test]
async fn inflight_cap_drops_and_counts() {
    let hang = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let hang_addr = hang.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 512];
        loop {
            let _ = hang.recv_from(&mut buf).await;
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });

    let server = boot_dns(|config| {
        config.dns.upstreams = vec![hang_addr];
        config.dns.upstream_timeout_ms = 2000;
        config.dns.blocked_domains.clear();
        config.limits.dns_max_inflight = 1;
    })
    .await;

    let query = query_bytes("example.com.");
    let first = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    first.send_to(&query, server.addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let second = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    second.send_to(&query, server.addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        server
            .state
            .stats
            .dns_dropped
            .load(std::sync::atomic::Ordering::Relaxed)
            >= 1
    );
}
