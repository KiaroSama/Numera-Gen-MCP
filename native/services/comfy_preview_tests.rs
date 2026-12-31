use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json as serde_json;

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../docs/testing/preview-fixtures/comfy.json"
    ))
    .unwrap()
}

#[tokio::test]
async fn decoder_requires_matching_session_prompt_and_execution_for_media() {
    let fixture = fixture();
    let hub = PreviewHub::new();
    let binary = STANDARD
        .decode(fixture["binary_base64"].as_str().unwrap())
        .unwrap();
    preview_events::with_active_preview(hub.clone(), "owned".into(), "image", async {
        let mut decoder = Decoder::new("fixture-client".into(), "fixture-prompt".into());
        decoder.binary(&binary);
        assert!(hub.events_after("owned", 0).is_empty());
        for event in fixture["events"].as_array().unwrap().iter().take(3) {
            assert!(!decoder.text(&event.to_string()));
        }
        let events = hub.events_after("owned", 0);
        let progress = events.last().unwrap().progress.as_ref().unwrap();
        assert_eq!(progress.current, 2.0);
        assert_eq!(progress.total, Some(8.0));
        decoder.binary(&binary);
        assert!(hub.events_after("owned", 0).last().unwrap().is_real_preview);
        decoder.text(r#"{"type":"progress","data":{"prompt_id":"another","value":2,"max":8}}"#);
        let before = hub.events_after("owned", 0).len();
        decoder.binary(&binary);
        assert_eq!(hub.events_after("owned", 0).len(), before);
        assert!(decoder.text(&fixture["events"][3].to_string()));
        assert_eq!(
            hub.events_after("owned", 0).last().unwrap().phase,
            "finalizing"
        );
        assert!(
            !hub.events_after("owned", 0)
                .iter()
                .any(|e| e.phase == "completed")
        );
    })
    .await;
}

#[tokio::test]
async fn metadata_frames_reject_other_prompts_malformed_lengths_and_mime() {
    let fixture = fixture();
    let binary = STANDARD
        .decode(fixture["binary_base64"].as_str().unwrap())
        .unwrap();
    let image = &binary[8..];
    let hub = PreviewHub::new();
    preview_events::with_active_preview(hub.clone(), "owned".into(), "image", async {
        let mut decoder = Decoder::new("fixture-client".into(), "fixture-prompt".into());
        for event in fixture["events"].as_array().unwrap().iter().take(2) {
            decoder.text(&event.to_string());
        }
        let before = hub.events_after("owned", 0).len();
        for (prompt, mime, expected) in [
            ("other", "image/png", false),
            ("fixture-prompt", "image/jpeg", false),
            ("fixture-prompt", "image/png", true),
        ] {
            let metadata = serde_json!({"prompt_id":prompt,"image_type":mime}).to_string();
            let mut frame = 4u32.to_be_bytes().to_vec();
            frame.extend_from_slice(&(metadata.len() as u32).to_be_bytes());
            frame.extend_from_slice(metadata.as_bytes());
            frame.extend_from_slice(image);
            decoder.binary(&frame);
            assert_eq!(
                hub.events_after("owned", 0).len(),
                before + usize::from(expected)
            );
        }
        decoder.binary(&[0, 0, 0, 4, 255, 255, 255, 255]);
        assert_eq!(hub.events_after("owned", 0).len(), before + 1);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn configured_http_upgrade_carries_identity_and_delivers_real_binary_frames() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let fixture = fixture();
    let mut tasks = tokio::task::JoinSet::new();
    tasks.spawn(async move {
        let (tcp, _) = tokio::time::timeout(Duration::from_secs(4), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut socket = tokio_tungstenite::accept_hdr_async(
            tcp,
            |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
                assert_eq!(
                    request.uri().path_and_query().unwrap().as_str(),
                    "/ws?clientId=fixture-client"
                );
                assert_eq!(request.headers()["x-preview-test"], "fixture");
                Ok(response)
            },
        )
        .await
        .unwrap();
        for event in fixture["events"].as_array().unwrap().iter().take(3) {
            socket
                .send(Message::Text(event.to_string().into()))
                .await
                .unwrap();
        }
        socket
            .send(Message::Binary(
                STANDARD
                    .decode(fixture["binary_base64"].as_str().unwrap())
                    .unwrap()
                    .into(),
            ))
            .await
            .unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(4), socket.next()).await;
    });
    let hub = PreviewHub::new();
    let cancel = CancellationToken::new();
    let mut events = hub.subscribe();
    preview_events::with_active_preview(hub.clone(), "owned".into(), "image", async {
        let c = json!({"baseUrl":format!("http://{address}"),"baseUrlMode":"origin"});
        let headers = HashMap::from([("x-preview-test".into(), "fixture".into())]);
        connect(&c, &headers, "fixture-client", &cancel)
            .await
            .unwrap()
            .bind("fixture-prompt".into(), cancel.clone());
    })
    .await;
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if events.recv().await.unwrap().is_real_preview {
                break;
            }
        }
    })
    .await
    .unwrap();
    cancel.cancel();
    tasks.join_next().await.unwrap().unwrap();
    assert!(hub.events_after("other", 0).is_empty());
}

