use super::{
    controls,
    tests_prepare::{model, prep, req},
};
use crate::{compat::value::json as cjson, router::catalog};
use serde_json::json;

#[test]
fn documented_tsubaki_generation_controls_match_the_selected_model() {
    let cat = catalog::get().unwrap();
    let conn = cjson!({});
    for (id, flash) in [
        ("2024383379556065549", false),
        ("2084181602237314823", false),
        ("2050048243034896798", true),
        ("2088487252071792482", true),
    ] {
        let model = cat.model("pixai", id).unwrap();
        let controls = controls(model);
        assert_eq!(controls.iter().any(|k| k == "negativePrompt"), !flash);
        for key in [
            "negativePrompts",
            "samplingSteps",
            "samplingMethod",
            "cfgScale",
        ] {
            assert!(!controls.iter().any(|k| k == key));
        }
        for (params, accepted) in [
            (json!({}), true),
            (json!({"contextImages":["existing-media-1"]}), true),
            (json!({"negativePrompts":"blur"}), !flash),
            (json!({"negativePrompt":"blur"}), !flash),
            (json!({"negativePrompt":"blur","negativePrompts":"noise"}), false),
            (json!({"contextImages":["existing-media-1"],"negativePrompt":"blur"}), false),
            (json!({"contextImages":["existing-media-1"],"negativePrompts":"blur"}), false),
            (json!({"samplingSteps":20}), false),
            (json!({"samplingMethod":"Euler"}), false),
            (json!({"cfgScale":5}), false),
            (json!({"negativePrompt":"界".repeat(4096)}), !flash),
            (json!({"negativePrompt":"界".repeat(4097)}), false),
            (json!({"negativePrompts":"界".repeat(4097)}), false),
            (json!({"negativePrompt":42}), false),
        ] {
            let request = req(
                "text-to-image",
                Some("abstract shapes"),
                params.clone(),
                vec![],
            );
            let op = prep(model, &request, &[], &conn);
            assert_eq!(op.is_ok(), accepted, "{id}: {params}");
            if let Ok(op) = op {
                assert_eq!(op.path, "image/create");
                assert_eq!(op.data()["modelVersionId"], id);
                assert_eq!(op.data()["batchSize"], 1);
                assert!(op.data().get("negativePrompts").is_none());
                assert_eq!(
                    op.data().get("negativePrompt"),
                    params
                        .get("negativePrompt")
                        .or_else(|| params.get("negativePrompts"))
                );
            }
        }
    }

    let other = model(
        "pixai",
        "custom",
        "pixai-image",
        &["text-to-image"],
        json!({}),
    );
    let request = req(
        "text-to-image",
        Some("abstract shapes"),
        json!({"negativePrompts":"blur","samplingSteps":20,"samplingMethod":"Euler","cfgScale":5}),
        vec![],
    );
    let op = prep(&other, &request, &[], &conn).unwrap();
    assert_eq!(op.data()["negativePrompts"], "blur");
    assert_eq!(op.data()["samplingSteps"], 20);
}
