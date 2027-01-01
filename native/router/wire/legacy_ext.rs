//! Typed wire encoders for verified official REST contracts (legacy recovery & documented catalog routes).
use super::{Input, Operation, data, safe_id};
use crate::{error::Result, media::Kind, router::catalog::invalid};
use serde_json::{Value, json};

pub const ENGINES: &[&str] = &[
    "luma-image",
    "luma-video",
    "minimax-image",
    "minimax-h3-image",
    "minimax-video",
    "minimax-speech",
    "topaz-image",
    "vidu-video",
    "pika-video",
    "qwen-image",
    "qwen-video",
    "pollinations-image",
    "deep-bria-image",
    "deep-music",
    "eleven-voice-design",
    "ideogram-v2",
    "vertex-imagen-edit",
    "openrouter-audio",
];

pub fn handles(engine: &str) -> bool {
    ENGINES.contains(&engine)
}

pub fn allowed_fields(engine: &str) -> &'static str {
    match engine {
        "luma-image" => "aspect_ratio seed",
        "luma-video" => "resolution duration aspect_ratio loop",
        "minimax-image" => "aspect_ratio width height n response_format seed prompt_optimizer",
        "minimax-h3-image" => {
            "size resolution area aspect_ratio n output_format response_format disable_prompt_enhanced output_compression"
        }
        "minimax-video" => "resolution duration prompt_optimizer",
        "minimax-speech" => {
            "voice_id speed vol pitch sample_rate bit_rate output_format language_boost"
        }
        "topaz-image" => {
            "sharpen denoise fix_compression output_format face_enhancement face_enhancement_strength subject_detection"
        }
        "vidu-video" => "duration aspect_ratio resolution seed movement_amplitude style",
        "pika-video" => "aspect_ratio duration resolution seed negative_prompt",
        "qwen-image" => "size n seed negative_prompt prompt_extend watermark",
        "qwen-video" => "resolution duration size seed negative_prompt prompt_extend",
        "pollinations-image" => "width height seed response_format n",
        "deep-bria-image" => "negative_prompt seed",
        "deep-music" => "lyrics response_format negative_prompt seed",
        "eleven-voice-design" => "text auto_generate_text loudness guidance_scale quality seed",
        "ideogram-v2" => {
            "aspect_ratio resolution seed rendering_speed magic_prompt context_window num_images"
        }
        "vertex-imagen-edit" => "edit_mode mask_mode n negative_prompt seed output_format",
        "openrouter-audio" => "temperature max_tokens voice format",
        _ => "",
    }
}

pub fn supports_mode(engine: &str, mode: &str) -> bool {
    match engine {
        "luma-image" | "qwen-image" | "ideogram-v2" => {
            matches!(mode, "text-to-image" | "image-to-image")
        }
        "minimax-image" | "minimax-h3-image" | "pollinations-image" => mode == "text-to-image",
        "topaz-image" | "deep-bria-image" | "vertex-imagen-edit" => mode == "image-to-image",
        "luma-video" | "minimax-video" | "vidu-video" | "pika-video" => {
            matches!(mode, "text-to-video" | "image-to-video")
        }
        "qwen-video" => matches!(mode, "text-to-video" | "image-to-video"),
        "minimax-speech" | "deep-music" | "eleven-voice-design" => mode == "text-to-audio",
        "openrouter-audio" => matches!(mode, "text-to-audio" | "audio-to-audio"),
        _ => false,
    }
}

fn copy_params(dst: &mut Value, params: &Value, keys: &[&str]) {
    if let Some(obj) = params.as_object() {
        for key in keys {
            if let Some(v) = obj.get(*key) {
                dst[*key] = v.clone();
            }
        }
    }
}

fn duration_str(v: &Value) -> Value {
    if let Some(n) = v.as_u64() {
        json!(format!("{n}s"))
    } else {
        v.clone()
    }
}

