use super::*;

#[test]
fn runway_frame_rate_contract_requires_the_exact_string_enum_and_one_video() {
    let cat = catalog::get().unwrap();
    let row = cat.model("runway", "enhance_frame_rate").unwrap();
    let conn = crate::compat::value::json!({});
    let rates = ["24", "25", "30", "48", "50", "60", "120", "23_98", "29_97", "59_94"];
    assert_eq!(super::super::super::controls(row), vec!["targetFramerate"]);
    assert_eq!(row.limits["required"], json!(["targetFramerate"]));
    assert_eq!(
        super::super::super::control_specs(row)["targetFramerate"]["values"],
        json!(rates)
    );
    assert_eq!(row.limits["max_references"], 1);
    assert_eq!(super::super::super::max_output_count(Some(row)), 1);
    let run = |model: &Model, params: &Value, refs: &[Reference]| {
        let mut request = dummy_req(&model.id, "video-to-video", None, &[]);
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
    let video = [Reference {
        kind: Kind::Video,
        role: "video".into(),
        url: "https://example.invalid/source.mp4".into(),
    }];
    for rate in rates {
        let result = run(row, &json!({"targetFramerate":rate}), &video).unwrap();
        assert_eq!(result.path, "video_upscale");
        assert_eq!(
            result.data,
            json!({"model":"enhance_frame_rate","videoUri":video[0].url,"targetFramerate":rate})
        );
    }
    for invalid in [
        json!({}),
        json!({"targetFramerate":"999"}),
        json!({"targetFramerate":"29.97"}),
        json!({"targetFramerate":60}),
        json!({"targetFramerate":null}),
        json!({"targetFramerate":"60","resolution":"1080p"}),
        json!({"targetFramerate":"60","creativity":1}),
        json!({"targetFramerate":"60","outputFormat":"mp4"}),
    ] {
        assert!(run(row, &invalid, &video).is_err(), "{invalid}");
    }
    let params = json!({"targetFramerate":"60"});
    assert!(run(row, &params, &[]).is_err());
    let extra = [video[0].clone(), video[0].clone()];
    assert!(run(row, &params, &extra).is_err());
    let mut wrong = video.clone();
    wrong[0].kind = Kind::Image;
    assert!(run(row, &params, &wrong).is_err());
    wrong[0].kind = Kind::Video;
    wrong[0].role = "reference".into();
    assert!(run(row, &params, &wrong).is_err());
    wrong[0].role = "base".into();
    wrong[0].url = "http://example.invalid/source.mp4".into();
    assert!(run(row, &params, &wrong).is_err());
    // The sibling Magnific and Ruby routes retain their separate options.
    let magnific = cat.model("runway", "magnific_video_upscaler_creative").unwrap();
    assert_eq!(
        run(magnific, &json!({"resolution":"1080p"}), &video)
            .unwrap()
            .data["resolution"],
        "1080p"
    );
    let ruby = cat.model("runway", "ruby").unwrap();
    assert_eq!(
        run(ruby, &json!({"outputFormat":"hdr10"}), &video)
            .unwrap()
            .path,
        "video_to_hdr"
    );
}
