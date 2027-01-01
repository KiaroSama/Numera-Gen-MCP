//! Extended REST and async-queue wire contracts (Tripo image, Suno, Venice voice-changer,
//! DeepInfra Bria video, Runway multi-endpoint, and Google Interactions video).
use super::{Input, Operation, Outcome, field, media_role, safe_id, unexpected};
use crate::{
    error::{NumeraError, Result},
    media::{Kind, fal::Artifact},
    router::catalog::{Model, invalid},
    services::media_request::Request,
};
use serde_json::{Map, Value, json};

pub const ENGINES: &[&str] = &[
    "tripo-image",
    "suno-music",
    "venice-voice-changer",
    "deep-bria-video",
    "runway-image",
    "runway-video",
    "runway-upscale",
    "runway-audio",
    "runway-3d",
    "gemini-interactions-video",
];

pub fn handles(engine: &str) -> bool {
    ENGINES.contains(&engine)
}

pub fn supports_mode(engine: &str, mode: &str) -> bool {
    match engine {
        "tripo-image" => mode == "text-to-image",
        "suno-music" => mode == "text-to-audio",
        "venice-voice-changer" => mode == "audio-to-audio",
        "deep-bria-video" => mode == "video-to-video",
        "runway-image" => matches!(mode, "text-to-image" | "image-to-image"),
        "runway-video" => matches!(mode, "text-to-video" | "image-to-video" | "video-to-video"),
        "runway-upscale" => matches!(mode, "image-to-image" | "video-to-video"),
        "runway-audio" => matches!(mode, "text-to-audio" | "audio-to-audio" | "video-to-audio"),
        "runway-3d" => matches!(mode, "text-to-3d" | "image-to-3d"),
        "gemini-interactions-video" => matches!(mode, "text-to-video" | "image-to-video"),
        _ => false,
    }
}

pub fn allowed_fields(engine: &str) -> &'static str {
    match engine {
        "tripo-image" => "size aspect_ratio output_format watermark",
        "suno-music" => {
            "customMode instrumental style title negativeTags vocalGender duration styleWeight weirdnessConstraint audioWeight variety"
        }
        "venice-voice-changer" => "voice remove_background_noise seed",
        "deep-bria-video" => {
            "preserve_audio auto_trim background_color output_container_and_codec desired_increase key_points"
        }
        "runway-image" => "ratio seed",
        "runway-video" => "ratio duration seed bodyControl expressionIntensity",
        "runway-upscale" => {
            "resolution flavor creativity sharpen smartGrain ultraDetail targetFramerate outputFormat"
        }
        "runway-audio" => {
            "voice duration negativePrompt numVariants format seed removeNoise targetLang disableVoiceCloning dropBackgroundAudio numSpeakers"
        }
        "runway-3d" => "textureQuality geometryQuality faceLimit autoSize upscale",
        "gemini-interactions-video" => "duration aspect_ratio resolution",
        _ => "",
    }
}

pub fn prompt_optional(model: &Model) -> bool {
    match model.engine.as_str() {
        "deep-bria-video" => model.id != "Bria/video_mask_by_prompt",
        "runway-upscale" => true,
        "runway-audio" => matches!(
            model.id.as_str(),
            "mirelo_sfx_2_1"
                | "mirelo_sfx_2_0"
                | "eleven_multilingual_sts_v2"
                | "eleven_voice_dubbing"
                | "eleven_voice_isolation"
        ),
        "runway-image" => model.id == "nano_banana_3_layers",
        "runway-video" => model.id == "act_two",
        "runway-3d" => model.modes.iter().any(|m| m == "image-to-3d"),
        _ => false,
    }
}

pub fn prompt_forbidden(model: &Model) -> bool {
    matches!(
        model.id.as_str(),
        "eleven_voice_isolation"
            | "eleven_voice_dubbing"
            | "eleven_multilingual_sts_v2"
            | "elevenlabs-voice-changer"
            | "magnific_precision_upscaler_v2"
            | "nano_banana_3_upscale"
            | "magnific_video_upscaler_creative"
            | "enhance_frame_rate"
            | "ruby"
    )
}

