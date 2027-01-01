use super::*;
use crate::{
    compat::value::Value as ConfigValue, router::catalog,
    services::media_request::Request,
};
use std::collections::HashMap;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const ID: &str = "11111111-2222-4333-8444-555555555555";
const OTHER: &str = "11111111-2222-4333-8444-555555555556";

fn profile() -> ConfigValue {
    ConfigValue::from_serde(&json!({
        "provider":"luma-agents","adapter":"generator",
        "baseUrl":"https://agents.lumalabs.ai/v1","baseUrlMode":"api-prefix",
        "auth":{"type":"bearer","origin":"https://agents.lumalabs.ai",
                "secretEnv":"LUMA_AGENTS_API_KEY"}
    })).unwrap()
}

fn request(id: &str, prompt: &str) -> Request {
    Request {
        request_id: Some("fixture".into()),
        connection: Some("agents".into()),
        model: Some(id.into()),
        mode: "text-to-image".into(),
        prompt: Some(prompt.into()),
        references: Vec::new(),
        parameters: json!({}),
        wait: false,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

fn row(id: &str) -> &'static Model {
    catalog::get().unwrap().model("luma-agents", id).unwrap()
}

fn encode(id: &str, params: &Value, prompt: &str, conn: &ConfigValue) -> Result<Operation> {
    Input {
        model: row(id),
        request: &request(id, prompt),
        refs: &[],
        parameters: params,
        connection: conn,
    }.prepare()
}

fn data(id: &str, state: &str) -> Value {
    json!({"id":ID,"model":id,"type":"image","state":state,"output":[],
           "usage":null,"failure_reason":null})
}

fn resp(status: u16, data: &Value) -> ApiResponse {
    ApiResponse {
        status,
        bytes: serde_json::to_vec(data).unwrap(),
        mime: "application/json".into(),
        request_id: None,
    }
}

#[test]
fn exact_direct_profile_and_models_never_fall_back_to_dream_machine() {
    let c = profile();
    assert!(validate_luma_agents_profile(&c).is_ok());
    for (key, value) in [
        ("provider", "luma"),
        ("adapter", "openai-images"),
        ("baseUrl", "https://api.lumalabs.ai/dream-machine/v1"),
        ("baseUrl", "https://agents.lumalabs.ai.example.invalid/v1"),
        ("baseUrl", "https://agents.lumalabs.ai/v1/other"),
        ("baseUrl", "http://agents.lumalabs.ai/v1"),
        ("baseUrlMode", "origin"),
    ] {
        let mut wrong = c.clone();
        wrong[key] = value.into();
        assert!(encode("uni-1", &json!({}), "fixture", &wrong).is_err());
    }
    for (key, value) in [
        ("type", "cookie"), ("origin", "https://api.lumalabs.ai"),
        ("secretEnv", "NUMERA_LUMA_API_KEY"),
    ] {
        let mut wrong = c.clone();
        wrong["auth"][key] = value.into();
        assert!(validate_luma_agents_profile(&wrong).is_err());
    }
    let mut wrong = c.clone();
    wrong["query"] = ConfigValue::from_serde(&json!({"redirect":"other"})).unwrap();
    assert!(validate_luma_agents_profile(&wrong).is_err());

    for id in ["uni-1", "uni-1-max"] {
        let model = row(id);
        assert!(model.require("text-to-image").is_ok());
        assert!(model.require("image-to-image").is_err());
        assert!(model.require("text-to-video").is_err());
        assert!(model.limits["unit_usd"].is_null());
        let operation = encode(
            id, &json!({"style":"manga","aspect_ratio":"2:3","output_format":"png","count":1}),
            "synthetic prompt", &c,
        ).unwrap();
        assert_eq!(operation.path, "generations");
        assert!(!operation.multipart);
        assert_eq!(operation.data(), &json!({"model":id,"type":"image","prompt":"synthetic prompt",
                                             "style":"manga","aspect_ratio":"2:3","output_format":"png"}));
        assert!(crate::router::wire::controls(model).contains(&"style".to_owned()));
        assert_eq!(crate::router::wire::control_specs(model)["style"]["type"], "string");
        assert_eq!(crate::router::wire::max_output_count(Some(model)), 1);
    }
    assert!(catalog::get().unwrap().model("luma", "uni-1").is_err());
    assert_eq!(catalog::get().unwrap().model("luma", "photon-1").unwrap().engine, "luma-image");
    let old = crate::router::brand::resolve_serving_provider("luma", "generator", "", "luma-image");
    let new = crate::router::brand::resolve_serving_provider("luma-agents", "generator", "", ENGINE);
    assert_eq!(old, "luma");
    assert_eq!(new, "luma-agents");
    let icon = crate::studio::icons::icon_meta("luma-agents");
    assert_eq!(icon["provider_id"], "luma-agents");
    assert!(icon["dark_file"].as_str().unwrap().contains("luma-dark.png"));
    assert!(icon["light_file"].as_str().unwrap().contains("luma-light.png"));
}

#[test]
fn only_documented_image_parameters_are_bound() {
    let c = profile();
    for ratio in RATIOS {
        assert!(encode("uni-1", &json!({"aspect_ratio":ratio}), "fixture", &c).is_ok());
    }
    for ratio in PORTRAIT {
        assert!(encode("uni-1-max", &json!({"aspect_ratio":ratio,"style":"manga"}), "fixture", &c).is_ok());
    }
    assert!(encode("uni-1", &json!({"style":"manga","aspect_ratio":null,"output_format":null}), "fixture", &c).is_ok());
    for params in [
        json!({"style":"manga","aspect_ratio":"1:1"}),
        json!({"style":"other"}), json!({"aspect_ratio":"4:3"}),
        json!({"output_format":"webp"}), json!({"count":2}),
        json!({"count":"1"}), json!({"n":2}), json!({"model":"ray-3.2"}),
        json!({"type":"image_edit"}), json!({"web_search":true}),
        json!({"image_ref":[]}), json!({"source":{"url":"https://example.invalid"}}),
        json!({"resolution":"2K"}), json!({"aspect_ratio":1}),
    ] {
        assert!(encode("uni-1", &params, "fixture", &c).is_err(), "{params}");
    }
    assert!(encode("uni-1", &json!({}), "", &c).is_err());
    assert!(encode("uni-1", &json!({}), &"a".repeat(6001), &c).is_err());
    assert!(encode("uni-1", &json!({}), &"a".repeat(6000), &c).is_ok());
}

#[test]
fn response_requires_exact_identity_terminal_type_and_one_https_image() {
    let m = row("uni-1");
    let queued = data(&m.id, "queued");
    let Outcome::Pending(handle) = response(m, resp(201, &queued), None).unwrap() else {
        panic!("expected pending handle");
    };
    assert_eq!(handle["id"], ID);
    assert_eq!(handle["engine"], ENGINE);
    assert!(matches!(response(m, resp(200, &data(&m.id, "processing")), Some(ID)).unwrap(),
                     Outcome::Pending(Value::Null)));
    assert!(matches!(response(m, resp(200, &data(&m.id, "failed")), Some(ID)).unwrap(),
                     Outcome::Failed("failed")));
    let mut finished = data(&m.id, "completed");
    finished["output"] = json!([{"type":"image","url":"https://example.invalid/image.png?sig=synthetic"}]);
    let Outcome::Complete(outputs) = response(m, resp(200, &finished), Some(ID)).unwrap() else {
        panic!("expected complete");
    };
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].kind, Kind::Image);
    assert_eq!(outputs[0].url, finished["output"][0]["url"].as_str().unwrap());
    for (key, value) in [
        ("id", json!(OTHER)), ("id", json!("not-a-uuid")), ("id", Value::Null),
        ("model", json!("uni-1-max")), ("model", Value::Null),
        ("type", json!("video")), ("type", Value::Null),
        ("state", json!("success")), ("state", Value::Null),
        ("output", json!([])),
        ("output", json!([{"type":"video","url":"https://example.invalid/x"}])),
        ("output", json!([{"type":"image","url":"http://example.invalid/x"}])),
        ("output", json!([{"type":"image","url":"data:image/png;base64,AA=="}])),
        ("output", json!([{"type":"image","url":"https://user:pass@example.invalid/x"}])),
        ("output", json!([{"type":"image","url":"https://example.invalid/x"},{"type":"image","url":"https://example.invalid/y"}])),
    ] {
        let mut bad = finished.clone();
        bad[key] = value;
        assert!(response(m, resp(200, &bad), Some(ID)).is_err(), "{key}");
    }
    assert!(response(m, resp(200, &queued), None).is_err());
    assert!(response(m, resp(201, &queued), Some(ID)).is_err());
}

