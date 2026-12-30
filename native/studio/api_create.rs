//! In-Create planning, single-click no-checkbox submission, and batch generation API.
use super::{Result, Studio, invalid};
use crate::{
    compat::value::Value as Compat,
    error::NumeraError,
    router::{typed, usage},
    services::{media_request, preview_events::classify_modality},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use uuid::Uuid;

const TICKET_LIFETIME: Duration = Duration::from_secs(900);
const MAX_BATCH_ITEMS: usize = 20;
const MAX_PLAN_TICKETS: usize = 64;
const MAX_PLAN_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct PlanTicket {
    pub created: Instant,
    pub operation: String,
    pub args: Value,
    pub encoded_len: usize,
    pub modality: &'static str,
}

fn operation_for_mode(_mode: &str, _has_refs: bool) -> &'static str {
    "generate_media"
}

fn build_args_from_item(item: &Value) -> Result<(String, Value, &'static str)> {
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
    // The Studio music tab uses the same public audio-generation mode.
    let mode = if mode == "text-to-music" {
        "text-to-audio"
    } else {
        mode
    };
    let prompt = item["prompt"].as_str().map(str::to_owned);
    let parameters = match item.get("parameters") {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(fields)) => fields.clone(),
        _ => return Err(invalid("Model parameters must be a JSON object.")),
    };
    let mut references = match item.get("references") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items.clone(),
        _ => return Err(invalid("References must be an array.")),
    };
    for r in &mut references {
        let fields = r
            .as_object_mut()
            .ok_or_else(|| invalid("Reference must be an object."))?;
        // Attachment presentation metadata is not part of the native request schema.
        // Keep explicit roles and source order; provider bindings distinguish base and guide images.
        fields.remove("mime");
        fields.remove("name");
    }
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
    Ok((op.to_owned(), args, modality))
}

fn insert_plans(
    tickets: &mut HashMap<Uuid, PlanTicket>,
    plans: Vec<(Uuid, PlanTicket)>,
) -> Result<()> {
    tickets.retain(|_, t| t.created.elapsed() < TICKET_LIFETIME);
    let bytes = tickets
        .values()
        .chain(plans.iter().map(|(_, t)| t))
        .fold(0usize, |sum, t| sum.saturating_add(t.encoded_len));
    if tickets.len().saturating_add(plans.len()) > MAX_PLAN_TICKETS || bytes > MAX_PLAN_BYTES {
        return Err(invalid(
            "Too many open plans or reference bytes. Submit an earlier plan or wait for expiry.",
        ));
    }
    let mut requests = HashSet::new();
    for t in tickets.values().chain(plans.iter().map(|(_, t)| t)) {
        if !requests.insert(t.args["request_id"].as_str().unwrap_or("")) {
            return Err(invalid("A plan already exists for this request ID."));
        }
    }
    tickets.extend(plans);
    Ok(())
}

fn take_plans(
    tickets: &mut HashMap<Uuid, PlanTicket>,
    ids: &[Uuid],
) -> Result<Vec<(PlanTicket, Compat)>> {
    let mut seen = HashSet::new();
    let mut args = Vec::with_capacity(ids.len());
    for id in ids {
        if !seen.insert(*id) {
            return Err(invalid("Duplicate plan ticket ID."));
        }
        let t = tickets
            .get(id)
            .filter(|t| t.created.elapsed() < TICKET_LIFETIME)
            .ok_or_else(|| {
                invalid("This plan expired or was already sent. Review Jobs before retrying.")
            })?;
        args.push(Compat::from_serde(&t.args)?);
    }
    // Validate and convert the entire set under the same lock before consuming any ticket.
    ids.iter()
        .zip(args)
        .map(|(id, args)| {
            tickets
                .remove(id)
                .map(|t| (t, args))
                .ok_or_else(NumeraError::runtime)
        })
        .collect()
}

