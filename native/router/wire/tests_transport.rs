use super::{Input, Outcome, cancel, minimum_poll_ms, poll, replies, submit};
use crate::{
    compat::value::json as cjson, config::snapshot_credentials, http::api::ApiResponse,
    media::Kind, router::catalog::Model, runtime_paths::RuntimePaths,
    services::media_request::Request,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::{collections::HashMap, io::Write};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_util::sync::CancellationToken;

const TINY_PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R',
];

fn expect_complete(out: Outcome, count: usize) {
    match out {
        Outcome::Complete(v) => assert_eq!(v.len(), count),
        _ => panic!("expected Complete"),
    }
}

fn expect_draft(out: Outcome, count: usize, draft: &str) {
    match out {
        Outcome::Draft(v, d) => {
            assert_eq!(v.len(), count);
            assert_eq!(d, draft);
        }
        _ => panic!("expected Draft"),
    }
}

fn model(provider: &str, id: &str, engine: &str, modes: &[&str]) -> Model {
    Model {
        provider: provider.into(),
        id: id.into(),
        name: id.into(),
        modes: modes.iter().map(|s| (*s).into()).collect(),
        engine: engine.into(),
        limits: json!({}),
        note: None,
    }
}

fn resp(status: u16, body: Vec<u8>) -> ApiResponse {
    ApiResponse {
        status,
        bytes: body,
        mime: "application/json".into(),
        request_id: None,
    }
}

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in entries {
            writer.start_file(*name, opts).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn replies_parse_all_mime_types_archives_images_and_jobs() {
    let b64_png = STANDARD.encode(TINY_PNG);
    assert!(
        replies::bytes(Kind::Image, TINY_PNG)
            .unwrap()
            .url
            .starts_with("data:image/png;base64,")
    );
    assert!(replies::bytes(Kind::Image, &[0xff, 0xd8, 0xff, 0]).is_ok());
    assert!(replies::bytes(Kind::Image, b"RIFF0000WEBP").is_ok());
    assert!(replies::bytes(Kind::Image, b"GIF89a").is_ok());
    assert!(replies::bytes(Kind::Video, b"\0\0\0\x18ftypmp42").is_ok());
    assert!(replies::bytes(Kind::Audio, b"RIFF0000WAVE").is_ok());
    assert!(replies::bytes(Kind::Audio, b"fLaC\0").is_ok());
    assert!(replies::bytes(Kind::Audio, b"ID3\x04").is_ok());
    assert!(replies::bytes(Kind::Model3d, b"glTF\x02\0\0\0").is_ok());
    assert!(replies::bytes(Kind::Image, b"bad").is_err());

    // Reject unsafe URLs
    assert!(replies::artifact(Kind::Image, "http://insecure.example/a.png").is_err());
    assert!(replies::artifact(Kind::Image, "https://user:pw@example.com/a.png").is_err());
    assert!(replies::artifact(Kind::Image, "https://example.com/a.png#frag").is_err());
    assert!(replies::artifact(Kind::Image, "https://example.com/a.png").is_ok());

    // NovelAI ZIP & single/multi JSON
    let nai = model("novelai", "nai", "novel-image", &["text-to-image"]);
    let z = zip_bytes(&[("0.png", TINY_PNG)]);
    expect_complete(
        replies::parse(&nai, "https://image.novelai.net", resp(200, z), 1_000_000).unwrap(),
        1,
    );
    let j = serde_json::to_vec(&json!({"image": b64_png})).unwrap();
    expect_complete(
        replies::parse(&nai, "https://image.novelai.net", resp(200, j), 1_000_000).unwrap(),
        1,
    );
    let j2 = serde_json::to_vec(&json!({"images":[{"image": b64_png}]})).unwrap();
    expect_complete(
        replies::parse(&nai, "https://image.novelai.net", resp(200, j2), 1_000_000).unwrap(),
        1,
    );

    // Gemini inline image (skipping thought part)
    let gm = model("google", "g", "gemini-image", &["text-to-image"]);
    let gj = serde_json::to_vec(&json!({"candidates":[{"content":{"parts":[{"thought":true},{"inlineData":{"mimeType":"image/png","data":b64_png}}]}}]})).unwrap();
    expect_complete(
        replies::parse(
            &gm,
            "https://generativelanguage.googleapis.com",
            resp(200, gj),
            1_000_000,
        )
        .unwrap(),
        1,
    );

    // Venice image JSON & binary
    let vi = model("venice", "v", "venice-image", &["text-to-image"]);
    let vj = serde_json::to_vec(&json!({"images":[b64_png]})).unwrap();
    assert!(replies::parse(&vi, "https://api.venice.ai", resp(200, vj), 1_000_000).is_ok());
    assert!(
        replies::parse(
            &vi,
            "https://api.venice.ai",
            resp(200, TINY_PNG.to_vec()),
            1_000_000
        )
        .is_ok()
    );

    // OpenAI image URL, b64, safety rejection, fallback rejection
    let oi = model("openai", "gpt", "openai-image", &["text-to-image"]);
    let oj = serde_json::to_vec(&json!({"data":[{"url":"https://example.com/1.png"}]})).unwrap();
    assert!(replies::parse(&oi, "https://api.openai.com/v1", resp(200, oj), 1_000_000).is_ok());
    let osafe = serde_json::to_vec(&json!({"data":[{"is_image_safe":false}]})).unwrap();
    assert!(
        replies::parse(
            &oi,
            "https://api.openai.com/v1",
            resp(200, osafe),
            1_000_000
        )
        .is_err()
    );
    let ofb = serde_json::to_vec(&json!({"is_fallback":true})).unwrap();
    assert!(replies::parse(&oi, "https://api.openai.com/v1", resp(200, ofb), 1_000_000).is_err());

    // Deep video direct URL
    let dv = model("deepinfra", "w", "deep-video", &["text-to-video"]);
    let dj = serde_json::to_vec(&json!({"video_url":"https://example.com/v.mp4"})).unwrap();
    assert!(matches!(
        replies::parse(
            &dv,
            "https://api.deepinfra.com/v1",
            resp(200, dj),
            1_000_000
        )
        .unwrap(),
        Outcome::Complete(_)
    ));

    // Pending job handle parsers across engines
    assert!(
        replies::job(
            &model("kling", "k", "kling", &["text-to-video"]),
            "https://api-singapore.klingai.com",
            &json!({"data":{"id":"k1"}})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &model("higgsfield", "h", "higgsfield", &["text-to-video"]),
            "https://api.higgsfield.ai",
            &json!({"request_id":"h1","status_url":"https://api.higgsfield.ai/requests/h1/status"})
        )
        .is_ok()
    );
    assert!(replies::job(&model("venice","v","venice-video",&["text-to-video"]), "https://api.venice.ai", &json!({"queue_id":"q1","download_url":"https://private-share.venice.ai/v1/share/read/abc"})).is_ok());
    assert!(
        replies::job(
            &model("tripo", "t", "tripo", &["text-to-3d"]),
            "https://openapi.tripo3d.ai/v3",
            &json!({"data":{"task_id":"t1"}})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &model("uncensored", "u", "uncensored-image", &["text-to-image"]),
            "https://api.uncensored.com",
            &json!({"job_id":"u1"})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &model("vertex", "veo", "veo", &["text-to-video"]),
            "https://aiplatform.googleapis.com/v1",
            &json!({"name":"projects/p/locations/l/publishers/google/models/veo/operations/op1"})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &model("adobe", "ff", "firefly-image", &["text-to-image"]),
            "https://firefly-api.adobe.io",
            &json!({"statusUrl":"https://firefly-api.adobe.io/v4/status/j1","jobId":"j1"})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &model("bfl", "b", "bfl-image", &["text-to-image"]),
            "https://api.bfl.ai/v1",
            &json!({"id":"b1","polling_url":"https://api.eu.bfl.ai/v1/get_result?id=b1"})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &model("bfl", "b", "bfl-image", &["text-to-image"]),
            "https://api.bfl.ai/v1",
            &json!({"id":"b1","polling_url":"https://evil.example/v1/get_result?id=b1"})
        )
        .is_err()
    );
    assert!(
        replies::job(
            &model("openrouter", "o", "openrouter-video", &["text-to-video"]),
            "https://openrouter.ai/api/v1",
            &json!({"id":"o1","polling_url":"https://openrouter.ai/api/v1/videos/o1"})
        )
        .is_ok()
    );
    assert!(replies::job(&model("surplus","s","surplus-video",&["text-to-video"]), "https://api.surplusintelligence.ai/v1", &json!({"id":"s1","poll_url":"https://api.surplusintelligence.ai/v1/video/generations/s1"})).is_ok());
    assert!(replies::job(&model("surplus","s","surplus-music",&["text-to-audio"]), "https://api.surplusintelligence.ai/v1", &json!({"id":"s2","poll_url":"https://api.surplusintelligence.ai/v1/music/generations/s2"})).is_ok());
}

#[test]
fn minimum_poll_intervals_match_engines() {
    assert_eq!(minimum_poll_ms("pixai-image", 0), 5_000);
    assert_eq!(minimum_poll_ms("runway", 0), 5_000);
    assert_eq!(minimum_poll_ms("civitai", 0), 2_000);
    assert_eq!(minimum_poll_ms("civitai", 4), 30_000);
    assert_eq!(minimum_poll_ms("civitai", 9), 30_000);
    assert_eq!(minimum_poll_ms("meshy", 0), 5_000);
    assert_eq!(minimum_poll_ms("higgsfield", 0), 2_000);
    assert_eq!(minimum_poll_ms("kling", 0), 2_000);
}

async fn mock_server(
    replies: Vec<(&'static str, Vec<u8>)>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        for (status, body) in replies {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf).await;
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
        }
    });
    (url, task)
}

