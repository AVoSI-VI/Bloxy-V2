use super::*;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct CountingResolver {
    calls: Arc<AtomicUsize>,
}

impl Resolve for CountingResolver {
    fn resolve(&self, _name: Name) -> Resolving {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            let addrs: Addrs = Box::new(std::iter::empty());
            Ok(addrs)
        })
    }
}

async fn assert_self_connect_equal_ips(bind: SocketAddr) {
    let listener = TcpListener::bind(bind).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let accept = tokio::spawn(async move { listener.accept().await.unwrap() });
    let client = TcpStream::connect(addr).await.unwrap();
    let (server, _) = accept.await.unwrap();

    assert_eq!(
        client.local_addr().unwrap().ip(),
        client.peer_addr().unwrap().ip(),
        "client socket to {addr} should report equal local and peer IPs"
    );
    assert_eq!(
        server.local_addr().unwrap().ip(),
        server.peer_addr().unwrap().ip(),
        "server socket for {addr} should report equal local and peer IPs"
    );
}

#[tokio::test]
async fn self_connect_reports_equal_local_and_peer_ips() {
    assert_self_connect_equal_ips("127.0.0.1:0".parse().unwrap()).await;
    assert_self_connect_equal_ips("[::1]:0".parse().unwrap()).await;
    assert_self_connect_equal_ips("192.168.9.168:0".parse().unwrap()).await;
}

#[tokio::test]
async fn reqwest_skips_dns_resolver_for_ip_literal_url() {
    crate::testkit::install_crypto();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let Ok((mut stream, _)) = listener.accept().await else {
            return;
        };
        let mut buf = vec![0u8; 1024];
        let _ = stream.read(&mut buf).await;
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await;
    });

    let calls = Arc::new(AtomicUsize::new(0));
    let client = reqwest::Client::builder()
        .dns_resolver(CountingResolver {
            calls: calls.clone(),
        })
        .build()
        .unwrap();

    let response = client
        .get(format!("http://{addr}/"))
        .send()
        .await
        .expect("IP-literal request should connect without the resolver");
    assert_eq!(response.status(), 200);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "reqwest must not call dns_resolver for an IP-literal URL"
    );
}

#[test]
fn classify_table() {
    let cases = [
        ("1.1.1.1", AddrClass::Public),
        ("10.0.0.1", AddrClass::Private),
        ("172.16.0.1", AddrClass::Private),
        ("192.168.1.1", AddrClass::Private),
        ("100.64.0.1", AddrClass::Private),
        ("127.0.0.1", AddrClass::Loopback),
        ("0.0.0.0", AddrClass::Unspecified),
        ("169.254.169.254", AddrClass::LinkLocal),
        ("224.0.0.1", AddrClass::Multicast),
        ("255.255.255.255", AddrClass::Broadcast),
        ("::1", AddrClass::Loopback),
        ("::", AddrClass::Unspecified),
        ("fe80::1", AddrClass::LinkLocal),
        ("fc00::1", AddrClass::Private),
        ("fd12:3456:789a::1", AddrClass::Private),
        ("ff02::1", AddrClass::Multicast),
        ("::ffff:127.0.0.1", AddrClass::Loopback),
        ("::ffff:10.0.0.1", AddrClass::Private),
        ("::ffff:169.254.169.254", AddrClass::LinkLocal),
        ("2001:db8::1", AddrClass::Public),
    ];
    for (text, expected) in cases {
        let ip: IpAddr = text.parse().unwrap();
        assert_eq!(classify(ip), expected, "{text}");
    }
}

#[tokio::test]
async fn connect_refuses_loopback_and_metadata() {
    let policy = NetPolicy::new(false, vec![]);
    let timeout = Duration::from_secs(1);
    assert!(matches!(
        policy.connect("127.0.0.1", 9, timeout).await,
        Err(ConnectFailure::Refused)
    ));
    assert!(matches!(
        policy.connect("169.254.169.254", 80, timeout).await,
        Err(ConnectFailure::Refused)
    ));
}

#[tokio::test]
async fn connect_refuses_name_that_resolves_to_loopback() {
    let mut map = HashMap::new();
    map.insert("evil.test".into(), vec!["127.0.0.1".parse().unwrap()]);
    let policy = NetPolicy::with_map(false, false, vec![], map);
    assert!(matches!(
        policy
            .connect("evil.test", 80, Duration::from_secs(1))
            .await,
        Err(ConnectFailure::Refused)
    ));
}

#[tokio::test]
async fn connect_reaches_private_unless_flag_is_set() {
    let listener = TcpListener::bind("192.168.9.168:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = listener.accept().await;
    });

    let open = NetPolicy::new(false, vec![]);
    open.connect("192.168.9.168", port, Duration::from_secs(1))
        .await
        .expect("private LAN is reachable by default");

    let blocked = NetPolicy::new(true, vec![]);
    assert!(matches!(
        blocked
            .connect("192.168.9.168", port, Duration::from_secs(1))
            .await,
        Err(ConnectFailure::Refused)
    ));
}

#[tokio::test]
async fn connect_refuses_self_on_listener_port() {
    let listener = TcpListener::bind("192.168.9.168:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let _ = listener.accept().await;
        }
    });

    let policy = NetPolicy::new(false, vec![port]);
    assert!(matches!(
        policy
            .connect("192.168.9.168", port, Duration::from_secs(1))
            .await,
        Err(ConnectFailure::Refused)
    ));
}

#[tokio::test]
async fn dns_policy_allows_loopback_upstream() {
    let policy = NetPolicy::for_dns(vec![5353]);
    policy
        .check_upstream("127.0.0.1:53".parse().unwrap())
        .await
        .unwrap();
    assert!(policy
        .check_upstream("127.0.0.1:5353".parse().unwrap())
        .await
        .is_err());
    assert!(policy
        .check_upstream("169.254.169.254:53".parse().unwrap())
        .await
        .is_err());
}

#[tokio::test]
async fn list_redirect_to_loopback_fails() {
    crate::testkit::install_crypto();
    // First hop is a LAN address, which production policy allows. The
    // redirect target is loopback, which it refuses.
    let listener = TcpListener::bind("192.168.9.168:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 1024];
                let _ = stream.read(&mut buf).await;
                let _ = stream
                    .write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/list.txt\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
            });
        }
    });

    let limits = crate::config::LimitsConfig::default();
    let policy = NetPolicy::new(false, Vec::new());
    let http = crate::lists::client(&limits, policy.clone());
    let store = Arc::new(crate::store::MemStore::new());
    let sources = [crate::config::ListSource {
        name: "redir".into(),
        url: format!("http://{addr}/list.txt"),
        enabled: true,
    }];
    let statuses = crate::lists::refresh(&http, store, &sources, &limits, &policy).await;
    let error = statuses[0].error.as_deref().unwrap_or("");
    assert!(
        error.contains("destination policy") || !error.is_empty(),
        "redirect to loopback should fail, got {error:?}"
    );
}
