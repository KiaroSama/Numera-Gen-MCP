use super::{Input, Operation, data, field, image, invalid, media_role, rename};
use crate::{
    error::Result,
    media::{Kind, fal::Reference},
};
use serde_json::{Value, json};

fn tag(url: &str, kind: Kind) -> Value {
    let key = format!("{}_url", kind.as_str());
    json!({"type":key, (key.clone()):{"url":url}})
}

fn clip_frame(r: &Reference, index: usize) -> Result<&'static str> {
    media_role(r, Kind::Image, &["first_frame", "last_frame", "image"])?;
    match (index, r.role.as_str()) {
        (0, "image" | "first_frame") => Ok("first_frame"),
        (1, "last_frame") => Ok("last_frame"),
        _ => Err(invalid(
            "Choose a first frame, followed by an optional last frame.",
        )),
    }
}

fn kling(input: &Input<'_>, prompt: &str) -> Result<Operation> {
    let latin = prompt.chars().filter(|c| c.is_ascii()).count();
    let other = prompt.chars().count() - latin;
    if latin * 22000 + other * 52000 > 52000 * 22000 {
        return Err(invalid(
            "Shorten the Kling prompt to fit its language-dependent character budget.",
        ));
    }
    let mut settings = input.parameters.clone();
    field(&settings, "duration")?;
    if !settings["duration"].is_u64() {
        return Err(invalid("Choose whole seconds for Kling."));
    }
    if settings
        .get("prompt_mode")
        .is_some_and(|v| !matches!(v.as_str(), Some("director" | "precision")))
    {
        return Err(invalid("Choose director or enterprise precision mode."));
    }
    let op = if input.refs.is_empty() {
        settings["aspect_ratio"] = settings
            .get("aspect_ratio")
            .cloned()
            .unwrap_or_else(|| json!("adaptive"));
        Operation::new(
            "text-to-video/kling-4.5-preview",
            json!({"prompt":prompt,"settings":settings}),
        )
    } else {
        if settings.get("aspect_ratio").is_some() {
            return Err(invalid(
                "Kling uses the first frame's aspect ratio in image mode.",
            ));
        }
        let mut contents = vec![json!({"type":"prompt","text":prompt})];
        for (i, r) in input.refs.iter().enumerate() {
            contents.push(json!({"type":clip_frame(r,i)?,"url":data(&r.url)?}));
        }
        Operation::new(
            "image-to-video/kling-4.5-preview",
            json!({"contents":contents,"settings":settings}),
        )
    };
    Ok(op)
}

fn higgsfield(input: &Input<'_>, mut obj: Value) -> Result<Operation> {
    for (kind, key, role) in [
        (Kind::Image, "image_urls", "image"),
        (Kind::Video, "video_urls", "video"),
        (Kind::Audio, "audio_urls", "audio"),
    ] {
        let mut urls = Vec::new();
        for (i, r) in input.refs.iter().enumerate() {
            if r.kind == Kind::Model3d {
                return Err(invalid("Cinema Studio cannot receive a mesh."));
            }
            if r.kind == kind {
                media_role(r, kind, &[role, "reference"])?;
                urls.push(input.public(i)?);
            }
        }
        if !urls.is_empty() {
            obj[key] = json!(urls);
        }
        let marker = format!("<<<{role}_");
        for fragment in input.prompt()?.split(&marker).skip(1) {
            if fragment
                .split_once(">>>")
                .and_then(|(n, _)| n.parse::<usize>().ok())
                .is_none_or(|i| i == 0 || i > urls.len())
            {
                return Err(invalid(
                    "A Cinema Studio reference tag has no matching source.",
                ));
            }
        }
    }
    Ok(Operation::new(input.model.id.as_str(), obj))
}

