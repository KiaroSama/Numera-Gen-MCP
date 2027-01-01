//! Opt-in direct Grok Image 2.0 background jobs. Poll only the saved request ID.
use super::{Outcome, replies, safe_id, unexpected};
use crate::{error::Result, http::api::ApiResponse, router::catalog::Model};
use serde_json::{Value, json};

pub(super) fn supports(model: &Model) -> bool {
    model.provider == "xai"
        && model.engine == "grok-image"
        && model.id == "grok-imagine-image-2.0"
}

fn has_error(obj: &Value) -> bool {
    obj.get("error").is_some_and(|value| !value.is_null())
}

pub(super) fn submitted(row: &Model, response: &ApiResponse) -> Result<Outcome> {
    if !supports(row) || !(200..300).contains(&response.status) {
        return Err(unexpected());
    }
    let obj = replies::json_body(response)?;
    if has_error(&obj) || obj["is_fallback"] == true {
        return Err(unexpected());
    }
    let id = obj["request_id"]
        .as_str()
        .filter(|id| safe_id(id))
        .ok_or_else(unexpected)?;
    Ok(Outcome::Pending(json!({
        "kind":"generator", "engine":row.engine, "id":id, "detail":{"deferred":true}
    })))
}

pub(super) fn polled(
    row: &Model,
    id: &str,
    base: &str,
    response: ApiResponse,
    max: usize,
) -> Result<Outcome> {
    let obj = replies::json_body(&response)?;
    if !supports(row)
        || obj["request_id"].as_str() != Some(id)
        || obj["is_fallback"] == true
    {
        return Err(unexpected());
    }
    match (response.status, obj["status"].as_str()) {
        (202, Some("pending")) if !has_error(&obj) => Ok(Outcome::Pending(Value::Null)),
        (200, Some("failed")) => Ok(Outcome::Failed("failed")),
        (200, Some("done")) if !has_error(&obj) => {
            // Deferred jobs return URL artifacts only. Do not accept inline media
            // or callback URLs as a substitute for the documented result list.
            let items = replies::values(&obj["data"])?;
            if items.len() > 10
                || items.iter().any(|item| {
                    !item["url"].as_str().is_some_and(|url| url.starts_with("https://"))
                        || item.get("b64_json").is_some_and(|value| !value.is_null())
                })
            {
                return Err(unexpected());
            }
            replies::parse(row, base, response, max)
        }
        _ => Err(unexpected()),
    }
}

#[cfg(test)]
#[path = "grok_deferred_tests.rs"]
mod tests;
