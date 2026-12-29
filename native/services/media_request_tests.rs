use super::*;
use crate::compat::value::json as cjson;
use base64::engine::general_purpose::STANDARD;

fn valid_req_base() -> serde_json::Value {
    serde_json::json!({
        "mode": "text-to-image",
        "prompt": "a cat"
    })
}

#[test]
fn parse_with_limits_rejects_invalid_and_oversized_fields() {
    let parse_err = |v: serde_json::Value, provider: bool| {
        let cv = Value::from_serde(&v).unwrap();
        assert!(Request::parse_with_limits(cv, provider).is_err());
    };
    let mut bad_mode = valid_req_base();
    bad_mode["mode"] = serde_json::json!("bad-mode");
    parse_err(bad_mode, false);

    for bad_id in ["", "bad id!", &"r".repeat(101)] {
        let mut v = valid_req_base();
        v["request_id"] = serde_json::json!(bad_id);
        parse_err(v, false);
    }
    for bad_model in ["", &"m".repeat(301)] {
        let mut v = valid_req_base();
        v["model"] = serde_json::json!(bad_model);
        parse_err(v, false);
    }
    for bad_conn in ["", &"c".repeat(101)] {
        let mut v = valid_req_base();
        v["connection"] = serde_json::json!(bad_conn);
        parse_err(v, false);
    }

    let mut prompt_33k = valid_req_base();
    prompt_33k["prompt"] = serde_json::json!("a".repeat(32_769));
    parse_err(prompt_33k.clone(), false);
    assert!(Request::parse_with_limits(Value::from_serde(&prompt_33k).unwrap(), true).is_ok());

    let mut prompt_61k = valid_req_base();
    prompt_61k["prompt"] = serde_json::json!("a".repeat(60_001));
    parse_err(prompt_61k, true);

    let refs17: Vec<_> = (0..17)
        .map(
            |_| serde_json::json!({"kind":"image","role":"reference","url":"https://e.test/a.png"}),
        )
        .collect();
    let mut v17 = valid_req_base();
    v17["references"] = serde_json::json!(refs17);
    parse_err(v17, false);

    let refs51: Vec<_> = (0..51)
        .map(
            |_| serde_json::json!({"kind":"image","role":"reference","url":"https://e.test/a.png"}),
        )
        .collect();
    let mut v51 = valid_req_base();
    v51["references"] = serde_json::json!(refs51);
    parse_err(v51, true);

    let mut params33 = serde_json::Map::new();
    for i in 0..33 {
        params33.insert(format!("p{i}"), serde_json::json!(1));
    }
    let mut vp = valid_req_base();
    vp["parameters"] = serde_json::Value::Object(params33);
    parse_err(vp, false);

    for bad_ref in [
        serde_json::json!({"kind":"image","role":"reference"}),
        serde_json::json!({"kind":"image","role":"reference","path":"a.png","url":"https://e.test/a.png"}),
        serde_json::json!({"kind":"image","role":"","url":"https://e.test/a.png"}),
        serde_json::json!({"kind":"image","role":"UPPER","url":"https://e.test/a.png"}),
        serde_json::json!({"kind":"image","role":"r".repeat(65),"url":"https://e.test/a.png"}),
        serde_json::json!({"kind":"image","role":"reference","output_id":"not-a-uuid"}),
        serde_json::json!({"kind":"image","role":"reference","path":""}),
        serde_json::json!({"kind":"image","role":"reference","url":""}),
    ] {
        let mut vr = valid_req_base();
        vr["references"] = serde_json::json!([bad_ref]);
        parse_err(vr, false);
    }

    let mut sub_trav = valid_req_base();
    sub_trav["output_subdirectory"] = serde_json::json!("../escape");
    parse_err(sub_trav, false);

    let mut sub_long = valid_req_base();
    sub_long["output_subdirectory"] = serde_json::json!("a".repeat(1001));
    parse_err(sub_long, false);

    for bad_prefix in ["dir/file", "dir\\file", &"p".repeat(201)] {
        let mut v = valid_req_base();
        v["filename_prefix"] = serde_json::json!(bad_prefix);
        parse_err(v, false);
    }

    let ok = serde_json::json!({
        "mode": "text-to-image",
        "prompt": "ok",
        "request_id": "req_1-ok",
        "connection": "conn1",
        "model": "m1",
        "output_subdirectory": "batch/one",
        "filename_prefix": "sample",
        "references": [{
            "kind": "image",
            "role": "ref_1-a",
            "output_id": "11111111-1111-4111-8111-111111111111"
        }]
    });
    assert!(Request::parse(Value::from_serde(&ok).unwrap()).is_ok());
}

