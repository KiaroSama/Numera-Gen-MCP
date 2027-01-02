use super::*;

#[test]
fn runway_trellis_uses_one_source_image_uri_without_prompt_or_unrelated_controls() {
    let cat = catalog::get().unwrap();
    let row = cat.model("runway", "trellis_2").unwrap();
    let conn = crate::compat::value::json!({});
    let url = "https://example.invalid/source.png";
    let reference = Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: url.into(),
    };
    let run = |model: &Model, mode: &str, prompt: Option<&str>, refs: &[Reference], params: &Value| {
        let mut request = dummy_req(&model.id, mode, prompt, &[]);
        request.references = refs
            .iter()
            .map(|r| crate::services::media_request::Reference {
                kind: r.kind,
                role: r.role.clone(),
                output_id: None,
                path: None,
                url: Some(r.url.clone()),
                data_url: None,
            })
            .collect();
        request.parameters = params.clone();
        make_input(model, &request, refs, params, &conn).prepare()
    };
    let empty = json!({});
    assert_eq!(
        crate::router::wire::prompt_rule(Some(row)),
        crate::router::wire::PromptRule::Forbidden
    );
    assert!(crate::router::wire::controls(row).is_empty());
    assert_eq!(crate::router::wire::control_specs(row), empty);
    assert_eq!(crate::router::wire::max_output_count(Some(row)), 1);
    assert_eq!(row.limits["max_references"], 1);
    assert_eq!(row.limits["max_images"], 1);
    assert_eq!(row.limits["public_urls"], true);

    for role in ["image", "base", "reference"] {
        let mut source = reference.clone();
        source.role = role.into();
        let op = run(row, "image-to-3d", None, &[source], &empty).unwrap();
        assert_eq!(op.path, "image_to_mesh");
        assert_eq!(op.data, json!({"model":"trellis_2","imageUri":url}));
    }
    let one = std::slice::from_ref(&reference);
    assert!(run(row, "image-to-3d", Some("a chair"), one, &empty).is_err());
    assert!(run(row, "image-to-3d", None, &[], &empty).is_err());
    assert!(run(row, "text-to-3d", Some("a chair"), &[], &empty).is_err());
    let duplicates = [reference.clone(), reference.clone()];
    assert!(run(row, "image-to-3d", None, &duplicates, &empty).is_err());
    for bad in [
        Reference {
            kind: Kind::Video,
            ..reference.clone()
        },
        Reference {
            role: "mask".into(),
            ..reference.clone()
        },
        Reference {
            url: "http://example.invalid/source.png".into(),
            ..reference.clone()
        },
        Reference {
            url: "data:image/png;base64,AAAA".into(),
            ..reference.clone()
        },
    ] {
        assert!(run(row, "image-to-3d", None, &[bad], &empty).is_err());
    }
    for params in [
        json!({"faceLimit":10000}),
        json!({"textureQuality":"detailed"}),
        json!({"geometryQuality":"standard"}),
        json!({"autoSize":true}),
        json!({"upscale":true}),
        json!({"resolution":1024}),
        json!({"n":2}),
        json!({"imageUri":url}),
    ] {
        assert!(run(row, "image-to-3d", None, one, &params).is_err());
    }

    // Preserve the sibling text-to-mesh path and controls.
    let sibling = cat.model("runway", "tripo3d_h3_5").unwrap();
    let op = run(
        sibling,
        "text-to-3d",
        Some("chair"),
        &[],
        &json!({"faceLimit":10000}),
    )
    .unwrap();
    assert_eq!(op.path, "text_to_mesh");
    assert_eq!(
        op.data,
        json!({"model":"tripo3d_h3_5","promptText":"chair","faceLimit":10000})
    );
}
