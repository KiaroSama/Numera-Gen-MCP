use super::*;
use crate::{
    compat::value::{Value as ConfigValue, json as cjson},
    config::PinnedConnection,
    router::{catalog, plan, wire::{self, PromptRule}},
};
use std::collections::HashMap;
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};
use tokio_util::sync::CancellationToken;

fn row() -> &'static Model {
    catalog::get().unwrap().model("pixai", "tsubaki-inpaint").unwrap()
}

fn request(params: Value, prompt: Option<&str>) -> Request {
    Request {
        request_id: None,
        connection: Some("pixai-fixture".into()),
        model: Some("tsubaki-inpaint".into()),
        mode: "image-to-image".into(),
        prompt: prompt.map(str::to_owned),
        parameters: params,
        references: Vec::new(),
        wait: false,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

fn operation(request: &Request, base: &str) -> Result<Operation> {
    let connection = cjson!({"provider":"pixai","adapter":"generator","baseUrl":base});
    Input {
        model: row(),
        request,
        refs: &[],
        parameters: &request.parameters,
        connection: &connection,
    }.prepare()
}

#[test]
fn registered_inpaint_uses_documented_ids_and_preserves_optional_values() {
    let params = json!({
        "fillType":"outpaint",
        "baseImageMediaId":"1943547603237249965",
        "maskMediaId":"1943547603237249966",
        "maskedImageMediaId":"1943547603237249967",
        "strength":0.25,
        "seed":0
    });
    let masked_request = request(params, Some("red scarf"));
    let op = operation(&masked_request, "https://api.pixai.art/v2").unwrap();
    assert_eq!(op.identity(), json!({
        "operation":"gen-task/inpaint", "query":{}, "headers":{}, "multipart":false,
        "parts":[], "body":{
            "modelPreset":"v1", "fillType":"outpaint",
            "baseImageMediaId":"1943547603237249965",
            "maskMediaId":"1943547603237249966",
            "maskedImageMediaId":"1943547603237249967",
            "strength":0.25, "seed":0, "prompt":"red scarf"
        }
    }));
    let redraw = request(json!({
        "fillType":"inpaint", "baseImageMediaId":"existing-image"
    }), None);
    let op = operation(&redraw, "https://api.pixai.art/v2/").unwrap();
    assert_eq!(op.data(), &json!({
        "modelPreset":"v1", "fillType":"inpaint", "baseImageMediaId":"existing-image"
    }));
    assert_eq!(wire::prompt_rule(Some(row())), PromptRule::Optional);
    assert_eq!(wire::max_output_count(Some(row())), 1);
    assert!(wire::controls(row()).contains(&"baseImageMediaId".into()));
    assert_eq!(plan::propose_mode(&json!({"parameters":redraw.parameters}), Some(row())).unwrap(), "image-to-image");
}

#[test]
fn invalid_pairs_ids_and_options_fail_closed_before_submission() {
    for params in [
        json!({"fillType":"outpaint","baseImageMediaId":"base"}),
        json!({"fillType":"inpaint","baseImageMediaId":"base","maskMediaId":"mask"}),
        json!({"fillType":"inpaint","baseImageMediaId":"base","maskedImageMediaId":"masked"}),
        json!({"fillType":"inpaint","baseImageMediaId":"https://example.invalid/a"}),
        json!({"fillType":"inpaint","baseImageMediaId":1943547603237249965u64}),
        json!({"fillType":"invalid","baseImageMediaId":"base"}),
        json!({"fillType":"inpaint","baseImageMediaId":"base","strength":0.255}),
        json!({"fillType":"inpaint","baseImageMediaId":"base","strength":-0.01}),
        json!({"fillType":"inpaint","baseImageMediaId":"base","seed":-1}),
        json!({"fillType":"inpaint","baseImageMediaId":"base","width":512}),
        json!({"fillType":"inpaint","baseImageMediaId":"base","modelPreset":"v2"}),
    ] {
        assert!(operation(&request(params.clone(), None), "https://api.pixai.art/v2").is_err(), "{params}");
    }
    let mut valid = request(json!({"fillType":"inpaint","baseImageMediaId":"base"}), None);
    for base in ["https://api.pixai.art/v1", "https://api.pixai.art.example.invalid/v2", "http://api.pixai.art/v2"] {
        assert!(operation(&valid, base).is_err(), "{base}");
    }
    valid.prompt = Some("x".repeat(10001));
    assert!(operation(&valid, "https://api.pixai.art/v2").is_err());
    valid.prompt = None;
    valid.references.push(crate::services::media_request::Reference {
        kind: Kind::Image, role: "image".into(), path: Some("do-not-read.png".into()),
        output_id: None, url: None, data_url: None,
    });
    let connection = cjson!({"baseUrl":"https://api.pixai.art/v2"});
    assert!(crate::services::provider::preflight(
        &connection, row(), &valid, &valid.parameters, &cjson!({})
    ).is_err());
}

#[test]
fn terminal_response_requires_original_task_and_safe_exact_image() {
    let terminal = json!({"id":"job-1","taskKind":"inpaint","status":"completed","outputs":{"mediaIds":["media-1"]}});
    assert!(validate_task("job-1", &terminal).is_ok());
    assert!(validate_task("job-2", &terminal).is_err());
    assert!(validate_task("job-1", &json!({"id":"job-1","taskKind":"i2v-inhouse"})).is_err());
    assert!(validate_task("job-1", &json!({"taskKind":"inpaint"})).is_err());
    assert!(matches!(completed(&terminal).unwrap(), Completed::Lookup(id) if id == "media-1"));
    let direct = json!({"outputs":{"mediaIds":["media-1"],"mediaUrls":["https://cdn.example.invalid/result.png"]}});
    assert!(matches!(completed(&direct).unwrap(), Completed::Artifact(file) if file.kind == Kind::Image && file.url == "https://cdn.example.invalid/result.png"));
    for invalid in [
        json!({"outputs":{"mediaIds":[],"mediaUrls":[]}}),
        json!({"outputs":{"mediaIds":["one","two"]}}),
        json!({"outputs":{"mediaIds":["media-1"],"mediaUrls":["http://example.invalid/file"]}}),
        json!({"outputs":{"mediaUrls":["data:image/png;base64,AA=="]}}),
        json!({"outputs":{"mediaIds":["media-1"],"mediaUrls":["https://example.invalid/a","https://example.invalid/b"]}}),
    ] {
        assert!(completed(&invalid).is_err(), "{invalid}");
    }
    let target = json!({"id":"media-1","type":"IMAGE","fileUrl":"https://cdn.example.invalid/result.png"});
    assert!(matches!(resolved_media("media-1", &json!([{"id":"other","type":"VIDEO"},target.clone()])).unwrap(), Outcome::Complete(files) if files.len() == 1 && files[0].url == "https://cdn.example.invalid/result.png"));
    for invalid in [
        json!([]),
        json!([{"id":"other","type":"IMAGE","fileUrl":"https://example.invalid/a"}]),
        json!([target.clone(), target.clone()]),
        json!([{"id":"media-1","type":"VIDEO","fileUrl":"https://example.invalid/a"}]),
        json!([{"id":"media-1","type":"IMAGE","thumbnailUrl":"https://example.invalid/a"}]),
        json!([{"id":"media-1","type":"IMAGE","fileUrl":"https://user:secret@example.invalid/a"}]),
    ] {
        assert!(resolved_media("media-1", &invalid).is_err(), "{invalid}");
    }
}

#[tokio::test]
async fn media_id_lookup_is_one_bounded_get_on_pinned_api_not_the_artifact_host() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") && request.len() < 8192 {
            let mut chunk = [0u8; 512];
            let count = stream.read(&mut chunk).await.unwrap();
            assert_ne!(count, 0);
            request.extend_from_slice(&chunk[..count]);
        }
        let head = String::from_utf8(request).unwrap().to_ascii_lowercase();
        assert!(head.starts_with("get /v2/media/batch?ids=media-1 http/1.1\r\n"), "{head}");
        assert!(head.contains("authorization: bearer fixture-only\r\n"));
        let body = br#"[{"id":"media-1","type":"IMAGE","fileUrl":"https://cdn.example.invalid/result.png"}]"#;
        stream.write_all(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        ).as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
    });
    // Production poll separately requires the fixed direct PixAI origin;
    // invoke only the internal result helper against a synthetic loopback.
    let conn = ConfigValue::from_serde(&json!({
        "baseUrl":format!("http://{address}/v2"), "adapter":"generator",
        "allowLocalHttp":true, "allowInsecureLocalhost":true, "requestTimeoutMs":5000
    })).unwrap();
    let pinned = PinnedConnection::from_test(conn, HashMap::from([
        ("authorization".into(), "Bearer fixture-only".into())
    ]));
    let cancel = CancellationToken::new();
    let session = Session {model:row(),pinned:&pinned,cancel:&cancel,max:1_000_000};
    let obj = json!({"id":"job-1","taskKind":"inpaint","status":"completed","outputs":{"mediaIds":["media-1"]}});
    validate_task("job-1", &obj).unwrap();
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), finish_completed(&session, &obj)).await.unwrap().unwrap();
    assert!(matches!(result, Outcome::Complete(files) if files.len() == 1 && files[0].url == "https://cdn.example.invalid/result.png"));
    tokio::time::timeout(std::time::Duration::from_secs(5), server).await.unwrap().unwrap();
}
