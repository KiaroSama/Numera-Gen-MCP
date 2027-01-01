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

const TASK_ID: &str = "1943547603237249965";
const VIDEO_ID: &str = "1943547603237249966";
const MP4: &str = "https://files.example.invalid/video.mp4?signature=fixture";
const POSTER: &str = "https://files.example.invalid/poster.png";

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn pixai_media_lookup_rejects_wrong_duplicate_or_invalid_video() {
    let video = json!({"id":VIDEO_ID,"type":"VIDEO","fileUrl":MP4});
    let response = json!([{"id":"poster","type":"IMAGE","fileUrl":POSTER},video.clone()]);
    let Outcome::Complete(artifacts) = pixai_video_artifact(VIDEO_ID, &response).unwrap() else {
        panic!("expected completed video");
    };
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].kind, Kind::Video);
    assert_eq!(artifacts[0].url, MP4);
    for bad in [
        json!([]),
        json!([{"id":"other","type":"VIDEO","fileUrl":MP4}]),
        json!([{"id":VIDEO_ID,"type":"IMAGE","fileUrl":POSTER}]),
        json!([{"id":VIDEO_ID,"type":"VIDEO","fileUrl":null,"hlsUrl":MP4}]),
        json!([{"id":VIDEO_ID,"type":"VIDEO","fileUrl":"http://example.invalid/v.mp4"}]),
        json!([{"id":VIDEO_ID,"type":"VIDEO","fileUrl":"data:video/mp4;base64,AA=="}]),
        json!([{"id":VIDEO_ID,"type":"VIDEO","fileUrl":"https://user:pw@example.invalid/v.mp4"}]),
        json!([video.clone(),video.clone()]),
    ] {
        assert!(pixai_video_artifact(VIDEO_ID, &bad).is_err());
    }
}

#[tokio::test]
async fn pixai_video_polls_only_completed_matching_task_and_resolves_mp4() {
    let catalog = catalog::get().unwrap();
    let row = catalog.model("pixai", "tbkv1.0.1").unwrap();
    let path = format!("/v2/task/{TASK_ID}");
    let media_path = format!("/v2/media/batch?ids={VIDEO_ID}");
    let task = |state| {
        json!({"id":TASK_ID,"status":state,"taskKind":"i2v-inhouse",
            "outputs":{"videoMediaId":VIDEO_ID,"mediaIds":["poster"],"mediaUrls":[POSTER]}})
    };
    let fixtures = vec![
        (path.clone(), "200 OK", task("waiting")),
        (path.clone(), "200 OK", task("failed")),
        (path.clone(), "200 OK", task("cancelled")),
        (
            path.clone(),
            "200 OK",
            json!({"id":"other-task","status":"completed","outputs":{"videoMediaId":VIDEO_ID}}),
        ),
        (
            path.clone(),
            "200 OK",
            json!({"id":TASK_ID,"status":"completed","outputs":{"mediaUrls":[POSTER]}}),
        ),
        (
            path.clone(),
            "200 OK",
            json!({"id":TASK_ID,"status":"completed","outputs":{"videoMediaId":"abc,other"}}),
        ),
        (path.clone(), "200 OK", task("completed")),
        (
            media_path.clone(),
            "200 OK",
            json!([{"id":VIDEO_ID,"type":"VIDEO","fileUrl":MP4}]),
        ),
        (path, "200 OK", task("completed")),
        (
            media_path,
            "202 Accepted",
            json!([{"id":VIDEO_ID,"type":"VIDEO","fileUrl":MP4}]),
        ),
    ];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v2", listener.local_addr().unwrap());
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
                    .contains("\r\nauthorization: bearer fixture-only-key\r\n")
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
            .join(format!("pixai-video-poll-{}", uuid::Uuid::new_v4())),
    );
    std::fs::create_dir_all(&scratch.0).unwrap();
    let rt = RuntimePaths::new(&scratch.0).unwrap();
    let conn = cjson!({
        "baseUrl":base,
        "adapter":"generator",
        "auth":{"type":"bearer","apiKey":"fixture-only-key"},
        "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000,
    });
    let env: HashMap<String, String> = HashMap::new();
    let pinned = snapshot_credentials(&conn, &env, &rt).await.unwrap();
    let cancel = CancellationToken::new();
    let handle = json!({"kind":"generator","engine":"pixai-video","id":TASK_ID,"detail":{}});
    assert!(matches!(
        poll(row, &handle, &pinned, 4096, &cancel).await.unwrap(),
        Outcome::Pending(_)
    ));
    assert!(matches!(
        poll(row, &handle, &pinned, 4096, &cancel).await.unwrap(),
        Outcome::Failed("failed")
    ));
    assert!(matches!(
        poll(row, &handle, &pinned, 4096, &cancel).await.unwrap(),
        Outcome::Failed("cancelled")
    ));
    for _ in 0..3 {
        assert!(poll(row, &handle, &pinned, 4096, &cancel).await.is_err());
    }
    let Outcome::Complete(artifacts) = poll(row, &handle, &pinned, 4096, &cancel).await.unwrap()
    else {
        panic!("expected actual MP4 artifact");
    };
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].kind, Kind::Video);
    assert_eq!(artifacts[0].url, MP4);
    assert!(poll(row, &handle, &pinned, 4096, &cancel).await.is_err());
    timeout(Duration::from_secs(5), server).await.unwrap().unwrap();
}