fn openrouter(input: &Input<'_>, mut obj: Value) -> Result<Operation> {
    let limits = &input.model.limits;
    obj["model"] = json!(input.model.id);
    obj["provider"] = json!({"allow_fallbacks":false});
    for (key, control) in [
        ("seed", "seed"),
        ("generate_audio", "audio"),
        ("creativity", "creativity"),
        ("upscale_factor", "upscale_factor"),
        ("duration", "durations"),
        ("resolution", "resolutions"),
        ("aspect_ratio", "aspect_ratios"),
        ("quality", "qualities"),
        ("size", "sizes"),
    ] {
        if obj.get(key).is_some() && (limits[control].is_null() || limits[control] == false) {
            return Err(invalid(
                "That control is unavailable for this OpenRouter model.",
            ));
        }
    }
    if let Some(task) = obj.get("task")
        && !limits["tasks"]
            .as_array()
            .is_some_and(|list| list.contains(task))
    {
        return Err(invalid(
            "Choose a video task listed for the selected endpoint.",
        ));
    }
    let mut frames = Vec::new();
    let mut refs = Vec::new();
    for r in input.refs {
        if !limits["inputs"]
            .as_array()
            .is_some_and(|a| a.iter().any(|s| s["type"] == r.kind.as_str()))
        {
            return Err(invalid("This model cannot receive this kind of input."));
        }
        if matches!(r.role.as_str(), "first_frame" | "last_frame") {
            let frame = clip_frame(r, frames.len())?;
            if !limits["frames"]
                .as_array()
                .is_some_and(|list| list.iter().any(|v| v == frame))
            {
                return Err(invalid(
                    "That frame position is not available for this model.",
                ));
            }
            frames.push(json!({"frame_type":frame,"type":"image_url","image_url":{"url":r.url}}));
        } else {
            media_role(r, r.kind, &[r.kind.as_str(), "reference"])?;
            refs.push(tag(&r.url, r.kind));
        }
    }
    if !frames.is_empty() {
        obj["frame_images"] = Value::Array(frames);
    }
    if !refs.is_empty() {
        obj["input_references"] = Value::Array(refs);
    }
    Ok(Operation::new("videos", obj))
}

fn veo(input: &Input<'_>, mut obj: Value) -> Result<Operation> {
    let mut instance = json!({"prompt":input.prompt()?});
    let mut references = vec![];
    for (i, r) in input.refs.iter().enumerate() {
        let mime = r
            .url
            .strip_prefix("data:")
            .and_then(|v| v.split_once(';'))
            .map(|(m, _)| m)
            .filter(|m| matches!(*m, "image/png" | "image/jpeg"))
            .ok_or_else(|| invalid("Use a JPEG or PNG frame for Veo."))?;
        let frame = json!({"bytesBase64Encoded":data(&r.url)?,"mimeType":mime});
        if r.role == "reference" {
            if r.kind != Kind::Image
                || instance.get("image").is_some()
                || obj["duration"] != 8
                || input.model.id.contains("fast")
            {
                return Err(invalid(
                    "Use an eight-second standard Veo clip for subject references. Keep frame and reference modes separate.",
                ));
            }
            references.push(json!({"image":frame,"referenceType":"asset"}));
        } else {
            if !references.is_empty() {
                return Err(invalid("Choose references or first and last frames."));
            }
            instance[if clip_frame(r, i)? == "first_frame" {
                "image"
            } else {
                "lastFrame"
            }] = frame;
        }
    }
    if !references.is_empty() {
        instance["referenceImages"] = json!(references);
    }
    obj.as_object_mut()
        .ok_or_else(|| invalid("Use a video parameter object."))?
        .remove("prompt");
    for (from, to) in [
        ("duration", "durationSeconds"),
        ("aspect_ratio", "aspectRatio"),
        ("generate_audio", "generateAudio"),
        ("negative_prompt", "negativePrompt"),
    ] {
        rename(&mut obj, from, to);
    }
    obj["sampleCount"] = json!(1);
    let path = if input.model.provider == "google" {
        format!("models/{}:predictLongRunning", input.model.id)
    } else {
        format!("{}:predictLongRunning", image::vertex(input)?)
    };
    Ok(Operation::new(
        path,
        json!({"instances":[instance],"parameters":obj}),
    ))
}

