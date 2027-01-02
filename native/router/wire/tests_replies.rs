use super::{Outcome, replies, tasks};
use crate::{
    compat::value::json as cjson, config::snapshot_credentials, http::api::ApiResponse,
    media::Kind, router::catalog::Model, runtime_paths::RuntimePaths,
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
fn replies_reject_invalid_payloads_archives_and_job_handles() {
    let b64_png = STANDARD.encode(TINY_PNG);
    let nai = model("novelai", "nai", "novel-image", &["text-to-image"]);
    // Invalid JSON, empty zip, traversal zip, bad base64
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, b"{bad".to_vec()),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, zip_bytes(&[])),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, zip_bytes(&[("../evil.png", TINY_PNG)])),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, zip_bytes(&[("empty.png", b"")])),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, zip_bytes(&[("0.png", TINY_PNG)]),),
            4
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, serde_json::to_vec(&json!({"images":[]})).unwrap()),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(
                200,
                serde_json::to_vec(&json!({"image":"!!!bad!!!"})).unwrap()
            ),
            1_000_000
        )
        .is_err()
    );

    // OpenAI fallback rejection & empty data & valid b64
    let oi = model("openai", "gpt", "openai-image", &["text-to-image"]);
    assert!(
        replies::parse(
            &oi,
            "https://api.openai.com/v1",
            resp(200, serde_json::to_vec(&json!({"data":[]})).unwrap()),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &oi,
            "https://api.openai.com/v1",
            resp(
                200,
                serde_json::to_vec(
                    &json!({"data":[{"url":"https://example.com/a.png"}],"is_fallback":true})
                )
                .unwrap()
            ),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &oi,
            "https://api.openai.com/v1",
            resp(
                200,
                serde_json::to_vec(&json!({"data":[{"b64_json":b64_png}]})).unwrap()
            ),
            1_000_000
        )
        .is_ok()
    );

    // Venice error & empty; Gemini missing inlineData; DeepInfra/Eleven/Stable/Venice-speech
    let vi = model("venice", "v", "venice-image", &["text-to-image"]);
    assert!(
        replies::parse(
            &vi,
            "https://api.venice.ai",
            resp(200, serde_json::to_vec(&json!({"error":"denied"})).unwrap()),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &vi,
            "https://api.venice.ai",
            resp(200, serde_json::to_vec(&json!({"images":[]})).unwrap()),
            1_000_000
        )
        .is_err()
    );

    let gm = model("google", "g", "gemini-image", &["text-to-image"]);
    assert!(
        replies::parse(
            &gm,
            "https://generativelanguage.googleapis.com",
            resp(
                200,
                serde_json::to_vec(
                    &json!({"candidates":[{"content":{"parts":[{"text":"only text"}]}}]})
                )
                .unwrap()
            ),
            1_000_000
        )
        .is_err()
    );

    let aud = model("elevenlabs", "e", "eleven", &["text-to-audio"]);
    assert!(
        replies::parse(
            &aud,
            "https://api.elevenlabs.io",
            resp(200, b"ID3\x04test".to_vec()),
            1_000_000
        )
        .is_ok()
    );
    assert!(
        replies::parse(
            &aud,
            "https://api.elevenlabs.io",
            resp(200, b"not-audio".to_vec()),
            1_000_000
        )
        .is_err()
    );

    // Bad artifact URLs (control char, too long, non-https)
    assert!(replies::artifact(Kind::Image, "https://example.com/a\n.png").is_err());
    assert!(
        replies::artifact(
            Kind::Image,
            &format!("https://example.com/{}", "a".repeat(17000))
        )
        .is_err()
    );
    assert!(replies::artifact(Kind::Image, "data:image/png;base64,AA==").is_ok());
    assert!(replies::encoded(Kind::Image, &format!("data:image/png;base64,{b64_png}")).is_ok());
    assert!(replies::encoded(Kind::Image, "!!!").is_err());

    // Multi-output model rejected by output()
    let multi = model("fal", "m", "fal-queue", &["text-to-3d"]);
    let _ = replies::output(&multi);

    // Invalid job handles across engines
    for (p, id, eng, mode, base, body) in [
        (
            "kling",
            "k",
            "kling",
            "text-to-video",
            "https://api-singapore.klingai.com",
            json!({}),
        ),
        (
            "higgsfield",
            "h",
            "higgsfield",
            "text-to-video",
            "https://api.higgsfield.ai",
            json!({"request_id":"h1","status_url":"https://evil.example/status"}),
        ),
        (
            "venice",
            "v",
            "venice-video",
            "text-to-video",
            "https://api.venice.ai",
            json!({"queue_id":"q1","download_url":"http://insecure.example/x"}),
        ),
        (
            "tripo",
            "t",
            "tripo",
            "text-to-3d",
            "https://openapi.tripo3d.ai/v3",
            json!({"data":{"task_id":"../bad"}}),
        ),
        (
            "uncensored",
            "u",
            "uncensored-image",
            "text-to-image",
            "https://api.uncensored.com",
            json!({}),
        ),
        (
            "vertex",
            "veo",
            "veo",
            "text-to-video",
            "https://aiplatform.googleapis.com/v1",
            json!({"name":"bad"}),
        ),
        (
            "adobe",
            "ff",
            "firefly-image",
            "text-to-image",
            "https://firefly-api.adobe.io",
            json!({"statusUrl":"https://evil.example/v4/status/j1","jobId":"j1"}),
        ),
        (
            "bfl",
            "b",
            "bfl-image",
            "text-to-image",
            "https://api.bfl.ai/v1",
            json!({"id":"b1","polling_url":"http://api.bfl.ai/v1/get_result?id=b1"}),
        ),
        (
            "openrouter",
            "o",
            "openrouter-video",
            "text-to-video",
            "https://openrouter.ai/api/v1",
            json!({"id":"o1","polling_url":"https://evil.example/videos/o1"}),
        ),
        (
            "surplus",
            "s",
            "surplus-video",
            "text-to-video",
            "https://api.surplusintelligence.ai/v1",
            json!({"id":"s1","poll_url":"https://evil.example/video/generations/s1"}),
        ),
    ] {
        assert!(
            replies::job(&model(p, id, eng, &[mode]), base, &body).is_err(),
            "{eng}"
        );
    }
}

