use super::testkit::{allow_ports, boot_proxy, proxy_exchange, proxy_request, Origin};

#[tokio::test]
async fn connect_to_port_22_is_forbidden_by_default() {
    let proxy = boot_proxy(|_| {}).await;
    let response = proxy_request(
        proxy.addr,
        "CONNECT example.com:22 HTTP/1.1\r\nHost: example.com:22\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected 403, got {response}"
    );
    assert!(response.contains("CONNECT port"), "{response}");
}

#[tokio::test]
async fn tunnelled_connect_honours_the_filter_list() {
    let origin = Origin::http("secret").await;
    let port = origin.addr.port();
    let proxy = boot_proxy(|config| {
        allow_ports(config, &[port]);
        config.filtering.enabled = true;
        config.filtering.custom_rules = vec!["||127.0.0.1^".into()];
    })
    .await;
    proxy.state.reload().await;
    let request = format!(
        "CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    let response = proxy_request(proxy.addr, &request).await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected 403, got {response}"
    );
}

#[tokio::test]
async fn ipv6_literal_origin_is_reached_over_plain_http() {
    let origin = Origin::http_ipv6("hello-v6").await;
    let proxy = boot_proxy(|_| {}).await;
    let request = format!(
        "GET http://[::1]:{}/ HTTP/1.1\r\nHost: [::1]:{}\r\nConnection: close\r\n\r\n",
        origin.addr.port(),
        origin.addr.port()
    );
    let response = proxy_exchange(proxy.addr, &request).await;
    assert!(
        response.contains("hello-v6"),
        "expected IPv6 origin body, got {response}"
    );
}

#[tokio::test]
async fn mismatched_host_is_rewritten_to_the_target() {
    let origin = Origin::scripted("127.0.0.1:0", |request| {
        let host = request
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with("host:"))
            .unwrap_or("Host: missing");
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{host}",
            host.len()
        )
    })
    .await;
    let proxy = boot_proxy(|_| {}).await;
    let request = format!(
        "GET http://{}/ HTTP/1.1\r\nHost: evil.test\r\nConnection: close\r\n\r\n",
        origin.addr
    );
    let response = proxy_exchange(proxy.addr, &request).await;
    assert!(
        response.contains(&format!("Host: {}", origin.addr)),
        "origin saw {response}"
    );
    assert!(!response.to_ascii_lowercase().contains("host: evil.test"));
}

#[tokio::test]
async fn ipv6_literal_can_match_the_domain_blocklist() {
    let origin = Origin::http_ipv6("nope").await;
    let proxy = boot_proxy(|_| {}).await;
    proxy
        .state
        .update_config(|config| config.dns.blocked_domains.push("::1".into()))
        .await
        .unwrap();
    let request = format!(
        "GET http://[::1]:{}/ HTTP/1.1\r\nHost: [::1]:{}\r\nConnection: close\r\n\r\n",
        origin.addr.port(),
        origin.addr.port()
    );
    let response = proxy_request(proxy.addr, &request).await;
    assert!(
        response.starts_with("HTTP/1.1 403"),
        "expected 403, got {response}"
    );
}

#[tokio::test]
async fn rewritten_html_gets_a_weak_etag_and_loses_accept_ranges() {
    let origin =
        Origin::html("<html><head></head><body><div class=\"ad\">x</div></body></html>").await;
    let proxy = boot_proxy(|config| {
        config.filtering.enabled = true;
        config.filtering.cosmetic_filtering = true;
        config.filtering.custom_rules = vec!["127.0.0.1##.ad".into()];
        config.proxy.mitm_enabled = false;
    })
    .await;
    proxy.state.reload().await;
    let request = format!(
        "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
        origin.addr, origin.addr
    );
    let response = proxy_exchange(proxy.addr, &request).await;
    assert!(response.contains("bloxy-cosmetic"), "{response}");
    assert!(
        response.to_ascii_lowercase().contains("etag: w/"),
        "{response}"
    );
    assert!(
        !response.to_ascii_lowercase().contains("accept-ranges"),
        "{response}"
    );
}

