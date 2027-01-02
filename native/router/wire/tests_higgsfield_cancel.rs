use super::{Model, cancel};
use crate::{compat::value::json as cjson, config::PinnedConnection};
use serde_json::json;
use std::{collections::HashMap, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_util::sync::CancellationToken;

fn model(engine: &str) -> Model {
    Model {
        provider: "higgsfield".into(),
        id: "higgsfield/cinema-studio/4.0".into(),
        name: "Cinema Studio".into(),
        modes: vec!["text-to-video".into()],
        engine: engine.into(),
        limits: json!({}),
        note: None,
    }
}

#[tokio::test]
async fn higgsfield_cancel_requires_documented_empty_acceptance() {
    for (status, body, expected_status) in [
        ("202 Accepted", "", None),
        ("202 Accepted", "{}", None),
        ("200 OK", "", None),
        ("400 Bad Request", "", Some(400)),
        ("401 Unauthorized", "", Some(401)),
        ("404 Not Found", "", Some(404)),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let pinned = PinnedConnection::from_test(
            cjson!({"baseUrl":base,"allowLocalHttp":true,"allowInsecureLocalhost":true}),
            HashMap::from([("Authorization".into(), "Key fixture-id:fixture-secret".into())]),
        );
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let byte = stream.read_u8().await.unwrap();
                request.push(byte);
                assert!(request.len() < 8192);
            }
            let head = String::from_utf8(request).unwrap();
            assert!(head.starts_with("POST /requests/hf1/cancel HTTP/1.1\r\n"));
            let lower = head.to_ascii_lowercase();
            assert!(lower.contains("\r\nauthorization: key fixture-id:fixture-secret\r\n"));
            assert!(!lower.contains("\r\ntransfer-encoding:"));
            assert!(
                !lower.contains("\r\ncontent-length:")
                    || lower.contains("\r\ncontent-length: 0\r\n")
            );
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        let handle = json!({"kind":"generator","engine":"higgsfield","id":"hf1","detail":{}});
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            cancel(&model("higgsfield"), &handle, &pinned, &CancellationToken::new()),
        )
        .await
        .unwrap();
        if status == "202 Accepted" && body.is_empty() {
            let report = result.unwrap();
            assert_eq!(report["upstream_cancellation"], "requested");
            assert_eq!(report["refund_verified"], false);
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.http_status, expected_status);
            if expected_status.is_none() {
                assert_eq!(error.code, "invalid_response");
            }
        }
        tokio::time::timeout(Duration::from_secs(5), server)
            .await
            .unwrap()
            .unwrap();
    }
}

#[tokio::test]
async fn cancel_unsupported_or_invalid_handle_never_connects() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let pinned = PinnedConnection::from_test(
        cjson!({"baseUrl":base,"allowLocalHttp":true,"allowInsecureLocalhost":true}),
        HashMap::new(),
    );
    let token = CancellationToken::new();
    let unsupported = json!({"kind":"generator","engine":"other","id":"hf1"});
    let result = tokio::time::timeout(
        Duration::from_secs(1),
        cancel(&model("other"), &unsupported, &pinned, &token),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(result["upstream_cancellation"], "not_supported");
    for invalid in [
        json!({"kind":"generator","engine":"other","id":"hf1"}),
        json!({"kind":"generator","engine":"higgsfield","id":""}),
    ] {
        assert!(
            tokio::time::timeout(
                Duration::from_secs(1),
                cancel(&model("higgsfield"), &invalid, &pinned, &token),
            )
            .await
            .unwrap()
            .is_err()
        );
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}
