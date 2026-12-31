use axum::http::{header, StatusCode};
use tower::ServiceExt;

use crate::config::Config;
use crate::web::testkit::{get, post_json, router_with, text, with_header, PASSWORD};

#[tokio::test]
async fn session_and_bearer_token_pass_the_gate() {
    let mut api_token = String::new();
    let (_dir, app) = router_with(|paths| {
        crate::auth::cli::store_password(paths, PASSWORD).unwrap();
        api_token = crate::auth::cli::store_new_token(paths).unwrap();
    });

    let page = app.clone().oneshot(get("/")).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let ca = app.clone().oneshot(get("/ca.crt")).await.unwrap();
    assert_eq!(ca.status(), StatusCode::OK);

    let status = app.clone().oneshot(get("/api/v1/status")).await.unwrap();
    assert_eq!(status.status(), StatusCode::UNAUTHORIZED);
    assert!(text(status).await.contains("authentication required"));

    let missing = app
        .clone()
        .oneshot(get("/api/v1/does-not-exist"))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let state = app
        .clone()
        .oneshot(get("/api/v1/auth/state"))
        .await
        .unwrap();
    assert_eq!(state.status(), StatusCode::OK);
    let state_body = text(state).await;
    assert!(state_body.contains("\"password_set\":true"));
    assert!(state_body.contains("\"authenticated\":false"));

    let wrong = app
        .clone()
        .oneshot(post_json(
            "/api/v1/auth/login",
            r#"{"password":"not-the-password"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);

    let login = app
        .clone()
        .oneshot(post_json(
            "/api/v1/auth/login",
            &format!(r#"{{"password":"{PASSWORD}"}}"#),
        ))
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::NO_CONTENT);
    let set_cookie = login
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.starts_with("bloxy_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(!set_cookie.contains("Secure"));
    let cookie = set_cookie.split(';').next().unwrap().to_string();

    let authed = app
        .clone()
        .oneshot(with_header(get("/api/v1/status"), header::COOKIE, &cookie))
        .await
        .unwrap();
    assert_eq!(authed.status(), StatusCode::OK);

    let bearer_logout = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/auth/logout", ""),
            header::AUTHORIZATION,
            &format!("Bearer {api_token}"),
        ))
        .await
        .unwrap();
    assert_eq!(bearer_logout.status(), StatusCode::FORBIDDEN);

    let bearer = app
        .clone()
        .oneshot(with_header(
            get("/api/v1/status"),
            header::AUTHORIZATION,
            &format!("Bearer {api_token}"),
        ))
        .await
        .unwrap();
    assert_eq!(bearer.status(), StatusCode::OK);

    let wrong_token = app
        .clone()
        .oneshot(with_header(
            get("/api/v1/status"),
            header::AUTHORIZATION,
            "Bearer bloxy_wrong",
        ))
        .await
        .unwrap();
    assert_eq!(wrong_token.status(), StatusCode::UNAUTHORIZED);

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
    let cleared = logout
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(cleared.contains("Max-Age=0"));

    let after = app
        .clone()
        .oneshot(with_header(get("/api/v1/status"), header::COOKIE, &cookie))
        .await
        .unwrap();
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn auth_required_off_lets_status_through() {
    let (_dir, app) = router_with(|paths| {
        paths.ensure().unwrap();
        let mut config = Config::default();
        config.admin.auth_required = false;
        config.save(&paths.config()).unwrap();
    });

    let status = app.oneshot(get("/api/v1/status")).await.unwrap();
    assert_eq!(status.status(), StatusCode::OK);
}

#[tokio::test]
async fn login_without_a_password_is_forbidden() {
    let (_dir, app) = router_with(|_| {});

    let login = app
        .oneshot(post_json(
            "/api/v1/auth/login",
            r#"{"password":"long-enough"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::FORBIDDEN);
    assert!(text(login).await.contains("no admin password is set"));
}

#[tokio::test]
async fn tls_enabled_marks_the_session_cookie_secure() {
    let (_dir, app) = router_with(|paths| {
        crate::auth::cli::store_password(paths, PASSWORD).unwrap();
        paths.ensure().unwrap();
        let mut config = Config::default();
        config.admin.tls_enabled = true;
        config.save(&paths.config()).unwrap();
    });

    let state = text(
        app.clone()
            .oneshot(get("/api/v1/auth/state"))
            .await
            .unwrap(),
    )
    .await;
    assert!(state.contains("\"tls\":true"));

    let login = app
        .clone()
        .oneshot(post_json(
            "/api/v1/auth/login",
            &format!(r#"{{"password":"{PASSWORD}"}}"#),
        ))
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::NO_CONTENT);
    let set_cookie = login
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(set_cookie.contains("Secure"));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));

    let cookie = set_cookie.split(';').next().unwrap();
    let logout = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/auth/logout", ""),
            header::COOKIE,
            cookie,
        ))
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::NO_CONTENT);
    let cleared = logout
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(cleared.contains("Secure"));
    assert!(cleared.contains("Max-Age=0"));
}
