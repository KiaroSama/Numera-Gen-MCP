//! Offline public-boundary checks for durable Studio acceptance and paid-request replay fencing.
use super::Fixture;
use base64::{Engine, engine::general_purpose::STANDARD};
use numera_gen_mcp::{
    config::Config, logging::Logger, mcp::application::Application, runtime_paths::RuntimePaths,
    studio::Studio,
};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::Notify,
};
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn accepted_job_is_already_durable_and_reconnect_or_reapproval_never_reposts() {
    let fixture = Fixture::new();
    let provider = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider_origin = format!("http://{}", provider.local_addr().unwrap());
    let release = Arc::new(Notify::new());
    let sent = Arc::new(AtomicUsize::new(0));
    let release_reply = release.clone();
    let request_count = sent.clone();
    let png = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let response = json!({"data":[{"b64_json": STANDARD.encode(png)}]}).to_string();
    let provider_task = tokio::spawn(async move {
        loop {
            let (mut socket, _) = provider.accept().await.unwrap();
            let mut input = Vec::new();
            let mut buf = [0; 4096];
            let end = loop {
                let read = socket.read(&mut buf).await.unwrap();
                assert!(read > 0);
                input.extend_from_slice(&buf[..read]);
                assert!(input.len() <= 64 * 1024);
                if let Some(end) = input.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                    break end + 4;
                }
            };
            let headers = String::from_utf8_lossy(&input[..end]);
            assert!(headers.starts_with("POST /v1/images/generations HTTP/1.1"));
            let length: usize = headers
                .lines()
                .find_map(|line| {
                    line.split_once(':')
                        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .map(|(_, value)| value.trim().parse().unwrap())
                })
                .unwrap();
            while input.len() < end + length {
                let read = socket.read(&mut buf).await.unwrap();
                assert!(read > 0);
                input.extend_from_slice(&buf[..read]);
            }
            request_count.fetch_add(1, Ordering::SeqCst);
            release_reply.notified().await;
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response.len()
            );
            socket.write_all(headers.as_bytes()).await.unwrap();
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    let raw = json!({"schemaVersion":1,"defaultConnection":"fixture",
        "outputDir": fixture.0.join("outputs"), "stateDir":fixture.0.join("state"),
        "logging":{"directory":fixture.0.join("logs")},
        "files":{"allowedInputRoots":[fixture.0.join("inputs")]},
        "connections":{"fixture":{"enabled":true,"adapter":"openai-images",
            "baseUrl":format!("{provider_origin}/v1"),"auth":{"type":"none"},
            "defaultModel":"image","requestTimeoutMs":5000,
            "modelOverrides":{"image":{"outputTypes":["image"],"modes":["text-to-image"]}}}}});
    let config = Config::parse(
        &raw.to_string(),
        &fixture.0.join("config.json"),
        &[],
        &HashMap::new(),
    )
    .unwrap();
    let stop = CancellationToken::new();
    let app = Arc::new(
        Application::new(
            config,
            None,
            Arc::new(Logger::new(&fixture.0.join("logs"), "INFO")),
            RuntimePaths::new(&fixture.0).unwrap(),
            HashMap::new(),
            stop.clone(),
        )
        .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let studio = Studio::new(app.clone(), port).unwrap();
    let entry = studio.entry();
    let studio_task = tokio::spawn(studio.serve(listener));
    let action = async {
        let http = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        let origin = format!("http://127.0.0.1:{port}");
        let entered = http.get(&entry).send().await.unwrap();
        let prefix = entered.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .rsplit_once('/')
            .unwrap()
            .0
            .to_owned();
        let cookie = entered.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let api = format!("{origin}{prefix}/api/");
        let boot: Value = http
            .get(format!("{api}bootstrap"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let csrf = boot["csrf"].as_str().unwrap();
        let post = |path: &str, body: &Value| {
            http.post(format!("{api}{path}"))
                .header(header::COOKIE, &cookie)
                .header(header::ORIGIN, &origin)
                .header("X-Numera-CSRF", csrf)
                .json(body)
        };
        let spoofed = json!({"request_id":"durable-studio", "connection":"fixture", "model":"image",
            "provider":"untrusted-client-brand", "mode":"text-to-image", "prompt":"fixture"});
        let rejected = post("create/plan", &spoofed).send().await.unwrap();
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        let input = json!({"request_id":"durable-studio", "connection":"fixture", "model":"image",
            "mode":"text-to-image", "prompt":"fixture"});
        let plan: Value = post("create/plan", &input)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(plan["provider"], "openai");
        let ticket = json!({"ticket_id":plan["ticket_id"]});
        let accepted: Value = post("create/submit", &ticket)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(accepted["submitted"], true);
        assert_eq!(accepted["durable"], true);
        assert_eq!(accepted["request_id"], "durable-studio");
        assert!(app.store.lock().unwrap().get("durable-studio").is_ok());
        assert_eq!(
            post("create/submit", &ticket)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let snapshot: Value = http
            .get(format!("{api}jobs/durable-studio/events?after=9999"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(snapshot["cursor_reset"], true);
        assert_eq!(snapshot["status"], "submitting");
        release.notify_one();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if app
                    .store
                    .lock()
                    .unwrap()
                    .get("durable-studio")
                    .unwrap()
                    .status()
                    == "completed"
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let recovered: Value = post("create/plan", &input)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let same_job: Value = post(
            "create/submit",
            &json!({"ticket_id":recovered["ticket_id"]}),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
        assert_eq!(same_job["request_id"], "durable-studio");
        assert_eq!(same_job["status"], "completed");
        assert_eq!(sent.load(Ordering::SeqCst), 1);
        let mut conflicting = input.clone();
        conflicting["prompt"] = json!("Different approved input must not alias the old job.");
        let conflict_plan: Value = post("create/plan", &conflicting)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let conflict = post(
            "create/submit",
            &json!({"ticket_id":conflict_plan["ticket_id"]}),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(conflict.status(), StatusCode::BAD_REQUEST);
        let conflict: Value = conflict.json().await.unwrap();
        assert_eq!(conflict["error"]["code"], "request_id_conflict");
        assert_eq!(sent.load(Ordering::SeqCst), 1);
        let final_receipt = app.store.lock().unwrap().get("durable-studio").unwrap();
        assert_eq!(
            std::fs::read(final_receipt.value["outputs"][0]["path"].as_str().unwrap()).unwrap(),
            png
        );
        let gif = post(
            "create/plan",
            &json!({"connection":"fixture","model":"image","mode":"image-to-gif"}),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(gif.status(), StatusCode::BAD_REQUEST);
        assert_eq!(sent.load(Ordering::SeqCst), 1);
    };
    let result = tokio::time::timeout(Duration::from_secs(10), action).await;
    app.shutdown();
    studio_task.await.unwrap().unwrap();
    provider_task.abort();
    let _ = provider_task.await;
    result.unwrap();
}