#[tokio::test]
async fn transport_submit_and_tasks_poll_cancel_loopback() {
    let (base, server) = mock_server(vec![
        (
            "200 OK",
            serde_json::to_vec(&json!({"data":[{"url":"https://example.com/1.png"}]})).unwrap(),
        ),
        (
            "200 OK",
            serde_json::to_vec(&json!({"status":"processing","id":"t1"})).unwrap(),
        ),
        (
            "200 OK",
            serde_json::to_vec(&json!({"status":"failed","id":"t1"})).unwrap(),
        ),
        (
            "200 OK",
            serde_json::to_vec(&json!({"status":"cancelled","id":"t1"})).unwrap(),
        ),
        (
            "200 OK",
            serde_json::to_vec(
                &json!({"status":"succeeded","id":"t1","output":"https://example.com/out.mp4"}),
            )
            .unwrap(),
        ),
        (
            "200 OK",
            serde_json::to_vec(&json!({"status":"cancelled"})).unwrap(),
        ),
    ])
    .await;

    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".ci-work")
        .join(format!("wire-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = RuntimePaths::new(&tmp).unwrap();
    let conn = cjson!({
        "baseUrl": base,
        "adapter": "generator",
        "auth": { "type": "bearer", "apiKey": "fake-key" },
        "allowLocalHttp": true,
        "allowInsecureLocalhost": true,
        "timeoutMs": 5000,
    });
    let env: HashMap<String, String> = HashMap::new();
    let pinned = snapshot_credentials(&conn, &env, &rt).await.unwrap();
    let cancel_tok = CancellationToken::new();

    // submit JSON
    let om = model("openai", "gpt-image-2", "openai-image", &["text-to-image"]);
    let r = Request {
        request_id: Some("r1".into()),
        connection: None,
        model: Some("gpt-image-2".into()),
        mode: "text-to-image".into(),
        prompt: Some("hi".into()),
        parameters: json!({}),
        references: vec![],
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    };
    let op = Input {
        model: &om,
        request: &r,
        refs: &[],
        parameters: &r.parameters,
        connection: &conn,
    }
    .prepare()
    .unwrap();
    let out = submit(
        &Input {
            model: &om,
            request: &r,
            refs: &[],
            parameters: &r.parameters,
            connection: &conn,
        },
        &pinned,
        op,
        "r1",
        1_000_000,
        &cancel_tok,
    )
    .await
    .unwrap();
    expect_complete(out, 1);

    // poll pending -> failed -> cancelled -> succeeded
    let rw = model("runway", "gen4.5", "runway", &["text-to-video"]);
    let handle = json!({"kind":"generator","engine":"runway","id":"t1","detail":{}});
    assert!(matches!(
        poll(&rw, &handle, &pinned, 1_000_000, &cancel_tok)
            .await
            .unwrap(),
        Outcome::Pending(_)
    ));
    assert!(matches!(
        poll(&rw, &handle, &pinned, 1_000_000, &cancel_tok)
            .await
            .unwrap(),
        Outcome::Failed("failed")
    ));
    assert!(matches!(
        poll(&rw, &handle, &pinned, 1_000_000, &cancel_tok)
            .await
            .unwrap(),
        Outcome::Failed("cancelled")
    ));
    expect_complete(
        poll(&rw, &handle, &pinned, 1_000_000, &cancel_tok)
            .await
            .unwrap(),
        1,
    );

    // cancel supported + unsupported
    let res = cancel(&rw, &handle, &pinned, &cancel_tok).await.unwrap();
    assert_eq!(res["upstream_cancellation"], "requested");
    let kl = model("kling", "k", "kling", &["text-to-video"]);
    let kh = json!({"kind":"generator","engine":"kling","id":"k1","detail":{}});
    let res2 = cancel(&kl, &kh, &pinned, &cancel_tok).await.unwrap();
    assert_eq!(res2["upstream_cancellation"], "not_supported");

    server.await.unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn transport_multipart_headers_and_special_polls_loopback() {
    let png_b64 = STANDARD.encode(TINY_PNG);
    let png_data = format!("data:image/png;base64,{png_b64}");

    // Server captures request head for header/multipart assertions on submit.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let base_clone = base.clone();
    let server = tokio::spawn(async move {
        let replies: Vec<(&str, &str, Vec<u8>)> = vec![
            // 1. openai-image multipart edit
            ("200 OK", "application/json", serde_json::to_vec(&json!({"data":[{"b64_json": png_b64}]})).unwrap()),
            // 2. higgsfield submit (Idempotency-Key)
            ("200 OK", "application/json", serde_json::to_vec(&json!({"request_id":"hf1","status_url": format!("{base_clone}/requests/hf1/status")})).unwrap()),
            // 3. adobe submit (x-api-key)
            ("200 OK", "application/json", serde_json::to_vec(&json!({"jobId":"ad1","statusUrl": format!("{base_clone}/v4/status/ad1")})).unwrap()),
            // 4. kling poll -> draft
            ("200 OK", "application/json", serde_json::to_vec(&json!({"data":[{"id":"k1","status":"completed","outputs":[{"type":"video","id":"dr1","url":"https://example.com/k.mp4"}]}]})).unwrap()),
            // 5. venice-video poll -> binary mp4
            ("200 OK", "video/mp4", b"\0\0\0\x18ftypmp42".to_vec()),
            // 6. pixai-image poll -> 404 pending
            ("404 Not Found", "application/json", b"{}".to_vec()),
            // 7. pixai-image poll -> completed mediaUrls
            ("200 OK", "application/json", serde_json::to_vec(&json!({"id":"px1","status":"completed","outputs":{"mediaUrls":["https://example.com/p.png"]}})).unwrap()),
            // 8. veo poll -> pending
            ("200 OK", "application/json", serde_json::to_vec(&json!({"name":"projects/p/locations/l/publishers/google/models/veo/operations/op1","done":false})).unwrap()),
            // 9. veo poll -> error
            ("200 OK", "application/json", serde_json::to_vec(&json!({"name":"projects/p/locations/l/publishers/google/models/veo/operations/op1","error":{"code":500}})).unwrap()),
            // 10. veo poll -> done
            ("200 OK", "application/json", serde_json::to_vec(&json!({"name":"projects/p/locations/l/publishers/google/models/veo/operations/op1","done":true,"response":{"videos":[{"bytesBase64Encoded": STANDARD.encode(b"\0\0\0\x18ftypmp42")}]}})).unwrap()),
            // 11. meta-video poll -> status done
            ("200 OK", "application/json", serde_json::to_vec(&json!({"id":"mv1","status":"completed"})).unwrap()),
            // 12. meta-video content fetch
            ("200 OK", "video/mp4", b"\0\0\0\x18ftypmp42".to_vec()),
            // 13. openrouter-video poll -> status done
            ("200 OK", "application/json", serde_json::to_vec(&json!({"id":"or1","status":"completed","unsigned_urls":[format!("{base_clone}/videos/or1/content?index=0")]})).unwrap()),
            // 14. openrouter-video content fetch
            ("200 OK", "video/mp4", b"\0\0\0\x18ftypmp42".to_vec()),
            // 15. surplus-video poll -> status done
            ("200 OK", "application/json", serde_json::to_vec(&json!({"id":"sv1","status":"completed","results":[{"url": format!("{base_clone}/media/artifacts/sv1/0"),"artifact_index":0}]})).unwrap()),
            // 16. surplus-video artifact fetch
            ("200 OK", "video/mp4", b"\0\0\0\x18ftypmp42".to_vec()),
            // 17. meshy completed
            ("200 OK", "application/json", serde_json::to_vec(&json!({"id":"m1","status":"SUCCEEDED","output":{"model_urls":{"glb":"https://example.com/m.glb"}}})).unwrap()),
            // 18. tripo completed
            ("200 OK", "application/json", serde_json::to_vec(&json!({"data":{"task_id":"tr1","status":"success","output":{"model_url":"https://example.com/t.glb"}}})).unwrap()),
            // 19. uncensored completed
            ("200 OK", "application/json", serde_json::to_vec(&json!({"job_id":"u1","status":"completed","image_url":"https://example.com/u.png"})).unwrap()),
            // 20. civitai completed
            ("200 OK", "application/json", serde_json::to_vec(&json!({"id":"c1","status":"succeeded","steps":[{"output":{"images":[{"url":"https://example.com/c.png"}]}}]})).unwrap()),
            // 21. firefly-image completed
            ("200 OK", "application/json", serde_json::to_vec(&json!({"jobId":"ad1","status":"succeeded","result":{"outputs":[{"image":{"url":"https://example.com/f.png"}}]}})).unwrap()),
            // 22. replicate poll array
            ("200 OK", "application/json", serde_json::to_vec(&json!({"id":"rp1","status":"succeeded","output":["https://example.com/r.png"]})).unwrap()),
            // 23. replicate cancel
            ("200 OK", "application/json", b"{}".to_vec()),
            // 24. 202 empty pending
            ("202 Accepted", "application/json", b"".to_vec()),
            // 25. higgsfield completed
            ("200 OK", "application/json", serde_json::to_vec(&json!({"request_id":"hf1","status":"completed","video":{"url":"https://example.com/h.mp4"}})).unwrap()),
            // 26. venice-video JSON fallback uses detail.download
            ("200 OK", "application/json", serde_json::to_vec(&json!({"queue_id":"q1","status":"completed"})).unwrap()),
        ];
        for (status, mime, body) in replies {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf).await;
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
        }
    });

    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".ci-work")
        .join(format!("wire-ext-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = RuntimePaths::new(&tmp).unwrap();
    let conn = cjson!({
        "baseUrl": base,
        "adapter": "generator",
        "auth": { "type": "bearer", "apiKey": "fake-key" },
        "clientId": "adobe-cid",
        "projectId": "p",
        "location": "l",
        "allowLocalHttp": true,
        "allowInsecureLocalhost": true,
        "timeoutMs": 5000,
    });
    let env: HashMap<String, String> = HashMap::new();
    let pinned = snapshot_credentials(&conn, &env, &rt).await.unwrap();
    let tok = CancellationToken::new();

    let mk_req =
        |mode: &str, prompt: &str, refs: Vec<crate::services::media_request::Reference>| Request {
            request_id: Some("req-ext".into()),
            connection: None,
            model: Some("m".into()),
            mode: mode.into(),
            prompt: Some(prompt.into()),
            parameters: json!({}),
            references: refs,
            wait: true,
            output_subdirectory: None,
            filename_prefix: None,
        };

    // 1. openai-image multipart edit
    let mut om = model("openai", "gpt-image-2", "openai-image", &["image-to-image"]);
    om.limits = json!({"max_references":2});
    let in_ref = crate::services::media_request::Reference {
        kind: Kind::Image,
        role: "image".into(),
        path: None,
        output_id: None,
        url: Some(png_data.clone()),
        data_url: None,
    };
    let ref_obj = crate::media::fal::Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: png_data,
    };
    let r = mk_req("image-to-image", "edit", vec![in_ref]);
    let inp = Input {
        model: &om,
        request: &r,
        refs: &[ref_obj],
        parameters: &r.parameters,
        connection: &conn,
    };
    let op = inp.prepare().unwrap();
    expect_complete(
        submit(&inp, &pinned, op, "req-1", 1_000_000, &tok)
            .await
            .unwrap(),
        1,
    );

    // 2. higgsfield submit
    let hm = model("higgsfield", "hf", "higgsfield", &["text-to-video"]);
    let r = mk_req("text-to-video", "shot", vec![]);
    let inp = Input {
        model: &hm,
        request: &r,
        refs: &[],
        parameters: &r.parameters,
        connection: &conn,
    };
    let op = inp.prepare().unwrap();
    assert!(matches!(
        submit(&inp, &pinned, op, "req-hf", 1_000_000, &tok)
            .await
            .unwrap(),
        Outcome::Pending(_)
    ));

    // 3. adobe submit
    let am = model("adobe", "ff", "firefly-image", &["text-to-image"]);
    let r = mk_req("text-to-image", "sky", vec![]);
    let inp = Input {
        model: &am,
        request: &r,
        refs: &[],
        parameters: &r.parameters,
        connection: &conn,
    };
    let op = inp.prepare().unwrap();
    assert!(matches!(
        submit(&inp, &pinned, op, "req-ad", 1_000_000, &tok)
            .await
            .unwrap(),
        Outcome::Pending(_)
    ));

    // 4. kling draft
    let kl = model("kling", "k", "kling", &["text-to-video"]);
    let h = json!({"kind":"generator","engine":"kling","id":"k1","detail":{}});
    expect_draft(
        poll(&kl, &h, &pinned, 1_000_000, &tok).await.unwrap(),
        1,
        "dr1",
    );

    // 5. venice-video binary
    let vv = model("venice", "v", "venice-video", &["text-to-video"]);
    let vh = json!({"kind":"generator","engine":"venice-video","id":"q1","detail":{"download":"https://example.com/vv.mp4"}});
    expect_complete(poll(&vv, &vh, &pinned, 1_000_000, &tok).await.unwrap(), 1);

    // 6-7. pixai-image 404 pending -> completed
    let px = model("pixai", "p", "pixai-image", &["text-to-image"]);
    let ph = json!({"kind":"generator","engine":"pixai-image","id":"px1","detail":{}});
    assert!(matches!(
        poll(&px, &ph, &pinned, 1_000_000, &tok).await.unwrap(),
        Outcome::Pending(_)
    ));
    expect_complete(poll(&px, &ph, &pinned, 1_000_000, &tok).await.unwrap(), 1);

    // 8-10. veo pending -> error -> done
    let veo = model("vertex", "veo", "veo", &["text-to-video"]);
    let veoh = json!({"kind":"generator","engine":"veo","id":"op1","detail":{"operation":"projects/p/locations/l/publishers/google/models/veo/operations/op1"}});
    assert!(matches!(
        poll(&veo, &veoh, &pinned, 1_000_000, &tok).await.unwrap(),
        Outcome::Pending(_)
    ));
    assert!(matches!(
        poll(&veo, &veoh, &pinned, 1_000_000, &tok).await.unwrap(),
        Outcome::Failed("failed")
    ));
    expect_complete(
        poll(&veo, &veoh, &pinned, 1_000_000, &tok).await.unwrap(),
        1,
    );

    // 11-12. meta-video content
    let mv = model("meta", "mv", "meta-video", &["text-to-video"]);
    let mvh = json!({"kind":"generator","engine":"meta-video","id":"mv1","detail":{}});
    expect_complete(poll(&mv, &mvh, &pinned, 1_000_000, &tok).await.unwrap(), 1);

    // 13-14. openrouter-video content
    let orv = model("openrouter", "or", "openrouter-video", &["text-to-video"]);
    let orvh = json!({"kind":"generator","engine":"openrouter-video","id":"or1","detail":{}});
    expect_complete(
        poll(&orv, &orvh, &pinned, 1_000_000, &tok).await.unwrap(),
        1,
    );

    // 15-16. surplus-video artifact
    let sv = model("surplus", "sv", "surplus-video", &["text-to-video"]);
    let svh = json!({"kind":"generator","engine":"surplus-video","id":"sv1","detail":{}});
    expect_complete(poll(&sv, &svh, &pinned, 1_000_000, &tok).await.unwrap(), 1);

    // 17-22. meshy, tripo, uncensored, civitai, firefly-image, replicate
    for (p, id, eng, mode, h_id, detail) in [
        ("meshy", "m", "meshy", "text-to-3d", "m1", json!({})),
        ("tripo", "t", "tripo", "text-to-3d", "tr1", json!({})),
        (
            "uncensored",
            "u",
            "uncensored-image",
            "text-to-image",
            "u1",
            json!({}),
        ),
        ("civitai", "c", "civitai", "text-to-image", "c1", json!({})),
        (
            "adobe",
            "f",
            "firefly-image",
            "text-to-image",
            "ad1",
            json!({"status":"v4/status/ad1"}),
        ),
        (
            "replicate",
            "r",
            "replicate",
            "text-to-image",
            "rp1",
            json!({}),
        ),
    ] {
        let m = model(p, id, eng, &[mode]);
        let h = json!({"kind":"generator","engine":eng,"id":h_id,"detail":detail});
        expect_complete(poll(&m, &h, &pinned, 1_000_000, &tok).await.unwrap(), 1);
    }

    // 23. replicate cancel
    let rp = model("replicate", "r", "replicate", &["text-to-image"]);
    let rph = json!({"kind":"generator","engine":"replicate","id":"rp1","detail":{}});
    assert_eq!(
        cancel(&rp, &rph, &pinned, &tok).await.unwrap()["upstream_cancellation"],
        "requested"
    );

    // 24. 202 empty pending
    assert!(matches!(
        poll(&rp, &rph, &pinned, 1_000_000, &tok).await.unwrap(),
        Outcome::Pending(_)
    ));

    // 25. higgsfield completed
    let hfh = json!({"kind":"generator","engine":"higgsfield","id":"hf1","detail":{}});
    expect_complete(poll(&hm, &hfh, &pinned, 1_000_000, &tok).await.unwrap(), 1);

    // 26. venice-video JSON fallback
    expect_complete(poll(&vv, &vh, &pinned, 1_000_000, &tok).await.unwrap(), 1);

    // Bad handle guards (zero network calls)
    assert!(
        poll(
            &rp,
            &json!({"kind":"wrong","engine":"replicate","id":"x"}),
            &pinned,
            1_000_000,
            &tok
        )
        .await
        .is_err()
    );
    assert!(
        poll(
            &veo,
            &json!({"kind":"generator","engine":"veo","id":"op1","detail":{"operation":"bad"}}),
            &pinned,
            1_000_000,
            &tok
        )
        .await
        .is_err()
    );

    server.await.unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn xai_video_poll_preserves_provider_reported_usd_ticks() {
    let body = json!({
        "status":"done","request_id":"v1","video":{"url":"https://example.com/v.mp4"},
        "usage":{"cost_in_usd_ticks":6000000000u64,"input_tokens":21}
    });
    let (base, server) =
        mock_server(vec![("200 OK", serde_json::to_vec(&body).unwrap())]).await;
    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".ci-work")
        .join(format!("wire-xai-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = RuntimePaths::new(&tmp).unwrap();
    let conn = cjson!({"baseUrl":base,"adapter":"generator","auth":{"type":"bearer","apiKey":"fixture"},
        "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000});
    let pinned = snapshot_credentials(&conn, &HashMap::new(), &rt)
        .await
        .unwrap();
    let video = model(
        "xai",
        "grok-imagine-video-1.5-lite",
        "grok-video",
        &["text-to-video"],
    );
    let handle = json!({"kind":"generator","engine":"grok-video","id":"v1","detail":{}});
    let out = poll(&video, &handle, &pinned, 1_000_000, &CancellationToken::new())
        .await
        .unwrap();
    let Outcome::CompleteWithUsage(assets, usage) = out else {
        panic!("Expected xAI video usage");
    };
    assert_eq!(assets[0].url, "https://example.com/v.mp4");
    assert_eq!(
        usage,
        json!({"cost":0.6,"cost_in_usd_ticks":6000000000u64,"input_tokens":21})
    );
    server.await.unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
}
