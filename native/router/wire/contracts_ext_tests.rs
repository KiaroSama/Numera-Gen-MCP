use super::*;
use crate::{media::fal::Reference, router::catalog};

fn make_input<'a>(
    model: &'a Model,
    request: &'a Request,
    refs: &'a [Reference],
    params: &'a Value,
    conn: &'a crate::compat::value::Value,
) -> Input<'a> {
    Input {
        model,
        request,
        refs,
        parameters: params,
        connection: conn,
    }
}

fn dummy_req(model: &str, mode: &str, prompt: Option<&str>, urls: &[&str]) -> Request {
    Request {
        request_id: None,
        connection: Some("c".into()),
        model: Some(model.into()),
        mode: mode.into(),
        prompt: prompt.map(str::to_owned),
        references: urls
            .iter()
            .map(|u| crate::services::media_request::Reference {
                kind: Kind::Image,
                role: "image".into(),
                output_id: None,
                path: None,
                url: Some((*u).to_owned()),
                data_url: None,
            })
            .collect(),
        parameters: json!({}),
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

#[test]
fn runway_gen4_turbo_requires_image_to_video() {
    let cat = catalog::get().unwrap();
    let model = cat.model("runway", "gen4_turbo").unwrap();
    let conn = crate::compat::value::json!({});
    let params = json!({"ratio":"1280:720","duration":5});
    let text = dummy_req("gen4_turbo", "text-to-video", Some("Slow pan"), &[]);
    let input = make_input(model, &text, &[], &params, &conn);
    assert_eq!(input.prepare().err().unwrap().code, "invalid_input");
    assert_eq!(model.modes.len(), 1);
    assert_eq!(model.modes[0], "image-to-video");

    let url = "https://example.invalid/start.png";
    let image = dummy_req("gen4_turbo", "image-to-video", Some("Slow pan"), &[url]);
    let refs = [Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: url.into(),
    }];
    let op = make_input(model, &image, &refs, &params, &conn)
        .prepare()
        .unwrap();
    assert_eq!(op.path, "image_to_video");
    assert_eq!(op.data["model"], "gen4_turbo");
    assert_eq!(op.data["promptImage"], url);
}

#[test]
fn tripo_suno_venice_deepinfra_google_and_runway_prepare_and_reject() {
    let conn = crate::compat::value::json!({});
    let cat = catalog::get().unwrap();

    // Tripo image
    let tripo_b = cat.model("tripo", "banana").unwrap();
    let req = dummy_req("banana", "text-to-image", Some("glass vase"), &[]);
    let p = json!({"aspect_ratio":"16:9","output_format":"png"});
    let op = prepare(&make_input(tripo_b, &req, &[], &p, &conn)).unwrap();
    assert_eq!(op.path, "generation/text-to-image");
    assert_eq!(op.data["aspect_ratio"], "16:9");
    // watermark rejected on banana
    let bad_p = json!({"watermark":false});
    assert!(prepare(&make_input(tripo_b, &req, &[], &bad_p, &conn)).is_err());
    // aspect_ratio rejected on seedream
    let tripo_s = cat.model("tripo", "seedream_v5").unwrap();
    assert!(prepare(&make_input(tripo_s, &req, &[], &p, &conn)).is_err());
    assert!(prepare(&make_input(tripo_s, &req, &[], &bad_p, &conn)).is_ok());

    // Suno music
    let suno = cat.model("suno", "V6").unwrap();
    let sreq = dummy_req("V6", "text-to-audio", Some("ambient rain"), &[]);
    let sp = json!({"customMode":true,"instrumental":false,"title":"Rain","vocalGender":"f"});
    let sop = prepare(&make_input(suno, &sreq, &[], &sp, &conn)).unwrap();
    assert_eq!(sop.path, "generate");
    assert_eq!(sop.data["customMode"], true);
    let sbad = json!({"customMode":false,"title":"No"});
    assert!(prepare(&make_input(suno, &sreq, &[], &sbad, &conn)).is_err());
    let svg = json!({"customMode":true,"vocalGender":"x"});
    assert!(prepare(&make_input(suno, &sreq, &[], &svg, &conn)).is_err());

    // Venice voice-changer
    let vvc = cat.model("venice", "elevenlabs-voice-changer").unwrap();
    let vreq = dummy_req(
        "elevenlabs-voice-changer",
        "audio-to-audio",
        None,
        &["https://example.invalid/in.mp3"],
    );
    let vref = [Reference {
        kind: Kind::Audio,
        role: "audio".into(),
        url: "https://example.invalid/in.mp3".into(),
    }];
    let vp = json!({"voice":"Aria","remove_background_noise":true});
    let vop = prepare(&make_input(vvc, &vreq, &vref, &vp, &conn)).unwrap();
    assert_eq!(vop.path, "audio/voice-changer/queue");
    assert!(prepare(&make_input(vvc, &vreq, &[], &vp, &conn)).is_err());

    // DeepInfra Bria video
    let bria = cat.model("deepinfra", "Bria/video_eraser").unwrap();
    let breq = dummy_req(
        "Bria/video_eraser",
        "video-to-video",
        None,
        &[
            "https://example.invalid/v.mp4",
            "https://example.invalid/m.mp4",
        ],
    );
    let brefs = [
        Reference {
            kind: Kind::Video,
            role: "video".into(),
            url: "https://example.invalid/v.mp4".into(),
        },
        Reference {
            kind: Kind::Video,
            role: "mask".into(),
            url: "https://example.invalid/m.mp4".into(),
        },
    ];
    let bp = json!({"preserve_audio":true,"auto_trim":true});
    let bop = prepare(&make_input(bria, &breq, &brefs, &bp, &conn)).unwrap();
    assert_eq!(bop.path, "inference/Bria/video_eraser");
    assert!(prepare(&make_input(bria, &breq, &brefs[..1], &bp, &conn)).is_err());

    let kp = cat
        .model("deepinfra", "Bria/video_mask_by_key_points")
        .unwrap();
    let kreq = dummy_req(
        "Bria/video_mask_by_key_points",
        "video-to-video",
        None,
        &["https://example.invalid/v.mp4"],
    );
    let kpp = json!({"key_points":[{"type":"positive","x":10,"y":20}]});
    assert!(prepare(&make_input(kp, &kreq, &brefs[..1], &kpp, &conn)).is_ok());
    let kbad = json!({"key_points":[{"type":"bad","x":10,"y":20}]});
    assert!(prepare(&make_input(kp, &kreq, &brefs[..1], &kbad, &conn)).is_err());

    // Runway act_two, layers, upscale, audio, 3d
    let act = cat.model("runway", "act_two").unwrap();
    let areq = dummy_req(
        "act_two",
        "image-to-video",
        None,
        &[
            "https://example.invalid/char.png",
            "https://example.invalid/perf.mp4",
        ],
    );
    let arefs = [
        Reference {
            kind: Kind::Image,
            role: "image".into(),
            url: "https://example.invalid/char.png".into(),
        },
        Reference {
            kind: Kind::Video,
            role: "video".into(),
            url: "https://example.invalid/perf.mp4".into(),
        },
    ];
    let aop = prepare(&make_input(
        act,
        &areq,
        &arefs,
        &json!({"bodyControl":true}),
        &conn,
    ))
    .unwrap();
    assert_eq!(aop.path, "character_performance");

    let layers = cat.model("runway", "nano_banana_3_layers").unwrap();
    let lreq = dummy_req(
        "nano_banana_3_layers",
        "image-to-image",
        None,
        &["https://example.invalid/img.png"],
    );
    assert_eq!(
        prepare(&make_input(layers, &lreq, &arefs[..1], &json!({}), &conn))
            .unwrap()
            .path,
        "text_to_image"
    );

    let dub = cat.model("runway", "eleven_voice_dubbing").unwrap();
    let dreq = dummy_req(
        "eleven_voice_dubbing",
        "audio-to-audio",
        None,
        &["https://example.invalid/a.mp3"],
    );
    assert!(
        prepare(&make_input(
            dub,
            &dreq,
            &vref,
            &json!({"targetLang":"es"}),
            &conn
        ))
        .is_ok()
    );
    assert!(prepare(&make_input(dub, &dreq, &vref, &json!({}), &conn)).is_err());

    let mesh = cat.model("runway", "tripo3d_h3_5").unwrap();
    let mreq = dummy_req("tripo3d_h3_5", "text-to-3d", Some("chair"), &[]);
    assert_eq!(
        prepare(&make_input(
            mesh,
            &mreq,
            &[],
            &json!({"faceLimit":10000}),
            &conn
        ))
        .unwrap()
        .path,
        "text_to_mesh"
    );

    let hdr = cat.model("runway", "ruby").unwrap();
    let hreq = dummy_req(
        "ruby",
        "video-to-video",
        None,
        &["https://example.invalid/v.mp4"],
    );
    assert_eq!(
        prepare(&make_input(
            hdr,
            &hreq,
            &brefs[..1],
            &json!({"outputFormat":"hdr10"}),
            &conn
        ))
        .unwrap()
        .path,
        "video_to_hdr"
    );

    // Google Interactions video
    let go = cat.model("google", "gemini-omni-1.2-flash").unwrap();
    let greq = dummy_req(
        "gemini-omni-1.2-flash",
        "text-to-video",
        Some("fox in snow"),
        &[],
    );
    assert_eq!(
        prepare(&make_input(go, &greq, &[], &json!({}), &conn))
            .unwrap()
            .path,
        "interactions"
    );

    // Parameter validation rejects unknown / wrong types
    assert!(validate_allowed(tripo_b, &json!({"unknown_key":"x"})).is_err());
    assert!(validate_allowed(suno, &json!({"customMode":"yes"})).is_err());
    assert!(validate_allowed(mesh, &json!({"faceLimit":1.5})).is_err());
    assert!(validate_allowed(suno, &json!({"duration":"5s"})).is_err());
    assert!(validate_allowed(tripo_b, &json!({"size":""})).is_err());
}

#[test]
fn parse_sync_pending_and_poll_outcomes() {
    let cat = catalog::get().unwrap();
    let tripo = cat.model("tripo", "banana").unwrap();
    match parse_sync_or_pending(tripo, Kind::Image, &json!({"data":{"task_id":"t-1"}})).unwrap() {
        Outcome::Pending(h) => assert_eq!(h["id"], "t-1"),
        _ => panic!("expected pending"),
    }
    match parse_poll(
        tripo,
        &json!({"data":{"status":"success","output":{"generated_image_url":"https://cdn.example/a.png"}}}),
    )
    .unwrap()
    {
        Some(Outcome::Complete(arts)) => assert_eq!(arts[0].url, "https://cdn.example/a.png"),
        _ => panic!("expected complete"),
    }
    assert!(matches!(
        parse_poll(tripo, &json!({"data":{"status":"running"}})).unwrap(),
        Some(Outcome::Pending(_))
    ));
    assert!(matches!(
        parse_poll(tripo, &json!({"data":{"status":"failed"}})).unwrap(),
        Some(Outcome::Failed("failed"))
    ));
    assert!(matches!(
        parse_poll(tripo, &json!({"data":{"status":"cancelled"}})).unwrap(),
        Some(Outcome::Failed("cancelled"))
    ));

    let suno = cat.model("suno", "V6").unwrap();
    assert!(parse_sync_or_pending(suno, Kind::Audio, &json!({"code":400,"msg":"bad"})).is_err());
    assert!(matches!(
        parse_sync_or_pending(
            suno,
            Kind::Audio,
            &json!({"code":200,"data":{"taskId":"s-1"}})
        )
        .unwrap(),
        Outcome::Pending(_)
    ));
    match parse_poll(
        suno,
        &json!({"data":{"status":"SUCCESS","response":{"sunoData":[{"audio_url":"https://cdn.example/s.mp3"}]}}}),
    )
    .unwrap()
    {
        Some(Outcome::Complete(arts)) => assert_eq!(arts.len(), 1),
        _ => panic!("expected suno complete"),
    }
    assert!(matches!(
        parse_poll(suno, &json!({"data":{"status":"PENDING"}})).unwrap(),
        Some(Outcome::Pending(_))
    ));
    assert!(matches!(
        parse_poll(suno, &json!({"data":{"status":"GENERATE_AUDIO_FAILED"}})).unwrap(),
        Some(Outcome::Failed("failed"))
    ));

    let bria = cat
        .model("deepinfra", "Bria/video_remove_background")
        .unwrap();
    assert!(matches!(
        parse_sync_or_pending(
            bria,
            Kind::Video,
            &json!({"video_url":"https://cdn.example/v.mp4"})
        )
        .unwrap(),
        Outcome::Complete(_)
    ));
    assert!(matches!(
        parse_sync_or_pending(bria, Kind::Video, &json!({"request_id":"r-1"})).unwrap(),
        Outcome::Pending(_)
    ));
    assert!(parse_sync_or_pending(bria, Kind::Video, &json!({})).is_err());

    let go = cat.model("google", "gemini-omni-1.2-flash").unwrap();
    let completed = json!({
        "id": "int-1",
        "status": "completed",
        "steps": [{"type":"model_output","content":[{"type":"video","uri":"https://cdn.example/v.mp4"}]}]
    });
    assert!(matches!(
        parse_sync_or_pending(go, Kind::Video, &completed).unwrap(),
        Outcome::Complete(_)
    ));
    assert!(matches!(
        parse_poll(go, &completed).unwrap(),
        Some(Outcome::Complete(_))
    ));
    assert!(matches!(
        parse_poll(go, &json!({"status":"in_progress"})).unwrap(),
        Some(Outcome::Pending(_))
    ));
    assert!(matches!(
        parse_poll(go, &json!({"status":"failed"})).unwrap(),
        Some(Outcome::Failed("failed"))
    ));
    assert!(matches!(
        parse_poll(go, &json!({"status":"cancelled"})).unwrap(),
        Some(Outcome::Failed("cancelled"))
    ));
    assert!(
        parse_poll(bria, &json!({"status":"succeeded"}))
            .unwrap()
            .is_none()
    );

    assert!(prompt_forbidden(cat.model("runway", "ruby").unwrap()));
    assert!(prompt_optional(cat.model("runway", "act_two").unwrap()));
    assert!(!handles("unknown-engine"));
    assert!(!supports_mode("unknown-engine", "text-to-image"));
    assert_eq!(allowed_fields("unknown-engine"), "");
}

#[test]
fn validate_allowed_and_prepare_error_branches() {
    let cat = catalog::get().unwrap();
    let conn =
        crate::compat::value::json!({"provider":"tripo","baseUrl":"https://api.tripo3d.ai/v3"});

    // Tripo rejections
    let banana = cat.model("tripo", "banana").unwrap();
    let req_img = dummy_req("banana", "text-to-image", Some("cat"), &[]);
    let img_ref = Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: "https://cdn.example/a.png".into(),
    };
    assert!(
        prepare(&make_input(
            banana,
            &req_img,
            std::slice::from_ref(&img_ref),
            &json!({}),
            &conn
        ))
        .is_err()
    );
    let seedream = cat.model("tripo", "seedream_v4").unwrap();
    let req_sd = dummy_req("seedream_v4", "text-to-image", Some("cat"), &[]);
    assert!(
        prepare(&make_input(
            seedream,
            &req_sd,
            &[],
            &json!({"aspect_ratio": "1:1"}),
            &conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            banana,
            &req_img,
            &[],
            &json!({"watermark": true}),
            &conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            banana,
            &req_img,
            &[],
            &json!({"unknown_field": "x"}),
            &conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            banana,
            &req_img,
            &[],
            &json!({"watermark": "yes"}),
            &conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            banana,
            &req_img,
            &[],
            &json!({"size": ""}),
            &conn
        ))
        .is_err()
    );
    let req_no_prompt = dummy_req("banana", "text-to-image", Some("   "), &[]);
    assert!(prepare(&make_input(banana, &req_no_prompt, &[], &json!({}), &conn)).is_err());

    // Suno rejections
    let suno = cat.model("suno", "V6").unwrap();
    let suno_conn =
        crate::compat::value::json!({"provider":"suno","baseUrl":"https://api.sunoapi.org"});
    let req_suno = dummy_req("V6", "text-to-audio", Some("jazz"), &[]);
    assert!(
        prepare(&make_input(
            suno,
            &req_suno,
            std::slice::from_ref(&img_ref),
            &json!({}),
            &suno_conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            suno,
            &req_suno,
            &[],
            &json!({"title": "Song"}),
            &suno_conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            suno,
            &req_suno,
            &[],
            &json!({"customMode": true, "vocalGender": "x"}),
            &suno_conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            suno,
            &req_suno,
            &[],
            &json!({"customMode": true, "duration": "ten"}),
            &suno_conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            suno,
            &req_suno,
            &[],
            &json!({"customMode": true, "seed": "one"}),
            &suno_conn
        ))
        .is_err()
    );
    let req_suno_ok = dummy_req("V6", "text-to-audio", Some("jazz"), &[]);
    assert!(prepare(&make_input(suno, &req_suno_ok, &[], &json!({"customMode": true, "instrumental": true, "vocalGender": "m", "duration": 60.0}), &suno_conn)).is_ok());

    // DeepInfra Bria key_points validation
    let bria = cat
        .model("deepinfra", "Bria/video_remove_background")
        .unwrap();
    let bria_conn =
        crate::compat::value::json!({"provider":"deepinfra","baseUrl":"https://api.deepinfra.com"});
    let vid_ref = Reference {
        kind: Kind::Video,
        role: "video".into(),
        url: "https://cdn.example/v.mp4".into(),
    };
    let req_bria = dummy_req(
        "Bria/video_remove_background",
        "video-to-video",
        None,
        &["https://cdn.example/v.mp4"],
    );
    assert!(
        prepare(&make_input(
            bria,
            &req_bria,
            std::slice::from_ref(&vid_ref),
            &json!({"key_points": []}),
            &bria_conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            bria,
            &req_bria,
            std::slice::from_ref(&vid_ref),
            &json!({"key_points": [{"type": "bad", "x": 1, "y": 2}]}),
            &bria_conn
        ))
        .is_err()
    );
    assert!(
        prepare(&make_input(
            bria,
            &req_bria,
            std::slice::from_ref(&vid_ref),
            &json!({"key_points": [{"type": "positive", "x": 1.0, "y": 2.0}]}),
            &bria_conn
        ))
        .is_ok()
    );
    assert!(prepare(&make_input(bria, &req_bria, &[], &json!({}), &bria_conn)).is_err());

    // Runway 3D missing ref & unknown engine
    let r3d = cat.model("runway", "trellis_2").unwrap();
    let rw_conn =
        crate::compat::value::json!({"provider":"runway","baseUrl":"https://api.dev.runwayml.com"});
    let req_r3d = dummy_req("trellis_2", "image-to-3d", None, &[]);
    assert!(prepare(&make_input(r3d, &req_r3d, &[], &json!({}), &rw_conn)).is_err());
    let req_r3d_t = dummy_req("trellis_2", "text-to-3d", Some("chair"), &[]);
    assert!(
        prepare(&make_input(
            r3d,
            &req_r3d_t,
            &[],
            &json!({"faceLimit": 10000}),
            &rw_conn
        ))
        .is_ok()
    );

    let bogus = Model {
        provider: "x".into(),
        id: "y".into(),
        name: "y".into(),
        modes: vec!["text-to-image".into()],
        engine: "unknown-engine".into(),
        limits: json!({}),
        note: None,
    };
    let req_bogus = dummy_req("y", "text-to-image", Some("hi"), &[]);
    assert!(prepare(&make_input(&bogus, &req_bogus, &[], &json!({}), &conn)).is_err());

    // Venice voice-changer error paths
    let vvc = cat.model("venice", "elevenlabs-voice-changer").unwrap();
    let v_conn =
        crate::compat::value::json!({"provider":"venice","baseUrl":"https://api.venice.ai/api/v1"});
    let req_vvc = dummy_req("elevenlabs-voice-changer", "audio-to-audio", None, &[]);
    assert!(prepare(&make_input(vvc, &req_vvc, &[], &json!({}), &v_conn)).is_err());
}

