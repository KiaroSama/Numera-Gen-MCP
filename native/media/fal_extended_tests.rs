use super::*;

#[test]
fn exact_contract_inputs() -> Result<()> {
    let sample = |role: &str| Reference {
        kind: Kind::Image,
        role: role.to_owned(),
        url: "data:image/png;base64,AA==".into(),
    };
    let sample_kind = |kind: Kind, role: &str| Reference {
        kind,
        role: role.to_owned(),
        url: match kind {
            Kind::Image => "data:image/png;base64,AA==",
            Kind::Video => "https://example.invalid/src.mp4",
            Kind::Audio => "https://example.invalid/src.wav",
            Kind::Model3d => "https://example.invalid/src.glb",
        }
        .into(),
    };
    let mut checked = 0usize;
    for m in catalog::get()?
        .group("fal")
        .filter(|m| m.engine == "fal-schema")
    {
        let mode = &m.modes[0];
        let prompt = if let Some(fc) = m.limits["fal_contract"].as_object() {
            if fc.get("prompt_field").is_some_and(Value::is_string) {
                Some("Field study")
            } else {
                None
            }
        } else {
            (!m.id.ends_with("draft-to-video") && !m.id.ends_with("upsample"))
                .then_some("Field study")
        };
        let refs = if let Some(bindings) = m.limits["fal_contract"]["ref_bindings"].as_array() {
            let mut seen_roles = std::collections::HashSet::new();
            bindings
                .iter()
                .filter(|b| b["required"] == true)
                .filter_map(|b| {
                    let kind = parse_kind(b["kind"].as_str()?)?;
                    let role = b["role"].as_str()?;
                    let key = (b["kind"].as_str()?, role);
                    if !seen_roles.insert(key) {
                        return None;
                    }
                    Some(sample_kind(kind, role))
                })
                .collect()
        } else {
            match mode.as_str() {
                "image-to-image" => vec![sample("image")],
                "image-to-video" => vec![sample("first_frame"), sample("last_frame")],
                _ => vec![],
            }
        };
        let params = if m.id.ends_with("draft-to-video") {
            json!({"draft_id":"draft-7"})
        } else if m.limits["fal_contract"].is_null() && m.id.contains("kling-video") {
            json!({"duration":3})
        } else {
            json!({})
        };
        let has_dup_required_role = m.limits["fal_contract"]["ref_bindings"]
            .as_array()
            .is_some_and(|bs| {
                let mut seen = std::collections::HashSet::new();
                bs.iter()
                    .filter(|b| b["required"] == true)
                    .any(|b| !seen.insert((b["kind"].as_str(), b["role"].as_str())))
            });
        if has_dup_required_role {
            let all_req: Vec<Reference> = m.limits["fal_contract"]["ref_bindings"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|b| b["required"] == true)
                .filter_map(|b| {
                    Some(sample_kind(
                        parse_kind(b["kind"].as_str()?)?,
                        b["role"].as_str()?,
                    ))
                })
                .collect();
            let request = super::super::fal::prepare(&m.id, mode, prompt, &all_req, &params)?;
            assert!(request.is_object());
            checked += 1;
            continue;
        }
        let request = super::super::fal::prepare(&m.id, mode, prompt, &refs, &params)?;
        assert!(request.is_object());
        assert!(prepare(m, mode, prompt, &refs, &json!({"unrecognized":1})).is_err());
        assert!(super::super::fal::contract(&m.id, mode).is_ok());
        // Verify handle + outputs parse for the exact contract output field
        let h = super::super::fal::handle(&m.id, &json!({"request_id":"req-1"}))?;
        assert_eq!(h.endpoint, m.id);
        let s = super::super::fal_contract::spec(&m.id)?;
        let out_entry = if m.limits["fal_contract"]["output"]["string_url"] == true {
            json!("https://example.invalid/out.bin")
        } else {
            json!({"url":"https://example.invalid/out.bin"})
        };
        let out_val = if s.primary.array {
            json!({s.primary.field: [out_entry]})
        } else {
            json!({s.primary.field: out_entry})
        };
        let arts = super::super::fal::outputs(&m.id, &out_val)?;
        assert_eq!(arts.len(), 1);
        assert_eq!(arts[0].kind, s.primary.kind);
        checked += 1;
    }
    assert!(
        checked >= 510,
        "expected >= 510 fal-schema models, got {checked}"
    );

    let row = catalog::get()?.model("fal", "fal-ai/nano-banana-3/edit")?;
    for bad in [
        json!({"num_images":0}),
        json!({"resolution":"9K"}),
        json!({"enable_web_search":1}),
        json!({"num_images":1.1}),
    ] {
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("edit"),
                &[sample("image")],
                &bad
            )
            .is_err()
        );
    }
    let edit = prepare(
        row,
        "image-to-image",
        Some("edit"),
        &[sample("base"), sample("mask")],
        &json!({"resolution":"8K","num_images":1}),
    )?;
    assert!(edit["mask_url"].is_string());

    // validate_field & prepare error clauses
    assert!(!validate_field("x", &json!(1), &Value::Null));
    assert!(validate_field(
        "image_size",
        &json!({"width":512,"height":512}),
        &json!({"type":"object"})
    ));
    assert!(validate_field(
        "video_size",
        &json!({"width":1280,"height":720}),
        &json!({"type":"object"})
    ));
    assert!(!validate_field(
        "image_size",
        &json!({"width":0,"height":512}),
        &json!({"type":"object"})
    ));
    assert!(validate_field(
        "s",
        &json!("hi"),
        &json!({"type":"string","max_length":4})
    ));
    assert!(validate_field(
        "tags",
        &json!(["a", "b"]),
        &json!({"type":"string_array"})
    ));
    assert!(!validate_field(
        "tags",
        &json!(["a\0b"]),
        &json!({"type":"string_array"})
    ));
    assert!(!validate_field(
        "s",
        &json!("   "),
        &json!({"type":"string"})
    ));
    assert!(!validate_field(
        "s",
        &json!("a\0b"),
        &json!({"type":"string"})
    ));
    assert!(!validate_field(
        "s",
        &json!("abcdef"),
        &json!({"type":"string","max_length":4})
    ));
    assert!(validate_field(
        "n",
        &json!(2.5),
        &json!({"type":"number","min":1.0,"max":5.0})
    ));
    assert!(!validate_field(
        "n",
        &json!(0.5),
        &json!({"type":"number","min":1.0,"max":5.0})
    ));
    assert!(!validate_field(
        "n",
        &json!(9.0),
        &json!({"type":"number","min":1.0,"max":5.0})
    ));
    assert!(!validate_field(
        "u",
        &json!("x"),
        &json!({"type":"unknown"})
    ));
    assert!(parse_kind("unknown").is_none());
    Ok(())
}

