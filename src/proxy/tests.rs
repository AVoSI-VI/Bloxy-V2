use super::testkit::{allow_ports, boot_proxy, proxy_request, Origin};

#[tokio::test]
async fn loopback_destination_is_forbidden() {
    let proxy = boot_proxy(|_| {}).await;
    proxy.state.proxy_policy().set_allow_loopback(false);
    let response = proxy_request(
        proxy.addr,
        "GET http://127.0.0.1:9/ HTTP/1.1\r\nHost: 127.0.0.1:9\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected 403, got {response}"
    );
    let events = proxy.state.stats.recent(10);
    assert!(events
        .iter()
        .any(|event| event.reason == "destination policy"));
}

#[tokio::test]
async fn metadata_destination_is_forbidden() {
    let proxy = boot_proxy(|_| {}).await;
    let response = proxy_request(
        proxy.addr,
        "GET http://169.254.169.254/ HTTP/1.1\r\nHost: 169.254.169.254\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected 403, got {response}"
    );
}

#[tokio::test]
async fn looped_via_token_is_508() {
    let origin = Origin::http("ok").await;
    let proxy = boot_proxy(|_| {}).await;
    let request = format!(
        "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nVia: 1.1 {}\r\nConnection: close\r\n\r\n",
        origin.addr, origin.addr, proxy.state.via_token
    );
    let response = proxy_request(proxy.addr, &request).await;
    assert!(
        response.starts_with("HTTP/1.1 508"),
        "expected 508, got {response}"
    );
}

#[tokio::test]
async fn local_origin_is_reachable_when_loopback_is_allowed() {
    let origin = Origin::http("hello-origin").await;
    let proxy = boot_proxy(|_| {}).await;
    let request = format!(
        "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        origin.addr, origin.addr
    );
    let response = proxy_request(proxy.addr, &request).await;
    assert!(
        response.contains("hello-origin"),
        "expected origin body, got {response}"
    );
}

#[tokio::test]
async fn connect_to_link_local_is_forbidden_before_200() {
    let proxy = boot_proxy(|_| {}).await;
    let response = proxy_request(
        proxy.addr,
        "CONNECT 169.254.169.254:443 HTTP/1.1\r\nHost: 169.254.169.254:443\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected 403, got {response}"
    );
}

#[tokio::test]
async fn connect_to_loopback_is_forbidden_without_the_test_switch() {
    let proxy = boot_proxy(|config| allow_ports(config, &[9])).await;
    proxy.state.proxy_policy().set_allow_loopback(false);
    let response = proxy_request(
        proxy.addr,
        "CONNECT 127.0.0.1:9 HTTP/1.1\r\nHost: 127.0.0.1:9\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected 403, got {response}"
    );
    let events = proxy.state.stats.recent(10);
    assert!(events
        .iter()
        .any(|event| event.reason == "destination policy"));
}
