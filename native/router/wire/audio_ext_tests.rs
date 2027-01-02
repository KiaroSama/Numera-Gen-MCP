use super::*;
use crate::{
    compat::value::Value as ConfigValue, media::fal::Reference,
    services::media_request::Request as WireReq,
};

fn mk_model(provider: &str, id: &str, engine: &str) -> Model {
    Model {
        provider: provider.into(),
        id: id.into(),
        name: id.into(),
        modes: vec!["text-to-audio".into()],
        engine: engine.into(),
        limits: json!({}),
        note: None,
    }
}

fn mk_req(prompt: &str) -> WireReq {
    WireReq {
        request_id: None,
        connection: Some("c".into()),
        model: None,
        mode: "text-to-audio".into(),
        prompt: Some(prompt.into()),
        parameters: json!({}),
        references: Vec::new(),
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    }
}

#[test]
fn together_qwen3_tts_uses_hosted_voice_contract() {
    let catalog = crate::router::catalog::get().unwrap();
    let row = catalog.model("together", "Qwen/Qwen3-TTS-12Hz-1.7B").unwrap();
    let conn = ConfigValue::from_serde(&json!({})).unwrap();
    let req = mk_req("Hello world");
    let run = |params: Value| {
        Input {
            model: row,
            request: &req,
            refs: &[],
            parameters: &params,
            connection: &conn,
        }
        .prepare()
    };
    let voices = [
        "vivian", "serena", "uncle_fu", "dylan", "eric", "ryan", "aiden", "ono_anna", "sohee",
    ];
    assert_eq!(row.limits["voices"], json!(voices));
    let default = run(json!({})).unwrap();
    assert_eq!(default.path, "audio/speech");
    assert_eq!(default.data()["model"], row.id);
    assert_eq!(default.data()["voice"], "ryan");
    assert_eq!(default.data()["input"], "Hello world");
    assert_eq!(default.data()["response_format"], "wav");
    for voice in voices {
        assert_eq!(run(json!({"voice": voice})).unwrap().data()["voice"], voice);
    }
    for voice in [
        json!("Cherry"),
        json!("RYAN"),
        json!("bogus"),
        Value::Null,
        json!(""),
        json!(3),
    ] {
        assert!(run(json!({"voice": voice})).is_err());
        let params = json!({"voice": voice});
        assert!(prepare_audio(&Input {
            model: row,
            request: &req,
            refs: &[],
            parameters: &params,
            connection: &conn,
        })
        .is_err());
    }
}

