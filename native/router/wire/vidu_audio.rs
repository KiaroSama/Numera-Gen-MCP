//! The documented Vidu Audio 1.0 text-to-audio task contract.
use super::{
    Input, Operation, Outcome,
    replies::{artifact, values},
    safe_id, unexpected,
};
use crate::{
    compat::value::Value as ConfigValue, error::Result, media::Kind, router::catalog::invalid,
};
use serde_json::{Value, json};
use std::collections::HashMap;

const BASE: &str = "https://api.vidu.com/ent/v2";
const MODEL: &str = "audio1.0";

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    if input.model.provider != "vidu"
        || input.model.id != MODEL
        || input.request.mode != "text-to-audio"
        || !input.refs.is_empty()
        || !input.request.references.is_empty()
    {
        return Err(invalid("Vidu Audio 1.0 accepts text input only."));
    }
    let prompt = input.prompt()?;
    if prompt.chars().count() > 1500 || prompt.contains('\0') {
        return Err(invalid(
            "Vidu Audio 1.0 accepts a prompt up to 1500 characters.",
        ));
    }
    let params = input
        .parameters
        .as_object()
        .ok_or_else(|| invalid("Enter Vidu audio controls."))?;
    if params
        .keys()
        .any(|key| !matches!(key.as_str(), "duration" | "seed" | "n"))
        || params
            .get("n")
            .is_some_and(|value| value.as_u64() != Some(1))
    {
        return Err(invalid(
            "This Vidu audio route accepts duration, seed, and one output.",
        ));
    }
    let duration = match params.get("duration") {
        Some(value) => value
            .as_u64()
            .filter(|n| (2..=10).contains(n))
            .ok_or_else(|| invalid("Choose a whole Vidu audio duration of 2 to 10 seconds."))?,
        None => 10,
    };
    let mut body = json!({"model": MODEL, "prompt": prompt, "duration": duration});
    if let Some(seed) = params.get("seed") {
        let seed = seed
            .as_u64()
            .filter(|n| *n <= u64::from(u32::MAX))
            .ok_or_else(|| {
                invalid("Choose a non-negative Vidu audio seed within the local integer range.")
            })?;
        body["seed"] = json!(seed);
    }
    Ok(Operation::new("text2audio", body))
}

/// The current managed Vidu profile historically snapshots bearer credentials.
/// Scope the conversion to this new engine's official endpoint; the direct provider
/// authentication fix may already have supplied Token, and explicit relay/header
/// authentication must remain unchanged.
pub(super) fn adjust_headers(
    connection: &ConfigValue,
    headers: &mut HashMap<String, String>,
) -> Result<()> {
    if connection["provider"] != "vidu"
        || connection["auth"]["type"] != "bearer"
        || !connection["baseUrl"]
            .as_str()
            .is_some_and(|base| base.trim_end_matches('/') == BASE)
    {
        return Ok(());
    }
    let value = headers.get_mut("Authorization").ok_or_else(unexpected)?;
    if value
        .strip_prefix("Bearer ")
        .is_some_and(|key| !key.is_empty())
    {
        value.replace_range(..6, "Token");
    } else if value.strip_prefix("Token ").is_none_or(str::is_empty) {
        return Err(unexpected());
    }
    Ok(())
}

pub(super) fn parse_submit(obj: &Value) -> Result<Outcome> {
    if obj["model"] != MODEL || obj["is_fallback"] == true {
        return Err(unexpected());
    }
    let id = obj["task_id"]
        .as_str()
        .filter(|id| safe_id(id))
        .ok_or_else(unexpected)?;
    match obj["state"].as_str() {
        Some("failed") => Ok(Outcome::Failed("failed")),
        Some("created" | "queueing" | "processing" | "success") => Ok(Outcome::Pending(
            json!({"kind":"generator","engine":"vidu-audio","id":id,"detail":{}}),
        )),
        _ => Err(unexpected()),
    }
}

pub(super) fn parse_poll(id: &str, obj: &Value) -> Result<Outcome> {
    if obj["id"] != id
        || obj["is_fallback"] == true
        || obj.get("model").is_some_and(|value| value != MODEL)
    {
        return Err(unexpected());
    }
    match obj["state"].as_str() {
        Some("created" | "queueing" | "processing") => Ok(Outcome::Pending(Value::Null)),
        Some("failed") => Ok(Outcome::Failed("failed")),
        Some("success") => {
            if obj["err_code"]
                .as_str()
                .is_some_and(|code| !code.is_empty())
            {
                return Err(unexpected());
            }
            let items = values(&obj["creations"])?
                .iter()
                .map(|part| {
                    let url = part["url"]
                        .as_str()
                        .filter(|url| url.starts_with("https://"))
                        .ok_or_else(unexpected)?;
                    artifact(Kind::Audio, url)
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Outcome::Complete(items))
        }
        _ => Err(unexpected()),
    }
}

#[cfg(test)]
#[path = "vidu_audio_tests.rs"]
mod tests;