#[test]
fn comfy_filter_covers_status_prompt_progress_and_binary_branches() {
    let mut filter = Decoder::new("client-1".into(), "prompt-1".into());
    assert!(!filter.text(&"x".repeat(65 * 1024)));
    assert!(!filter.text("not-json"));
    assert!(!filter.text(r#"{"type":"status","data":{"sid":"other"}}"#));
    assert!(!filter.text(r#"{"type":"progress","data":{"value":1,"max":2}}"#));
    assert!(!filter.text(r#"{"type":"progress","data":{"prompt_id":"other"}}"#));
    assert!(
        !filter.text(r#"{"type":"progress","data":{"prompt_id":"prompt-1","value":1,"max":2}}"#)
    );
    assert!(!filter.text(r#"{"type":"status","data":{"sid":"client-1"}}"#));
    assert!(!filter.text(r#"{"type":"execution_start","data":{"prompt_id":"prompt-1"}}"#));
    assert!(
        !filter.text(r#"{"type":"progress","data":{"prompt_id":"prompt-1","value":1,"max":2}}"#)
    );
    assert!(!filter.text(r#"{"type":"unknown","data":{"prompt_id":"prompt-1"}}"#));
    assert!(filter.text(r#"{"type":"executing","data":{"prompt_id":"prompt-1","node":null}}"#));
    assert!(!filter.text(r#"{"type":"execution_start","data":{"prompt_id":"prompt-1"}}"#));
    assert!(filter.text(r#"{"type":"execution_success","data":{"prompt_id":"prompt-1"}}"#));
    assert!(!filter.text(r#"{"type":"execution_start","data":{"prompt_id":"prompt-1"}}"#));
    assert!(filter.text(r#"{"type":"execution_error","data":{"prompt_id":"prompt-1"}}"#));
    assert!(!filter.text(r#"{"type":"execution_start","data":{"prompt_id":"prompt-1"}}"#));
    assert!(filter.text(r#"{"type":"execution_interrupted","data":{"prompt_id":"prompt-1"}}"#));

    let mut active = Decoder::new("c".into(), "p".into());
    active.binary(&[0, 0, 0, 1]);
    assert!(!active.text(r#"{"type":"status","data":{"sid":"c"}}"#));
    assert!(!active.text(r#"{"type":"execution_start","data":{"prompt_id":"p"}}"#));
    active.binary(&[0, 0]);
    active.binary(&[0, 0, 0, 9, 0, 0, 0, 0]);
    active.binary(&[0, 0, 0, 4, 0, 0]);
    let mut big_meta = vec![0, 0, 0, 4];
    big_meta.extend_from_slice(&(20_000u32).to_be_bytes());
    active.binary(&big_meta);
    let mut bad_json = vec![0, 0, 0, 4];
    bad_json.extend_from_slice(&(3u32).to_be_bytes());
    bad_json.extend_from_slice(b"{{{");
    active.binary(&bad_json);
    let meta_wrong = br#"{"prompt_id":"other","image_type":"image/png"}"#;
    let mut wrong_frame = vec![0, 0, 0, 4];
    wrong_frame.extend_from_slice(&(meta_wrong.len() as u32).to_be_bytes());
    wrong_frame.extend_from_slice(meta_wrong);
    active.binary(&wrong_frame);
    let meta_ok = br#"{"prompt_id":"p","image_type":"image/png"}"#;
    let mut bad_mime = vec![0, 0, 0, 4];
    bad_mime.extend_from_slice(&(meta_ok.len() as u32).to_be_bytes());
    bad_mime.extend_from_slice(meta_ok);
    bad_mime.extend_from_slice(b"not-a-png-bytes!!");
    active.binary(&bad_mime);
    let mut ok_frame = vec![0, 0, 0, 4];
    ok_frame.extend_from_slice(&(meta_ok.len() as u32).to_be_bytes());
    ok_frame.extend_from_slice(meta_ok);
    ok_frame.extend_from_slice(&[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]);
    active.binary(&ok_frame);
}
