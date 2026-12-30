use super::*;
use crate::services::preview_events::{PreviewHub, with_active_preview};
use base64::{Engine, engine::general_purpose::STANDARD};

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../docs/testing/preview-fixtures/openai.json"
    ))
    .unwrap()
}

#[test]
fn a_named_completion_cannot_relabel_a_partial_payload() {
    let partial = fixture()["cases"][0]["partial"].clone();
    let text = format!("event: image_generation.completed\ndata: {partial}\n\n");
    let mut reader = Reader::new(4096);
    assert_eq!(
        reader.push(text.as_bytes()).unwrap_err().code,
        "invalid_response"
    );
    assert!(events(text.as_bytes(), 4096).is_err());
}

#[tokio::test]
async fn chunks_forward_generation_edit_and_responses_frames_before_finalization() {
    let fixture = fixture();
    let png = STANDARD
        .decode(fixture["png_base64"].as_str().unwrap())
        .unwrap();
    let mut cases = fixture["cases"].as_array().unwrap().clone();
    cases.push(fixture["responses"].clone());
    for case in cases {
        for named_only in [false, true] {
            let mut partial = case["partial"].clone();
            let name = partial["type"].as_str().unwrap().to_owned();
            if named_only {
                partial.as_object_mut().unwrap().remove("type");
            }
            let text = format!("event: {name}\r\ndata: {partial}\r\n\r\n");
            let hub = PreviewHub::new();
            with_active_preview(hub.clone(), "fixture".into(), "image", async {
                let mut reader = Reader::new(16384);
                for chunk in text.as_bytes().chunks(1) {
                    reader.push(chunk).unwrap();
                }
                let events = hub.events_after("fixture", 0);
                assert_eq!(events.len(), 1);
                let asset = hub
                    .get_asset(events[0].preview_asset_id.as_deref().unwrap())
                    .unwrap();
                assert_eq!(asset.bytes, png);
                assert!(events[0].is_real_preview);
                reader
                    .push(format!("data: {}\n\n", case["final"]).as_bytes())
                    .unwrap();
                let filtered = reader.finish().unwrap();
                assert!(!String::from_utf8_lossy(&filtered).contains("partial_image"));
                let adapter = if name.starts_with("response.") {
                    "openai-responses"
                } else {
                    "openai-images"
                };
                let result = crate::adapters::normalize::response(
                    &json!({"adapter":adapter}),
                    filtered,
                    "text/event-stream",
                )
                .unwrap();
                assert_eq!(result.images.len(), 1);
                assert_eq!(
                    result.images[0].base64.as_ref().unwrap().as_str(),
                    fixture["png_base64"].as_str()
                );
            })
            .await;
        }
    }
}

#[tokio::test]
async fn partials_alone_never_become_outputs_and_context_is_isolated() {
    let partial = fixture()["cases"][0]["partial"].clone();
    let text = format!("data: {partial}\n\n");
    let hub = PreviewHub::new();
    with_active_preview(hub.clone(), "owner".into(), "image", async {
        let mut reader = Reader::new(4096);
        reader.push(text.as_bytes()).unwrap();
        let bytes = reader.finish().unwrap();
        assert!(
            crate::adapters::normalize::response(
                &json!({"adapter":"openai-images"}),
                bytes,
                "text/event-stream"
            )
            .is_err()
        );
        assert_eq!(hub.events_after("owner", 0).len(), 1);
        assert!(hub.events_after("other", 0).is_empty());
        tokio::spawn(async move {
            let mut reader = Reader::new(4096);
            reader.push(text.as_bytes()).unwrap();
        })
        .await
        .unwrap();
        assert_eq!(
            hub.events_after("owner", 0).len(),
            1,
            "spawn does not inherit another job's sink"
        );
    })
    .await;
}
