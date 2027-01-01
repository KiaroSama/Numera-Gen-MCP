//! Deterministic offline contract tests for `legacy_ext` verified REST encoders.
use super::*;
use crate::{
    compat::value::Value as ConfigValue, media::Kind, router::catalog::Model,
    router::wire::Reference, services::media_request::Request,
};

fn model(provider: &str, id: &str, engine: &str, modes: &[&str]) -> Model {
    Model {
        provider: provider.into(),
        id: id.into(),
        name: id.into(),
        modes: modes.iter().map(|s| (*s).to_owned()).collect(),
        engine: engine.into(),
        limits: json!({}),
        note: None,
    }
}

fn req(mode: &str, prompt: &str) -> Request {
    Request {
        request_id: Some("req-legacy".into()),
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

fn img_ref(role: &str) -> Reference {
    Reference {
        kind: Kind::Image,
        role: role.into(),
        url: "data:image/png;base64,iVBORw0KGgo=".into(),
    }
}

#[test]
fn legacy_ext_encodes_all_official_contracts() {
    let conn = ConfigValue::from_serde(&json!({"project": "demo-proj", "location": "us-central1"}))
        .unwrap();
    let cases = vec![
        (
            model("luma", "photon-1", "luma-image", &["text-to-image"]),
            req("text-to-image", "glow"),
            "generations/image",
        ),
        (
            model("luma", "ray-2", "luma-video", &["text-to-video"]),
            req("text-to-video", "wave"),
            "generations",
        ),
        (
            model("minimax", "image-01", "minimax-image", &["text-to-image"]),
            req("text-to-image", "cat"),
            "image_generation",
        ),
        (
            model(
                "minimax",
                "MiniMax-Hailuo-2.3",
                "minimax-video",
                &["text-to-video"],
            ),
            req("text-to-video", "run"),
            "video_generation",
        ),
        (
            model(
                "minimax",
                "speech-02-hd",
                "minimax-speech",
                &["text-to-audio"],
            ),
            req("text-to-audio", "hello"),
            "t2a_v2",
        ),
        (
            model("vidu", "vidu-q1", "vidu-video", &["text-to-video"]),
            req("text-to-video", "bird"),
            "text2video",
        ),
        (
            model("pika", "pika-2.2", "pika-video", &["text-to-video"]),
            req("text-to-video", "sky"),
            "media/pika/pika-2.2/text-to-video",
        ),
        (
            model(
                "qwen",
                "qwen-image-2.0-pro",
                "qwen-image",
                &["text-to-image"],
            ),
            req("text-to-image", "ink"),
            "services/aigc/multimodal-generation/generation",
        ),
        (
            model("qwen", "wan2.1-t2v-turbo", "qwen-video", &["text-to-video"]),
            req("text-to-video", "sea"),
            "services/aigc/video-generation/video-synthesis",
        ),
        (
            model(
                "pollinations",
                "black-forest-labs/flux.1-schnell",
                "pollinations-image",
                &["text-to-image"],
            ),
            req("text-to-image", "sun"),
            "v1/images/generations",
        ),
        (
            model(
                "deepinfra",
                "ACE-Step/acestep-v15-xl-sft",
                "deep-music",
                &["text-to-audio"],
            ),
            req("text-to-audio", "jazz"),
            "inference/ACE-Step/acestep-v15-xl-sft",
        ),
        (
            model(
                "elevenlabs",
                "eleven_ttv_v3",
                "eleven-voice-design",
                &["text-to-audio"],
            ),
            req("text-to-audio", "calm warm adult narrator voice"),
            "text-to-voice/create-previews",
        ),
        (
            model(
                "ideogram",
                "ideogram-4-6",
                "ideogram-v2",
                &["text-to-image"],
            ),
            req("text-to-image", "logo"),
            "v2/image/generate/ideogram-4-6",
        ),
        (
            model(
                "openrouter",
                "google/lyria-4",
                "openrouter-audio",
                &["text-to-audio"],
            ),
            req("text-to-audio", "synth"),
            "chat/completions",
        ),
    ];
    for (m, r, expect_path) in cases {
        assert!(handles(&m.engine));
        assert!(supports_mode(&m.engine, &r.mode));
        let input = Input {
            model: &m,
            request: &r,
            refs: &[],
            parameters: &json!({}),
            connection: &conn,
        };
        let op = prepare(&input).unwrap();
        assert_eq!(op.path, expect_path, "engine={}", m.engine);
    }

    // Multipart image contracts (Topaz, DeepInfra Bria, Vertex Imagen Edit).
    let topaz = model("topaz", "Standard V2", "topaz-image", &["image-to-image"]);
    let refs = [img_ref("image")];
    let op = prepare(&Input {
        model: &topaz,
        request: &req("image-to-image", "upscale"),
        refs: &refs,
        parameters: &json!({"sharpen": 0.4}),
        connection: &conn,
    })
    .unwrap();
    assert_eq!(op.path, "enhance/async");
    assert!(op.multipart);

    let bria = model(
        "deepinfra",
        "Bria/remove_background",
        "deep-bria-image",
        &["image-to-image"],
    );
    let op = prepare(&Input {
        model: &bria,
        request: &req("image-to-image", "clean"),
        refs: &refs,
        parameters: &json!({}),
        connection: &conn,
    })
    .unwrap();
    assert_eq!(op.path, "inference/Bria/remove_background");

    let vertex = model(
        "vertex",
        "imagen-3.0-capability-001",
        "vertex-imagen-edit",
        &["image-to-image"],
    );
    let op = prepare(&Input {
        model: &vertex,
        request: &req("image-to-image", "add hat"),
        refs: &[img_ref("image"), img_ref("mask")],
        parameters: &json!({}),
        connection: &conn,
    })
    .unwrap();
    assert_eq!(
        op.path,
        "projects/demo-proj/locations/us-central1/publishers/google/models/imagen-3.0-capability-001:predict"
    );
    assert_eq!(
        op.data()["instances"][0]["referenceImages"][1]["referenceType"],
        "MASK_REFERENCE_IMAGE"
    );
    let conn_id =
        ConfigValue::from_serde(&json!({"projectId": "proj-id", "location": "us-east4"})).unwrap();
    let op_id = prepare(&Input {
        model: &vertex,
        request: &req("image-to-image", "add hat"),
        refs: &[img_ref("image")],
        parameters: &json!({}),
        connection: &conn_id,
    })
    .unwrap();
    assert_eq!(
        op_id.path,
        "projects/proj-id/locations/us-east4/publishers/google/models/imagen-3.0-capability-001:predict"
    );
}

#[test]
fn legacy_ext_rejects_missing_vertex_project_and_unknown_engines() {
    let empty = ConfigValue::from_serde(&json!({})).unwrap();
    let vertex = model(
        "vertex",
        "imagen-3.0-capability-001",
        "vertex-imagen-edit",
        &["image-to-image"],
    );
    assert!(
        prepare(&Input {
            model: &vertex,
            request: &req("image-to-image", "edit"),
            refs: &[img_ref("image")],
            parameters: &json!({}),
            connection: &empty,
        })
        .is_err()
    );
    assert!(!handles("nonexistent-engine"));
    assert!(!supports_mode("nonexistent-engine", "text-to-image"));
    assert_eq!(allowed_fields("nonexistent-engine"), "");
}

#[test]
fn legacy_ext_parses_sync_responses_and_rejects_malformed() {
    let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let wav_hex = "524946462400000057415645666d7420";
    let mp3_b64 = "SUQzBAAAAAA=";
    assert_eq!(
        parse_sync(
            "minimax-image",
            Kind::Image,
            &json!({"data": {"image_base64": [png_b64]}})
        )
        .unwrap()
        .len(),
        1
    );
    assert_eq!(
        parse_sync(
            "minimax-image",
            Kind::Image,
            &json!({"data": {"image_urls": ["https://cdn.example/a.png"]}})
        )
        .unwrap()
        .len(),
        1
    );
    assert!(parse_sync("minimax-image", Kind::Image, &json!({"data": {}})).is_err());
    assert_eq!(
        parse_sync(
            "minimax-speech",
            Kind::Audio,
            &json!({"data": {"audio": wav_hex}})
        )
        .unwrap()
        .len(),
        1
    );
    assert!(
        parse_sync(
            "minimax-speech",
            Kind::Audio,
            &json!({"data": {"audio": "zz"}})
        )
        .is_err()
    );
    assert_eq!(
        parse_sync(
            "deep-bria-image",
            Kind::Image,
            &json!({"image_url": "https://cdn.example/b.png"})
        )
        .unwrap()
        .len(),
        1
    );
    assert!(parse_sync("deep-bria-image", Kind::Image, &json!({})).is_err());
    assert_eq!(
        parse_sync(
            "deep-music",
            Kind::Audio,
            &json!({"audio_url": "https://cdn.example/m.mp3"})
        )
        .unwrap()
        .len(),
        1
    );
    assert_eq!(
        parse_sync("deep-music", Kind::Audio, &json!({"audio": mp3_b64}))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        parse_sync(
            "eleven-voice-design",
            Kind::Audio,
            &json!({"previews": [{"audio_base_64": mp3_b64}]})
        )
        .unwrap()
        .len(),
        1
    );
    assert_eq!(
        parse_sync(
            "openrouter-audio",
            Kind::Audio,
            &json!({"choices": [{"message": {"audio": {"data": mp3_b64}}}]})
        )
        .unwrap()
        .len(),
        1
    );
    assert!(parse_sync("unknown", Kind::Image, &json!({})).is_err());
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
fn legacy_ext_covers_image_video_and_audio_reference_branches() {
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let pub_ref = Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: "https://example.invalid/ref.png".into(),
    };
    let pub_ref2 = Reference {
        kind: Kind::Image,
        role: "last_frame".into(),
        url: "https://example.invalid/ref2.png".into(),
    };
    let luma_img = model("luma", "photon-1", "luma-image", &["image-to-image"]);
    assert!(
        prepare(&Input {
            model: &luma_img,
            request: &req_with_urls(
                "image-to-image",
                "edit",
                &["https://example.invalid/ref.png"]
            ),
            refs: std::slice::from_ref(&pub_ref),
            parameters: &json!({"aspect_ratio": "1:1"}),
            connection: &conn,
        })
        .unwrap()
        .data()["image_ref"]
            .is_array()
    );
    let luma_vid = model("luma", "ray-2", "luma-video", &["image-to-video"]);
    let op = prepare(&Input {
        model: &luma_vid,
        request: &req_with_urls(
            "image-to-video",
            "pan",
            &[
                "https://example.invalid/ref.png",
                "https://example.invalid/ref2.png",
            ],
        ),
        refs: &[pub_ref.clone(), pub_ref2],
        parameters: &json!({"duration": 5}),
        connection: &conn,
    })
    .unwrap();
    assert!(op.data()["keyframes"]["frame1"].is_object());
    for (prov, id, eng) in [
        ("minimax", "MiniMax-Hailuo-2.3", "minimax-video"),
        ("vidu", "viduq2", "vidu-video"),
        ("pika", "pika-2.2", "pika-video"),
        ("qwen", "wan2.5-i2v", "qwen-video"),
    ] {
        let m = model(prov, id, eng, &["image-to-video"]);
        assert!(
            prepare(&Input {
                model: &m,
                request: &req_with_urls(
                    "image-to-video",
                    "animate",
                    &["https://example.invalid/ref.png"],
                ),
                refs: std::slice::from_ref(&pub_ref),
                parameters: &json!({}),
                connection: &conn,
            })
            .is_ok(),
            "{eng}"
        );
    }
    let qi = model("qwen", "qwen-image", "qwen-image", &["image-to-image"]);
    assert!(
        prepare(&Input {
            model: &qi,
            request: &req("image-to-image", "restyle"),
            refs: &[img_ref("image")],
            parameters: &json!({}),
            connection: &conn,
        })
        .is_ok()
    );
    let ideo = model(
        "ideogram",
        "ideogram-4-6",
        "ideogram-v2",
        &["image-to-image"],
    );
    let op = prepare(&Input {
        model: &ideo,
        request: &req("image-to-image", "inpaint"),
        refs: &[img_ref("image"), img_ref("mask")],
        parameters: &json!({}),
        connection: &conn,
    })
    .unwrap();
    assert!(op.multipart);
    let aud_ref = Reference {
        kind: Kind::Audio,
        role: "audio".into(),
        url: "data:audio/wav;base64,UklGRg==".into(),
    };
    let ora = model(
        "openrouter",
        "openai/gpt-audio",
        "openrouter-audio",
        &["audio-to-audio"],
    );
    assert!(
        prepare(&Input {
            model: &ora,
            request: &req("audio-to-audio", "remix"),
            refs: &[aud_ref],
            parameters: &json!({"format": "wav"}),
            connection: &conn,
        })
        .is_ok()
    );
    assert!(
        parse_sync(
            "minimax-image",
            Kind::Image,
            &json!({"data": {"image_base64": []}})
        )
        .is_err()
    );
    assert!(
        parse_sync(
            "minimax-image",
            Kind::Image,
            &json!({"data": {"image_urls": []}})
        )
        .is_err()
    );
    assert!(
        parse_sync(
            "minimax-speech",
            Kind::Audio,
            &json!({"data": {"audio": "123"}})
        )
        .is_err()
    );
    assert!(
        parse_sync(
            "minimax-speech",
            Kind::Audio,
            &json!({"data": {"audio": "zzzzzzzz"}})
        )
        .is_err()
    );
    assert!(
        parse_sync(
            "deep-bria-image",
            Kind::Image,
            &json!({"images": ["https://example.invalid/a.png"]})
        )
        .is_ok()
    );
    assert!(
        parse_sync(
            "deep-music",
            Kind::Audio,
            &json!({"audio": "not-base64!!!"})
        )
        .is_err()
    );
    assert!(parse_sync("eleven-voice-design", Kind::Audio, &json!({"previews": []})).is_err());
    assert!(parse_sync("openrouter-audio", Kind::Audio, &json!({"choices": []})).is_err());
}

#[test]
fn topaz_standard_v2_creativity_is_optional_typed_and_model_specific() {
    use crate::router::{catalog, wire};
    use wire::tests_prepare::{input_ref, png_data, prep, ref_item, req};

    let cat = catalog::get().unwrap();
    let standard = cat.model("topaz", "Standard V2").unwrap();
    let high_fidelity = cat.model("topaz", "High Fidelity V2").unwrap();
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let url = png_data();
    let refs = [ref_item(Kind::Image, "image", &url)];
    let run = |m: &Model, parameters: Value| {
        let request = req(
            "image-to-image",
            Some("upscale"),
            parameters,
            vec![input_ref(Kind::Image, "image", &url)],
        );
        prep(m, &request, &refs, &conn)
    };
    let existing = "sharpen denoise fix_compression output_format face_enhancement face_enhancement_strength subject_detection";
    assert_eq!(wire::controls(high_fidelity).join(" "), existing);
    assert_eq!(
        wire::controls(standard).join(" "),
        format!("{existing} face_enhancement_creativity")
    );
    assert_eq!(
        wire::control_specs(standard)["face_enhancement_creativity"],
        json!({"type":"number","min":0,"max":1})
    );
    assert!(wire::control_specs(high_fidelity)["face_enhancement_creativity"].is_null());
    for creativity in [json!(0), json!(0.35), json!(1)] {
        let op = run(
            standard,
            json!({"sharpen":0.4,"face_enhancement":false,"face_enhancement_creativity":creativity}),
        )
        .unwrap();
        assert_eq!(op.path, "enhance/async");
        assert!(op.multipart);
        assert_eq!(op.identity()["parts"], json!(["image"]));
        assert_eq!(op.data()["face_enhancement_creativity"], creativity);
        assert_eq!(op.data()["sharpen"], 0.4);
        assert_eq!(op.data()["face_enhancement"], false);
    }
    for m in [standard, high_fidelity] {
        assert_eq!(
            run(m, json!({"sharpen":0.4})).unwrap().data()["sharpen"],
            0.4
        );
        assert!(
            run(m, json!({}))
                .unwrap()
                .data()
                .get("face_enhancement_creativity")
                .is_none()
        );
    }
    for value in [
        json!(-0.01),
        json!(1.01),
        json!("0.5"),
        json!(true),
        Value::Null,
        json!([]),
    ] {
        assert!(run(standard, json!({"face_enhancement_creativity":value})).is_err());
    }
    assert!(run(high_fidelity, json!({"face_enhancement_creativity":0.5})).is_err());
}

#[tokio::test]
async fn topaz_standard_v2_creativity_reaches_real_multipart_transport() {
    use crate::{
        config::snapshot_credentials,
        router::{catalog, wire},
        runtime_paths::RuntimePaths,
    };
    use std::{collections::HashMap, path::PathBuf, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    use tokio_util::sync::CancellationToken;
    use wire::tests_prepare::{input_ref, png_data, ref_item, req};

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".ci-work")
        .join(format!("topaz-creativity-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&folder).unwrap();
    let _cleanup = Cleanup(folder.clone());
    let rt = RuntimePaths::new(&folder).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/image/v1", listener.local_addr().unwrap());
    let conn = ConfigValue::from_serde(&json!({
        "baseUrl":base,"adapter":"generator","auth":{"type":"bearer","apiKey":"fixture"},
        "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000
    }))
    .unwrap();
    let pinned = snapshot_credentials(&conn, &HashMap::new(), &rt).await.unwrap();
    let cancel = CancellationToken::new();
    let url = png_data();
    let refs = [ref_item(Kind::Image, "image", &url)];
    let request = req(
        "image-to-image",
        Some("upscale"),
        json!({"face_enhancement_creativity":0.5,"sharpen":0.4}),
        vec![input_ref(Kind::Image, "image", &url)],
    );
    let cat = catalog::get().unwrap();
    let input = Input {
        model: cat.model("topaz", "Standard V2").unwrap(),
        request: &request,
        refs: &refs,
        parameters: &request.parameters,
        connection: &conn,
    };
    let op = input.prepare().unwrap();
    let capture = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut packet = Vec::new();
        let mut chunk = [0u8; 1024];
        let (header_end, length) = loop {
            let n = socket.read(&mut chunk).await.unwrap();
            assert!(n != 0);
            packet.extend_from_slice(&chunk[..n]);
            assert!(packet.len() <= 16_384);
            if let Some(pos) = packet.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = std::str::from_utf8(&packet[..pos]).unwrap();
                assert!(head.starts_with("POST /image/v1/enhance/async HTTP/1.1\r\n"));
                assert!(
                    head.to_ascii_lowercase()
                        .contains("content-type: multipart/form-data;")
                );
                let length = head
                    .lines()
                    .find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        key.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap();
                assert!(length <= 16_384);
                break (pos + 4, length);
            }
        };
        while packet.len() < header_end + length {
            let n = socket.read(&mut chunk).await.unwrap();
            assert!(n != 0);
            packet.extend_from_slice(&chunk[..n]);
            assert!(packet.len() <= 16_384);
        }
        let body = &packet[header_end..header_end + length];
        let field = b"name=\"face_enhancement_creativity\"\r\n\r\n0.5\r\n";
        assert_eq!(body.windows(field.len()).filter(|w| *w == field).count(), 1);
        let name = b"name=\"image\";";
        assert_eq!(body.windows(name.len()).filter(|w| *w == name).count(), 1);
        use base64::{Engine, engine::general_purpose::STANDARD};
        let original = STANDARD.decode(url.split_once(',').unwrap().1).unwrap();
        assert!(body.windows(original.len()).any(|w| w == original.as_slice()));
        let response = b"{\"process_id\":\"fixture-topaz\"}";
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", response.len());
        socket.write_all(head.as_bytes()).await.unwrap();
        socket.write_all(response).await.unwrap();
    };
    let (outcome, ()) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(
            wire::submit(&input, &pinned, op, "fixture-topaz", 1_000_000, &cancel),
            capture
        )
    })
    .await
    .unwrap();
    let wire::Outcome::Pending(handle) = outcome.unwrap() else {
        panic!("expected the synthetic pending receipt");
    };
    assert_eq!(handle["id"], "fixture-topaz");
}
