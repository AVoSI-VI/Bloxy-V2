use super::testkit::{boot_proxy, proxy_exchange, Origin};

fn padded_html(inner: &str) -> String {
    format!(
        "<html><head></head><body>{inner}{}</body></html>",
        "x".repeat(1200)
    )
}

fn html_response(body: &str, extra_headers: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn generic_rule_hides_a_class_present_in_the_page() {
    let origin =
        Origin::html("<html><head></head><body><div class=\"bloxy-test-ad\">x</div></body></html>")
            .await;
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["##.bloxy-test-ad".into()];
        config.filtering.lists.clear();
    })
    .await;
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(response.contains("bloxy-cosmetic"), "{response}");
    assert!(response.contains(".bloxy-test-ad"), "{response}");
}

#[tokio::test]
async fn page_without_the_class_gets_no_generic_rule() {
    let origin =
        Origin::html("<html><head></head><body><div class=\"content\">x</div></body></html>").await;
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["##.bloxy-test-ad".into()];
        config.filtering.lists.clear();
    })
    .await;
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(!response.contains("bloxy-cosmetic"), "{response}");
    assert!(response.contains("class=\"content\""), "{response}");
}

#[tokio::test]
async fn rewritten_page_is_brotli_when_the_client_accepts_br() {
    let page = padded_html("<div class=\"ad\">x</div>");
    let origin = Origin::scripted("127.0.0.1:0", {
        let page = page.clone();
        move |_request| html_response(&page, "")
    })
    .await;
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["##.ad".into()];
        config.filtering.lists.clear();
    })
    .await;
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nAccept-Encoding: gzip, br\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    let lower = response.to_ascii_lowercase();
    assert!(lower.contains("content-encoding: br"), "{response}");
    assert!(lower.contains("vary:"), "{response}");
    assert!(lower.contains("accept-encoding"), "{response}");
    assert!(content_length(&response) > 0, "{response}");
}

#[tokio::test]
async fn rewritten_page_is_gzip_when_the_client_accepts_only_gzip() {
    let page = padded_html("<div class=\"ad\">x</div>");
    let origin = Origin::scripted("127.0.0.1:0", {
        let page = page.clone();
        move |_request| html_response(&page, "")
    })
    .await;
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["##.ad".into()];
        config.filtering.lists.clear();
    })
    .await;
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    let lower = response.to_ascii_lowercase();
    assert!(lower.contains("content-encoding: gzip"), "{response}");
    assert!(content_length(&response) > 0, "{response}");
}

#[tokio::test]
async fn rewritten_page_is_plain_when_the_client_accepts_neither() {
    let page = padded_html("<div class=\"ad\">x</div>");
    let origin = Origin::scripted("127.0.0.1:0", {
        let page = page.clone();
        move |_request| html_response(&page, "")
    })
    .await;
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["##.ad".into()];
        config.filtering.lists.clear();
    })
    .await;
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    let lower = response.to_ascii_lowercase();
    assert!(!lower.contains("content-encoding:"), "{response}");
    assert!(response.contains("bloxy-cosmetic"), "{response}");
    let length = content_length(&response);
    let body = response.split("\r\n\r\n").nth(1).unwrap_or("");
    assert_eq!(body.len(), length);
}

#[tokio::test]
async fn pinned_passthrough_is_decoded_when_the_client_cannot_accept_gzip() {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    use std::io::Write;
    encoder.write_all(b"plain-body").unwrap();
    let compressed = encoder.finish().unwrap();
    let origin = gzip_plain_origin(compressed).await;
    let proxy = boot_proxy(|config| {
        config.filtering.lists.clear();
        config.filtering.cosmetic_filtering = true;
    })
    .await;
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(response.contains("plain-body"), "{response}");
    assert!(
        !response
            .to_ascii_lowercase()
            .contains("content-encoding: gzip"),
        "{response}"
    );
}

#[tokio::test]
async fn bad_referer_still_blocks_a_listed_host() {
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["||ads.example.com^".into()];
        config.filtering.lists.clear();
    })
    .await;
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        "GET http://ads.example.com/banner.png HTTP/1.1\r\nHost: ads.example.com\r\nReferer: not a url\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected filter block, got {response}"
    );
}

async fn gzip_plain_origin(compressed: Vec<u8>) -> Origin {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let compressed = compressed.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let _ = stream.read(&mut buf).await;
                let mut response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    compressed.len()
                )
                .into_bytes();
                response.extend_from_slice(&compressed);
                let _ = stream.write_all(&response).await;
            });
        }
    });
    Origin {
        addr,
        accepts: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
    }
}

#[tokio::test]
async fn scriptlet_rule_injects_an_escaped_script_and_hashes_it() {
    let origin = Origin::html("<html><head></head><body>ok</body></html>").await;
    let mut entries = vec![
        serde_json::json!({
            "name": "bloxy-dep.js",
            "kind": { "mime": "application/javascript" },
            "content": base64_of("function bloxyDep() {\n  return 1;\n}\n"),
        }),
        serde_json::json!({
            "name": "bloxy-main.js",
            "kind": { "mime": "application/javascript" },
            "content": base64_of("function bloxyMain(value) {\n  return \"</script>\" + bloxyDep() + value;\n}\n"),
            "dependencies": ["bloxy-dep.js"],
        }),
    ];
    for index in 0..48 {
        entries.push(serde_json::json!({
            "name": format!("bloxy-pad-{index}.js"),
            "kind": { "mime": "application/javascript" },
            "content": base64_of("function bloxyPad() {}\n"),
        }));
    }
    let library = serde_json::Value::Array(entries).to_string();
    let url = "https://example.test/resources.json";
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["127.0.0.1##+js(bloxy-main, 2)".into()];
        config.filtering.lists.clear();
        config.filtering.resources_url = Some(url.into());
    })
    .await;
    proxy
        .state
        .store
        .write_list(url, library.as_bytes())
        .unwrap();
    proxy.state.reload().await;
    let response = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(response.contains("bloxy-scriptlets"), "{response}");
    assert!(response.contains("\\x3C/script>"), "{response}");
    assert!(response.contains("bloxyMain"), "{response}");
}

fn base64_of(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

fn content_length(response: &str) -> usize {
    response
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("content-length:"))
        .and_then(|line| line.split(':').nth(1))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0)
}
