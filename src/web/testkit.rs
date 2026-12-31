//! Shared helpers for admin-router tests.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Request, StatusCode};
use tower::ServiceExt;

use crate::config::Paths;
use crate::state::AppState;

pub const PASSWORD: &str = "long-enough";

pub fn router_with(setup: impl FnOnce(&Paths)) -> (tempfile::TempDir, axum::Router) {
    crate::testkit::install_crypto();
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().to_path_buf());
    setup(&paths);
    let state = AppState::for_tests(paths).unwrap();
    (dir, super::router(state))
}

pub fn with_peer(request: Request<Body>) -> Request<Body> {
    let mut request = request;
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 10], 40000))));
    request
}

pub fn get(uri: &str) -> Request<Body> {
    with_peer(Request::builder().uri(uri).body(Body::empty()).unwrap())
}

pub fn post_json(uri: &str, body: &str) -> Request<Body> {
    with_peer(
        Request::builder()
            .method("POST")
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
}

pub fn put_json(uri: &str, body: &str) -> Request<Body> {
    with_peer(
        Request::builder()
            .method("PUT")
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
}

pub fn delete(uri: &str) -> Request<Body> {
    with_peer(
        Request::builder()
            .method("DELETE")
            .uri(uri)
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
