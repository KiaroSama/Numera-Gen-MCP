use super::{
    control_specs, controls,
    tests_prepare::{input_ref, png_data, prep, ref_item, req},
};
use crate::{compat::value::json as cjson, media::Kind, router::catalog};
use serde_json::{Value, json};

#[test]
fn flow_nano3_thinking_is_optional_typed_and_part_of_the_operation() {
    let catalog = catalog::get().unwrap();
    let row = catalog.model("flow", "nano-banana-3").unwrap();
    let png = png_data();
    for mode in ["text-to-image", "image-to-image"] {
        let (inputs, refs) = if mode == "image-to-image" {
            (
                vec![input_ref(Kind::Image, "image", &png)],
                vec![ref_item(Kind::Image, "image", &png)],
            )
        } else {
            (vec![], vec![])
        };
        let conn = cjson!({});
        let baseline = prep(
            row,
            &req(mode, Some("sample"), json!({}), inputs.clone()),
            &refs,
            &conn,
        )
        .unwrap();
        assert!(baseline.data().get("thinking_level").is_none());
        for level in ["low", "medium", "high"] {
            let operation = prep(
                row,
                &req(
                    mode,
                    Some("sample"),
                    json!({"thinking_level":level}),
                    inputs.clone(),
                ),
                &refs,
                &conn,
            )
            .unwrap();
            assert_eq!(operation.path, "gflow-cli");
            let mut expected = baseline.data().clone();
            expected["thinking_level"] = json!(level);
            assert_eq!(operation.data(), &expected);
            assert_ne!(operation.identity(), baseline.identity());
        }
        for bad in [
            Value::Null,
            json!(0),
            json!(true),
            json!("LOW"),
            json!(""),
            json!("expert"),
            json!(["low"]),
        ] {
            assert!(
                prep(
                    row,
                    &req(
                        mode,
                        Some("sample"),
                        json!({"thinking_level":bad}),
                        inputs.clone(),
                    ),
                    &refs,
                    &conn,
                )
                .is_err()
            );
        }
    }
    let specs = control_specs(row);
    assert_eq!(
        specs["thinking_level"],
        json!({"type":"string","values":["low","medium","high"]})
    );
    for control in ["aspect_ratio", "resolution", "thinking_level"] {
        assert!(controls(row).iter().any(|v| v == control));
    }
    for (id, mode) in [
        ("nano-banana-2", "text-to-image"),
        ("nano-banana-2-lite", "text-to-image"),
        ("veo-lite", "text-to-video"),
        ("omni-1.2-flash", "text-to-video"),
    ] {
        let other = catalog.model("flow", id).unwrap();
        assert!(!controls(other).iter().any(|v| v == "thinking_level"));
        assert!(
            prep(
                other,
                &req(mode, Some("sample"), json!({"thinking_level":"low"}), vec![]),
                &[],
                &cjson!({}),
            )
            .is_err()
        );
    }
}
