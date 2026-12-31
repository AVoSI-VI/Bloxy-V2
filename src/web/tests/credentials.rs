use std::time::{Duration, Instant};

use axum::http::{header, StatusCode};
use tower::ServiceExt;

use crate::web::testkit::{
    delete, get, login, post_json, router_with, text, with_header, PASSWORD,
};

const REPLACEMENT: &str = "replacement-password";

#[tokio::test]
async fn credential_routes_keep_the_callers_session_and_reject_a_bearer() {
    let mut api_token = String::new();
    let (dir, app) = router_with(|paths| {
        crate::auth::cli::store_password(paths, PASSWORD).unwrap();
        api_token = crate::auth::cli::store_new_token(paths).unwrap();
    });

    let page = text(app.clone().oneshot(get("/")).await.unwrap()).await;
    assert!(page.contains("/auth.js"));
    assert!(page.contains("id=\"login\""));
    assert!(page.contains("data-panel=\"admin\""));
    let script = app.clone().oneshot(get("/auth.js")).await.unwrap();
    assert_eq!(script.status(), StatusCode::OK);

    let anonymous = app
        .clone()
        .oneshot(post_json(
            "/api/v1/auth/password",
            r#"{"current":"long-enough","new":"replacement-password"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    for request in [
        post_json(
            "/api/v1/auth/password",
            r#"{"current":"long-enough","new":"replacement-password"}"#,
        ),
        post_json("/api/v1/auth/token", ""),
        delete("/api/v1/auth/token"),
    ] {
        let response = app
            .clone()
            .oneshot(with_header(
                request,
                header::AUTHORIZATION,
                &format!("Bearer {api_token}"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    let first = login(&app, PASSWORD).await;
    let second = login(&app, PASSWORD).await;

    let started = Instant::now();
    let wrong = app
        .clone()
        .oneshot(with_header(
            post_json(
                "/api/v1/auth/password",
                r#"{"current":"not-the-password","new":"replacement-password"}"#,
            ),
            header::COOKIE,
            &first,
        ))
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    assert!(text(wrong).await.contains("invalid credentials"));
    assert!(started.elapsed() >= Duration::from_millis(400));

    let short = app
        .clone()
        .oneshot(with_header(
            post_json(
                "/api/v1/auth/password",
                r#"{"current":"long-enough","new":"short"}"#,
            ),
            header::COOKIE,
            &first,
        ))
        .await
        .unwrap();
    assert_eq!(short.status(), StatusCode::BAD_REQUEST);
    assert!(text(short).await.contains("at least 8"));

    let changed = app
        .clone()
        .oneshot(with_header(
            post_json(
                "/api/v1/auth/password",
                &format!(r#"{{"current":"{PASSWORD}","new":"{REPLACEMENT}"}}"#),
            ),
            header::COOKIE,
            &first,
        ))
        .await
        .unwrap();
    assert_eq!(changed.status(), StatusCode::NO_CONTENT);

    let dropped = app
        .clone()
        .oneshot(with_header(get("/api/v1/status"), header::COOKIE, &second))
        .await
        .unwrap();
    assert_eq!(dropped.status(), StatusCode::UNAUTHORIZED);
    let kept = app
        .clone()
        .oneshot(with_header(get("/api/v1/status"), header::COOKIE, &first))
        .await
        .unwrap();
    assert_eq!(kept.status(), StatusCode::OK);

    let stored = std::fs::read_to_string(dir.path().join("admin-auth.json")).unwrap();
    assert!(!stored.contains(PASSWORD));
    assert!(!stored.contains(REPLACEMENT));

    let issued = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/auth/token", ""),
            header::COOKIE,
            &first,
        ))
        .await
        .unwrap();
    assert_eq!(issued.status(), StatusCode::OK);
    let issued_body = text(issued).await;
    let token = issued_body
        .split('"')
        .find(|part| part.starts_with("bloxy_"))
        .unwrap()
        .to_string();
    let stored = std::fs::read_to_string(dir.path().join("admin-auth.json")).unwrap();
    assert!(!stored.contains(&token));
    assert!(!stored.contains(&api_token));

    let old_bearer = app
        .clone()
        .oneshot(with_header(
            get("/api/v1/status"),
            header::AUTHORIZATION,
            &format!("Bearer {api_token}"),
        ))
        .await
        .unwrap();
    assert_eq!(old_bearer.status(), StatusCode::UNAUTHORIZED);

    let new_bearer = app
        .clone()
        .oneshot(with_header(
            get("/api/v1/status"),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(new_bearer.status(), StatusCode::OK);

    let revoked = app
        .clone()
        .oneshot(with_header(
            delete("/api/v1/auth/token"),
            header::COOKIE,
            &first,
        ))
        .await
        .unwrap();
    assert_eq!(revoked.status(), StatusCode::NO_CONTENT);
    let after_revoke = app
        .clone()
        .oneshot(with_header(
            get("/api/v1/status"),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(after_revoke.status(), StatusCode::UNAUTHORIZED);
}
