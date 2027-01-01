use super::*;
use crate::services::media_request::Reference as InputRef;

fn mk_model(modes: &[&str], limits: Value) -> Model {
    Model {
        provider: "openai".into(),
        id: "gpt-image-2".into(),
        name: "gpt-image-2".into(),
        modes: modes.iter().map(|s| (*s).into()).collect(),
        engine: "openai-image".into(),
        limits,
        note: None,
    }
}

fn mk_req(mode: &str, prompt: Option<&str>, params: Value, refs: Vec<InputRef>) -> Request {
    Request {
        request_id: Some("r1".into()),
        connection: None,
        model: Some("gpt-image-2".into()),
        mode: mode.into(),
        prompt: prompt.map(str::to_owned),
        parameters: params,
        references: refs,
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

fn iref(kind: Kind, role: &str) -> InputRef {
    InputRef {
        kind,
        role: role.into(),
        path: None,
        output_id: None,
        url: Some("https://example.com/a".into()),
        data_url: None,
    }
}

#[test]
fn propose_mode_handles_keywords_precedence_and_errors() {
    assert_eq!(
        propose_mode(&json!({"mode":"text-to-video"}), None).unwrap(),
        "text-to-video"
    );
    assert!(propose_mode(&json!({"mode":"bad-mode"}), None).is_err());
    assert!(propose_mode(&json!({"output":"invalid"}), None).is_err());
    assert!(propose_mode(&json!({"references":"not-array"}), None).is_err());
    assert_eq!(
        propose_mode(&json!({"prompt":"make a video clip"}), None).unwrap(),
        "text-to-video"
    );
    assert_eq!(
        propose_mode(&json!({"prompt":"یک ویدیو بساز"}), None).unwrap(),
        "text-to-video"
    );
    assert_eq!(
        propose_mode(&json!({"prompt":"narrate speech"}), None).unwrap(),
        "text-to-audio"
    );
    assert_eq!(
        propose_mode(&json!({"prompt":"موسیقی"}), None).unwrap(),
        "text-to-audio"
    );
    assert_eq!(
        propose_mode(&json!({"prompt":"3d mesh"}), None).unwrap(),
        "text-to-3d"
    );
    assert_eq!(
        propose_mode(&json!({"prompt":"مدل سه‌بعدی"}), None).unwrap(),
        "text-to-3d"
    );
    assert_eq!(
        propose_mode(
            &json!({"prompt":"cat","references":[{"kind":"image","role":"image"}]}),
            None
        )
        .unwrap(),
        "image-to-image"
    );
    assert_eq!(
        propose_mode(
            &json!({"prompt":"video","references":[{"kind":"video","role":"video"}]}),
            None
        )
        .unwrap(),
        "video-to-video"
    );
    assert_eq!(
        propose_mode(
            &json!({"prompt":"3d","references":[{"kind":"3d","role":"model"}]}),
            None
        )
        .unwrap(),
        "3d-to-3d"
    );
    assert_eq!(
        propose_mode(
            &json!({"prompt":"video","parameters":{"draft_id":"d1"}}),
            None
        )
        .unwrap(),
        "video-to-video"
    );
    assert_eq!(
        propose_mode(
            &json!({"prompt":"video","parameters":{"firstFrameMediaId":"m1"}}),
            None
        )
        .unwrap(),
        "image-to-video"
    );
    let vid_row = mk_model(&["text-to-video"], json!({}));
    assert_eq!(
        propose_mode(&json!({"prompt":"sunset"}), Some(&vid_row)).unwrap(),
        "text-to-video"
    );
    assert!(
        propose_mode(
            &json!({"prompt":"music","references":[{"kind":"3d","role":"model"}]}),
            None
        )
        .is_err()
    );
}

#[test]
fn check_dimensions_and_validate_cover_all_guards() {
    let m = mk_model(
        &["text-to-image", "image-to-image"],
        json!({
            "min_duration": 2,
            "max_duration": 10,
            "durations": [2, "5s", 10],
            "max_images": 2,
            "max_references": 2,
            "mask": false,
            "max_prompt": 10,
        }),
    );
    assert!(
        validate(
            &m,
            &mk_req("text-to-image", Some("cat"), json!({"duration":5}), vec![]),
            &json!({"duration":5})
        )
        .is_ok()
    );
    assert!(
        validate(
            &m,
            &mk_req("text-to-image", Some("cat"), json!({"duration":1}), vec![]),
            &json!({"duration":1})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req("text-to-image", Some("cat"), json!({"duration":7}), vec![]),
            &json!({"duration":7})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "text-to-image",
                Some("cat"),
                json!({"size":"10xbad"}),
                vec![]
            ),
            &json!({"size":"10xbad"})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "text-to-image",
                Some("cat"),
                json!({"size":"1024x1024"}),
                vec![]
            ),
            &json!({"size":"1024x1024"})
        )
        .is_ok()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "text-to-image",
                Some("cat"),
                json!({"image_width":512,"image_height":512}),
                vec![]
            ),
            &json!({"image_width":512,"image_height":512})
        )
        .is_ok()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "text-to-image",
                Some("cat"),
                json!({"width":512,"height":512,"size":"512x512"}),
                vec![]
            ),
            &json!({"width":512,"height":512,"size":"512x512"})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "text-to-image",
                Some("cat"),
                json!({}),
                vec![iref(Kind::Image, "image")]
            ),
            &json!({})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req("image-to-image", Some("cat"), json!({}), vec![]),
            &json!({})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "image-to-image",
                Some("cat"),
                json!({}),
                vec![iref(Kind::Image, "image"), iref(Kind::Image, "mask")]
            ),
            &json!({})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "image-to-image",
                Some("cat"),
                json!({}),
                vec![
                    iref(Kind::Image, "image"),
                    iref(Kind::Image, "image"),
                    iref(Kind::Image, "image")
                ]
            ),
            &json!({})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req("text-to-image", Some(" "), json!({}), vec![]),
            &json!({})
        )
        .is_err()
    );
    assert!(
        validate(
            &m,
            &mk_req(
                "text-to-image",
                Some("this prompt is far too long"),
                json!({}),
                vec![]
            ),
            &json!({})
        )
        .is_err()
    );
}

