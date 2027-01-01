//! Luma Agents image generation is a separate API and credential from Dream Machine.
use super::{Input, Operation, Outcome, replies, transport::Session, unexpected};
use crate::{
    config::{PinnedConnection, managed::validate_luma_agents_profile},
    error::{NumeraError, Result},
    http::api::ApiResponse,
    media::Kind,
    router::catalog::{Model, invalid},
};
use reqwest::Method;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

pub(super) const ENGINE: &str = "luma-agents-image";
const RATIOS: &[&str] = &[
    "3:1", "2:1", "16:9", "3:2", "1:1", "2:3", "9:16", "1:2", "1:3",
];
const PORTRAIT: &[&str] = &["2:3", "9:16", "1:2", "1:3"];

fn supported_model(model: &Model) -> bool {
    model.provider == "luma-agents"
        && model.engine == ENGINE
        && matches!(model.id.as_str(), "uni-1" | "uni-1-max")
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    validate_luma_agents_profile(input.connection)?;
    if !supported_model(input.model)
        || input.request.mode != "text-to-image"
        || !input.request.references.is_empty()
        || !input.refs.is_empty()
    {
        return Err(invalid("Choose a Luma Agents text-to-image model without references."));
    }
    let prompt = input.prompt()?;
    if prompt.chars().count() > 6000 || prompt.contains('\0') {
        return Err(invalid("Luma Agents prompts support 1–6000 characters."));
    }
    let parameters = input
        .parameters
        .as_object()
        .ok_or_else(|| invalid("Use parameter values."))?;
    let mut body = json!({"model":input.model.id,"type":"image","prompt":prompt});
    for (key, raw) in parameters {
        match key.as_str() {
            // This connector submits one generation only, never an automatic paid batch.
            "count" if raw.as_u64() == Some(1) => {}
            "aspect_ratio" if raw.is_null() => {}
            "output_format" if raw.is_null() => {}
            "aspect_ratio" if raw.as_str().is_some_and(|v| RATIOS.contains(&v)) => {
                body[key] = raw.clone();
            }
            "style" if matches!(raw.as_str(), Some("auto" | "manga")) => {
                body[key] = raw.clone();
            }
            "output_format" if matches!(raw.as_str(), Some("png" | "jpeg")) => {
                body[key] = raw.clone();
            }
            _ => return Err(invalid("An option is invalid or unsupported by this Luma Agents route.")),
        }
    }
    if body["style"] == "manga"
        && body["aspect_ratio"].as_str().is_some_and(|v| !PORTRAIT.contains(&v))
    {
        return Err(invalid("Luma Agents manga style requires a portrait aspect ratio."));
    }
    Ok(Operation::new("generations", body))
}

fn uuid(raw: &str) -> bool {
    raw.len() == 36 && uuid::Uuid::parse_str(raw).is_ok_and(|id| id.to_string() == raw)
}

fn response(model: &Model, raw: ApiResponse, expected: Option<&str>) -> Result<Outcome> {
    let expected_status = if expected.is_some() { 200 } else { 201 };
    if !supported_model(model) || raw.status != expected_status {
        return Err(unexpected());
    }
    let data = replies::json_body(&raw)?;
    let id = data["id"]
        .as_str()
        .filter(|id| uuid(id))
        .ok_or_else(unexpected)?;
    if expected.is_some_and(|want| want != id)
        || data["model"] != model.id
        || data["type"] != "image"
        || data["is_fallback"] == true
    {
        return Err(unexpected());
    }
    match data["state"].as_str() {
        Some("queued" | "processing") => {
            Ok(Outcome::Pending(if expected.is_some() {
                Value::Null
            } else {
                json!({"kind":"generator","engine":ENGINE,"id":id,"detail":{}})
            }))
        }
        Some("failed") => Ok(Outcome::Failed("failed")),
        Some("completed") => {
            let [image] = data["output"].as_array().ok_or_else(unexpected)?.as_slice() else {
                return Err(unexpected());
            };
            let url = image["url"].as_str().ok_or_else(unexpected)?;
            if image["type"] != "image" || !url.starts_with("https://") {
                return Err(unexpected());
            }
            Ok(Outcome::Complete(vec![replies::artifact(Kind::Image, url)?]))
        }
        _ => Err(unexpected()),
    }
}

fn validate_pin(pinned: &PinnedConnection) -> Result<()> {
    validate_luma_agents_profile(pinned.value())?;
    let headers = pinned.headers();
    if headers.len() != 1
        || !headers.get("Authorization").is_some_and(|value| {
            value.strip_prefix("Bearer ").is_some_and(|secret| !secret.is_empty())
        })
    {
        return Err(NumeraError::new(
            "missing_credentials",
            "Select the separate Luma Agents API credential.",
        ));
    }
    Ok(())
}

async fn post(session: &Session<'_>, data: Value) -> Result<Outcome> {
    let raw = session.read(Method::POST, "generations", json!({}), data).await?;
    response(session.model, raw, None)
}

async fn get(session: &Session<'_>, id: &str) -> Result<Outcome> {
    if !uuid(id) {
        return Err(unexpected());
    }
    let raw = session.get(&format!("generations/{id}")).await?;
    response(session.model, raw, Some(id))
}

pub(super) async fn submit(
    input: &Input<'_>,
    pinned: &PinnedConnection,
    operation: Operation,
    max: usize,
    cancel: &CancellationToken,
) -> Result<Outcome> {
    validate_pin(pinned)?;
    if prepare(input)?.identity() != operation.identity() {
        return Err(invalid("The prepared Luma Agents request has changed."));
    }
    post(&Session { model: input.model, pinned, cancel, max }, operation.data).await
}

pub(super) async fn poll(
    row: &Model,
    handle: &Value,
    pinned: &PinnedConnection,
    max: usize,
    cancel: &CancellationToken,
) -> Result<Outcome> {
    validate_pin(pinned)?;
    if !supported_model(row) || handle["kind"] != "generator" || handle["engine"] != ENGINE {
        return Err(unexpected());
    }
    let id = handle["id"]
        .as_str()
        .filter(|id| uuid(id))
        .ok_or_else(unexpected)?;
    get(&Session { model: row, pinned, cancel, max }, id).await
}

#[cfg(test)]
#[path = "luma_agents_tests.rs"]
mod tests;
