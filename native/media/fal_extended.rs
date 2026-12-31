//! Extra queue contracts from per-endpoint OpenAPI, including publisher aliases.
use super::{
    Kind,
    fal::Reference,
    fal_contract::{PrimaryOutput, Spec},
    invalid,
};
use crate::{
    error::Result,
    router::catalog::{self, Model},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub(super) fn model(endpoint: &str) -> Option<&'static Model> {
    catalog::get()
        .ok()?
        .model("fal", endpoint)
        .ok()
        .filter(|row| row.engine == "fal-schema")
}

fn parse_kind(raw: &str) -> Option<Kind> {
    match raw {
        "image" => Some(Kind::Image),
        "video" => Some(Kind::Video),
        "audio" => Some(Kind::Audio),
        "3d" => Some(Kind::Model3d),
        _ => None,
    }
}

pub(super) fn required_roles(endpoint: &str) -> Option<Vec<String>> {
    let row = model(endpoint)?;
    let bindings = row.limits["fal_contract"]["ref_bindings"].as_array()?;
    Some(
        bindings
            .iter()
            .filter(|b| b["required"] == true)
            .filter_map(|b| b["role"].as_str().map(str::to_owned))
            .collect(),
    )
}

pub(super) fn spec(endpoint: &str) -> Option<Spec> {
    let row = model(endpoint)?;
    if let Some(out) = row.limits["fal_contract"]["output"].as_object() {
        let field = out.get("field")?.as_str()?;
        let kind = parse_kind(out.get("kind")?.as_str()?)?;
        let role = out
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or(kind.as_str());
        let array = out.get("array").and_then(Value::as_bool).unwrap_or(false);
        let prompt = !row.limits["fal_contract"]["prompt_field"].is_null();
        return Some(Spec {
            endpoint: row.id.as_str(),
            modes: &[],
            output: kind,
            primary: PrimaryOutput {
                field,
                kind,
                role,
                array,
            },
            side_images: false,
            role: None,
            prompt,
            parameters: &[],
        });
    }
    let (modes, output): (&'static [&'static str], _) = match row.modes.first()?.as_str() {
        "text-to-image" => (&["text-to-image"], Kind::Image),
        "image-to-image" => (&["image-to-image"], Kind::Image),
        "text-to-video" => (&["text-to-video"], Kind::Video),
        "image-to-video" => (&["image-to-video"], Kind::Video),
        "video-to-video" => (&["video-to-video"], Kind::Video),
        _ => return None,
    };
    let image = output == Kind::Image;
    Some(Spec {
        endpoint: row.id.as_str(),
        modes,
        output,
        primary: PrimaryOutput {
            field: if image { "images" } else { "video" },
            kind: output,
            role: output.as_str(),
            array: image,
        },
        side_images: false,
        role: None,
        prompt: !endpoint.ends_with("/draft-to-video") && !endpoint.ends_with("/upsample"),
        parameters: &[],
    })
}

fn validate_field(key: &str, value: &Value, schema: &Value) -> bool {
    if schema.is_null() {
        return false;
    }
    if matches!(key, "image_size" | "video_size")
        && let Some(object) = value.as_object()
    {
        return object.len() == 2
            && ["width", "height"]
                .iter()
                .all(|k| value[*k].as_u64().is_some_and(|n| (1..=14142).contains(&n)));
    }
    if let Some(values) = schema["values"].as_array() {
        return values.contains(value);
    }
    match schema["type"].as_str() {
        Some("string") => value.as_str().is_some_and(|s| {
            !s.trim().is_empty()
                && !s.contains('\0')
                && s.chars().count() <= schema["max_length"].as_u64().unwrap_or(32768) as usize
        }),
        Some("string_array") => value.as_array().is_some_and(|arr| {
            arr.len() <= 64
                && arr.iter().all(|v| {
                    v.as_str()
                        .is_some_and(|s| s.len() <= 4096 && !s.contains('\0'))
                })
        }),
        Some("boolean") => value.is_boolean(),
        Some("integer" | "number") => value.as_f64().is_some_and(|n| {
            n.is_finite()
                && (schema["type"] != "integer" || value.is_i64() || value.is_u64())
                && schema["min"].as_f64().is_none_or(|min| n >= min)
                && schema["max"].as_f64().is_none_or(|max| n <= max)
        }),
        _ => false,
    }
}