/// Build an official provider REST operation for any engine listed in `ENGINES`.
pub fn prepare(input: &Input<'_>) -> Result<Operation> {
    let engine = input.model.engine.as_str();
    let mode = input.request.mode.as_str();
    let p = input.parameters;

    match engine {
        "luma-image" => {
            let mut body = json!({"model": input.model.id, "prompt": input.prompt()?});
            copy_params(&mut body, p, &["aspect_ratio"]);
            if mode == "image-to-image" && !input.refs.is_empty() {
                let mut refs = Vec::new();
                for i in 0..input.refs.len() {
                    refs.push(json!({"url": input.public(i)?}));
                }
                body["image_ref"] = json!(refs);
            }
            Ok(Operation::new("generations/image", body))
        }
        "luma-video" => {
            let mut body = json!({"model": input.model.id, "prompt": input.prompt()?});
            copy_params(&mut body, p, &["resolution", "aspect_ratio", "loop"]);
            if let Some(d) = p.get("duration") {
                body["duration"] = duration_str(d);
            }
            if mode == "image-to-video" {
                let first = input.public(0)?;
                let mut keyframes = json!({"frame0": {"type": "image", "url": first}});
                if input.refs.len() > 1 {
                    keyframes["frame1"] = json!({"type": "image", "url": input.public(1)?});
                }
                body["keyframes"] = keyframes;
            }
            Ok(Operation::new("generations", body))
        }
        "minimax-h3-image" => h3_image(input),
        "minimax-image" => {
            let mut body = json!({"model": input.model.id, "prompt": input.prompt()?});
            copy_params(
                &mut body,
                p,
                &[
                    "aspect_ratio",
                    "width",
                    "height",
                    "n",
                    "response_format",
                    "seed",
                    "prompt_optimizer",
                ],
            );
            Ok(Operation::new("image_generation", body))
        }
        "minimax-video" => {
            let mut body = json!({"model": input.model.id, "prompt": input.prompt()?});
            copy_params(
                &mut body,
                p,
                &["resolution", "duration", "prompt_optimizer"],
            );
            if mode == "image-to-video" {
                body["first_frame_image"] = json!(input.public(0)?);
            }
            Ok(Operation::new("video_generation", body))
        }
        "minimax-speech" => {
            let voice = p["voice_id"]
                .as_str()
                .unwrap_or("English_expressive_narrator");
            let mut body = json!({
                "model": input.model.id,
                "text": input.prompt()?,
                "stream": false,
                "voice_setting": {
                    "voice_id": voice,
                    "speed": p.get("speed").and_then(Value::as_f64).unwrap_or(1.0),
                    "vol": p.get("vol").and_then(Value::as_f64).unwrap_or(1.0),
                    "pitch": p.get("pitch").and_then(Value::as_i64).unwrap_or(0),
                },
                "audio_setting": {
                    "sample_rate": p.get("sample_rate").and_then(Value::as_u64).unwrap_or(32000),
                    "bitrate": p.get("bit_rate").and_then(Value::as_u64).unwrap_or(128000),
                    "format": p.get("output_format").and_then(Value::as_str).unwrap_or("mp3"),
                    "channel": 1,
                }
            });
            copy_params(&mut body, p, &["language_boost"]);
            Ok(Operation::new("t2a_v2", body))
        }
        "topaz-image" => {
            let src = input.one(Kind::Image, &["image", "base", "reference"])?;
            let mut body = json!({"model": input.model.id});
            copy_params(
                &mut body,
                p,
                &[
                    "sharpen",
                    "denoise",
                    "fix_compression",
                    "output_format",
                    "face_enhancement",
                    "face_enhancement_strength",
                    "subject_detection",
                ],
            );
            let mut op = Operation::new("enhance/async", body).multipart();
            op.file("image", src);
            Ok(op)
        }
        "vidu-video" => {
            let mut body = json!({"model": input.model.id, "prompt": input.prompt()?});
            copy_params(
                &mut body,
                p,
                &[
                    "duration",
                    "aspect_ratio",
                    "resolution",
                    "seed",
                    "movement_amplitude",
                    "style",
                ],
            );
            let path = if mode == "image-to-video" {
                let mut imgs = Vec::new();
                for i in 0..input.refs.len() {
                    imgs.push(input.public(i)?);
                }
                body["images"] = json!(imgs);
                "img2video"
            } else {
                "text2video"
            };
            Ok(Operation::new(path, body))
        }
        "pika-video" => {
            let mut body = json!({"prompt": input.prompt()?});
            copy_params(
                &mut body,
                p,
                &[
                    "aspect_ratio",
                    "duration",
                    "resolution",
                    "seed",
                    "negative_prompt",
                ],
            );
            let task = if mode == "image-to-video" {
                body["image"] = json!(input.public(0)?);
                "image-to-video"
            } else {
                "text-to-video"
            };
            Ok(Operation::new(
                format!("media/pika/{}/{task}", input.model.id),
                body,
            ))
        }
        "qwen-image" => {
            let mut params = json!({});
            copy_params(
                &mut params,
                p,
                &[
                    "size",
                    "n",
                    "seed",
                    "negative_prompt",
                    "prompt_extend",
                    "watermark",
                ],
            );
            let mut msg_input = json!({"prompt": input.prompt()?});
            if mode == "image-to-image" && !input.refs.is_empty() {
                msg_input["images"] = json!(input.images()?);
            }
            let mut op = Operation::new(
                "services/aigc/multimodal-generation/generation",
                json!({"model": input.model.id, "input": msg_input, "parameters": params}),
            );
            op.headers
                .insert("X-DashScope-Async".into(), "enable".into());
            Ok(op)
        }
        "qwen-video" => {
            let mut params = json!({});
            copy_params(
                &mut params,
                p,
                &[
                    "resolution",
                    "duration",
                    "size",
                    "seed",
                    "negative_prompt",
                    "prompt_extend",
                ],
            );
            let mut vid_input = json!({"prompt": input.prompt()?});
            if mode == "image-to-video" && !input.refs.is_empty() {
                vid_input["img_url"] = json!(input.public(0)?);
            }
            let mut op = Operation::new(
                "services/aigc/video-generation/video-synthesis",
                json!({"model": input.model.id, "input": vid_input, "parameters": params}),
            );
            op.headers
                .insert("X-DashScope-Async".into(), "enable".into());
            Ok(op)
        }
        "pollinations-image" => {
            let mut body = json!({
                "model": input.model.id,
                "prompt": input.prompt()?,
                "response_format": p.get("response_format").and_then(Value::as_str).unwrap_or("b64_json"),
            });
            copy_params(&mut body, p, &["width", "height", "seed", "n"]);
            Ok(Operation::new("v1/images/generations", body))
        }
        "deep-bria-image" => {
            let src = input.one(Kind::Image, &["image", "base", "reference"])?;
            let mut body = json!({"image": src.url});
            if let Some(prompt) = input
                .request
                .prompt
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                body["prompt"] = json!(prompt);
            }
            copy_params(&mut body, p, &["negative_prompt", "seed"]);
            Ok(Operation::new(
                format!("inference/{}", input.model.id),
                body,
            ))
        }
        "deep-music" => {
            let mut body = json!({
                "prompt": input.prompt()?,
                "response_format": p.get("response_format").and_then(Value::as_str).unwrap_or("mp3"),
            });
            copy_params(&mut body, p, &["lyrics", "negative_prompt", "seed"]);
            Ok(Operation::new(
                format!("inference/{}", input.model.id),
                body,
            ))
        }
        "eleven-voice-design" => {
            let mut body = json!({
                "model_id": input.model.id,
                "voice_description": input.prompt()?,
                "auto_generate_text": p.get("auto_generate_text").and_then(Value::as_bool).unwrap_or(true),
            });
            copy_params(
                &mut body,
                p,
                &["text", "loudness", "guidance_scale", "quality", "seed"],
            );
            Ok(Operation::new("text-to-voice/create-previews", body))
        }
        "ideogram-v2" => {
            let mut body = json!({"prompt": input.prompt()?});
            copy_params(
                &mut body,
                p,
                &[
                    "aspect_ratio",
                    "resolution",
                    "seed",
                    "rendering_speed",
                    "magic_prompt",
                    "context_window",
                    "num_images",
                ],
            );
            let mut op = Operation::new(
                if mode == "image-to-image" {
                    "v2/image/precise-edit/ideogram-4-6"
                } else {
                    "v2/image/generate/ideogram-4-6"
                },
                body,
            );
            if mode == "image-to-image" {
                op = op.multipart();
                let src = input
                    .refs
                    .first()
                    .ok_or_else(|| invalid("Supply a source image."))?;
                op.file("image", src);
                if let Some(mask) = input.refs.iter().find(|r| r.role == "mask") {
                    op.file("mask", mask);
                }
            }
            Ok(op)
        }
        "vertex-imagen-edit" => {
            let project = input.connection["projectId"]
                .as_str()
                .or_else(|| input.connection["project"].as_str())
                .filter(|s| safe_id(s))
                .ok_or_else(|| {
                    invalid("Configure a valid Vertex project ID on this connection.")
                })?;
            let location = input.connection["location"]
                .as_str()
                .filter(|s| safe_id(s))
                .unwrap_or("us-central1");
            let mut refs = Vec::new();
            for (idx, r) in input.refs.iter().enumerate() {
                let ref_type = if r.role == "mask" {
                    "MASK_REFERENCE_IMAGE"
                } else {
                    "RAW_REFERENCE_IMAGE"
                };
                refs.push(json!({
                    "referenceId": idx,
                    "referenceType": ref_type,
                    "referenceImage": {"bytesBase64Encoded": data(&r.url)?}
                }));
            }
            let body = json!({
                "instances": [{"prompt": input.prompt()?, "referenceImages": refs}],
                "parameters": {
                    "sampleCount": p.get("n").and_then(Value::as_u64).unwrap_or(1),
                    "editMode": p.get("edit_mode").and_then(Value::as_str).unwrap_or("EDIT_MODE_INPAINT_INSERTION"),
                    "maskMode": p.get("mask_mode").and_then(Value::as_str).unwrap_or("MASK_MODE_USER_PROVIDED"),
                    "outputMimeType": p.get("output_format").and_then(Value::as_str).unwrap_or("image/png"),
                }
            });
            Ok(Operation::new(
                format!(
                    "projects/{project}/locations/{location}/publishers/google/models/{}:predict",
                    input.model.id
                ),
                body,
            ))
        }
        "openrouter-audio" => {
            let mut content = vec![json!({"type": "text", "text": input.prompt()?})];
            if mode == "audio-to-audio" && !input.refs.is_empty() {
                let audio_ref = input.one(Kind::Audio, &["audio", "reference", "base"])?;
                content.push(json!({
                    "type": "input_audio",
                    "input_audio": {"data": data(&audio_ref.url)?, "format": p.get("format").and_then(Value::as_str).unwrap_or("mp3")}
                }));
            }
            let mut body = json!({
                "model": input.model.id,
                "messages": [{"role": "user", "content": content}],
                "modalities": ["text", "audio"],
            });
            copy_params(&mut body, p, &["temperature", "max_tokens"]);
            Ok(Operation::new("chat/completions", body))
        }
        _ => Err(invalid("Unsupported provider contract.")),
    }
}

