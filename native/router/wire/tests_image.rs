use super::{
    Operation,
    tests_prepare::{input_ref, model, png_data, prep, ref_item, req},
};
use crate::{
    compat::value::Value as CValue, compat::value::json as cjson, error::Result, media::Kind,
    media::fal::Reference, router::catalog::Model,
};
use serde_json::{Value, json};

fn call(
    m: &Model,
    mode: &str,
    prompt: Option<&str>,
    params: Value,
    refs: &[Reference],
    conn: &CValue,
) -> Result<Operation> {
    let input_refs = refs
        .iter()
        .map(|r| input_ref(r.kind, &r.role, "https://example.com/a.png"))
        .collect();
    prep(m, &req(mode, prompt, params, input_refs), refs, conn)
}

#[test]
fn registered_meta_muse_image_one_prepares_ordered_edits() {
    let catalog = crate::router::catalog::get().unwrap();
    let m = catalog.model("meta", "muse-image-1.0").unwrap();
    assert_eq!(m.availability(), "api");
    assert_eq!(m.limits["max_references"], 10);
    assert_eq!(m.outputs(), vec!["image"]);
    assert_eq!(m.modes, vec!["text-to-image", "image-to-image"]);
    let conn = cjson!({});
    let png = png_data();
    let other = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let refs = (0..10)
        .map(|i| {
            ref_item(
                Kind::Image,
                if i == 0 { "base" } else { "reference" },
                if i % 2 == 0 { png.as_str() } else { other },
            )
        })
        .collect::<Vec<_>>();
    let generation = call(m, "text-to-image", Some("p"), json!({}), &[], &conn).unwrap();
    assert_eq!(generation.path, "images/generations");
    assert_eq!(generation.data(), &json!({"model":"muse-image-1.0","prompt":"p"}));
    assert!(call(m, "text-to-image", Some("p"), json!({}), &refs[..1], &conn).is_err());

    for count in [1, 10] {
        let edit = call(
            m,
            "image-to-image",
            Some("p"),
            json!({"n":1}),
            &refs[..count],
            &conn,
        )
        .unwrap();
        assert_eq!(edit.path, "images/edits");
        assert!(!edit.multipart);
        assert!(edit.files.is_empty());
        let expected = refs[..count]
            .iter()
            .map(|r| json!({"image_url":r.url}))
            .collect::<Vec<_>>();
        assert_eq!(
            edit.data(),
            &json!({"model":"muse-image-1.0","prompt":"p","n":1,"images":expected})
        );
    }

    assert!(call(m, "image-to-image", Some("p"), json!({}), &[], &conn).is_err());
    let mut too_many = refs.clone();
    too_many.push(refs[0].clone());
    assert!(call(m, "image-to-image", Some("p"), json!({}), &too_many, &conn).is_err());
    for bad in [
        ref_item(Kind::Image, "mask", &png),
        ref_item(Kind::Image, "last_frame", &png),
        ref_item(Kind::Video, "reference", "https://example.invalid/clip.mp4"),
    ] {
        assert!(
            call(
                m,
                "image-to-image",
                Some("p"),
                json!({}),
                &[refs[0].clone(), bad],
                &conn
            )
            .is_err()
        );
    }
    assert!(call(m, "image-to-image", None, json!({}), &refs[..1], &conn).is_err());

    // The same registered row must decode the original synchronous image bytes.
    let b64 = png.split_once(";base64,").unwrap().1;
    let response = crate::http::api::ApiResponse {
        status: 200,
        bytes: serde_json::to_vec(&json!({"data":[{"b64_json":b64}]})).unwrap(),
        mime: "application/json".into(),
        request_id: None,
    };
    match super::replies::parse(m, "https://api.meta.ai/v1", response, 1_000_000).unwrap() {
        super::Outcome::Complete(images) => {
            assert_eq!(images.len(), 1);
            assert_eq!(images[0].kind, Kind::Image);
            assert_eq!(images[0].url, png);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn image_engines_cover_every_edit_mask_and_provider_clause() {
    let png = png_data();
    let img = ref_item(Kind::Image, "image", &png);
    let img2 = ref_item(Kind::Image, "reference", &png);
    let mask = ref_item(Kind::Image, "mask", &png);
    let jpg_mask = ref_item(Kind::Image, "mask", "data:image/jpeg;base64,AA==");
    let conn = cjson!({"projectId":"proj-1","location":"us-central1"});

    // ideogram 4.0 rejects edits; 4.5 allows edits & mask errors; 4.6 enforces quality enum & mask bounds
    let ideo4 = model(
        "ideogram",
        "ideogram-4.0",
        "ideogram",
        &["text-to-image", "image-to-image"],
        json!({}),
    );
    assert!(
        call(
            &ideo4,
            "image-to-image",
            Some("p"),
            json!({}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );
    let ideo = model(
        "ideogram",
        "ideogram-4.5",
        "ideogram",
        &["text-to-image", "image-to-image"],
        json!({"max_references":3,"mask":true}),
    );
    assert!(
        call(
            &ideo,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), mask.clone()],
            &conn
        )
        .is_ok()
    );
    assert!(
        call(
            &ideo,
            "image-to-image",
            Some("p"),
            json!({}),
            std::slice::from_ref(&mask),
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ideo,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), mask.clone(), mask.clone()],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ideo,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), jpg_mask],
            &conn
        )
        .is_err()
    );

    // openai edit with mask
    let oa = model(
        "openai",
        "gpt-image-1",
        "openai-image",
        &["image-to-image"],
        json!({"max_references":3,"mask":true}),
    );
    assert!(
        call(
            &oa,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), mask.clone()],
            &conn
        )
        .is_ok()
    );

    // grok-image 1 vs 2 refs, surplus-image 1 vs 2 refs, meta-image, deep-image edit err
    for eng in ["grok-image", "surplus-image", "meta-image"] {
        let m = model(
            "p",
            "m",
            eng,
            &["image-to-image"],
            json!({"max_references":3}),
        );
        assert!(
            call(
                &m,
                "image-to-image",
                Some("p"),
                json!({}),
                std::slice::from_ref(&img),
                &conn
            )
            .is_ok()
        );
        assert!(
            call(
                &m,
                "image-to-image",
                Some("p"),
                json!({}),
                &[img.clone(), img2.clone()],
                &conn
            )
            .is_ok()
        );
    }
    let deep = model(
        "deepinfra",
        "d",
        "deep-image",
        &["image-to-image"],
        json!({"max_references":1}),
    );
    assert!(
        call(
            &deep,
            "image-to-image",
            Some("p"),
            json!({}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );
    let deep_t2i = model(
        "deepinfra",
        "black-forest-labs/FLUX-1-schnell",
        "deep-image",
        &["text-to-image"],
        json!({}),
    );
    assert_eq!(
        call(&deep_t2i, "text-to-image", Some("p"), json!({}), &[], &conn)
            .unwrap()
            .path,
        "openai/images/generations"
    );
    let fw = model(
        "fireworks",
        "accounts/fireworks/models/flux-1-schnell-fp8",
        "openai-image",
        &["text-to-image"],
        json!({"max_n":1}),
    );
    assert!(call(&fw, "text-to-image", Some("p"), json!({"n":2}), &[], &conn).is_err());
    let ideo46 = model(
        "ideogram",
        "ideogram-4.6",
        "ideogram",
        &["text-to-image", "image-to-image"],
        json!({"max_references":5,"mask":true}),
    );
    assert!(
        call(
            &ideo46,
            "text-to-image",
            Some("p"),
            json!({"quality":"hd"}),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ideo46,
            "text-to-image",
            Some("p"),
            json!({"quality":"very_low"}),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        call(
            &ideo46,
            "image-to-image",
            Some("p"),
            json!({"size":"1024x1024"}),
            &[img.clone(), mask.clone()],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ideo46,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), mask.clone()],
            &conn
        )
        .is_ok()
    );
    let six_imgs = vec![img.clone(); 6];
    assert!(
        call(
            &ideo46,
            "image-to-image",
            Some("p"),
            json!({}),
            &six_imgs,
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ideo46,
            "image-to-image",
            Some("p"),
            json!({}),
            std::slice::from_ref(&mask),
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ideo46,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), mask.clone(), mask.clone()],
            &conn
        )
        .is_err()
    );

    // openrouter-image unadvertised option error
    let or = model(
        "openrouter",
        "or-img",
        "openrouter-image",
        &["text-to-image", "image-to-image"],
        json!({"parameters":{"size":{}}}),
    );
    assert!(
        call(
            &or,
            "text-to-image",
            Some("p"),
            json!({"quality":"high"}),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &or,
            "image-to-image",
            Some("p"),
            json!({"size":"1024x1024"}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_ok()
    );

    // gemini-image on vertex vs google
    let gem_v = model(
        "vertex",
        "imagen",
        "gemini-image",
        &["text-to-image", "image-to-image"],
        json!({"max_references":2}),
    );
    assert!(
        call(
            &gem_v,
            "image-to-image",
            Some("p"),
            json!({"aspect_ratio":"1:1"}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_ok()
    );
    assert!(
        call(
            &gem_v,
            "text-to-image",
            Some("p"),
            json!({}),
            &[],
            &cjson!({})
        )
        .is_err()
    );
    let gem_g = model(
        "google",
        "gemini-2.5",
        "gemini-image",
        &["text-to-image"],
        json!({}),
    );
    assert!(call(&gem_g, "text-to-image", Some("p"), json!({}), &[], &conn).is_ok());

    // bfl flux-2-pro multi-ref & bfl edit mask before image / valid mask
    let bfl_pro = model(
        "bfl",
        "flux-2-pro",
        "bfl-image",
        &["image-to-image"],
        json!({"max_references":3}),
    );
    assert!(
        call(
            &bfl_pro,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), img2.clone()],
            &conn
        )
        .is_ok()
    );
    let bfl_fill = model(
        "bfl",
        "flux-pro-1.0-fill",
        "bfl-image",
        &["image-to-image"],
        json!({"max_references":3,"mask":true}),
    );
    assert!(
        call(
            &bfl_fill,
            "image-to-image",
            Some("p"),
            json!({}),
            std::slice::from_ref(&mask),
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &bfl_fill,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), mask],
            &conn
        )
        .is_ok()
    );

    // venice-edit 1 vs 2 refs (disallowed & allowed), venice-upscale
    let ve_no = model(
        "venice",
        "v",
        "venice-edit",
        &["image-to-image"],
        json!({"max_references":2}),
    );
    assert!(
        call(
            &ve_no,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), img2.clone()],
            &conn
        )
        .is_err()
    );
    let ve_yes = model(
        "venice",
        "v",
        "venice-edit",
        &["image-to-image"],
        json!({"max_references":2,"combineImages":true}),
    );
    assert!(
        call(
            &ve_yes,
            "image-to-image",
            Some("p"),
            json!({}),
            &[img.clone(), img2],
            &conn
        )
        .is_ok()
    );
    let vu = model(
        "venice",
        "u",
        "venice-upscale",
        &["image-to-image"],
        json!({"max_references":1}),
    );
    assert!(
        call(
            &vu,
            "image-to-image",
            Some("no prompt"),
            json!({"scale":2}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &vu,
            "image-to-image",
            None,
            json!({"scale":3}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &vu,
            "image-to-image",
            None,
            json!({"scale":2}),
            &[img],
            &conn
        )
        .is_ok()
    );
}
