use super::{
    Operation,
    tests_prepare::{input_ref, model, prep, ref_item, req},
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
fn registered_firefly_video_bitrate_factor_is_typed_and_mapped() {
    let catalog = crate::router::catalog::get().unwrap();
    let row = catalog.model("adobe", "video1_standard").unwrap();
    let controls = super::controls(row);
    for name in ["size", "seed", "bit_rate_factor"] {
        assert!(controls.iter().any(|control| control == name));
    }
    assert_eq!(
        super::control_specs(row)["bit_rate_factor"],
        json!({"type":"integer","min":0,"max":63})
    );

    let conn = cjson!({});
    let frame = ref_item(
        Kind::Image,
        "first_frame",
        "https://example.com/frame.png",
    );
    for (mode, refs) in [
        ("text-to-video", &[][..]),
        ("image-to-video", std::slice::from_ref(&frame)),
    ] {
        let params = json!({"size":"1280x720","seed":7});
        let omitted = call(row, mode, Some("sky"), params.clone(), refs, &conn).unwrap();
        let body = omitted.data();
        assert!(body.get("bitRateFactor").is_none());
        assert_eq!(body["sizes"], json!([{"width":1280,"height":720}]));
        assert_eq!(body["seeds"], json!([7]));
        if mode == "image-to-video" {
            assert_eq!(
                body["image"]["conditions"][0],
                json!({"placement":{"position":0},"source":{"url":"https://example.com/frame.png"}})
            );
        }
        for factor in [0, 18, 63] {
            let mut supplied = params.clone();
            supplied["bit_rate_factor"] = json!(factor);
            let op = call(row, mode, Some("sky"), supplied, refs, &conn).unwrap();
            let mut expected = body.clone();
            expected["bitRateFactor"] = json!(factor);
            assert_eq!(op.data(), &expected);
        }
        for factor in [
            json!(-1),
            json!(64),
            json!("18"),
            json!(18.5),
            json!(true),
            Value::Null,
        ] {
            assert!(
                call(
                    row,
                    mode,
                    Some("sky"),
                    json!({"bit_rate_factor":factor}),
                    refs,
                    &conn,
                )
                .is_err()
            );
        }
    }
    let neighbor = model(
        "adobe",
        "other",
        "firefly-video",
        &["text-to-video"],
        json!({}),
    );
    assert!(
        !super::controls(&neighbor)
            .iter()
            .any(|c| c == "bit_rate_factor")
    );
    assert!(
        call(
            &neighbor,
            "text-to-video",
            Some("sky"),
            json!({"bit_rate_factor":18}),
            &[],
            &conn,
        )
        .is_err()
    );
}