#[test]
fn openapi_ref_and_prompt_validation_errors() -> Result<()> {
    let row = catalog::get()?.model("fal", "bytedance/seedance-2.6/flash/image-to-video")?;
    let img = Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: "data:image/png;base64,AA==".into(),
    };
    let end = Reference {
        kind: Kind::Image,
        role: "last_frame".into(),
        url: "data:image/png;base64,BB==".into(),
    };
    // Missing required image_url
    assert!(prepare(row, "image-to-video", Some("move"), &[], &json!({})).is_err());
    // Valid image + optional last_frame
    let body = prepare(
        row,
        "image-to-video",
        Some("move"),
        &[img.clone(), end],
        &json!({}),
    )?;
    assert_eq!(body["image_url"], "data:image/png;base64,AA==");
    assert_eq!(body["end_image_url"], "data:image/png;base64,BB==");
    // Wrong kind rejected
    let bad_vid = Reference {
        kind: Kind::Video,
        role: "video".into(),
        url: "https://example.invalid/v.mp4".into(),
    };
    assert!(prepare(row, "image-to-video", Some("move"), &[bad_vid], &json!({})).is_err());
    // Bad URL rejected
    let bad_url = Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: "bad\nurl".into(),
    };
    assert!(prepare(row, "image-to-video", Some("move"), &[bad_url], &json!({})).is_err());
    // Too many refs rejected
    let many: Vec<Reference> = (0..33).map(|_| img.clone()).collect();
    assert!(prepare(row, "image-to-video", Some("move"), &many, &json!({})).is_err());

    // Required prompt check & prompt-less rejection
    let mut no_prompt = serde_json::Map::new();
    assert!(validate_refs_openapi(row, &[], None, false, Some("hi"), &[], &mut no_prompt).is_err());
    assert!(
        validate_refs_openapi(row, &[], Some("prompt"), true, None, &[], &mut no_prompt).is_err()
    );
    assert!(
        validate_refs_openapi(
            row,
            &[],
            Some("prompt"),
            false,
            Some("a\0b"),
            &[],
            &mut no_prompt
        )
        .is_err()
    );
    Ok(())
}
