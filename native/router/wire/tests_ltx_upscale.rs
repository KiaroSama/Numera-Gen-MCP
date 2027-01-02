use super::{Outcome, replies, tests_prepare::{input_ref, prep, ref_item, req}};
use crate::{compat::value::json as cjson, http::api::ApiResponse, media::Kind};
use serde_json::json;

fn resp(status: u16, body: Vec<u8>) -> ApiResponse {
    ApiResponse {
        status,
        bytes: body,
        mime: "application/json".into(),
        request_id: None,
    }
}

#[test]
fn direct_ltx_upscale_requires_one_video_and_uses_bounded_multipart() {
    let cat = crate::router::catalog::get().unwrap();
    let m = cat.model("deepinfra", "Lightricks/LTX-Upscale").unwrap();
    assert_eq!(m.modes, ["video-to-video"]);
    assert_eq!(super::prompt_rule(Some(m)), super::PromptRule::Forbidden);
    assert_eq!(super::controls(m), ["resolution"]);
    assert_eq!(super::max_output_count(Some(m)), 1);
    assert_eq!(
        super::control_specs(m)["resolution"]["values"],
        json!(["1080p", "4k", "8k"])
    );
    let conn = cjson!({});
    let url = "https://example.invalid/source.mp4";
    let video = ref_item(Kind::Video, "video", url);
    let source = input_ref(Kind::Video, "video", url);
    for resolution in [None, Some("1080p"), Some("4k"), Some("8k")] {
        let mut params = json!({});
        let mut expected = json!({"video":url});
        if let Some(value) = resolution {
            params["resolution"] = json!(value);
            expected["resolution"] = json!(value);
        }
        let request = req("video-to-video", None, params, vec![source.clone()]);
        let op = prep(m, &request, std::slice::from_ref(&video), &conn).unwrap();
        assert_eq!(op.path, "inference/Lightricks/LTX-Upscale");
        assert_eq!(op.data(), &expected);
        assert_eq!(op.identity()["multipart"], true);
        assert_eq!(op.identity()["parts"], json!([]));
    }
    for params in [
        json!({"resolution":"720p"}),
        json!({"resolution":4}),
        json!({"webhook":"https://example.invalid/hook"}),
        json!({"seed":42}),
    ] {
        let request = req("video-to-video", None, params, vec![source.clone()]);
        assert!(prep(m, &request, std::slice::from_ref(&video), &conn).is_err());
    }
    let with_prompt = req("video-to-video", Some("no"), json!({}), vec![source.clone()]);
    assert!(prep(m, &with_prompt, std::slice::from_ref(&video), &conn).is_err());
    let no_reference = req("video-to-video", None, json!({}), vec![]);
    assert!(prep(m, &no_reference, &[], &conn).is_err());
    let two = req("video-to-video", None, json!({}), vec![source.clone(), source]);
    assert!(prep(m, &two, &[video.clone(), video], &conn).is_err());
    let wrong = req(
        "video-to-video",
        None,
        json!({}),
        vec![input_ref(Kind::Video, "mask", url)],
    );
    assert!(prep(m, &wrong, &[ref_item(Kind::Video, "mask", url)], &conn).is_err());
    let wrong_mode = req("text-to-video", Some("no"), json!({}), vec![]);
    assert!(prep(m, &wrong_mode, &[], &conn).is_err());
    // Model-specific wire preparation receives inspected data URIs; no hidden upload.
    let data = "data:video/mp4;base64,AA==";
    let mut local = input_ref(Kind::Video, "source", data);
    local.url = None;
    local.data_url = Some(data.into());
    let request = req("video-to-video", None, json!({}), vec![local]);
    let op = prep(m, &request, &[ref_item(Kind::Video, "source", data)], &conn).unwrap();
    assert_eq!(op.data(), &json!({"video":data}));
    let oversized = format!("data:video/mp4;base64,{}", "A".repeat(15_000_000));
    assert!(prep(m, &request, &[ref_item(Kind::Video, "source", &oversized)], &conn).is_err());
}

#[test]
fn ltx_upscale_requires_video_url_and_terminal_success_when_status_present() {
    let row = crate::router::catalog::get()
        .unwrap()
        .model("deepinfra", "Lightricks/LTX-Upscale")
        .unwrap();
    let parse = |body| {
        replies::parse(
            row,
            "https://api.deepinfra.com",
            resp(200, serde_json::to_vec(&body).unwrap()),
            1_000_000,
        )
    };
    for body in [
        json!({"video_url":"https://example.invalid/result.mp4"}),
        json!({"video_url":"https://example.invalid/result.mp4","inference_status":{"status":"succeeded"}}),
    ] {
        assert!(matches!(parse(body).unwrap(), Outcome::Complete(items) if items.len() == 1));
    }
    for status in ["unknown", "queued", "running", "failed"] {
        assert!(
            parse(json!({"video_url":"https://example.invalid/result.mp4","inference_status":{"status":status}}))
                .is_err()
        );
    }
    assert!(parse(json!({"inference_status":{"status":"succeeded"}})).is_err());
}