fn copy_params(target: &mut Value, params: &Value, keys: &[&str]) {
    if let (Some(dst), Some(src)) = (target.as_object_mut(), params.as_object()) {
        for &k in keys {
            if let Some(v) = src.get(k) {
                dst.insert(k.to_owned(), v.clone());
            }
        }
    }
}

fn validate_allowed<'a>(model: &Model, params: &'a Value) -> Result<&'a Map<String, Value>> {
    let obj = params
        .as_object()
        .filter(|m| m.len() <= 32)
        .ok_or_else(|| invalid("Enter up to 32 parameter values."))?;
    let allowed = allowed_fields(&model.engine);
    for (k, v) in obj {
        if !allowed.split_ascii_whitespace().any(|name| name == k) {
            return Err(invalid(
                "This route cannot accept one or more supplied parameters.",
            ));
        }
        if k == "key_points" {
            let valid = v.as_array().is_some_and(|arr| {
                !arr.is_empty()
                    && arr.len() <= 64
                    && arr.iter().all(|pt| {
                        pt.is_object()
                            && pt["x"].as_f64().is_some_and(f64::is_finite)
                            && pt["y"].as_f64().is_some_and(f64::is_finite)
                            && matches!(pt["type"].as_str(), Some("positive" | "negative"))
                    })
            });
            if !valid {
                return Err(invalid(
                    "key_points must contain {type: positive|negative, x, y} entries.",
                ));
            }
        } else if matches!(
            k.as_str(),
            "watermark"
                | "customMode"
                | "instrumental"
                | "remove_background_noise"
                | "preserve_audio"
                | "auto_trim"
                | "bodyControl"
                | "autoSize"
                | "upscale"
                | "removeNoise"
                | "disableVoiceCloning"
                | "dropBackgroundAudio"
        ) {
            if !v.is_boolean() {
                return Err(invalid("Expected a boolean parameter value."));
            }
        } else if matches!(
            k.as_str(),
            "seed" | "faceLimit" | "numVariants" | "numSpeakers" | "expressionIntensity"
        ) {
            if v.as_u64().is_none() {
                return Err(invalid("Expected an integer parameter value."));
            }
        } else if matches!(
            k.as_str(),
            "duration"
                | "styleWeight"
                | "weirdnessConstraint"
                | "audioWeight"
                | "variety"
                | "creativity"
                | "sharpen"
                | "smartGrain"
                | "ultraDetail"
                | "desired_increase"
        ) {
            if !v.as_f64().is_some_and(f64::is_finite) {
                return Err(invalid("Expected a finite numeric parameter value."));
            }
        } else if !v
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= 5000 && !s.contains('\0'))
        {
            return Err(invalid("Expected a non-empty bounded string parameter."));
        }
    }
    Ok(obj)
}

fn require_prompt(req: &Request) -> Result<&str> {
    req.prompt
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid("A prompt is required."))
}

fn prepare_tripo_image(input: &Input<'_>) -> Result<Operation> {
    let id = input.model.id.as_str();
    let p = input.parameters;
    if !input.refs.is_empty() {
        return Err(invalid(
            "Tripo text-to-image does not accept reference files.",
        ));
    }
    let is_banana = id.starts_with("banana");
    let is_seedream = id.starts_with("seedream");
    if p.get("aspect_ratio").is_some() && !is_banana {
        return Err(invalid(
            "aspect_ratio is supported on Tripo banana models only.",
        ));
    }
    if p.get("watermark").is_some() && !is_seedream {
        return Err(invalid(
            "watermark is supported on Tripo seedream models only.",
        ));
    }
    let mut body = json!({
        "model": id,
        "prompt": require_prompt(input.request)?,
    });
    copy_params(
        &mut body,
        p,
        &["size", "aspect_ratio", "output_format", "watermark"],
    );
    Ok(Operation::new("generation/text-to-image", body))
}