#[test]
fn poll_and_sync_error_edge_cases() {
    let cat = catalog::get().unwrap();
    let tripo = cat.model("tripo", "banana").unwrap();
    assert!(
        parse_sync_or_pending(tripo, Kind::Image, &json!({"data": {"task_id": "../bad"}})).is_err()
    );
    assert!(parse_poll(tripo, &json!({"data": {"status": "unknown"}})).is_err());
    assert!(parse_poll(tripo, &json!({"data": {"status": "success", "output": {}}})).is_err());
    assert!(
        parse_poll(tripo, &json!({"data": {"status": "queued"}}))
            .unwrap()
            .is_some()
    );

    let suno = cat.model("suno", "V6").unwrap();
    assert!(parse_sync_or_pending(suno, Kind::Audio, &json!({"code": 500})).is_err());
    assert!(parse_sync_or_pending(suno, Kind::Audio, &json!({"code": 200, "data": {}})).is_err());
    assert!(parse_poll(suno, &json!({"data": {"status": "UNKNOWN"}})).is_err());
    assert!(
        parse_poll(
            suno,
            &json!({"data": {"status": "SUCCESS", "response": {"sunoData": []}}})
        )
        .is_err()
    );
    assert!(
        parse_poll(
            suno,
            &json!({"data": {"status": "SUCCESS", "response": {"sunoData": [{}]}}})
        )
        .is_err()
    );
    assert!(matches!(
        parse_poll(suno, &json!({"data": {"status": "TEXT_SUCCESS"}})).unwrap(),
        Some(Outcome::Pending(_))
    ));
    assert!(matches!(
        parse_poll(suno, &json!({"data": {"status": "SENSITIVE_WORD_ERROR"}})).unwrap(),
        Some(Outcome::Failed("failed"))
    ));

    let go = cat.model("google", "gemini-omni-1.2-flash").unwrap();
    assert!(parse_sync_or_pending(go, Kind::Video, &json!({})).is_err());
    assert!(matches!(
        parse_sync_or_pending(
            go,
            Kind::Video,
            &json!({"id": "int-2", "status": "in_progress"})
        )
        .unwrap(),
        Outcome::Pending(_)
    ));
    assert!(parse_poll(go, &json!({"status": "completed"})).is_err());
    assert!(parse_poll(go, &json!({"status": "weird"})).is_err());
    assert!(matches!(
        parse_poll(go, &json!({"status": "error"})).unwrap(),
        Some(Outcome::Failed("failed"))
    ));
    assert!(matches!(
        parse_poll(go, &json!({"status": "canceled"})).unwrap(),
        Some(Outcome::Failed("cancelled"))
    ));
    assert!(matches!(
        parse_poll(go, &json!({"status": "pending"})).unwrap(),
        Some(Outcome::Pending(_))
    ));

    assert_eq!(
        extract_job_id("tripo-image", &json!({"data":{"task_id":"ok-1"}})).as_deref(),
        Some("ok-1")
    );
    assert_eq!(
        extract_job_id("venice-voice-changer", &json!({"queue_id":"q-1"})).as_deref(),
        Some("q-1")
    );
    assert_eq!(
        extract_job_id("runway-video", &json!({"id":"r-1"})).as_deref(),
        Some("r-1")
    );
    assert!(extract_job_id("runway-video", &json!({"id":"bad/id"})).is_none());
}