fn validate_refs_openapi(
    row: &Model,
    bindings: &[Value],
    prompt_field: Option<&str>,
    prompt_required: bool,
    prompt: Option<&str>,
    refs: &[Reference],
    body: &mut serde_json::Map<String, Value>,
) -> Result<()> {
    let _ = row;
    if prompt_required && prompt.is_none_or(|p| p.trim().is_empty()) {
        return Err(invalid("Supply a prompt."));
    }
    if let Some(text) = prompt {
        let Some(field) = prompt_field else {
            return Err(invalid("This operation does not accept a prompt."));
        };
        if text.trim().is_empty() || text.contains('\0') || text.chars().count() > 65536 {
            return Err(invalid(
                "Check the prompt for empty text, length and invalid characters.",
            ));
        }
        body.insert(field.into(), json!(text));
    }
    if refs.len() > 32 {
        return Err(invalid("Too many fal media references."));
    }
    let mut arrays: HashMap<&str, Vec<String>> = HashMap::new();
    let mut bound_fields: HashSet<&str> = HashSet::new();
    for r in refs {
        if r.url.is_empty() || r.url.len() > 32 * 1024 * 1024 || r.url.contains(['\r', '\n', '\0'])
        {
            return Err(invalid("Choose a valid media reference."));
        }
        let target = bindings
            .iter()
            .filter(|b| {
                let Some(kind) = b["kind"].as_str().and_then(parse_kind) else {
                    return false;
                };
                if kind != r.kind {
                    return false;
                }
                let Some(role) = b["role"].as_str() else {
                    return false;
                };
                let matches_role = role == r.role.as_str()
                    || (r.kind == Kind::Image
                        && matches!(r.role.as_str(), "image" | "base" | "reference")
                        && matches!(role, "image" | "reference"))
                    || (r.kind == Kind::Image
                        && r.role == "image"
                        && role == "first_frame"
                        && !bound_fields.contains(b["field"].as_str().unwrap_or("")))
                    || (r.kind == Kind::Video
                        && matches!(r.role.as_str(), "video" | "base" | "reference")
                        && role == "video")
                    || (r.kind == Kind::Audio
                        && matches!(r.role.as_str(), "audio" | "base" | "reference")
                        && role == "audio");
                if !matches_role {
                    return false;
                }
                let field = b["field"].as_str().unwrap_or("");
                if b["array"] == true {
                    let max = b["max"].as_u64().unwrap_or(16) as usize;
                    arrays.get(field).map_or(0, Vec::len) < max
                } else {
                    !bound_fields.contains(field)
                }
            })
            .min_by_key(|b| {
                let is_req = if b["required"] == true { 0u8 } else { 1u8 };
                let field = b["field"].as_str().unwrap_or("");
                let is_already_bound = if bound_fields.contains(field) {
                    1u8
                } else {
                    0u8
                };
                (is_already_bound, is_req)
            });
        let Some(binding) = target else {
            return Err(invalid(
                "Check media reference kinds, roles and limits for this endpoint.",
            ));
        };
        let field = binding["field"]
            .as_str()
            .ok_or_else(|| invalid("Invalid binding field."))?;
        bound_fields.insert(field);
        if binding["array"] == true {
            arrays.entry(field).or_default().push(r.url.clone());
        } else {
            body.insert(field.into(), json!(r.url));
        }
    }
    for (field, urls) in arrays {
        body.insert(field.into(), json!(urls));
    }
    for b in bindings {
        if b["required"] == true
            && let Some(field) = b["field"].as_str()
            && !bound_fields.contains(field)
        {
            return Err(invalid("A required media reference is missing."));
        }
    }
    Ok(())
}