#[test]
fn plan_reports_warnings_for_provider_limits_and_fal_routes() {
    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".ci-work")
        .join(format!("plan-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    crate::config::managed::initialize(&tmp).unwrap();
    let change = json!({
        "action": "save",
        "connection": "oa",
        "provider": "openai",
        "models": ["gpt-image-2"],
        "default": true,
    });
    let rev = crate::config::managed::change(&tmp, &change, None, None).unwrap();
    crate::config::managed::change(&tmp, &change, rev["revision"].as_str(), None).unwrap();
    let cfg = crate::config::load_config(&[], &std::collections::HashMap::new(), &tmp).unwrap();
    let plan_venue = plan(
        &cfg,
        &json!({"provider":"venice","model":"venice-sd35","parameters":{"variants":4}}),
    )
    .unwrap();
    assert_eq!(plan_venue["estimated_cost_usd"], json!(0.04));
    let unscoped = plan(&cfg, &json!({"model":"venice-sd35"})).unwrap();
    assert!(unscoped["estimated_cost_usd"].is_null());
    // Provider mismatch
    assert!(plan(&cfg, &json!({"connection":"oa","provider":"google"})).is_err());
    // Valid plan with warnings: refs on text-to-image
    let out = plan(&cfg, &json!({"provider":"openai","model":"gpt-image-2","mode":"text-to-image","references":[{"kind":"image","role":"image"}]})).unwrap();
    assert!(out["warnings"].as_array().is_some_and(|w| !w.is_empty()));
    // Missing ref on image-to-image
    let out = plan(
        &cfg,
        &json!({"provider":"openai","model":"gpt-image-2","mode":"image-to-image"}),
    )
    .unwrap();
    assert!(out["warnings"].as_array().is_some_and(|w| !w.is_empty()));
    let vto = plan(
        &cfg,
        &json!({"provider":"bfl","model":"flux-tools/vto-v2","mode":"image-to-image",
            "references":[{"kind":"image","role":"garment"},{"kind":"image","role":"person"}]}),
    )
    .unwrap();
    assert_eq!(vto["required_roles"], json!(["person","garment"]));
    assert_eq!(vto["route"]["limits"]["max_outputs"], 1);
    // Fal canonical edit route
    let out = plan(
        &cfg,
        &json!({"provider":"fal","model":"fal-ai/flux/dev","mode":"image-to-image"}),
    )
    .unwrap();
    assert!(out["warnings"].is_array());
    let _ = std::fs::remove_dir_all(&tmp);
}
