//! Read-only job status, cancel, SSE preview stream, and ephemeral preview asset API.
use super::{Reply, Result, Studio, binary, empty, insert, invalid};
use crate::{
    compat::value::json as compat_json,
    router::typed,
    services::{
        finalization::locked,
        preview_events::{
            MAX_EVENTS_PER_JOB, classify_modality, is_terminal_phase, validate_phase,
        },
    },
};
use hyper::{StatusCode, body::Bytes, header};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use uuid::Uuid;

fn validate_request_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 100
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err(invalid("Select a valid request ID."));
    }
    Ok(())
}

fn receipt_snapshot(receipt: &crate::jobs::Receipt) -> Value {
    let status = validate_phase(receipt.status());
    let modality = classify_modality(
        receipt.value["mode"].as_str().unwrap_or(""),
        receipt.value["operation"].as_str().unwrap_or(""),
    );
    let label = match status {
        "completed" => "Generation completed.",
        "partial" => "Partial outputs available. Check the existing job for recovery.",
        "failed" => "Generation failed.",
        "cancelled" => "Job cancelled.",
        "outcome_unknown" => "Outcome unknown. Inspect the existing job before any new submission.",
        "queued" => "Queued locally.",
        "submitting" => "Submission intent recorded.",
        "finalizing" => "Verifying and saving final outputs.",
        _ => "Provider job still running.",
    };
    json!({"request_id": receipt.value["request_id"].as_str(), "status": status, "phase": status,
        "modality": modality, "label": label, "is_real_preview": false,
        "timestamp": receipt.value["updated_at"].as_str().unwrap_or("")})
}

/// Keep the store lock while publishing so stale background observations cannot win a cancel race.
pub(super) fn publish_persisted(
    app: &crate::mcp::application::Application,
    id: &str,
) -> Result<Value> {
    let store = locked(&app.store)?;
    let receipt = store.get(id)?;
    let snapshot = receipt_snapshot(&receipt);
    app.previews.publish_durable(
        id,
        snapshot["modality"].as_str().unwrap_or("generic"),
        snapshot["status"].as_str().unwrap_or("outcome_unknown"),
        snapshot["label"].as_str().unwrap_or("Job state updated."),
    );
    Ok(snapshot)
}