impl Studio {
    fn prepare_plan(&self, body: &Value) -> Result<(Uuid, PlanTicket, Value)> {
        let (operation, args, modality) = build_args_from_item(body)?;
        let snap = self.app.current()?;
        let connection = args["connection"].as_str().unwrap_or("");
        let model = args["model"].as_str().unwrap_or("");
        let (_, selected) = snap.config.select(Some(connection))?;
        crate::router::probe::eligible(&selected, model)?;
        let extended = selected["adapter"] == "generator";
        let request =
            media_request::Request::parse_with_limits(Compat::from_serde(&args)?, extended)?;
        let declaration = crate::config::media::declaration(&selected, &model.into())
            .ok_or_else(|| {
                invalid("Media generation requires explicit model output types and modes.")
            })?;
        if !crate::error::array(&declaration["modes"])
            .iter()
            .any(|v| v == request.mode.as_str())
        {
            return Err(invalid("Selected model does not declare this media mode."));
        }
        let effective = media_request::effective_parameters(&selected, model, &request)?;
        if extended {
            let row = crate::services::provider::lookup(&selected, model)?;
            crate::services::provider::preflight(
                &selected,
                row,
                &request,
                &effective,
                &snap.config.value,
            )?;
        } else if selected["adapter"] == "fal-queue" {
            let contract = selected["modelOverrides"]
                .get(model)
                .and_then(|entry| entry.get("falContract"));
            media_request::preflight_with_contract(
                model,
                &request,
                &effective,
                &snap.config.value,
                contract,
            )?;
        }
        let provider_id = crate::router::brand::resolve_serving_provider(
            selected["provider"].as_str().unwrap_or(""),
            selected["adapter"].as_str().unwrap_or(""),
            selected["baseUrl"].as_str().unwrap_or(""),
            "",
        );
        let estimate = usage::estimate_cost(
            usage::lookup_catalog_model_for(&provider_id, model),
            model,
            &effective,
        );
        let ticket_id = Uuid::new_v4();
        let encoded_len = serde_json::to_vec(&args)
            .map_err(|_| NumeraError::runtime())?
            .len();
        let response = json!({
            "ticket_id": ticket_id.to_string(),
            "request_id": args["request_id"],
            "operation": operation,
            "provider": provider_id,
            "connection": connection,
            "model": model,
            "mode": request.mode,
            "modality": modality,
            "prompt_preview": args["prompt"].as_str().unwrap_or("").chars().take(240).collect::<String>(),
            "input_count": args["references"].as_array().map_or(0, Vec::len),
            "cost_estimate": estimate,
            "expires_in_seconds": TICKET_LIFETIME.as_secs(),
        });
        Ok((
            ticket_id,
            PlanTicket {
                created: Instant::now(),
                operation,
                args,
                encoded_len,
                modality,
            },
            response,
        ))
    }

    pub(super) async fn api_create_plan(&self, body: &Value) -> Result<Value> {
        let (id, ticket, response) = self.prepare_plan(body)?;
        let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
        insert_plans(&mut tickets, vec![(id, ticket)])?;
        Ok(response)
    }

    /// Consume a plan ticket and dispatch immediately — no approval checkbox required.
    pub(super) async fn api_create_submit(&self, body: &Value) -> Result<Value> {
        let raw_id = body["ticket_id"]
            .as_str()
            .ok_or_else(|| invalid("Missing plan ticket ID."))?;
        let ticket_id = Uuid::parse_str(raw_id).map_err(|_| invalid("Invalid plan ticket ID."))?;
        let (ticket, compat_args) = {
            let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
            take_plans(&mut tickets, &[ticket_id])?
                .pop()
                .ok_or_else(NumeraError::runtime)?
        };
        Ok(self.dispatch_plan(ticket, compat_args))
    }

