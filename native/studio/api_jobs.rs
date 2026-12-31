//! Read-only job status, cancel, SSE preview stream, and ephemeral preview asset API.
use super::{Reply, Result, Studio, binary, empty, insert, invalid};
use crate::{
    compat::value::json as compat_json,
    router::typed,
    services::{finalization::locked, preview_events::is_terminal_phase},
};
use hyper::{StatusCode, body::Bytes, header};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use uuid::Uuid;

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
        if Uuid::parse_str(id).is_err() && id.len() > 128 {
            return Err(invalid("Select a valid request ID."));
        }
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
            let status = job["status"].as_str().unwrap_or("running");
            let mode = job["mode"].as_str().unwrap_or("");
            let op = job["operation"].as_str().unwrap_or("");
            let modality = crate::services::preview_events::classify_modality(mode, op);
            let reason = job["error"]["message"].as_str();
            let label = match status {
                "completed" => "Generation completed.",
                "partial" => "Partial outputs available.",
                "failed" => "Generation failed.",
                "cancelled" => "Job cancelled.",
                "outcome_unknown" => "Outcome unknown; check provider dashboard.",
                "queued" => "Queued at provider.",
                _ => "Provider job still running.",
            };
            self.app
                .previews
                .publish(id, modality, status, None, None, label, false, reason);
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
        let res = self
            .app
            .call(
                "cancel_job",
                compat_json!({ "request_id": id }),
                &self.app.stop,
            )
            .await?;
        self.app.previews.publish(
            id,
            "generic",
            "cancelled",
            None,
            None,
            "Local waiting cancelled.",
            false,
            None,
        );
        typed(&res)
    }

    /// Bounded read-only SSE/JSON event snapshot for a single job.
    pub(super) async fn api_job_events(
        &self,
        id: &str,
        params: &BTreeMap<String, String>,
        wants_sse: bool,
    ) -> Result<Reply> {
        let after = params
            .get("after")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        if !wants_sse {
            let mut events = self.app.previews.events_after(id, after);
            let job_status = locked(&self.app.store)
                .ok()
                .and_then(|s| s.get(id).ok())
                .map(|r| r.status().to_owned());
            if events.is_empty()
                && let Some(ref st) = job_status
            {
                let phase = match st.as_str() {
                    "completed" | "partial" | "failed" | "cancelled" | "outcome_unknown"
                    | "running" | "queued" | "submitting" | "finalizing" => st.as_str(),
                    _ => "running",
                };
                events.push(crate::services::preview_events::PreviewEvent {
                    seq: after.saturating_add(1),
                    request_id: id.to_owned(),
                    modality: "generic".to_owned(),
                    phase: phase.to_owned(),
                    progress: None,
                    preview_asset_id: None,
                    preview_mime: None,
                    label: "Job state loaded from local store.".to_owned(),
                    is_real_preview: false,
                    timestamp: jiff::Timestamp::now().to_string(),
                    terminal_reason: None,
                });
            }
            let payload = serde_json::to_vec(&json!({
                "request_id": id,
                "status": job_status,
                "events": events,
            }))
            .unwrap_or_else(|_| b"{}".to_vec());
            return binary("application/json; charset=utf-8", Bytes::from(payload));
        }

        let mut rx = self.app.previews.subscribe();
        let mut buf = String::new();
        let mut last_seq = after;
        let mut saw_terminal = false;
        for ev in self.app.previews.events_after(id, last_seq) {
            last_seq = ev.seq;
            if is_terminal_phase(&ev.phase) {
                saw_terminal = true;
            }
            if let Ok(line) = serde_json::to_string(&ev) {
                buf.push_str(&format!("id: {}\nevent: preview\ndata: {line}\n\n", ev.seq));
            }
        }
        // Short bounded wait so HTTP/1.1 connection closes cleanly while EventSource reconnects with ?after=.
        if !saw_terminal {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
            while tokio::time::Instant::now() < deadline {
                let remain = deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(remain, rx.recv()).await {
                    Ok(Ok(ev)) if ev.request_id == id && ev.seq > last_seq => {
                        last_seq = ev.seq;
                        let term = is_terminal_phase(&ev.phase);
                        if let Ok(line) = serde_json::to_string(&ev) {
                            buf.push_str(&format!(
                                "id: {}\nevent: preview\ndata: {line}\n\n",
                                ev.seq
                            ));
                        }
                        if term {
                            break;
                        }
                    }
                    Ok(Ok(_)) => continue,
                    _ => break,
                }
            }
        }
        if buf.is_empty() {
            buf.push_str(": keepalive\n\n");
        }
        let mut resp = binary("text/event-stream; charset=utf-8", Bytes::from(buf))?;
        insert(&mut resp, header::CACHE_CONTROL, "no-store")?;
        Ok(resp)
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
