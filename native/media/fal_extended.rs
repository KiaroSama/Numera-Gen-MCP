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

pub(super) fn model(endpoint: &str) -> Option<&'static Model> {
    catalog::get()
        .ok()?
        .model("fal", endpoint)
        .ok()
        .filter(|row| row.engine == "fal-schema")
}

pub(super) fn spec(endpoint: &str) -> Option<Spec> {
    let row = model(endpoint)?;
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
    if key == "image_size"
        && let Some(object) = value.as_object()
    {
        return object.len() == 2
            && ["width", "height"]
                .iter()
                .all(|k| value[*k].as_u64().is_some_and(|n| (1..=4096).contains(&n)));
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
mod tests {
    use super::*;
    #[test]
    fn exact_contract_inputs() -> Result<()> {
        let sample = |role: &str| Reference {
            kind: Kind::Image,
            role: role.to_owned(),
            url: "data:image/png;base64,AA==".into(),
        };
        for m in catalog::get()?
            .group("fal")
            .filter(|m| m.engine == "fal-schema")
        {
            let mode = &m.modes[0];
            let prompt = (!m.id.ends_with("draft-to-video") && !m.id.ends_with("upsample"))
                .then_some("Field study");
            let refs = match mode.as_str() {
                "image-to-image" => vec![sample("image")],
                "image-to-video" => vec![sample("first_frame"), sample("last_frame")],
                _ => vec![],
            };
            let params = if m.id.ends_with("draft-to-video") {
                json!({"draft_id":"draft-7"})
            } else if m.id.contains("kling-video") {
                json!({"duration":3})
            } else {
                json!({})
            };
            let request = super::super::fal::prepare(&m.id, mode, prompt, &refs, &params)?;
            assert!(request.is_object());
            assert!(prepare(m, mode, prompt, &refs, &json!({"unrecognized":1})).is_err());
            assert!(prepare(m, mode, prompt, &[sample("mask")], &params).is_err());
        }
        let row = catalog::get()?.model("fal", "fal-ai/nano-banana-3/edit")?;
        for bad in [
            json!({"num_images":0}),
            json!({"resolution":"9K"}),
            json!({"enable_web_search":1}),
            json!({"num_images":1.1}),
        ] {
            assert!(
                prepare(
                    row,
                    "image-to-image",
                    Some("edit"),
                    &[sample("image")],
                    &bad
                )
                .is_err()
            );
        }
        let edit = prepare(
            row,
            "image-to-image",
            Some("edit"),
            &[sample("base"), sample("mask")],
            &json!({"resolution":"8K","num_images":1}),
        )?;
        assert!(edit["mask_url"].is_string());

        // validate_field & prepare error clauses
        assert!(!validate_field("x", &json!(1), &Value::Null));
        assert!(validate_field(
            "image_size",
            &json!({"width":512,"height":512}),
            &json!({"type":"object"})
        ));
        assert!(!validate_field(
            "image_size",
            &json!({"width":0,"height":512}),
            &json!({"type":"object"})
        ));
        assert!(validate_field(
            "s",
            &json!("hi"),
            &json!({"type":"string","max_length":4})
        ));
        assert!(!validate_field(
            "s",
            &json!("   "),
            &json!({"type":"string"})
        ));
        assert!(!validate_field(
            "s",
            &json!("a\0b"),
            &json!({"type":"string"})
        ));
        assert!(!validate_field(
            "s",
            &json!("abcdef"),
            &json!({"type":"string","max_length":4})
        ));
        assert!(validate_field(
            "n",
            &json!(2.5),
            &json!({"type":"number","min":1.0,"max":5.0})
        ));
        assert!(!validate_field(
            "n",
            &json!(0.5),
            &json!({"type":"number","min":1.0,"max":5.0})
        ));
        assert!(!validate_field(
            "n",
            &json!(9.0),
            &json!({"type":"number","min":1.0,"max":5.0})
        ));
        assert!(!validate_field(
            "u",
            &json!("x"),
            &json!({"type":"unknown"})
        ));

        let too_many: serde_json::Map<String, Value> =
            (0..33).map(|i| (format!("k{i}"), json!(1))).collect();
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("e"),
                &[sample("image")],
                &Value::Object(too_many)
            )
            .is_err()
        );
        assert!(
            prepare(
                row,
                "image-to-image",
                Some(" "),
                &[sample("image")],
                &json!({})
            )
            .is_err()
        );
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("a\0b"),
                &[sample("image")],
                &json!({})
            )
            .is_err()
        );
        assert!(prepare(row, "image-to-image", None, &[sample("image")], &json!({})).is_err());
        assert!(prepare(row, "image-to-image", Some("e"), &[], &json!({})).is_err());
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("e"),
                &[sample("image"), sample("mask"), sample("mask")],
                &json!({})
            )
            .is_err()
        );
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("e"),
                &[sample("image"), sample("mask")],
                &json!({})
            )
            .is_ok()
        );
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("e"),
                &[Reference {
                    kind: Kind::Image,
                    role: "image".into(),
                    url: String::new()
                }],
                &json!({})
            )
            .is_err()
        );
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("e"),
                &[Reference {
                    kind: Kind::Video,
                    role: "image".into(),
                    url: "https://x".into()
                }],
                &json!({})
            )
            .is_err()
        );
        assert!(
            prepare(
                row,
                "image-to-image",
                Some("e"),
                &[Reference {
                    kind: Kind::Image,
                    role: "image".into(),
                    url: "a\nb".into()
                }],
                &json!({})
            )
            .is_err()
        );

        let t2i = catalog::get()?
            .group("fal")
            .find(|m| m.engine == "fal-schema" && m.modes.iter().any(|s| s == "text-to-image"))
            .unwrap();
        assert!(
            prepare(
                t2i,
                "text-to-image",
                Some("p"),
                &[sample("image")],
                &json!({})
            )
            .is_err()
        );
        let draft = catalog::get()?
            .group("fal")
            .find(|m| m.engine == "fal-schema" && m.id.ends_with("draft-to-video"))
            .unwrap();
        assert!(
            prepare(
                draft,
                &draft.modes[0],
                None,
                &[],
                &json!({"draft_id":"bad/id"})
            )
            .is_err()
        );
        assert!(
            prepare(
                draft,
                &draft.modes[0],
                Some("no"),
                &[],
                &json!({"draft_id":"ok-1"})
            )
            .is_err()
        );
        let kling = catalog::get()?
            .group("fal")
            .find(|m| {
                m.engine == "fal-schema"
                    && m.id.contains("kling-video")
                    && !m.id.ends_with("draft-to-video")
            })
            .unwrap();
        assert!(prepare(kling, &kling.modes[0], Some("p"), &[], &json!({})).is_err());
        let i2v = catalog::get()?
            .group("fal")
            .find(|m| m.engine == "fal-schema" && m.modes.iter().any(|s| s == "image-to-video"))
            .unwrap();
        assert!(
            prepare(
                i2v,
                "image-to-video",
                None,
                &[sample("last_frame")],
                &json!({"duration":3})
            )
            .is_err()
        );
        Ok(())
    }
}