    fn dispatch_plan(&self, ticket: PlanTicket, compat_args: Compat) -> Value {
        let req_id = ticket.args["request_id"].as_str().unwrap_or("").to_owned();
        let modality = ticket.modality;
        let app = self.app.clone();
        let operation = ticket.operation;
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
                    let status = parsed["status"].as_str().unwrap_or("completed");
                    let phase = if matches!(
                        status,
                        "completed" | "partial" | "failed" | "cancelled" | "outcome_unknown"
                    ) {
                        status
                    } else {
                        "completed"
                    };
                    app.previews.publish(
                        &req_id_bg,
                        modality,
                        phase,
                        None,
                        None,
                        "Generation finished.",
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
        json!({
            "submitted": true,
            "request_id": req_id,
            "job_id": req_id,
            "modality": modality,
            "status": "submitting",
        })
    }

    pub(super) async fn api_create_batch_plan(&self, body: &Value) -> Result<Value> {
        let items = body["items"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= MAX_BATCH_ITEMS)
            .ok_or_else(|| invalid("Batch requires between 1 and 20 items."))?;
        let mut planned = Vec::with_capacity(items.len());
        let mut pending = Vec::with_capacity(items.len());
        let mut total_usd = 0.0f64;
        let mut all_known = true;
        for item in items {
            let (id, ticket, p) = self.prepare_plan(item)?;
            pending.push((id, ticket));
            match p["cost_estimate"]["estimated_usd"].as_f64() {
                Some(v) => total_usd += v,
                None => all_known = false,
            }
            planned.push(p);
        }
        {
            let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
            insert_plans(&mut tickets, pending)?;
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
        let ids = ids
            .iter()
            .map(|id| {
                id.as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .ok_or_else(|| invalid("Invalid plan ticket ID."))
            })
            .collect::<Result<Vec<_>>>()?;
        let plans = {
            let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
            take_plans(&mut tickets, &ids)?
        };
        let submitted: Vec<Value> = plans
            .into_iter()
            .map(|(t, args)| self.dispatch_plan(t, args))
            .collect();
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

        let (op_t2i, args_t2i, mod_t2i) = build_args_from_item(&json!({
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

        let (op, args, modality) = build_args_from_item(&json!({
            "connection": "oa",
            "provider": "openai",
            "model": "gpt-image-2",
            "mode": "image-to-image",
            "prompt": "edit",
            "request_id": "custom-1",
            "parameters": {"resolution": "2K"},
            "references": [
                {"kind": "image", "role": "reference", "mime": "image/png", "name": "guide.png", "data_url": "data:image/png;base64,AA=="},
                {"kind": "audio", "role": "reference", "data_url": "data:audio/wav;base64,AA=="},
                {"kind": "image", "role": "mask", "data_url": "data:image/png;base64,AA=="}
            ]
        }))
        .unwrap();
        assert_eq!(op, "generate_media");
        assert_eq!(modality, "image");
        assert_eq!(args["request_id"], "custom-1");
        assert_eq!(args["references"][0]["role"], "reference");
        assert_eq!(args["references"][1]["role"], "reference");
        assert!(args["references"][0].get("mime").is_none());
        assert!(args["references"][0].get("name").is_none());
        assert_eq!(args["references"][2]["role"], "mask");

        let (op2, args2, mod2) = build_args_from_item(&json!({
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

    #[test]
    fn plan_sets_are_validated_before_mutation() {
        fn ticket(request_id: &str) -> PlanTicket {
            PlanTicket {
                created: Instant::now(),
                operation: "generate_media".into(),
                args: json!({"request_id": request_id}),
                encoded_len: 32,
                modality: "image",
            }
        }
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut tickets = HashMap::new();
        insert_plans(&mut tickets, vec![(a, ticket("a")), (b, ticket("b"))]).unwrap();
        assert!(take_plans(&mut tickets, &[a, Uuid::new_v4()]).is_err());
        assert!(take_plans(&mut tickets, &[a, a]).is_err());
        assert_eq!(tickets.len(), 2);
        assert!(insert_plans(&mut tickets, vec![(Uuid::new_v4(), ticket("a"))]).is_err());
        let mut oversized = ticket("oversized");
        oversized.encoded_len = MAX_PLAN_BYTES + 1;
        assert!(insert_plans(&mut tickets, vec![(Uuid::new_v4(), oversized)]).is_err());
        assert_eq!(tickets.len(), 2);
        assert_eq!(take_plans(&mut tickets, &[b, a]).unwrap().len(), 2);
        assert!(tickets.is_empty());
    }

}
