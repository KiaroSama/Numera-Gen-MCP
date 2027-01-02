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
fn recraft_legacy_generation_uses_model_specific_raster_contract() {
    let catalog = crate::router::catalog::get().unwrap();
    let conn = cjson!({"baseUrl":"https://external.api.recraft.ai/v1"});
    for (id, size, prompt_limit) in [
        ("recraftv3", "1024x1536", 1000),
        ("recraftv4", "1536x768", 10000),
    ] {
        let row = catalog.model("recraft", id).unwrap();
        assert_eq!(super::max_output_count(Some(row)), 6);
        assert_eq!(row.limits["max_prompt"], json!(prompt_limit));
        assert_eq!(row.limits["sizes"].as_array().unwrap().len(), 28);
        let controls = super::controls(row);
        assert_eq!(controls.iter().filter(|key| *key == "seed").count(), 1);
        assert!(!controls.iter().any(|key| key == "quality"));
        let op = call(
            row,
            "text-to-image",
            Some("A circle"),
            json!({"size":size,"n":6,"seed":27,"output_format":"png"}),
            &[],
            &conn,
        )
        .unwrap();
        assert_eq!(op.path, "images/generations");
        assert!(!op.multipart);
        assert_eq!(
            op.data,
            json!({"model":id,"prompt":"A circle","size":size,"n":6,"random_seed":27,"image_format":"png"})
        );
        for format in ["webp", "png"] {
            let op = call(
                row,
                "text-to-image",
                Some("A circle"),
                json!({"size":"9:16","output_format":format}),
                &[],
                &conn,
            )
            .unwrap();
            assert_eq!(op.data["image_format"], format);
            assert_eq!(op.data["size"], "9:16");
        }
        for params in [
            json!({"n":7}),
            json!({"quality":"low"}),
            json!({"output_format":"jpeg"}),
            json!({"output_compression":60}),
            json!({"background":"transparent"}),
            json!({"size":"2048x2048"}),
            json!({"size":"7:11"}),
            json!({"seed":-1}),
        ] {
            assert!(call(row, "text-to-image", Some("circle"), params, &[], &conn).is_err());
        }
        let prompt = "a".repeat(prompt_limit + 1);
        assert!(call(row, "text-to-image", Some(&prompt), json!({}), &[], &conn).is_err());
        let op = call(row, "text-to-image", Some("circle"), json!({}), &[], &conn).unwrap();
        assert_eq!(op.data, json!({"model":id,"prompt":"circle"}));
        let reference = ref_item(Kind::Image, "image", &png_data());
        assert!(
            call(
                row,
                "text-to-image",
                Some("circle"),
                json!({}),
                &[reference],
                &conn,
            )
            .is_err()
        );
    }
    let openai = model(
        "openai",
        "fixture",
        "openai-image",
        &["text-to-image"],
        json!({}),
    );
    let op = call(
        &openai,
        "text-to-image",
        Some("circle"),
        json!({"quality":"low","output_format":"jpeg"}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(op.data["quality"], "low");
    assert_eq!(op.data["output_format"], "jpeg");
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
