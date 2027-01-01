use super::*;
use crate::{
    compat::value::json as cjson,
    config::PinnedConnection,
    http::api::ApiResponse,
    router::{
        catalog,
        wire::{
            poll, replies, submit,
            tests_prepare::{input_ref, ref_item, req},
            transport::Session,
        },
    },
};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

#[test]
fn documented_vidu_audio_preparation_and_response_guards() {
    let m = catalog::get().unwrap().model("vidu", "audio1.0").unwrap();
    let conn = cjson!({});
    let prepare = |params: Value| {
        let request = req(
            "text-to-audio",
            Some("A synthetic ambience fixture"),
            params,
            vec![],
        );
        Input {
            model: m,
            request: &request,
            refs: &[],
            parameters: &request.parameters,
            connection: &conn,
        }
        .prepare()
    };
    let operation = prepare(json!({"duration": 2, "seed": 42})).unwrap();
    assert_eq!(operation.path, "text2audio");
    assert_eq!(
        operation.data(),
        &json!({"model":"audio1.0","prompt":"A synthetic ambience fixture","duration":2,"seed":42})
    );
    assert_eq!(prepare(json!({})).unwrap().data()["duration"], 10);
    assert!(prepare(json!({"n":1})).unwrap().data().get("n").is_none());
    for params in [
        json!({"duration":1}),
        json!({"duration":11}),
        json!({"duration":2.5}),
        json!({"seed":-1}),
        json!({"seed":"42"}),
        json!({"callback_url":"https://example.invalid/ignored"}),
        json!({"n":2}),
    ] {
        assert!(prepare(params).is_err());
    }
    let long = "a".repeat(1501);
    let request = req("text-to-audio", Some(&long), json!({}), vec![]);
    assert!(
        Input {
            model: m,
            request: &request,
            refs: &[],
            parameters: &request.parameters,
            connection: &conn,
        }
        .prepare()
        .is_err()
    );
    let url = "https://example.invalid/input.wav";
    let request = req(
        "text-to-audio",
        Some("test"),
        json!({}),
        vec![input_ref(Kind::Audio, "audio", url)],
    );
    assert!(
        Input {
            model: m,
            request: &request,
            refs: &[ref_item(Kind::Audio, "audio", url)],
            parameters: &request.parameters,
            connection: &conn,
        }
        .prepare()
        .is_err()
    );
    for obj in [
        json!({"model":"audio1.0","task_id":"bad/id","state":"created"}),
        json!({"model":"wrong","task_id":"task-1","state":"created"}),
        json!({"model":"audio1.0","task_id":"task-1","state":"unknown"}),
    ] {
        let response = ApiResponse {
            status: 200,
            bytes: serde_json::to_vec(&obj).unwrap(),
            mime: "application/json".into(),
            request_id: None,
        };
        assert!(replies::parse(m, BASE, response, 4096).is_err());
    }
    assert!(matches!(
        parse_poll("task-1", &json!({"id":"task-1","state":"failed"})).unwrap(),
        Outcome::Failed("failed")
    ));
    for obj in [
        json!({"id":"other","state":"success","creations":[{"url":"https://example.invalid/audio.wav"}]}),
        json!({"id":"task-1","state":"success","creations":[]}),
        json!({"id":"task-1","state":"success","creations":[{"url":"data:audio/wav;base64,AAAA"}]}),
        json!({"id":"task-1","state":"success","creations":[{"url":"http://example.invalid/audio.wav"}]}),
        json!({"id":"task-1","state":"success","creations":[{"cover_url":"https://example.invalid/cover.png"}]}),
        json!({"id":"task-1","state":"success","err_code":"failed","creations":[{"url":"https://example.invalid/audio.wav"}]}),
    ] {
        assert!(parse_poll("task-1", &obj).is_err());
    }
}

