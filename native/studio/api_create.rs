//! In-Create planning, single-click no-checkbox submission, and batch generation API.
use super::{Result, Studio, invalid};
use crate::{
    compat::value::Value as Compat,
    error::NumeraError,
    router::{catalog, typed, usage},
    services::preview_events::classify_modality,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

const TICKET_LIFETIME: Duration = Duration::from_secs(900);
const MAX_BATCH_ITEMS: usize = 20;

pub(super) struct PlanTicket {
    pub created: Instant,
    pub operation: String,
    pub args: Value,
    pub modality: &'static str,
}

fn operation_for_mode(_mode: &str, _has_refs: bool) -> &'static str {
    "generate_media"
}

fn build_args_from_item(item: &Value) -> Result<(String, Value, &'static str, Value)> {
    let connection = item["connection"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Choose a connection before generating."))?;
    let model = item["model"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Choose a model before generating."))?;
    let mode = item["mode"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("text-to-image");
    let prompt = item["prompt"].as_str().map(str::to_owned);
    let parameters = item["parameters"].as_object().cloned().unwrap_or_default();
    let references: Vec<Value> = item["references"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut r| {
            if r["role"].as_str() == Some("reference") {
                let normalized = if r["kind"].as_str() == Some("audio") {
                    "audio"
                } else {
                    "image"
                };
                r["role"] = json!(normalized);
            }
            r
        })
        .collect();
    let has_refs = !references.is_empty();
    let op = operation_for_mode(mode, has_refs);
    let modality = classify_modality(mode, op);
    let req_id = item["request_id"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let mut args = json!({
        "request_id": req_id,
        "connection": connection,
        "model": model,
        "mode": mode,
        "wait": true,
    });
    if let Some(p) = prompt.filter(|s| !s.trim().is_empty()) {
        args["prompt"] = json!(p);
    }
    if !parameters.is_empty() {
        args["parameters"] = Value::Object(parameters.clone());
    }
    if !references.is_empty() {
        args["references"] = Value::Array(references);
    }
    let prov = item["provider"].as_str().unwrap_or("");
    let cat_model = if !prov.is_empty() {
        usage::lookup_catalog_model_for(prov, model)
    } else {
        catalog::get().ok().and_then(|c| c.find_any(model))
    };
    let estimate = usage::estimate_cost(cat_model, model, &Value::Object(parameters));
    let estimate_json = serde_json::to_value(estimate).unwrap_or_else(|_| json!({}));
    Ok((op.to_owned(), args, modality, estimate_json))
}

impl Studio {
    pub(super) async fn api_create_plan(&self, body: &Value) -> Result<Value> {
        let (operation, args, modality, cost_estimate) = build_args_from_item(body)?;
        let ticket_id = Uuid::new_v4();
        let connection = args["connection"].as_str().unwrap_or("").to_owned();
        let model = args["model"].as_str().unwrap_or("").to_owned();
        let mode = args["mode"].as_str().unwrap_or("").to_owned();
        let request_id = args["request_id"].as_str().unwrap_or("").to_owned();
        let provider_id = body["provider"].as_str().unwrap_or("").to_owned();
        {
            let mut tickets = self
                .plan_tickets
                .lock()
                .map_err(|_| NumeraError::runtime())?;
            tickets.retain(|_, t| t.created.elapsed() < TICKET_LIFETIME);
            if tickets.len() >= 64 {
                return Err(invalid(
                    "Too many open plans. Submit or cancel an earlier plan.",
                ));
            }
            tickets.insert(
                ticket_id,
                PlanTicket {
                    created: Instant::now(),
                    operation: operation.clone(),
                    args: args.clone(),
                    modality,
                },
            );
        }
        Ok(json!({
            "ticket_id": ticket_id.to_string(),
            "request_id": request_id,
            "operation": operation,
            "provider": provider_id,
            "connection": connection,
            "model": model,
            "mode": mode,
            "modality": modality,
            "prompt_preview": args["prompt"].as_str().unwrap_or("").chars().take(240).collect::<String>(),
            "input_count": args["references"].as_array().map_or(0, Vec::len),
            "cost_estimate": cost_estimate,
            "expires_in_seconds": TICKET_LIFETIME.as_secs(),
        }))
    }

    /// Consume a plan ticket and dispatch immediately — no approval checkbox required.
    pub(super) async fn api_create_submit(&self, body: &Value) -> Result<Value> {
        let raw_id = body["ticket_id"]
            .as_str()
            .ok_or_else(|| invalid("Missing plan ticket ID."))?;
        let ticket_id = Uuid::parse_str(raw_id).map_err(|_| invalid("Invalid plan ticket ID."))?;
        let ticket = {
            let mut tickets = self
                .plan_tickets
                .lock()
                .map_err(|_| NumeraError::runtime())?;
            tickets.remove(&ticket_id).ok_or_else(|| {
                invalid("This plan expired or was already sent. Review Jobs before retrying.")
            })?
        };
        if ticket.created.elapsed() >= TICKET_LIFETIME {
            return Err(invalid("This plan expired. Open the send dialog again."));
        }
        let req_id = ticket.args["request_id"].as_str().unwrap_or("").to_owned();
        let modality = ticket.modality;
        let app = self.app.clone();
        let operation = ticket.operation;
        let args = ticket.args;
        app.previews.publish(
            &req_id,
            modality,
            "submitting",
            None,
            None,
            "Submitting request to provider.",
            false,
            None,
        );
        let req_id_bg = req_id.clone();
        let compat_args = Compat::from_serde(&args)?;
        tokio::spawn(async move {
            app.previews.publish(
                &req_id_bg,
                modality,
                "running",
                None,
                None,
                "Waiting for provider updates.",
                false,
                None,
            );
            let res = crate::services::preview_events::with_active_preview(
                app.previews.clone(),
                req_id_bg.clone(),
                modality,
                app.call(&operation, compat_args, &app.stop),
            )
            .await;
            match res {
                Ok(val) => {
                    let parsed = typed(&val).unwrap_or_else(|_| json!({}));
                    let phase = match parsed["status"].as_str() {
                        Some(status @ ("completed" | "partial" | "failed" | "cancelled"
                        | "outcome_unknown" | "running" | "queued" | "submitting" | "finalizing")) => status,
                        _ => "outcome_unknown",
                    };
                    app.previews.publish(
                        &req_id_bg,
                        modality,
                        phase,
                        None,
                        None,
                        if matches!(phase, "running" | "queued" | "submitting" | "finalizing") {
                            "Provider job still pending."
                        } else {
                            "Generation status updated."
                        },
                        false,
                        parsed["error"]["message"].as_str(),
                    );
                }
                Err(err) => {
                    app.previews.publish(
                        &req_id_bg,
                        modality,
                        "failed",
                        None,
                        None,
                        "Generation request failed.",
                        false,
                        Some(&err.message),
                    );
                }
            }
        });
        Ok(json!({
            "submitted": true,
            "request_id": req_id,
            "job_id": req_id,
            "modality": modality,
            "status": "submitting",
        }))
    }

    pub(super) async fn api_create_batch_plan(&self, body: &Value) -> Result<Value> {
        let items = body["items"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= MAX_BATCH_ITEMS)
            .ok_or_else(|| invalid("Batch requires between 1 and 20 items."))?;
        let mut planned = Vec::with_capacity(items.len());
        let mut total_usd = 0.0f64;
        let mut all_known = true;
        for item in items {
            let p = self.api_create_plan(item).await?;
            match p["cost_estimate"]["estimated_usd"].as_f64() {
                Some(v) => total_usd += v,
                None => all_known = false,
            }
            planned.push(p);
        }
        Ok(json!({
            "count": planned.len(),
            "items": planned,
            "estimated_total_usd": all_known.then_some((total_usd * 1_000_000.0).round() / 1_000_000.0),
        }))
    }

    pub(super) async fn api_create_batch_submit(&self, body: &Value) -> Result<Value> {
        let ids = body["ticket_ids"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= MAX_BATCH_ITEMS)
            .ok_or_else(|| invalid("Submit between 1 and 20 batch ticket IDs."))?;
        let mut submitted = Vec::with_capacity(ids.len());
        for id in ids {
            let res = self.api_create_submit(&json!({ "ticket_id": id })).await?;
            submitted.push(res);
        }
        Ok(json!({
            "count": submitted.len(),
            "jobs": submitted,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_selection_and_build_args_cover_all_modalities_and_roles() {
        assert_eq!(operation_for_mode("text-to-image", false), "generate_media");
        assert_eq!(operation_for_mode("text-to-image", true), "generate_media");
        assert_eq!(
            operation_for_mode("image-to-image", false),
            "generate_media"
        );
        assert_eq!(operation_for_mode("text-to-audio", false), "generate_media");

        let (op_t2i, args_t2i, mod_t2i, _) = build_args_from_item(&json!({
            "connection": "fal",
            "provider": "fal",
            "model": "fal-ai/flux/schnell",
            "mode": "text-to-image",
            "prompt": "minimal blue circle on white background"
        }))
        .unwrap();
        assert_eq!(op_t2i, "generate_media");
        assert_eq!(mod_t2i, "image");
        let parsed_t2i_true = crate::services::media_request::Request::parse_with_limits(
            Compat::from_serde(&args_t2i).unwrap(),
            true,
        );
        assert!(parsed_t2i_true.is_ok(), "{:?}", parsed_t2i_true.err());
        let parsed_t2i_false = crate::services::media_request::Request::parse_with_limits(
            Compat::from_serde(&args_t2i).unwrap(),
            false,
        );
        assert!(parsed_t2i_false.is_ok(), "{:?}", parsed_t2i_false.err());

        assert!(build_args_from_item(&json!({})).is_err());
        assert!(build_args_from_item(&json!({"connection": "art"})).is_err());

        let (op, args, modality, _) = build_args_from_item(&json!({
            "connection": "oa",
            "provider": "openai",
            "model": "gpt-image-2",
            "mode": "image-to-image",
            "prompt": "edit",
            "request_id": "custom-1",
            "parameters": {"resolution": "2K"},
            "references": [
                {"kind": "image", "role": "reference", "data_url": "data:image/png;base64,AA=="},
                {"kind": "audio", "role": "reference", "data_url": "data:audio/wav;base64,AA=="},
                {"kind": "image", "role": "mask", "data_url": "data:image/png;base64,AA=="}
            ]
        }))
        .unwrap();
        assert_eq!(op, "generate_media");
        assert_eq!(modality, "image");
        assert_eq!(args["request_id"], "custom-1");
        assert_eq!(args["references"][0]["role"], "image");
        assert_eq!(args["references"][1]["role"], "audio");
        assert_eq!(args["references"][2]["role"], "mask");

        let (op2, args2, mod2, _) = build_args_from_item(&json!({
            "connection": "el",
            "model": "eleven_v3",
            "mode": "text-to-audio"
        }))
        .unwrap();
        assert_eq!(op2, "generate_media");
        assert_eq!(mod2, "audio");
        assert!(args2.get("prompt").is_none());
        assert!(args2.get("parameters").is_none());
        assert!(args2.get("references").is_none());
    }
}
