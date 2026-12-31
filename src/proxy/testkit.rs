//! Local origin server and proxy boot helpers for integration tests.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use crate::config::Config;
use crate::state::AppState;
use crate::store::{MemStore, Store};

pub struct Origin {
    pub addr: SocketAddr,
    pub accepts: Arc<AtomicUsize>,
}

impl Origin {
    pub async fn http(body: &'static str) -> Self {
        Self::scripted("127.0.0.1:0", move |_request| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        })
        .await
    }

    pub async fn http_ipv6(body: &'static str) -> Self {
        Self::scripted("[::1]:0", move |_request| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        })
        .await
    }

    pub async fn html(body: &'static str) -> Self {
        Self::scripted("127.0.0.1:0", move |_request| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nETag: \"abc\"\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        })
        .await
    }

    pub async fn keepalive(body: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accepts = Arc::new(AtomicUsize::new(0));
        let count = accepts.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                count.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    loop {
                        let n = match stream.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        if n == 0 {
                            break;
                        }
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                            body.len()
                        );
                        if stream.write_all(response.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        Self { addr, accepts }
    }

    pub async fn scripted(
        bind: &str,
        respond: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind(bind).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accepts = Arc::new(AtomicUsize::new(0));
        let count = accepts.clone();
        let respond = Arc::new(respond);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                count.fetch_add(1, Ordering::SeqCst);
                let respond = respond.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let response = respond(&request);
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        Self { addr, accepts }
    }

    pub async fn https(bind: &str, body: &'static str) -> Self {
        crate::testkit::install_crypto();
        let certified = rcgen::generate_simple_self_signed(vec![
            "localhost".into(),
            "127.0.0.1".into(),
            "::1".into(),
        ])
        .unwrap();
        let cert = CertificateDer::from(certified.cert.der().to_vec());
        super::upstream::add_test_root(cert.clone());
        let key = PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der());
        let mut config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key.into())
            .unwrap();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let acceptor = TlsAcceptor::from(Arc::new(config));

        let listener = TcpListener::bind(bind).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accepts = Arc::new(AtomicUsize::new(0));
        let count = accepts.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                count.fetch_add(1, Ordering::SeqCst);
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let Ok(mut tls) = acceptor.accept(stream).await else {
                        return;
                    };
                    let mut buf = vec![0u8; 4096];
                    let _ = tls.read(&mut buf).await;
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = tls.write_all(response.as_bytes()).await;
                });
            }
        });
        Self { addr, accepts }
    }
}

pub async fn intercept_get(proxy: &Proxy, origin: SocketAddr, host: &str) -> String {
    let mut stream = TcpStream::connect(proxy.addr).await.unwrap();
    let authority = if host.contains(':') {
        format!("[{host}]:{}", origin.port())
    } else {
        format!("{host}:{}", origin.port())
    };
    let connect = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n\r\n");
    stream.write_all(connect.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    let mut tmp = [0u8; 256];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(
            n > 0,
            "CONNECT closed before headers: {}",
            String::from_utf8_lossy(&head)
        );
        head.extend_from_slice(&tmp[..n]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");

    let mut roots = rustls::RootCertStore::empty();
    let mut reader = std::io::BufReader::new(proxy.state.ca.ca_pem().as_bytes());
    for cert in rustls_pemfile::certs(&mut reader) {
        roots.add(cert.unwrap()).unwrap();
    }
    let mut client = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    client.alpn_protocols = vec![b"http/1.1".to_vec()];
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client));
    let name = rustls_pki_types::ServerName::try_from(host.to_string()).unwrap();
    let mut tls = connector.connect(name, stream).await.unwrap();
    let request = format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tls.read_to_end(&mut out).await;
    String::from_utf8_lossy(&out).into_owned()
}

pub struct Proxy {
    pub addr: SocketAddr,
    pub state: Arc<AppState>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn boot_proxy(configure: impl FnOnce(&mut Config)) -> Proxy {
    crate::testkit::install_crypto();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let store = Arc::new(MemStore::new());
    let mut config = Config::default();
    config.proxy.listen = addr;
    config.dns.enabled = false;
    config.proxy.mitm_enabled = false;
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

    let task_state = state.clone();
    let task = tokio::spawn(async move {
        super::serve_on(listener, task_state)
            .await
            .expect("proxy listener");
    });

    Proxy { addr, state, task }
}

pub async fn proxy_request(proxy: SocketAddr, request: &str) -> String {
    proxy_exchange(proxy, request).await
}

pub async fn proxy_exchange(proxy: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(proxy).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        match tokio::time::timeout(std::time::Duration::from_secs(5), stream.read(&mut tmp)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => buf.extend_from_slice(&tmp[..n]),
            Ok(Err(_)) | Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

pub fn allow_ports(config: &mut Config, ports: &[u16]) {
    config.proxy.allowed_connect_ports = ports.to_vec();
}