pub(super) fn prepare(
    row: &Model,
    mode: &str,
    prompt: Option<&str>,
    refs: &[Reference],
    params: &Value,
) -> Result<Value> {
    row.require(mode)?;
    let mut body = params
        .as_object()
        .filter(|map| map.len() <= 32)
        .cloned()
        .ok_or_else(|| invalid("Use a bounded parameter object."))?;
    for (key, value) in &body {
        if !validate_field(key, value, &row.limits["parameters"][key]) {
            return Err(invalid(
                "Check this endpoint's parameter names, types and limits.",
            ));
        }
    }
    if let Some(fc) = row.limits["fal_contract"].as_object() {
        let bindings = fc
            .get("ref_bindings")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let prompt_field = fc.get("prompt_field").and_then(Value::as_str);
        let prompt_required = fc
            .get("prompt_required")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        validate_refs_openapi(
            row,
            bindings,
            prompt_field,
            prompt_required,
            prompt,
            refs,
            &mut body,
        )?;
        return Ok(Value::Object(body));
    }
    let draft = row.id.ends_with("/draft-to-video");
    let upsample = row.id.ends_with("/upsample");
    if draft
        && !body
            .get("draft_id")
            .and_then(Value::as_str)
            .is_some_and(|id| {
                id.len() <= 256
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
    {
        return Err(invalid("Use the ID of an existing draft output."));
    }
    if draft || upsample {
        if prompt.is_some() {
            return Err(invalid("This operation does not accept a prompt."));
        }
    } else if let Some(text) = prompt {
        if text.trim().is_empty() || text.contains('\0') || text.chars().count() > 32768 {
            return Err(invalid(
                "Check the prompt for empty text, length and invalid characters.",
            ));
        }
        body.insert("prompt".into(), json!(text));
    } else if mode != "image-to-video" {
        return Err(invalid("Supply a prompt."));
    }
    if row.id.contains("kling-video/") && !draft && !body.contains_key("duration") {
        return Err(invalid("Choose a duration before requesting a Kling clip."));
    }
    if !mode.starts_with("image-") {
        if !refs.is_empty() {
            return Err(invalid("This endpoint takes no source files."));
        }
        return Ok(Value::Object(body));
    }
    let limit = row.limits["max_references"].as_u64().unwrap_or(1) as usize;
    if refs.is_empty() || refs.len() > limit + usize::from(row.limits["mask"] == true) {
        return Err(invalid("Select the documented number of reference images."));
    }
    let mut sources = Vec::new();
    for (i, r) in refs.iter().enumerate() {
        if r.kind != Kind::Image
            || r.url.is_empty()
            || r.url.len() > 32 * 1024 * 1024
            || r.url.contains(['\r', '\n', '\0'])
        {
            return Err(invalid("Choose a valid image reference."));
        }
        if mode == "image-to-video" {
            let key = match (i, r.role.as_str()) {
                (0, "first_frame" | "image") => "start_image_url",
                (1, "last_frame") => "end_image_url",
                _ => {
                    return Err(invalid(
                        "Select a first frame, followed by an optional last frame.",
                    ));
                }
            };
            body.insert(key.into(), json!(r.url));
        } else {
            match r.role.as_str() {
                "image" | "reference" | "base" if sources.len() < limit => sources.push(&r.url),
                "mask"
                    if row.limits["mask"] == true
                        && !body.contains_key("mask_url")
                        && !sources.is_empty() =>
                {
                    body.insert("mask_url".into(), json!(r.url));
                }
                _ => {
                    return Err(invalid(
                        "Check image order, mask support and the reference limit.",
                    ));
                }
            }
        }
    }
    if mode == "image-to-image" {
        body.insert("image_urls".into(), json!(sources));
    }
    Ok(Value::Object(body))
}

#[cfg(test)]
#[path = "fal_extended_tests.rs"]
mod tests;