fn prepare_suno(input: &Input<'_>) -> Result<Operation> {
    if !input.refs.is_empty() {
        return Err(invalid(
            "This Suno route accepts text/lyrics parameters only.",
        ));
    }
    let p = input.parameters;
    let custom = p["customMode"].as_bool().unwrap_or(false);
    let instrumental = p["instrumental"].as_bool().unwrap_or(false);
    if !custom {
        for k in [
            "title",
            "negativeTags",
            "vocalGender",
            "duration",
            "styleWeight",
            "weirdnessConstraint",
            "audioWeight",
            "variety",
        ] {
            if p.get(k).is_some() {
                return Err(invalid(
                    "Enable customMode before using custom Suno fields.",
                ));
            }
        }
    }
    if let Some(vg) = p["vocalGender"].as_str()
        && !matches!(vg, "m" | "f")
    {
        return Err(invalid("Suno vocalGender must be m or f."));
    }
    let mut body = json!({
        "model": input.model.id,
        "prompt": require_prompt(input.request)?,
        "customMode": custom,
        "instrumental": instrumental,
    });
    copy_params(
        &mut body,
        p,
        &[
            "style",
            "title",
            "negativeTags",
            "vocalGender",
            "duration",
            "styleWeight",
            "weirdnessConstraint",
            "audioWeight",
            "variety",
        ],
    );
    Ok(Operation::new("generate", body))
}

fn prepare_venice_vc(input: &Input<'_>) -> Result<Operation> {
    if input.refs.len() != 1 || input.refs[0].kind != Kind::Audio {
        return Err(invalid(
            "Venice voice-changer requires one source audio file.",
        ));
    }
    let mut body = json!({
        "model": input.model.id,
        "audio_url": input.public(0)?,
    });
    copy_params(
        &mut body,
        input.parameters,
        &["voice", "remove_background_noise", "seed"],
    );
    Ok(Operation::new("audio/voice-changer/queue", body))
}

fn prepare_deep_bria_video(input: &Input<'_>) -> Result<Operation> {
    let id = input.model.id.as_str();
    let mut video: Option<&str> = None;
    let mut mask: Option<&str> = None;
    for (i, r) in input.refs.iter().enumerate() {
        match (r.kind, r.role.as_str()) {
            (Kind::Video, "video" | "base") if video.is_none() => video = Some(input.public(i)?),
            (Kind::Video, "mask") if id == "Bria/video_eraser" && mask.is_none() => {
                mask = Some(input.public(i)?)
            }
            _ => {
                return Err(invalid(
                    "DeepInfra Bria video accepts a source video URL (and mask video for video_eraser).",
                ));
            }
        }
    }
    let video_url = video.ok_or_else(|| invalid("A source video URL is required."))?;
    let mut body = json!({ "video": video_url });
    if id == "Bria/video_eraser" {
        body["mask"] =
            json!(mask.ok_or_else(|| invalid("Bria/video_eraser requires a mask video URL."))?);
    }
    if id == "Bria/video_mask_by_prompt" {
        body["prompt"] = json!(require_prompt(input.request)?);
    }
    copy_params(
        &mut body,
        input.parameters,
        &[
            "preserve_audio",
            "auto_trim",
            "background_color",
            "output_container_and_codec",
            "desired_increase",
            "key_points",
        ],
    );
    Ok(Operation::new(format!("inference/{id}"), body))
}

