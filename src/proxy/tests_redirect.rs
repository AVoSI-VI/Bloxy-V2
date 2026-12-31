use super::testkit::{allow_ports, boot_proxy, proxy_exchange, proxy_request, Origin};
use crate::filter::resources_tests::fixture_library;

const LIBRARY_URL: &str = "https://example.test/resources.json";

fn padded_library() -> String {
    let mut entries: Vec<serde_json::Value> =
        serde_json::from_str(&fixture_library()).expect("fixture JSON");
    for index in 0..48 {
        entries.push(serde_json::json!({
            "name": format!("bloxy-pad-{index}.js"),
            "kind": { "mime": "application/javascript" },
            "content": base64_of("function bloxyPad() {}\n"),
        }));
    }
    serde_json::Value::Array(entries).to_string()
}

fn base64_of(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

async fn boot_with_library(
    configure: impl FnOnce(&mut crate::config::Config),
) -> crate::proxy::testkit::Proxy {
    let proxy = boot_proxy(|config| {
        config.filtering.lists.clear();
        config.filtering.resources_url = Some(LIBRARY_URL.into());
        configure(config);
    })
    .await;
    proxy
        .state
        .store
        .write_list(LIBRARY_URL, padded_library().as_bytes())
        .unwrap();
    proxy.state.reload().await;
    proxy
}

#[tokio::test]
async fn redirect_rule_serves_the_replacement() {
    let origin = Origin::http("origin-should-not-run").await;
    let proxy = boot_with_library(|config| {
        config.filtering.custom_rules =
            vec![format!("||{}^$script,redirect=noop.js", origin.addr.ip())];
    })
    .await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ads.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(
        response
            .to_ascii_lowercase()
            .contains("content-type: application/javascript"),
        "{response}"
    );
    assert!(response.contains("// bloxy noop redirect"), "{response}");
    assert!(
        response
            .to_ascii_lowercase()
            .contains("cache-control: no-store"),
        "{response}"
    );
    assert!(
        !response
            .to_ascii_lowercase()
            .contains("access-control-allow-origin"),
        "{response}"
    );
    assert_eq!(origin.accepts.load(std::sync::atomic::Ordering::SeqCst), 0);
    let events = proxy.state.stats.recent(10);
    assert!(
        events
            .iter()
            .any(|event| event.reason.contains("noop.js")
                && event.reason.contains("redirect=noop.js")),
        "{events:?}"
    );
}

#[tokio::test]
async fn redirect_echoes_a_present_origin() {
    let origin = Origin::http("nope").await;
    let proxy = boot_with_library(|config| {
        config.filtering.custom_rules =
            vec![format!("||{}^$script,redirect=noop.js", origin.addr.ip())];
    })
    .await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ads.js HTTP/1.1\r\nHost: {}\r\nOrigin: https://news.example\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    let lower = response.to_ascii_lowercase();
    assert!(
        lower.contains("access-control-allow-origin: https://news.example"),
        "{response}"
    );
    assert!(
        lower.contains("access-control-allow-credentials: true"),
        "{response}"
    );
}

#[tokio::test]
async fn redirect_head_has_an_empty_body() {
    let origin = Origin::http("nope").await;
    let proxy = boot_with_library(|config| {
        config.filtering.custom_rules =
            vec![format!("||{}^$script,redirect=noop.js", origin.addr.ip())];
    })
    .await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "HEAD http://{}/ads.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(
        response.to_ascii_lowercase().contains("content-length: 23"),
        "{response}"
    );
    let body = response.split("\r\n\r\n").nth(1).unwrap_or("");
    assert!(body.is_empty(), "{response}");
}

#[tokio::test]
async fn missing_redirect_resource_still_blocks() {
    let origin = Origin::http("nope").await;
    let proxy = boot_with_library(|config| {
        config.filtering.custom_rules = vec![format!(
            "||{}^$script,redirect=missing.js",
            origin.addr.ip()
        )];
    })
    .await;
    let response = proxy_request(
        proxy.addr,
        &format!(
            "GET http://{}/ads.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
    assert!(response.contains("filter list"), "{response}");
}

#[tokio::test]
async fn tunnelled_connect_redirect_is_forbidden() {
    let origin = Origin::http("secret").await;
    let port = origin.addr.port();
    let proxy = boot_with_library(|config| {
        allow_ports(config, &[port]);
        config.proxy.mitm_enabled = false;
        config.filtering.custom_rules = vec!["||127.0.0.1^$redirect=noop.js".into()];
    })
    .await;
    let response = proxy_request(
        proxy.addr,
        &format!(
            "CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        ),
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
}

#[tokio::test]
async fn csp_header_is_added_on_a_document_and_not_on_a_script() {
    let origin = Origin::scripted("127.0.0.1:0", |request| {
        if request.contains("/ads.js") {
            "HTTP/1.1 200 OK\r\nContent-Type: application/javascript\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into()
        } else {
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 13\r\nConnection: close\r\n\r\n<html></html>".into()
        }
    })
    .await;
    let proxy = boot_with_library(|config| {
        config.filtering.custom_rules =
            vec![format!("||{}^$csp=script-src 'none'", origin.addr.ip())];
        config.filtering.cosmetic_filtering = false;
    })
    .await;
    let document = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(
        document
            .to_ascii_lowercase()
            .contains("content-security-policy: script-src 'none'"),
        "{document}"
    );
    let script = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ads.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(
        !script
            .to_ascii_lowercase()
            .contains("content-security-policy:"),
        "{script}"
    );
}

#[tokio::test]
async fn csp_exception_removes_the_added_header() {
    let origin = Origin::html("<html><head></head><body>ok</body></html>").await;
    let proxy = boot_with_library(|config| {
        config.filtering.custom_rules = vec![
            format!("||{}^$csp=script-src 'none'", origin.addr.ip()),
            format!("@@||{}^$csp", origin.addr.ip()),
        ];
        config.filtering.cosmetic_filtering = false;
    })
    .await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(
        !response
            .to_ascii_lowercase()
            .contains("content-security-policy:"),
        "{response}"
    );
}

#[tokio::test]
async fn added_csp_still_allows_injected_blocks_by_hash() {
    let origin =
        Origin::html("<html><head></head><body><div class=\"ad\">x</div></body></html>").await;
    let proxy = boot_with_library(|config| {
        config.filtering.custom_rules = vec![
            format!("||{}^$csp=script-src 'none'", origin.addr.ip()),
            "127.0.0.1##.ad".into(),
            "127.0.0.1##+js(bloxy-main, 2)".into(),
        ];
        config.filtering.cosmetic_filtering = true;
    })
    .await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    let lower = response.to_ascii_lowercase();
    assert!(lower.contains("content-security-policy:"), "{response}");
    assert!(lower.contains("script-src"), "{response}");
    assert!(lower.contains("'sha256-"), "{response}");
    assert!(response.contains("bloxy-cosmetic"), "{response}");
    assert!(response.contains("bloxy-scriptlets"), "{response}");
}
