use super::*;
use crate::{
    compat::value::json as cjson,
    router::wire::tests_prepare::{input_ref, prep, ref_item, req},
};
use serde_json::json;

fn response(status: u16, body: serde_json::Value) -> ApiResponse {
    ApiResponse {
        status,
        bytes: serde_json::to_vec(&body).unwrap(),
        mime: "application/json".into(),
        request_id: None,
    }
}

fn model() -> &'static Model {
    crate::router::catalog::get()
        .unwrap()
        .group("xai")
        .find(|m| m.id == "grok-imagine-image-2.0")
        .unwrap()
}

#[test]
fn opt_in_preserves_synchronous_default_and_uses_url_for_both_modes() {
    let row = model();
    let conn = cjson!({});
    assert!(super::super::controls(row).iter().any(|s| s == "deferred"));
    assert_eq!(
        super::super::control_specs(row)["deferred"]["type"],
        "boolean"
    );
    for params in [json!({}), json!({"deferred":false})] {
        let op = prep(
            row,
            &req("text-to-image", Some("p"), params, vec![]),
            &[],
            &conn,
        )
        .unwrap();
        assert_eq!(op.data()["response_format"], "b64_json");
    }
    let op = prep(
        row,
        &req("text-to-image", Some("p"), json!({"deferred":true}), vec![]),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(op.path, "images/generations");
    assert_eq!(op.data()["deferred"], true);
    assert_eq!(op.data()["response_format"], "url");

    let source = "https://example.invalid/source.png";
    let op = prep(
        row,
        &req(
            "image-to-image",
            Some("p"),
            json!({"deferred":true}),
            vec![input_ref(Kind::Image, "image", source)],
        ),
        &[ref_item(Kind::Image, "image", source)],
        &conn,
    )
    .unwrap();
    assert_eq!(op.path, "images/edits");
    assert_eq!(op.data()["image"]["url"], source);
    assert_eq!(op.data()["response_format"], "url");
    assert!(
        prep(
            row,
            &req("text-to-image", Some("p"), json!({"deferred":"true"}), vec![]),
            &[],
            &conn,
        )
        .is_err()
    );
    let relay = super::super::tests_prepare::model(
        "relay-fast",
        "grok-imagine-image-2.0",
        "relay-image",
        &["text-to-image"],
        json!({}),
    );
    assert!(
        prep(
            &relay,
            &req("text-to-image", Some("p"), json!({"deferred":true}), vec![]),
            &[],
            &conn,
        )
        .is_err()
    );
}

#[test]
fn exact_deferred_identity_terminal_states_and_url_only_artifacts() {
    const BASE: &str = "https://api.grok.com/v1";
    const ID: &str = "image-request";
    const URL: &str = "https://example.invalid/artifact.png";
    let row = model();
    let Outcome::Pending(handle) =
        submitted(row, &response(200, json!({"request_id":ID}))).unwrap()
    else {
        panic!("expected durable deferred handle");
    };
    assert_eq!(handle["id"], ID);
    assert_eq!(handle["detail"]["deferred"], true);
    assert!(
        submitted(row, &response(200, json!({"request_id":"../../other"}))).is_err()
    );
    let parse = |status, body| polled(row, ID, BASE, response(status, body), 1_000_000);
    assert!(matches!(
        parse(202, json!({"request_id":ID,"status":"pending"})).unwrap(),
        Outcome::Pending(_)
    ));
    let Outcome::Complete(items) = parse(
        200,
        json!({"request_id":ID,"status":"done","data":[{"url":URL}]}),
    )
    .unwrap() else {
        panic!("expected URL artifacts");
    };
    assert_eq!(items[0].url, URL);
    assert!(matches!(
        parse(200, json!({"request_id":ID,"status":"failed","error":{"code":"internal_error","message":"fixture"}})).unwrap(),
        Outcome::Failed("failed")
    ));
    for (status, body) in [
        (202, json!({"request_id":"other","status":"pending"})),
        (200, json!({"request_id":"other","status":"done","data":[{"url":URL}]})),
        (200, json!({"request_id":ID,"status":"pending"})),
        (202, json!({"request_id":ID,"status":"done","data":[{"url":URL}]})),
        (200, json!({"request_id":ID,"status":"done","data":[{"b64_json":"AA=="}]})),
        (200, json!({"request_id":ID,"status":"done","data":[{"url":"data:image/png;base64,AA=="}]})),
        (200, json!({"request_id":ID,"status":"done","data":[{"url":"http://example.invalid/a.png"}]})),
        (200, json!({"request_id":ID,"status":"done","data":[{"url":URL,"b64_json":"AA=="}]})),
        (200, json!({"request_id":ID,"status":"done","data":[{"url":URL}],"error":{"code":"internal_error","message":"fixture"}})),
        (200, json!({"request_id":ID,"status":"unknown","data":[{"url":URL}]})),
        (200, json!({"request_id":ID,"status":"done","data":[]})),
    ] {
        assert!(parse(status, body).is_err());
    }
}

#[tokio::test]
async fn deferred_submission_polls_only_original_pinned_request() {
    use crate::{config::snapshot_credentials, runtime_paths::RuntimePaths};
    use std::{collections::HashMap, path::PathBuf, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        time::timeout,
    };
    use tokio_util::sync::CancellationToken;

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const ID: &str = "image-42";
    const URL: &str = "https://example.invalid/final.png";
    let fixtures = [
        (
            "POST /v1/images/generations HTTP/1.1",
            "200 OK",
            json!({"request_id":ID}),
        ),
        (
            "GET /v1/images/image-42 HTTP/1.1",
            "202 Accepted",
            json!({"request_id":ID,"status":"pending"}),
        ),
        (
            "GET /v1/images/image-42 HTTP/1.1",
            "200 OK",
            json!({"request_id":ID,"status":"done","data":[{"url":URL}]}),
        ),
    ];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        for (line, status, result) in fixtures {
            let (mut stream, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(
                    timeout(Duration::from_secs(5), stream.read_u8())
                        .await
                        .unwrap()
                        .unwrap(),
                );
                assert!(head.len() < 8192);
            }
            let head = String::from_utf8(head).unwrap();
            assert_eq!(head.lines().next(), Some(line));
            assert!(
                head.to_ascii_lowercase()
                    .contains("\r\nauthorization: bearer fixture-only-key\r\n")
            );
            if line.starts_with("POST") {
                let len = head.lines().find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    key.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                }).unwrap();
                assert!((1..4096).contains(&len));
                let mut body = vec![0; len];
                timeout(Duration::from_secs(5), stream.read_exact(&mut body))
                    .await
                    .unwrap()
                    .unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["deferred"], true);
                assert_eq!(body["response_format"], "url");
            }
            let bytes = serde_json::to_vec(&result).unwrap();
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len(),
            );
            stream.write_all(reply.as_bytes()).await.unwrap();
            stream.write_all(&bytes).await.unwrap();
        }
    });
    let scratch = Scratch(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("grok-deferred-{}", uuid::Uuid::new_v4())),
    );
    std::fs::create_dir_all(&scratch.0).unwrap();
    let rt = RuntimePaths::new(&scratch.0).unwrap();
    let conn = cjson!({
        "baseUrl":base,
        "adapter":"generator",
        "auth":{"type":"bearer","apiKey":"fixture-only-key"},
        "allowLocalHttp":true,
        "allowInsecureLocalhost":true,
        "timeoutMs":5000
    });
    let pinned = snapshot_credentials(&conn, &HashMap::new(), &rt)
        .await
        .unwrap();
    let row = model();
    let request = req("text-to-image", Some("fixture"), json!({"deferred":true}), vec![]);
    let input = super::super::Input {
        model: row,
        request: &request,
        refs: &[],
        parameters: &request.parameters,
        connection: &conn,
    };
    let operation = input.prepare().unwrap();
    let cancel = CancellationToken::new();
    let Outcome::Pending(handle) = super::super::submit(
        &input, &pinned, operation, "local-id", 1_000_000, &cancel,
    )
    .await
    .unwrap() else {
        panic!("expected original deferred job");
    };
    assert_eq!(handle["id"], ID);
    assert!(matches!(
        super::super::poll(row, &handle, &pinned, 1_000_000, &cancel)
            .await
            .unwrap(),
        Outcome::Pending(_)
    ));
    let Outcome::Complete(items) = super::super::poll(
        row, &handle, &pinned, 1_000_000, &cancel,
    )
    .await
    .unwrap() else {
        panic!("expected final image URL")
    };
    assert_eq!(items[0].url, URL);
    timeout(Duration::from_secs(5), server).await.unwrap().unwrap();
}
