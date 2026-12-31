//! In-Create planning, single-click no-checkbox submission, and batch generation API.
use super::{Result, Studio, invalid};
use crate::{
    compat::value::Value as Compat,
    error::NumeraError,
    router::{probe, typed, usage},
    services::{
        generation::Generation,
        media_request,
        preview_events::{classify_modality, sanitize_label},
        provider,
    },
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use uuid::Uuid;

const TICKET_LIFETIME: Duration = Duration::from_secs(900);
const MAX_BATCH_ITEMS: usize = 20;
const MAX_RETAINED_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct PlanTicket {
    pub generation: Arc<Generation>,
    pub created: Instant,
    pub operation: String,
    pub args: Value,
    encoded_bytes: usize,
    snapshot: Weak<Generation>,
    pub modality: &'static str,
}

fn operation_for_mode(_mode: &str, _has_refs: bool) -> &'static str {
    "generate_media"
}

fn build_args_from_item(item: &Value) -> Result<(String, Value, &'static str)> {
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
    // Older Studio tabs used a separate display name for music.
    let mode = if mode == "text-to-music" {
        "text-to-audio"
    } else {
        mode
    };
    if mode == "image-to-gif" {
        return Err(invalid(
            "Use the Library GIF Maker for local image-to-GIF conversion.",
        ));
    }
    let prompt = item["prompt"].as_str().map(str::to_owned);
    let parameters = item["parameters"].as_object().cloned().unwrap_or_default();
    let mut references = item["references"].as_array().cloned().unwrap_or_default();
    for r in &mut references {
        let obj = r
            .as_object_mut()
            .ok_or_else(|| invalid("Reference must be an object."))?;
        // Presentation metadata is stripped; explicit roles and source order stay intact.
        obj.remove("mime");
        obj.remove("name");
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
    let mut metadata = json!({"provider": c["provider"].as_str(), "adapter": c["adapter"].as_str()});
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
        media_request::Request::parse_with_limits(raw, c["adapter"] == "generator")?;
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
    let encoded_bytes = serde_json::to_vec(&args)
        .map_err(|_| NumeraError::runtime())?
        .len();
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
            generation: snapshot.clone(),
            created: Instant::now(),
            operation,
            args,
            encoded_bytes,
            snapshot: Arc::downgrade(snapshot),
            modality,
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

    fn take_tickets(&self, ids: &[Uuid]) -> Result<Vec<(Uuid, PlanTicket)>> {
        let snapshot = self.app.current()?;
        let current = Arc::downgrade(&snapshot);
        let mut tickets = self
            .plan_tickets
            .lock()
            .map_err(|_| NumeraError::runtime())?;
        // Validate every ticket under the same lock before consuming or dispatching any.
        let mut seen = HashSet::new();
        for id in ids {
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
            let name = ticket.args["connection"].as_str();
            let (_, approved) = ticket.generation.config.select(name)?;
            let (_, live) = snapshot.config.select(name)?;
            if live != approved || snapshot.config.value != ticket.generation.config.value {
                return Err(invalid(
                    "The configuration changed after planning. Review a new plan before sending.",
                ));
            }
            if !seen.insert(ticket.args["request_id"].as_str()) {
                return Err(invalid("Duplicate request ID."));
            }
        }
        ids.iter()
            .map(|id| {
                tickets
                    .remove(id)
                    .map(|ticket| (*id, ticket))
                    .ok_or_else(NumeraError::runtime)
            })
            .collect()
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
        Ok(json!({"discarded": discarded}))
    }

    /// Accept only after the existing service commits a durable receipt. Never replay a POST.
    pub(super) async fn api_create_submit(&self, body: &Value) -> Result<Value> {
        let (_, ticket) = self
            .take_tickets(&ticket_ids(&json!({"ticket_ids": [body["ticket_id"]]}))?)?
            .pop()
            .ok_or_else(NumeraError::runtime)?;
        self.dispatch_ticket(ticket).await
    }

    pub(super) async fn api_create_batch_plan(&self, body: &Value) -> Result<Value> {
        let items = body["items"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= MAX_BATCH_ITEMS)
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
        let ready = self.take_tickets(&ticket_ids(body)?)?;
        let mut jobs = Vec::with_capacity(ready.len());
        let mut errors = Vec::new();
        for (id, ticket) in ready {
            let request_id = ticket.args["request_id"].as_str().unwrap_or("").to_owned();
            match self.dispatch_ticket(ticket).await {
                Ok(job) => jobs.push(job),
                Err(error) => errors.push(json!({
                    "ticket_id": id,
                    "request_id": request_id,
                    "code": error.code,
                    "message": sanitize_label(&error.message),
                })),
            }
        }
        Ok(json!({
            "count": jobs.len(),
            "partial_admission": !jobs.is_empty() && !errors.is_empty(),
            "jobs": jobs,
            "errors": errors,
        }))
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
            ("mode", json!("image-to-gif")),
            ("request_id", json!(1)),
            ("request_id", json!("")),
            ("request_id", json!("invalid id")),
        ] {
            let mut item = json!({"connection":"fixture","model":"image"});
            item[field] = value;
            assert!(build_args_from_item(&item).is_err(), "{field}");
        }
        let (_, first, _) =
            build_args_from_item(&json!({"connection":"fixture","model":"image"})).unwrap();
        assert!(Uuid::parse_str(first["request_id"].as_str().unwrap()).is_ok());
    }

    #[test]
    fn review_limit_and_legacy_attachment_metadata() {
        assert!(fits_review_limit([1, MAX_RETAINED_BYTES - 1].into_iter()));
        assert!(!fits_review_limit([1, MAX_RETAINED_BYTES].into_iter()));
        assert!(!fits_review_limit([1, usize::MAX].into_iter()));
        let (_, args, modality) = build_args_from_item(&json!({
            "connection":"fixture","model":"music","mode":"text-to-music"
        }))
        .unwrap();
        assert_eq!(args["mode"], "text-to-audio");
        assert_eq!(modality, "audio");
        let (_, args, _) = build_args_from_item(&json!({
            "connection":"fixture","model":"edit","mode":"image-to-image",
            "references":[{"kind":"image","role":"reference","mime":"image/png","name":"a.png","data_url":"data:image/png;base64,AA=="}]
        }))
        .unwrap();
        assert_eq!(
            args["references"][0],
            json!({"kind":"image","role":"reference","data_url":"data:image/png;base64,AA=="})
        );
    }

    #[test]
    fn operation_selection_and_build_args_cover_all_modalities_and_roles() {
        assert_eq!(operation_for_mode("text-to-image", false), "generate_media");
        assert_eq!(operation_for_mode("text-to-image", true), "generate_media");
        assert_eq!(operation_for_mode("image-to-image", false), "generate_media");
        assert_eq!(operation_for_mode("text-to-video", false), "generate_media");
        assert_eq!(operation_for_mode("text-to-audio", false), "generate_media");
        assert_eq!(operation_for_mode("text-to-3d", false), "generate_media");
        let (op, args, modality) = build_args_from_item(&json!({
            "connection":"oa","model":"gpt-image-2","mode":"text-to-image","prompt":"blue circle"
        }))
        .unwrap();
        assert_eq!(op, "generate_media");
        assert_eq!(modality, "image");
        let raw = Compat::from_serde(&args).unwrap();
        assert!(media_request::Request::parse_with_limits(raw, true).is_ok());
        let _ = typed(&raw_compat_check());
    }

    fn raw_compat_check() -> Compat {
        Compat::from_serde(&json!({"ok": true})).unwrap()
    }
}
