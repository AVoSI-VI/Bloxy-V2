use std::sync::Arc;
use std::time::Duration;

use axum::http::{header, StatusCode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tower::ServiceExt;

use crate::config::{Config, ListSource};
use crate::store::Store;
use crate::web::testkit::{
    get, login, post_json, put_json, router_with_state, text, with_header, PASSWORD,
};

async fn json(response: axum::response::Response) -> serde_json::Value {
    serde_json::from_str(&text(response).await).unwrap()
}

fn disable_lists(config: &mut Config) {
    for list in config
        .dns
        .blocklists
        .iter_mut()
        .chain(config.filtering.lists.iter_mut())
    {
        list.enabled = false;
    }
    config.filtering.resources_url = None;
}

fn authed() -> (
    Arc<crate::store::MemStore>,
    Arc<crate::state::AppState>,
    axum::Router,
    String,
) {
    let mut token = String::new();
    let (store, state, app) = router_with_state(|store| {
        crate::auth::set_password(store, PASSWORD).unwrap();
        token = crate::auth::issue_token(store).unwrap();
        let mut config = Config::default();
        disable_lists(&mut config);
        store.save_config(&config).unwrap();
    });
    (store, state, app, token)
}

async fn authed_get(app: &axum::Router, token: &str, path: &str) -> axum::response::Response {
    app.clone()
        .oneshot(with_header(
            get(path),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap()
}

#[tokio::test]
async fn get_and_put_config_round_trip() {
    let (_store, _state, app, token) = authed();
    let cookie = login(&app, PASSWORD).await;

    let got = app
        .clone()
        .oneshot(with_header(get("/api/v1/config"), header::COOKIE, &cookie))
        .await
        .unwrap();
    assert_eq!(got.status(), StatusCode::OK);
    let body = text(got).await;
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
    assert_eq!(json(saved).await["ok"], true);

    let reload = app
        .clone()
        .oneshot(with_header(
            post_json("/api/v1/reload", ""),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(reload.status(), StatusCode::OK);

    let events = authed_get(&app, &token, "/api/v1/events?limit=10").await;
    assert_eq!(events.status(), StatusCode::OK);
    assert!(json(events).await.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn fifty_concurrent_domain_adds_all_survive() {
    let (_store, _state, app, token) = authed();
    let mut tasks = Vec::new();
    for index in 0..50 {
        let app = app.clone();
        let token = token.clone();
        tasks.push(tokio::spawn(async move {
            let body =
                format!(r#"{{"list":"blocked","action":"add","domain":"d{index}.example"}}"#);
            app.oneshot(with_header(
                post_json("/api/v1/domains", &body),
                header::AUTHORIZATION,
                &format!("Bearer {token}"),
            ))
            .await
            .unwrap()
        }));
    }
    for task in tasks {
        let response = task.await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    let config = json(authed_get(&app, &token, "/api/v1/config").await).await;
    let domains = config["dns"]["blocked_domains"].as_array().unwrap();
    assert_eq!(domains.len(), 50);
    for index in 0..50 {
        let name = format!("d{index}.example");
        assert!(
            domains.iter().any(|value| value.as_str() == Some(&name)),
            "missing {name}"
        );
    }
}

#[tokio::test]
async fn rebuild_plan_matches_the_table() {
    let (_store, state, _app, _token) = authed();
    state.reload().await;
    state.reset_rebuild_counts();

    state
        .update_config(|config| config.admin.auth_required = false)
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (0, 0, 0));

    state
        .update_config(|config| config.dns.blocked_domains.push("ads.example".into()))
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (1, 0, 0));
    state.reset_rebuild_counts();

    state
        .update_config(|config| config.dns.allowed_domains.push("cdn.example".into()))
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (1, 0, 0));
    state.reset_rebuild_counts();

    state
        .update_config(|config| {
            config.dns.blocklists[0].name = "renamed".into();
        })
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (1, 0, 0));
    state.reset_rebuild_counts();

    state
        .update_config(|config| config.filtering.enabled = false)
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (0, 1, 0));
    state.reset_rebuild_counts();

    state
        .update_config(|config| {
            config.filtering.lists[0].name = "renamed-filter".into();
        })
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (0, 1, 0));
    state.reset_rebuild_counts();

    state
        .update_config(|config| config.filtering.custom_rules.push("||ads.example^".into()))
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (0, 1, 0));
    state.reset_rebuild_counts();

    state
        .update_config(|config| config.proxy.mitm_bypass.push("pinned.test".into()))
        .await
        .unwrap();
    assert_eq!(state.rebuild_counts(), (0, 0, 1));
}

#[tokio::test]
async fn invalid_domain_is_rejected_and_not_saved() {
    let (store, _state, app, token) = authed();
    let response = app
        .oneshot(with_header(
            post_json(
                "/api/v1/domains",
                r#"{"list":"blocked","action":"add","domain":"not a host"}"#,
            ),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(response).await["error"]["code"], "input.invalid");
    let saved = store.load_config().unwrap().unwrap();
    assert!(saved.dns.blocked_domains.is_empty());
}

#[tokio::test]
async fn duplicate_list_url_is_rejected() {
    let (_store, _state, app, token) = authed();
    let mut config = Config::default();
    disable_lists(&mut config);
    let duplicate = config.filtering.lists[0].clone();
    config.filtering.lists.push(duplicate);
    let response = app
        .oneshot(with_header(
            put_json("/api/v1/config", &serde_json::to_string(&config).unwrap()),
            header::AUTHORIZATION,
            &format!("Bearer {token}"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(response).await["error"]["code"], "input.invalid");
}

#[tokio::test]
async fn refresh_error_survives_a_later_config_save() {
    crate::testkit::install_crypto();
    let url = spawn_status_server(500, b"nope").await;
    let (_store, state, app, token) = {
        let url = url.clone();
        let mut token = String::new();
        let (store, state, app) = router_with_state(|store| {
            crate::auth::set_password(store, PASSWORD).unwrap();
            token = crate::auth::issue_token(store).unwrap();
            let mut config = Config::default();
            disable_lists(&mut config);
            config.dns.blocklists = vec![ListSource {
                name: "broken".into(),
                url: url.clone(),
                enabled: true,
            }];
            store.save_config(&config).unwrap();
        });
        (store, state, app, token)
    };

    state.refresh_lists().await;
    let status = json(authed_get(&app, &token, "/api/v1/status").await).await;
    let error = status["dns_lists"][0]["error"].as_str().unwrap_or("");
    assert!(!error.is_empty(), "refresh should record an error");

    state
        .update_config(|config| config.admin.auth_required = true)
        .await
        .unwrap();
    let status = json(authed_get(&app, &token, "/api/v1/status").await).await;
    assert_eq!(
        status["dns_lists"][0]["error"].as_str().unwrap_or(""),
        error
    );
}

#[tokio::test]
async fn list_body_over_the_cap_fails_without_reading_the_whole_stream() {
    crate::testkit::install_crypto();
    let url = spawn_hanging_body_server(2048).await;
    let store = Arc::new(crate::store::MemStore::new());
    let limits = crate::config::LimitsConfig {
        list_max_bytes: 1024,
        list_fetch_timeout_secs: 5,
        ..crate::config::LimitsConfig::default()
    };
    let http = crate::lists::client_for_tests(&limits);
    let sources = [ListSource {
        name: "huge".into(),
        url: url.clone(),
        enabled: true,
    }];

    let started = std::time::Instant::now();
    let statuses = tokio::time::timeout(
        Duration::from_secs(4),
        crate::lists::refresh(
            &http,
            store.clone(),
            &sources,
            &limits,
            &crate::net_guard::NetPolicy::allowing_loopback(Vec::new()),
        ),
    )
    .await
    .expect("refresh waited for the rest of the body");
    assert!(started.elapsed() < Duration::from_secs(4));
    let error = statuses[0].error.as_deref().unwrap_or("");
    assert!(
        error.contains("limit"),
        "expected a cap error, got {error:?}"
    );
    assert!(store.read_list(&url).unwrap().is_none());
}

async fn spawn_status_server(status: u16, body: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 1024];
                let _ = stream.read(&mut buf).await;
                let response = format!(
                    "HTTP/1.1 {status} ERR\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.write_all(body).await;
            });
        }
    });
    format!("http://{addr}/list.txt")
}

async fn spawn_hanging_body_server(sent: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let Ok((mut stream, _)) = listener.accept().await else {
            return;
        };
        let mut buf = vec![0u8; 1024];
        let _ = stream.read(&mut buf).await;
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n")
            .await;
        let _ = stream.write_all(&vec![b'a'; sent]).await;
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    format!("http://{addr}/list.txt")
}
