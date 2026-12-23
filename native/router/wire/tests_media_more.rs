use super::tests_prepare::{input_ref, model, png_data, prep, ref_item, req};
use crate::{compat::value::json as cjson, media::Kind};
use serde_json::json;

#[test]
fn kling_higgsfield_openrouter_veo_grok_branches() {
    let png = png_data();
    let img0 = ref_item(Kind::Image, "first_frame", &png);
    let last = ref_item(Kind::Image, "last_frame", &png);
    let ref_img = ref_item(Kind::Image, "reference", &png);
    let conn = cjson!({"projectId":"proj-1","location":"us-central1"});

    // kling error paths: non-int duration, bad prompt_mode, duplicate first_frame, last_frame first, long prompt
    let kl = model(
        "kling",
        "kling-4.5-preview",
        "kling",
        &["text-to-video", "image-to-video"],
        json!({"max_references":2}),
    );
    assert!(
        prep(
            &kl,
            &req("text-to-video", Some("hi"), json!({"duration":5.5}), vec![]),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &kl,
            &req(
                "text-to-video",
                Some("hi"),
                json!({"duration":5,"prompt_mode":"bad"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );
    let long = "a".repeat(53000);
    assert!(
        prep(
            &kl,
            &req("text-to-video", Some(&long), json!({"duration":5}), vec![]),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &kl,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5}),
                vec![
                    input_ref(Kind::Image, "first_frame", &png),
                    input_ref(Kind::Image, "first_frame", &png)
                ]
            ),
            &[img0.clone(), img0.clone()],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &kl,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5}),
                vec![input_ref(Kind::Image, "last_frame", &png)]
            ),
            std::slice::from_ref(&last),
            &conn
        )
        .is_err()
    );
    let kd = model(
        "kling",
        "kling-draft",
        "kling-draft",
        &["video-to-video"],
        json!({}),
    );
    assert!(
        prep(
            &kd,
            &req(
                "video-to-video",
                None,
                json!({"draft_id":"d1"}),
                vec![input_ref(Kind::Image, "image", &png)]
            ),
            std::slice::from_ref(&img0),
            &conn
        )
        .is_err()
    );

    // higgsfield zero/out-of-range markers
    let hf = model(
        "higgsfield",
        "h",
        "higgsfield",
        &["image-to-video"],
        json!({"max_references":4}),
    );
    let hi = input_ref(Kind::Image, "image", "https://example.com/a.png");
    let hr = ref_item(Kind::Image, "image", "https://example.com/a.png");
    assert!(
        prep(
            &hf,
            &req(
                "image-to-video",
                Some("<<<image_0>>>"),
                json!({"duration":5}),
                vec![hi.clone()]
            ),
            std::slice::from_ref(&hr),
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &hf,
            &req(
                "image-to-video",
                Some("<<<video_2>>>"),
                json!({"duration":5}),
                vec![hi]
            ),
            std::slice::from_ref(&hr),
            &conn
        )
        .is_err()
    );

    // openrouter-video unsupported controls & frame roles
    let orv = model(
        "openrouter",
        "o",
        "openrouter-video",
        &["image-to-video", "text-to-video"],
        json!({"durations":[5],"max_references":2}),
    );
    assert!(
        prep(
            &orv,
            &req(
                "text-to-video",
                Some("hi"),
                json!({"duration":5,"generate_audio":true}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &orv,
            &req(
                "text-to-video",
                Some("hi"),
                json!({"duration":5,"resolution":"720p"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &orv,
            &req(
                "text-to-video",
                Some("hi"),
                json!({"duration":5,"aspect_ratio":"16:9"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &orv,
            &req(
                "text-to-video",
                Some("hi"),
                json!({"duration":5,"size":"1280x720"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );
    let orv2 = model(
        "openrouter",
        "o",
        "openrouter-video",
        &["image-to-video"],
        json!({"durations":[5],"frames":["first_frame","last_frame"],"inputs":[{"type":"image"}],"max_references":3}),
    );
    assert!(
        prep(
            &orv2,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5}),
                vec![
                    input_ref(Kind::Image, "first_frame", &png),
                    input_ref(Kind::Image, "last_frame", &png)
                ]
            ),
            &[img0.clone(), last.clone()],
            &conn
        )
        .is_ok()
    );

    // veo subject refs vs frames, bad mime, fast model rejection
    let veo = model(
        "vertex",
        "veo-3.1-generate-001",
        "veo",
        &["image-to-video", "text-to-video"],
        json!({"max_references":3}),
    );
    assert!(
        prep(
            &veo,
            &req(
                "text-to-video",
                Some("hi"),
                json!({"duration":8,"aspect_ratio":"16:9","generate_audio":true}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &veo,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":8}),
                vec![input_ref(Kind::Image, "reference", &png)]
            ),
            std::slice::from_ref(&ref_img),
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &veo,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5}),
                vec![input_ref(Kind::Image, "reference", &png)]
            ),
            std::slice::from_ref(&ref_img),
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &veo,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":8}),
                vec![
                    input_ref(Kind::Image, "first_frame", &png),
                    input_ref(Kind::Image, "last_frame", &png)
                ]
            ),
            &[img0.clone(), last.clone()],
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &veo,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":8}),
                vec![input_ref(
                    Kind::Image,
                    "first_frame",
                    "https://example.com/a.webp"
                )]
            ),
            &[ref_item(
                Kind::Image,
                "first_frame",
                "https://example.com/a.webp"
            )],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &veo,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":8}),
                vec![
                    input_ref(Kind::Image, "reference", &png),
                    input_ref(Kind::Image, "first_frame", &png)
                ]
            ),
            &[ref_img.clone(), img0.clone()],
            &conn
        )
        .is_err()
    );

    // grok-edit extend/errors + grok-video refs/frames/1080p guard
    let ge = model(
        "xai",
        "ge",
        "grok-edit",
        &["video-to-video"],
        json!({"max_references":1}),
    );
    let vr = ref_item(Kind::Video, "video", "https://example.com/v.mp4");
    let vi = input_ref(Kind::Video, "video", "https://example.com/v.mp4");
    assert_eq!(
        prep(
            &ge,
            &req(
                "video-to-video",
                Some("ext"),
                json!({"operation":"extend","duration":5}),
                vec![vi.clone()]
            ),
            std::slice::from_ref(&vr),
            &conn
        )
        .unwrap()
        .path,
        "videos/extensions"
    );
    assert!(
        prep(
            &ge,
            &req(
                "video-to-video",
                Some("ext"),
                json!({"operation":"extend","duration":1}),
                vec![vi.clone()]
            ),
            std::slice::from_ref(&vr),
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &ge,
            &req(
                "video-to-video",
                Some("edit"),
                json!({"operation":"edit","duration":5}),
                vec![vi.clone()]
            ),
            std::slice::from_ref(&vr),
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &ge,
            &req(
                "video-to-video",
                Some("bad"),
                json!({"operation":"bad"}),
                vec![vi]
            ),
            std::slice::from_ref(&vr),
            &conn
        )
        .is_err()
    );

    let gv = model(
        "xai",
        "gv",
        "grok-video",
        &["image-to-video"],
        json!({"max_references":2}),
    );
    assert!(
        prep(
            &gv,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5,"resolution":"720p"}),
                vec![input_ref(Kind::Image, "reference", &png)]
            ),
            std::slice::from_ref(&ref_img),
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &gv,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5,"resolution":"1080p"}),
                vec![input_ref(Kind::Image, "reference", &png)]
            ),
            std::slice::from_ref(&ref_img),
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &gv,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5}),
                vec![
                    input_ref(Kind::Image, "first_frame", &png),
                    input_ref(Kind::Image, "last_frame", &png)
                ]
            ),
            &[img0, last],
            &conn
        )
        .is_ok()
    );
}

