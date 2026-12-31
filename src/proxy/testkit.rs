//! Local origin server and proxy boot helpers for integration tests.

use std::net::SocketAddr;
use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::config::Config;
use crate::state::AppState;
use crate::store::{MemStore, Store};

pub struct Origin {
    pub addr: SocketAddr,
}

impl Origin {
    pub async fn http(body: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let _ = stream.read(&mut buf).await;
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        Self { addr }
    }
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
    let mut stream = TcpStream::connect(proxy).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        match tokio::time::timeout(std::time::Duration::from_secs(2), stream.read(&mut tmp)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            Ok(Err(_)) | Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}
