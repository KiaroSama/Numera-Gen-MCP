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