// H3 uses the OpenAI-shaped v1 endpoint, not the image-01 contract.
fn h3_image(input: &Input<'_>) -> Result<Operation> {
    let p = input.parameters;
    let bad = || invalid("Choose valid MiniMax H3 image controls; exactly one output is supported.");
    let map = p.as_object().ok_or_else(bad)?;
    if map.keys().any(|key| {
        !allowed_fields("minimax-h3-image")
            .split_ascii_whitespace()
            .any(|field| field == key)
    }) || p.get("n").is_some_and(|n| n.as_u64() != Some(1))
    {
        return Err(bad());
    }
    for (key, choices) in [
        ("area", &["1K", "2K", "4K"][..]),
        ("resolution", &["1K", "2K", "4K"][..]),
        ("output_format", &["png", "jpeg", "jpg", "webp"][..]),
        ("response_format", &["url", "b64_json"][..]),
    ] {
        if p
            .get(key)
            .is_some_and(|v| !v.as_str().is_some_and(|s| choices.contains(&s)))
        {
            return Err(bad());
        }
    }
    if p.get("area").is_some() && p.get("resolution").is_some() && p["area"] != p["resolution"] {
        return Err(bad());
    }
    let area = p.get("area").or_else(|| p.get("resolution"));
    let size = p
        .get("size")
        .map(|v| v.as_str().ok_or_else(bad))
        .transpose()?;
    let ratio = p
        .get("aspect_ratio")
        .map(|v| v.as_str().ok_or_else(bad))
        .transpose()?;
    if let Some(size) = size.filter(|s| *s != "auto") {
        let (w, h) = size.split_once('x').ok_or_else(bad)?;
        let w: u64 = w.parse().map_err(|_| bad())?;
        let h: u64 = h.parse().map_err(|_| bad())?;
        if area.is_some()
            || ratio.is_some()
            || w == 0
            || h == 0
            || !w
                .checked_mul(h)
                .is_some_and(|n| (655_360..=20_000_000).contains(&n))
            || w.max(h) > 3 * w.min(h)
        {
            return Err(bad());
        }
    }
    if let Some(ratio) = ratio.filter(|r| *r != "auto") {
        let (x, y) = ratio.split_once(':').ok_or_else(bad)?;
        let x: u64 = x.parse().map_err(|_| bad())?;
        let y: u64 = y.parse().map_err(|_| bad())?;
        if !(1..=300).contains(&x) || !(1..=300).contains(&y) || x.max(y) > 3 * x.min(y) {
            return Err(bad());
        }
    }
    if p
        .get("disable_prompt_enhanced")
        .is_some_and(|v| !v.is_boolean())
        || (p["disable_prompt_enhanced"] == true
            && size.is_none_or(|s| s == "auto")
            && ratio.is_none_or(|r| r == "auto"))
        || p
            .get("output_compression")
            .is_some_and(|v| !v.as_u64().is_some_and(|n| n <= 100))
    {
        return Err(bad());
    }
    let mut body = json!({"model":input.model.id,"prompt":input.prompt()?,"n":1,"stream":false});
    copy_params(
        &mut body,
        p,
        &[
            "size",
            "aspect_ratio",
            "output_format",
            "response_format",
            "disable_prompt_enhanced",
            "output_compression",
        ],
    );
    if let Some(area) = area {
        body["area"] = area.clone();
    }
    Ok(Operation::new("images/generations", body))
}

