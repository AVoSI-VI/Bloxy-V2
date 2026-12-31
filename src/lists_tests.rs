//! Download-time `!#include` tests against a local multi-path server.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::config::{LimitsConfig, ListSource, MAX_INCLUDES};
use crate::lists;
use crate::store::{MemStore, Store};

struct Route {
    status: u16,
    body: String,
}

async fn spawn_map_server(routes: HashMap<String, Route>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(Mutex::new(routes));
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 2048];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (status, body) = {
                    let routes = routes.lock().unwrap();
                    match routes.get(&path) {
                        Some(route) => (route.status, route.body.clone()),
                        None => (404, "missing".into()),
                    }
                };
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}")
}

fn route(body: &str) -> Route {
    Route {
        status: 200,
        body: body.into(),
    }
}

async fn refresh_filter(base: &str, path: &str) -> (Arc<MemStore>, lists::ListStatus) {
    crate::testkit::install_crypto();
    let store = Arc::new(MemStore::new());
    let limits = LimitsConfig::default();
    let http = lists::client_for_tests(&limits);
    let url = format!("{base}{path}");
    let sources = [ListSource::new("test", url.clone(), true)];
    let statuses = lists::refresh(
        &http,
        store.clone(),
        &sources,
        &limits,
        &crate::net_guard::NetPolicy::allowing_loopback(Vec::new()),
        true,
    )
    .await;
    (store, statuses.into_iter().next().unwrap())
}

#[tokio::test]
async fn include_in_the_same_directory_is_spliced() {
    let mut routes = HashMap::new();
    routes.insert(
        "/lists/root.txt".into(),
        route("||a.example^\n!#include part.txt\n"),
    );
    routes.insert("/lists/part.txt".into(), route("||b.example^\n"));
    let base = spawn_map_server(routes).await;
    let (store, status) = refresh_filter(&base, "/lists/root.txt").await;
    assert!(status.error.is_none(), "{:?}", status.error);
    let text = store
        .read_list(&format!("{base}/lists/root.txt"))
        .unwrap()
        .unwrap();
    assert!(text.contains("||a.example^"), "{text}");
    assert!(text.contains("||b.example^"), "{text}");
    assert!(!text.contains("!#include"), "{text}");
}

#[tokio::test]
async fn include_in_a_subdirectory_is_spliced() {
    let mut routes = HashMap::new();
    routes.insert(
        "/lists/root.txt".into(),
        route("!#include nested/part.txt\n"),
    );
    routes.insert("/lists/nested/part.txt".into(), route("||sub.example^\n"));
    let base = spawn_map_server(routes).await;
    let (store, status) = refresh_filter(&base, "/lists/root.txt").await;
    assert!(status.error.is_none(), "{:?}", status.error);
    let text = store
        .read_list(&format!("{base}/lists/root.txt"))
        .unwrap()
        .unwrap();
    assert!(text.contains("||sub.example^"), "{text}");
}

#[tokio::test]
async fn include_of_another_host_or_parent_is_left_as_a_comment() {
    let mut routes = HashMap::new();
    routes.insert(
        "/lists/root.txt".into(),
        route("!#include https://evil.example/x.txt\n!#include ../secret.txt\n||ok.example^\n"),
    );
    let base = spawn_map_server(routes).await;
    let (store, status) = refresh_filter(&base, "/lists/root.txt").await;
    assert!(status.error.is_none(), "{:?}", status.error);
    let text = store
        .read_list(&format!("{base}/lists/root.txt"))
        .unwrap()
        .unwrap();
    assert!(
        text.contains("!#include https://evil.example/x.txt"),
        "{text}"
    );
    assert!(text.contains("!#include ../secret.txt"), "{text}");
    assert!(text.contains("||ok.example^"), "{text}");
}

#[tokio::test]
async fn nested_include_is_followed() {
    let mut routes = HashMap::new();
    routes.insert("/lists/root.txt".into(), route("!#include mid.txt\n"));
    routes.insert("/lists/mid.txt".into(), route("!#include leaf.txt\n"));
    routes.insert("/lists/leaf.txt".into(), route("||leaf.example^\n"));
    let base = spawn_map_server(routes).await;
    let (store, status) = refresh_filter(&base, "/lists/root.txt").await;
    assert!(status.error.is_none(), "{:?}", status.error);
    let text = store
        .read_list(&format!("{base}/lists/root.txt"))
        .unwrap()
        .unwrap();
    assert!(text.contains("||leaf.example^"), "{text}");
}

#[tokio::test]
async fn failed_include_keeps_the_previous_cache() {
    crate::testkit::install_crypto();
    let mut routes = HashMap::new();
    routes.insert("/lists/root.txt".into(), route("!#include missing.txt\n"));
    let base = spawn_map_server(routes).await;
    let store = Arc::new(MemStore::new());
    let url = format!("{base}/lists/root.txt");
    store.write_list(&url, b"||cached.example^\n").unwrap();
    let limits = LimitsConfig::default();
    let http = lists::client_for_tests(&limits);
    let sources = [ListSource::new("test", url.clone(), true)];
    let statuses = lists::refresh(
        &http,
        store.clone(),
        &sources,
        &limits,
        &crate::net_guard::NetPolicy::allowing_loopback(Vec::new()),
        true,
    )
    .await;
    assert!(statuses[0].error.is_some());
    assert_eq!(
        store.read_list(&url).unwrap().as_deref(),
        Some("||cached.example^\n")
    );
}

#[tokio::test]
async fn include_count_cap_fails_the_refresh() {
    let mut routes = HashMap::new();
    let mut root = String::new();
    for index in 0..=MAX_INCLUDES {
        root.push_str(&format!("!#include part{index}.txt\n"));
        routes.insert(format!("/lists/part{index}.txt"), route("||x.example^\n"));
    }
    routes.insert("/lists/root.txt".into(), route(&root));
    let base = spawn_map_server(routes).await;
    let (_store, status) = refresh_filter(&base, "/lists/root.txt").await;
    let error = status.error.unwrap_or_default();
    assert!(error.contains("includes"), "{error}");
}

#[tokio::test]
async fn dns_and_library_downloads_do_not_expand_includes() {
    crate::testkit::install_crypto();
    let mut routes = HashMap::new();
    routes.insert(
        "/lists/root.txt".into(),
        route("!#include part.txt\n||a.example^\n"),
    );
    routes.insert("/lists/part.txt".into(), route("||b.example^\n"));
    let base = spawn_map_server(routes).await;
    let store = Arc::new(MemStore::new());
    let limits = LimitsConfig::default();
    let http = lists::client_for_tests(&limits);
    let url = format!("{base}/lists/root.txt");
    let sources = [ListSource::new("dns", url.clone(), true)];
    let statuses = lists::refresh(
        &http,
        store.clone(),
        &sources,
        &limits,
        &crate::net_guard::NetPolicy::allowing_loopback(Vec::new()),
        false,
    )
    .await;
    assert!(statuses[0].error.is_none(), "{:?}", statuses[0].error);
    let text = store.read_list(&url).unwrap().unwrap();
    assert!(text.contains("!#include part.txt"), "{text}");
    assert!(!text.contains("||b.example^"), "{text}");
}
