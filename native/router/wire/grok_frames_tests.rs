use super::super::tests_prepare::{input_ref, prep, ref_item, req};
use crate::{compat::value::json as cjson, media::Kind};
use serde_json::json;

#[test]
fn grok_full_video_preserves_ordered_references_and_endpoint_pins() {
    let model = crate::router::catalog::get()
        .unwrap()
        .group("xai")
        .find(|m| m.id == "grok-imagine-video-1.5")
        .unwrap();
    let conn = cjson!({});
    let prepare = |sources: &[(&str, &str)], resolution: &str| {
        let refs: Vec<_> = sources
            .iter()
            .map(|(role, url)| ref_item(Kind::Image, role, url))
            .collect();
        let inputs = sources
            .iter()
            .map(|(role, url)| input_ref(Kind::Image, role, url))
            .collect();
        prep(
            model,
            &req(
                "image-to-video",
                Some("move"),
                json!({"duration":8,"resolution":resolution}),
                inputs,
            ),
            &refs,
            &conn,
        )
    };
    let first = "https://example.invalid/first.png";
    let last = "https://example.invalid/last.png";
    let a = "https://example.invalid/a.png";
    let b = "https://example.invalid/b.png";
    let mixed = [
        ("first_frame", first),
        ("reference", a),
        ("last_frame", last),
        ("reference", b),
    ];
    let operation = prepare(&mixed, "720p").unwrap();
    assert_eq!(operation.path, "videos/generations");
    assert_eq!(operation.data["model"], "grok-imagine-video-1.5");
    assert_eq!(operation.data["image"], json!({"url":first}));
    assert_eq!(operation.data["last_frame"], json!({"url":last}));
    assert_eq!(
        operation.data["reference_images"],
        json!([{"url":a},{"url":b}])
    );

    let ending = prepare(&[("last_frame", last)], "480p").unwrap();
    assert_eq!(ending.data["last_frame"], json!({"url":last}));
    assert!(ending.data.get("image").is_none());
    assert!(ending.data.get("reference_images").is_none());

    let first_only = prepare(&[("image", first)], "1080p").unwrap();
    assert_eq!(first_only.data["image"], json!({"url":first}));
    assert!(first_only.data.get("last_frame").is_none());

    assert!(prepare(&mixed, "1080p").is_err());
    assert!(prepare(&[("last_frame", last)], "1080p").is_err());
    assert!(prepare(&[("image", first), ("first_frame", a)], "720p").is_err());
    assert!(prepare(&[("last_frame", last), ("last_frame", b)], "720p").is_err());
    assert!(prepare(&[("base", a)], "720p").is_err());
}