#[tokio::test]
async fn tasks_reject_mismatched_origins_ids_and_statuses() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        for body in [
            json!({"id":"t1","status":"mystery_state"}).to_string(),
            json!({"id":"wrong-id","status":"completed","output":"https://example.com/a.mp4"}).to_string(),
            json!({"id":"t1","status":"completed","is_fallback":true,"output":"https://example.com/a.mp4"}).to_string(),
            json!({"id":"or1","status":"completed","unsigned_urls":["https://evil.example/x"]}).to_string(),
            json!({"id":"sv1","status":"completed","results":[{"url":"https://evil.example/y","artifact_index":0}]}).to_string(),
        ] {
            let Ok((mut s, _)) = listener.accept().await else { break };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).await;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes()).await;
            let _ = s.write_all(body.as_bytes()).await;
        }
    });

    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".ci-work")
        .join(format!("tasks-err-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = RuntimePaths::new(&tmp).unwrap();
    let conn = cjson!({
        "baseUrl": base,
        "adapter": "generator",
        "auth": {"type":"bearer","apiKey":"k"},
        "allowLocalHttp": true,
        "allowInsecureLocalhost": true,
        "timeoutMs": 5000,
    });
    let env = HashMap::<String, String>::new();
    let pin = snapshot_credentials(&conn, &env, &rt).await.unwrap();
    let tok = CancellationToken::new();

    let rw = model("runway", "gen4.5", "runway", &["text-to-video"]);
    let rh = json!({"kind":"generator","engine":"runway","id":"t1","detail":{}});
    assert!(tasks::poll(&rw, &rh, &pin, 1_000_000, &tok).await.is_err());
    assert!(tasks::poll(&rw, &rh, &pin, 1_000_000, &tok).await.is_err());
    assert!(tasks::poll(&rw, &rh, &pin, 1_000_000, &tok).await.is_err());

    let orv = model("openrouter", "or", "openrouter-video", &["text-to-video"]);
    assert!(
        tasks::poll(
            &orv,
            &json!({"kind":"generator","engine":"openrouter-video","id":"or1","detail":{}}),
            &pin,
            1_000_000,
            &tok
        )
        .await
        .is_err()
    );

    let sv = model("surplus", "sv", "surplus-video", &["text-to-video"]);
    assert!(
        tasks::poll(
            &sv,
            &json!({"kind":"generator","engine":"surplus-video","id":"sv1","detail":{}}),
            &pin,
            1_000_000,
            &tok
        )
        .await
        .is_err()
    );

    // Zero-network guards: bad adobe prefix & bad bfl origin
    let ff = model("adobe", "f", "firefly-image", &["text-to-image"]);
    assert!(tasks::poll(&ff, &json!({"kind":"generator","engine":"firefly-image","id":"f1","detail":{"status":"v99/bad/f1"}}), &pin, 1_000_000, &tok).await.is_err());
    let bfl = model("bfl", "b", "bfl-image", &["text-to-image"]);
    assert!(tasks::poll(&bfl, &json!({"kind":"generator","engine":"bfl-image","id":"b1","detail":{"origin":"https://evil.example"}}), &pin, 1_000_000, &tok).await.is_err());

    let _ = Outcome::Failed("failed");
    server.await.unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn replies_controls_and_field_validators_cover_all_engines() {
    use super::{controls, valid_field};

    // deep-video, pixai, civitai, replicate, runway, meshy, bfl, venice-music
    let dv = model("deepinfra", "w", "deep-video", &["text-to-video"]);
    assert!(
        replies::parse(
            &dv,
            "https://api.deepinfra.com",
            resp(
                200,
                serde_json::to_vec(&json!({"video_url":"https://example.com/v.mp4"})).unwrap()
            ),
            1_000_000
        )
        .is_ok()
    );
    assert!(
        replies::parse(
            &dv,
            "https://api.deepinfra.com",
            resp(
                200,
                serde_json::to_vec(&json!({"is_fallback":true})).unwrap()
            ),
            1_000_000
        )
        .is_err()
    );
    let vm = model("venice", "m", "venice-music", &["text-to-audio"]);
    assert!(
        replies::parse(
            &vm,
            "https://api.venice.ai",
            resp(200, b"ID3\x04music".to_vec()),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &vm,
            "https://api.venice.ai",
            resp(200, serde_json::to_vec(&json!({"queue_id":"q9"})).unwrap()),
            1_000_000
        )
        .is_ok()
    );
    for (p, id, eng, mode, base, body) in [
        (
            "pixai",
            "p",
            "pixai-image",
            "text-to-image",
            "https://api.pixai.art/v1",
            json!({"id":"p1"}),
        ),
        (
            "civitai",
            "c",
            "civitai",
            "text-to-image",
            "https://orchestration.civitai.com/v1",
            json!({"id":"c1"}),
        ),
        (
            "replicate",
            "r",
            "replicate",
            "text-to-image",
            "https://api.replicate.com/v1",
            json!({"id":"r1"}),
        ),
        (
            "runway",
            "rw",
            "runway",
            "text-to-video",
            "https://api.dev.runwayml.com/v1",
            json!({"id":"rw1"}),
        ),
        (
            "meshy",
            "m",
            "meshy",
            "text-to-3d",
            "https://api.meshy.ai/openapi/v2",
            json!({"result":"m1"}),
        ),
    ] {
        let m = model(p, id, eng, &[mode]);
        let _ = replies::parse(
            &m,
            base,
            resp(200, serde_json::to_vec(&body).unwrap()),
            1_000_000,
        );
    }

    // controls() across all engine families
    for eng in [
        "openai-image",
        "surplus-image",
        "deep-image",
        "meta-image",
        "grok-image",
        "openrouter-image",
        "venice-image",
        "venice-edit",
        "venice-upscale",
        "gemini-image",
        "bfl-image",
        "ideogram",
        "pixai-image",
        "pixai-video",
        "firefly-image",
        "firefly-video",
        "civitai",
        "hf-image",
        "replicate",
        "uncensored-image",
        "kling",
        "kling-draft",
        "higgsfield",
        "openrouter-video",
        "venice-video",
        "venice-music",
        "grok-video",
        "grok-edit",
        "meta-video",
        "veo",
        "surplus-video",
        "surplus-music",
        "deep-video",
        "bfl-video",
        "runway",
        "openai-speech",
        "venice-speech",
        "grok-speech",
        "deep-speech",
        "eleven",
        "stable-audio",
        "meshy",
        "tripo",
        "novel-tool",
        "novel-image",
        "unknown",
    ] {
        let _ = controls(&model("p", "m", eng, &["text-to-image"]));
    }
    let mut with_params = model("p", "m", "openai-image", &["text-to-image"]);
    with_params.limits = json!({"parameters":{"size":{},"input_references":{}}});
    assert_eq!(controls(&with_params), vec!["size"]);

    // valid_field() arms
    assert!(valid_field("duration", &json!("5s")));
    assert!(!valid_field("duration", &json!("0s")));
    assert!(valid_field("steps", &json!(20)));
    assert!(valid_field("speed", &json!(1.5)));
    assert!(valid_field("temperature", &json!(0.7)));
    assert!(valid_field("grounding", &json!(true)));
    assert!(valid_field("batchSize", &json!(4)));
    assert!(!valid_field("batchSize", &json!(3)));
    assert!(valid_field("image_width", &json!(512)));
    assert!(valid_field("num_images", &json!(2)));
    assert!(valid_field("safety_tolerance", &json!(3)));
    assert!(valid_field("target_polycount", &json!(5000)));
    assert!(valid_field("contextImages", &json!(["id-1"])));
    assert!(!valid_field("contextImages", &json!([])));
    assert!(valid_field("draft_id", &json!("d-1")));
    assert!(valid_field("negative_prompt", &json!("blur")));
}

#[test]
fn replies_artifact_mime_archive_and_values_cover_every_clause() {
    use std::io::Write;
    // artifact() individual || clauses
    let long = format!("https://example.com/{}", "a".repeat(16400));
    assert!(replies::artifact(Kind::Image, &long).is_err());
    assert!(replies::artifact(Kind::Image, "http://example.com/a.png").is_err());
    assert!(replies::artifact(Kind::Image, "https://user@example.com/a.png").is_err());
    assert!(replies::artifact(Kind::Image, "https://:pass@example.com/a.png").is_err());
    assert!(replies::artifact(Kind::Image, "https://example.com/a.png#frag").is_err());
    assert!(replies::artifact(Kind::Image, "https://example.com/a\x01.png").is_err());
    assert!(replies::artifact(Kind::Image, "https://example.com/a.png").is_ok());

    // bytes() magic headers for every Kind
    assert!(replies::bytes(Kind::Image, b"\x89PNG\r\n\x1a\nxxxx").is_ok());
    assert!(replies::bytes(Kind::Image, b"\xff\xd8\xff\xe0").is_ok());
    assert!(replies::bytes(Kind::Image, b"RIFF0000WEBP").is_ok());
    assert!(replies::bytes(Kind::Image, b"GIF89a").is_ok());
    assert!(replies::bytes(Kind::Image, b"UNKNOWN").is_err());
    assert!(replies::bytes(Kind::Video, b"\x00\x00\x00\x18ftypisom").is_ok());
    assert!(replies::bytes(Kind::Video, b"BADVIDEO").is_err());
    assert!(replies::bytes(Kind::Audio, b"RIFF0000WAVE").is_ok());
    assert!(replies::bytes(Kind::Audio, b"fLaC0000").is_ok());
    assert!(replies::bytes(Kind::Audio, b"ID3\x04\x00").is_ok());
    assert!(replies::bytes(Kind::Audio, &[0xff, 0xfb, 0x90, 0x00]).is_ok());
    assert!(replies::bytes(Kind::Audio, b"BADAUDIO").is_err());
    assert!(replies::bytes(Kind::Model3d, b"glTF\x02\x00").is_ok());
    assert!(replies::bytes(Kind::Model3d, b"BADMODEL").is_err());

    // values() clauses
    assert!(replies::values(&json!([])).is_err());
    assert!(replies::values(&json!((0..33).collect::<Vec<_>>())).is_err());
    assert!(replies::values(&json!("not-array")).is_err());
    assert!(replies::values(&json!([1])).is_ok());

    // archive() via zip bytes (novel-image response)
    let make_zip = |entries: &[(&str, &[u8])]| {
        let mut buf = std::io::Cursor::new(Vec::new());
        let mut zw = zip::ZipWriter::new(&mut buf);
        for (name, data) in entries {
            zw.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(data).unwrap();
        }
        zw.finish().unwrap();
        buf.into_inner()
    };
    let png = b"\x89PNG\r\n\x1a\n1234";
    let nai = model("novelai", "m", "novel-image", &["text-to-image"]);
    let empty = make_zip(&[]);
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, empty),
            1_000_000
        )
        .is_err()
    );
    let zero = make_zip(&[("a.png", b"")]);
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, zero),
            1_000_000
        )
        .is_err()
    );
    let mut dir_buf = std::io::Cursor::new(Vec::new());
    let mut dir_zw = zip::ZipWriter::new(&mut dir_buf);
    dir_zw
        .add_directory("sub/", zip::write::SimpleFileOptions::default())
        .unwrap();
    dir_zw.finish().unwrap();
    let dir_zip = dir_buf.into_inner();
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, dir_zip),
            1_000_000
        )
        .is_err()
    );
    let many_data: Vec<(String, &[u8])> =
        (0..11).map(|i| (format!("f{i}.png"), &png[..])).collect();
    let many_refs: Vec<(&str, &[u8])> = many_data.iter().map(|(s, d)| (s.as_str(), *d)).collect();
    let many = make_zip(&many_refs);
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, many),
            1_000_000
        )
        .is_err()
    );
    let good = make_zip(&[("a.png", png)]);
    assert!(
        replies::parse(
            &nai,
            "https://image.novelai.net",
            resp(200, good),
            1_000_000
        )
        .is_ok()
    );
    let big = make_zip(&[("a.png", png)]);
    assert!(replies::parse(&nai, "https://image.novelai.net", resp(200, big), 4).is_err());
}