#[test]
fn remaining_video_and_audio_engines_branches() {
    let png = png_data();
    let img0 = ref_item(Kind::Image, "first_frame", &png);
    let aud = ref_item(Kind::Audio, "audio", "https://example.com/a.mp3");
    let conn = cjson!({});

    // pixai-video rejects uploaded frames
    let pv = model("pixai", "p", "pixai-video", &["image-to-video"], json!({}));
    assert!(
        prep(
            &pv,
            &req(
                "image-to-video",
                Some("pan"),
                json!({"firstFrameMediaId":"m1","duration":5}),
                vec![input_ref(Kind::Image, "first_frame", &png)]
            ),
            std::slice::from_ref(&img0),
            &conn
        )
        .is_err()
    );

    // venice-video text-to-video & audio ref
    let vv = model(
        "venice",
        "v",
        "venice-video",
        &["text-to-video", "image-to-video"],
        json!({"audio_input":true,"max_references":2}),
    );
    assert!(
        prep(
            &vv,
            &req(
                "text-to-video",
                Some("pan"),
                json!({"duration":5,"resolution":"720p"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &vv,
            &req(
                "image-to-video",
                Some("pan"),
                json!({"duration":5,"resolution":"720p"}),
                vec![
                    input_ref(Kind::Image, "first_frame", &png),
                    input_ref(Kind::Audio, "audio", "https://example.com/a.mp3")
                ]
            ),
            &[img0.clone(), aud],
            &conn
        )
        .is_ok()
    );

    // meta-video text & image, bfl-video text & first+last, surplus-video text, firefly-video text & non-https error
    let mv = model(
        "meta",
        "mv",
        "meta-video",
        &["text-to-video", "image-to-video"],
        json!({"max_references":2}),
    );
    assert!(
        prep(
            &mv,
            &req("text-to-video", Some("hi"), json!({"duration":5}), vec![]),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &mv,
            &req(
                "image-to-video",
                Some("hi"),
                json!({"duration":5}),
                vec![input_ref(Kind::Image, "image", &png)]
            ),
            &[ref_item(Kind::Image, "image", &png)],
            &conn
        )
        .is_ok()
    );

    let bv = model(
        "bfl",
        "b",
        "bfl-video",
        &["text-to-video", "image-to-video"],
        json!({"max_references":2}),
    );
    assert!(
        prep(
            &bv,
            &req("text-to-video", Some("hi"), json!({}), vec![]),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &bv,
            &req(
                "image-to-video",
                Some("hi"),
                json!({}),
                vec![input_ref(Kind::Image, "first_frame", &png)]
            ),
            std::slice::from_ref(&img0),
            &conn
        )
        .is_ok()
    );
    let r_ref = ref_item(Kind::Image, "reference", &png);
    assert!(
        prep(
            &bv,
            &req(
                "image-to-video",
                Some("hi"),
                json!({}),
                vec![
                    input_ref(Kind::Image, "reference", &png),
                    input_ref(Kind::Image, "reference", &png)
                ]
            ),
            &[r_ref.clone(), r_ref],
            &conn
        )
        .is_ok()
    );

    let sv = model(
        "surplus",
        "s",
        "surplus-video",
        &["text-to-video"],
        json!({}),
    );
    assert!(
        prep(
            &sv,
            &req("text-to-video", Some("hi"), json!({}), vec![]),
            &[],
            &conn
        )
        .is_ok()
    );

    let fv = model(
        "adobe",
        "f",
        "firefly-video",
        &["text-to-video", "image-to-video"],
        json!({"max_references":2}),
    );
    assert!(
        prep(
            &fv,
            &req("text-to-video", Some("hi"), json!({}), vec![]),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        prep(
            &fv,
            &req(
                "image-to-video",
                Some("hi"),
                json!({}),
                vec![input_ref(Kind::Image, "first_frame", &png)]
            ),
            std::slice::from_ref(&img0),
            &conn
        )
        .is_err()
    );

    // audio engines: extra fields & missing required fields
    let oa = model(
        "openai",
        "tts-1",
        "openai-speech",
        &["text-to-audio"],
        json!({}),
    );
    assert!(
        prep(
            &oa,
            &req("text-to-audio", Some("hi"), json!({}), vec![]),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        prep(
            &oa,
            &req(
                "text-to-audio",
                Some("hi"),
                json!({"voice":"alloy","speed":1.2,"instructions":"calm","response_format":"mp3"}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_ok()
    );

    let el = model("elevenlabs", "e", "eleven", &["text-to-audio"], json!({}));
    assert!(prep(&el, &req("text-to-audio", Some("hi"), json!({"voice_id":"v1","stability":0.4,"similarity_boost":0.8,"style":0.2,"use_speaker_boost":true}), vec![]), &[], &conn).is_ok());

    let vm = model(
        "venice",
        "m",
        "venice-music",
        &["text-to-audio"],
        json!({"lyrics":true,"instrumental":true}),
    );
    assert!(
        prep(
            &vm,
            &req(
                "text-to-audio",
                Some("jazz"),
                json!({"duration_seconds":10,"lyrics_prompt":"doo","force_instrumental":false}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_ok()
    );
    let vm_no = model(
        "venice",
        "m",
        "venice-music",
        &["text-to-audio"],
        json!({"lyrics_required":true}),
    );
    assert!(
        prep(
            &vm_no,
            &req(
                "text-to-audio",
                Some("jazz"),
                json!({"force_instrumental":true}),
                vec![]
            ),
            &[],
            &conn
        )
        .is_err()
    );

    for eng in ["surplus-speech", "venice-speech", "deep-speech"] {
        let m = model("p", "m", eng, &["text-to-audio"], json!({}));
        assert!(
            prep(
                &m,
                &req(
                    "text-to-audio",
                    Some("hello"),
                    json!({"voice":"v1"}),
                    vec![]
                ),
                &[],
                &conn
            )
            .is_ok(),
            "{eng}"
        );
    }
}