fn prepare_runway_image(input: &Input<'_>) -> Result<Operation> {
    let mut body = json!({ "model": input.model.id });
    if input.model.id == "nano_banana_3_layers" {
        if let Some(t) = input
            .request
            .prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            body["promptText"] = json!(t);
        }
        let mut refs = Vec::new();
        for (i, r) in input.refs.iter().enumerate() {
            media_role(r, Kind::Image, &["image", "base", "reference"])?;
            refs.push(json!({"uri": input.public(i)?}));
        }
        if refs.is_empty() {
            return Err(invalid("nano_banana_3_layers requires one source image."));
        }
        body["referenceImages"] = json!(refs);
    } else {
        body["promptText"] = json!(require_prompt(input.request)?);
        if !input.refs.is_empty() {
            let mut refs = Vec::new();
            for (i, r) in input.refs.iter().enumerate() {
                media_role(r, Kind::Image, &["image", "base", "reference"])?;
                refs.push(json!({"uri": input.public(i)?}));
            }
            body["referenceImages"] = json!(refs);
        }
    }
    copy_params(&mut body, input.parameters, &["ratio", "seed"]);
    Ok(Operation::new("text_to_image", body))
}

fn prepare_runway_video(input: &Input<'_>) -> Result<Operation> {
    let id = input.model.id.as_str();
    let mode = input.request.mode.as_str();
    let mut body = json!({ "model": id });
    if id == "act_two" {
        let mut character: Option<&str> = None;
        let mut reference_video: Option<&str> = None;
        for (i, r) in input.refs.iter().enumerate() {
            match r.kind {
                Kind::Image if character.is_none() => character = Some(input.public(i)?),
                Kind::Video if reference_video.is_none() => {
                    reference_video = Some(input.public(i)?)
                }
                _ => {
                    return Err(invalid(
                        "act_two requires one character image and one reference performance video.",
                    ));
                }
            }
        }
        body["character"] = json!({"type": "image", "uri": character.ok_or_else(|| invalid("act_two requires a character image."))?});
        body["referenceVideoUri"] = json!(
            reference_video
                .ok_or_else(|| invalid("act_two requires a reference performance video."))?
        );
        copy_params(
            &mut body,
            input.parameters,
            &["ratio", "seed", "bodyControl", "expressionIntensity"],
        );
        return Ok(Operation::new("character_performance", body));
    }
    body["promptText"] = json!(require_prompt(input.request)?);
    copy_params(&mut body, input.parameters, &["ratio", "duration", "seed"]);
    let path = match mode {
        "text-to-video" => {
            if !input.refs.is_empty() {
                return Err(invalid("Runway text-to-video takes no source references."));
            }
            "text_to_video"
        }
        "image-to-video" => {
            if input.refs.is_empty() {
                return Err(invalid("Runway image-to-video requires a starting image."));
            }
            media_role(
                &input.refs[0],
                Kind::Image,
                &["image", "first_frame", "base"],
            )?;
            body["promptImage"] = json!(input.public(0)?);
            "image_to_video"
        }
        "video-to-video" => {
            if input.refs.is_empty() {
                return Err(invalid("Runway video-to-video requires a source video."));
            }
            media_role(&input.refs[0], Kind::Video, &["video", "base"])?;
            body["videoUri"] = json!(input.public(0)?);
            "video_to_video"
        }
        _ => return Err(invalid("Unsupported Runway video mode.")),
    };
    Ok(Operation::new(path, body))
}

