//! Replicate's per-model input names and types are pinned in the catalog.
//! Only the reference pipeline can populate file fields.
use super::{Input, Kind, Model, Operation, PromptRule, Result, Value, invalid, json};

pub(crate) fn prompt_rule(model: &Model) -> PromptRule {
    let Some(key) = model.limits["bindings"]["prompt"].as_str() else {
        return PromptRule::Forbidden;
    };
    if model.limits["required"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v == key))
    {
        PromptRule::Required
    } else {
        PromptRule::Optional
    }
}

fn scalar(spec: &Value, value: &Value) -> bool {
    let valid = match spec["type"].as_str() {
        Some("string") => value
            .as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.len() <= 32768 && !s.contains('\0')),
        Some("boolean") => value.is_boolean(),
        Some("integer") => value.is_i64() || value.is_u64(),
        Some("number") => value.as_f64().is_some_and(f64::is_finite),
        _ => false,
    };
    valid
        && spec["values"].as_array().is_none_or(|a| a.contains(value))
        && spec["min"]
            .as_f64()
            .zip(value.as_f64())
            .is_none_or(|(min, x)| x >= min)
        && spec["max"]
            .as_f64()
            .zip(value.as_f64())
            .is_none_or(|(max, x)| x <= max)
}

fn mapped(input: &Input<'_>) -> Result<Operation> {
    let bindings = &input.model.limits["bindings"];
    let mut body = input.parameters.clone();
    if let (Some(field), Some(text)) = (bindings["prompt"].as_str(), &input.request.prompt) {
        body[field] = json!(text);
    }
    for (index, r) in input.refs.iter().enumerate() {
        let role = match (r.kind, r.role.as_str()) {
            (Kind::Image, "mask") => "mask",
            (Kind::Image, "last_frame" | "end_frame") => "last_frame",
            (Kind::Image, "first_frame") if bindings["first_frame"].is_string() => "first_frame",
            (Kind::Image, "reference") if bindings["reference"].is_string() => "reference",
            (Kind::Image, "image" | "reference" | "base" | "first_frame") => {
                if bindings["image"] == "person_image" && body.get("person_image").is_some() {
                    "reference"
                } else {
                    "image"
                }
            }
            (Kind::Audio, "audio" | "reference") => "audio",
            (Kind::Video, "video" | "reference")
                if bindings["video_mask"].is_string() && body.get("video_url").is_some() =>
            {
                "video_mask"
            }
            (Kind::Video, "video" | "reference") => "video",
            _ => return Err(invalid("Unsupported reference role for this prediction.")),
        };
        let key = bindings[role]
            .as_str()
            .ok_or_else(|| invalid("This prediction cannot use that source."))?;
        let url = if input.model.limits["public_urls"] == true {
            input.public(index)?
        } else {
            &r.url
        };
        if let Some(field) = key.strip_suffix("[]") {
            if body.get(field).is_none() {
                body[field] = json!([]);
            }
            body[field]
                .as_array_mut()
                .ok_or_else(|| invalid("Invalid reference list."))?
                .push(json!(url));
        } else if body.get(key).is_some() {
            return Err(invalid("Duplicate reference for a single source field."));
        } else {
            body[key] = json!(url);
        }
    }
    if let Some(last) = bindings["last_frame"].as_str()
        && body.get(last).is_some()
        && let Some(first) = bindings["first_frame"]
            .as_str()
            .or_else(|| bindings["image"].as_str())
        && body.get(first.trim_end_matches("[]")).is_none()
    {
        return Err(invalid("Supply a start frame before the last frame."));
    }
    Ok(Operation::new(
        format!("models/{}/predictions", input.model.id),
        json!({"input":body}),
    ))
}