#[test]
fn direct_audio_token_auth_is_idempotent_and_does_not_rewrite_relay_auth() {
    let m = catalog::get().unwrap().model("vidu", "audio1.0").unwrap();
    let cancel = CancellationToken::new();
    for (provider, base, supplied, expected) in [
        ("vidu", BASE, "Bearer fixture", "Token fixture"),
        ("vidu", BASE, "Token fixture", "Token fixture"),
        (
            "vidu",
            "https://api.vidu.com/ent/v2/",
            "Bearer fixture",
            "Token fixture",
        ),
        (
            "vidu",
            "https://relay.example.invalid/ent/v2",
            "Bearer fixture",
            "Bearer fixture",
        ),
        (
            "vidu",
            "https://api.vidu.com.example.invalid/ent/v2",
            "Bearer fixture",
            "Bearer fixture",
        ),
        ("custom", BASE, "Bearer fixture", "Bearer fixture"),
    ] {
        let pinned = PinnedConnection::from_test(
            cjson!({"provider":provider,"baseUrl":base,"auth":{"type":"bearer"}}),
            HashMap::from([("Authorization".into(), supplied.into())]),
        );
        let session = Session {
            model: m,
            pinned: &pinned,
            cancel: &cancel,
            max: 4096,
        };
        assert_eq!(session.headers().unwrap()["Authorization"], expected);
        assert_eq!(pinned.headers()["Authorization"], supplied);
    }
}

#[tokio::test]
async fn audio_submit_then_poll_original_task_and_only_use_result_url() {
    let m = catalog::get().unwrap().model("vidu", "audio1.0").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/ent/v2", listener.local_addr().unwrap());
    let fixture = "https://artifacts.example.invalid/audio.wav?signature=fixture";
    let server = tokio::spawn(async move {
        let fixtures = [
            (
                "POST /ent/v2/text2audio HTTP/1.1",
                json!({"model":"audio1.0","state":"created","task_id":"task-1"}),
            ),
            (
                "GET /ent/v2/tasks/task-1/creations HTTP/1.1",
                json!({"id":"task-1","state":"processing"}),
            ),
            (
                "GET /ent/v2/tasks/task-1/creations HTTP/1.1",
                json!({"id":"task-1","state":"success","creations":[{"id":"result","url":fixture,"cover_url":"https://example.invalid/cover.png","watermarked_url":"https://example.invalid/watermark.wav"}]}),
            ),
        ];
        for (first, body) in fixtures {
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
            let header = String::from_utf8(head).unwrap();
            assert!(header.starts_with(&format!("{first}\r\n")));
            assert!(
                header
                    .to_ascii_lowercase()
                    .contains("\r\nauthorization: token fixture-only\r\n")
            );
            let content_length = header
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            assert!(content_length <= 4096);
            let mut request_body = vec![0u8; content_length];
            timeout(Duration::from_secs(5), stream.read_exact(&mut request_body))
                .await
                .unwrap()
                .unwrap();
            if first.starts_with("POST") {
                assert_eq!(
                    serde_json::from_slice::<Value>(&request_body).unwrap(),
                    json!({"model":"audio1.0","prompt":"A synthetic ambience fixture","duration":3,"seed":0})
                );
            } else {
                assert!(request_body.is_empty());
            }
            let bytes = serde_json::to_vec(&body).unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.write_all(&bytes).await.unwrap();
        }
    });
    let conn = cjson!({
        "provider":"vidu","adapter":"generator","baseUrl":base,"auth":{"type":"header","header":"Authorization"},
        "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000
    });
    let pinned = PinnedConnection::from_test(
        conn.clone(),
        HashMap::from([("Authorization".into(), "Token fixture-only".into())]),
    );
    let request = req(
        "text-to-audio",
        Some("A synthetic ambience fixture"),
        json!({"duration":3,"seed":0}),
        vec![],
    );
    let cancel = CancellationToken::new();
    let input = Input {
        model: m,
        request: &request,
        refs: &[],
        parameters: &request.parameters,
        connection: &conn,
    };
    let Outcome::Pending(handle) = submit(
        &input,
        &pinned,
        input.prepare().unwrap(),
        "fixture-request",
        4096,
        &cancel,
    )
    .await
    .unwrap()
    else {
        panic!("must return pending task");
    };
    assert_eq!(handle["id"], "task-1");
    assert!(matches!(
        poll(m, &handle, &pinned, 4096, &cancel).await.unwrap(),
        Outcome::Pending(_)
    ));
    let Outcome::Complete(items) = poll(m, &handle, &pinned, 4096, &cancel).await.unwrap()
    else {
        panic!("must return audio");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, Kind::Audio);
    assert_eq!(items[0].url, fixture);
    timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
}