#[tokio::test]
async fn head_html_is_not_rewritten() {
    let origin = Origin::scripted("127.0.0.1:0", |request| {
        if request.starts_with("HEAD ") {
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 42\r\nConnection: close\r\n\r\n".into()
        } else {
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 42\r\nConnection: close\r\n\r\n<html><head></head><body>hello-head</body></html>".into()
        }
    })
    .await;
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["127.0.0.1##.ad".into()];
    })
    .await;
    proxy.state.reload().await;
    let request = format!(
        "HEAD http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
        origin.addr, origin.addr
    );
    let response = proxy_exchange(proxy.addr, &request).await;
    assert!(response.contains("Content-Length: 42"), "{response}");
    assert!(!response.contains("bloxy-cosmetic"), "{response}");
}

#[tokio::test]
async fn handshake_counts_for_alternating_origins() {
    let first = Origin::keepalive("one").await;
    let second = Origin::keepalive("two").await;
    let proxy = boot_proxy(|_| {}).await;
    let mut stream = tokio::net::TcpStream::connect(proxy.addr).await.unwrap();
    for origin in [&first, &second, &first, &second] {
        let request = format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nConnection: keep-alive\r\n\r\n",
            origin.addr, origin.addr
        );
        tokio::io::AsyncWriteExt::write_all(&mut stream, request.as_bytes())
            .await
            .unwrap();
        let mut buf = vec![0u8; 512];
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            tokio::io::AsyncReadExt::read(&mut stream, &mut buf),
        )
        .await
        .unwrap()
        .unwrap();
    }
    let accepts = first.accepts.load(std::sync::atomic::Ordering::SeqCst)
        + second.accepts.load(std::sync::atomic::Ordering::SeqCst);
    eprintln!("B3 handshake accepts: {accepts}");
    assert!(accepts >= 2, "expected origin accepts, got {accepts}");
}

#[tokio::test]
async fn not_modified_and_partial_html_are_untouched() {
    let origin = Origin::scripted("127.0.0.1:0", |request| {
        if request.contains("Range:") {
            "HTTP/1.1 206 Partial Content\r\nContent-Type: text/html\r\nContent-Range: bytes 0-4/20\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello".into()
        } else {
            "HTTP/1.1 304 Not Modified\r\nContent-Type: text/html\r\nETag: \"abc\"\r\nConnection: close\r\n\r\n".into()
        }
    })
    .await;
    let proxy = boot_proxy(|config| {
        config.filtering.custom_rules = vec!["127.0.0.1##.ad".into()];
    })
    .await;
    proxy.state.reload().await;

    let not_modified = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(not_modified.starts_with("HTTP/1.1 304"), "{not_modified}");
    assert!(!not_modified.contains("bloxy-cosmetic"), "{not_modified}");

    let proxy = boot_proxy(|config| {
        config.filtering.cosmetic_filtering = false;
    })
    .await;
    let partial = proxy_exchange(
        proxy.addr,
        &format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nAccept: text/html\r\nRange: bytes=0-4\r\nConnection: close\r\n\r\n",
            origin.addr, origin.addr
        ),
    )
    .await;
    assert!(partial.starts_with("HTTP/1.1 206"), "{partial}");
    assert!(partial.contains("hello"), "{partial}");
    assert!(!partial.contains("bloxy-cosmetic"), "{partial}");
}