/// Decode synchronous response payloads for `legacy_ext` engines.
pub fn parse_sync(engine: &str, kind: Kind, obj: &Value) -> Result<Vec<super::Artifact>> {
    use super::replies::{artifact, bytes, encoded};
    use super::unexpected;
    match engine {
        "minimax-h3-image" => {
            let items = obj["data"].as_array().ok_or_else(unexpected)?;
            let [item] = items.as_slice() else {
                return Err(unexpected());
            };
            if item.get("error").is_some_and(|v| !v.is_null())
                || obj["usage"]
                    .get("generated_images")
                    .is_some_and(|v| v.as_u64() != Some(1))
            {
                return Err(unexpected());
            }
            match (item["url"].as_str(), item["b64_json"].as_str()) {
                (Some(url), None) => Ok(vec![artifact(kind, url)?]),
                (None, Some(image)) => Ok(vec![encoded(kind, image)?]),
                _ => Err(unexpected()),
            }
        }
        "minimax-image" => {
            if let Some(arr) = obj["data"]["image_base64"].as_array() {
                let mut out = Vec::new();
                for v in arr {
                    out.push(encoded(kind, v.as_str().ok_or_else(unexpected)?)?);
                }
                return if out.is_empty() {
                    Err(unexpected())
                } else {
                    Ok(out)
                };
            }
            if let Some(arr) = obj["data"]["image_urls"].as_array() {
                let mut out = Vec::new();
                for v in arr {
                    out.push(artifact(kind, v.as_str().ok_or_else(unexpected)?)?);
                }
                return if out.is_empty() {
                    Err(unexpected())
                } else {
                    Ok(out)
                };
            }
            Err(unexpected())
        }
        "minimax-speech" => {
            let hex = obj["data"]["audio"].as_str().ok_or_else(unexpected)?;
            if hex.len() < 8 || hex.len() % 2 != 0 {
                return Err(unexpected());
            }
            let mut raw = Vec::with_capacity(hex.len() / 2);
            for chunk in hex.as_bytes().as_chunks::<2>().0 {
                let s = std::str::from_utf8(chunk).map_err(|_| unexpected())?;
                raw.push(u8::from_str_radix(s, 16).map_err(|_| unexpected())?);
            }
            Ok(vec![bytes(Kind::Audio, &raw)?])
        }
        "deep-bria-image" => {
            if let Some(url) = obj["image_url"]
                .as_str()
                .or_else(|| obj["images"][0].as_str())
            {
                return Ok(vec![artifact(kind, url)?]);
            }
            Err(unexpected())
        }
        "deep-music" => {
            let raw = obj["audio_url"]
                .as_str()
                .or_else(|| obj["audio"].as_str())
                .ok_or_else(unexpected)?;
            if raw.starts_with("https://") {
                Ok(vec![artifact(Kind::Audio, raw)?])
            } else {
                Ok(vec![encoded(Kind::Audio, raw)?])
            }
        }
        "eleven-voice-design" => {
            let b64 = obj["previews"][0]["audio_base_64"]
                .as_str()
                .ok_or_else(unexpected)?;
            Ok(vec![encoded(Kind::Audio, b64)?])
        }
        "openrouter-audio" => {
            let b64 = obj["choices"][0]["message"]["audio"]["data"]
                .as_str()
                .ok_or_else(unexpected)?;
            Ok(vec![encoded(Kind::Audio, b64)?])
        }
        _ => Err(unexpected()),
    }
}

#[cfg(test)]
#[path = "legacy_ext_tests.rs"]
mod tests;