fn prepare_runway_upscale(input: &Input<'_>) -> Result<Operation> {
    let id = input.model.id.as_str();
    let mut body = json!({ "model": id });
    if matches!(
        id,
        "magnific_precision_upscaler_v2" | "nano_banana_3_upscale"
    ) {
        let r = input.one(Kind::Image, &["image", "base"])?;
        let _ = r;
        body["imageUri"] = json!(input.public(0)?);
        copy_params(
            &mut body,
            input.parameters,
            &[
                "resolution",
                "flavor",
                "creativity",
                "sharpen",
                "smartGrain",
                "ultraDetail",
            ],
        );
        Ok(Operation::new("image_upscale", body))
    } else if id == "ruby" {
        let _ = input.one(Kind::Video, &["video", "base"])?;
        body["videoUri"] = json!(input.public(0)?);
        copy_params(&mut body, input.parameters, &["outputFormat"]);
        Ok(Operation::new("video_to_hdr", body))
    } else {
        if id == "enhance_frame_rate" {
            let rates = ["24", "25", "30", "48", "50", "60", "120", "23_98", "29_97", "59_94"];
            if input.parameters.as_object().is_none_or(|p| p.len() != 1)
                || !input.parameters["targetFramerate"]
                    .as_str()
                    .is_some_and(|r| rates.contains(&r))
            {
                return Err(invalid("Enhance Frame Rate requires a supported targetFramerate only."));
            }
        }
        let _ = input.one(Kind::Video, &["video", "base"])?;
        body["videoUri"] = json!(input.public(0)?);
        copy_params(
            &mut body,
            input.parameters,
            &[
                "resolution",
                "targetFramerate",
                "creativity",
                "sharpen",
                "smartGrain",
                "flavor",
            ],
        );
        Ok(Operation::new("video_upscale", body))
    }
}

fn prepare_runway_audio(input: &Input<'_>) -> Result<Operation> {
    let id = input.model.id.as_str();
    let mut body = json!({ "model": id });
    let path = match id {
        "mirelo_sfx_2_1" | "mirelo_sfx_2_0" => {
            let _ = input.one(Kind::Video, &["video", "base"])?;
            body["videoUri"] = json!(input.public(0)?);
            if let Some(t) = input
                .request
                .prompt
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                body["promptText"] = json!(t);
            }
            copy_params(&mut body, input.parameters, &["duration", "format"]);
            "video_to_audio"
        }
        "eleven_multilingual_sts_v2" => {
            let _ = input.one(Kind::Audio, &["audio", "base"])?;
            body["audioUri"] = json!(input.public(0)?);
            copy_params(&mut body, input.parameters, &["voice", "removeNoise"]);
            "speech_to_speech"
        }
        "eleven_voice_dubbing" => {
            let _ = input.one(Kind::Audio, &["audio", "base"])?;
            body["audioUri"] = json!(input.public(0)?);
            field(input.parameters, "targetLang")?;
            copy_params(
                &mut body,
                input.parameters,
                &[
                    "targetLang",
                    "disableVoiceCloning",
                    "dropBackgroundAudio",
                    "numSpeakers",
                ],
            );
            "voice_dubbing"
        }
        "eleven_voice_isolation" => {
            let _ = input.one(Kind::Audio, &["audio", "base"])?;
            body["audioUri"] = json!(input.public(0)?);
            "voice_isolation"
        }
        "ace_music_v1" | "eleven_music_v2_5" => {
            body["promptText"] = json!(require_prompt(input.request)?);
            copy_params(&mut body, input.parameters, &["duration", "format", "seed"]);
            "text_to_music"
        }
        "eleven_text_to_sound_v2" | "seed_audio" => {
            body["promptText"] = json!(require_prompt(input.request)?);
            copy_params(
                &mut body,
                input.parameters,
                &[
                    "duration",
                    "negativePrompt",
                    "numVariants",
                    "format",
                    "seed",
                    "voice",
                ],
            );
            if id == "seed_audio" && input.parameters.get("voice").is_some() {
                "text_to_speech"
            } else {
                "sound_effect"
            }
        }
        _ => {
            body["promptText"] = json!(require_prompt(input.request)?);
            copy_params(&mut body, input.parameters, &["voice"]);
            "text_to_speech"
        }
    };
    Ok(Operation::new(path, body))
}

