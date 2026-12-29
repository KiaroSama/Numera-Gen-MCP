use super::{Input, Operation, controls, safe_id, valid_field};
use crate::{
    compat::value::Value as CValue,
    compat::value::json as cjson,
    error::Result,
    media::{Kind, fal::Reference},
    router::catalog::Model,
    services::media_request::{Reference as InputRef, Request},
};
use serde_json::{Value, json};

const TINY_PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

pub(super) fn png_data() -> String {
    format!("data:image/png;base64,{TINY_PNG_B64}")
}

pub(super) fn model(
    provider: &str,
    id: &str,
    engine: &str,
    modes: &[&str],
    limits: Value,
) -> Model {
    Model {
        provider: provider.into(),
        id: id.into(),
        name: id.into(),
        modes: modes.iter().map(|s| (*s).into()).collect(),
        engine: engine.into(),
        limits,
        note: None,
    }
}

pub(super) fn req(mode: &str, prompt: Option<&str>, params: Value, refs: Vec<InputRef>) -> Request {
    Request {
        request_id: Some("req-1".into()),
        connection: None,
        model: Some("m".into()),
        mode: mode.into(),
        prompt: prompt.map(str::to_owned),
        parameters: params,
        references: refs,
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

pub(super) fn ref_item(kind: Kind, role: &str, url: &str) -> Reference {
    Reference {
        kind,
        role: role.into(),
        url: url.into(),
    }
}

pub(super) fn input_ref(kind: Kind, role: &str, url: &str) -> InputRef {
    InputRef {
        kind,
        role: role.into(),
        path: None,
        output_id: None,
        url: Some(url.into()),
        data_url: None,
    }
}

pub(super) fn prep(m: &Model, r: &Request, refs: &[Reference], conn: &CValue) -> Result<Operation> {
    Input {
        model: m,
        request: r,
        refs,
        parameters: &r.parameters,
        connection: conn,
    }
    .prepare()
}

#[test]
fn mod_helpers_controls_and_validation_branches() {
    let m = model(
        "openai",
        "gpt-image-2",
        "openai-image",
        &["text-to-image"],
        json!({}),
    );
    let list = controls(&m);
    assert!(list.iter().any(|c| c == "size"));
    assert!(safe_id("abc-123_4.5:6"));
    assert!(!safe_id(""));
    assert!(!safe_id(".."));
    assert!(!safe_id("a/b"));
    assert!(valid_field("output_format", &json!("png")));
    assert!(!valid_field("output_format", &json!("exe")));
    assert!(valid_field("defry", &json!(3)));
    assert!(!valid_field("defry", &json!(9)));
    assert!(valid_field("seed", &json!(42)));
    assert!(valid_field("stability", &json!(0.5)));
    assert!(valid_field("guidance_scale", &json!(7.0)));
    assert!(valid_field("negative_prompt", &json!("blur")));
    assert!(valid_field("custom_key", &json!("ok")));
    assert!(!valid_field("custom_key", &json!({"nested": true})));
}

#[test]
fn image_engines_prepare_text_edit_mask_and_errors() {
    let png = png_data();
    let img_ref = ref_item(Kind::Image, "image", &png);
    let mask_ref = ref_item(Kind::Image, "mask", &png);
    let https_ref = ref_item(Kind::Image, "image", "https://example.com/a.png");
    let https_in = input_ref(Kind::Image, "image", "https://example.com/a.png");
    let conn = cjson!({"projectId":"proj-1","location":"us-central1"});

    let openai = model(
        "openai",
        "gpt-image-2",
        "openai-image",
        &["text-to-image", "image-to-image"],
        json!({"max_references":4,"mask":true}),
    );
    let r = req(
        "text-to-image",
        Some("cat"),
        json!({"size":"1024x1024"}),
        vec![],
    );
    let op = prep(&openai, &r, &[], &conn).unwrap();
    assert_eq!(op.path, "images/generations");
    assert!(!op.identity().is_null());

    let r = req(
        "image-to-image",
        Some("edit"),
        json!({}),
        vec![
            input_ref(Kind::Image, "image", &png),
            input_ref(Kind::Image, "mask", &png),
        ],
    );
    let op = prep(&openai, &r, &[img_ref.clone(), mask_ref.clone()], &conn).unwrap();
    assert_eq!(op.path, "images/edits");
    assert!(op.multipart);

    let r_bad = req(
        "image-to-image",
        Some("edit"),
        json!({}),
        vec![input_ref(Kind::Image, "mask", &png)],
    );
    assert!(prep(&openai, &r_bad, std::slice::from_ref(&mask_ref), &conn).is_err());

    let ideo = model(
        "ideogram",
        "ideogram-4.6",
        "ideogram",
        &["text-to-image"],
        json!({}),
    );
    let r = req(
        "text-to-image",
        Some("poster"),
        json!({"num_images":1}),
        vec![],
    );
    assert_eq!(
        prep(&ideo, &r, &[], &conn).unwrap().path,
        "v2/image/generate/ideogram-4-6"
    );

    for (eng, cnt) in [
        ("meta-image", 1),
        ("grok-image", 1),
        ("grok-image", 2),
        ("surplus-image", 1),
        ("surplus-image", 2),
    ] {
        let m = model(
            "p",
            "m",
            eng,
            &["image-to-image"],
            json!({"max_references":4}),
        );
        let refs: Vec<_> = (0..cnt).map(|_| img_ref.clone()).collect();
        let in_refs: Vec<_> = (0..cnt)
            .map(|_| input_ref(Kind::Image, "image", &png))
            .collect();
        let r = req("image-to-image", Some("edit"), json!({}), in_refs);
        assert!(prep(&m, &r, &refs, &conn).is_ok(), "{eng}/{cnt}");
    }
    let deep = model(
        "deepinfra",
        "m",
        "deep-image",
        &["image-to-image"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-image",
        Some("x"),
        json!({}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert!(prep(&deep, &r, std::slice::from_ref(&img_ref), &conn).is_err());

    let or = model(
        "openrouter",
        "m",
        "openrouter-image",
        &["image-to-image"],
        json!({"max_references":2,"parameters":{"resolution":{"values":["1K"]}}}),
    );
    let r = req(
        "image-to-image",
        Some("x"),
        json!({"resolution":"1K"}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert!(prep(&or, &r, std::slice::from_ref(&img_ref), &conn).is_ok());
    let r_bad = req(
        "image-to-image",
        Some("x"),
        json!({"resolution":"4K"}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert!(prep(&or, &r_bad, std::slice::from_ref(&img_ref), &conn).is_err());

    let ve = model(
        "venice",
        "v",
        "venice-edit",
        &["image-to-image"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-image",
        Some("x"),
        json!({}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert_eq!(
        prep(&ve, &r, std::slice::from_ref(&img_ref), &conn)
            .unwrap()
            .path,
        "image/edit"
    );

    let vu = model(
        "venice",
        "u",
        "venice-upscale",
        &["image-to-image"],
        json!({"max_references":1}),
    );
    let r = req(
        "image-to-image",
        None,
        json!({"scale":2}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert_eq!(
        prep(&vu, &r, std::slice::from_ref(&img_ref), &conn)
            .unwrap()
            .path,
        "image/upscale"
    );

    let gm = model(
        "google",
        "gemini-2.5",
        "gemini-image",
        &["image-to-image"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-image",
        Some("x"),
        json!({"aspect_ratio":"16:9","resolution":"1K"}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert!(
        prep(&gm, &r, std::slice::from_ref(&img_ref), &conn)
            .unwrap()
            .path
            .contains(":generateContent")
    );

    let bfl = model(
        "bfl",
        "flux-3.1-image",
        "bfl-image",
        &["image-to-image"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-image",
        Some("x"),
        json!({"width":512,"height":512}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert_eq!(
        prep(&bfl, &r, std::slice::from_ref(&img_ref), &conn)
            .unwrap()
            .path,
        "flux-3.1-image"
    );

    let px = model(
        "pixai",
        "tsubaki",
        "pixai-image",
        &["text-to-image"],
        json!({}),
    );
    let r = req(
        "text-to-image",
        Some("art"),
        json!({"width":512,"height":512}),
        vec![],
    );
    assert_eq!(prep(&px, &r, &[], &conn).unwrap().path, "image/create");

    let ff = model(
        "adobe",
        "firefly",
        "firefly-image",
        &["image-to-image"],
        json!({"max_references":2}),
    );
    let r = req(
        "image-to-image",
        Some("sun"),
        json!({"resolution":"1MP"}),
        vec![https_in],
    );
    assert_eq!(
        prep(&ff, &r, std::slice::from_ref(&https_ref), &conn)
            .unwrap()
            .path,
        "v4/images/generate-async"
    );

    let cv = model("civitai", "c1", "civitai", &["text-to-image"], json!({}));
    let r = req(
        "text-to-image",
        Some("dog"),
        json!({"width":512,"height":512}),
        vec![],
    );
    assert_eq!(
        prep(&cv, &r, &[], &conn).unwrap().path,
        "consumer/workflows"
    );

    let un = model(
        "uncensored",
        "u1",
        "uncensored-image",
        &["text-to-image"],
        json!({}),
    );
    let r = req(
        "text-to-image",
        Some("bird"),
        json!({"image_width":256,"image_height":256}),
        vec![],
    );
    assert_eq!(
        prep(&un, &r, &[], &conn).unwrap().path,
        "images/generations"
    );

    let r_plain = req("text-to-image", Some("bird"), json!({}), vec![]);
    let hf = model(
        "huggingface",
        "m",
        "hf-image",
        &["text-to-image"],
        json!({}),
    );
    assert_eq!(prep(&hf, &r_plain, &[], &conn).unwrap().path, "m");

    let rp = model(
        "replicate",
        "owner/m",
        "replicate",
        &["text-to-image"],
        json!({"bindings":{"prompt":"prompt"},"required":["prompt"],"parameters":{}}),
    );
    assert_eq!(
        prep(&rp, &r_plain, &[], &conn).unwrap().path,
        "models/owner/m/predictions"
    );
}

#[test]
fn novel_image_and_director_tools_enforce_confirmation_and_roles() {
    let png = png_data();
    let img = ref_item(Kind::Image, "image", &png);
    let mask = ref_item(Kind::Image, "mask", &png);
    let dir = ref_item(Kind::Image, "director", &png);
    let conn = cjson!({});

    let m = model(
        "novelai",
        "nai-diffusion-5-full",
        "novel-image",
        &["text-to-image", "image-to-image"],
        json!({"max_references":4}),
    );
    let r_unconfirmed = req("text-to-image", Some("1girl"), json!({}), vec![]);
    assert!(prep(&m, &r_unconfirmed, &[], &conn).is_err());

    let r = req(
        "text-to-image",
        Some("1girl"),
        json!({
            "human_confirmed": true,
            "characters": [{"description":"red hair","centers":[{"x":0.5,"y":0.5}],"avoid":"hat"}]
        }),
        vec![],
    );
    let op = prep(&m, &r, &[], &conn).unwrap();
    assert_eq!(op.path, "ai/generate-image");
    assert_eq!(op.data["action"], "generate");

    let r_dir = req(
        "image-to-image",
        Some("1girl"),
        json!({"human_confirmed": true, "director_reference_strength_values": [0.8]}),
        vec![input_ref(Kind::Image, "director", &png)],
    );
    let op = prep(&m, &r_dir, std::slice::from_ref(&dir), &conn).unwrap();
    assert_eq!(op.path, "ai/generate-image");
    assert!(op.data["parameters"]["director_reference_images"].is_array());

    let imp = model(
        "novelai",
        "nai-diffusion-5-full-inpainting",
        "novel-image",
        &["image-to-image"],
        json!({"max_references":4,"mask":true}),
    );
    let r_imp = req(
        "image-to-image",
        Some("fix"),
        json!({"human_confirmed":true}),
        vec![
            input_ref(Kind::Image, "image", &png),
            input_ref(Kind::Image, "mask", &png),
        ],
    );
    assert_eq!(
        prep(&imp, &r_imp, &[img.clone(), mask], &conn)
            .unwrap()
            .data["action"],
        "infill"
    );

    let aug = model(
        "novelai",
        "augment-image",
        "novel-tool",
        &["image-to-image"],
        json!({"max_references":1}),
    );
    let r_aug = req(
        "image-to-image",
        Some("clean"),
        json!({"human_confirmed":true,"req_type":"colorize","width":512,"height":512,"defry":2}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert_eq!(
        prep(&aug, &r_aug, std::slice::from_ref(&img), &conn)
            .unwrap()
            .path,
        "ai/augment-image"
    );

    let rm = model(
        "novelai",
        "remove-background",
        "novel-tool",
        &["image-to-image"],
        json!({"max_references":1}),
    );
    let r_rm = req(
        "image-to-image",
        None,
        json!({"human_confirmed":true,"model":"rmbg-1","effort":1}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert_eq!(
        prep(&rm, &r_rm, std::slice::from_ref(&img), &conn)
            .unwrap()
            .path,
        "ai/remove-background"
    );

    let up = model(
        "novelai",
        "upscale",
        "novel-tool",
        &["image-to-image"],
        json!({"max_references":1}),
    );
    let r_bad = req(
        "image-to-image",
        Some("no"),
        json!({"human_confirmed":true,"model":"u1"}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert!(prep(&up, &r_bad, std::slice::from_ref(&img), &conn).is_err());
}

#[test]
fn novel_and_image_error_and_variant_branches() {
    let png = png_data();
    let img = ref_item(Kind::Image, "image", &png);
    let mask = ref_item(Kind::Image, "mask", &png);
    let jpeg = ref_item(Kind::Image, "mask", "data:image/jpeg;base64,AA==");
    let ctrl = ref_item(Kind::Image, "control", &png);
    let dir = ref_item(Kind::Image, "director", &png);
    let conn = cjson!({});

    // NovelAI character validation errors
    let m = model(
        "novelai",
        "nai-diffusion-5-full",
        "novel-image",
        &["text-to-image", "image-to-image"],
        json!({"max_references":4,"mask":true}),
    );
    for bad in [
        json!({"human_confirmed":true,"characters":[]}),
        json!({"human_confirmed":true,"characters":[{"description":"x","centers":[{"x":0.5,"y":0.5}]}],"v4_prompt":{}}),
        json!({"human_confirmed":true,"characters":[{"description":"x","centers":[{"x":2.0,"y":0.5}]}]}),
        json!({"human_confirmed":true,"characters":[{"description":"x","centers":[{"x":0.5,"y":0.5}],"extra":1}]}),
        json!({"human_confirmed":true,"unknown_field":1}),
        json!({"human_confirmed":true,"img2img":{"strength":99.0}}),
        json!({"human_confirmed":true,"upscale":{"bad":1}}),
    ] {
        let r = req("text-to-image", Some("p"), bad, vec![]);
        assert!(prep(&m, &r, &[], &conn).is_err());
    }
    // Duplicate base image & mask on non-inpaint & director length mismatch
    let r2 = req(
        "image-to-image",
        Some("p"),
        json!({"human_confirmed":true}),
        vec![
            input_ref(Kind::Image, "image", &png),
            input_ref(Kind::Image, "image", &png),
        ],
    );
    assert!(prep(&m, &r2, &[img.clone(), img.clone()], &conn).is_err());
    let rm = req(
        "image-to-image",
        Some("p"),
        json!({"human_confirmed":true}),
        vec![
            input_ref(Kind::Image, "image", &png),
            input_ref(Kind::Image, "mask", &png),
        ],
    );
    assert!(prep(&m, &rm, &[img.clone(), mask.clone()], &conn).is_err());
    let rd = req(
        "image-to-image",
        Some("p"),
        json!({"human_confirmed":true,"director_reference_strength_values":[0.1,0.2]}),
        vec![input_ref(Kind::Image, "director", &png)],
    );
    assert!(prep(&m, &rd, std::slice::from_ref(&dir), &conn).is_err());
    let rc = req(
        "image-to-image",
        Some("p"),
        json!({"human_confirmed":true}),
        vec![input_ref(Kind::Image, "control", &png)],
    );
    assert!(prep(&m, &rc, std::slice::from_ref(&ctrl), &conn).is_ok());

    // Novel tool errors
    let aug = model(
        "novelai",
        "augment-image",
        "novel-tool",
        &["image-to-image"],
        json!({"max_references":1}),
    );
    let r_bad_type = req(
        "image-to-image",
        None,
        json!({"human_confirmed":true,"req_type":"nope","width":512,"height":512}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert!(prep(&aug, &r_bad_type, std::slice::from_ref(&img), &conn).is_err());
    let r_no_dim = req(
        "image-to-image",
        None,
        json!({"human_confirmed":true,"req_type":"lineart"}),
        vec![input_ref(Kind::Image, "image", &png)],
    );
    assert!(prep(&aug, &r_no_dim, std::slice::from_ref(&img), &conn).is_err());

    // Image variants & mask errors
    let oi = model(
        "openai",
        "gpt-image-2",
        "openai-image",
        &["image-to-image"],
        json!({"max_references":2,"mask":true}),
    );
    let r_jmask = req(
        "image-to-image",
        Some("x"),
        json!({}),
        vec![
            input_ref(Kind::Image, "image", &png),
            input_ref(Kind::Image, "mask", "data:image/jpeg;base64,AA=="),
        ],
    );
    assert!(prep(&oi, &r_jmask, &[img.clone(), jpeg], &conn).is_err());
    let vi = model("venice", "v", "venice-image", &["text-to-image"], json!({}));
    assert_eq!(
        prep(
            &vi,
            &req(
                "text-to-image",
                Some("sky"),
                json!({"width":512,"height":512}),
                vec![]
            ),
            &[],
            &conn
        )
        .unwrap()
        .path,
        "image/generate"
    );
    let ve = model(
        "venice",
        "v",
        "venice-edit",
        &["image-to-image"],
        json!({"max_references":3,"combineImages":true}),
    );
    let r_me = req(
        "image-to-image",
        Some("sky"),
        json!({}),
        vec![
            input_ref(Kind::Image, "image", &png),
            input_ref(Kind::Image, "image", &png),
        ],
    );
    assert_eq!(
        prep(&ve, &r_me, &[img.clone(), img], &conn).unwrap().path,
        "image/multi-edit"
    );
    let bfl = model(
        "bfl",
        "flux-pro",
        "bfl-image",
        &["text-to-image"],
        json!({}),
    );
    assert_eq!(
        prep(
            &bfl,
            &req(
                "text-to-image",
                Some("sky"),
                json!({"width":512,"height":512}),
                vec![]
            ),
            &[],
            &conn
        )
        .unwrap()
        .path,
        "flux-pro"
    );
    let gm = model("google", "g", "gemini-image", &["text-to-image"], json!({}));
    assert!(
        prep(
            &gm,
            &req(
                "text-to-image",
                Some("sky"),
                json!({"aspect_ratio":"1:1"}),
                vec![]
            ),
            &[],
            &conn
        )
        .unwrap()
        .path
        .contains(":generateContent")
    );
    let or = model(
        "openrouter",
        "o",
        "openrouter-image",
        &["text-to-image"],
        json!({}),
    );
    assert_eq!(
        prep(
            &or,
            &req("text-to-image", Some("sky"), json!({}), vec![]),
            &[],
            &conn
        )
        .unwrap()
        .path,
        "images"
    );
}

#[test]
fn relay_fast_and_civitai_red_ecosystems_prepare_correctly() {
    let conn = cjson!({});
    let ri = model(
        "relay-fast",
        "gpt-image-2.5",
        "relay-image",
        &["text-to-image"],
        json!({}),
    );
    let op_i = prep(
        &ri,
        &req("text-to-image", Some("lighthouse"), json!({}), vec![]),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(op_i.path, "images/generations");
    assert_eq!(op_i.data["model"], "gpt-image-2.5");

    let rv = model(
        "relay-fast",
        "kling-3.0",
        "relay-video",
        &["text-to-video"],
        json!({}),
    );
    let op_v = prep(
        &rv,
        &req("text-to-video", Some("waves"), json!({}), vec![]),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(op_v.path, "videos");
    assert_eq!(op_v.data["model"], "kling-3.0");

    let rs = model(
        "relay-fast",
        "grok-voice",
        "relay-speech",
        &["text-to-audio"],
        json!({}),
    );
    let op_s = prep(
        &rs,
        &req("text-to-audio", Some("hello"), json!({}), vec![]),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(op_s.path, "audio/speech");
    assert_eq!(op_s.data["model"], "grok-voice");

    for (id, engine, eco) in [
        ("flux1/dev", "flux1", "dev"),
        ("sdxl/base", "sdxl", "base"),
        ("pony/v6", "sdxl", "pony"),
        ("illustrious/v1", "sdxl", "illustrious"),
        ("flux2/klein", "flux2", "klein"),
    ] {
        let cv = model("civitai-red", id, "civitai", &["text-to-image"], json!({}));
        let op = prep(
            &cv,
            &req("text-to-image", Some("portrait"), json!({}), vec![]),
            &[],
            &conn,
        )
        .unwrap();
        assert_eq!(op.path, "consumer/workflows");
        assert_eq!(op.data["steps"][0]["input"]["engine"], engine);
        assert_eq!(op.data["steps"][0]["input"]["model"], eco);
    }
}