fn grok(input: &Input<'_>, mut obj: Value) -> Result<Operation> {
    obj["model"] = json!(input.model.id);
    if input.model.engine == "grok-edit" {
        let source = input.one(Kind::Video, &["video"])?;
        let task = obj
            .as_object_mut()
            .and_then(|m| m.remove("operation"))
            .ok_or_else(|| invalid("Choose edit or extend."))?;
        obj["video"] = json!({"url":source.url});
        let op = match task.as_str() {
            Some("edit") if obj.get("duration").is_none() => "videos/edits",
            Some("extend")
                if obj["duration"]
                    .as_u64()
                    .is_some_and(|v| (2..=10).contains(&v)) =>
            {
                "videos/extensions"
            }
            _ => {
                return Err(invalid(
                    "Editing keeps the source length. Choose 2–10 seconds to extend a clip.",
                ));
            }
        };
        return Ok(Operation::new(op, obj));
    }
    if input.refs.iter().any(|r| r.role == "reference") {
        if obj["resolution"] == "1080p" || input.refs.iter().any(|r| r.role != "reference") {
            return Err(invalid(
                "Use references at up to 720p, separately from frame controls.",
            ));
        }
        obj["reference_images"] = json!(
            input
                .images()?
                .iter()
                .map(|url| json!({"url":url}))
                .collect::<Vec<_>>()
        );
    } else {
        for (i, r) in input.refs.iter().enumerate() {
            obj[if clip_frame(r, i)? == "first_frame" {
                "image"
            } else {
                "last_frame"
            }] = json!({"url":r.url});
        }
    }
    Ok(Operation::new("videos/generations", obj))
}

fn shape(input: &Input<'_>) -> Result<Operation> {
    let mut body = input.parameters.clone();
    let tripo = input.model.engine == "tripo";
    if tripo {
        body["model"] = json!(input.model.id);
    } else {
        body["target_formats"] = json!(["glb"]);
    }
    let path = if input.refs.is_empty() {
        body["prompt"] = json!(input.prompt()?);
        if tripo {
            "generation/text-to-model"
        } else {
            "text-to-3d"
        }
    } else {
        if input.request.prompt.is_some() {
            return Err(invalid(
                "The selected image-to-mesh contract takes only source images and settings.",
            ));
        }
        let images = input.images()?;
        if tripo {
            body["input"] = json!(input.public(0)?);
            "generation/image-to-model"
        } else if images.len() == 1 {
            body["image_url"] = json!(images[0]);
            "image-to-3d"
        } else {
            body["image_urls"] = json!(images);
            "multi-image-to-3d"
        }
    };
    Ok(Operation::new(path, body))
}

