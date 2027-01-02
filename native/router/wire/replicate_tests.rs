//! Unit tests for per-model Replicate prediction request builders.
use super::*;
use crate::{media::fal, router::catalog::Model, services::media_request::Request};

fn mk(id: &str, mode: &str) -> Model {
    Model {
        provider: "replicate".into(),
        id: id.into(),
        name: id.into(),
        modes: vec![mode.into()],
        engine: "replicate".into(),
        limits: json!({}),
        note: None,
    }
}

fn req(id: &str, mode: &str, prompt: Option<&str>) -> Request {
    Request {
        request_id: None,
        connection: None,
        model: Some(id.into()),
        mode: mode.into(),
        prompt: prompt.map(str::to_owned),
        parameters: json!({}),
        references: vec![],
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

fn r(kind: Kind, role: &str, url: &str) -> fal::Reference {
    fal::Reference {
        kind,
        role: role.into(),
        url: url.into(),
    }
}

#[test]
fn p_image_text_models_accept_optional_lora_weights() {
    let catalog = crate::router::catalog::get().unwrap();
    let conn = crate::compat::value::Value::from_serde(&json!({})).unwrap();
    let weights = "huggingface.co/example/fixture";
    for id in ["prunaai/p-image", "prunaai/p-image-lora"] {
        let model = catalog.model("replicate", id).unwrap();
        let request = req(id, "text-to-image", Some("A blue square"));
        assert!(crate::router::wire::controls(model).contains(&"lora_weights".into()));
        assert_eq!(
            crate::router::wire::control_specs(model)["lora_weights"],
            json!({"type":"string"})
        );
        let prepare = |parameters: &Value| {
            Input {
                model,
                request: &request,
                parameters,
                refs: &[],
                connection: &conn,
            }
            .prepare()
        };
        let default = prepare(&json!({})).unwrap();
        assert_eq!(default.data(), &json!({"input":{"prompt":"A blue square"}}));
        assert_eq!(default.path, format!("models/{id}/predictions"));
        let selected = prepare(&json!({"lora_weights":weights,"lora_scale":0.75})).unwrap();
        assert_eq!(
            selected.data(),
            &json!({"input":{"prompt":"A blue square","lora_weights":weights,"lora_scale":0.75}})
        );
        for invalid in [json!(""), json!(" "), json!(42), json!(null), json!([])] {
            assert!(prepare(&json!({"lora_weights":invalid})).is_err());
        }
        assert!(prepare(&json!({"hf_api_token":"fixture"})).is_err());
        assert!(prepare(&json!({"disable_safety_checker":true})).is_err());
    }
    let edit = catalog
        .model("replicate", "prunaai/p-image-edit-lora")
        .unwrap();
    let mut request = req(&edit.id, "image-to-image", Some("A blue square"));
    let source = r(
        Kind::Image,
        "image",
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
    );
    request
        .references
        .push(crate::services::media_request::Reference {
            kind: Kind::Image,
            role: "image".into(),
            output_id: None,
            path: None,
            url: None,
            data_url: Some(source.url.clone()),
        });
    let prepare = |parameters: &Value| {
        Input {
            model: edit,
            request: &request,
            parameters,
            refs: std::slice::from_ref(&source),
            connection: &conn,
        }
        .prepare()
    };
    assert!(prepare(&json!({})).is_err());
    let selected = prepare(&json!({"lora_weights":weights})).unwrap();
    assert_eq!(selected.data()["input"]["lora_weights"], weights);
    assert_eq!(selected.data()["input"]["images"], json!([source.url]));
}

#[test]
fn replicate_v29_model_contracts() {
    let p_empty = json!({});
    let conn = crate::compat::value::Value::from_serde(&json!({})).unwrap();
    let img = r(Kind::Image, "image", "data:image/png;base64,AA==");
    let mask = r(Kind::Image, "mask", "data:image/png;base64,BB==");
    let vid = r(Kind::Video, "video", "data:video/mp4;base64,CC==");
    let end = r(Kind::Image, "end", "data:image/png;base64,DD==");

    // flux-kontext-pro uses input_image
    let m = mk("black-forest-labs/flux-kontext-pro", "image-to-image");
    let rq = req(&m.id, "image-to-image", Some("restyle"));
    let op = prepare_image(&Input {
        model: &m,
        request: &rq,
        parameters: &p_empty,
        refs: std::slice::from_ref(&img),
        connection: &conn,
    })
    .unwrap();
    assert_eq!(op.data()["input"]["input_image"], img.url);

    // ideogram precise edit requires base image + optional mask
    let m = mk("ideogram-ai/ideogram-4-5-precise-edit", "image-to-image");
    let rq = req(&m.id, "image-to-image", Some("fix sky"));
    let op = prepare_image(&Input {
        model: &m,
        request: &rq,
        parameters: &p_empty,
        refs: &[img.clone(), mask.clone()],
        connection: &conn,
    })
    .unwrap();
    assert_eq!(op.data()["input"]["image"], img.url);
    assert_eq!(op.data()["input"]["mask"], mask.url);
    assert!(
        prepare_image(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs: std::slice::from_ref(&mask),
            connection: &conn,
        })
        .is_err()
    );

    // restore-image allows empty prompt
    let m = mk("flux-kontext-apps/restore-image", "image-to-image");
    let rq = req(&m.id, "image-to-image", None);
    assert!(
        prepare_image(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs: std::slice::from_ref(&img),
            connection: &conn,
        })
        .is_ok()
    );

    // hunyuan-3d-3.6 prompt XOR image
    let m = mk("tencent/hunyuan-3d-3.6", "text-to-3d");
    let rq_both = req(&m.id, "text-to-3d", Some("chair"));
    assert!(
        prepare_media(&Input {
            model: &m,
            request: &rq_both,
            parameters: &p_empty,
            refs: std::slice::from_ref(&img),
            connection: &conn,
        })
        .is_err()
    );
    assert!(
        prepare_media(&Input {
            model: &m,
            request: &rq_both,
            parameters: &p_empty,
            refs: &[],
            connection: &conn,
        })
        .is_ok()
    );

    // kling-v3-motion-control requires 1 image + 1 video
    let m = mk("kwaivgi/kling-v3-motion-control", "video-to-video");
    let rq = req(&m.id, "video-to-video", None);
    assert!(
        prepare_media(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs: &[img.clone(), vid.clone()],
            connection: &conn,
        })
        .is_ok()
    );
    assert!(
        prepare_media(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs: std::slice::from_ref(&img),
            connection: &conn,
        })
        .is_err()
    );

    // kling-v4.5-preview rejects end_image without start_image
    let m = mk("kwaivgi/kling-v4.5-preview", "image-to-video");
    let rq = req(&m.id, "image-to-video", Some("pan"));
    assert!(
        prepare_media(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs: std::slice::from_ref(&end),
            connection: &conn,
        })
        .is_err()
    );

    // veo-3.1-fast rejects reference images; veo-3.1 rejects refs + last_frame
    let mf = mk("google/veo-3.1-fast", "text-to-video");
    let rqf = req(&mf.id, "text-to-video", Some("wave"));
    let rref = r(Kind::Image, "reference", "data:image/png;base64,EE==");
    assert!(
        prepare_media(&Input {
            model: &mf,
            request: &rqf,
            parameters: &p_empty,
            refs: std::slice::from_ref(&rref),
            connection: &conn,
        })
        .is_err()
    );
    let mv = mk("google/veo-3.1", "image-to-video");
    let rqv = req(&mv.id, "image-to-video", Some("wave"));
    let p8 = json!({"duration": 8});
    assert!(
        prepare_media(&Input {
            model: &mv,
            request: &rqv,
            parameters: &p8,
            refs: &[rref, end],
            connection: &conn,
        })
        .is_err()
    );
}

