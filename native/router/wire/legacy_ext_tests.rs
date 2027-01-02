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

#[test]
fn registered_voice_design_controls_are_typed_and_model_specific() {
    let catalog = crate::router::catalog::get().unwrap();
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let request = req("text-to-audio", "calm warm adult narrator voice");
    for id in ["eleven_ttv_v3", "eleven_ttv_v4"] {
        let row = catalog.model("elevenlabs", id).unwrap();
        let v4 = id == "eleven_ttv_v4";
        let (min, max) = if v4 { (2.5, 7.5) } else { (0., 100.) };
        let controls = crate::router::wire::controls(row);
        let specs = crate::router::wire::control_specs(row);
        assert_eq!(specs["auto_generate_text"]["type"], "boolean");
        assert_eq!(specs["quality"]["type"], "number");
        assert_eq!(specs["seed"]["type"], "integer");
        assert_eq!(specs["guidance_scale"]["min"].as_f64(), Some(min));
        assert_eq!(specs["guidance_scale"]["max"].as_f64(), Some(max));
        assert_eq!(controls.iter().any(|key| key == "loudness"), !v4);
        assert_eq!(specs.get("loudness").is_some(), !v4);

        let build = |params: &Value| {
            Input {
                model: row,
                request: &request,
                refs: &[],
                parameters: params,
                connection: &conn,
            }
            .prepare()
        };
        let omitted = build(&json!({})).unwrap();
        assert_eq!(omitted.data()["auto_generate_text"], true);
        for guidance in [min, max] {
            let params = json!({
                "auto_generate_text": false, "guidance_scale": guidance,
                "quality": -0.5, "seed": 2147483647
            });
            let op = build(&params).unwrap();
            let body = op.data();
            for (key, expected) in params.as_object().unwrap() {
                assert_eq!(&body[key], expected);
            }
        }
        let nullable = build(&json!({"quality":null,"seed":null,"text":null})).unwrap();
        let nullable = nullable.data();
        for key in ["quality", "seed", "text"] {
            assert_eq!(nullable.get(key), Some(&Value::Null));
        }
        for params in [
            json!({"auto_generate_text":"false"}),
            json!({"auto_generate_text":null}),
            json!({"guidance_scale":min - 0.01}),
            json!({"guidance_scale":max + 0.01}),
            json!({"guidance_scale":"5"}),
            json!({"guidance_scale":null}),
            json!({"loudness":null}),
            json!({"loudness":-1.01}),
            json!({"loudness":1.01}),
            json!({"quality":"0.5"}),
            json!({"quality":1.01}),
            json!({"seed":-1}),
            json!({"seed":0.5}),
            json!({"seed":2147483648_u64}),
        ] {
            assert!(build(&params).is_err(), "model={id}, params={params}");
        }
        for loudness in [-1., 0., 1.] {
            let result = build(&json!({"loudness":loudness}));
            if v4 {
                assert!(result.is_err());
            } else {
                assert_eq!(result.unwrap().data()["loudness"].as_f64(), Some(loudness));
            }
        }
    }

    // The generic quality preset gate must still apply to unrelated engines.
    let image = model("test", "image", "openai-image", &["text-to-image"]);
    assert!(crate::router::plan::check_dimensions(&image, &json!({"quality":0.5})).is_err());
    assert!(crate::router::plan::check_dimensions(&image, &json!({"quality":"high"})).is_ok());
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
