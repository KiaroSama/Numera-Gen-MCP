use super::{
    finalization::locked,
    generation::Generation,
    identity::connection_identity,
    lease::Lease,
    media_request::{self, Request},
    media_requirements, media_wire,
};
use crate::{
    compat::{
        canonical_json::fingerprint,
        value::{Value, json},
    },
    config::snapshot_credentials,
    error::{NumeraError, Result},
    http::api::{Body, Operation},
    jobs::Receipt,
    media::fal,
};
use reqwest::Method;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub async fn run(
    generation: &Generation,
    raw: Value,
    host_cancel: &CancellationToken,
) -> Result<Receipt> {
    run_bound(generation, raw, host_cancel, None).await
}

pub(crate) async fn run_bound(
    generation: &Generation,
    raw: Value,
    host_cancel: &CancellationToken,
    expected_identity: Option<&str>,
) -> Result<Receipt> {
    let (name, mut selected) = generation
        .config
        .select_for_model(raw["connection"].as_str(), raw.get("model"))?;
    let extended = selected["adapter"] == "generator";
    let mut raw = raw;
    if raw["mode"] == "auto" {
        let catalog = crate::router::catalog::get()?;
        let model = raw["model"]
            .as_str()
            .or_else(|| selected["defaultModel"].as_str());
        let source = selected["provider"]
            .as_str()
            .or_else(|| (selected["adapter"] == "fal-queue").then_some("fal"));
        let row = source
            .zip(model)
            .and_then(|(p, m)| catalog.model(p, m).ok());
        let mut hint = json!({"prompt":raw["prompt"],"parameters":raw["parameters"]});
        if let Some(refs) = raw.get("references") {
            hint["references"] = json!(
                crate::error::array(refs)
                    .iter()
                    .map(|v| json!({"kind":v["kind"],"role":v["role"]}))
                    .collect::<Vec<_>>()
            );
        }
        raw["mode"] = json!(crate::router::plan::propose_mode(
            &crate::router::typed(&hint)?,
            row
        )?);
    }
    let request = Request::parse_with_limits(raw, extended)?;
    let model = request
        .model
        .as_deref()
        .or_else(|| selected["defaultModel"].as_str())
        .ok_or_else(|| media_request::invalid("Select a configured media model."))?
        .to_owned();
    let declaration = crate::config::media::declaration(&selected, &model.as_str().into())
        .ok_or_else(|| {
            media_request::invalid(
                "Media generation requires explicit model output types and modes.",
            )
        })?;
    if !crate::error::array(&declaration["modes"])
        .iter()
        .any(|v| v == request.mode.as_str())
    {
        return Err(media_request::invalid(
            "Selected model does not declare this media mode.",
        ));
    }
    if selected["adapter"] != "fal-queue" && selected["adapter"] != "generator" {
        if expected_identity.is_some() {
            return Err(media_request::invalid(
                "This test requires a provider contract.",
            ));
        }
        return legacy(generation, request, host_cancel).await;
    }
    if selected["allowedModels"]
        .as_array()
        .is_some_and(|models| !models.iter().any(|value| value == model.as_str()))
        || selected["deniedModels"]
            .as_array()
            .is_some_and(|models| models.iter().any(|value| value == model.as_str()))
    {
        return Err(NumeraError::new(
            "model_unavailable",
            "Model is denied by connection policy.",
        ));
    }
    let effective = media_request::effective_parameters(&selected, &model, &request)?;
    // Contract validation precedes every source read/GET, including malformed native defaults.
    let fal_contract_preflight = selected["modelOverrides"]
        .get(model.as_str())
        .and_then(|entry| entry.get("falContract"));
    let provider = if selected["adapter"] == "generator" {
        let row = super::provider::lookup(&selected, &model)?;
        super::provider::preflight(
            &selected,
            row,
            &request,
            &effective,
            &generation.config.value,
        )?;
        Some(row)
    } else {
        media_request::preflight_with_contract(
            &model,
            &request,
            &effective,
            &generation.config.value,
            fal_contract_preflight,
        )?;
        None
    };
    // H3 is non-idempotent and may continue billing after a disconnect.
    // Give the documented 600-second server wait a small local preparation margin,
    // without shortening a longer configured timeout or changing other routes.
    if provider.is_some_and(|row| row.engine == "minimax-h3-image") {
        let timeout = selected["requestTimeoutMs"].as_u64().unwrap_or(300000);
        selected["requestTimeoutMs"] = json!(timeout.max(610000));
    }
    let cancel = host_cancel.child_token();
    let deadline = tokio::time::Instant::now()
        + Duration::from_millis(selected["requestTimeoutMs"].as_u64().unwrap_or(300000));
    let pinned = tokio::time::timeout_at(
        deadline,
        snapshot_credentials(&selected, &generation.env, &generation.runtime),
    )
    .await
    .map_err(|_| media_wire::deadline_error())??;
    let identity = connection_identity(&name, &pinned)?;
    if expected_identity.is_some_and(|expected| expected != identity) {
        return Err(NumeraError::new(
            "permission_denied",
            "The service or credential changed. Check access again.",
        ));
    }
    let connection = pinned.value();
    let (references, hashes) = tokio::time::timeout_at(
        deadline,
        media_request::references(
            generation,
            provider.or_else(|| {
                crate::router::catalog::get()
                    .ok()?
                    .model("fal", &model)
                    .ok()
            }),
            &request,
            &cancel,
        ),
    )
    .await
    .map_err(|_| media_wire::deadline_error())??;
    let fal_contract = pinned.value()["modelOverrides"]
        .get(model.as_str())
        .and_then(|entry| entry.get("falContract"));
    let (submission, body) = if let Some(row) = provider {
        let input = crate::router::wire::Input {
            model: row,
            request: &request,
            refs: &references,
            parameters: &effective,
            connection,
        };
        let operation = input.prepare()?;
        let binding = operation.identity();
        (
            Some(super::provider::Submission { input, operation }),
            binding,
        )
    } else {
        (
            None,
            fal::prepare_with_override(
                &model,
                &request.mode,
                fal_contract,
                request.prompt.as_deref(),
                &references,
                &effective,
            )?,
        )
    };
    let parameters = Value::from_serde(&body)?;
    let contract = if provider.is_some() {
        "provider-media-v2"
    } else {
        "fal-media-v1"
    };
    let hash = fingerprint(
        &json!({"contract":contract,"identity":identity,"model":model,"mode":request.mode,"effective":parameters,"reference_hashes":Value::from_serde(&hashes)?,"output_subdirectory":request.output_subdirectory,"filename_prefix":request.filename_prefix}),
    )?;
    let id = request
        .request_id
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let now = crate::time_utc::rfc3339_millis();
    let expected_media = media_requirements::snapshot(&model, &effective)?;
    let persisted_brand = crate::router::brand::resolve_serving_provider(
        selected["provider"].as_str().unwrap_or(""),
        selected["adapter"].as_str().unwrap_or(""),
        selected["baseUrl"].as_str().unwrap_or(""),
        "",
    );
    let persisted_icon = selected["iconUrl"]
        .as_str()
        .filter(|s| crate::config::managed::check_icon_url(s).is_ok());
    let initial_json = json!({"request_id":id,"connection":name,"provider":persisted_brand,"adapter":selected["adapter"],"operation":"media","mode":request.mode,
        "requested_model":model,"icon_url":persisted_icon,"status":"prepared","outputs":[],"errors":[],"warnings":["Provider retention and billing are independent of local waiting; no refund is implied."],"deviations":[],
        "generation_outcome":"not_submitted","storage_outcome":"not_started","another_submission_may_charge":false,
        "output_requirements":{"output_subdirectory":request.output_subdirectory.as_deref().unwrap_or(&now[..10]),"filename_prefix":request.filename_prefix,"media":expected_media},"created_at":now,"updated_at":now});
    let mut initial = Receipt::new(initial_json);
    let config = &generation.config.value;
    let est = crate::router::usage::estimate_cost(
        crate::router::usage::lookup_catalog_model_for(&persisted_brand, &model),
        &model,
        &effective,
    );
    if let Some(budget_warning) = crate::router::usage::check_budget_opt(
        &*locked(&generation.store)?,
        config,
        est.estimated_usd,
    )? && let Some(arr) = initial.value["warnings"].as_array_mut()
    {
        arr.push(json!(budget_warning));
    }
    let limits = crate::jobs::SubmissionLimits {
        queued: config["maxQueuedRequests"].as_u64().unwrap_or(16) as usize,
        global: config["maxConcurrentRequests"].as_u64().unwrap_or(4) as usize,
        connection: connection["maxConcurrentRequests"].as_u64().unwrap_or(2) as usize,
        bytes: config["files"]["maxAggregateBytes"]
            .as_i64()
            .unwrap_or(100 * 1024 * 1024),
        journal: config["files"]["maxJournalBytes"]
            .as_i64()
            .unwrap_or(256 * 1024 * 1024),
    };
    let prepared =
        locked(&generation.store)?.prepare_submission(initial, &hash, &identity, limits)?;
    let mut receipt = prepared.receipt;
    if !prepared.fresh {
        super::admission::persisted(&receipt);
        return Ok(receipt);
    }
    let _active_guard = match super::generation::ActiveGuard::register(
        &generation.active,
        id.clone(),
        cancel.clone(),
    ) {
        Ok(guard) => guard,
        Err(error) => {
            let _ = locked(&generation.store).and_then(|mut s| s.release(&id, Some(&receipt)));
            return Err(error);
        }
    };
    let lease = Lease::start(
        generation.store.clone(),
        receipt.clone(),
        cancel.clone(),
        true,
    );
    if locked(&generation.store)?.cancelled(&id)? {
        cancel.cancel();
    }
    super::admission::persisted(&receipt);
    let action = async {
        let mut admitted = prepared.admission?;
        while !admitted {
            if cancel.is_cancelled() {
                return Err(super::generation::cancelled());
            }
            admitted = locked(&generation.store)?.admit_submission(&mut receipt, limits)?;
            if !admitted {
                super::generation::wait(&cancel, 50).await?;
            }
        }
        if cancel.is_cancelled() {
            return Err(super::generation::cancelled());
        }
        generation.logger.log(
            "INFO",
            "media",
            "Media submission intent persisted.",
            json!({"mode":request.mode}),
        );
        if let Some(submit) = submission {
            receipt = submit
                .run(generation, receipt.clone(), &pinned, &cancel)
                .await?;
            lease.update(&receipt);
            return Ok(());
        }
        let omniroute = media_wire::is_omniroute(connection);
        let mut submit_headers = pinned.headers();
        if omniroute {
            let idem = if !id.is_empty()
                && id.len() <= 128
                && id.bytes().all(|b| (0x21..=0x7e).contains(&b))
            {
                id.clone()
            } else {
                crate::compat::hash::sha256(id.as_bytes())
            };
            submit_headers.insert("Idempotency-Key".into(), idem);
        }
        let submit_body = if omniroute {
            json!({"endpoint_id": model, "transport": "queue", "input": parameters})
        } else {
            parameters
        };
        let (_, response) = media_wire::request_until(
            connection,
            &submit_headers,
            pinned.proxy_auth(),
            Operation {
                operation: if omniroute { "fal/run" } else { &model },
                prefix: "",
                method: Method::POST,
                body: Body::Json(submit_body),
                query: None,
            },
            &cancel,
            false,
            deadline,
        )
        .await?;
        let parsed = (|| {
            let handle = if omniroute {
                fal::gateway_handle_with_override(&model, fal_contract, &response)?
            } else {
                fal::handle_with_override(&model, fal_contract, &response)?
            };
            for (raw, suffix) in [
                (&handle.status_url, "status"),
                (&handle.response_url, "result"),
                (&handle.cancel_url, "cancel"),
            ] {
                media_wire::tracking(connection, &handle, raw, suffix)?;
            }
            Ok::<_, NumeraError>(handle)
        })();
        let handle = match parsed {
            Ok(handle) => handle,
            Err(_) => {
                // An unsafe acknowledgement is uncertain after POST; retain only a canonical ID,
                // never its untrusted tracking destinations and never a new submission.
                let fallback = if omniroute {
                    response.get("id").and_then(|job_id| {
                        fal::gateway_handle_with_override(
                            &model,
                            fal_contract,
                            &serde_json::json!({"id": job_id}),
                        )
                        .ok()
                    })
                } else {
                    response.get("request_id").and_then(|job_id| {
                        fal::handle_with_override(
                            &model,
                            fal_contract,
                            &serde_json::json!({"request_id": job_id}),
                        )
                        .ok()
                    })
                };
                if let Some(handle) = fallback {
                    receipt.value["upstream_job"] = media_wire::job(&handle)?;
                }
                receipt.value["acknowledgement_unverified"] = json!(true);
                receipt.value["status"] = json!("outcome_unknown");
                receipt.value["generation_outcome"] = json!("unknown");
                receipt.value["errors"].as_array_mut().ok_or_else(NumeraError::storage)?.push(json!(NumeraError::new("outcome_unknown","Submission acknowledgement could not be verified. Inspect only the original canonical handle; never resubmit.")));
                locked(&generation.store)?.update(&mut receipt)?;
                lease.update(&receipt);
                return Ok(());
            }
        };
        receipt.value["upstream_job"] = media_wire::job(&handle)?;
        locked(&generation.store)?.update(&mut receipt)?;
        receipt.value["status"] = json!("running");
        receipt.value["generation_outcome"] = json!("running");
        locked(&generation.store)?.update(&mut receipt)?;
        lease.update(&receipt);
        Ok::<(), NumeraError>(())
    };
    let result = match tokio::time::timeout_at(deadline, action).await {
        Ok(result) => result,
        Err(_) => {
            cancel.cancel();
            Err(media_wire::deadline_error())
        }
    };
    let result = (|| -> Result<Receipt> {
        match result {
            Ok(()) => Ok(receipt.clone()),
            Err(mut reason) => {
                if receipt.value["status"] == "submitting"
                    && receipt.value["generation_outcome"] == "unknown"
                    && matches!(
                        reason.code.as_str(),
                        "storage_error" | "unsafe_destination" | "permission_denied"
                    )
                {
                    reason=NumeraError::new("outcome_unknown","Submission intent exists but its acknowledgement could not be safely committed. Inspect the same request; never resubmit.").stage("submission");
                }
                let current = locked(&generation.store)?.get(&id)?;
                if !current.value["upstream_job"].is_null()
                    && current.value["generation_outcome"] == "unknown"
                    && locked(&generation.store)?.owns(&id, Some(&receipt))?
                {
                    let mut current = current;
                    current.value["status"] = json!("outcome_unknown");
                    current.value["acknowledgement_unverified"] = json!(true);
                    current.value["errors"]
                        .as_array_mut()
                        .ok_or_else(NumeraError::storage)?
                        .push(json!(reason));
                    locked(&generation.store)?.update(&mut current)?;
                    Ok(current)
                } else {
                    generation.record_error(&id, receipt.clone(), reason, cancel.is_cancelled())
                }
            }
        }
    })();
    lease.close().await;
    drop(_active_guard);
    locked(&generation.store)?.release(&id, Some(&receipt))?;
    let receipt = result?;
    if request.wait
        && matches!(
            receipt.value["upstream_job"]["kind"].as_str(),
            Some("fal" | "generator")
        )
        && receipt.status() != "outcome_unknown"
    {
        let mut last_errors = crate::error::array(&receipt.value["errors"]).len();
        let mut attempt = 0u32;
        loop {
            if tokio::time::Instant::now() >= deadline
                || host_cancel.is_cancelled()
                || locked(&generation.store)?.cancelled(&id)?
            {
                return locked(&generation.store)?.get(&id);
            }
            if let Some(row) = provider {
                let delay = Duration::from_millis(crate::router::wire::minimum_poll_ms(
                    &row.engine,
                    attempt,
                ));
                tokio::select! {_=host_cancel.cancelled()=>return locked(&generation.store)?.get(&id), _=tokio::time::sleep_until((tokio::time::Instant::now()+delay).min(deadline))=>{}}
            }
            let current = super::media_jobs::get_until_pinned(
                generation,
                &id,
                true,
                host_cancel,
                deadline,
                Some(&pinned),
            )
            .await?;
            let current_errors = crate::error::array(&current.value["errors"]).len();
            if matches!(
                current.status(),
                "completed" | "partial" | "failed" | "cancelled" | "outcome_unknown"
            ) || current.value["storage_outcome"] == "partial_or_failed"
                || current_errors > last_errors
            {
                return Ok(current);
            }
            last_errors = current_errors;
            if provider.is_some() {
                attempt = attempt.saturating_add(1);
                continue;
            }
            let delay = Duration::from_millis(super::polling::backoff_ms(attempt, 250, 2_000));
            attempt = attempt.saturating_add(1);
            tokio::select! {_=host_cancel.cancelled()=>return Ok(current),_=tokio::time::sleep_until((tokio::time::Instant::now()+delay).min(deadline))=>{}}
        }
    }
    Ok(receipt)
}