impl Studio {
    pub(super) async fn api_jobs_list(&self, params: &BTreeMap<String, String>) -> Result<Value> {
        let status = params
            .get("status")
            .map(String::as_str)
            .filter(|s| !s.is_empty() && *s != "all");
        let offset = params
            .get("offset")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);
        let limit = params
            .get("limit")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(40)
            .clamp(1, 200);
        let mut jobs: Vec<Value> = locked(&self.app.store)?
            .list_jobs(status, offset, limit)?
            .into_iter()
            .map(|v| typed(&v))
            .collect::<Result<Vec<_>>>()?;
        let has_more = jobs.len() > limit as usize;
        jobs.truncate(limit as usize);
        for job in &mut jobs {
            super::api::clean_paths_in_json(job);
            if let Some(pid) = job["provider"].as_str().map(str::to_owned) {
                job["icon"] = super::icons::icon_meta(&pid);
            }
        }
        Ok(json!({ "jobs": jobs, "offset": offset, "limit": limit, "has_more": has_more }))
    }

    pub(super) async fn api_job_detail(&self, id: &str, refresh: bool) -> Result<Value> {
        validate_request_id(id)?;
        let mut job = self
            .app
            .call(
                "get_job",
                compat_json!({ "request_id": id, "refresh": refresh }),
                &self.app.stop,
            )
            .await
            .and_then(|v| typed(&v))?;
        super::api::clean_paths_in_json(&mut job);
        if refresh {
            publish_persisted(&self.app, id)?;
        }
        let preview = self.app.previews.snapshot(id);
        Ok(json!({
            "job": job,
            "preview": preview,
        }))
    }

    pub(super) fn api_preview_coverage(&self) -> Result<Reply> {
        const MANIFEST: &[u8] = include_bytes!("../../docs/testing/provider-preview-coverage.json");
        let mut resp = binary(
            "application/json; charset=utf-8",
            Bytes::from_static(MANIFEST),
        )?;
        insert(&mut resp, header::CACHE_CONTROL, "private, max-age=3600")?;
        Ok(resp)
    }

    pub(super) async fn api_job_cancel(&self, id: &str) -> Result<Value> {
        validate_request_id(id)?;
        let result = self
            .app
            .call(
                "cancel_job",
                compat_json!({"request_id": id}),
                &self.app.stop,
            )
            .await;
        // Cancellation may race a completed output, or fail after local waiting was stopped.
        // Always reconcile from storage rather than fabricating a cancelled/failed preview.
        let snapshot = publish_persisted(&self.app, id)?;
        let mut result = typed(&result?)?;
        result["status"] = snapshot["status"].clone();
        result["snapshot"] = snapshot;
        Ok(result)
    }

    /// Bounded read-only SSE/JSON event snapshot for a single job.
    pub(super) async fn api_job_events(
        &self,
        id: &str,
        params: &BTreeMap<String, String>,
        wants_sse: bool,
    ) -> Result<Reply> {
        validate_request_id(id)?;
        let after = params
            .get("after")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        // Subscribe before replay so there is no gap between the stored ring and live events.
        let mut rx = self.app.previews.subscribe();
        let (initial_snapshot, mut page) = {
            let store = locked(&self.app.store)?;
            let snapshot = receipt_snapshot(&store.get(id)?);
            // Match durable state and replay under the same store-to-hub lock order used
            // by publication, preventing old terminal snapshots from closing recovered jobs.
            let page = self.app.previews.event_page(id, after);
            (snapshot, page)
        };
        if !wants_sse {
            let payload = json!({"request_id": id, "status": initial_snapshot["status"],
                "snapshot": initial_snapshot, "events": page.events, "oldest_seq": page.oldest_seq,
                "latest_seq": page.latest_seq, "cursor_reset": page.cursor_reset});
            let mut reply = binary(
                "application/json; charset=utf-8",
                Bytes::from(
                    serde_json::to_vec(&payload)
                        .map_err(|_| crate::error::NumeraError::runtime())?,
                ),
            )?;
            insert(&mut reply, header::CACHE_CONTROL, "private, no-store")?;
            return Ok(reply);
        }
        let mut buf = String::new();
        if page.cursor_reset {
            buf.push_str(&format!(
                "event: reset\ndata: {}\n\n",
                json!({"request_id": id, "latest_seq": page.latest_seq})
            ));
        }
        let mut last_seq = if page.cursor_reset { 0 } else { after };
        let mut count = 0;
        let mut terminal = is_terminal_phase(initial_snapshot["status"].as_str().unwrap_or(""));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            for ev in page.events {
                last_seq = ev.seq;
                count += 1;
                terminal |= is_terminal_phase(&ev.phase);
                let line =
                    serde_json::to_string(&ev).map_err(|_| crate::error::NumeraError::runtime())?;
                buf.push_str(&format!("id: {}\nevent: preview\ndata: {line}\n\n", ev.seq));
                if count >= MAX_EVENTS_PER_JOB {
                    break;
                }
            }
            if terminal || count >= MAX_EVENTS_PER_JOB || tokio::time::Instant::now() >= deadline {
                break;
            }
            loop {
                let remain = deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(remain, rx.recv()).await {
                    Ok(Ok(ev)) if ev.request_id == id && ev.seq > last_seq => break,
                    Ok(Ok(_)) if tokio::time::Instant::now() < deadline => continue,
                    Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => break,
                    _ => {
                        terminal = true;
                        break;
                    }
                }
            }
            page = self.app.previews.event_page(id, last_seq);
        }
        // Durable snapshots never consume sequence IDs and cover restarts or an empty/evicted feed.
        let snapshot = receipt_snapshot(&locked(&self.app.store)?.get(id)?);
        buf.push_str(&format!("event: snapshot\ndata: {}\n\n", snapshot));
        let mut reply = binary("text/event-stream; charset=utf-8", Bytes::from(buf))?;
        insert(&mut reply, header::CACHE_CONTROL, "private, no-store")?;
        Ok(reply)
    }

    pub(super) fn api_preview_asset(&self, id: &str) -> Result<Reply> {
        if Uuid::parse_str(id).is_err() {
            return Ok(empty(StatusCode::NOT_FOUND));
        }
        let Some(asset) = self.app.previews.get_asset(id) else {
            return Ok(empty(StatusCode::NOT_FOUND));
        };
        let mut resp = binary(asset.mime, Bytes::from(asset.bytes))?;
        insert(&mut resp, header::CACHE_CONTROL, "private, no-store")?;
        Ok(resp)
    }
}
