use super::tests_prepare::{input_ref, prep, ref_item, req};
use crate::{
    compat::value::json as cjson,
    media::{Kind, fal::Reference},
};
use serde_json::json;

const SOURCE: &str = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAY0lEQVR4nO3PQQ3AIADAQEAmSlCC3ongcVnSU9DOfe74s6UDXjWgNaA1oDWgNaA1oDWgNaA1oDWgNaA1oDWgNaA1oDWgNaA1oDWgNaA1oDWgNaA1oDWgNaA1oDWgNaA1oDWgfRvkAeiVCQ1IAAAAAElFTkSuQmCC";

#[test]
fn outpainting_has_a_single_image_and_explicit_canvas() {
    let m = crate::router::catalog::get()
        .unwrap()
        .model("bfl", "flux-outpainting")
        .unwrap();
    let encoded = format!("data:image/png;base64,{SOURCE}");
    let source = ref_item(Kind::Image, "image", &encoded);
    let conn = cjson!({"baseUrl":"https://api.bfl.ai/v1"});
    let prepare = |prompt, params, refs: &[Reference]| {
        let input_refs = refs
            .iter()
            .map(|r| input_ref(r.kind, &r.role, "https://example.invalid/source.png"))
            .collect();
        prep(m, &req("image-to-image", prompt, params, input_refs), refs, &conn)
    };

    assert_eq!(super::prompt_rule(Some(m)), super::PromptRule::Optional);
    assert_eq!(super::max_output_count(Some(m)), 1);
    assert_eq!(super::control_specs(m)["auto_crop"]["type"], "boolean");
    assert_eq!(super::control_specs(m)["reference_offset_x"]["type"], "integer");
    assert_eq!(super::control_specs(m)["reference_offset_x"]["min"], -2147483648i64);
    assert_eq!(m.limits["required"], json!(["width", "height"]));
    assert_eq!(m.limits["max_pixels"], 4_194_304);
    let params = json!({"width":128,"height":128});
    let op = prepare(None, params.clone(), std::slice::from_ref(&source)).unwrap();
    assert_eq!(op.path, "flux-tools/outpainting-v1");
    assert_eq!(op.data, json!({"input_image":SOURCE,"width":128,"height":128}));
    assert!(!op.multipart);
    let op = prepare(
        Some("Continue the blue background."),
        json!({"width":128,"height":128,"reference_offset_x":-1,
            "reference_offset_y":3,"auto_crop":true,"disable_pup":false,
            "mode":"high","output_format":"jpeg"}),
        std::slice::from_ref(&source),
    ).unwrap();
    assert_eq!(op.data, json!({"input_image":SOURCE,"width":128,"height":128,
        "reference_offset_x":-1,"reference_offset_y":3,
        "auto_crop":true,"disable_pup":false,"mode":"high","output_format":"jpeg",
        "prompt":"Continue the blue background."}));
    assert!(prepare(None, json!({"width":2048,"height":2048}), std::slice::from_ref(&source)).is_ok());
    for invalid in [
        json!({}),
        json!({"width":128}),
        json!({"width":63,"height":128}),
        json!({"width":2048,"height":2049}),
        json!({"width":128.5,"height":128}),
        json!({"width":128,"height":128,"reference_offset_x":"3"}),
        json!({"width":128,"height":128,"reference_offset_y":2147483648i64}),
        json!({"width":128,"height":128,"auto_crop":"false"}),
        json!({"width":128,"height":128,"disable_pup":1}),
        json!({"width":128,"height":128,"mode":"fast"}),
        json!({"width":128,"height":128,"output_format":"webp"}),
        json!({"width":128,"height":128,"n":2}),
        json!({"width":128,"height":128,"resolution":"1K"}),
        json!({"width":128,"height":128,"seed":1}),
    ] {
        assert!(prepare(None, invalid, std::slice::from_ref(&source)).is_err());
    }
    for refs in [
        vec![],
        vec![source.clone(), source.clone()],
        vec![ref_item(Kind::Image, "mask", &encoded)],
        vec![ref_item(Kind::Image, "image", "https://example.invalid/image.png")],
    ] {
        assert!(prepare(None, params.clone(), &refs).is_err());
    }

    let request = req("image-to-image", None, params.clone(),
        vec![input_ref(Kind::Image, "image", "https://example.invalid/source.png")]);
    assert!(crate::services::provider::preflight(&conn, m, &request, &params, &conn).is_ok());
    assert!(crate::services::provider::preflight(
        &cjson!({"baseUrl":"https://example.invalid/v1"}), m, &request, &params, &conn
    ).is_err());
}

#[test]
fn outpainting_validates_placement_against_inspected_source() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let bytes = STANDARD.decode(SOURCE).unwrap();
    let info = crate::media::inspect(Kind::Image, &bytes, 1024, 4096).unwrap();
    let (w, h) = (
        info.metadata["width"].as_u64().unwrap(),
        info.metadata["height"].as_u64().unwrap(),
    );
    assert_eq!((w,h), (64,64));
    let check = |p| super::validate_placement(&p, w, h);
    assert!(check(json!({"width":128,"height":128})).is_ok());
    assert!(check(json!({"width":128,"height":128,"reference_offset_x":64})).is_ok());
    assert!(check(json!({"width":128,"height":128,"reference_offset_x":65})).is_err());
    assert!(check(json!({"width":128,"height":128,"reference_offset_x":-1})).is_err());
    assert!(check(json!({"width":128,"height":128,"reference_offset_x":-1,"auto_crop":true})).is_ok());
    assert!(check(json!({"width":128,"height":128,"reference_offset_y":-64,"auto_crop":true})).is_err());
    assert!(check(json!({"width":128,"height":128,"reference_offset_x":128,"auto_crop":true})).is_err());
    assert!(super::validate_placement(&json!({"width":64,"height":64}), 65, 64).is_err());
    assert!(super::validate_placement(&json!({"width":64,"height":64,"auto_crop":true}), 65, 64).is_ok());
}