fn audio(input: &Input<'_>) -> Result<Operation> {
    let model = &input.model.id;
    let engine = input.model.engine.as_str();
    if super::audio_ext::is_extended_audio(engine) {
        return super::audio_ext::prepare_audio(input);
    }
    let prompt = input.prompt()?;
    let mut obj = input.parameters.clone();
    match engine {
        "openai-speech" | "relay-speech" | "venice-speech" | "surplus-speech" => {
            let formats = &input.model.limits["formats"];
            let available = |fmt: &str| {
                matches!(fmt, "wav" | "mp3" | "flac")
                    && formats
                        .as_array()
                        .is_none_or(|a| a.iter().any(|v| v == fmt))
            };
            if let Some(v) = obj.get("response_format") {
                if !v.as_str().is_some_and(available) {
                    return Err(invalid("Choose a supported WAV, MP3 or FLAC output."));
                }
            } else {
                obj["response_format"] = json!(
                    ["wav", "mp3", "flac"]
                        .into_iter()
                        .find(|s| available(s))
                        .ok_or_else(|| invalid("Select a model with a supported audio format."))?
                );
            }
            if engine == "openai-speech" {
                field(&obj, "voice")?;
            }
            obj["input"] = json!(prompt);
            obj["model"] = json!(model);
            Ok(Operation::new("audio/speech", obj))
        }
        "grok-speech" => {
            field(&obj, "language")?;
            obj["text"] = json!(prompt);
            obj["output_format"] = json!({"codec":"wav"});
            Ok(Operation::new("tts", obj))
        }
        "eleven" => {
            let voice = obj["voice_id"]
                .as_str()
                .ok_or_else(|| invalid("Select a voice ID."))?;
            let mut text = json!({"model_id":model,"text":prompt});
            if let Some(lang) = obj.get("language_code") {
                text["language_code"] = lang.clone();
            }
            let mut options = json!({});
            for key in [
                "stability",
                "similarity_boost",
                "style",
                "use_speaker_boost",
                "speed",
            ] {
                if let Some(v) = obj.get(key) {
                    options[key] = v.clone();
                }
            }
            if options != json!({}) {
                text["voice_settings"] = options;
            }
            let mut op = Operation::new(format!("text-to-speech/{voice}"), text);
            let fmt = match obj["output_format"].as_str() {
                None | Some("mp3" | "mp3_44100_128") => "mp3_44100_128",
                Some("wav") => "wav_44100",
                _ => return Err(invalid("Choose a supported speech format.")),
            };
            op.query = json!({"output_format":fmt});
            Ok(op)
        }
        "stable-audio" => {
            obj["prompt"] = json!(prompt);
            if obj.get("output_format").is_none() {
                obj["output_format"] = json!("wav");
            }
            if !matches!(obj["output_format"].as_str(), Some("wav" | "mp3")) {
                return Err(invalid("Choose MP3 or WAV."));
            }
            Ok(Operation::new("v2beta/audio/stable-audio-2/text-to-audio", obj).multipart())
        }
        "deep-speech" => {
            obj["text"] = json!(prompt);
            Ok(Operation::new(format!("inference/{model}"), obj))
        }
        "venice-music" | "surplus-music" => {
            obj["model"] = json!(model);
            obj["prompt"] = json!(prompt);
            if engine == "venice-music" {
                let l = &input.model.limits;
                if (l["lyrics_required"] == true && obj.get("lyrics_prompt").is_none())
                    || (l["lyrics"] != true && obj.get("lyrics_prompt").is_some())
                    || (l["instrumental"] != true && obj.get("force_instrumental").is_some())
                {
                    return Err(invalid(
                        "Check the lyric and instrumental options for this model.",
                    ));
                }
                Ok(Operation::new("audio/queue", obj))
            } else {
                Ok(Operation::new("music/generations", obj))
            }
        }
        "replicate" => {
            let mut body = input.parameters.clone();
            body["prompt"] = json!(prompt);
            if let Some(first) = input.refs.first() {
                match first.kind {
                    Kind::Image => body["image"] = json!(first.url),
                    Kind::Video => body["video"] = json!(first.url),
                    Kind::Audio => body["audio"] = json!(first.url),
                    Kind::Model3d => {
                        return Err(invalid("Replicate audio route cannot accept a 3D mesh."));
                    }
                }
            }
            Ok(Operation::new(
                format!("models/{model}/predictions"),
                json!({"input": body}),
            ))
        }
        _ => Err(invalid("No audio contract for this model.")),
    }
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    let engine = input.model.engine.as_str();
    if input.request.mode.ends_with("-audio") {
        return audio(input);
    }
    if input.request.mode.ends_with("-3d") {
        if engine == "replicate" {
            let mut body = input.parameters.clone();
            if let Some(text) = input.request.prompt.as_ref() {
                body["prompt"] = json!(text);
            }
            if let Some(first) = input.refs.first() {
                media_role(first, Kind::Image, &["image", "reference", "base"])?;
                body["image"] = json!(first.url);
            }
            return Ok(Operation::new(
                format!("models/{}/predictions", input.model.id),
                json!({"input": body}),
            ));
        }
        return shape(input);
    }
    let id = &input.model.id;
    let mut obj = input.parameters.clone();
    if engine == "kling-draft" {
        if !input.refs.is_empty() || input.request.prompt.is_some() {
            return Err(invalid("Draft conversion accepts only a draft output ID."));
        }
        field(&obj, "draft_id")?;
        return Ok(Operation::new("draft-to-video/kling-4.5-preview", obj));
    }
    if let Some(text) = input.request.prompt.as_ref() {
        obj["prompt"] = json!(text);
    } else if engine != "openrouter-video" || input.model.limits["upscale_factor"].is_null() {
        return Err(invalid("Provide a video prompt."));
    }
    match engine {
        "kling" => kling(input, input.prompt()?),
        "higgsfield" => higgsfield(input, obj),
        "openrouter-video" => openrouter(input, obj),
        "veo" => veo(input, obj),
        "grok-video" | "grok-edit" => grok(input, obj),
        "pixai-video" => {
            if !input.refs.is_empty() {
                return Err(invalid(
                    "Choose existing PixAI media IDs. This action does not upload frames.",
                ));
            }
            field(&obj, "firstFrameMediaId")?;
            field(&obj, "duration")?;
            obj["model"] = json!(id);
            Ok(Operation::new("frame-video/create", obj))
        }
        "venice-video" => {
            obj["model"] = json!(id);
            field(&obj, "duration")?;
            field(&obj, "resolution")?;
            if let Some(seconds) = obj["duration"].as_u64() {
                obj["duration"] = json!(format!("{seconds}s"));
            }
            if obj.get("audio").is_some() && input.model.limits["audio_configurable"] != true {
                return Err(invalid("The selected model fixes the audio setting."));
            }
            if obj.get("hdr").is_some() && input.model.limits["supportsHdr"] != true {
                return Err(invalid("This model does not advertise HDR controls."));
            }
            for r in input.refs {
                let key = match (r.kind, r.role.as_str()) {
                    (Kind::Image, "image" | "first_frame") => "image_url",
                    (Kind::Audio, "audio") if input.model.limits["audio_input"] == true => {
                        "audio_url"
                    }
                    _ => {
                        return Err(invalid(
                            "This Venice route cannot receive that reference role.",
                        ));
                    }
                };
                if obj.get(key).is_some() {
                    return Err(invalid("Use one source for each Venice reference role."));
                }
                obj[key] = json!(r.url);
            }
            Ok(Operation::new("video/queue", obj))
        }
        "meta-video" | "relay-video" => {
            obj["model"] = json!(id);
            for r in input.refs {
                let (group, key) = match (r.kind, r.role.as_str()) {
                    (Kind::Image, "image" | "reference") => ("reference_images", "image_url"),
                    (Kind::Video, "video" | "reference") => ("reference_videos", "video_url"),
                    (Kind::Audio, "audio" | "reference") => ("reference_audios", "audio_url"),
                    (Kind::Video, "previous_video") if obj.get("previous_video").is_none() => {
                        obj["previous_video"] = json!({"video_url":r.url});
                        continue;
                    }
                    _ => return Err(invalid("Check the Muse reference type and role.")),
                };
                if obj.get(group).is_none() {
                    obj[group] = json!([]);
                }
                obj[group]
                    .as_array_mut()
                    .ok_or_else(|| invalid("Invalid reference group."))?
                    .push(json!({(key):r.url}));
            }
            Ok(Operation::new("videos", obj))
        }
        "bfl-video" => {
            if let [source] = input.refs
                && source.role == "first_frame"
            {
                media_role(source, Kind::Image, &["first_frame"])?;
                obj["start_frame"] = json!(data(&source.url)?);
            } else if !input.refs.is_empty() {
                let mut refs = vec![];
                for r in input.refs {
                    if r.kind == Kind::Model3d {
                        return Err(invalid("Supply image, video or audio references."));
                    }
                    media_role(r, r.kind, &[r.kind.as_str(), "reference"])?;
                    refs.push(json!({"type":r.kind.as_str(),"base64":data(&r.url)?}));
                }
                obj["references"] = Value::Array(refs);
            }
            Ok(Operation::new(id.as_str(), obj))
        }
        "deep-video" => Ok(Operation::new(format!("inference/{id}"), obj)),
        "surplus-video" => {
            obj["model"] = json!(id);
            if input.refs.iter().any(|r| r.role == "reference") {
                obj["input_images"] = json!(input.images()?);
            } else {
                for (i, r) in input.refs.iter().enumerate() {
                    obj[if clip_frame(r, i)? == "first_frame" {
                        "image_url"
                    } else {
                        "end_image_url"
                    }] = json!(r.url);
                }
            }
            Ok(Operation::new("video/generations", obj))
        }
        "runway" => {
            field(&obj, "duration")?;
            let allowed = &input.model.limits["ratios"];
            if !allowed.as_array().is_some_and(|v| {
                v.iter()
                    .take(if input.refs.is_empty() { 2 } else { v.len() })
                    .any(|s| s == &obj["ratio"])
            }) {
                return Err(invalid(
                    "Choose an output ratio supported by Runway for this input type.",
                ));
            }
            if input.prompt()?.encode_utf16().count() > 1000 {
                return Err(invalid("Shorten the Runway prompt."));
            }
            rename(&mut obj, "prompt", "promptText");
            obj["model"] = json!(id);
            let path = if input.refs.is_empty() {
                "text_to_video"
            } else {
                let first = input.one(Kind::Image, &["first_frame", "image"])?;
                obj["promptImage"] = json!([{"uri":first.url,"position":"first"}]);
                "image_to_video"
            };
            let mut op = Operation::new(path, obj);
            op.headers
                .insert("X-Runway-Version".into(), "2024-11-06".into());
            Ok(op)
        }
        "firefly-video" => {
            if let Some(size) = obj.as_object_mut().and_then(|m| m.remove("size")) {
                let (w, h) = size
                    .as_str()
                    .and_then(|s| s.split_once('x'))
                    .and_then(|(x, y)| Some((x.parse::<u32>().ok()?, y.parse::<u32>().ok()?)))
                    .ok_or_else(|| invalid("Choose an Adobe output size."))?;
                if !matches!(
                    (w.max(h), w.min(h)),
                    (1920, 1080)
                        | (1280, 720)
                        | (960, 540)
                        | (1080, 1080)
                        | (720, 720)
                        | (540, 540)
                ) {
                    return Err(invalid("Choose a supported Firefly video size."));
                }
                obj["sizes"] = json!([{"width":w,"height":h}]);
            }
            if let Some(seed) = obj.as_object_mut().and_then(|m| m.remove("seed")) {
                obj["seeds"] = json!([seed]);
            }
            if !input.refs.is_empty() {
                let mut frames = vec![];
                for (i, r) in input.refs.iter().enumerate() {
                    let frame = if clip_frame(r, i)? == "first_frame" {
                        0
                    } else {
                        1
                    };
                    frames.push(
                        json!({"placement":{"position":frame},"source":{"url":input.public(i)?}}),
                    );
                }
                obj["image"] = json!({"conditions":frames});
            }
            let mut op = Operation::new("v3/videos/generate", obj);
            op.headers
                .insert("x-model-version".into(), "video1_standard".into());
            Ok(op)
        }
        "replicate" => {
            let mut body = obj.clone();
            if let Some(first) = input.refs.first() {
                match first.kind {
                    Kind::Image => body["image"] = json!(first.url),
                    Kind::Video => body["video"] = json!(first.url),
                    Kind::Audio => body["audio"] = json!(first.url),
                    Kind::Model3d => {
                        return Err(invalid("Unsupported 3D reference input for Replicate."));
                    }
                }
            }
            Ok(Operation::new(
                format!("models/{id}/predictions"),
                json!({"input": body}),
            ))
        }
        _ => Err(invalid("The selected provider has no video route.")),
    }
}
