use super::{
    Operation,
    tests_prepare::{input_ref, model, png_data, prep, ref_item, req},
};
use crate::{
    compat::value::Value as CValue, compat::value::json as cjson, error::Result, media::Kind,
    media::fal::Reference, router::catalog::Model,
};
use serde_json::{Value, json};

fn call(
    m: &Model,
    mode: &str,
    prompt: Option<&str>,
    params: Value,
    refs: &[Reference],
    conn: &CValue,
) -> Result<Operation> {
    let input_refs = refs
        .iter()
        .map(|r| input_ref(r.kind, &r.role, "https://example.com/a.png"))
        .collect();
    prep(m, &req(mode, prompt, params, input_refs), refs, conn)
}

#[test]
fn shape_audio_runway_and_firefly_cover_every_clause() {
    let png = png_data();
    let img = ref_item(Kind::Image, "image", &png);
    let img2 = ref_item(Kind::Image, "reference", &png);
    let first = ref_item(Kind::Image, "first_frame", &png);
    let last = ref_item(Kind::Image, "last_frame", &png);
    let conn = cjson!({});

    // shape: tripo text & image (with/without prompt), meshy text, 1-ref, 2-ref
    let tripo = model(
        "tripo",
        "t1",
        "tripo",
        &["text-to-3d", "image-to-3d"],
        json!({"max_references":2}),
    );
    assert!(call(&tripo, "text-to-3d", Some("vase"), json!({}), &[], &conn).is_ok());
    assert!(
        call(
            &tripo,
            "image-to-3d",
            Some("no prompt"),
            json!({}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &tripo,
            "image-to-3d",
            None,
            json!({}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_ok()
    );

    let meshy = model(
        "meshy",
        "m1",
        "meshy",
        &["text-to-3d", "image-to-3d"],
        json!({"max_references":2}),
    );
    assert!(call(&meshy, "text-to-3d", Some("chair"), json!({}), &[], &conn).is_ok());
    assert!(
        call(
            &meshy,
            "image-to-3d",
            None,
            json!({}),
            std::slice::from_ref(&img),
            &conn
        )
        .is_ok()
    );
    assert!(
        call(
            &meshy,
            "image-to-3d",
            None,
            json!({}),
            &[img.clone(), img2],
            &conn
        )
        .is_ok()
    );

    // audio: stable-audio, surplus-music, grok-speech
    let sa = model(
        "stability",
        "s",
        "stable-audio",
        &["text-to-audio"],
        json!({}),
    );
    assert!(call(&sa, "text-to-audio", Some("rain"), json!({}), &[], &conn).is_ok());
    assert!(
        call(
            &sa,
            "text-to-audio",
            Some("rain"),
            json!({"output_format":"flac"}),
            &[],
            &conn
        )
        .is_err()
    );

    let sm = model(
        "surplus",
        "s",
        "surplus-music",
        &["text-to-audio"],
        json!({}),
    );
    assert!(call(&sm, "text-to-audio", Some("beat"), json!({}), &[], &conn).is_ok());

    let gs = model("grok", "g", "grok-speech", &["text-to-audio"], json!({}));
    assert!(call(&gs, "text-to-audio", Some("hi"), json!({}), &[], &conn).is_err());
    assert!(
        call(
            &gs,
            "text-to-audio",
            Some("hi"),
            json!({"language":"en"}),
            &[],
            &conn
        )
        .is_ok()
    );

    // runway text & image-to-video + invalid ratio + long prompt error
    let rw = model(
        "runway",
        "gen4",
        "runway",
        &["text-to-video", "image-to-video"],
        json!({"max_references":1,"ratios":["1280:720","720:1280","1104:832"]}),
    );
    assert!(
        call(
            &rw,
            "text-to-video",
            Some("waves"),
            json!({"duration":5,"ratio":"1280:720"}),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        call(
            &rw,
            "text-to-video",
            Some("waves"),
            json!({"duration":5,"ratio":"1104:832"}),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &rw,
            "image-to-video",
            Some("waves"),
            json!({"duration":5,"ratio":"1104:832"}),
            std::slice::from_ref(&first),
            &conn
        )
        .is_ok()
    );
    assert!(
        call(
            &rw,
            "text-to-video",
            Some(&"a".repeat(1200)),
            json!({"duration":5,"ratio":"1280:720"}),
            &[],
            &conn
        )
        .is_err()
    );

    // firefly-video valid/invalid size, seed, first+last frames
    let ff = model(
        "adobe",
        "f1",
        "firefly-video",
        &["text-to-video", "image-to-video"],
        json!({"max_references":2}),
    );
    assert!(
        call(
            &ff,
            "text-to-video",
            Some("sky"),
            json!({"size":"1280x720","seed":7}),
            &[],
            &conn
        )
        .is_ok()
    );
    assert!(
        call(
            &ff,
            "text-to-video",
            Some("sky"),
            json!({"size":"bad"}),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ff,
            "text-to-video",
            Some("sky"),
            json!({"size":"999x999"}),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &ff,
            "image-to-video",
            Some("sky"),
            json!({}),
            &[first, last],
            &conn
        )
        .is_ok()
    );
}

#[test]
fn extended_audio_veo_and_gflow_prepare_cover_branches() {
    let conn = cjson!({});
    let vconn = cjson!({"projectId": "proj", "location": "us-central1"});

    let gs = model(
        "google",
        "gemini-3.8-flash-tts",
        "gemini-speech",
        &["text-to-audio"],
        json!({}),
    );
    let op = call(
        &gs,
        "text-to-audio",
        Some("hello"),
        json!({"voice":"Puck","language_code":"en-US"}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(op.path, "models/gemini-3.8-flash-tts:generateContent");
    assert_eq!(
        op.data["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"],
        "Puck"
    );

    let vs = model(
        "vertex",
        "gemini-2.5-flash-preview-tts",
        "gemini-speech",
        &["text-to-audio"],
        json!({}),
    );
    let vop = call(&vs, "text-to-audio", Some("hello"), json!({}), &[], &vconn).unwrap();
    assert!(vop.path.contains("projects/proj/locations/us-central1/publishers/google/models/gemini-2.5-flash-preview-tts:generateContent"));

    let gm = model(
        "google",
        "lyria-3-pro-preview",
        "gemini-music",
        &["text-to-audio"],
        json!({}),
    );
    assert_eq!(
        call(&gm, "text-to-audio", Some("jazz"), json!({}), &[], &conn)
            .unwrap()
            .path,
        "models/lyria-3-pro-preview:generateContent"
    );
    assert!(
        call(
            &gm,
            "text-to-audio",
            Some("jazz"),
            json!({"seed":1}),
            &[],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &gm,
            "text-to-audio",
            Some("jazz"),
            json!({"negative_prompt":"noise"}),
            &[],
            &conn
        )
        .is_err()
    );

    let vm = model(
        "vertex",
        "lyria-002",
        "gemini-music",
        &["text-to-audio"],
        json!({}),
    );
    let vmop = call(
        &vm,
        "text-to-audio",
        Some("jazz"),
        json!({"negative_prompt":"noise","seed":7}),
        &[],
        &vconn,
    )
    .unwrap();
    assert!(vmop.path.ends_with(":predict"));
    assert_eq!(vmop.data["instances"][0]["negative_prompt"], "noise");

    let oa = model(
        "openai",
        "gpt-audio-1.5",
        "openai-audio",
        &["text-to-audio"],
        json!({}),
    );
    let oop = call(
        &oa,
        "text-to-audio",
        Some("hi"),
        json!({"voice":"nova","response_format":"mp3","instructions":"warm"}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(oop.path, "chat/completions");
    assert_eq!(oop.data["audio"]["format"], "mp3");
    assert_eq!(oop.data["messages"].as_array().unwrap().len(), 2);
    assert!(
        call(
            &oa,
            "text-to-audio",
            Some("hi"),
            json!({"response_format":"png"}),
            &[],
            &conn
        )
        .is_err()
    );

    let ts = model(
        "together",
        "hexgrad/Kokoro-82M",
        "together-speech",
        &["text-to-audio"],
        json!({}),
    );
    assert_eq!(
        call(&ts, "text-to-audio", Some("hi"), json!({}), &[], &conn)
            .unwrap()
            .path,
        "audio/speech"
    );

    let qs = model(
        "qwen",
        "qwen-tts",
        "qwen-speech",
        &["text-to-audio"],
        json!({}),
    );
    assert_eq!(
        call(&qs, "text-to-audio", Some("hi"), json!({}), &[], &conn)
            .unwrap()
            .path,
        "services/aigc/multimodal-generation/generation"
    );
    let ts_other = model(
        "together",
        "cartesia/sonic-2",
        "together-speech",
        &["text-to-audio"],
        json!({}),
    );
    assert!(
        call(
            &ts_other,
            "text-to-audio",
            Some("hi"),
            json!({}),
            &[],
            &conn
        )
        .is_err()
    );
    let cosy = model(
        "qwen",
        "cosyvoice-v3.5-flash",
        "qwen-speech",
        &["text-to-audio"],
        json!({}),
    );
    assert!(call(&cosy, "text-to-audio", Some("hi"), json!({}), &[], &conn).is_err());
    let cosy_ok = call(
        &cosy,
        "text-to-audio",
        Some("hi"),
        json!({"voice":"longxiaochun","speed":1.2,"response_format":"mp3"}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(cosy_ok.path, "services/audio/tts/SpeechSynthesizer");
    assert_eq!(cosy_ok.data["input"]["rate"], json!(1.2));

    let es = model(
        "elevenlabs",
        "eleven_text_to_sound_v3",
        "eleven-sfx",
        &["text-to-audio"],
        json!({}),
    );
    assert_eq!(
        call(
            &es,
            "text-to-audio",
            Some("thunder"),
            json!({"duration_seconds":4}),
            &[],
            &conn
        )
        .unwrap()
        .path,
        "sound-generation"
    );

    let em = model(
        "elevenlabs",
        "music_v2_5",
        "eleven-music",
        &["text-to-audio"],
        json!({}),
    );
    let emop = call(
        &em,
        "text-to-audio",
        Some("ambient"),
        json!({"duration_seconds":10}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(emop.path, "music");
    assert_eq!(emop.data["music_length_ms"], 10_000);

    let gv = model(
        "google",
        "veo-3.1-generate-preview",
        "veo",
        &["text-to-video"],
        json!({}),
    );
    assert_eq!(
        call(
            &gv,
            "text-to-video",
            Some("waves"),
            json!({"duration":6}),
            &[],
            &conn
        )
        .unwrap()
        .path,
        "models/veo-3.1-generate-preview:predictLongRunning"
    );

    let gf_i = model(
        "flow",
        "nano-banana-2",
        "gflow",
        &["text-to-image"],
        json!({}),
    );
    assert_eq!(
        call(
            &gf_i,
            "text-to-image",
            Some("cat"),
            json!({"aspect_ratio":"16:9"}),
            &[],
            &conn
        )
        .unwrap()
        .path,
        "gflow-cli"
    );
    let gf_v = model(
        "flow",
        "veo-lite",
        "gflow",
        &["text-to-video", "image-to-video"],
        json!({}),
    );
    assert_eq!(
        call(&gf_v, "text-to-video", Some("cat"), json!({}), &[], &conn)
            .unwrap()
            .path,
        "gflow-cli"
    );
    assert!(call(&gf_i, "text-to-image", None, json!({}), &[], &conn).is_err());
    let gf_first = ref_item(Kind::Image, "first_frame", "data:image/png;base64,AA==");
    let gf_last = ref_item(Kind::Image, "last_frame", "data:image/png;base64,BB==");
    let gf_bad_role = ref_item(Kind::Image, "mask", "data:image/png;base64,CC==");
    let gf_aud = ref_item(Kind::Audio, "audio", "data:audio/wav;base64,UklGRg==");
    let gf_ok = call(
        &gf_v,
        "image-to-video",
        Some("cat"),
        json!({"duration": 6}),
        &[gf_last.clone(), gf_first.clone()],
        &conn,
    )
    .unwrap();
    let ordered = gf_ok.data()["references"].as_array().unwrap();
    assert_eq!(ordered[0], gf_first.url);
    assert_eq!(ordered[1], gf_last.url);
    assert!(
        call(
            &gf_v,
            "image-to-video",
            Some("cat"),
            json!({}),
            &[gf_aud],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &gf_v,
            "image-to-video",
            Some("cat"),
            json!({}),
            std::slice::from_ref(&gf_last),
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &gf_v,
            "image-to-video",
            Some("cat"),
            json!({}),
            &[gf_bad_role],
            &conn
        )
        .is_err()
    );
    assert!(
        call(
            &gf_v,
            "image-to-video",
            Some("cat"),
            json!({}),
            &[gf_first.clone(), gf_first.clone(), gf_last],
            &conn
        )
        .is_err()
    );

    let oa = model(
        "openai",
        "gpt-audio-1.5",
        "openai-audio",
        &["text-to-audio"],
        json!({}),
    );
    let odef = call(&oa, "text-to-audio", Some("hi"), json!({}), &[], &conn).unwrap();
    assert_eq!(odef.data["audio"]["voice"], "alloy");
    assert_eq!(odef.data["audio"]["format"], "wav");
    assert_eq!(
        call(
            &oa,
            "text-to-audio",
            Some("hi"),
            json!({"format":"flac"}),
            &[],
            &conn
        )
        .unwrap()
        .data["audio"]["format"],
        "flac"
    );

    let ts = model(
        "together",
        "hexgrad/Kokoro-82M",
        "together-speech",
        &["text-to-audio"],
        json!({}),
    );
    let ts2 = call(
        &ts,
        "text-to-audio",
        Some("hi"),
        json!({"voice":"v1","response_format":"mp3"}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(ts2.data["voice"], "v1");
    assert_eq!(ts2.data["response_format"], "mp3");

    let qs = model(
        "qwen",
        "qwen-tts",
        "qwen-speech",
        &["text-to-audio"],
        json!({}),
    );
    let qs2 = call(
        &qs,
        "text-to-audio",
        Some("hi"),
        json!({"voice":"Chelsie","response_format":"flac"}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(qs2.data["input"]["voice"], "Chelsie");
    assert_eq!(qs2.data["input"]["text"], "hi");
    assert_eq!(qs2.data["input"]["format"], "flac");

    let es = model(
        "elevenlabs",
        "eleven_text_to_sound_v3",
        "eleven-sfx",
        &["text-to-audio"],
        json!({}),
    );
    assert!(
        call(&es, "text-to-audio", Some("thunder"), json!({}), &[], &conn)
            .unwrap()
            .data
            .get("duration_seconds")
            .is_none()
    );
    assert_eq!(
        call(
            &es,
            "text-to-audio",
            Some("thunder"),
            json!({"duration":5}),
            &[],
            &conn
        )
        .unwrap()
        .data["duration_seconds"],
        5
    );

    let em = model(
        "elevenlabs",
        "music_v2_5",
        "eleven-music",
        &["text-to-audio"],
        json!({}),
    );
    assert!(
        call(&em, "text-to-audio", Some("ambient"), json!({}), &[], &conn)
            .unwrap()
            .data
            .get("music_length_ms")
            .is_none()
    );
    assert_eq!(
        call(
            &em,
            "text-to-audio",
            Some("ambient"),
            json!({"duration":5}),
            &[],
            &conn
        )
        .unwrap()
        .data["music_length_ms"],
        5_000
    );
}

#[test]
fn meshy_75_catalog_model_pins_geometry_and_texture_without_model_override() {
    let catalog = crate::router::catalog::get().unwrap();
    let row = catalog.model("meshy", "meshy-7.5").unwrap();
    let conn = cjson!({});
    let text = call(row, "text-to-3d", Some("chair"), json!({}), &[], &conn).unwrap();
    assert_eq!(text.path, "text-to-3d");
    assert_eq!(
        text.data(),
        &json!({"prompt":"chair","ai_model":"meshy-7.5","should_texture":true,
            "texture_model":"meshy-7","target_formats":["glb"]})
    );
    let raw = call(
        row,
        "text-to-3d",
        Some("chair"),
        json!({"should_texture":false}),
        &[],
        &conn,
    )
    .unwrap();
    assert_eq!(raw.data()["ai_model"], "meshy-7.5");
    assert_eq!(raw.data()["should_texture"], false);
    assert!(raw.data().get("texture_model").is_none());
    let images = [
        ref_item(Kind::Image, "image", "https://example.com/front.png"),
        ref_item(Kind::Image, "reference", "https://example.com/back.png"),
    ];
    let single = call(
        row,
        "image-to-3d",
        None,
        json!({"enable_pbr":true}),
        &images[..1],
        &conn,
    )
    .unwrap();
    assert_eq!(single.path, "image-to-3d");
    assert_eq!(single.data()["image_url"], images[0].url);
    assert_eq!(single.data()["texture_model"], "meshy-7");
    assert_eq!(single.data()["enable_pbr"], true);
    let multi = call(row, "image-to-3d", None, json!({}), &images, &conn).unwrap();
    assert_eq!(multi.path, "multi-image-to-3d");
    assert_eq!(multi.data()["ai_model"], "meshy-7.5");
    assert_eq!(
        multi.data()["image_urls"],
        json!(["https://example.com/front.png", "https://example.com/back.png"])
    );
    for bad in [
        json!({"ai_model":"meshy-7.1"}),
        json!({"target_polycount":4000}),
        json!({"topology":"quad"}),
        json!({"should_texture":false,"enable_pbr":true}),
    ] {
        assert!(call(row, "text-to-3d", Some("chair"), bad, &[], &conn).is_err());
    }
    assert!(call(row, "text-to-3d", Some(&"a".repeat(801)), json!({}), &[], &conn).is_err());
    let too_many: [Reference; 5] = std::array::from_fn(|_| images[0].clone());
    assert!(call(row, "image-to-3d", None, json!({}), &too_many, &conn).is_err());
}