#[test]
fn replicate_image_and_media_error_and_fallback_branches() {
    let conn = crate::compat::value::Value::from_serde(&json!({})).unwrap();
    let p_empty = json!({});
    let img = r(Kind::Image, "image", "data:image/png;base64,AA==");
    let img2 = r(Kind::Image, "image", "data:image/png;base64,AB==");
    let mask = r(Kind::Image, "mask", "data:image/png;base64,BB==");
    let vid = r(Kind::Video, "video", "data:video/mp4;base64,CC==");
    let aud = r(Kind::Audio, "audio", "data:audio/wav;base64,DD==");
    let m3d = r(Kind::Model3d, "model", "https://example.invalid/a.glb");
    let end = r(Kind::Image, "last_frame", "data:image/png;base64,EE==");
    let first = r(Kind::Image, "first_frame", "data:image/png;base64,FF==");
    let rref = r(Kind::Image, "reference", "data:image/png;base64,GG==");

    let call_img = |id: &str, prompt: Option<&str>, refs: &[fal::Reference]| {
        let m = mk(id, "image-to-image");
        let rq = req(id, "image-to-image", prompt);
        prepare_image(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs,
            connection: &conn,
        })
    };
    let call_med =
        |id: &str, mode: &str, prompt: Option<&str>, params: &Value, refs: &[fal::Reference]| {
            let m = mk(id, mode);
            let rq = req(id, mode, prompt);
            prepare_media(&Input {
                model: &m,
                request: &rq,
                parameters: params,
                refs,
                connection: &conn,
            })
        };

    // prunaai/p-image-edit bounds
    assert!(call_img("prunaai/p-image-edit", Some("e"), &[]).is_err());
    assert!(
        call_img(
            "prunaai/p-image-edit-lora",
            Some("e"),
            std::slice::from_ref(&img)
        )
        .is_ok()
    );

    // flux-kontext-pro/max non-image / missing
    assert!(call_img("black-forest-labs/flux-kontext-max", Some("e"), &[]).is_err());
    assert!(
        call_img(
            "black-forest-labs/flux-kontext-pro",
            Some("e"),
            std::slice::from_ref(&vid)
        )
        .is_err()
    );

    // ideogram precise edit extra/duplicate/non-image
    let ide = "ideogram-ai/ideogram-4-5-precise-edit";
    assert!(call_img(ide, Some("e"), std::slice::from_ref(&vid)).is_err());
    assert!(call_img(ide, Some("e"), &[img.clone(), mask.clone(), mask.clone()]).is_err());
    assert!(call_img(ide, Some("e"), &[img.clone(), img2.clone()]).is_err());
    assert!(call_img(ide, Some("e"), std::slice::from_ref(&img)).is_ok());

    // restore-image with prompt & missing image
    assert!(
        call_img(
            "flux-kontext-apps/restore-image",
            Some("clean"),
            std::slice::from_ref(&img)
        )
        .is_err()
    );
    assert!(call_img("flux-kontext-apps/restore-image", None, &[]).is_err());

    // hunyuan-3d-3.6 validation branches
    let hy = "tencent/hunyuan-3d-3.6";
    assert!(call_med(hy, "text-to-3d", None, &p_empty, &[]).is_err());
    assert!(
        call_med(
            hy,
            "image-to-3d",
            None,
            &json!({"face_count": 1000}),
            std::slice::from_ref(&img)
        )
        .is_err()
    );
    assert!(
        call_med(
            hy,
            "text-to-3d",
            Some("c"),
            &json!({"face_count": 2_000_000}),
            &[]
        )
        .is_err()
    );
    assert!(
        call_med(
            hy,
            "text-to-3d",
            Some("c"),
            &json!({"face_count": 50_000, "generate_type": "Normal"}),
            &[]
        )
        .is_ok()
    );
    assert!(
        call_med(
            hy,
            "text-to-3d",
            Some("c"),
            &json!({"generate_type": "BadType"}),
            &[]
        )
        .is_err()
    );
    assert!(
        call_med(
            hy,
            "image-to-3d",
            None,
            &p_empty,
            &[img.clone(), img2.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            hy,
            "image-to-3d",
            None,
            &p_empty,
            std::slice::from_ref(&vid)
        )
        .is_err()
    );

    // kling-v3-motion-control error branches
    let mc = "kwaivgi/kling-v3-motion-control";
    assert!(
        call_med(
            mc,
            "video-to-video",
            Some("dance"),
            &p_empty,
            &[img.clone(), vid.clone()]
        )
        .is_ok()
    );
    assert!(
        call_med(
            mc,
            "video-to-video",
            None,
            &p_empty,
            std::slice::from_ref(&vid)
        )
        .is_err()
    );
    assert!(
        call_med(
            mc,
            "video-to-video",
            None,
            &p_empty,
            &[img.clone(), img2.clone(), vid.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            mc,
            "video-to-video",
            None,
            &p_empty,
            &[img.clone(), vid.clone(), vid.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            mc,
            "video-to-video",
            None,
            &p_empty,
            std::slice::from_ref(&aud)
        )
        .is_err()
    );

    // kling-v4.5-preview branches
    let kv = "kwaivgi/kling-v4.5-preview";
    assert!(call_med(kv, "text-to-video", Some("walk"), &p_empty, &[]).is_ok());
    assert!(
        call_med(
            kv,
            "image-to-video",
            Some("walk"),
            &p_empty,
            std::slice::from_ref(&first)
        )
        .is_ok()
    );
    assert!(
        call_med(
            kv,
            "image-to-video",
            Some("walk"),
            &p_empty,
            &[first.clone(), end.clone()]
        )
        .is_ok()
    );
    assert!(
        call_med(
            kv,
            "image-to-video",
            Some("walk"),
            &p_empty,
            &[img.clone(), img2.clone(), first.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            kv,
            "image-to-video",
            Some("walk"),
            &p_empty,
            std::slice::from_ref(&vid)
        )
        .is_err()
    );

    // veo-3.1-fast & veo-3.1 branches
    let vf = "google/veo-3.1-fast";
    assert!(call_med(vf, "text-to-video", Some("sky"), &p_empty, &[]).is_ok());
    assert!(
        call_med(
            vf,
            "image-to-video",
            Some("sky"),
            &p_empty,
            &[first.clone(), end.clone()]
        )
        .is_ok()
    );
    assert!(
        call_med(
            vf,
            "image-to-video",
            Some("sky"),
            &p_empty,
            std::slice::from_ref(&end)
        )
        .is_err()
    );
    assert!(
        call_med(
            vf,
            "image-to-video",
            Some("sky"),
            &p_empty,
            &[img.clone(), img2.clone(), first.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            vf,
            "image-to-video",
            Some("sky"),
            &p_empty,
            std::slice::from_ref(&vid)
        )
        .is_err()
    );

    let v3 = "google/veo-3.1";
    assert!(
        call_med(
            v3,
            "image-to-video",
            Some("sky"),
            &json!({"duration": 8}),
            std::slice::from_ref(&rref)
        )
        .is_ok()
    );
    assert!(
        call_med(
            v3,
            "image-to-video",
            Some("sky"),
            &json!({"duration": 6}),
            std::slice::from_ref(&rref)
        )
        .is_err()
    );
    assert!(
        call_med(
            v3,
            "image-to-video",
            Some("sky"),
            &json!({"duration": 8}),
            &[rref.clone(), rref.clone(), rref.clone(), rref.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            v3,
            "image-to-video",
            Some("sky"),
            &p_empty,
            std::slice::from_ref(&end)
        )
        .is_err()
    );
    assert!(
        call_med(
            v3,
            "image-to-video",
            Some("sky"),
            &p_empty,
            std::slice::from_ref(&vid)
        )
        .is_err()
    );

    // lyria-4 branches
    assert!(
        call_med(
            "google/lyria-4",
            "text-to-audio",
            Some("jazz"),
            &p_empty,
            &[]
        )
        .is_ok()
    );
    assert!(
        call_med(
            "google/lyria-4",
            "audio-to-audio",
            Some("jazz"),
            &p_empty,
            std::slice::from_ref(&aud)
        )
        .is_ok()
    );
    assert!(
        call_med(
            "google/lyria-4",
            "audio-to-audio",
            Some("jazz"),
            &p_empty,
            &[aud.clone(), aud.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            "google/lyria-4",
            "audio-to-audio",
            Some("jazz"),
            &p_empty,
            std::slice::from_ref(&img)
        )
        .is_err()
    );

    // generic fallback branches
    assert!(
        call_med(
            "vendor/generic-3d",
            "image-to-3d",
            None,
            &p_empty,
            std::slice::from_ref(&img)
        )
        .is_ok()
    );
    assert!(
        call_med(
            "vendor/generic-vid",
            "image-to-video",
            Some("go"),
            &p_empty,
            &[img.clone(), img2.clone()]
        )
        .is_ok()
    );
    assert!(
        call_med(
            "vendor/generic-vid",
            "video-to-video",
            Some("go"),
            &p_empty,
            &[img.clone(), vid.clone()]
        )
        .is_err()
    );
    assert!(
        call_med(
            "vendor/generic-vid",
            "video-to-video",
            Some("go"),
            &p_empty,
            std::slice::from_ref(&vid)
        )
        .is_ok()
    );
    assert!(
        call_med(
            "vendor/generic-aud",
            "audio-to-audio",
            Some("go"),
            &p_empty,
            std::slice::from_ref(&aud)
        )
        .is_ok()
    );
    assert!(
        call_med(
            "vendor/generic-3d",
            "3d-to-3d",
            Some("go"),
            &p_empty,
            &[m3d]
        )
        .is_err()
    );
}
