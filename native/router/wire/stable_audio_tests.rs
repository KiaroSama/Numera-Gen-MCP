use super::{
    Outcome, replies,
    tests_prepare::{prep, req},
};
use crate::{
    compat::value::json as cjson, http::api::ApiResponse, media::Kind, router::catalog,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;

#[test]
fn stable_audio_25_pins_the_model_and_uses_documented_controls() {
    let cat = catalog::get().unwrap();
    let row = cat.model("stability", "stable-audio-2.5").unwrap();
    assert_eq!(row.modes, vec!["text-to-audio".to_owned()]);
    let conn = cjson!({});
    let run = |params| {
        let request = req("text-to-audio", Some("Short ambient sound"), params, vec![]);
        prep(row, &request, &[], &conn)
    };
    let op =
        run(json!({"duration":190,"steps":4,"seed":4294967294_u64,"output_format":"mp3"})).unwrap();
    assert_eq!(op.path, "v2beta/audio/stable-audio-2/text-to-audio");
    assert!(op.multipart);
    assert_eq!(op.headers["Accept"], "audio/*");
    assert!(op.files.is_empty());
    assert_eq!(
        op.data,
        json!({
            "model":"stable-audio-2.5","prompt":"Short ambient sound",
            "duration":190,"steps":4,"seed":4294967294_u64,"output_format":"mp3"
        })
    );
    assert_eq!(run(json!({})).unwrap().data["output_format"], "wav");
    assert!(run(json!({"duration":1,"steps":8,"seed":0,"output_format":"wav"})).is_ok());
    for invalid in [
        json!({"duration":0}),
        json!({"duration":191}),
        json!({"duration":"5s"}),
        json!({"seed":4294967295_u64}),
        json!({"steps":3}),
        json!({"steps":9}),
        json!({"output_format":"flac"}),
        json!({"model":"stable-audio-2"}),
        json!({"negative_prompt":"noise"}),
        json!({"n":2}),
    ] {
        assert!(run(invalid).is_err());
    }
    let legacy = cat.model("stability", "stable-audio-2").unwrap();
    let request = req("text-to-audio", Some("Rain"), json!({}), vec![]);
    let previous = prep(legacy, &request, &[], &conn).unwrap();
    assert_eq!(previous.path, op.path);
    assert_eq!(previous.data["output_format"], "wav");
    assert!(previous.data.get("model").is_none());
}

#[test]
fn stable_audio_25_has_no_pending_or_undocumented_output_contract() {
    let row = catalog::get()
        .unwrap()
        .model("stability", "stable-audio-2.5")
        .unwrap();
    let parse = |status, mime: &str, body: Vec<u8>| {
        replies::parse(
            row,
            "https://api.stability.ai",
            ApiResponse {
                status,
                mime: mime.into(),
                bytes: body,
                request_id: None,
            },
            4096,
        )
    };
    // One synthetic silent PCM sample, with a complete WAV container.
    let wav = b"RIFF\x26\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x02\x00\x00\x00\x00\x00";
    let Outcome::Complete(items) = parse(200, "audio/wav", wav.to_vec()).unwrap() else {
        panic!("Synchronous audio response should complete");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, Kind::Audio);
    assert_eq!(
        STANDARD
            .decode(items[0].url.strip_prefix("data:audio/wav;base64,").unwrap())
            .unwrap(),
        wav
    );
    assert!(parse(202, "audio/wav", wav.to_vec()).is_err());
    assert!(parse(200, "application/json", br#"{"id":"unexpected-job"}"#.to_vec()).is_err());
    assert!(parse(200, "audio/wav", b"not audio".to_vec()).is_err());
    assert!(parse(200, "audio/flac", b"fLaC".to_vec()).is_err());
    assert!(parse(200, "audio/wav", b"RIFF0000WEBP".to_vec()).is_err());
}