fn prepare_runway_3d(input: &Input<'_>) -> Result<Operation> {
    let mut body = json!({ "model": input.model.id });
    copy_params(
        &mut body,
        input.parameters,
        &[
            "textureQuality",
            "geometryQuality",
            "faceLimit",
            "autoSize",
            "upscale",
        ],
    );
    if input.request.mode == "image-to-3d" {
        if input.refs.is_empty() {
            return Err(invalid("Runway image-to-mesh requires at least one image."));
        }
        let mut imgs = Vec::new();
        for (i, r) in input.refs.iter().enumerate() {
            media_role(r, Kind::Image, &["image", "base", "reference"])?;
            imgs.push(json!({"uri": input.public(i)?}));
        }
        body["promptImage"] = json!(imgs);
        Ok(Operation::new("image_to_mesh", body))
    } else {
        body["promptText"] = json!(require_prompt(input.request)?);
        Ok(Operation::new("text_to_mesh", body))
    }
}

fn prepare_gemini_interactions(input: &Input<'_>) -> Result<Operation> {
    let mut content = vec![json!({"type": "text", "text": require_prompt(input.request)?})];
    for r in input.refs {
        media_role(r, Kind::Image, &["image", "first_frame", "reference"])?;
        content.push(json!({"type": "image", "data": r.url}));
    }
    let body = json!({
        "model": input.model.id,
        "input": [{"type": "user_input", "content": content}],
        "store": true,
    });
    Ok(Operation::new("interactions", body))
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    let _ = validate_allowed(input.model, input.parameters)?;
    match input.model.engine.as_str() {
        "tripo-image" => prepare_tripo_image(input),
        "suno-music" => prepare_suno(input),
        "venice-voice-changer" => prepare_venice_vc(input),
        "deep-bria-video" => prepare_deep_bria_video(input),
        "runway-image" => prepare_runway_image(input),
        "runway-video" => prepare_runway_video(input),
        "runway-upscale" => prepare_runway_upscale(input),
        "runway-audio" => prepare_runway_audio(input),
        "runway-3d" => prepare_runway_3d(input),
        "gemini-interactions-video" => prepare_gemini_interactions(input),
        _ => Err(invalid("Unsupported extended contract engine.")),
    }
}

pub(super) fn extract_job_id(engine: &str, obj: &Value) -> Option<String> {
    let raw = match engine {
        "tripo-image" => obj["data"]["task_id"].as_str(),
        "suno-music" => obj["data"]["taskId"].as_str(),
        "venice-voice-changer" => obj["queue_id"].as_str(),
        "deep-bria-video" => obj["request_id"].as_str(),
        "gemini-interactions-video" => obj["id"].as_str(),
        _ => obj["id"].as_str(),
    };
    raw.filter(|s| safe_id(s)).map(str::to_owned)
}

pub(super) fn parse_sync_or_pending(row: &Model, kind: Kind, obj: &Value) -> Result<Outcome> {
    match row.engine.as_str() {
        "deep-bria-video" => {
            if let Some(url) = obj["video_url"].as_str().filter(|s| !s.is_empty()) {
                return Ok(Outcome::Complete(vec![super::replies::artifact(
                    kind, url,
                )?]));
            }
            if let Some(id) = extract_job_id("deep-bria-video", obj) {
                return Ok(Outcome::Pending(
                    json!({"kind":"generator","id":id,"engine":"deep-bria-video","detail":{}}),
                ));
            }
            Err(unexpected())
        }
        "gemini-interactions-video" => {
            if obj["status"].as_str() == Some("completed")
                && let Some(url) = find_interaction_video(obj)
            {
                return Ok(Outcome::Complete(vec![super::replies::artifact(
                    kind, &url,
                )?]));
            }
            let id = extract_job_id("gemini-interactions-video", obj).ok_or_else(unexpected)?;
            Ok(Outcome::Pending(
                json!({"kind":"generator","id":id,"engine":"gemini-interactions-video","detail":{}}),
            ))
        }
        "suno-music" => {
            if let Some(code) = obj["code"].as_i64()
                && code != 200
            {
                return Err(NumeraError::new(
                    "provider_rejection",
                    obj["msg"].as_str().unwrap_or("Suno request rejected."),
                ));
            }
            let id = extract_job_id("suno-music", obj).ok_or_else(unexpected)?;
            Ok(Outcome::Pending(
                json!({"kind":"generator","id":id,"engine":"suno-music","detail":{}}),
            ))
        }
        eng => {
            let id = extract_job_id(eng, obj).ok_or_else(unexpected)?;
            Ok(Outcome::Pending(
                json!({"kind":"generator","id":id,"engine":eng,"detail":{}}),
            ))
        }
    }
}

