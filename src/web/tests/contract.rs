use axum::http::{header, Method, Request, StatusCode};
use tower::ServiceExt;

use crate::config::Config;
use crate::web::testkit::{
    delete, get, login, post_json, put_json, router_with, text, with_header, with_peer, PASSWORD,
};
use crate::web::ROUTES;

async fn json(response: axum::response::Response) -> serde_json::Value {
    serde_json::from_str(&text(response).await).unwrap()
}

fn authed_router() -> (std::sync::Arc<crate::store::MemStore>, axum::Router, String) {
    let mut token = String::new();
    let (store, app) = router_with(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
        token = crate::auth::issue_token(store).unwrap();
        let mut config = Config::default();
        for list in config
            .dns
            .blocklists
            .iter_mut()
            .chain(config.filtering.lists.iter_mut())
        {
            list.enabled = false;
        }
        config.filtering.resources_url = None;
        crate::store::Store::save_config(store, &config).unwrap();
    });
    (store, app, token)
}

#[tokio::test]
async fn healthz_is_public() {
    let (_store, app) = router_with(|_| {});
    let response = app.oneshot(get("/api/v1/healthz")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["status"], "ok");
}

#[tokio::test]
async fn old_api_paths_are_gone() {
    let (_dir, app, token) = authed_router();
    let response = app
        .oneshot(with_header(
            get("/api/status"),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(json(response).await["error"]["code"], "route.not_found");
}

#[tokio::test]
async fn every_route_answers_when_authorised() {
    let (_dir, app, token) = authed_router();
    let cookie = login(&app, PASSWORD).await;

    let cases = [
        get("/api/v1/status"),
        get("/api/v1/config"),
        post_json("/api/v1/reload", ""),
        post_json("/api/v1/lists/refresh", ""),
        get("/api/v1/events?limit=10"),
        delete("/api/v1/events"),
        post_json(
            "/api/v1/domains",
            r#"{"list":"blocked","action":"add","domain":"ads.example"}"#,
        ),
    ];
    for request in cases {
        let response = app
            .clone()
            .oneshot(with_header(
                request,
                header::AUTHORIZATION,
                &format!("Bearer {token}"),
            ))
            .await
            .unwrap();
        assert!(
            response.status().is_success(),
            "route failed with {}",
            response.status()
        );
    }

    let config = app
        .clone()
        .oneshot(with_header(get("/api/v1/config"), header::COOKIE, &cookie))
        .await
        .unwrap();
    assert_eq!(config.status(), StatusCode::OK);
    let body = text(config).await;
    let saved = app
        .clone()
        .oneshot(with_header(
            put_json("/api/v1/config", &body),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::OK);

    let issued = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/auth/token", ""),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(issued.status(), StatusCode::OK);

    let revoked = app
        .clone()
        .oneshot(with_header(
            delete("/api/v1/auth/token"),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(revoked.status(), StatusCode::NO_CONTENT);

    let changed = app
        .clone()
        .oneshot(with_header(
            post_json(
                "/api/v1/auth/password",
                &format!(r#"{{"current":"{PASSWORD}","new":"replacement-password"}}"#),
            ),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(changed.status(), StatusCode::NO_CONTENT);

    let logout = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/auth/logout", ""),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn error_codes_match_the_contract() {
    let (_dir, app, token) = authed_router();
    let cookie = login(&app, PASSWORD).await;

    let required = app.clone().oneshot(get("/api/v1/status")).await.unwrap();
    assert_eq!(required.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json(required).await["error"]["code"], "auth.required");

    let invalid = app
        .clone()
        .oneshot(post_json(
            "/api/v1/auth/login",
            r#"{"password":"not-the-password"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json(invalid).await["error"]["code"], "auth.invalid");

    let session = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/auth/logout", ""),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(session.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        json(session).await["error"]["code"],
        "auth.session_required"
    );

    let (_empty, locked) = router_with(|_| {});
    let no_password = locked
        .oneshot(post_json(
            "/api/v1/auth/login",
            r#"{"password":"long-enough"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(no_password.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(no_password).await["error"]["code"], "auth.no_password");

    let missing = app
        .clone()
        .oneshot(get("/api/v1/does-not-exist"))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert_eq!(json(missing).await["error"]["code"], "route.not_found");

    let wrong_method = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/status", ""),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(wrong_method.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        json(wrong_method).await["error"]["code"],
        "route.method_not_allowed"
    );

    let bad_json = app
        .clone()
        .oneshot(with_header(
            put_json("/api/v1/config", "{"),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(bad_json.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(bad_json).await["error"]["code"], "input.invalid");

    let unknown_key = app
        .clone()
        .oneshot(with_header(
            put_json("/api/v1/config", r#"{"proxy":{"lissten":"127.0.0.1:1"}}"#),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(unknown_key.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(unknown_key).await["error"]["code"], "input.invalid");

    let mut invalid = Config::default();
    invalid.dns.upstream_timeout_ms = 0;
    let invalid_body = serde_json::to_string(&invalid).unwrap();
    let invalid_put = app
        .clone()
        .oneshot(with_header(
            put_json("/api/v1/config", &invalid_body),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(invalid_put.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(invalid_put).await["error"]["code"], "input.invalid");

    let empty_domain = app
        .clone()
        .oneshot(with_header(
            post_json(
                "/api/v1/domains",
                r#"{"list":"blocked","action":"add","domain":"  "}"#,
            ),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(empty_domain.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(empty_domain).await["error"]["code"], "input.invalid");

    let huge = "x".repeat(crate::config::API_BODY_LIMIT + 10);
    let too_large = app
        .clone()
        .oneshot(with_header(
            put_json("/api/v1/config", &huge),
            header::COOKIE,
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(too_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(json(too_large).await["error"]["code"], "input.too_large");

    let (_dir, locked_app, _) = authed_router();
    for _ in 0..5 {
        let _ = locked_app
            .clone()
            .oneshot(post_json(
                "/api/v1/auth/login",
                r#"{"password":"not-the-password"}"#,
            ))
            .await
            .unwrap();
    }
    let limited = locked_app
        .oneshot(post_json(
            "/api/v1/auth/login",
            r#"{"password":"not-the-password"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(json(limited).await["error"]["code"], "rate.limited");
}

#[tokio::test]
async fn status_includes_resource_library() {
    let (_dir, app, token) = authed_router();
    let response = app
        .oneshot(with_header(
            get("/api/v1/status"),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json(response).await;
    assert!(body.get("resource_library").is_some());
    assert!(body["resource_library"].is_null());
    assert_eq!(body["filter_lists"][0]["trusted"], true);
    assert_eq!(body["filter_lists"][3]["trusted"], false);
    assert_eq!(body["dns_lists"][0]["trusted"], false);
}

#[test]
fn routes_table_matches_api_docs() {
    let docs = include_str!("../../../docs/api.md");
    for (method, path, _) in ROUTES {
        assert!(
            docs.contains(&format!("`{method} {path}`")),
            "docs/api.md is missing {method} {path}"
        );
    }
    let _ = (Method::GET, Request::<()>::builder(), with_peer);
}
