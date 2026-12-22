//! Map image tools onto typed media routes. The selected provider still owns validation.
use crate::compat::value::{Value, json};
use crate::error::{NumeraError, Result};

/// Check both typed media adapters. Uses the same model routing as the
/// generation path so both agree on the connection; routing errors surface from that path.
pub fn selected(config: &crate::config::Config, args: &Value) -> bool {
    config
        .select_for_model(
            args.get("connection").and_then(Value::as_str),
            args.get("model"),
        )
        .map(|(_, c)| c["adapter"] == "fal-queue" || c["adapter"] == "generator")
        .unwrap_or(false)
}

pub fn to_media_request(args: &Value, operation: &str) -> Result<Value> {
    map_request(args, operation, None)
}

pub fn map_request(
    args: &Value,
    operation: &str,
    model: Option<&crate::router::catalog::Model>,
) -> Result<Value> {
    let mut cleaned = args.clone();
    if let Some(obj) = cleaned.as_object_mut() {
        let nulls: Vec<_> = obj
            .iter()
            .filter(|(_, v)| v.is_null())
            .map(|(k, _)| k.clone())
            .collect();
        for k in nulls {
            obj.remove(&k);
        }
    }
    let parsed = crate::files::editing::request(super::request::parse(cleaned)?, operation)?;
    for key in [
        "size",
        "quality",
        "background",
        "frame_count",
        "frame_duration_ms",
        "aspect_ratio",
        "mask",
        "mask_mode",
        "edit_region",
        "upscale",
        "target_language",
        "preserve_subject",
        "preserve_style",
    ] {
        if model.is_some()
            && matches!(
                key,
                "size"
                    | "quality"
                    | "background"
                    | "aspect_ratio"
                    | "mask"
                    | "target_language"
                    | "upscale"
            )
        {
            continue;
        }
        if parsed.get(key).is_some_and(|v| !v.is_null()) {
            return Err(NumeraError::new(
                "unsupported_parameter",
                &format!("This route cannot forward {key}. Check the provider controls."),
            ));
        }
    }
    let refs = parsed["reference_images"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if operation == "edit" && refs.is_empty() {
        return Err(NumeraError::new(
            "invalid_input",
            "Editing requires source images.",
        ));
    }
    let mut out = json!({
        "mode": if refs.is_empty() { "text-to-image" } else { "image-to-image" },
        "prompt": parsed["prompt"],
    });
    let mut parameters = json!({});
    for key in ["image_size", "output_format", "seed", "negative_prompt"] {
        if let Some(v) = parsed.get(key).filter(|v| !v.is_null()) {
            parameters[key] = v.clone();
        }
    }
    if let Some(model) = model {
        for key in ["size", "aspect_ratio", "quality", "background"] {
            if let Some(value) = parsed.get(key) {
                parameters[key] = value.clone();
            }
        }
        if let Some(size) = parsed.get("image_size")
            && matches!(
                model.engine.as_str(),
                "gemini-image" | "grok-image" | "openrouter-image" | "venice-image" | "venice-edit"
            )
        {
            parameters["resolution"] = size.clone();
            parameters
                .as_object_mut()
                .ok_or_else(NumeraError::runtime)?
                .remove("image_size");
        }
        if model.engine == "venice-image"
            && let Some(fmt) = parsed.get("output_format")
        {
            parameters["format"] = fmt.clone();
            parameters
                .as_object_mut()
                .ok_or_else(NumeraError::runtime)?
                .remove("output_format");
        }
    }
    if parsed["count"].as_u64().is_some_and(|n| n > 1) {
        let count_key = match model.map(|m| m.engine.as_str()) {
            None | Some("ideogram") => "num_images",
            Some("venice-image") => "variants",
            Some("novel-image") => "n_samples",
            Some("pixai-image") => "batchSize",
            Some("replicate") => "num_outputs",
            _ => "n",
        };
        parameters[count_key] = parsed["count"].clone();
    }
    if let Some(options) = parsed["provider_options"].as_object() {
        for (k, v) in options {
            if model.is_some() && k.as_str().is_some_and(|s| parameters.get(s).is_some()) {
                return Err(NumeraError::new(
                    "invalid_input",
                    "Supply each image control only once.",
                ));
            }
            if let Some(o) = parameters.as_object_mut() {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    out["parameters"] = parameters;
    let mut references = Vec::new();
    for r in &refs {
        let field = r["type"].as_str().unwrap_or("");
        if !["output_id", "path", "url", "data_url"].contains(&field) {
            return Err(NumeraError::new(
                "invalid_input",
                "Invalid reference source.",
            ));
        }
        let mut item = json!({"kind":"image","role":"image"});
        item[field] = r[field].clone();
        references.push(item);
    }
    if let Some(mask) = parsed.get("mask") {
        let key = mask["type"].as_str().ok_or_else(NumeraError::runtime)?;
        let mut item = json!({"kind":"image","role":"mask"});
        item[key] = mask[key].clone();
        references.push(item);
    }
    out["references"] = Value::Array(references);
    for key in [
        "connection",
        "model",
        "request_id",
        "wait",
        "output_subdirectory",
        "filename_prefix",
    ] {
        if let Some(v) = parsed.get(key).filter(|v| !v.is_null()) {
            out[key] = v.clone();
        }
    }
    Ok(out)
}