#[tokio::test]
async fn actual_http_seam_submits_once_then_reads_original_generation() {
    // The production profile refuses a loopback base. Exercise only private
    // post/get transport helpers with a synthetic pinned fixture after preparing
    // against the official profile. No production destination exception exists.
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let actual_profile = profile();
    let operation = encode("uni-1", &json!({"style":"auto"}), "fixture", &actual_profile).unwrap();
    let mut local = actual_profile.clone();
    local["baseUrl"] = format!("http://{address}/v1").into();
    assert!(validate_luma_agents_profile(&local).is_err());
    let headers = HashMap::from([("Authorization".into(), "Bearer synthetic-fixture".into())]);
    let pin = PinnedConnection::from_test(local, headers);
    assert!(validate_pin(&pin).is_err());
    let task = tokio::spawn(async move {
        for (method, path, state, status) in [
            ("POST", "/v1/generations".to_owned(), "queued", "201 Created"),
            ("GET", format!("/v1/generations/{ID}"), "completed", "200 OK"),
        ] {
            let (mut socket, _) = server.accept().await.unwrap();
            let mut buf = Vec::new();
            let end = loop {
                let mut chunk = [0u8; 1024];
                let n = socket.read(&mut chunk).await.unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&chunk[..n]);
                assert!(buf.len() < 16384);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };
            let head = std::str::from_utf8(&buf[..end]).unwrap().to_owned();
            assert!(head.starts_with(&format!("{method} {path} HTTP/1.1")));
            assert!(head.to_ascii_lowercase().contains("authorization: bearer synthetic-fixture"));
            let n: usize = head.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.eq_ignore_ascii_case("content-length").then(|| value.trim().parse().unwrap())
            }).unwrap_or(0);
            while buf.len() - end < n {
                let mut chunk = [0u8; 1024];
                let read = socket.read(&mut chunk).await.unwrap();
                assert!(read > 0);
                buf.extend_from_slice(&chunk[..read]);
            }
            if method == "POST" {
                let body: Value = serde_json::from_slice(&buf[end..end+n]).unwrap();
                assert_eq!(body, json!({"model":"uni-1","type":"image","prompt":"fixture","style":"auto"}));
            } else {
                assert_eq!(n, 0);
            }
            let mut obj = data("uni-1", state);
            if state == "completed" {
                obj["output"] = json!([{"type":"image","url":"https://example.invalid/fixture.png"}]);
            }
            let text = obj.to_string();
            socket.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len()).as_bytes()).await.unwrap();
        }
    });
    let cancel = CancellationToken::new();
    let session = Session { model: row("uni-1"), pinned: &pin, cancel: &cancel, max: 65536 };
    let bounded = async {
        let Outcome::Pending(handle) = post(&session, operation.data().clone()).await.unwrap() else {
            panic!("expected pending");
        };
        let original = handle["id"].as_str().unwrap();
        assert_eq!(original, ID);
        assert!(matches!(get(&session, original).await.unwrap(), Outcome::Complete(items) if items.len() == 1));
        task.await.unwrap();
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), bounded).await.unwrap();
}
