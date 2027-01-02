use super::tests_prepare::{prep, ref_item, req};
use crate::{
    compat::value::json as cjson,
    media::{Kind, fal::Reference},
    services::{media_request::Reference as InputRef, provider::Geometry},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;

#[test]
fn bfl_deblur_exact_route_and_controls() {
    let row = crate::router::catalog::get()
        .unwrap()
        .model("bfl", "flux-deblur")
        .unwrap();
    let source = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAAAAABX3VL4AAAADklEQVR4nGOoqGCoqAAABaYB4QOG6Y8AAAAASUVORK5CYII=";
    let uri = format!("data:image/png;base64,{source}");
    let png = ref_item(Kind::Image, "image", &uri);
    let conn = cjson!({"baseUrl":"https://api.bfl.ai/v1"});
    let make_request = |prompt, params, refs: &[Reference]| {
        let input_refs = refs
            .iter()
            .map(|r| InputRef {
                kind: r.kind,
                role: r.role.clone(),
                path: None,
                output_id: None,
                url: None,
                data_url: Some(r.url.clone()),
            })
            .collect();
        req("image-to-image", prompt, params, input_refs)
    };
    let prepare = |prompt, params, refs: &[Reference]| {
        prep(row, &make_request(prompt, params, refs), refs, &conn)
    };
    assert_eq!(super::prompt_rule(Some(row)), super::PromptRule::Forbidden);
    assert_eq!(super::max_output_count(Some(row)), 1);
    assert_eq!(super::controls(row), vec!["seed", "output_format"]);
    assert!(row.limits.get("resolutions").is_none());
    assert_eq!(
        super::control_specs(row)["output_format"],
        json!({"type":"string","values":["png","jpeg","webp"]})
    );
    let op = prepare(None, json!({}), std::slice::from_ref(&png)).unwrap();
    assert_eq!(op.path, "flux-tools/deblur-v1");
    assert_eq!(op.data, json!({"image":source}));
    assert!(!op.multipart);
    for format in ["png", "jpeg", "webp"] {
        let op = prepare(
            None,
            json!({"seed":42,"output_format":format}),
            &[ref_item(Kind::Image, "reference", &uri)],
        )
        .unwrap();
        assert_eq!(
            op.data,
            json!({"image":source,"seed":42,"output_format":format})
        );
    }
    for params in [
        json!({"seed":"42"}),
        json!({"seed":-1}),
        json!({"seed":4294967296u64}),
        json!({"output_format":"wav"}),
        json!({"safety_tolerance":6}),
        json!({"prompt_upsampling":true}),
        json!({"width":512,"height":512}),
        json!({"resolution":"4K"}),
        json!({"n":2}),
        json!({"webhook_url":"https://example.invalid/callback"}),
    ] {
        assert!(prepare(None, params, std::slice::from_ref(&png)).is_err());
    }
    for refs in [
        vec![],
        vec![png.clone(), png.clone()],
        vec![ref_item(Kind::Image, "mask", &uri)],
        vec![ref_item(
            Kind::Image,
            "image",
            "https://example.invalid/source.png",
        )],
        vec![ref_item(Kind::Video, "image", "data:video/mp4;base64,AA==")],
    ] {
        assert!(prepare(None, json!({}), &refs).is_err());
    }
    assert!(prepare(Some("unsupported"), json!({}), std::slice::from_ref(&png)).is_err());
    let request = make_request(None, json!({}), std::slice::from_ref(&png));
    let wrong_mode = req("text-to-image", Some("unused"), json!({}), vec![]);
    assert!(prep(row, &wrong_mode, &[], &conn).is_err());
    assert!(crate::services::provider::preflight(&conn, row, &request, &json!({}), &conn).is_ok());
    assert!(
        crate::services::provider::preflight(
            &cjson!({"baseUrl":"https://example.invalid/v1"}),
            row,
            &request,
            &json!({}),
            &conn,
        )
        .is_err()
    );
    let inspected = crate::media::inspect(
        Kind::Image,
        &STANDARD.decode(source).unwrap(),
        1024,
        1024,
    )
    .unwrap();
    Geometry::default()
        .check(row, &inspected, "image", 100)
        .unwrap();
}

#[test]
fn bfl_deblur_checks_inspected_source_area_not_output_dimensions() {
    let cat = crate::router::catalog::get().unwrap();
    let row = cat.model("bfl", "flux-deblur").unwrap();
    let neighbor = cat.model("bfl", "flux-2-pro").unwrap();
    let info = |width, height| crate::media::Inspected {
        kind: Kind::Image,
        mime: "image/png".into(),
        format: "png".into(),
        metadata: json!({"width":width,"height":height}),
    };
    assert!(
        Geometry::default()
            .check(row, &info(2000u64, 2000u64), "image", 100)
            .is_ok()
    );
    assert!(
        Geometry::default()
            .check(row, &info(2001u64, 2000u64), "image", 100)
            .is_err()
    );
    assert!(
        Geometry::default()
            .check(neighbor, &info(2001u64, 2000u64), "image", 100)
            .is_ok()
    );
}
