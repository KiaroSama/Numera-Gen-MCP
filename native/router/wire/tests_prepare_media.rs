use super::tests_prepare::{input_ref, model, png_data, prep, ref_item, req};
use crate::{compat::value::json as cjson, media::Kind};
use serde_json::json;

#[test]
fn media_video_audio_and_3d_engines_prepare_and_validate() {
    let png = png_data();
    let img = ref_item(Kind::Image, "first_frame", &png);
    let last = ref_item(Kind::Image, "last_frame", &png);
    let vid = ref_item(Kind::Video, "previous_video", "https://example.com/v.mp4");
    let https_img = ref_item(Kind::Image, "image", "https://example.com/a.png");
    let https_in = input_ref(Kind::Image, "image", "https://example.com/a.png");
    let conn = cjson!({"projectId":"proj-1","location":"us-central1"});

    let kl = model(
        "kling",
        "kling-4.5-preview",
        "kling",
        &["text-to-video", "image-to-video"],
        json!({"max_references":2}),
    );
    let r = req(
        "text-to-video",
        Some("ocean"),
        json!({"duration":5,"prompt_mode":"director"}),
        vec![],
    );
    assert_eq!(
        prep(&kl, &r, &[], &conn).unwrap().path,
        "text-to-video/kling-4.5-preview"
    );
    let r = req(
        "image-to-video",
        Some("ocean"),
        json!({"duration":5}),
        vec![
            input_ref(Kind::Image, "first_frame", &png),
            input_ref(Kind::Image, "last_frame", &png),
        ],
    );
    assert_eq!(
        prep(&kl, &r, &[img.clone(), last.clone()], &conn)
            .unwrap()
            .path,
        "image-to-video/kling-4.5-preview"
    );
    let r_bad = req(
        "image-to-video",
        Some("ocean"),
        json!({"duration":5,"aspect_ratio":"16:9"}),
        vec![input_ref(Kind::Image, "first_frame", &png)],
    );
    assert!(prep(&kl, &r_bad, std::slice::from_ref(&img), &conn).is_err());

    let kd = model(
        "kling",
        "kling-draft",
        "kling-draft",
        &["video-to-video"],
        json!({}),
    );
    let r = req("video-to-video", None, json!({"draft_id":"d1"}), vec![]);
    assert!(prep(&kd, &r, &[], &conn).is_ok());

    let hf = model(
        "higgsfield",
        "higgsfield/cinema-studio/4.0",
        "higgsfield",
        &["image-to-video"],
        json!({"max_references":4}),
    );
    let r = req(
        "image-to-video",
        Some("shot of <<<image_1>>>"),
        json!({"duration":5,"resolution":"720p"}),
        vec![https_in.clone()],
    );
    assert!(prep(&hf, &r, std::slice::from_ref(&https_img), &conn).is_ok());
    let r_bad = req(
        "image-to-video",
        Some("shot of <<<image_9>>>"),
        json!({"duration":5}),
        vec![https_in.clone()],
    );
    assert!(prep(&hf, &r_bad, std::slice::from_ref(&https_img), &conn).is_err());

    let orv = model(
        "openrouter",
        "vid",
        "openrouter-video",
        &["image-to-video"],
        json!({"durations":[5],"frames":["first_frame"],"inputs":[{"type":"image"}],"max_references":2}),
    );
    let r = req(
        "image-to-video",
        Some("move"),
        json!({"duration":5}),
        vec![input_ref(Kind::Image, "first_frame", &png)],
    );
    assert_eq!(
        prep(&orv, &r, std::slice::from_ref(&img), &conn)
            .unwrap()
            .path,
        "videos"
    );

    let veo_m = model(
        "vertex",
        "veo-3.1-generate-001",
        "veo",
        &["image-to-video"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-video",
        Some("run"),
        json!({"duration":8}),
        vec![input_ref(Kind::Image, "first_frame", &png)],
    );
    assert!(
        prep(&veo_m, &r, std::slice::from_ref(&img), &conn)
            .unwrap()
            .path
            .contains(":predictLongRunning")
    );

    let gv = model(
        "xai",
        "grok-imagine-video",
        "grok-video",
        &["text-to-video", "image-to-video"],
        json!({"max_references":2}),
    );
    let r = req("text-to-video", Some("fly"), json!({"duration":4}), vec![]);
    assert!(prep(&gv, &r, &[], &conn).is_ok());

    let pv = model(
        "pixai",
        "tbkv1.0.1",
        "pixai-video",
        &["image-to-video"],
        json!({}),
    );
    let r = req(
        "image-to-video",
        Some("pan"),
        json!({"firstFrameMediaId":"m1","duration":5}),
        vec![],
    );
    assert_eq!(
        prep(&pv, &r, &[], &conn).unwrap().path,
        "frame-video/create"
    );

    let vv = model(
        "venice",
        "vv",
        "venice-video",
        &["image-to-video"],
        json!({"audio_configurable":true,"supportsHdr":true,"audio_input":true,"max_references":2}),
    );
    let r = req(
        "image-to-video",
        Some("pan"),
        json!({"duration":5,"resolution":"720p","audio":true,"hdr":true}),
        vec![input_ref(Kind::Image, "first_frame", &png)],
    );
    assert_eq!(
        prep(&vv, &r, std::slice::from_ref(&img), &conn)
            .unwrap()
            .path,
        "video/queue"
    );

    let mv = model(
        "meta",
        "muse-video-2.0",
        "meta-video",
        &["video-to-video"],
        json!({"max_references":2}),
    );
    let r = req(
        "video-to-video",
        Some("extend"),
        json!({"duration":5}),
        vec![input_ref(
            Kind::Video,
            "previous_video",
            "https://example.com/v.mp4",
        )],
    );
    assert_eq!(prep(&mv, &r, &[vid], &conn).unwrap().path, "videos");

    let bv = model(
        "bfl",
        "flux-3.1-video",
        "bfl-video",
        &["image-to-video"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-video",
        Some("go"),
        json!({}),
        vec![input_ref(Kind::Image, "first_frame", &png)],
    );
    assert_eq!(
        prep(&bv, &r, std::slice::from_ref(&img), &conn)
            .unwrap()
            .path,
        "flux-3.1-video"
    );

    let dv = model(
        "deepinfra",
        "Wan",
        "deep-video",
        &["text-to-video"],
        json!({}),
    );
    let r = req("text-to-video", Some("walk"), json!({}), vec![]);
    assert_eq!(prep(&dv, &r, &[], &conn).unwrap().path, "inference/Wan");

    let sv = model(
        "surplus",
        "sv",
        "surplus-video",
        &["image-to-video"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-video",
        Some("go"),
        json!({}),
        vec![
            input_ref(Kind::Image, "first_frame", &png),
            input_ref(Kind::Image, "last_frame", &png),
        ],
    );
    assert_eq!(
        prep(&sv, &r, &[img.clone(), last], &conn).unwrap().path,
        "video/generations"
    );

    let rw = model(
        "runway",
        "gen4.5",
        "runway",
        &["text-to-video", "image-to-video"],
        json!({"ratios":["1280:720","720:1280","1:1"],"max_references":1}),
    );
    let r = req(
        "text-to-video",
        Some("sky"),
        json!({"duration":5,"ratio":"1280:720"}),
        vec![],
    );
    assert_eq!(prep(&rw, &r, &[], &conn).unwrap().path, "text_to_video");
    let r2 = req(
        "image-to-video",
        Some("sky"),
        json!({"duration":5,"ratio":"1:1"}),
        vec![input_ref(Kind::Image, "first_frame", &png)],
    );
    assert_eq!(
        prep(&rw, &r2, std::slice::from_ref(&img), &conn)
            .unwrap()
            .path,
        "image_to_video"
    );

    let fw = model(
        "adobe",
        "video1_standard",
        "firefly-video",
        &["image-to-video"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-video",
        Some("pan"),
        json!({"size":"1280x720","seed":1}),
        vec![https_in],
    );
    assert_eq!(
        prep(&fw, &r, std::slice::from_ref(&https_img), &conn)
            .unwrap()
            .path,
        "v3/videos/generate"
    );

    for (p, id, eng, params) in [
        ("openai", "tts-1", "openai-speech", json!({"voice":"alloy"})),
        ("xai", "tts", "grok-speech", json!({"language":"en"})),
        (
            "elevenlabs",
            "eleven_v3",
            "eleven",
            json!({"voice_id":"v1","stability":0.5,"output_format":"wav"}),
        ),
        (
            "stability",
            "stable-audio-2",
            "stable-audio",
            json!({"duration":5,"output_format":"mp3"}),
        ),
        ("deepinfra", "kokoro", "deep-speech", json!({"voice":"af"})),
        (
            "venice",
            "music",
            "venice-music",
            json!({"duration_seconds":10}),
        ),
        (
            "surplus",
            "music",
            "surplus-music",
            json!({"duration_seconds":10}),
        ),
    ] {
        let am = model(p, id, eng, &["text-to-audio"], json!({}));
        let r = req("text-to-audio", Some("hello"), params, vec![]);
        assert!(prep(&am, &r, &[], &conn).is_ok(), "{eng}");
    }

    let img_3d = ref_item(Kind::Image, "image", &png);
    let https_3d = ref_item(Kind::Image, "image", "https://example.com/a.png");
    let https_3d_in = input_ref(Kind::Image, "image", "https://example.com/a.png");
    let meshy = model(
        "meshy",
        "meshy-v2",
        "meshy",
        &["text-to-3d", "image-to-3d"],
        json!({"max_references":3}),
    );
    let r = req("text-to-3d", Some("chair"), json!({}), vec![]);
    assert_eq!(prep(&meshy, &r, &[], &conn).unwrap().path, "text-to-3d");
    let ri = req(
        "image-to-3d",
        None,
        json!({}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert_eq!(
        prep(&meshy, &ri, std::slice::from_ref(&img_3d), &conn)
            .unwrap()
            .path,
        "image-to-3d"
    );
    let rm = req(
        "image-to-3d",
        None,
        json!({}),
        vec![
            input_ref(Kind::Image, "image", &png),
            input_ref(Kind::Image, "image", &png),
        ],
    );
    assert_eq!(
        prep(&meshy, &rm, &[img_3d.clone(), img_3d], &conn)
            .unwrap()
            .path,
        "multi-image-to-3d"
    );

    let tripo = model(
        "tripo",
        "v3.5",
        "tripo",
        &["text-to-3d", "image-to-3d"],
        json!({"max_references":3}),
    );
    let r = req("text-to-3d", Some("chair"), json!({}), vec![]);
    assert_eq!(
        prep(&tripo, &r, &[], &conn).unwrap().path,
        "generation/text-to-model"
    );
    let ri = req("image-to-3d", None, json!({}), vec![https_3d_in]);
    assert_eq!(
        prep(&tripo, &ri, &[https_3d], &conn).unwrap().path,
        "generation/image-to-model"
    );
}

#[test]
fn media_error_and_edge_branches() {
    let png = png_data();
    let img = ref_item(Kind::Image, "first_frame", &png);
    let img_plain = ref_item(Kind::Image, "image", &png);
    let mesh = ref_item(Kind::Model3d, "model", "data:model/gltf-binary;base64,AA==");
    let vid = ref_item(Kind::Video, "video", "https://example.com/v.mp4");
    let aud = ref_item(Kind::Audio, "audio", "https://example.com/a.mp3");
    let conn = cjson!({});

    // kling-draft rejects prompt; higgsfield rejects Model3d & handles video/audio refs
    let kd = model(
        "kling",
        "kling-draft",
        "kling-draft",
        &["video-to-video"],
        json!({}),
    );
    assert!(
        prep(
            &kd,
            &req(
                "video-to-video",
                Some("bad"),
                json!({"draft_id":"d1"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &kd,
            &req("video-to-video", None, json!({}), vec![]),
            &[],
            &conn
        )
        .is_err()
    );

    let hf = model(
        "higgsfield",
        "h",
        "higgsfield",
        &["image-to-video"],
        json!({"max_references":4}),
    );
    let r_mesh = req(
        "image-to-video",
        Some("x"),
        json!({}),
        vec![input_ref(
            Kind::Model3d,
            "model",
            "https://example.com/m.glb",
        )],
    );
    assert!(prep(&hf, &r_mesh, &[mesh], &conn).is_err());
    let r_va = req(
        "image-to-video",
        Some("<<<image_1>>> <<<video_1>>> <<<audio_1>>>"),
        json!({"duration":5}),
        vec![
            input_ref(Kind::Image, "image", "https://example.com/a.png"),
            input_ref(Kind::Video, "video", "https://example.com/v.mp4"),
            input_ref(Kind::Audio, "audio", "https://example.com/a.mp3"),
        ],
    );
    assert!(
        prep(
            &hf,
            &r_va,
            &[
                ref_item(Kind::Image, "image", "https://example.com/a.png"),
                vid,
                aud
            ],
            &conn
        )
        .is_ok()
    );

    // openrouter-video upscale without prompt & bad duration
    let orv = model(
        "openrouter",
        "o",
        "openrouter-video",
        &["image-to-video"],
        json!({"upscale_factor":2,"durations":[5],"frames":["first_frame"],"inputs":[{"type":"image"}],"max_references":2}),
    );
    assert!(
        prep(
            &orv,
            &req(
                "image-to-video",
                None,
                json!({"duration":5}),
                vec![input_ref(Kind::Image, "first_frame", &png)]
            ),
            std::slice::from_ref(&img),
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &orv,
            &req(
                "image-to-video",
                Some("x"),
                json!({"duration":99}),
                vec![input_ref(Kind::Image, "first_frame", &png)]
            ),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );

    // veo missing projectId/location
    let veo = model("vertex", "veo", "veo", &["text-to-video"], json!({}));
    assert!(
        prep(
            &veo,
            &req("text-to-video", Some("hi"), json!({"duration":8}), vec![]),
            &[],
            &conn
        )
        .is_err()
    );

    // grok-edit video-to-video
    let ge = model(
        "xai",
        "ge",
        "grok-edit",
        &["video-to-video"],
        json!({"max_references":1}),
    );
    assert!(
        prep(
            &ge,
            &req(
                "video-to-video",
                Some("edit"),
                json!({"operation":"edit"}),
                vec![input_ref(Kind::Video, "video", "https://example.com/v.mp4")]
            ),
            &[ref_item(Kind::Video, "video", "https://example.com/v.mp4")],
            &conn
        )
        .is_ok()
    );

    // pixai-video missing firstFrameMediaId
    let pv = model("pixai", "p", "pixai-video", &["image-to-video"], json!({}));
    assert!(
        prep(
            &pv,
            &req("image-to-video", Some("pan"), json!({"duration":5}), vec![]),
            &[],
            &conn
        )
        .is_err()
    );

    // venice-video unsupported audio/hdr
    let vv = model(
        "venice",
        "v",
        "venice-video",
        &["image-to-video"],
        json!({"max_references":1}),
    );
    assert!(
        prep(
            &vv,
            &req(
                "image-to-video",
                Some("pan"),
                json!({"duration":5,"audio":true}),
                vec![input_ref(Kind::Image, "first_frame", &png)]
            ),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &vv,
            &req(
                "image-to-video",
                Some("pan"),
                json!({"duration":5,"hdr":true}),
                vec![input_ref(Kind::Image, "first_frame", &png)]
            ),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );

    // runway bad ratio; audio missing required fields; 3d rejects prompt with image & tripo non-https
    let rw = model(
        "runway",
        "gen4.5",
        "runway",
        &["text-to-video"],
        json!({"ratios":["1280:720"]}),
    );
    assert!(
        prep(
            &rw,
            &req(
                "text-to-video",
                Some("sky"),
                json!({"duration":5,"ratio":"99:1"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );
    let el = model("elevenlabs", "e", "eleven", &["text-to-audio"], json!({}));
    assert!(
        prep(
            &el,
            &req("text-to-audio", Some("hi"), json!({}), vec![]),
            &[],
            &conn
        )
        .is_err()
    );
    let sm = model(
        "surplus",
        "sm",
        "surplus-music",
        &["text-to-audio"],
        json!({}),
    );
    assert!(
        prep(
            &sm,
            &req(
                "text-to-audio",
                Some("rock"),
                json!({"lyrics":"la la","duration_seconds":10}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_ok()
    );
    let meshy = model(
        "meshy",
        "m",
        "meshy",
        &["image-to-3d"],
        json!({"max_references":1}),
    );
    assert!(
        prep(
            &meshy,
            &req(
                "image-to-3d",
                Some("nope"),
                json!({}),
                vec![input_ref(Kind::Image, "image", &png)]
            ),
            std::slice::from_ref(&img_plain),
            &conn
        )
        .is_err()
    );
    let tripo = model(
        "tripo",
        "t",
        "tripo",
        &["image-to-3d"],
        json!({"max_references":1}),
    );
    assert!(
        prep(
            &tripo,
            &req(
                "image-to-3d",
                None,
                json!({}),
                vec![input_ref(Kind::Image, "image", &png)]
            ),
            &[img_plain],
            &conn
        )
        .is_err()
    );
}

#[test]
fn grok_edit_and_extension_controls_match_documented_route() {
    let cat = crate::router::catalog::get().unwrap();
    let model = cat.model("xai", "grok-imagine-video").unwrap();
    assert_eq!(model.engine, "grok-edit");
    assert_eq!(super::controls(model).len(), 2);
    assert!(super::controls(model).iter().any(|key| key == "operation"));
    assert!(super::controls(model).iter().any(|key| key == "duration"));
    assert!(model.limits.get("resolutions").is_none());
    assert_eq!(model.limits["required"], json!(["operation"]));
    assert_eq!(
        super::control_specs(model),
        json!({
            "operation":{"type":"string","values":["edit","extend"]},
            "duration":{"type":"integer","min":2,"max":10}
        })
    );
    let conn = cjson!({});
    let url = "https://example.com/v.mp4";
    let prepare = |params| {
        prep(
            model,
            &req(
                "video-to-video",
                Some("Continue the scene"),
                params,
                vec![input_ref(Kind::Video, "video", url)],
            ),
            &[ref_item(Kind::Video, "video", url)],
            &conn,
        )
    };
    let edited = prepare(json!({"operation":"edit"})).unwrap();
    assert_eq!(edited.path, "videos/edits");
    let expected = json!({
        "model":"grok-imagine-video",
        "prompt":"Continue the scene",
        "video":{"url":url}
    });
    assert_eq!(edited.data(), &expected);
    let default = prepare(json!({"operation":"extend"})).unwrap();
    assert_eq!(default.path, "videos/extensions");
    assert_eq!(default.data(), &expected);
    for duration in 2..=10 {
        let extended = prepare(json!({"operation":"extend","duration":duration})).unwrap();
        assert_eq!(extended.path, "videos/extensions");
        let mut payload = expected.clone();
        payload["duration"] = json!(duration);
        assert_eq!(extended.data(), &payload);
    }
    for parameters in [
        json!({}),
        json!({"operation":"generate"}),
        json!({"operation":"edit","duration":6}),
        json!({"operation":"edit","resolution":"720p"}),
        json!({"operation":"extend","resolution":"480p","duration":6}),
        json!({"operation":"edit","aspect_ratio":"16:9"}),
        json!({"operation":"extend","aspect_ratio":"16:9"}),
        json!({"operation":"extend","duration":1}),
        json!({"operation":"extend","duration":11}),
        json!({"operation":"extend","duration":"6s"}),
        json!({"operation":"extend","duration":2.5}),
        json!({"operation":"extend","duration":null}),
    ] {
        assert!(prepare(parameters).is_err());
    }
}
