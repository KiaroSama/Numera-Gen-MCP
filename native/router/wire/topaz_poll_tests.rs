use super::*;
use crate::{
    compat::value::json as cjson, config::snapshot_credentials, router::catalog,
    runtime_paths::RuntimePaths,
};
use std::{collections::HashMap, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::timeout,
};

const ID: &str = "00227d95-0334-4555-934c-a5776539a777";
const RESULT: &str = "https://artifacts.example.invalid/result.png?signature=fixture";

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn topaz_completed_poll_uses_exactly_one_authenticated_download_lookup() {
    let catalog = catalog::get().unwrap();
    let standard = catalog.model("topaz", "Standard V2").unwrap();
    let fidelity = catalog.model("topaz", "High Fidelity V2").unwrap();
    let status_path = format!("/image/v1/status/{ID}");
    let download_path = format!("/image/v1/download/{ID}");
    let status = |state| json!({"process_id":ID,"status":state});
    let download = json!({
        "download_url":RESULT,
        "head_url":"https://artifacts.example.invalid/head?signature=fixture",
        "expiry":2000000000
    });
    let fixtures = vec![
        (status_path.clone(), "200 OK", status("Pending")),
        (status_path.clone(), "200 OK", status("Failed")),
        (status_path.clone(), "200 OK", status("Cancelled")),
        (
            status_path.clone(),
            "200 OK",
            json!({"process_id":"different","status":"Completed"}),
        ),
        (status_path.clone(), "200 OK", status("Completed")),
        (download_path.clone(), "200 OK", download.clone()),
        (status_path.clone(), "200 OK", status("Completed")),
        (download_path.clone(), "200 OK", download),
        // Ignore an inline link in the status body; malformed lookup is not
        // silently converted into success or a second enhancement.
        (
            status_path.clone(),
            "200 OK",
            json!({"status":"Completed","download_url":RESULT}),
        ),
        (download_path.clone(), "200 OK", json!({"head_url":RESULT})),
        (status_path.clone(), "200 OK", status("Completed")),
        (
            download_path.clone(),
            "200 OK",
            json!({"download_url":"http://example.invalid/image.png"}),
        ),
        (status_path.clone(), "200 OK", status("Completed")),
        (
            download_path.clone(),
            "200 OK",
            json!({"download_url":"data:image/png;base64,AA=="}),
        ),
        (status_path, "200 OK", status("Completed")),
        (download_path, "202 Accepted", json!({"download_url":RESULT})),
    ];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/image/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        for (path, status, body) in fixtures {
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
                assert!(head.len() < 8192);
            }
            let head = String::from_utf8(head).unwrap();
            assert!(
                head.starts_with(&format!("GET {path} HTTP/1.1\r\n")),
                "{head}"
            );
            assert!(
                head.to_ascii_lowercase()
                    .contains("\r\nx-api-key: fixture-only-key\r\n")
            );
            let bytes = serde_json::to_vec(&body).unwrap();
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            stream.write_all(reply.as_bytes()).await.unwrap();
            stream.write_all(&bytes).await.unwrap();
        }
    });
    let scratch = Scratch(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("topaz-poll-{}", uuid::Uuid::new_v4())),
    );
    std::fs::create_dir_all(&scratch.0).unwrap();
    let rt = RuntimePaths::new(&scratch.0).unwrap();
    let conn = cjson!({
        "baseUrl":base,
        "adapter":"generator",
        "auth":{"type":"header","header":"X-API-Key","apiKey":"fixture-only-key"},
        "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000
    });
    let env: HashMap<String, String> = HashMap::new();
    let pinned = snapshot_credentials(&conn, &env, &rt).await.unwrap();
    let cancel = CancellationToken::new();
    let handle = json!({"kind":"generator","engine":"topaz-image","id":ID,"detail":{}});
    assert!(matches!(
        poll(standard, &handle, &pinned, 4096, &cancel)
            .await
            .unwrap(),
        Outcome::Pending(_)
    ));
    assert!(matches!(
        poll(standard, &handle, &pinned, 4096, &cancel)
            .await
            .unwrap(),
        Outcome::Failed("failed")
    ));
    assert!(matches!(
        poll(standard, &handle, &pinned, 4096, &cancel)
            .await
            .unwrap(),
        Outcome::Failed("cancelled")
    ));
    assert!(
        poll(standard, &handle, &pinned, 4096, &cancel)
            .await
            .is_err()
    );
    for row in [standard, fidelity] {
        let Outcome::Complete(artifacts) = poll(row, &handle, &pinned, 4096, &cancel)
            .await
            .unwrap()
        else {
            panic!("completed Topaz job should expose a download artifact");
        };
        assert_eq!(artifacts.len(), 1);
        assert_eq!(artifacts[0].kind, Kind::Image);
        assert_eq!(artifacts[0].url, RESULT);
    }
    for _ in 0..4 {
        assert!(
            poll(standard, &handle, &pinned, 4096, &cancel)
                .await
                .is_err()
        );
    }
    timeout(Duration::from_secs(5), server).await.unwrap().unwrap();
}
