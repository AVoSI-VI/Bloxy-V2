use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::http::{header, StatusCode};
use tower::ServiceExt;

use crate::config::{LimitsConfig, MAX_PASSWORD_BYTES};
use crate::store::Store;
use crate::web::testkit::{
    get, login, post_json, router_with, router_with_state, text, with_header, with_peer_ip,
    PASSWORD,
};

async fn json(response: axum::response::Response) -> serde_json::Value {
    serde_json::from_str(&text(response).await).unwrap()
}

fn with_ip(
    request: axum::http::Request<axum::body::Body>,
    ip: IpAddr,
) -> axum::http::Request<axum::body::Body> {
    with_peer_ip(request, SocketAddr::new(ip, 40000))
}

#[tokio::test]
async fn password_set_on_the_store_is_live_and_a_later_token_keeps_it() {
    let (store, state, app) = router_with_state(|_| {});
    crate::auth::set_password(store.as_ref(), PASSWORD).unwrap();
    state.auth.expire_credentials_cache();

    let login = app
        .clone()
        .oneshot(post_json(
            "/api/v1/auth/login",
            &format!(r#"{{"password":"{PASSWORD}"}}"#),
        ))
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::NO_CONTENT);
    let cookie = login
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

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
    let stored = store.load_credentials().unwrap();
    assert!(stored.password_hash.is_some());
    assert!(stored.api_token_hash.is_some());

    let again = app
        .oneshot(post_json(
            "/api/v1/auth/login",
            &format!(r#"{{"password":"{PASSWORD}"}}"#),
        ))
        .await
        .unwrap();
    assert_eq!(again.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn twenty_parallel_wrong_logins_hash_at_most_the_lockout_limit() {
    let (_store, state, app) = router_with_state(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
        let mut config = crate::config::Config::default();
        // Keep the semaphore from turning a lockout race into `auth.busy`.
        config.limits.max_password_verifications = 8;
        store.save_config(&config).unwrap();
    });

    let mut tasks = Vec::new();
    for _ in 0..20 {
        let app = app.clone();
        tasks.push(tokio::spawn(async move {
            app.oneshot(post_json(
                "/api/v1/auth/login",
                r#"{"password":"not-the-password"}"#,
            ))
            .await
            .unwrap()
            .status()
        }));
    }

    let mut unauthorized = 0;
    let mut limited = 0;
    for task in tasks {
        match task.await.unwrap() {
            StatusCode::UNAUTHORIZED => unauthorized += 1,
            StatusCode::TOO_MANY_REQUESTS => limited += 1,
            other => panic!("unexpected status {other}"),
        }
    }
    assert_eq!(unauthorized, 5);
    assert_eq!(limited, 15);
    assert!(state.auth.verification_count() <= LimitsConfig::default().lockout_failures as usize);
}

#[tokio::test]
async fn a_full_verification_semaphore_is_busy() {
    let (_store, state, app) = router_with_state(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
    });
    let _held = state.auth.hold_verify_permits().await;
    let response = app
        .oneshot(post_json(
            "/api/v1/auth/login",
            &format!(r#"{{"password":"{PASSWORD}"}}"#),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json(response).await["error"]["code"], "auth.busy");
}

#[tokio::test]
async fn an_oversized_password_is_refused_without_hashing() {
    let (_store, state, app) = router_with_state(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
    });
    let password = "x".repeat(MAX_PASSWORD_BYTES + 1);
    let response = app
        .oneshot(post_json(
            "/api/v1/auth/login",
            &format!(r#"{{"password":"{password}"}}"#),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(state.auth.verification_count(), 0);
}

#[tokio::test]
async fn two_ipv6_addresses_in_one_slash_64_share_a_lockout_bucket() {
    let (_store, app) = router_with(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
    });
    let first = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 1, 0, 0, 0, 1));
    let second = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 1, 0, 0, 0, 2));

    for _ in 0..5 {
        let response = app
            .clone()
            .oneshot(with_ip(
                post_json("/api/v1/auth/login", r#"{"password":"not-the-password"}"#),
                first,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    let locked = app
        .oneshot(with_ip(
            post_json("/api/v1/auth/login", r#"{"password":"not-the-password"}"#),
            second,
        ))
        .await
        .unwrap();
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn auth_state_ignores_a_valid_bearer_token() {
    let mut token = String::new();
    let (_store, app) = router_with(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
        token = crate::auth::issue_token(store).unwrap();
    });
    let response = app
        .oneshot(with_header(
            get("/api/v1/auth/state"),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json(response).await;
    assert_eq!(body["authenticated"], false);
}

#[tokio::test]
async fn a_dead_cookie_does_not_hide_a_live_one() {
    let (_store, app) = router_with(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
    });
    let live = login(&app, PASSWORD).await;
    let response = app
        .oneshot(with_header(
            get("/api/v1/status"),
            header::COOKIE,
            &format!("bloxy_session=deaddead; {live}"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn security_headers_are_present_on_pages_and_api_routes() {
    let (_store, app) = router_with(|_| {});
    for path in ["/", "/api/v1/healthz"] {
        let response = app.clone().oneshot(get(path)).await.unwrap();
        let headers = response.headers();
        let csp = headers
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(csp.contains("default-src 'none'"));
        assert_eq!(
            headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
        assert_eq!(headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(headers.get(header::REFERRER_POLICY).unwrap(), "no-referrer");
        if path.starts_with("/api/") {
            assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");
        }
    }
}

#[tokio::test]
async fn api_host_must_be_allowed() {
    let (_store, app) = router_with(|_| {});
    let refused = app
        .clone()
        .oneshot(with_header(
            get("/api/v1/status"),
            header::HOST,
            "evil.example",
        ))
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(refused).await["error"]["code"], "host.not_allowed");

    let allowed = app
        .oneshot(with_header(
            get("/api/v1/status"),
            header::HOST,
            "127.0.0.1:8081",
        ))
        .await
        .unwrap();
    assert_eq!(allowed.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn tracker_cap_is_enforced() {
    let clock = Arc::new(crate::clock::ManualClock::new());
    let tracker = crate::auth::lockout::Tracker::new(clock, 5, Duration::from_secs(900), 2);
    for last in 1..=4 {
        let ip = IpAddr::V4(Ipv4Addr::new(192, 0, 2, last));
        tracker.begin(ip).unwrap();
        tracker.finish_failure(ip);
        assert!(tracker.tracked() <= 2);
    }
}
