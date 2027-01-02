use super::tests_prepare::{input_ref, prep, ref_item, req};
use crate::{
    compat::value::json as cjson,
    media::{Kind, fal::Reference},
};
use serde_json::json;

#[test]
fn bfl_erase_uses_prompt_free_singular_source_and_mask() {
    use base64::{Engine, engine::general_purpose::STANDARD};

    let m = crate::router::catalog::get()
        .unwrap()
        .model("bfl", "flux-erase")
        .unwrap();
    let source_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAAAAABX3VL4AAAADklEQVR4nGOoqGCoqAAABaYB4QOG6Y8AAAAASUVORK5CYII=";
    let mask_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAAAAABX3VL4AAAADklEQVR4nGP4/5/h/38AC/oD/eAlihAAAAAASUVORK5CYII=";
    let small_mask = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsTj2FAAAAABJRU5ErkJggg==";
    let encode = |s: &str| format!("data:image/png;base64,{s}");
    let img = ref_item(Kind::Image, "image", &encode(source_b64));
    let base = ref_item(Kind::Image, "base", &encode(source_b64));
    let mask = ref_item(Kind::Image, "mask", &encode(mask_b64));
    let conn = cjson!({"baseUrl":"https://api.bfl.ai/v1"});
    let prepare = |prompt, params, refs: &[Reference]| {
        let input_refs = refs
            .iter()
            .map(|r| input_ref(r.kind, &r.role, "https://example.invalid/source.png"))
            .collect();
        prep(m, &req("image-to-image", prompt, params, input_refs), refs, &conn)
    };

    assert_eq!(super::prompt_rule(Some(m)), super::PromptRule::Forbidden);
    assert_eq!(super::max_output_count(Some(m)), 1);
    assert_eq!(super::controls(m), vec!["dilate_pixels", "output_format"]);
    assert_eq!(
        super::control_specs(m)["dilate_pixels"],
        json!({"type":"integer","min":0,"max":25})
    );
    assert!(
        crate::router::usage::estimate_cost(Some(m), &m.id, &json!({}))
            .estimated_usd
            .is_none()
    );
    let op = prepare(None, json!({}), &[img.clone(), mask.clone()]).unwrap();
    assert_eq!(op.path, "flux-tools/erase-v1");
    assert_eq!(op.data, json!({"image":source_b64,"mask":mask_b64}));
    assert!(!op.multipart);
    let op = prepare(
        None,
        json!({"dilate_pixels":25,"output_format":"jpeg"}),
        &[base.clone(), mask.clone()],
    )
    .unwrap();
    assert_eq!(
        op.data,
        json!({"image":source_b64,"mask":mask_b64,"dilate_pixels":25,"output_format":"jpeg"})
    );

    for refs in [
        vec![img.clone()],
        vec![mask.clone(), img.clone()],
        vec![img.clone(), img.clone()],
        vec![img.clone(), mask.clone(), mask.clone()],
        vec![ref_item(Kind::Image, "reference", &img.url), mask.clone()],
        vec![
            ref_item(Kind::Image, "image", "https://example.invalid/img.png"),
            mask.clone(),
        ],
        vec![
            img.clone(),
            ref_item(Kind::Image, "mask", "data:image/jpeg;base64,AA=="),
        ],
    ] {
        assert!(prepare(None, json!({}), &refs).is_err());
    }
    for params in [
        json!({"dilate_pixels":-1}),
        json!({"dilate_pixels":26}),
        json!({"dilate_pixels":0.5}),
        json!({"dilate_pixels":"10"}),
        json!({"output_format":"webp"}),
        json!({"width":512,"height":512}),
        json!({"resolution":"1K"}),
        json!({"n":2}),
        json!({"prompt":"extra"}),
    ] {
        assert!(prepare(None, params, &[img.clone(), mask.clone()]).is_err());
    }
    assert!(prepare(Some("unused"), json!({}), &[img.clone(), mask.clone()]).is_err());

    // Production preparation inspects real bytes before encoding the wire operation.
    let inspect = |s| {
        let bytes = STANDARD.decode(s).unwrap();
        crate::media::inspect(Kind::Image, &bytes, 1024, 1024).unwrap()
    };
    let mut geometry = crate::services::provider::Geometry::default();
    geometry.check(m, &inspect(source_b64), "image", 100).unwrap();
    assert!(geometry.check(m, &inspect(mask_b64), "mask", 100).is_ok());
    assert!(geometry.check(m, &inspect(small_mask), "mask", 100).is_err());

    let references = vec![
        input_ref(Kind::Image, "image", "https://example.invalid/source.png"),
        input_ref(Kind::Image, "mask", "https://example.invalid/mask.png"),
    ];
    let request = req("image-to-image", None, json!({}), references);
    assert!(crate::services::provider::preflight(&conn, m, &request, &json!({}), &conn).is_ok());
    assert!(
        crate::services::provider::preflight(
            &cjson!({"baseUrl":"https://example.invalid/v1"}),
            m,
            &request,
            &json!({}),
            &conn,
        )
        .is_err()
    );
    let mut invalid = request;
    invalid.references.swap(0, 1);
    assert!(crate::services::provider::preflight(&conn, m, &invalid, &json!({}), &conn).is_err());
}
