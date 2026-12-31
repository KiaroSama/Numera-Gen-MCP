//! In-Create planning, single-click no-checkbox submission, and batch generation API.
use super::{Result, Studio, invalid};
use crate::{
    compat::value::Value as Compat,
    error::NumeraError,
    router::{probe, typed, usage},
    services::preview_events::classify_modality,
    services::{generation::Generation, media_request, provider},
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use std::{
    collections::HashSet,
    sync::{Arc, Weak},
};
use uuid::Uuid;

const TICKET_LIFETIME: Duration = Duration::from_secs(900);
const MAX_BATCH_ITEMS: usize = 20;
const MAX_RETAINED_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct PlanTicket {
    pub created: Instant,
    pub operation: String,
    args: Compat,
    encoded_bytes: usize,
    snapshot: Weak<Generation>,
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
    // Older Studio tabs used a separate display name for music.
    let mode = if mode == "text-to-music" {
        "text-to-audio"
    } else {
        mode
    };
    let prompt = item["prompt"].as_str().map(str::to_owned);
    if item.get("parameters").is_some_and(|v| !v.is_object())
        || item.get("references").is_some_and(|v| !v.is_array())
    {
        return Err(invalid(
            "Expected a parameters object and a references array.",
        ));
    }
    let parameters = item["parameters"].as_object().cloned().unwrap_or_default();
    let mut references = item["references"].as_array().cloned().unwrap_or_default();
    for r in &mut references {
        if let Some(obj) = r.as_object_mut() {
            obj.remove("mime");
            obj.remove("name");
        }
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
        args["parameters"] = Value::Object(parameters);
    }
    if !references.is_empty() {
        args["references"] = Value::Array(references);
    }
    Ok((op.to_owned(), args, modality))
}

fn validated_plan(snapshot: &Arc<Generation>, body: &Value) -> Result<(Uuid, PlanTicket, Value)> {
    let (operation, mut args, modality) = build_args_from_item(body)?;
    let ticket_id = Uuid::new_v4();
    let connection = args["connection"].as_str().unwrap_or("").to_owned();
    let model = args["model"].as_str().unwrap_or("").to_owned();
    let mode = args["mode"].as_str().unwrap_or("").to_owned();
    let request_id = args["request_id"].as_str().unwrap_or("").to_owned();
    let (_, c) = snapshot.config.select(Some(&connection))?;
    let row = probe::eligible(&c, &model)?;
    let mut metadata = json!({"provider":c["provider"].as_str(),"adapter":c["adapter"].as_str()});
    super::api_providers::enrich_connection(&mut metadata);
    let provider_id = &metadata["provider"];
    if body["provider"]
        .as_str()
        .is_some_and(|s| !s.is_empty() && provider_id != s)
    {
        return Err(invalid("Provider does not match this connection."));
    }
    if !crate::config::media::declaration(&c, &model.as_str().into()).is_some_and(|d| {
        crate::error::array(&d["modes"])
            .iter()
            .any(|m| m == mode.as_str())
    }) {
        return Err(invalid("Selected model does not declare this media mode."));
    }
    // Older Studio clients sent 'reference' for ordinary OpenAI image inputs.
    if row.is_some_and(|r| r.engine == "openai-image")
        && let Some(refs) = args.get_mut("references").and_then(Value::as_array_mut)
    {
        for r in refs {
            if r["kind"] == "image" && r["role"] == "reference" {
                r["role"] = json!("image");
            }
        }
    }
    let raw = Compat::from_serde(&args)?;
    let parsed =
        media_request::Request::parse_with_limits(raw.clone(), c["adapter"] == "generator")?;
    let effective = media_request::effective_parameters(&c, &model, &parsed)?;
    if c["adapter"] == "generator" {
        provider::preflight(
            &c,
            provider::lookup(&c, &model)?,
            &parsed,
            &effective,
            &snapshot.config.value,
        )?;
    } else if c["adapter"] == "fal-queue" {
        media_request::preflight_with_contract(
            &model,
            &parsed,
            &effective,
            &snapshot.config.value,
            c["modelOverrides"]
                .get(model.as_str())
                .and_then(|e| e.get("falContract")),
        )?;
    }
    let cost_estimate = usage::estimate_cost(row, &model, &effective);
    let summary = json!({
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
    });
    Ok((
        ticket_id,
        PlanTicket {
            created: Instant::now(),
            operation,
            args: raw,
            encoded_bytes: serde_json::to_vec(&args)
                .map_err(|_| NumeraError::runtime())?
                .len(),
            modality,
            snapshot: Arc::downgrade(snapshot),
        },
        summary,
    ))
}

fn fits_review_limit(mut sizes: impl Iterator<Item = usize>) -> bool {
    sizes
        .try_fold(MAX_RETAINED_BYTES, usize::checked_sub)
        .is_some()
}

fn ticket_ids(body: &Value) -> Result<Vec<Uuid>> {
    let ids = body["ticket_ids"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= MAX_BATCH_ITEMS)
        .ok_or_else(|| invalid("Provide between 1 and 20 ticket IDs."))?;
    let mut seen = HashSet::new();
    ids.iter()
        .map(|id| {
            id.as_str()
                .and_then(|s| Uuid::parse_str(s).ok())
                .filter(|id| seen.insert(*id))
                .ok_or_else(|| invalid("Invalid or duplicate ticket ID."))
        })
        .collect()
}

impl Studio {
    fn plan_items(&self, items: &[Value]) -> Result<Vec<Value>> {
        let snapshot = self.app.current()?;
        let mut seen = HashSet::new();
        let mut plans = Vec::new();
        let mut summaries = Vec::new();
        for item in items {
            let (id, ticket, summary) = validated_plan(&snapshot, item)?;
            if !seen.insert(
                summary["request_id"]
                    .as_str()
                    .ok_or_else(NumeraError::runtime)?
                    .to_owned(),
            ) {
                return Err(invalid("Duplicate request ID."));
            }
            plans.push((id, ticket));
            summaries.push(summary);
        }
        let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
        tickets
            .retain(|_, t| t.created.elapsed() < TICKET_LIFETIME && t.snapshot.strong_count() > 0);
        if tickets.values().any(|t| {
            t.args["request_id"]
                .as_str()
                .is_some_and(|id| seen.contains(id))
        }) {
            return Err(invalid("This request ID already has a pending review."));
        }
        let sizes = tickets
            .values()
            .map(|t| t.encoded_bytes)
            .chain(plans.iter().map(|(_, t)| t.encoded_bytes));
        if tickets.len() + plans.len() > 64 || !fits_review_limit(sizes) {
            return Err(invalid(
                "Review limit reached. Submit or cancel an earlier plan.",
            ));
        }
        tickets.extend(plans);
        Ok(summaries)
    }

    pub(super) async fn api_create_plan(&self, body: &Value) -> Result<Value> {
        self.plan_items(std::slice::from_ref(body))?
            .pop()
            .ok_or_else(NumeraError::runtime)
    }

    pub(super) fn api_create_discard(&self, body: &Value) -> Result<Value> {
        let ids = ticket_ids(body)?;
        let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
        let discarded = ids.iter().filter(|id| tickets.remove(id).is_some()).count();
        Ok(json!({"discarded":discarded}))
    }

    pub(super) async fn api_create_submit(&self, body: &Value) -> Result<Value> {
        self.submit_items(ticket_ids(&json!({"ticket_ids":[body["ticket_id"]]}))?)?
            .pop()
            .ok_or_else(NumeraError::runtime)
    }

    fn submit_items(&self, ids: Vec<Uuid>) -> Result<Vec<Value>> {
        let snapshot = self.app.current()?;
        let current = Arc::downgrade(&snapshot);
        let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
        // Validate every ticket under the same lock before consuming or dispatching any.
        let mut seen = HashSet::new();
        for id in &ids {
            let ticket = tickets.get(id).ok_or_else(|| {
                invalid("Plan missing or already submitted. Review Jobs before retrying.")
            })?;
            if ticket.created.elapsed() >= TICKET_LIFETIME
                || !Weak::ptr_eq(&ticket.snapshot, &current)
            {
                return Err(invalid(
                    "Plan expired or configuration changed. Review a new plan.",
                ));
            }
            if !seen.insert(ticket.args["request_id"].as_str()) {
                return Err(invalid("Duplicate request ID."));
            }
        }
        let ready = ids
            .into_iter()
            .map(|id| tickets.remove(&id).ok_or_else(NumeraError::runtime))
            .collect::<Result<Vec<_>>>()?;
        drop(tickets);
        Ok(ready
            .into_iter()
            .map(|t| self.dispatch(snapshot.clone(), t))
            .collect())
    }

    fn dispatch(&self, snapshot: Arc<Generation>, ticket: PlanTicket) -> Value {
        let req_id = ticket.args["request_id"].as_str().unwrap_or("").to_owned();
        let modality = ticket.modality;
        let app = self.app.clone();
        let operation = ticket.operation;
        let compat_args = ticket.args;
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
                app.call_snapshot(snapshot, &operation, compat_args, &app.stop),
            )
            .await;
            match res {
                Ok(val) => {
                    let parsed = typed(&val).unwrap_or_else(|_| json!({}));
                    let status = parsed["status"].as_str().unwrap_or("outcome_unknown");
                    let phase = if matches!(
                        status,
                        "completed"
                            | "partial"
                            | "failed"
                            | "cancelled"
                            | "outcome_unknown"
                            | "running"
                            | "queued"
                            | "submitting"
                            | "finalizing"
                    ) {
                        status
                    } else {
                        "outcome_unknown"
                    };
                    app.previews.publish(
                        &req_id_bg,
                        modality,
                        phase,
                        None,
                        None,
                        "Generation status updated.",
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
        let planned = self.plan_items(items)?;
        let mut total_usd = 0.0f64;
        let mut all_known = true;
        for p in &planned {
            match p["cost_estimate"]["estimated_usd"].as_f64() {
                Some(v) => total_usd += v,
                None => all_known = false,
            }
        }
        Ok(json!({
            "count": planned.len(),
            "items": planned,
            "estimated_total_usd": all_known.then_some((total_usd * 1_000_000.0).round() / 1_000_000.0),
        }))
    }

    pub(super) async fn api_create_batch_submit(&self, body: &Value) -> Result<Value> {
        let submitted = self.submit_items(ticket_ids(body)?)?;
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
    fn review_limit_and_legacy_attachment_metadata() {
        assert!(fits_review_limit([1, MAX_RETAINED_BYTES - 1].into_iter()));
        assert!(!fits_review_limit([1, MAX_RETAINED_BYTES].into_iter()));
        assert!(!fits_review_limit([1, usize::MAX].into_iter()));
        let (_, args, modality) = build_args_from_item(&json!({
            "connection":"fixture","model":"music","mode":"text-to-music"
        }))
        .unwrap();
        assert_eq!(modality, "audio");
        assert_eq!(args["mode"], "text-to-audio");
        let (_,args,_)=build_args_from_item(&json!({
            "connection":"fixture","model":"edit","mode":"image-to-image",
            "references":[{"kind":"image","role":"reference","mime":"image/png","name":"source.png","data_url":"data:image/png;base64,AA=="}]
        })).unwrap();
        assert_eq!(
            args["references"][0],
            json!({"kind":"image","role":"reference","data_url":"data:image/png;base64,AA=="})
        );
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
                {"kind": "image", "role": "reference", "data_url": "data:image/png;base64,AA=="},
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
}
