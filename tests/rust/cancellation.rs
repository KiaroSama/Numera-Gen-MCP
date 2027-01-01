mod common;
#[path = "common/config.rs"]
mod config_fixture;
#[path = "common/http.rs"]
mod http_fixture;
use common::Workspace;
use http_fixture::{Reply, Server};
use numera_gen_mcp::compat::value::json;
use numera_gen_mcp::{
    config::{Config, snapshot_credentials},
    jobs::{Receipt, Store},
    logging::Logger,
    runtime_paths::RuntimePaths,
    services::{generation::Generation, identity::connection_identity, jobs},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn targeted_comfy_cancel_requires_matching_terminal_confirmation_without_refund_claim() {
    for state in ["cancelled", "failed", "running", "wrong"] {
        let workspace = Workspace::new();
        let server = Server::new(move |path| Reply {
            status: 200,
            bytes: None,
            value: if path.ends_with("/cancel") {
                json!({"cancelled":true})
            } else {
                json!({"id":if state=="wrong"{"another-job"}else{"original-job"},"status":state})
            },
        })
        .await;
        let action = async {
            let config = Config::parse(
                &workspace.config(&server.origin, "comfyui").to_string(),
                &workspace.0.join("config.json"),
                &[],
                &HashMap::new(),
            )
            .unwrap();
            let runtime = RuntimePaths::new(&workspace.0).unwrap();
            let (_, c) = config.select(None).unwrap();
            let pinned = snapshot_credentials(&c, &HashMap::new(), &runtime)
                .await
                .unwrap();
            let identity = connection_identity("test", &pinned).unwrap();
            let mut store = Store::open(&workspace.0.join("state")).unwrap();
            let (_,mut receipt)=store.prepare(Receipt::new(json!({"request_id":"existing","connection":"test","adapter":"comfyui","operation":"generate","status":"prepared","generation_outcome":"not_submitted","outputs":[],"errors":[],"warnings":[],"deviations":[]})),"existing",&identity).unwrap();
            assert!(store.admit("existing", "test", 4, 2).unwrap());
            receipt.value["status"] = json!("running");
            receipt.value["generation_outcome"] = json!("running");
            receipt.value["upstream_job"] = json!({"id":"original-job","kind":"comfyui"});
            store.update(&mut receipt).unwrap();
            store.release("existing", Some(&receipt)).unwrap();
            let generation = Generation {
                config: Arc::new(config),
                runtime,
                store: Arc::new(Mutex::new(store)),
                logger: Arc::new(Logger::new(&workspace.0.join("logs"), "ERROR")),
                env: HashMap::new().into(),
                active: Arc::new(Mutex::new(HashMap::new())),
            };
            let result = jobs::cancel(&generation, "existing", &CancellationToken::new()).await;
            if state == "wrong" {
                assert_eq!(result.unwrap_err().code, "invalid_response");
                assert!(
                    generation
                        .store
                        .lock()
                        .unwrap()
                        .get("existing")
                        .unwrap()
                        .value["upstream_terminal"]
                        .is_null()
                );
            } else {
                let result = result.unwrap();
                assert_eq!(result["local_wait_cancelled"], true);
                assert_eq!(result["upstream_requested"], true);
                assert_eq!(result["refund_verified"], false);
                assert_eq!(result["upstream_cancelled"], state == "cancelled");
                let receipt = generation.store.lock().unwrap().get("existing").unwrap();
                if state == "running" {
                    assert_eq!(receipt.status(), "running");
                    assert!(receipt.value["upstream_terminal"].is_null());
                } else {
                    assert_eq!(receipt.value["upstream_terminal"], state);
                }
            }
            assert_eq!(
                *server.requests.lock().unwrap(),
                vec![
                    "/api/jobs/original-job/cancel".to_owned(),
                    "/api/jobs/original-job".to_owned()
                ]
            );
            drop(generation);
        };
        let result = tokio::time::timeout(Duration::from_secs(3), action).await;
        server.close().await;
        result.unwrap();
    }
}

#[tokio::test]
async fn existing_image_refresh_observes_cross_owner_cancellation_and_remains_recoverable() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        sync::oneshot,
    };

    async fn read_get(socket: &mut TcpStream) {
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 1024];
        while !bytes.windows(4).any(|part| part == b"\r\n\r\n") {
            let size = socket.read(&mut buffer).await.unwrap();
            assert!(size > 0);
            bytes.extend_from_slice(&buffer[..size]);
            assert!(bytes.len() <= 65536);
        }
        let headers = String::from_utf8(bytes).unwrap();
        assert!(headers.starts_with("GET /v1/responses/original-job HTTP/1.1\r\n"));
    }

    let workspace = Workspace::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}/v1", listener.local_addr().unwrap());
    let mut raw = workspace.config(&origin, "openai-responses");
    raw["connections"]["test"]["requestTimeoutMs"] = json!(10000);
    let config = Config::parse(
        &raw.to_string(),
        &workspace.0.join("config.json"),
        &[],
        &HashMap::new(),
    )
    .unwrap();
    let runtime = RuntimePaths::new(&workspace.0).unwrap();
    let (_, connection) = config.select(None).unwrap();
    let pinned = snapshot_credentials(&connection, &HashMap::new(), &runtime)
        .await
        .unwrap();
    let identity = connection_identity("test", &pinned).unwrap();
    let mut store = Store::open(&workspace.0.join("state")).unwrap();
    let (_, receipt) = store
        .prepare(
            Receipt::new(json!({
                "request_id":"held-refresh","connection":"test","adapter":"openai-responses",
                "operation":"generate","status":"running","generation_outcome":"running",
                "upstream_job":{"id":"original-job","kind":"responses"},
                "outputs":[],"errors":[],"warnings":[],"deviations":[]
            })),
            "existing",
            &identity,
        )
        .unwrap();
    store.release("held-refresh", Some(&receipt)).unwrap();
    let generation = Generation {
        config: Arc::new(config),
        runtime,
        store: Arc::new(Mutex::new(store)),
        logger: Arc::new(Logger::new(&workspace.0.join("logs"), "ERROR")),
        env: HashMap::new().into(),
        active: Arc::new(Mutex::new(HashMap::new())),
    };
    // Separate Store and active-wait map: only the durable cancellation state is shared.
    let other = Generation {
        config: generation.config.clone(),
        runtime: generation.runtime.clone(),
        store: Arc::new(Mutex::new(
            Store::open(&workspace.0.join("state")).unwrap(),
        )),
        logger: generation.logger.clone(),
        env: generation.env.clone(),
        active: Arc::new(Mutex::new(HashMap::new())),
    };
    let (ready, mut waiting) = oneshot::channel();
    let server = async {
        let (mut first, _) = listener.accept().await.unwrap();
        read_get(&mut first).await;
        ready.send(()).unwrap();
        // Do not respond to the first request. Cancellation must return before its timeout.
        let (mut next, _) = listener.accept().await.unwrap();
        read_get(&mut next).await;
        let body = r#"{"id":"original-job","status":"in_progress"}"#;
        next.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await
        .unwrap();
        drop(first);
    };
    let client = async {
        let signal = CancellationToken::new();
        let mut refresh = Box::pin(jobs::get(&generation, "held-refresh", true, &signal, None));
        tokio::select! {
            ready = &mut waiting => ready.unwrap(),
            _ = &mut refresh => panic!("Refresh ended before the provider GET was held"),
        }
        assert!(generation.active.lock().unwrap().is_empty());
        let cancellation = jobs::cancel(&other, "held-refresh", &signal)
            .await
            .unwrap();
        assert_eq!(cancellation["local_wait_cancelled"], true);
        assert_eq!(cancellation["upstream_requested"], false);
        assert_eq!(cancellation["refund_verified"], false);
        let stopped = tokio::time::timeout(Duration::from_secs(2), refresh)
            .await
            .expect("Durable cancellation must stop the held refresh")
            .unwrap();
        assert_eq!(stopped.status(), "running");
        assert_eq!(stopped.value["upstream_job"]["id"], "original-job");
        assert!(
            stopped.value["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|error| error["code"] == "cancelled")
        );
        assert!(
            generation
                .store
                .lock()
                .unwrap()
                .cancelled("held-refresh")
                .unwrap()
        );
        // A subsequent explicit refresh reads only the original handle, despite prior cancellation.
        let later = jobs::get(&generation, "held-refresh", true, &signal, None)
            .await
            .unwrap();
        assert_eq!(later.status(), "running");
        assert_eq!(later.value["upstream_job"], stopped.value["upstream_job"]);
        assert!(later.value["outputs"].as_array().unwrap().is_empty());
    };
    tokio::time::timeout(Duration::from_secs(8), async {
        tokio::join!(server, client);
    })
    .await
    .unwrap();
}