#[test]
fn prepare_audio_covers_gemini_openai_together_eleven_and_qwen_branches() {
    let conn = ConfigValue::from_serde(&json!({"projectId": "proj-1", "location": "us-central1"}))
        .unwrap();
    let req = mk_req("Hello world");

    // Gemini speech multi-speaker validation & valid path + language_code.
    let g_tts = mk_model("google", "gemini-2.5-flash-preview-tts", "gemini-speech");
    let run = |model: &Model, params: Value, refs: &[Reference]| {
        prepare_audio(&Input {
            model,
            request: &req,
            refs,
            parameters: &params,
            connection: &conn,
        })
    };
    assert!(run(&g_tts, json!({"speakers": "bad"}), &[]).is_err());
    assert!(
        run(
            &g_tts,
            json!({"speakers": [{"speaker": "A", "voice": "Kore"}]}),
            &[]
        )
        .is_err()
    );
    let nine: Vec<_> = (0..9)
        .map(|i| json!({"speaker": format!("S{i}"), "voice": "Kore"}))
        .collect();
    assert!(run(&g_tts, json!({"speakers": nine}), &[]).is_err());
    assert!(
        run(
            &g_tts,
            json!({"speakers": [{"speaker": " ", "voice": "Kore"}, {"speaker": "B", "voice": "Puck"}]}),
            &[]
        )
        .is_err()
    );
    assert!(
        run(
            &g_tts,
            json!({"speakers": [{"speaker": "A", "voice": ""}, {"speaker": "B", "voice": "Puck"}]}),
            &[]
        )
        .is_err()
    );
    assert!(
        run(
            &g_tts,
            json!({"speakers": [{"speaker": "Host", "voice": "Kore"}, {"speaker": "host", "voice": "Puck"}]}),
            &[]
        )
        .is_err()
    );
    let ok_multi = run(
        &g_tts,
        json!({
            "language_code": "en-US",
            "speakers": [{"speaker": "A", "voice": "Kore"}, {"speaker": "B", "voice": "Puck"}]
        }),
        &[],
    )
    .unwrap();
    assert_eq!(
        ok_multi.data()["generationConfig"]["speechConfig"]["languageCode"],
        "en-US"
    );

    // Gemini music: Vertex vs direct, thought_signature, lyria-4 audio ref, wav format.
    let v_music = mk_model("vertex", "lyria-002", "gemini-music");
    let vm = run(
        &v_music,
        json!({"negative_prompt": "noise", "seed": 7}),
        &[],
    )
    .unwrap();
    assert_eq!(vm.data()["instances"][0]["negative_prompt"], "noise");
    assert_eq!(vm.data()["parameters"]["seed"], 7);

    let g_clip = mk_model("google", "lyria-3-clip-preview", "gemini-music");
    assert!(run(&g_clip, json!({"seed": 1}), &[]).is_err());
    assert!(run(&g_clip, json!({"thought_signature": "sig"}), &[]).is_err());
    assert!(run(&g_clip, json!({"output_format": "wav"}), &[]).is_err());
    assert!(run(&g_clip, json!({"output_format": "ogg"}), &[]).is_err());
    assert!(run(&g_clip, json!({}), &[]).is_ok());

    let g_lyria4 = mk_model("google", "lyria-4", "gemini-music");
    let ok_wav_ref = [Reference {
        kind: Kind::Audio,
        role: "audio".into(),
        url: "data:audio/wav;base64,UklGRg==".into(),
    }];
    let l4 = run(
        &g_lyria4,
        json!({"thought_signature": "sig1", "output_format": "wav"}),
        &ok_wav_ref,
    )
    .unwrap();
    assert_eq!(
        l4.data()["contents"][0]["parts"][0]["thoughtSignature"],
        "sig1"
    );
    assert_eq!(
        l4.data()["generationConfig"]["responseFormat"]["audio"]["mimeType"],
        "AUDIO_WAV"
    );
    let two_refs = [ok_wav_ref[0].clone(), ok_wav_ref[0].clone()];
    assert!(run(&g_lyria4, json!({}), &two_refs).is_err());
    let img_ref = [Reference {
        kind: Kind::Image,
        role: "image".into(),
        url: "data:image/png;base64,AA==".into(),
    }];
    assert!(run(&g_lyria4, json!({}), &img_ref).is_err());
    let raw_ref = [Reference {
        kind: Kind::Audio,
        role: "audio".into(),
        url: "https://e.test/a.wav".into(),
    }];
    assert!(run(&g_lyria4, json!({}), &raw_ref).is_err());
    let ogg_ref = [Reference {
        kind: Kind::Audio,
        role: "audio".into(),
        url: "data:audio/ogg;base64,AA==".into(),
    }];
    assert!(run(&g_lyria4, json!({}), &ogg_ref).is_err());

    // OpenAI audio chat.
    let oa = mk_model("openai", "gpt-4o-audio-preview", "openai-audio");
    assert!(run(&oa, json!({"response_format": "ogg"}), &[]).is_err());
    let oa_ok = run(
        &oa,
        json!({"instructions": "Calm tone", "format": "mp3"}),
        &[],
    )
    .unwrap();
    assert_eq!(oa_ok.data()["messages"].as_array().unwrap().len(), 2);

    // Together speech defaults.
    let t_kokoro = mk_model("together", "hexgrad/Kokoro-82M", "together-speech");
    assert_eq!(
        run(&t_kokoro, json!({}), &[]).unwrap().data()["voice"],
        "af_alloy"
    );
    let t_qwen = mk_model("together", "qwen/qwen-tts", "together-speech");
    assert_eq!(
        run(&t_qwen, json!({}), &[]).unwrap().data()["voice"],
        "Cherry"
    );
    let t_other = mk_model("together", "other/tts", "together-speech");
    assert!(run(&t_other, json!({}), &[]).is_err());

    // ElevenLabs sfx & music.
    let sfx = mk_model("elevenlabs", "sfx-v1", "eleven-sfx");
    assert_eq!(
        run(&sfx, json!({"duration": 4}), &[]).unwrap().data()["duration_seconds"],
        4
    );
    let mus = mk_model("elevenlabs", "music-v1", "eleven-music");
    assert_eq!(
        run(&mus, json!({"duration_seconds": 12}), &[])
            .unwrap()
            .data()["music_length_ms"],
        12_000
    );

    // Qwen speech synthesizer vs multimodal.
    let q_syn = mk_model("qwen", "cosyvoice-v2", "qwen-speech");
    assert!(run(&q_syn, json!({}), &[]).is_err());
    assert!(
        run(
            &q_syn,
            json!({"voice": "longxiaochun", "response_format": "flac"}),
            &[]
        )
        .is_err()
    );
    assert!(
        run(
            &q_syn,
            json!({"voice": "longxiaochun", "response_format": "opus", "sample_rate": 44100}),
            &[]
        )
        .is_err()
    );
    assert!(
        run(
            &q_syn,
            json!({"voice": "longxiaochun", "response_format": "mp3", "bit_rate": 64}),
            &[]
        )
        .is_err()
    );
    assert!(
        run(
            &q_syn,
            json!({"voice": "longxiaochun", "response_format": "opus", "bit_rate": 2}),
            &[]
        )
        .is_err()
    );
    assert!(
        run(
            &q_syn,
            json!({"voice": "longxiaochun", "response_format": "wav", "speed": 3.0}),
            &[]
        )
        .is_err()
    );
    let qs_ok = run(
        &q_syn,
        json!({"voice": "longxiaochun", "response_format": "opus", "bit_rate": 64, "speed": 1.25}),
        &[],
    )
    .unwrap();
    assert_eq!(qs_ok.data()["input"]["bit_rate"], 64);

    let q_mm = mk_model("qwen", "qwen3-tts-flash", "qwen-speech");
    let qm_ok = run(&q_mm, json!({"speed": 1.1, "response_format": "wav"}), &[]).unwrap();
    assert_eq!(qm_ok.data()["input"]["voice"], "Cherry");
    assert_eq!(qm_ok.data()["input"]["format"], "wav");

    let unknown = mk_model("other", "m", "other-audio");
    assert!(run(&unknown, json!({}), &[]).is_err());
}