#[test]
fn decode_data_covers_all_kinds_and_error_branches() {
    let payload = STANDARD.encode(b"1234");
    for (kind, mime) in [
        (Kind::Image, "image/png"),
        (Kind::Image, "image/jpeg"),
        (Kind::Image, "image/webp"),
        (Kind::Image, "image/gif"),
        (Kind::Audio, "audio/wav"),
        (Kind::Audio, "audio/mpeg"),
        (Kind::Audio, "audio/flac"),
        (Kind::Video, "video/mp4"),
        (Kind::Model3d, "model/gltf-binary"),
    ] {
        let uri = format!("data:{mime};base64,{payload}");
        assert_eq!(decode_data(&uri, kind, 16).unwrap(), b"1234");
    }
    assert!(decode_data("no-comma", Kind::Image, 16).is_err());
    assert!(decode_data("text/plain;base64,MQ==", Kind::Image, 16).is_err());
    assert!(decode_data("data:image/png,MQ==", Kind::Image, 16).is_err());
    assert!(decode_data("data:image/svg+xml;base64,MQ==", Kind::Image, 16).is_err());
    assert!(decode_data("data:audio/ogg;base64,MQ==", Kind::Audio, 16).is_err());
    assert!(decode_data("data:video/webm;base64,MQ==", Kind::Video, 16).is_err());
    assert!(decode_data("data:model/obj;base64,MQ==", Kind::Model3d, 16).is_err());
    assert!(decode_data("data:image/png;base64,!!!", Kind::Image, 16).is_err());
    assert!(decode_data("data:image/png;base64,", Kind::Image, 16).is_err());
    assert!(
        decode_data(
            &format!("data:image/png;base64,{}", STANDARD.encode(b"12345")),
            Kind::Image,
            4
        )
        .is_err()
    );
    assert!(
        decode_data(
            &format!("data:image/png;base64,{}", "A".repeat(40)),
            Kind::Image,
            4
        )
        .is_err()
    );
}

#[test]
fn merge_parameters_and_normalize_ints_cover_edge_branches() {
    let mut neg = serde_json::json!({ "seed": -2.0, "duration": 3.0, "other": 4.0 })
        .as_object()
        .unwrap()
        .clone();
    normalize_fal_integers(&mut neg, None).unwrap();
    assert_eq!(neg["seed"].as_i64(), Some(-2));
    assert_eq!(neg["duration"].as_u64(), Some(3));
    assert_eq!(neg["other"].as_f64(), Some(4.0));

    let bad_defaults = cjson!({ "adapter": "generator", "defaults": "not-object" });
    assert!(merge_parameters(&bad_defaults, "m", &serde_json::json!({})).is_err());

    let conn = cjson!({
        "adapter": "fal-queue",
        "defaults": { "steps": 10.0, "guidance": 3.5 },
        "modelOverrides": {
            "m1": {
                "defaults": { "steps": 20.0 }
            }
        }
    });
    let merged = merge_parameters(&conn, "m1", &serde_json::json!({ "num_images": 2.0 })).unwrap();
    assert_eq!(merged["steps"].as_u64(), Some(20));
    assert_eq!(merged["num_images"].as_u64(), Some(2));
    assert_eq!(merged["guidance"].as_f64(), Some(3.5));

    let gen_conn = cjson!({
        "adapter": "generator",
        "defaults": { "duration": 5.0 }
    });
    let gen_merged = merge_parameters(&gen_conn, "m1", &serde_json::json!({})).unwrap();
    assert_eq!(gen_merged["duration"].as_u64(), Some(5));
}
