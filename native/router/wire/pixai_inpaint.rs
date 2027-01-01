//! Registered-media-only PixAI v2 inpaint and redraw contract.
//! No input upload or public URL substitution is performed for this route.
use super::{
    Input, Operation, Outcome,
    replies::{artifact, json_body},
    safe_id,
    transport::Session,
    unexpected,
};
use crate::{
    error::Result,
    media::{Kind, fal::Artifact},
    router::catalog::{Model, invalid},
    services::media_request::Request,
};
use reqwest::Method;
use serde_json::{Value, json};

pub(crate) fn registered(row: &Model) -> bool {
    row.provider == "pixai" && row.engine == "pixai-image" && row.id == "tsubaki-inpaint"
}

pub(super) fn direct_base(base: &str) -> bool {
    base.trim_end_matches('/') == "https://api.pixai.art/v2"
}

fn media_id(value: &Value) -> Option<&str> {
    value.as_str().filter(|id| safe_id(id))
}

pub(crate) fn validate_request(request: &Request, parameters: &Value) -> Result<()> {
    if request.mode != "image-to-image" || !request.references.is_empty() {
        return Err(invalid(
            "PixAI inpaint uses existing PixAI media IDs, not raw image references or uploads.",
        ));
    }
    let params = parameters
        .as_object()
        .ok_or_else(|| invalid("Expected PixAI inpaint parameters."))?;
    if params.keys().any(|k| {
        !matches!(
            k.as_str(),
            "fillType" | "baseImageMediaId" | "maskMediaId" | "maskedImageMediaId" | "strength" | "seed"
        )
    }) {
        return Err(invalid("An option is not supported for registered PixAI inpaint."));
    }
    let fill = parameters["fillType"].as_str();
    if !matches!(fill, Some("inpaint" | "outpaint"))
        || media_id(&parameters["baseImageMediaId"]).is_none()
    {
        return Err(invalid("Provide fillType and an existing PixAI baseImageMediaId."));
    }
    let mask = params.get("maskMediaId");
    let masked = params.get("maskedImageMediaId");
    if mask.is_some() != masked.is_some()
        || mask.is_some_and(|id| media_id(id).is_none())
        || masked.is_some_and(|id| media_id(id).is_none())
        || (fill == Some("outpaint") && mask.is_none())
    {
        return Err(invalid(
            "Provide both maskMediaId and maskedImageMediaId for a masked edit or outpaint; omit both for redraw.",
        ));
    }
    if params.get("strength").is_some_and(|v| {
        v.as_f64().is_none_or(|n| {
            !(0.0..=1.0).contains(&n) || (n * 100.0 - (n * 100.0).round()).abs() > 1e-9
        })
    }) {
        return Err(invalid("Use strength from 0 to 1 in increments of 0.01."));
    }
    if params.get("seed").is_some_and(|v| {
        v.as_u64().is_none_or(|n| n > u64::from(u32::MAX))
    }) {
        return Err(invalid("Use a nonnegative whole seed within the local supported range."));
    }
    if request.prompt.as_ref().is_some_and(|p| p.encode_utf16().count() > 10_000 || p.contains('\0')) {
        return Err(invalid("PixAI inpaint accepts an optional prompt of at most 10000 characters."));
    }
    Ok(())
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    if !registered(input.model)
        || !input.connection["baseUrl"].as_str().is_some_and(direct_base)
        || !input.refs.is_empty()
    {
        return Err(invalid("Use the direct PixAI v2 connection and existing media IDs."));
    }
    validate_request(input.request, input.parameters)?;
    let mut body = input.parameters.clone();
    body["modelPreset"] = json!("v1");
    if let Some(prompt) = &input.request.prompt {
        body["prompt"] = json!(prompt);
    }
    Ok(Operation::new("gen-task/inpaint", body))
}

pub(super) fn validate_task(id: &str, obj: &Value) -> Result<()> {
    if obj["id"] != id || obj["taskKind"] != "inpaint" || obj["is_fallback"] == true {
        return Err(unexpected());
    }
    Ok(())
}

fn image_url(value: &Value) -> Result<Artifact> {
    let url = value
        .as_str()
        .filter(|url| url.starts_with("https://"))
        .ok_or_else(unexpected)?;
    artifact(Kind::Image, url)
}

pub(super) enum Completed {
    Artifact(Artifact),
    Lookup(String),
}

pub(super) fn completed(obj: &Value) -> Result<Completed> {
    let outputs = obj["outputs"].as_object().ok_or_else(unexpected)?;
    let id = match outputs.get("mediaIds") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let ids = value.as_array().ok_or_else(unexpected)?;
            match ids.as_slice() {
                [] => None,
                [id] => Some(media_id(id).ok_or_else(unexpected)?),
                _ => return Err(unexpected()),
            }
        }
    };
    let urls = match outputs.get("mediaUrls") {
        None | Some(Value::Null) => &[][..],
        Some(value) => value.as_array().ok_or_else(unexpected)?.as_slice(),
    };
    match urls {
        [url] => Ok(Completed::Artifact(image_url(url)?)),
        [] => Ok(Completed::Lookup(id.ok_or_else(unexpected)?.into())),
        _ => Err(unexpected()),
    }
}

pub(super) fn resolved_media(id: &str, response: &Value) -> Result<Outcome> {
    let items = response
        .as_array()
        .filter(|items| !items.is_empty() && items.len() <= 100)
        .ok_or_else(unexpected)?;
    let mut matches = items.iter().filter(|item| item["id"] == id);
    let item = matches.next().ok_or_else(unexpected)?;
    if matches.next().is_some() || item["type"] != "IMAGE" {
        return Err(unexpected());
    }
    Ok(Outcome::Complete(vec![image_url(&item["fileUrl"])?]))
}

pub(super) async fn finish_completed(session: &Session<'_>, obj: &Value) -> Result<Outcome> {
    match completed(obj)? {
        Completed::Artifact(file) => Ok(Outcome::Complete(vec![file])),
        Completed::Lookup(media_id) => {
            let response = session
                .read(
                    Method::GET,
                    "media/batch",
                    json!({"ids":media_id}),
                    Value::Null,
                )
                .await?;
            if response.status != 200 {
                return Err(unexpected());
            }
            resolved_media(&media_id, &json_body(&response)?)
        }
    }
}

#[cfg(test)]
#[path = "pixai_inpaint_tests.rs"]
mod tests;
