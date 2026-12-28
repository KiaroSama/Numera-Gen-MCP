//! Unit tests for modality-aware Create controls and catalog-wide zero-duplicate guarantees.
use super::*;

#[test]
fn full_controls_render_presets_even_without_catalog_model() {
    let q = Form::query("p.aspect_ratio=16:9&p.size=1024x1024&p.quality=high").unwrap();
    let html = full_controls(None, "image", &q).into_string();
    assert!(html.contains("16:9"));
    assert!(html.contains("1024x1024"));
    assert!(html.contains("4K"));
    assert!(html.contains("Output count"));
    assert!(html.contains("Negative prompt"));
    assert!(html.contains("Seed"));

    let vid = full_controls(None, "video", &Form::default()).into_string();
    assert!(vid.contains("Video controls"));
    let aud = full_controls(None, "audio", &Form::default()).into_string();
    assert!(aud.contains("Speech / TTS controls"));
    assert!(aud.contains("Zephyr"));
    assert!(!aud.contains("Dimensions & Aspect Ratio"));
    let td = full_controls(None, "3d", &Form::default()).into_string();
    assert!(td.contains("3D mesh controls"));

    // Catalog-backed Higgsfield & NovelAI models cover every setting() branch
    let higgs = Model {
        provider: "higgsfield".into(),
        id: "h1".into(),
        name: "Higgs".into(),
        modes: vec!["text-to-video".into()],
        engine: "higgsfield".into(),
        limits: serde_json::json!({
            "resolutions": ["720p", "1080p"],
            "aspect_ratios": ["16:9", "9:16"],
            "durations": [5, 10],
            "min_side": 256,
            "max_side": 2048,
            "parameters": {
                "resolution": {"type": "string", "values": ["720p", "1080p"]},
                "duration": {"type": "integer", "values": [5, 10]},
                "camera_fixed": {"type": "boolean"},
                "fps": {"type": "integer", "min": 12, "max": 60},
                "strength": {"type": "string"}
            }
        }),
        note: None,
    };
    let hh = full_controls(Some(&higgs), "video", &q).into_string();
    assert!(hh.contains("Camera, lighting and direction"));
    assert!(hh.contains("1080p"));
    let nai = Model {
        provider: "novelai".into(),
        id: "nai".into(),
        name: "NAI".into(),
        modes: vec!["text-to-image".into()],
        engine: "novel-image".into(),
        limits: serde_json::json!({ "sizes": ["832x1216"] }),
        note: None,
    };
    assert!(
        full_controls(Some(&nai), "image", &q)
            .into_string()
            .contains("NovelAI requires")
    );
}

#[test]
fn full_controls_emit_zero_duplicate_param_fields_across_catalog() {
    let cat = crate::router::catalog::get().unwrap();
    let q = Form::default();
    for p in &cat.providers {
        for m in cat.group(&p.id) {
            let tab = detect_modality(Some(m), "image");
            let markup = full_controls(Some(m), tab, &q).into_string();
            let mut seen = BTreeSet::new();
            for tag in markup.split('<').skip(1) {
                let is_radio = tag.starts_with("input") && tag.contains("type=\"radio\"");
                if let Some(pos) = tag.find("name=\"p.") {
                    let rest = &tag[pos + 8..];
                    if let Some(key) = rest.split('"').next() {
                        if is_radio {
                            let val = tag
                                .find("value=\"")
                                .and_then(|vp| tag[vp + 7..].split('"').next())
                                .unwrap_or("");
                            assert!(
                                seen.insert(format!("radio:{key}={val}")),
                                "duplicate radio p.{key}={val} in {} / {}",
                                p.id,
                                m.id
                            );
                        } else {
                            assert!(
                                seen.insert(format!("field:{key}")),
                                "duplicate p.{key} in {} / {}",
                                p.id,
                                m.id
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn modality_detection_and_speech_and_open_schema_branches() {
    let mk =
        |provider: &str, id: &str, engine: &str, modes: &[&str], limits: serde_json::Value| Model {
            provider: provider.into(),
            id: id.into(),
            name: id.into(),
            modes: modes.iter().map(|s| (*s).to_owned()).collect(),
            engine: engine.into(),
            limits,
            note: None,
        };
    assert_eq!(
        detect_modality(
            Some(&mk("x", "a", "gemini-speech", &[], serde_json::json!({}))),
            "image"
        ),
        "audio"
    );
    assert_eq!(
        detect_modality(
            Some(&mk("x", "b", "veo", &[], serde_json::json!({}))),
            "image"
        ),
        "video"
    );
    assert_eq!(
        detect_modality(
            Some(&mk("x", "c", "meshy", &[], serde_json::json!({}))),
            "image"
        ),
        "3d"
    );
    assert_eq!(detect_modality(None, "video"), "video");
    assert_eq!(detect_modality(None, "audio"), "audio");
    assert_eq!(detect_modality(None, "3d"), "3d");
    assert_eq!(detect_modality(None, "image"), "image");

    let q = Form::query(
        "p.voice=Kore&p.language_code=fa-IR&p.speed=1.1&p.response_format=mp3&p.instructions=Calm",
    )
    .unwrap();
    let gem = mk(
        "google",
        "gemini-3.8-flash-tts",
        "gemini-speech",
        &["text-to-audio"],
        serde_json::json!({}),
    );
    let gh = full_controls(Some(&gem), "audio", &q).into_string();
    assert!(gh.contains("Speech / TTS controls") && gh.contains("Kore") && gh.contains("fa-IR"));

    let oai = mk(
        "openai",
        "gpt-4o-mini-tts",
        "openai-speech",
        &["text-to-audio"],
        serde_json::json!({"voices":["alloy","nova"],"formats":["mp3","wav"]}),
    );
    let oh = full_controls(Some(&oai), "audio", &q).into_string();
    assert!(oh.contains("alloy") && oh.contains("MP3") && oh.contains("Calm"));

    let oai_def = mk(
        "openai",
        "gpt-4o-mini-tts",
        "openai-speech",
        &["text-to-audio"],
        serde_json::json!({}),
    );
    let odh = full_controls(Some(&oai_def), "audio", &Form::default()).into_string();
    assert!(odh.contains("shimmer") && odh.contains("opus"));

    let mus = mk(
        "google",
        "lyria-3-pro-preview",
        "gemini-music",
        &["text-to-audio"],
        serde_json::json!({}),
    );
    let mh = full_controls(Some(&mus), "audio", &Form::default()).into_string();
    assert!(!mh.contains("Dimensions &amp; Aspect Ratio"));

    let ideo = mk(
        "ideogram",
        "ideogram-4.6",
        "ideogram",
        &["text-to-image"],
        serde_json::json!({"parameters":{"quality":{"type":"string"}}}),
    );
    assert!(
        full_controls(Some(&ideo), "image", &Form::default())
            .into_string()
            .contains("very_low")
    );

    let fal = mk(
        "fal",
        "fal-ai/flux/dev",
        "fal-queue",
        &["text-to-image"],
        serde_json::json!({}),
    );
    let fh = full_controls(Some(&fal), "image", &Form::default()).into_string();
    assert!(fh.contains("Dimensions &amp; Aspect Ratio") && fh.contains("Steps"));
    assert_eq!(fh.matches("Output count").count(), 1);

    let mesh = mk(
        "meshy",
        "m1",
        "meshy",
        &["text-to-3d"],
        serde_json::json!({}),
    );
    assert!(
        full_controls(Some(&mesh), "3d", &Form::default())
            .into_string()
            .contains("3D mesh controls")
    );
}
