//! In-Create planning, single-click no-checkbox submission, and batch generation API.
use super::{Result, Studio, invalid};
use crate::{
    compat::value::Value as Compat,
    error::NumeraError,
    router::{catalog, usage},
    services::preview_events::classify_modality,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

const TICKET_LIFETIME: Duration = Duration::from_secs(900);
const MAX_BATCH_ITEMS: usize = 20;

pub(super) struct PlanTicket {
    pub generation: Arc<crate::services::generation::Generation>,
    pub created: Instant,
    pub operation: String,
    pub args: Value,
    pub modality: &'static str,
}

fn operation_for_mode(_mode: &str, _has_refs: bool) -> &'static str {
    "generate_media"
}

fn build_args_from_item(item: &Value) -> Result<(String, Value, &'static str, Value)> {
    if !item.is_object()
        || item.get("parameters").is_some_and(|v| !v.is_object())
        || item.get("references").is_some_and(|v| !v.is_array())
        || item.get("prompt").is_some_and(|v| !v.is_string())
        || item.get("provider").is_some_and(|v| !v.is_string())
        || item
            .get("mode")
            .is_some_and(|v| v.as_str().is_none_or(|s| s.trim().is_empty()))
        || item.get("request_id").is_some_and(|v| {
            v.as_str().is_none_or(|id| {
                id.is_empty()
                    || id.len() > 100
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            })
        })
    {
        return Err(invalid(
            "Generation fields have invalid types or an invalid request ID.",
        ));
    }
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
    if mode == "image-to-gif" {
        return Err(invalid(
            "Use the Library GIF Maker for local image-to-GIF conversion.",
        ));
    }
    let prompt = item["prompt"].as_str().map(str::to_owned);
    let parameters = item["parameters"].as_object().cloned().unwrap_or_default();
    let references: Vec<Value> = item["references"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut r| {
            if r["role"].as_str() == Some("reference") {
                let normalized = match r["kind"].as_str() {
                    Some("audio") => "audio",
                    Some("video") => "video",
                    Some("3d") => "model",
                    _ => "image",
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

/// Validate every ticket before consuming any, so malformed batches cannot spend partially.
fn consume_tickets(
    tickets: &mut HashMap<Uuid, PlanTicket>,
    ids: &[Uuid],
) -> Result<Vec<PlanTicket>> {
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(*id) {
            return Err(invalid("Each batch plan ticket must be unique."));
        }
        let ticket = tickets.get(id).ok_or_else(|| {
            invalid("This plan expired or was already sent. Review Jobs before retrying.")
        })?;
        if ticket.created.elapsed() >= TICKET_LIFETIME {
            return Err(invalid("This plan expired. Open the send dialog again."));
        }
    }
    ids.iter()
        .map(|id| tickets.remove(id).ok_or_else(NumeraError::runtime))
        .collect()
}

impl Studio {
    fn prepare_ticket(&self, item: &Value) -> Result<(Uuid, PlanTicket, Value)> {
        let generation = self.app.current()?;
        let (operation, args, modality, _) = build_args_from_item(item)?;
        let connection = args["connection"]
            .as_str()
            .ok_or_else(NumeraError::runtime)?;
        let model = args["model"].as_str().ok_or_else(NumeraError::runtime)?;
        let (_, selected) = generation.config.select(Some(connection))?;
        let request = crate::services::media_request::Request::parse_with_limits(
            Compat::from_serde(&args)?,
            selected["adapter"] == "generator",
        )?;
        let declaration = crate::config::media::declaration(&selected, &model.into())
            .ok_or_else(|| invalid("The selected model has no media mode declaration."))?;
        if !crate::error::array(&declaration["modes"])
            .iter()
            .any(|mode| mode == request.mode.as_str())
        {
            return Err(invalid(
                "The selected model does not support this media mode.",
            ));
        }
        if selected["allowedModels"]
            .as_array()
            .is_some_and(|m| !m.iter().any(|v| v == model))
            || selected["deniedModels"]
                .as_array()
                .is_some_and(|m| m.iter().any(|v| v == model))
        {
            return Err(invalid(
                "The selected model is denied by connection policy.",
            ));
        }
        let provider = crate::router::brand::resolve_serving_provider(
            selected["provider"].as_str().unwrap_or(""),
            selected["adapter"].as_str().unwrap_or(""),
            selected["baseUrl"].as_str().unwrap_or(""),
            "",
        );
        let effective =
            crate::services::media_request::effective_parameters(&selected, model, &request)?;
        let estimate = usage::estimate_cost(
            usage::lookup_catalog_model_for(&provider, model),
            model,
            &effective,
        );
        let ticket_id = Uuid::new_v4();
        let plan = json!({
            "ticket_id": ticket_id.to_string(), "request_id": args["request_id"],
            "operation": operation, "provider": provider, "connection": connection,
            "model": model, "mode": request.mode, "modality": modality,
            "prompt_preview": args["prompt"].as_str().unwrap_or("").chars().take(240).collect::<String>(),
            "input_count": request.references.len(), "cost_estimate": estimate,
            "expires_in_seconds": TICKET_LIFETIME.as_secs(),
        });
        Ok((
            ticket_id,
            PlanTicket {
                generation,
                created: Instant::now(),
                operation,
                args,
                modality,
            },
            plan,
        ))
    }

    fn plan_items(&self, items: &[Value]) -> Result<Vec<Value>> {
        // Build and validate the entire batch before inserting any approval tickets.
        let plans = items
            .iter()
            .map(|item| self.prepare_ticket(item))
            .collect::<Result<Vec<_>>>()?;
        let mut request_ids = HashSet::new();
        for (_, ticket, _) in &plans {
            if !request_ids.insert(ticket.args["request_id"].as_str().unwrap_or("").to_owned()) {
                return Err(invalid("Each batch request ID must be unique."));
            }
        }
        let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
        tickets.retain(|_, t| t.created.elapsed() < TICKET_LIFETIME);
        if tickets.len() + plans.len() > 64 {
            return Err(invalid(
                "Too many open plans. Submit an earlier plan or wait for expiry.",
            ));
        }
        Ok(plans
            .into_iter()
            .map(|(id, ticket, plan)| {
                tickets.insert(id, ticket);
                plan
            })
            .collect())
    }

    fn take_tickets(&self, ids: &[Uuid]) -> Result<Vec<PlanTicket>> {
        let generation = self.app.current()?;
        let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
        // An approval is bound to its displayed destination and model configuration.
        for id in ids {
            if let Some(ticket) = tickets.get(id) {
                let name = ticket.args["connection"].as_str();
                let (_, approved) = ticket.generation.config.select(name)?;
                let (_, current) = generation.config.select(name)?;
                if current != approved || generation.config.value != ticket.generation.config.value
                {
                    return Err(invalid(
                        "The configuration changed after planning. Review a new plan before sending.",
                    ));
                }
            }
        }
        consume_tickets(&mut tickets, ids)
    }

    pub(super) async fn api_create_plan(&self, body: &Value) -> Result<Value> {
        self.plan_items(std::slice::from_ref(body))?
            .pop()
            .ok_or_else(NumeraError::runtime)
    }

    /// Accept only after the existing service commits a durable receipt. Never replay a POST.
    pub(super) async fn api_create_submit(&self, body: &Value) -> Result<Value> {
        let id = body["ticket_id"]
            .as_str()
            .ok_or_else(|| invalid("Missing plan ticket ID."))?;
        let id = Uuid::parse_str(id).map_err(|_| invalid("Invalid plan ticket ID."))?;
        let ticket = self
            .take_tickets(&[id])?
            .pop()
            .ok_or_else(NumeraError::runtime)?;
        self.dispatch_ticket(ticket).await
    }

    pub(super) async fn api_create_batch_plan(&self, body: &Value) -> Result<Value> {
        let items = body["items"]
            .as_array()
            .filter(|items| !items.is_empty() && items.len() <= MAX_BATCH_ITEMS)
            .ok_or_else(|| invalid("Batch requires between 1 and 20 items."))?;
        let planned = self.plan_items(items)?;
        let total = planned
            .iter()
            .map(|plan| plan["cost_estimate"]["estimated_usd"].as_f64())
            .collect::<Option<Vec<_>>>()
            .map(|values| (values.iter().sum::<f64>() * 1_000_000.0).round() / 1_000_000.0);
        Ok(json!({"count": planned.len(), "items": planned, "estimated_total_usd": total}))
    }

    pub(super) async fn api_create_batch_submit(&self, body: &Value) -> Result<Value> {
        let raw_ids = body["ticket_ids"]
            .as_array()
            .filter(|items| !items.is_empty() && items.len() <= MAX_BATCH_ITEMS)
            .ok_or_else(|| invalid("Submit between 1 and 20 batch ticket IDs."))?;
        let ids = raw_ids
            .iter()
            .map(|id| {
                id.as_str()
                    .and_then(|id| Uuid::parse_str(id).ok())
                    .ok_or_else(|| invalid("Invalid plan ticket ID."))
            })
            .collect::<Result<Vec<_>>>()?;
        let tickets = self.take_tickets(&ids)?;
        let mut jobs = Vec::with_capacity(tickets.len());
        let mut errors = Vec::new();
        for (id, ticket) in ids.iter().zip(tickets) {
            let request_id = ticket.args["request_id"].as_str().unwrap_or("").to_owned();
            match self.dispatch_ticket(ticket).await {
                Ok(job) => jobs.push(job),
                Err(error) => errors.push(json!({"ticket_id": id, "request_id": request_id,
                    "code": error.code, "message": crate::services::preview_events::sanitize_label(&error.message)})),
            }
        }
        Ok(
            json!({"count": jobs.len(), "partial_admission": !jobs.is_empty() && !errors.is_empty(),
            "jobs": jobs, "errors": errors}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_fields_cannot_silently_change_an_approved_request() {
        for (field, value) in [
            ("parameters", json!([])),
            ("references", json!({})),
            ("prompt", json!(2)),
            ("mode", json!(null)),
            ("mode", json!("")),
            ("request_id", json!(1)),
            ("request_id", json!("")),
            ("request_id", json!("invalid id")),
        ] {
            let mut item = json!({"connection":"fixture","model":"image"});
            item[field] = value;
            assert!(build_args_from_item(&item).is_err(), "{field}");
        }
        let (_, first, _, _) =
            build_args_from_item(&json!({"connection":"fixture","model":"image"})).unwrap();
        assert!(Uuid::parse_str(first["request_id"].as_str().unwrap()).is_ok());
    }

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