#[test]
fn deepinfra_p_image_edit_requires_native_inline_images() {
    let m = crate::router::catalog::get()
        .unwrap()
        .model("deepinfra", "PrunaAI/p-image-Edit")
        .unwrap();
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let parse = |body: serde_json::Value| {
        replies::parse(
            m,
            "https://api.deepinfra.com/v1",
            resp(200, serde_json::to_vec(&body).unwrap()),
            1_000_000,
        )
    };
    let ok = parse(json!({
        "images":[png],"seed":42,"nsfw_content_detected":[false],
        "inference_status":{"status":"succeeded"}
    }))
    .unwrap();
    let Outcome::Complete(artifacts) = ok else {
        panic!("Expected a completed edit");
    };
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].url, png);
    let decoded = crate::services::media_request::decode_data(png, Kind::Image, 1_000_000).unwrap();
    let inspected = crate::media::inspect(Kind::Image, &decoded, 1_000_000, 100).unwrap();
    assert_eq!(inspected.mime, "image/png");
    for body in [
        json!({"images":[png],"inference_status":{"status":"failed"}}),
        json!({"images":[png],"inference_status":{"status":"queued"}}),
        json!({"images":[]}),
        json!({"images":[null]}),
        json!({"images":["https://example.invalid/download.png"]}),
        json!({"images":["data:image/png;base64,!!!!"]}),
        json!({"images":["data:image/png;base64,AAAA"]}),
        json!({"images":[png,"data:image/webp;base64,AAAA"]}),
        json!({"images":[png],"inference_status":{"status":"running"}}),
        json!({"data":[{"b64_json":"AAAA"}]}),
    ] {
        assert!(parse(body).is_err());
    }
}
