use super::{
    replies,
    tests_prepare::{model, png_data},
};
use crate::http::api::ApiResponse;
use serde_json::json;

fn resp(bytes: Vec<u8>) -> ApiResponse {
    ApiResponse {
        status: 200,
        bytes,
        mime: String::new(),
        request_id: None,
    }
}

#[test]
fn replies_bfl_venice_firefly_veo_and_fallback_clauses() {
    // bfl-video polling_url individual || clauses
    let bfl = model("bfl", "m", "bfl-video", &["text-to-video"], json!({}));
    for bad_url in [
        "http://api.bfl.ai/v1/get_result?id=j1",
        "https://api.bfl.ai:8080/v1/get_result?id=j1",
        "https://user@api.bfl.ai/v1/get_result?id=j1",
        "https://:pass@api.bfl.ai/v1/get_result?id=j1",
        "https://api.bfl.ai/v1/get_result?id=j1#frag",
        "https://evil.example/v1/get_result?id=j1",
        "https://api.aaaaaaaaaaaaaaaaaaaaaaaaaaaaa.bfl.ai/v1/get_result?id=j1",
        "https://api.bad_char.bfl.ai/v1/get_result?id=j1",
        "https://api.bfl.ai/v1/other?id=j1",
        "https://api.bfl.ai/v1/get_result",
        "https://api.bfl.ai/v1/get_result?id=j1&x=2",
        "https://api.bfl.ai/v1/get_result?id=other",
    ] {
        assert!(
            replies::job(
                &bfl,
                "https://api.bfl.ai",
                &json!({"id":"j1","polling_url":bad_url})
            )
            .is_err(),
            "{bad_url}"
        );
    }
    assert!(
        replies::job(
            &bfl,
            "https://api.bfl.ai",
            &json!({"id":"j1","polling_url":"https://api.us1.bfl.ai/v1/get_result?id=j1"})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &bfl,
            "https://api.bfl.ai",
            &json!({"id":"j1","polling_url":"https://api.bfl.ai/v1/get_result?id=j1"})
        )
        .is_ok()
    );

    // venice-video download_url individual || clauses
    let vv = model("venice", "m", "venice-video", &["text-to-video"], json!({}));
    for bad_dl in [
        "http://private-share.venice.ai/v1/share/read/abc",
        "https://evil.example/v1/share/read/abc",
        "https://private-share.venice.ai:999/v1/share/read/abc",
        "https://private-share.venice.ai/other/abc",
        "https://user@private-share.venice.ai/v1/share/read/abc",
        "https://:pass@private-share.venice.ai/v1/share/read/abc",
        &format!(
            "https://private-share.venice.ai/v1/share/read/{}",
            "a".repeat(16400)
        ),
    ] {
        assert!(
            replies::job(
                &vv,
                "https://api.venice.ai",
                &json!({"queue_id":"q1","download_url":bad_dl})
            )
            .is_err(),
            "{bad_dl}"
        );
    }
    assert!(
        replies::job(
            &vv,
            "https://api.venice.ai",
            &json!({"queue_id":"q1","download_url":"https://private-share.venice.ai/v1/share/read/abc"})
        )
        .is_ok()
    );

    // firefly-image statusUrl & jobId mismatch
    let ff = model("adobe", "m", "firefly-image", &["text-to-image"], json!({}));
    assert!(
        replies::job(
            &ff,
            "https://firefly-api.adobe.io",
            &json!({"statusUrl":"https://firefly-api.adobe.io/v9/bad/j1"})
        )
        .is_err()
    );
    assert!(
        replies::job(
            &ff,
            "https://firefly-api.adobe.io",
            &json!({"statusUrl":"https://firefly-api.adobe.io/v4/status/j1","jobId":"j2"})
        )
        .is_err()
    );
    assert!(
        replies::job(
            &ff,
            "https://firefly-api.adobe.io",
            &json!({"links":{"result":{"href":"https://firefly-api.adobe.io/v4/status/j1"}},"jobId":"j1"})
        )
        .is_ok()
    );

    // veo operations name clauses
    let veo = model("vertex", "m", "veo", &["text-to-video"], json!({}));
    assert!(replies::job(&veo, "https://v.example", &json!({"name":"no-ops"})).is_err());
    assert!(
        replies::job(
            &veo,
            "https://v.example",
            &json!({"name":format!("projects/p/operations/{}", "a".repeat(520))})
        )
        .is_err()
    );
    assert!(
        replies::job(
            &veo,
            "https://v.example",
            &json!({"name":"projects/p/locations/l/operations/op-1"})
        )
        .is_ok()
    );

    // openrouter-video, higgsfield, surplus-video, surplus-music polling URLs
    let orv = model(
        "openrouter",
        "m",
        "openrouter-video",
        &["text-to-video"],
        json!({}),
    );
    assert!(
        replies::job(
            &orv,
            "https://openrouter.ai/api/v1",
            &json!({"id":"v1","polling_url":"https://openrouter.ai/api/v1/videos/v1"})
        )
        .is_ok()
    );
    assert!(
        replies::job(
            &orv,
            "https://openrouter.ai/api/v1",
            &json!({"id":"v1","polling_url":"https://evil.example/videos/v1"})
        )
        .is_err()
    );
    let hf = model(
        "higgsfield",
        "m",
        "higgsfield",
        &["text-to-video"],
        json!({}),
    );
    assert!(
        replies::job(
            &hf,
            "https://api.higgsfield.ai",
            &json!({"request_id":"r1","status_url":"https://api.higgsfield.ai/requests/r1/status"})
        )
        .is_ok()
    );
    let sv = model(
        "surplus",
        "m",
        "surplus-video",
        &["text-to-video"],
        json!({}),
    );
    assert!(
        replies::job(
            &sv,
            "https://api.surplus.ai",
            &json!({"id":"s1","poll_url":"https://api.surplus.ai/video/generations/s1"})
        )
        .is_ok()
    );
    let sm = model(
        "surplus",
        "m",
        "surplus-music",
        &["text-to-audio"],
        json!({}),
    );
    assert!(
        replies::job(
            &sm,
            "https://api.surplus.ai",
            &json!({"id":"m1","poll_url":"https://api.surplus.ai/music/generations/m1"})
        )
        .is_ok()
    );

    // gemini thought skip + inline_data/mime_type, openai is_image_safe: false, is_fallback: true, binary speech
    let gem = model("google", "m", "gemini-image", &["text-to-image"], json!({}));
    let b64 = png_data().split_once(";base64,").unwrap().1.to_owned();
    let gem_body = json!({
        "candidates":[{"content":{"parts":[
            {"thought":true},
            {"inline_data":{"data":b64,"mime_type":"image/png"}}
        ]}}]
    });
    assert!(
        replies::parse(
            &gem,
            "https://g.example",
            resp(serde_json::to_vec(&gem_body).unwrap()),
            1_000_000
        )
        .is_ok()
    );
    let oa = model("openai", "m", "openai-image", &["text-to-image"], json!({}));
    assert!(
        replies::parse(
            &oa,
            "https://api.openai.com",
            resp(serde_json::to_vec(&json!({"data":[{"is_image_safe":false}]})).unwrap()),
            1_000_000
        )
        .is_err()
    );
    assert!(
        replies::parse(
            &oa,
            "https://api.openai.com",
            resp(serde_json::to_vec(&json!({"is_fallback":true})).unwrap()),
            1_000_000
        )
        .is_err()
    );
    let oa_tts = model(
        "openai",
        "m",
        "openai-speech",
        &["text-to-audio"],
        json!({}),
    );
    assert!(
        replies::parse(
            &oa_tts,
            "https://api.openai.com",
            resp(b"RIFF0000WAVE".to_vec()),
            1_000_000
        )
        .is_ok()
    );
    let dv = model(
        "deepinfra",
        "m",
        "deep-video",
        &["text-to-video"],
        json!({}),
    );
    assert!(
        replies::parse(
            &dv,
            "https://api.deepinfra.com",
            resp(serde_json::to_vec(&json!({"video_url":"https://cdn.example/v.mp4"})).unwrap()),
            1_000_000
        )
        .is_ok()
    );
}

#[test]
fn deepinfra_wan_27_video_response_uses_documented_url() {
    let cat = crate::router::catalog::get().unwrap();
    let row = cat.model("deepinfra", "Wan-AI/Wan2.7-I2V").unwrap();
    let url = "https://example.invalid/clip.mp4";
    let reply = json!({"video_url":url,"request_id":"req1","inference_status":{"output_length":5}});
    let result = replies::parse(
        row,
        "https://api.deepinfra.com/v1",
        resp(reply.to_string().into_bytes()),
        1024,
    )
    .unwrap();
    let super::Outcome::Complete(items) = result else {
        panic!("expected a synchronous video result");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, crate::media::Kind::Video);
    assert_eq!(items[0].url, url);
    assert!(
        replies::parse(
            row,
            "https://api.deepinfra.com/v1",
            resp(json!({"request_id":"req1"}).to_string().into_bytes()),
            1024,
        )
        .is_err()
    );
}
