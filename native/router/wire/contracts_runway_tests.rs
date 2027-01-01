use super::*;

#[test]
fn runway_video_model_contracts_preserve_source_without_dropping_references() {
    let cat = catalog::get().unwrap();
    let conn = crate::compat::value::json!({});
    let url = "https://cdn.example/source.mp4";
    let refs = [Reference {
        kind: Kind::Video,
        role: "base".into(),
        url: url.into(),
    }];
    for (id, field) in [
        ("klingO3_pro", "promptVideo"),
        ("klingO3_standard", "promptVideo"),
        ("klingO3_4k", "promptVideo"),
        ("pixverse_v7", "promptVideo"),
        ("aleph2", "videoUri"),
        ("kling_4", "videoUri"),
        ("kling_4_flash", "videoUri"),
        ("gemini_omni_flash_1.2", "videoUri"),
    ] {
        let model = cat.model("runway", id).unwrap();
        let req = dummy_req(id, "video-to-video", Some("Change the lighting."), &[url]);
        let op = prepare(&make_input(model, &req, &refs, &json!({}), &conn)).unwrap();
        assert_eq!(op.path, "video_to_video");
        assert_eq!(op.data[field], url, "{id}");
        let unwanted = if field == "promptVideo" {
            "videoUri"
        } else {
            "promptVideo"
        };
        assert!(op.data.get(unwanted).is_none(), "{id}");
        let duplicates = [refs[0].clone(), refs[0].clone()];
        assert!(prepare(&make_input(model, &req, &duplicates, &json!({}), &conn)).is_err());
    }

    let model = cat.model("runway", "kling_4_5").unwrap();
    let image = Reference {
        kind: Kind::Image,
        role: "first_frame".into(),
        url: "https://cdn.example/source.png".into(),
    };
    let req = dummy_req(
        "kling_4_5",
        "image-to-video",
        Some("Gentle camera movement."),
        &[],
    );
    let op = prepare(&make_input(
        model,
        &req,
        std::slice::from_ref(&image),
        &json!({}),
        &conn,
    ))
    .unwrap();
    assert_eq!(op.path, "image_to_video");
    assert_eq!(op.data["promptImage"], image.url);
    let extra = [image.clone(), image];
    assert!(prepare(&make_input(model, &req, &extra, &json!({}), &conn)).is_err());
}