pub(super) fn find_interaction_video(obj: &Value) -> Option<String> {
    let steps = obj["steps"].as_array()?;
    for step in steps {
        if step["type"] != "model_output" {
            continue;
        }
        if let Some(parts) = step["content"].as_array() {
            for part in parts {
                if part["type"] == "video"
                    && let Some(uri) = part["uri"].as_str().filter(|s| s.starts_with("https://"))
                {
                    return Some(uri.to_owned());
                }
            }
        }
    }
    None
}

pub(super) fn parse_poll(row: &Model, obj: &Value) -> Result<Option<Outcome>> {
    let kind = super::replies::output(row)?;
    match row.engine.as_str() {
        "tripo-image" => {
            let data = &obj["data"];
            match data["status"].as_str() {
                Some("queued" | "running") => Ok(Some(Outcome::Pending(Value::Null))),
                Some("failed" | "banned" | "expired") => Ok(Some(Outcome::Failed("failed"))),
                Some("cancelled") => Ok(Some(Outcome::Failed("cancelled"))),
                Some("success") => {
                    let url = data["output"]["generated_image_url"]
                        .as_str()
                        .ok_or_else(unexpected)?;
                    Ok(Some(Outcome::Complete(vec![super::replies::artifact(
                        kind, url,
                    )?])))
                }
                _ => Err(unexpected()),
            }
        }
        "suno-music" => {
            let data = &obj["data"];
            match data["status"].as_str() {
                Some("PENDING" | "TEXT_SUCCESS" | "FIRST_SUCCESS") => {
                    Ok(Some(Outcome::Pending(Value::Null)))
                }
                Some(
                    "CREATE_TASK_FAILED"
                    | "GENERATE_AUDIO_FAILED"
                    | "CALLBACK_EXCEPTION"
                    | "SENSITIVE_WORD_ERROR",
                ) => Ok(Some(Outcome::Failed("failed"))),
                Some("SUCCESS") => {
                    let tracks = data["response"]["sunoData"]
                        .as_array()
                        .filter(|a| !a.is_empty() && a.len() <= 16)
                        .ok_or_else(unexpected)?;
                    let mut arts: Vec<Artifact> = Vec::new();
                    for t in tracks {
                        if let Some(u) = t["audio_url"].as_str().filter(|s| !s.is_empty()) {
                            arts.push(super::replies::artifact(Kind::Audio, u)?);
                        }
                    }
                    if arts.is_empty() {
                        return Err(unexpected());
                    }
                    Ok(Some(Outcome::Complete(arts)))
                }
                _ => Err(unexpected()),
            }
        }
        "gemini-interactions-video" => match obj["status"].as_str() {
            Some("in_progress" | "queued" | "pending") => Ok(Some(Outcome::Pending(Value::Null))),
            Some("failed" | "error") => Ok(Some(Outcome::Failed("failed"))),
            Some("cancelled" | "canceled") => Ok(Some(Outcome::Failed("cancelled"))),
            Some("completed") => {
                let uri = find_interaction_video(obj).ok_or_else(unexpected)?;
                Ok(Some(Outcome::Complete(vec![super::replies::artifact(
                    Kind::Video,
                    &uri,
                )?])))
            }
            _ => Err(unexpected()),
        },
        _ => Ok(None),
    }
}

#[cfg(test)]
#[path = "contracts_ext_tests.rs"]
mod tests;
