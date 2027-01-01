use super::{
    Input, Outcome, poll, replies, submit,
    tests_prepare::{input_ref, png_data, prep, ref_item, req},
};
use crate::{
    compat::value::json as cjson,
    config::snapshot_credentials,
    media::Kind,
    router::catalog,
    runtime_paths::RuntimePaths,
};
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

const TEXT_ID: &str = "meta/muse-image-2.0/text-to-image";
const EDIT_ID: &str = "meta/muse-image-2.0/edit";
const FIRST: &str = "https://example.invalid/first.png";
const SECOND: &str = "https://example.invalid/second.png";
const RESULT: &str = "https://example.invalid/result.png";

#[test]
fn muse_image_uses_exact_modes_and_documented_controls() {
    let catalog = catalog::get().unwrap();
    let text = catalog.model("higgsfield", TEXT_ID).unwrap();
    let edit = catalog.model("higgsfield", EDIT_ID).unwrap();
    assert!(text.require("text-to-image").is_ok());
    assert!(text.require("image-to-image").is_err());
    assert!(edit.require("image-to-image").is_ok());
    assert!(edit.require("text-to-image").is_err());
    let conn = cjson!({});
    let request = req(
        "text-to-image",
        Some("Lantern"),
        json!({"resolution":"1k","aspect_ratio":"4:5"}),
        vec![],
    );
    let op = prep(text, &request, &[], &conn).unwrap();
    assert_eq!(op.path, TEXT_ID);
    assert_eq!(
        op.data(),
        &json!({"prompt":"Lantern","resolution":"1k","aspect_ratio":"4:5"})
    );
    assert!(!op.multipart);
    let request = req(
        "image-to-image",
        Some("Change color"),
        json!({}),
        vec![
            input_ref(Kind::Image, "image", FIRST),
            input_ref(Kind::Image, "reference", SECOND),
        ],
    );
    let refs = [
        ref_item(Kind::Image, "image", FIRST),
        ref_item(Kind::Image, "reference", SECOND),
    ];
    let op = prep(edit, &request, &refs, &conn).unwrap();
    assert_eq!(op.path, EDIT_ID);
    assert_eq!(
        op.data(),
        &json!({"prompt":"Change color","image_urls":[FIRST,SECOND]})
    );
    assert!(!op.multipart);

    for params in [
        json!({"resolution":"4k"}),
        json!({"aspect_ratio":"8:1"}),
        json!({"n":2}),
        json!({"generate_audio":true}),
    ] {
        let request = req("text-to-image", Some("Lantern"), params, vec![]);
        assert!(prep(text, &request, &[], &conn).is_err());
    }
    let request = req("image-to-image", Some("Edit"), json!({}), vec![]);
    assert!(prep(edit, &request, &[], &conn).is_err());
    let request = req(
        "text-to-image",
        Some("Lantern"),
        json!({}),
        vec![input_ref(Kind::Image, "image", FIRST)],
    );
    assert!(prep(text, &request, &refs[..1], &conn).is_err());
    let request = req(
        "image-to-image",
        Some("Edit"),
        json!({}),
        vec![input_ref(Kind::Image, "image", FIRST); 11],
    );
    let oversized_refs = vec![refs[0].clone(); 11];
    assert!(prep(edit, &request, &oversized_refs, &conn).is_err());

    for (role, url) in [
        ("mask", FIRST),
        ("image", "http://example.invalid/no.png"),
        ("image", "https://user:secret@example.invalid/no.png"),
        ("image", "https://example.invalid/no.png#fragment"),
    ] {
        let request = req(
            "image-to-image",
            Some("Edit"),
            json!({}),
            vec![input_ref(Kind::Image, role, url)],
        );
        assert!(prep(edit, &request, &[ref_item(Kind::Image, role, url)], &conn).is_err());
    }
    let png = png_data();
    let mut inline = input_ref(Kind::Image, "image", &png);
    inline.url = None;
    inline.data_url = Some(png.clone());
    let request = req("image-to-image", Some("Edit"), json!({}), vec![inline]);
    assert!(prep(edit, &request, &[ref_item(Kind::Image, "image", &png)], &conn).is_err());
    let request = req(
        "image-to-image",
        Some("Edit"),
        json!({}),
        vec![
            input_ref(Kind::Image, "image", FIRST),
            input_ref(Kind::Video, "reference", SECOND),
        ],
    );
    assert!(
        prep(
            edit,
            &request,
            &[refs[0].clone(), ref_item(Kind::Video, "reference", SECOND)],
            &conn
        )
        .is_err()
    );
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn muse_image_submits_and_polls_original_request_with_key_pair() {
    let catalog = catalog::get().unwrap();
    let text = catalog.model("higgsfield", TEXT_ID).unwrap();
    let edit = catalog.model("higgsfield", EDIT_ID).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let fixture_base = base.clone();
    let server = tokio::spawn(async move {
        let accepted = |id: &str| {
            json!({"status":"queued","request_id":id,
                "status_url":format!("{fixture_base}/requests/{id}/status")})
        };
        let fixtures: Vec<(String, Option<Value>, Value)> = vec![
            (
                format!("POST /{TEXT_ID}"),
                Some(json!({"prompt":"Lantern","resolution":"2k"})),
                accepted("t1"),
            ),
            (
                "GET /requests/t1/status".into(),
                None,
                json!({"status":"in_progress","request_id":"t1"}),
            ),
            (
                "GET /requests/t1/status".into(),
                None,
                json!({"status":"completed","request_id":"t1","images":[{"url":RESULT}]}),
            ),
            (
                format!("POST /{EDIT_ID}"),
                Some(json!({"prompt":"Change color","image_urls":[FIRST,SECOND]})),
                accepted("e1"),
            ),
            (
                "GET /requests/e1/status".into(),
                None,
                json!({"status":"completed","request_id":"e1","images":[{"url":RESULT}]}),
            ),
            (
                "GET /requests/e1/status".into(),
                None,
                json!({"status":"completed","request_id":"other","images":[{"url":RESULT}]}),
            ),
            (
                "GET /requests/e1/status".into(),
                None,
                json!({"status":"completed","images":[{"url":RESULT}]}),
            ),
            (
                "GET /requests/e1/status".into(),
                None,
                json!({"status":"completed","request_id":"e1","video":{"url":RESULT}}),
            ),
            (
                "GET /requests/e1/status".into(),
                None,
                json!({"status":"completed","request_id":"e1","images":[{"url":"http://example.invalid/no.png"}]}),
            ),
        ];
        for (path, expected_body, response) in fixtures {
            let (mut stream, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let byte = timeout(Duration::from_secs(5), stream.read_u8())
                    .await
                    .unwrap()
                    .unwrap();
                head.push(byte);
                assert!(head.len() < 16384);
            }
            let header = String::from_utf8(head).unwrap();
            assert!(header.starts_with(&format!("{path} HTTP/1.1\r\n")));
            let lower = header.to_ascii_lowercase();
            assert!(lower.contains("\r\nauthorization: key fixture-id:fixture-secret\r\n"));
            if let Some(body) = expected_body {
                assert!(lower.contains("\r\nidempotency-key: req-1\r\n"));
                let len = lower
                    .lines()
                    .find_map(|line| {
                        line.strip_prefix("content-length: ")
                            .and_then(|value| value.trim().parse::<usize>().ok())
                    })
                    .unwrap();
                assert!(len < 4096);
                let mut data = vec![0u8; len];
                timeout(Duration::from_secs(5), stream.read_exact(&mut data))
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(serde_json::from_slice::<Value>(&data).unwrap(), body);
            }
            let data = serde_json::to_vec(&response).unwrap();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                data.len()
            );
            stream.write_all(header.as_bytes()).await.unwrap();
            stream.write_all(&data).await.unwrap();
        }
    });

    let scratch = Scratch(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("muse-image-{}", uuid::Uuid::new_v4())),
    );
    std::fs::create_dir_all(&scratch.0).unwrap();
    let rt = RuntimePaths::new(&scratch.0).unwrap();
    let conn = cjson!({
        "baseUrl":base,"adapter":"generator",
        "auth":{"type":"key","apiKey":"fixture-id:fixture-secret"},
        "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000
    });
    let env: HashMap<String, String> = HashMap::new();
    let pinned = snapshot_credentials(&conn, &env, &rt).await.unwrap();
    let cancel = CancellationToken::new();
    let text_request = req(
        "text-to-image",
        Some("Lantern"),
        json!({"resolution":"2k"}),
        vec![],
    );
    let edit_request = req(
        "image-to-image",
        Some("Change color"),
        json!({}),
        vec![
            input_ref(Kind::Image, "image", FIRST),
            input_ref(Kind::Image, "reference", SECOND),
        ],
    );
    let refs = [
        ref_item(Kind::Image, "image", FIRST),
        ref_item(Kind::Image, "reference", SECOND),
    ];
    for (row, request, refs) in [
        (text, &text_request, &[][..]),
        (edit, &edit_request, &refs[..]),
    ] {
        let input = Input {
            model: row,
            request,
            refs,
            parameters: &request.parameters,
            connection: &conn,
        };
        let op = input.prepare().unwrap();
        let Outcome::Pending(handle) = submit(&input, &pinned, op, "req-1", 4096, &cancel)
            .await
            .unwrap()
        else {
            panic!("expected an accepted generation handle");
        };
        if row.id == TEXT_ID {
            assert!(matches!(
                poll(row, &handle, &pinned, 4096, &cancel)
                    .await
                    .unwrap(),
                Outcome::Pending(_)
            ));
        }
        let Outcome::Complete(items) = poll(row, &handle, &pinned, 4096, &cancel)
            .await
            .unwrap()
        else {
            panic!("expected completed image");
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, Kind::Image);
        assert_eq!(items[0].url, RESULT);
        if row.id == EDIT_ID {
            for _ in 0..4 {
                assert!(
                    poll(row, &handle, &pinned, 4096, &cancel)
                        .await
                        .is_err()
                );
            }
        }
    }
    assert!(
        replies::job(
            text,
            "https://api.higgsfield.ai",
            &json!({"request_id":"wrong","status_url":"https://example.invalid/requests/wrong/status"})
        )
        .is_err()
    );
    timeout(Duration::from_secs(5), server).await.unwrap().unwrap();
}