async fn legacy(
    generation: &Generation,
    request: Request,
    cancel: &CancellationToken,
) -> Result<Receipt> {
    if !["text-to-image", "image-to-image"].contains(&request.mode.as_str()) {
        return Err(media_request::invalid(
            "This configured adapter implements only image modes.",
        ));
    }
    if request.mode == "text-to-image" && !request.references.is_empty() {
        return Err(media_request::invalid(
            "Text-to-image cannot silently consume typed media references; select image-to-image.",
        ));
    }
    let mut args = Value::from_serde(&request.parameters)?;
    for key in [
        "prompt",
        "request_id",
        "connection",
        "model",
        "reference_images",
        "wait",
        "output_subdirectory",
        "filename_prefix",
    ] {
        if args.get(key).is_some() {
            return Err(media_request::invalid(
                "Native image parameters conflict with typed media inputs.",
            ));
        }
    }
    args["prompt"] = json!(
        request
            .prompt
            .ok_or_else(|| media_request::invalid("Image generation needs a prompt."))?
    );
    if let Some(value) = request.request_id {
        args["request_id"] = json!(value);
    }
    if let Some(value) = request.connection {
        args["connection"] = json!(value);
    }
    if let Some(value) = request.model {
        args["model"] = json!(value);
    }
    if let Some(value) = request.output_subdirectory {
        args["output_subdirectory"] = json!(value);
    }
    if let Some(value) = request.filename_prefix {
        args["filename_prefix"] = json!(value);
    }
    args["wait"] = json!(request.wait);
    let mut references = Vec::new();
    for reference in request.references {
        if reference.kind != crate::media::Kind::Image
            || !matches!(reference.role.as_str(), "image" | "mask")
        {
            return Err(media_request::invalid(
                "Legacy image reference role/kind cannot be forwarded.",
            ));
        }
        let (kind, value) = if let Some(v) = reference.output_id {
            ("output_id", v)
        } else if let Some(v) = reference.path {
            ("path", v)
        } else if let Some(v) = reference.url {
            ("url", v)
        } else {
            (
                "data_url",
                reference.data_url.ok_or_else(NumeraError::runtime)?,
            )
        };
        let mut source = json!({"type":kind});
        source[kind] = json!(value);
        if reference.role == "mask" {
            if references.is_empty() || args.get("mask").is_some() {
                return Err(media_request::invalid(
                    "Supply one mask after the source image.",
                ));
            }
            args["mask"] = source;
        } else {
            references.push(source);
        }
    }
    args["reference_images"] = json!(references);
    generation
        .run(
            args,
            if request.mode == "text-to-image" {
                "generate"
            } else {
                "edit"
            },
            cancel,
        )
        .await
}
