use super::*;
use crate::{
    compat::value::Value as ConfigValue,
    router::wire::Reference,
    services::media_request::Request,
};

fn req(mode: &str, prompt: &str) -> Request {
    Request {
        request_id: Some("qwen-2-contract".into()),
        connection: Some("c".into()),
        model: Some("m".into()),
        mode: mode.into(),
        prompt: Some(prompt.into()),
        parameters: json!({}),
        references: Vec::new(),
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

fn req_with_urls(mode: &str, prompt: &str, urls: &[&str]) -> Request {
    let mut r = req(mode, prompt);
    r.references = urls
        .iter()
        .map(|u| crate::services::media_request::Reference {
            kind: Kind::Image,
            role: "image".into(),
            output_id: None,
            path: None,
            url: Some((*u).to_owned()),
            data_url: None,
        })
        .collect();
    r
}

#[test]
fn qwen_2_image_uses_synchronous_messages_and_preserves_reference_order() {
    let catalog = crate::router::catalog::get().unwrap();
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    for id in [
        "qwen-image-2.0-pro",
        "qwen-image-2.0-pro-2026-06-22",
        "qwen-image-2.0-pro-2026-04-22",
        "qwen-image-2.0-pro-2026-03-03",
        "qwen-image-2.0",
        "qwen-image-2.0-2026-03-03",
    ] {
        let row = catalog.model("qwen", id).unwrap();
        assert_eq!(super::super::max_output_count(Some(row)), 6);
        let r = req("text-to-image", "cat");
        let params = json!({"size":"1024x1024","n":2});
        let op = Input {
            model: row,
            request: &r,
            refs: &[],
            parameters: &params,
            connection: &conn,
        }
        .prepare()
        .unwrap();
        assert_eq!(op.path, "services/aigc/multimodal-generation/generation");
        assert!(!op.headers.contains_key("X-DashScope-Async"));
        assert_eq!(
            op.data(),
            &json!({"model":id,"input":{"messages":[{"role":"user","content":[{"text":"cat"}]}]},
            "parameters":{"n":2,"size":"1024*1024"}})
        );
        let a = "https://example.invalid/first.png";
        let b = "https://example.invalid/second.png";
        let r = req_with_urls("image-to-image", "combine", &[a, b]);
        let refs = [
            Reference {
                kind: Kind::Image,
                role: "image".into(),
                url: a.into(),
            },
            Reference {
                kind: Kind::Image,
                role: "image".into(),
                url: b.into(),
            },
        ];
        let build = |params: &Value| {
            Input {
                model: row,
                request: &r,
                refs: &refs,
                parameters: params,
                connection: &conn,
            }
            .prepare()
        };
        let op = build(&json!({"size":"1024*1536","n":2})).unwrap();
        assert_eq!(
            op.data()["input"]["messages"][0]["content"],
            json!([{"image":a},{"image":b},{"text":"combine"}])
        );
        for bad in [
            json!({"n":7}),
            json!({"num_images":2}),
            json!({"size":"1x1"}),
            json!({"size":"1024x1024","resolution":"2K"}),
            json!({"seed":2147483648u64}),
            json!({"watermark":"false"}),
        ] {
            assert!(build(&bad).is_err(), "{bad}");
        }
    }
}

#[test]
fn qwen_2_image_parses_completed_content_instead_of_requiring_task_id() {
    let row = crate::router::catalog::get()
        .unwrap()
        .model("qwen", "qwen-image-2.0-pro")
        .unwrap();
    let parse = |obj: Value| {
        super::super::replies::parse(
            row,
            "https://example.invalid/api/v1",
            crate::http::api::ApiResponse {
                status: 200,
                bytes: serde_json::to_vec(&obj).unwrap(),
                mime: "application/json".into(),
                request_id: None,
            },
            4096,
        )
    };
    let a = "https://example.invalid/a.png";
    let b = "https://example.invalid/b.png";
    let ok = json!({"output":{"choices":[{"finish_reason":"stop","message":{"role":"assistant",
        "content":[{"image":a},{"image":b}]}}]},"usage":{"image_count":2}});
    let super::super::Outcome::Complete(files) = parse(ok.clone()).unwrap() else {
        panic!("expected synchronous completion");
    };
    assert_eq!(
        files.iter().map(|f| f.url.as_str()).collect::<Vec<_>>(),
        [a, b]
    );
    let mut bad = ok.clone();
    bad["usage"]["image_count"] = json!(1);
    assert!(parse(bad).is_err());
    let mut bad = ok;
    bad["output"]["choices"][0]["finish_reason"] = json!("length");
    assert!(parse(bad).is_err());
    assert!(parse(json!({"output":{"task_id":"obsolete"}})).is_err());
}


#[test]
fn qwen2_family_selection_does_not_change_existing_wan_task_contract() {
    let row = crate::router::catalog::get()
        .unwrap()
        .model("qwen", "wan2.6-image")
        .unwrap();
    assert!(!handles(row));
    let r = req("text-to-image", "cat");
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let operation = Input {
        model: row,
        request: &r,
        refs: &[],
        parameters: &json!({}),
        connection: &conn,
    }
    .prepare()
    .unwrap();
    assert_eq!(
        operation.headers.get("X-DashScope-Async").map(String::as_str),
        Some("enable")
    );
    assert_eq!(operation.data()["input"]["prompt"], "cat");
}
