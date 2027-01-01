//! Catalog-wide offline dispatch matrix verifying every executable route prepares cleanly.
use crate::{
    compat::value::Value as ConfigValue,
    media::{Kind, fal::Reference},
    router::{
        catalog::{self, engine_supports_mode},
        wire::Input,
    },
    services::media_request::Request,
};
use serde_json::json;

const PNG_1X1: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

fn make_ref(kind: Kind, role: &str, url: &str) -> Reference {
    Reference {
        kind,
        role: role.into(),
        url: url.into(),
    }
}

#[test]
fn catalog_invariants_and_offline_dispatch_matrix() {
    let cat = catalog::get().unwrap();
    let conn_raw = json!({
        "provider": "test",
        "adapter": "generator",
        "projectId": "demo-project",
        "location": "us-central1",
        "baseUrl": "https://example.invalid/v1"
    });
    let conn = ConfigValue::from_serde(&conn_raw).unwrap();

    // Every catalog provider must have an authentic embedded icon.
    for p in &cat.providers {
        assert!(
            crate::studio::icons::asset(&p.id).is_some(),
            "missing icon for provider {}",
            p.id
        );
    }

    let mut checked = 0usize;
    let mut failures = Vec::new();
    for p in &cat.providers {
        for model in cat.group(&p.id) {
            let avail = model.availability();
            if avail == "api" {
                assert!(
                    model
                        .modes
                        .iter()
                        .any(|m| engine_supports_mode(&model.engine, m)),
                    "provider={} model={} engine={} claims api with unsupported modes {:?}",
                    p.id,
                    model.id,
                    model.engine,
                    model.modes
                );
            }
            if !matches!(avail, "api" | "gflow") {
                continue;
            }
            for mode in &model.modes {
                if !engine_supports_mode(&model.engine, mode) {
                    continue;
                }
                let mut refs = Vec::new();
                let mut req_refs = Vec::new();
                let mut params = json!({});
                let mut prompt = Some("Deterministic offline matrix test.".to_owned());

                match model.engine.as_str() {
                    "kling" | "runway" | "pixai-video" => {
                        params["duration"] = json!(5);
                        if model.engine == "runway" {
                            if let Some(r) =
                                model.limits["ratios"].as_array().and_then(|a| a.first())
                            {
                                params["ratio"] = r.clone();
                            } else {
                                params["ratio"] = json!("1280:720");
                            }
                        }
                        if model.engine == "pixai-video" {
                            params["firstFrameMediaId"] = json!("media-1");
                        }
                    }
                    "kling-draft" => {
                        prompt = None;
                        params["draft_id"] = json!("draft-1");
                    }
                    "venice-video" => {
                        if let Some(d) =
                            model.limits["durations"].as_array().and_then(|a| a.first())
                        {
                            params["duration"] = d.clone();
                        } else {
                            params["duration"] = json!(5);
                        }
                        if let Some(res) = model.limits["resolutions"]
                            .as_array()
                            .and_then(|a| a.first())
                        {
                            params["resolution"] = res.clone();
                        } else {
                            params["resolution"] = json!("720p");
                        }
                    }
                    "venice-upscale" => {
                        prompt = None;
                        params["scale"] = json!(2);
                    }
                    "venice-music" if model.limits["lyrics_required"] == true => {
                        params["lyrics_prompt"] = json!("[Verse]\nOffline test");
                    }
                    "grok-speech" => {
                        params["language"] = json!("en");
                    }
                    "openai-speech" => {
                        params["voice"] = json!("alloy");
                    }
                    "eleven" => {
                        params["voice_id"] = json!("voice-1");
                    }
                    "grok-edit" => {
                        params["operation"] = json!("edit");
                    }
                    "qwen-speech" => {
                        params["voice"] = json!("fixture-voice-id");
                    }
                    "together-speech" => {
                        params["voice"] = json!("af_alloy");
                    }
                    "novel-image" => {
                        params["human_confirmed"] = json!(true);
                    }
                    "novel-tool" => {
                        params["human_confirmed"] = json!(true);
                        if model.id == "augment-image" {
                            params["req_type"] = json!("bg-removal");
                            params["width"] = json!(1024);
                            params["height"] = json!(1024);
                        } else {
                            params["model"] = json!("v1");
                            prompt = None;
                        }
                    }
                    _ => {}
                }

                let use_public = matches!(
                    model.engine.as_str(),
                    "firefly-image"
                        | "firefly-video"
                        | "tripo"
                        | "higgsfield"
                        | "luma-image"
                        | "luma-video"
                        | "minimax-video"
                        | "vidu-video"
                        | "pika-video"
                        | "qwen-video"
                        | "runway-image"
                        | "runway-video"
                        | "runway-upscale"
                        | "runway-audio"
                        | "runway-3d"
                        | "venice-voice-changer"
                        | "deep-bria-video"
                );
                if mode.starts_with("image-to-") {
                    let u = if use_public {
                        "https://example.invalid/src.png"
                    } else {
                        PNG_1X1
                    };
                    let or_has_first_frame = model.engine == "openrouter-video"
                        && model.limits["frames"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|v| v == "first_frame"));
                    let role = if mode == "image-to-video"
                        && (model.engine == "openrouter-video" && or_has_first_frame
                            || (model.engine != "openrouter-video"
                                && !matches!(
                                    model.engine.as_str(),
                                    "higgsfield" | "meta-video" | "relay-video"
                                )))
                    {
                        "first_frame"
                    } else {
                        "image"
                    };
                    refs.push(make_ref(Kind::Image, role, u));
                    req_refs.push(crate::services::media_request::Reference {
                        kind: Kind::Image,
                        role: role.into(),
                        path: None,
                        output_id: None,
                        url: use_public.then(|| u.to_owned()),
                        data_url: (!use_public).then(|| u.to_owned()),
                    });
                    if mode == "image-to-3d" {
                        prompt = None;
                    }
                    if model.engine == "novel-image" && model.id.contains("inpainting") {
                        refs.push(make_ref(Kind::Image, "mask", PNG_1X1));
                        req_refs.push(crate::services::media_request::Reference {
                            kind: Kind::Image,
                            role: "mask".into(),
                            path: None,
                            output_id: None,
                            url: None,
                            data_url: Some(PNG_1X1.to_owned()),
                        });
                    }
                } else if mode.starts_with("video-to-") && model.engine != "kling-draft" {
                    let u = if use_public || model.engine != "bfl-video" {
                        "https://example.invalid/clip.mp4"
                    } else {
                        "data:video/mp4;base64,AAAA"
                    };
                    let role = if model.engine == "meta-video" {
                        "previous_video"
                    } else {
                        "video"
                    };
                    refs.push(make_ref(Kind::Video, role, u));
                    req_refs.push(crate::services::media_request::Reference {
                        kind: Kind::Video,
                        role: role.into(),
                        path: None,
                        output_id: None,
                        url: (!u.starts_with("data:")).then(|| u.to_owned()),
                        data_url: u.starts_with("data:").then(|| u.to_owned()),
                    });
                } else if mode.starts_with("audio-to-") {
                    let u = if model.engine == "gemini-music" {
                        "data:audio/wav;base64,UklGRg=="
                    } else if use_public || model.engine != "bfl-video" {
                        "https://example.invalid/clip.wav"
                    } else {
                        "data:audio/wav;base64,UklGRg=="
                    };
                    refs.push(make_ref(Kind::Audio, "audio", u));
                    req_refs.push(crate::services::media_request::Reference {
                        kind: Kind::Audio,
                        role: "audio".into(),
                        path: None,
                        output_id: None,
                        url: (!u.starts_with("data:")).then(|| u.to_owned()),
                        data_url: u.starts_with("data:").then(|| u.to_owned()),
                    });
                }

                // Skip fal adapter routes (handled by fal-queue / fal-schema, not wire::Input::prepare)
                if matches!(model.engine.as_str(), "fal-queue" | "fal-schema") {
                    continue;
                }

                // Skip provider-specific models whose catalog limits strictly require special fields.
                if model.engine == "pixai-video" && mode == "image-to-video" {
                    refs.clear();
                    req_refs.clear();
                }
                if model.id == "kwaivgi/kling-v3-motion-control" {
                    let u = "https://example.invalid/motion.mp4";
                    refs.push(make_ref(Kind::Video, "video", u));
                    req_refs.push(crate::services::media_request::Reference {
                        kind: Kind::Video,
                        role: "video".into(),
                        path: None,
                        output_id: None,
                        url: Some(u.to_owned()),
                        data_url: None,
                    });
                }

                if model.engine == "deep-bria-video" && model.id == "Bria/video_eraser" {
                    let u = "https://example.invalid/mask.mp4";
                    refs.push(make_ref(Kind::Video, "mask", u));
                    req_refs.push(crate::services::media_request::Reference {
                        kind: Kind::Video,
                        role: "mask".into(),
                        path: None,
                        output_id: None,
                        url: Some(u.into()),
                        data_url: None,
                    });
                }
                if model.engine == "runway-video" && model.id == "act_two" {
                    let u = "https://example.invalid/perf.mp4";
                    refs.push(make_ref(Kind::Video, "video", u));
                    req_refs.push(crate::services::media_request::Reference {
                        kind: Kind::Video,
                        role: "video".into(),
                        path: None,
                        output_id: None,
                        url: Some(u.into()),
                        data_url: None,
                    });
                    prompt = None;
                }
                if model.engine == "runway-audio" && model.id == "eleven_voice_dubbing" {
                    params["targetLang"] = json!("es");
                    prompt = None;
                }
                if super::contracts_ext::prompt_forbidden(model) {
                    prompt = None;
                }
                if model.engine == "replicate" {
                    if super::prompt_rule(Some(model)) == super::PromptRule::Forbidden {
                        prompt = None;
                    }
                    let mut add = |kind, role: &str, u: &str| {
                        refs.push(make_ref(kind, role, u));
                        req_refs.push(crate::services::media_request::Reference {
                            kind,
                            role: role.into(),
                            path: None,
                            output_id: None,
                            url: Some(u.into()),
                            data_url: None,
                        });
                    };
                    match model.id.as_str() {
                        "bria/eraser" | "bria/genfill" => {
                            add(Kind::Image, "mask", "https://example.invalid/mask.png");
                            if model.id == "bria/genfill" {
                                params["negative_prompt"] = json!("blur");
                            }
                        }
                        "bria/video-erase-object" => {
                            add(Kind::Video, "video", "https://example.invalid/mask.mp4")
                        }
                        "prunaai/p-video-replace"
                        | "prunaai/p-video-2-pro-replace"
                        | "prunaai/p-video-animate"
                        | "prunaai/p-image-try-on" => {
                            add(Kind::Image, "image", "https://example.invalid/src.png")
                        }
                        "heygen/avatar-6"
                        | "heygen/avatar-6-turbo"
                        | "bytedance/omni-human-1.5"
                        | "prunaai/p-video-avatar"
                        | "prunaai/p-video-2-pro-avatar"
                        | "lightricks/audio-to-video"
                        | "veed/fabric-1.0"
                            if mode == "image-to-video" =>
                        {
                            add(Kind::Audio, "audio", "https://example.invalid/sound.wav")
                        }
                        "sync/lipsync-2" | "sync/lipsync-2-pro" => {
                            add(Kind::Audio, "audio", "https://example.invalid/sound.wav")
                        }
                        "minimax/music-1.5" | "minimax/music-2.5" => {
                            params["lyrics"] = json!("Offline fixture")
                        }
                        "prunaai/p-image-edit-lora" => {
                            params["lora_weights"] = json!("huggingface.co/example/fixture")
                        }
                        _ => {}
                    }
                }
                let req = Request {
                    model: Some(model.id.clone()),
                    connection: Some("test".into()),
                    mode: mode.clone(),
                    prompt,
                    references: req_refs,
                    parameters: params.clone(),
                    request_id: Some("00000000-0000-4000-8000-000000000001".into()),
                    wait: false,
                    output_subdirectory: None,
                    filename_prefix: None,
                };
                let input = Input {
                    model,
                    request: &req,
                    refs: &refs,
                    parameters: &params,
                    connection: &conn,
                };
                if let Err(err) = input.prepare() {
                    failures.push(format!(
                        "{}:{} ({}) [{}] -> {}: {}",
                        p.id, model.id, model.engine, mode, err.code, err.message
                    ));
                }
                checked += 1;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "Dispatch matrix failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(
        checked > 500,
        "expected >500 executable (model, mode) routes, got {checked}"
    );
}

#[test]
fn replicate_per_model_contracts_preserve_roles_and_reject_conflicts() {
    let img_a = make_ref(Kind::Image, "image", PNG_1X1);
    let img_b = make_ref(Kind::Image, "reference", "data:image/png;base64,AAAA");
    let last = make_ref(Kind::Image, "last_frame", "data:image/png;base64,BBBB");
    let conn_raw = json!({"provider": "replicate"});
    let conn = ConfigValue::from_serde(&conn_raw).unwrap();
    let cat = catalog::get().unwrap();

    let run = |id: &str, mode: &str, prompt: Option<&str>, refs: &[Reference]| {
        let m = cat.model("replicate", id).unwrap();
        let req_refs = refs
            .iter()
            .map(|r| crate::services::media_request::Reference {
                kind: r.kind,
                role: r.role.clone(),
                path: None,
                output_id: None,
                url: None,
                data_url: Some(r.url.clone()),
            })
            .collect();
        let req = Request {
            connection: Some("rep".into()),
            model: Some(id.into()),
            mode: mode.into(),
            prompt: prompt.map(str::to_owned),
            references: req_refs,
            parameters: json!({}),
            request_id: Some("00000000-0000-4000-8000-000000000002".into()),
            wait: false,
            output_subdirectory: None,
            filename_prefix: None,
        };
        let params = json!({});
        Input {
            model: m,
            request: &req,
            refs,
            parameters: &params,
            connection: &conn,
        }
        .prepare()
    };

    let tts = run(
        "minimax/speech-2.8-turbo",
        "text-to-audio",
        Some("test"),
        &[],
    )
    .unwrap();
    assert_eq!(tts.data["input"], json!({"text":"test"}));
    let source = std::slice::from_ref(&img_a);
    let nano = run(
        "google/nano-banana-3",
        "image-to-image",
        Some("edit"),
        source,
    )
    .unwrap();
    assert_eq!(
        nano.data["input"],
        json!({"prompt":"edit","image_input":[PNG_1X1]})
    );
    let gpt = run("openai/gpt-image-2", "image-to-image", Some("edit"), source).unwrap();
    assert_eq!(gpt.data["input"]["input_images"], json!([PNG_1X1]));
    let ide = "ideogram-ai/ideogram-4-6-precise-edit";
    let mut guides = vec![img_a.clone(), make_ref(Kind::Image, "mask", PNG_1X1)];
    guides.extend(vec![img_b.clone(); 3]);
    let edit = run(ide, "image-to-image", Some("edit"), &guides).unwrap();
    assert_eq!(
        edit.data["input"]["reference_images"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(edit.data["input"]["mask"], PNG_1X1);
    guides.push(img_b.clone());
    assert!(run(ide, "image-to-image", Some("edit"), &guides).is_err());
    assert!(run("prunaai/p-video-avatar", "image-to-video", None, source).is_err());
    let pe = run(
        "prunaai/p-image-edit",
        "image-to-image",
        Some("edit"),
        &[img_a.clone(), img_b.clone()],
    )
    .unwrap();
    assert_eq!(pe.data["input"]["images"].as_array().unwrap().len(), 2);

    let tr = run(
        "flux-kontext-apps/text-removal",
        "image-to-image",
        None,
        std::slice::from_ref(&img_a),
    )
    .unwrap();
    assert_eq!(tr.data["input"], json!({"input_image":PNG_1X1}));
    assert!(
        run(
            "flux-kontext-apps/text-removal",
            "image-to-image",
            Some("unsupported"),
            source
        )
        .is_err()
    );

    let hy_t = run("tencent/hunyuan-3d-3.6", "text-to-3d", Some("chair"), &[]).unwrap();
    assert_eq!(hy_t.data["input"]["prompt"], "chair");
    assert!(
        run(
            "tencent/hunyuan-3d-3.6",
            "text-to-3d",
            Some("chair"),
            std::slice::from_ref(&img_a)
        )
        .is_err()
    );

    let kl = run(
        "kwaivgi/kling-v4.5-preview",
        "image-to-video",
        Some("pan"),
        &[img_a.clone(), last.clone()],
    )
    .unwrap();
    assert_eq!(kl.data["input"]["start_image"], PNG_1X1);
    assert_eq!(kl.data["input"]["end_image"], last.url);
    assert!(
        run(
            "kwaivgi/kling-v4.5-preview",
            "image-to-video",
            Some("pan"),
            std::slice::from_ref(&last)
        )
        .is_err()
    );
    assert!(run("prunaai/p-image-edit", "image-to-image", Some("edit"), &[]).is_err());
    let ri = run(
        "flux-kontext-apps/restore-image",
        "image-to-image",
        None,
        std::slice::from_ref(&img_a),
    )
    .unwrap();
    assert_eq!(ri.data["input"]["input_image"], PNG_1X1);
    let hy_i = run(
        "tencent/hunyuan-3d-3.6",
        "image-to-3d",
        None,
        std::slice::from_ref(&img_a),
    )
    .unwrap();
    assert_eq!(hy_i.data["input"]["image"], PNG_1X1);
    assert!(run("tencent/hunyuan-3d-3.6", "text-to-3d", None, &[]).is_err());
    if cat.model("replicate", "google/veo-3.1").is_ok() {
        let first = make_ref(Kind::Image, "first_frame", PNG_1X1);
        let ve = run(
            "google/veo-3.1",
            "image-to-video",
            Some("pan"),
            &[first.clone(), last.clone()],
        )
        .unwrap();
        assert_eq!(ve.data["input"]["image"], PNG_1X1);
        assert_eq!(ve.data["input"]["last_frame"], last.url);
        assert!(
            run(
                "google/veo-3.1",
                "image-to-video",
                Some("pan"),
                &[first, last.clone(), img_b.clone()],
            )
            .is_err()
        );
    }
    let six = vec![img_a.clone(); 6];
    assert!(run("prunaai/p-image-edit", "image-to-image", Some("edit"), &six).is_err());
}

#[test]
fn gemini_two_speakers_pass_through_the_catalog_wire_gate() {
    use super::tests_prepare::{prep, req};
    let model = catalog::get()
        .unwrap()
        .group("google")
        .find(|m| m.engine == "gemini-speech")
        .unwrap();
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let pair = json!([{"speaker":"A","voice":"Kore"},{"speaker":"B","voice":"Puck"}]);
    let prepare = |params| {
        let request = req("text-to-audio", Some("A: Hello.\nB: Hi."), params, vec![]);
        prep(model, &request, &[], &conn)
    };
    let op = prepare(json!({"speakers":pair})).unwrap();
    let speech = &op.data["generationConfig"]["speechConfig"];
    assert_eq!(
        speech["multiSpeakerVoiceConfig"]["speakerVoiceConfigs"][1]["speaker"],
        "B"
    );
    assert!(speech.get("voiceConfig").is_none());
    assert!(prepare(json!({"voice":"Kore","speakers":pair})).is_err());
    assert!(prepare(json!({"speakers":[pair[0],pair[1],{"speaker":"C","voice":"Kore"}]})).is_err());
    assert!(prepare(json!({"speakers":[pair[0],pair[0]]})).is_err());
}

#[test]
fn lyria_image_routing_keeps_provider_shapes_and_clip_format_limits() {
    use super::tests_prepare::{input_ref, prep, req};
    let cat = catalog::get().unwrap();
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let run = |provider: &str, id: &str, count: usize, format: &str| {
        let model = cat.model(provider, id).unwrap();
        let refs = (0..count)
            .map(|_| make_ref(Kind::Image, "image", PNG_1X1))
            .collect::<Vec<_>>();
        let req_refs = vec![input_ref(Kind::Image, "image", PNG_1X1); count];
        let request = req(
            "image-to-audio",
            Some("Test"),
            json!({"output_format":format}),
            req_refs,
        );
        prep(model, &request, &refs, &conn)
    };
    let direct = run("google", "lyria-3.5", 10, "wav").unwrap();
    let parts = direct.data["contents"][0]["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 11);
    assert_eq!(parts[1]["inlineData"]["mimeType"], "image/png");
    assert!(run("google", "lyria-3.5", 11, "mp3").is_err());
    assert!(run("google", "lyria-3.5", 0, "mp3").is_err());
    assert!(run("google", "lyria-4", 1, "mp3").is_err());
    assert!(run("google", "lyria-3-clip-preview", 1, "wav").is_err());
    assert!(run("google", "lyria-3-clip-preview", 1, "mp3").is_ok());
    let prediction = run("replicate", "google/lyria-3.5", 2, "mp3").unwrap();
    assert_eq!(
        prediction.data["input"]["images"],
        json!([PNG_1X1, PNG_1X1])
    );
}

#[test]
fn novelai_studio_controls_follow_tool_and_image_contracts() {
    use super::{PromptRule, control_specs, controls, prompt_rule};
    let cat = catalog::get().unwrap();
    for (id, rule, fields) in [
        (
            "augment-image",
            PromptRule::Optional,
            "human_confirmed req_type width height defry",
        ),
        (
            "remove-background",
            PromptRule::Forbidden,
            "human_confirmed model seed effort",
        ),
        (
            "upscale",
            PromptRule::Forbidden,
            "human_confirmed model declared_blur_sigma",
        ),
    ] {
        let model = cat.model("novelai", id).unwrap();
        assert_eq!(prompt_rule(Some(model)), rule);
        assert_eq!(controls(model).join(" "), fields);
    }
    let row = cat
        .group("novelai")
        .find(|m| m.engine == "novel-image")
        .unwrap();
    let specs = control_specs(row);
    for (key, kind) in [
        ("human_confirmed", "boolean"),
        ("characters", "array"),
        ("img2img", "object"),
        ("strength", "number"),
        ("qualityToggle", "boolean"),
    ] {
        assert_eq!(specs[key]["type"], kind);
    }
}

#[test]
fn gemini_38_sends_verbatim_turns_and_rejects_ambiguous_speaker_labels() {
    use super::tests_prepare::{prep, req};
    let cat = catalog::get().unwrap();
    let model = cat.model("google", "gemini-3.8-flash-tts").unwrap();
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let pair = json!([{"speaker":"A","voice":"Kore"},{"speaker":"B","voice":"Puck"}]);
    let run = |text: &str| {
        let r = req(
            "text-to-audio",
            Some(text),
            json!({"speakers":pair,"speech_style":"slow"}),
            vec![],
        );
        prep(model, &r, &[], &conn)
    };
    let op = run("A: Hello!\r\nB: Time: noon.\nA: Thanks.").unwrap();
    let parts = &op.data["contents"][0]["parts"];
    assert_eq!(parts.as_array().unwrap().len(), 3);
    assert_eq!(
        parts[1],
        json!({"text":"Time: noon.","speech_metadata":{"speaker":"B","style":"slow"}})
    );
    for bad in [
        "A: Alone",
        "A: First\nC: Next",
        "A: First\nB: ",
        "First\nB: Next",
    ] {
        assert!(run(bad).is_err());
    }
    let r = req(
        "text-to-audio",
        Some("Hello"),
        json!({"speech_style":"slow"}),
        vec![],
    );
    let single = prep(model, &r, &[], &conn).unwrap();
    assert_eq!(
        single.data["contents"][0]["parts"][0],
        json!({"text":"Hello","speech_metadata":{"style":"slow"}})
    );
}

#[test]
fn wan_single_mode_models_reject_unsupported_direction() {
    let cat = catalog::get().unwrap();
    for (id, supported, unsupported) in [
        ("wan2.5-t2i-preview", "text-to-image", "image-to-image"),
        ("wan2.2-t2i-plus", "text-to-image", "image-to-image"),
        ("wan2.2-t2i-flash", "text-to-image", "image-to-image"),
        ("wan2.1-t2i-plus", "text-to-image", "image-to-image"),
        ("wan2.1-t2i-turbo", "text-to-image", "image-to-image"),
        ("z-image-turbo", "text-to-image", "image-to-image"),
        ("wan2.5-i2i-preview", "image-to-image", "text-to-image"),
        ("wanx2.1-imageedit", "image-to-image", "text-to-image"),
    ] {
        let model = cat.model("qwen", id).unwrap();
        assert_eq!(model.modes, vec![supported.to_owned()], "{id}");
        model.require(supported).unwrap();
        assert!(model.require(unsupported).is_err(), "{id}");
    }
}
