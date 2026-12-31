//! Shared helpers for admin-router tests.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Request, StatusCode};
use tower::ServiceExt;

use crate::state::AppState;
use crate::store::{MemStore, Store};

pub const PASSWORD: &str = "long-enough";

pub fn router_with(setup: impl FnOnce(&MemStore)) -> (Arc<MemStore>, axum::Router) {
    let (store, _, app) = router_with_state(setup);
    (store, app)
}

pub fn router_with_state(
    setup: impl FnOnce(&MemStore),
) -> (Arc<MemStore>, Arc<AppState>, axum::Router) {
    crate::testkit::install_crypto();
    let store = Arc::new(MemStore::new());
    setup(&store);
    let state = AppState::create_for_tests(store.clone()).unwrap();
    (store, state.clone(), super::router(state))
}

pub fn with_peer(request: Request<Body>) -> Request<Body> {
    with_peer_ip(request, SocketAddr::from(([192, 0, 2, 10], 40000)))
}

pub fn with_peer_ip(mut request: Request<Body>, addr: SocketAddr) -> Request<Body> {
    request.extensions_mut().insert(ConnectInfo(addr));
    request
}

fn with_host(builder: axum::http::request::Builder) -> axum::http::request::Builder {
    builder.header(header::HOST, "127.0.0.1")
}

pub fn get(uri: &str) -> Request<Body> {
    with_peer(
        with_host(Request::builder().uri(uri))
            .body(Body::empty())
            .unwrap(),
    )
}

pub fn post_json(uri: &str, body: &str) -> Request<Body> {
    with_peer(
        with_host(Request::builder().method("POST").uri(uri))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
}

pub fn put_json(uri: &str, body: &str) -> Request<Body> {
    with_peer(
        with_host(Request::builder().method("PUT").uri(uri))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
}

pub fn delete(uri: &str) -> Request<Body> {
    with_peer(
        with_host(Request::builder().method("DELETE").uri(uri))
            .body(Body::empty())
            .unwrap(),
    )
}

pub fn with_header(
    mut request: Request<Body>,
    name: header::HeaderName,
    value: &str,
) -> Request<Body> {
    request.headers_mut().insert(name, value.parse().unwrap());
    request
}

pub async fn text(response: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

pub async fn login(app: &axum::Router, password: &str) -> String {
    let response = app
        .clone()
        .oneshot(post_json(
            "/api/v1/auth/login",
            &format!(r#"{{"password":"{password}"}}"#),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    response
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

/// Serialises credentials so tests can assert secrets are not stored in the clear.
pub fn credentials_json(store: &MemStore) -> String {
    serde_json::to_string(&store.load_credentials().unwrap()).unwrap()
}
