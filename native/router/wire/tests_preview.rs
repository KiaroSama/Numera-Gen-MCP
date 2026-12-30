use super::*;
use crate::{
    compat::value::json as cjson,
    http::api::ApiResponse,
    services::preview_events::{PreviewHub, with_active_preview},
};

#[tokio::test]
async fn generator_negotiates_both_image_modes_only_for_verified_direct_waiting_calls() {
    let model = crate::router::catalog::get()
        .unwrap()
        .model("openai", "gpt-image-2")
        .unwrap();
    let connection = cjson!({"baseUrl":"https://api.openai.com/v1"});
    for (mode, endpoint) in [
        ("text-to-image", "images/generations"),
        ("image-to-image", "images/edits"),
    ] {
        let mut request = Request::parse(cjson!({"mode":mode,"prompt":"fixture"})).unwrap();
        let parameters = json!({});
        for waiting in [true, false] {
            request.wait = waiting;
            let input = Input {
                model,
                request: &request,
                parameters: &parameters,
                refs: &[],
                connection: &connection,
            };
            let mut operation = Operation::new(endpoint, json!({"model":model.id}));
            transport::negotiate_preview(&input, &connection, &mut operation);
            assert!(
                operation.data.get("stream").is_none(),
                "headless execution is unchanged"
            );
            with_active_preview(PreviewHub::new(), "fixture".into(), "image", async {
                transport::negotiate_preview(&input, &connection, &mut operation);
                assert_eq!(operation.data["stream"].as_bool(), waiting.then_some(true));
                let gateway = cjson!({"baseUrl":"https://api.openai.com/v1","gateway":"omniroute"});
                let mut excluded = Operation::new(endpoint, json!({}));
                transport::negotiate_preview(&input, &gateway, &mut excluded);
                assert!(excluded.data.get("stream").is_none());
            })
            .await;
        }
    }
}

#[test]
fn generator_stream_parser_retains_exact_final_bytes_and_never_partial_only_media() {
    let model = crate::router::catalog::get()
        .unwrap()
        .model("openai", "gpt-image-2")
        .unwrap();
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../docs/testing/preview-fixtures/openai.json"
    ))
    .unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let response = |data: String| ApiResponse {
            status: 200,
            bytes: data.into_bytes(),
            mime: "text/event-stream".into(),
            request_id: None,
        };
        let final_frame = format!("data: {}\n\n", case["final"]);
        let result = replies::parse(
            model,
            "https://api.openai.com/v1",
            response(final_frame),
            16384,
        )
        .unwrap();
        let Outcome::Complete(items) = result else {
            panic!("final media expected")
        };
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].url,
            format!(
                "data:image/png;base64,{}",
                fixture["png_base64"].as_str().unwrap()
            )
        );
        assert!(
            replies::parse(
                model,
                "https://api.openai.com/v1",
                response(format!("data: {}\n\n", case["partial"])),
                16384
            )
            .is_err()
        );
    }
}