#[test]
fn runway_video_image_and_audio_error_branches() {
    let cat = catalog::get().unwrap();
    let conn =
        crate::compat::value::json!({"provider":"runway","baseUrl":"https://api.dev.runwayml.com"});
    let u_img = "https://cdn.example/a.png";
    let u_vid = "https://cdn.example/v.mp4";
    let img = Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: u_img.into(),
    };
    let vid = Reference {
        kind: Kind::Video,
        role: "video".into(),
        url: u_vid.into(),
    };
    let bad = |m: &Model, mode: &str, p: Option<&str>, urls: &[&str], refs: &[Reference]| {
        let r = dummy_req(&m.id, mode, p, urls);
        assert!(prepare(&make_input(m, &r, refs, &json!({}), &conn)).is_err());
    };
    let act = cat.model("runway", "act_two").unwrap();
    bad(
        act,
        "video-to-video",
        None,
        &[u_img],
        std::slice::from_ref(&img),
    );
    bad(
        act,
        "video-to-video",
        None,
        &[u_vid],
        std::slice::from_ref(&vid),
    );
    bad(
        act,
        "video-to-video",
        None,
        &[u_img, u_img, u_vid],
        &[img.clone(), img.clone(), vid],
    );
    let layers = cat.model("runway", "nano_banana_3_layers").unwrap();
    bad(layers, "image-to-image", Some("split"), &[], &[]);
    let rv = Model {
        provider: "runway".into(),
        id: "gen4_turbo".into(),
        name: "gen4_turbo".into(),
        modes: vec!["text-to-video".into()],
        engine: "runway-video".into(),
        limits: json!({}),
        note: None,
    };
    bad(
        &rv,
        "text-to-video",
        Some("p"),
        &[u_img],
        std::slice::from_ref(&img),
    );
    bad(&rv, "image-to-video", Some("p"), &[], &[]);
    bad(&rv, "video-to-video", Some("p"), &[], &[]);
    bad(&rv, "text-to-audio", Some("p"), &[], &[]);
    assert!(parse_sync_or_pending(&rv, Kind::Video, &json!({})).is_err());
    assert!(parse_sync_or_pending(&rv, Kind::Video, &json!({"id":"job-1"})).is_ok());
    let ven = cat.model("venice", "elevenlabs-voice-changer").unwrap();
    assert!(parse_sync_or_pending(ven, Kind::Audio, &json!({})).is_err());
    assert!(parse_sync_or_pending(ven, Kind::Audio, &json!({"queue_id":"q-2"})).is_ok());
    let seed_aud = cat.model("runway", "seed_audio").unwrap();
    let req_sa = dummy_req("seed_audio", "text-to-audio", Some("hi"), &[]);
    assert!(
        prepare(&make_input(
            seed_aud,
            &req_sa,
            &[],
            &json!({"voice":"nova"}),
            &conn
        ))
        .is_ok()
    );
    assert!(prepare(&make_input(seed_aud, &req_sa, &[], &json!({}), &conn)).is_ok());
}