#[tokio::test]
async fn oversized_chunked_html_is_passed_through() {
    let page = format!(
        "<html><head></head><body>{}</body></html>",
        "a".repeat(70_000)
    );
    let origin = Origin::scripted("127.0.0.1:0", {
        let page = page.clone();
        move |_request| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{page}\r\n0\r\n\r\n",
                page.len()
            )
        }
    })
    .await;
    let proxy = boot_proxy(|config| {
        config.limits.max_buffered_body_bytes = 64 * 1024;
        config.filtering.custom_rules = vec!["127.0.0.1##.ad".into()];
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
    assert!(response.starts_with("HTTP/1.1 200"), "{response:.80}");
    assert!(response.contains(&"a".repeat(100)), "body missing");
    assert!(
        !response.contains("bloxy-cosmetic"),
        "oversized page was rewritten"
    );
}

#[tokio::test]
async fn slow_request_head_is_disconnected() {
    let proxy = boot_proxy(|config| {
        config.limits.proxy_header_timeout_secs = 1;
    })
    .await;
    let mut stream = tokio::net::TcpStream::connect(proxy.addr).await.unwrap();
    tokio::io::AsyncWriteExt::write_all(&mut stream, b"GET http://example.com/ HT")
        .await
        .unwrap();
    let mut buf = [0u8; 16];
    let read = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        tokio::io::AsyncReadExt::read(&mut stream, &mut buf),
    )
    .await
    .expect("header timeout should close the connection");
    match read {
        Ok(0) | Err(_) => {}
        Ok(n) => panic!("expected disconnect, read {n} bytes"),
    }
}

#[tokio::test]
async fn idle_connect_tunnel_closes() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (_stream, _) = listener.accept().await.unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    });
    let proxy = boot_proxy(|config| {
        allow_ports(config, &[port]);
        config.limits.proxy_tunnel_idle_secs = 1;
    })
    .await;
    let mut stream = tokio::net::TcpStream::connect(proxy.addr).await.unwrap();
    let request = format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    tokio::io::AsyncWriteExt::write_all(&mut stream, request.as_bytes())
        .await
        .unwrap();
    let mut buf = vec![0u8; 128];
    let n = tokio::io::AsyncReadExt::read(&mut stream, &mut buf)
        .await
        .unwrap();
    let head = String::from_utf8_lossy(&buf[..n]);
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    let closed = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        tokio::io::AsyncReadExt::read(&mut stream, &mut buf),
    )
    .await
    .expect("idle tunnel should close");
    match closed {
        Ok(0) | Err(_) => {}
        Ok(n) => panic!("expected tunnel close, read {n} bytes"),
    }
}

#[tokio::test]
async fn intercepted_ipv4_and_ipv6_origins_are_reached() {
    let v4 = Origin::https("127.0.0.1:0", "intercept-v4").await;
    let v6 = Origin::https("[::1]:0", "intercept-v6").await;
    let proxy = boot_proxy(|config| {
        config.proxy.mitm_enabled = true;
        allow_ports(config, &[v4.addr.port(), v6.addr.port()]);
    })
    .await;

    let v4_body = crate::proxy::testkit::intercept_get(&proxy, v4.addr, "127.0.0.1").await;
    assert!(v4_body.contains("intercept-v4"), "{v4_body}");

    let v6_body = crate::proxy::testkit::intercept_get(&proxy, v6.addr, "::1").await;
    assert!(v6_body.contains("intercept-v6"), "{v6_body}");
}

#[tokio::test]
async fn retry_runs_on_one_proxy_connection_after_origin_close() {
    let origin = Origin::scripted("127.0.0.1:0", {
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        move |_request| {
            let n = hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 1\r\nConnection: close\r\n\r\n{n}"
            )
        }
    })
    .await;
    let proxy = boot_proxy(|_| {}).await;
    let mut stream = tokio::net::TcpStream::connect(proxy.addr).await.unwrap();
    for expected in ["0", "1"] {
        let request = format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\nConnection: keep-alive\r\n\r\n",
            origin.addr, origin.addr
        );
        tokio::io::AsyncWriteExt::write_all(&mut stream, request.as_bytes())
            .await
            .unwrap();
        let mut buf = vec![0u8; 512];
        let n = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            tokio::io::AsyncReadExt::read(&mut stream, &mut buf),
        )
        .await
        .unwrap()
        .unwrap();
        let response = String::from_utf8_lossy(&buf[..n]);
        assert!(
            response.contains(expected),
            "expected {expected} in {response}"
        );
        assert!(
            !response.starts_with("HTTP/1.1 502"),
            "retry should hide the closed origin connection: {response}"
        );
    }
}