pub(crate) fn prediction(input: &Input<'_>) -> Result<Operation> {
    let model = input.model;
    let limits = &model.limits;
    let params = input
        .parameters
        .as_object()
        .filter(|p| p.len() <= 32)
        .ok_or_else(|| invalid("Supply up to 32 model parameters."))?;
    for (key, value) in params {
        if !scalar(&limits["parameters"][key], value) {
            return Err(invalid(
                "Unsupported parameter, type or value for this Replicate model.",
            ));
        }
    }
    match prompt_rule(model) {
        PromptRule::Forbidden if input.request.prompt.is_some() => {
            return Err(invalid("This prediction does not accept a prompt."));
        }
        PromptRule::Required => {
            input.prompt()?;
        }
        _ => {}
    }
    let operation = match model.id.as_str() {
        "prunaai/p-image-edit"
        | "prunaai/p-image-edit-lora"
        | "black-forest-labs/flux-kontext-pro"
        | "black-forest-labs/flux-kontext-max"
        | "flux-kontext-apps/restore-image"
        | "flux-kontext-apps/text-removal"
        | "ideogram-ai/ideogram-4-5-precise-edit"
        | "ideogram-ai/ideogram-4-6-precise-edit" => super::prepare_image(input)?,
        "tencent/hunyuan-3d-3.6"
        | "tencent/hunyuan-3d-3.1"
        | "kwaivgi/kling-v3-motion-control"
        | "kwaivgi/kling-v4.5-preview"
        | "google/veo-3.1"
        | "google/veo-3.1-fast"
        | "google/lyria-4" => super::prepare_media(input)?,
        _ => mapped(input)?,
    };
    let payload = &operation.data()["input"];
    let required = limits["required"]
        .as_array()
        .ok_or_else(|| invalid("Missing Replicate input contract."))?;
    for key in required.iter().filter_map(Value::as_str) {
        if payload.get(key).is_none() {
            return Err(invalid(&format!(
                "This Replicate prediction requires {key}."
            )));
        }
    }
    match model.id.as_str() {
        "prunaai/p-video-avatar" | "prunaai/p-video-2-pro-avatar"
            if payload.get("audio").is_some() == payload.get("voice_script").is_some() =>
        {
            return Err(invalid(
                "Choose either speech audio or a voice script for this avatar.",
            ));
        }
        "google/gemini-omni-1.2-flash"
            if payload["reference_images"]
                .as_array()
                .is_some_and(|a| a.len() > 6)
                || (payload.get("last_frame").is_some()
                    && payload["duration"].as_u64().is_some_and(|d| d > 10)) =>
        {
            return Err(invalid(
                "Use up to six guide images and at most ten seconds with an end frame.",
            ));
        }
        _ => {}
    }
    Ok(operation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::catalog;

    #[test]
    fn scalar_controls_are_typed_bounded_and_never_include_credentials() {
        let catalog = catalog::get().unwrap();
        let speech = &catalog
            .model("replicate", "minimax/speech-2.8-turbo")
            .unwrap()
            .limits["parameters"];
        assert!(scalar(&speech["speed"], &json!(0.5)));
        assert!(!scalar(&speech["speed"], &json!(0.49)));
        assert!(!scalar(&speech["speed"], &json!(2.1)));
        assert!(scalar(&speech["audio_format"], &json!("wav")));
        assert!(!scalar(&speech["audio_format"], &json!("jpeg")));
        assert!(!scalar(&speech["sample_rate"], &json!("24000")));
        assert!(scalar(&speech["sample_rate"], &json!(24000)));
        assert!(!scalar(&speech["unknown"], &json!("value")));
        assert!(!scalar(&speech["voice_id"], &json!(" ")));
        for m in catalog
            .group("replicate")
            .filter(|m| m.engine == "replicate")
        {
            let controls = m.limits["parameters"].as_object().unwrap();
            for k in controls.keys() {
                assert!(!k.contains("api_key") && !k.contains("token") && !k.ends_with("_url"));
            }
            assert!(m.limits["bindings"].is_object() && m.limits["required"].is_array());
        }
    }
}
