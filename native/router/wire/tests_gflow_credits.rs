use super::{
    control_specs, controls,
    tests_prepare::{input_ref, png_data, prep, ref_item, req},
};
use crate::{compat::value::json as cjson, media::Kind, router::catalog};
use serde_json::json;

#[test]
fn flow_video_credit_caps_are_preserved_and_video_only() {
    let cat = catalog::get().unwrap();
    let conn = cjson!({});
    for id in ["veo-lite", "veo-3.1-low-priority", "omni-1.2-flash"] {
        let row = cat.model("flow", id).unwrap();
        assert!(controls(row).iter().any(|key| key == "max_credits"));
        let spec = control_specs(row);
        assert_eq!(spec["max_credits"]["type"], "integer");
        assert_eq!(spec["max_credits"]["min"], 0);
        assert_eq!(spec["max_credits"]["max"], u32::MAX);
        let omitted = req("text-to-video", Some("fixture"), json!({}), vec![]);
        let before = prep(row, &omitted, &[], &conn).unwrap();
        assert!(before.data().get("max_credits").is_none());
        for cap in [0, 17, u32::MAX] {
            let request = req(
                "text-to-video",
                Some("fixture"),
                json!({"max_credits":cap}),
                vec![],
            );
            let operation = prep(row, &request, &[], &conn).unwrap();
            assert_eq!(operation.data()["max_credits"], cap);
            assert_ne!(before.identity(), operation.identity());
        }

        let png = png_data();
        let frame = ref_item(Kind::Image, "first_frame", &png);
        let request = req(
            "image-to-video",
            Some("fixture"),
            json!({"max_credits":0}),
            vec![input_ref(Kind::Image, "first_frame", &png)],
        );
        let operation = prep(row, &request, &[frame], &conn).unwrap();
        assert_eq!(operation.data()["max_credits"], 0);
        for invalid in [
            json!(-1),
            json!(1.5),
            json!("17"),
            json!(true),
            json!(null),
            json!(u64::from(u32::MAX) + 1),
        ] {
            let request = req(
                "text-to-video",
                Some("fixture"),
                json!({"max_credits":invalid}),
                vec![],
            );
            assert!(prep(row, &request, &[], &conn).is_err());
        }
    }
    let image = cat.model("flow", "nano-banana-2").unwrap();
    assert!(!controls(image).iter().any(|key| key == "max_credits"));
    assert!(control_specs(image).get("max_credits").is_none());
    let request = req(
        "text-to-image",
        Some("fixture"),
        json!({"max_credits":0}),
        vec![],
    );
    assert!(prep(image, &request, &[], &conn).is_err());
}
