//! Bounded, typed preview events and ephemeral preview asset store for Studio live UX.
//! Strictly separated from final Library outputs and receipts; preview failures never abort jobs.
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::broadcast;
use uuid::Uuid;

pub const MAX_EVENTS_PER_JOB: usize = 64;
pub const MAX_ASSET_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_JOB_ASSET_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_GLOBAL_ASSET_BYTES: usize = 96 * 1024 * 1024;
pub const ASSET_TTL: Duration = Duration::from_secs(600);
pub const BROADCAST_CAPACITY: usize = 64;
pub const MAX_JOB_FEEDS: usize = 256;
pub const JOB_FEED_TTL: Duration = Duration::from_secs(3600);
pub const MAX_PREVIEW_PIXELS: u64 = 16_000_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VerifiedProgress {
    pub current: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
    pub unit: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PreviewEvent {
    pub seq: u64,
    pub request_id: String,
    pub modality: String,
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<VerifiedProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_mime: Option<String>,
    pub label: String,
    pub is_real_preview: bool,
    pub timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PreviewAsset {
    pub id: String,
    pub request_id: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    created_at: Instant,
}

struct JobFeed {
    events: VecDeque<PreviewEvent>,
    touched_at: Instant,
}

impl Default for JobFeed {
    fn default() -> Self {
        Self {
            events: VecDeque::new(),
            touched_at: Instant::now(),
        }
    }
}

#[derive(Default)]
struct HubState {
    jobs: HashMap<String, JobFeed>,
    assets: HashMap<String, PreviewAsset>,
    total_asset_bytes: usize,
    next_seq: u64,
}

#[derive(Debug, Serialize)]
pub struct EventPage {
    pub events: Vec<PreviewEvent>,
    pub oldest_seq: u64,
    pub latest_seq: u64,
    pub cursor_reset: bool,
}

#[derive(Clone)]
pub struct PreviewHub {
    state: Arc<Mutex<HubState>>,
    tx: broadcast::Sender<PreviewEvent>,
}

impl Default for PreviewHub {
    fn default() -> Self {
        Self::new()
    }
}

/// Detect safe preview media MIME purely from leading magic bytes; never trust provider headers.
pub fn sniff_preview_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 12 {
        return None;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE" {
        Some("audio/wav")
    } else if bytes.starts_with(b"fLaC") {
        Some("audio/flac")
    } else if bytes.starts_with(b"OggS") {
        Some("audio/ogg")
    } else if bytes.starts_with(b"ID3") || (bytes[0] == 0xff && (bytes[1] & 0xe0) == 0xe0) {
        Some("audio/mpeg")
    } else if &bytes[4..8] == b"ftyp" {
        Some("video/mp4")
    } else if bytes.starts_with(b"glTF") {
        Some("model/gltf-binary")
    } else {
        None
    }
}

/// Classify output modality from mode string or tool operation, never from input reference type.
pub fn classify_modality(mode: &str, operation: &str) -> &'static str {
    match mode.rsplit("-to-").next().unwrap_or("") {
        "image" => "image",
        "video" => "video",
        "audio" => "audio",
        "3d" => "3d",
        _ if matches!(
            operation,
            "generate_image" | "edit_image" | "generate" | "edit"
        ) =>
        {
            "image"
        }
        _ => "generic",
    }
}

/// Sanitize status labels before emission: bounded length, no control chars or secret-like tokens.
pub fn sanitize_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(180)
        .collect::<String>()
        .trim()
        .to_owned();
    let lower = cleaned.to_ascii_lowercase();
    if [
        "bearer ",
        "sk-",
        "api_key",
        "apikey",
        "api-key",
        "token=",
        "token:",
        "secret",
        "password",
        "authorization",
        "https://",
        "http://",
        "data:",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return "Provider status updated.".to_owned();
    }
    if cleaned.is_empty() {
        "Waiting for provider updates.".to_owned()
    } else {
        cleaned
    }
}

pub fn validate_phase(phase: &str) -> &'static str {
    match phase {
        "prepared" | "queued" => "queued",
        "submitting" => "submitting",
        "running" => "running",
        "finalizing" => "finalizing",
        "completed" => "completed",
        "partial" => "partial",
        "failed" => "failed",
        "cancelled" => "cancelled",
        "outcome_unknown" => "outcome_unknown",
        _ => "running",
    }
}

pub fn is_terminal_phase(phase: &str) -> bool {
    matches!(
        phase,
        "completed" | "partial" | "failed" | "cancelled" | "outcome_unknown"
    )
}

/// Reject non-finite, negative, or out-of-range numeric progress claims.
pub fn validate_progress(
    current: f64,
    total: Option<f64>,
    unit: &str,
    source: &str,
) -> Option<VerifiedProgress> {
    if !current.is_finite() || current < 0.0 {
        return None;
    }
    let total = match total {
        Some(t) if t.is_finite() && t > 0.0 && current <= t => Some(t),
        Some(_) => return None,
        None => None,
    };
    Some(VerifiedProgress {
        current,
        total,
        unit: sanitize_label(unit).chars().take(24).collect(),
        source: sanitize_label(source).chars().take(48).collect(),
    })
}

fn utc_now() -> String {
    jiff::Timestamp::now().to_string()
}

/// Parse OpenAI Image API or Responses API SSE lines for genuine partial preview frames.
pub fn parse_openai_partial_image_sse(data_json: &str) -> Option<(Option<u64>, Vec<u8>)> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    // Bound encoded input before allocation; decoded frames are validated again on storage.
    let max_encoded = MAX_ASSET_BYTES.div_ceil(3) * 4;
    if data_json.len() > max_encoded + 4096 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(data_json).ok()?;
    let event_type = v["type"].as_str().unwrap_or("");
    let is_partial = matches!(
        event_type,
        "image_generation.partial_image"
            | "image_edit.partial_image"
            | "response.image_generation_call.partial_image"
    );
    if !is_partial {
        return None;
    }
    let b64 = v["b64_json"]
        .as_str()
        .or_else(|| v["partial_image_b64"].as_str())?;
    if b64.len() > max_encoded {
        return None;
    }
    let bytes = STANDARD.decode(b64).ok()?;
    if bytes.len() > MAX_ASSET_BYTES || !sniff_preview_mime(&bytes)?.starts_with("image/") {
        return None;
    }
    let idx = v["partial_image_index"].as_u64();
    Some((idx, bytes))
}

/// Parse ComfyUI binary preview frame (8-byte BE header: event_type=1, image_type=1 JPEG | 2 PNG).
pub fn parse_comfy_binary_preview(frame: &[u8]) -> Option<(&'static str, Vec<u8>)> {
    if frame.len() <= 8 || frame.len() - 8 > MAX_ASSET_BYTES {
        return None;
    }
    let event_type = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]);
    let img_type = u32::from_be_bytes([frame[4], frame[5], frame[6], frame[7]]);
    if event_type != 1 || !matches!(img_type, 1 | 2) {
        return None;
    }
    let payload = &frame[8..];
    let mime = sniff_preview_mime(payload)?;
    if !matches!((img_type, mime), (1, "image/jpeg") | (2, "image/png")) {
        return None;
    }
    Some((mime, payload.to_vec()))
}

impl PreviewHub {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        Self {
            state: Arc::new(Mutex::new(HubState::default())),
            tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<PreviewEvent> {
        self.tx.subscribe()
    }

    fn evict_expired(state: &mut HubState) {
        let stale_jobs: Vec<String> = state
            .jobs
            .iter()
            .filter(|(_, feed)| feed.touched_at.elapsed() >= JOB_FEED_TTL)
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale_jobs {
            state.jobs.remove(&id);
            Self::remove_job_assets(state, &id);
        }
        let expired: Vec<String> = state
            .assets
            .iter()
            .filter(|(_, a)| a.created_at.elapsed() >= ASSET_TTL)
            .map(|(k, _)| k.clone())
            .collect();
        for key in expired {
            if let Some(removed) = state.assets.remove(&key) {
                state.total_asset_bytes =
                    state.total_asset_bytes.saturating_sub(removed.bytes.len());
            }
        }
    }

    fn remove_job_assets(state: &mut HubState, request_id: &str) {
        let ids: Vec<String> = state
            .assets
            .iter()
            .filter(|(_, asset)| asset.request_id == request_id)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            if let Some(asset) = state.assets.remove(&id) {
                state.total_asset_bytes = state.total_asset_bytes.saturating_sub(asset.bytes.len());
            }
        }
    }

    fn ensure_feed(state: &mut HubState, request_id: &str) {
        Self::evict_expired(state);
        if !state.jobs.contains_key(request_id)
            && state.jobs.len() >= MAX_JOB_FEEDS
            && let Some(oldest) = state
                .jobs
                .iter()
                .min_by_key(|(_, feed)| feed.touched_at)
                .map(|(id, _)| id.clone())
        {
            state.jobs.remove(&oldest);
            Self::remove_job_assets(state, &oldest);
        }
        state
            .jobs
            .entry(request_id.to_owned())
            .or_default()
            .touched_at = Instant::now();
    }

    /// Store a validated preview frame/chunk bound to `request_id`. Returns `(id, mime)` or `None`.
    pub fn store_asset(&self, request_id: &str, bytes: Vec<u8>) -> Option<(String, &'static str)> {
        if request_id.is_empty() || bytes.is_empty() || bytes.len() > MAX_ASSET_BYTES {
            return None;
        }
        let mime = sniff_preview_mime(&bytes)?;
        let kind = match mime {
            m if m.starts_with("image/") => crate::media::Kind::Image,
            m if m.starts_with("audio/") => crate::media::Kind::Audio,
            "video/mp4" => crate::media::Kind::Video,
            "model/gltf-binary" => crate::media::Kind::Model3d,
            _ => return None,
        };
        let inspected =
            crate::media::inspect(kind, &bytes, MAX_ASSET_BYTES, MAX_PREVIEW_PIXELS).ok()?;
        if inspected.mime != mime {
            return None;
        }
        let mut guard = self.state.lock().ok()?;
        Self::ensure_feed(&mut guard, request_id);
        if guard
            .jobs
            .get(request_id)?
            .events
            .back()
            .is_some_and(|ev| is_terminal_phase(&ev.phase))
        {
            return None;
        }
        let mut job_used: usize = guard
            .assets
            .values()
            .filter(|a| a.request_id == request_id)
            .map(|a| a.bytes.len())
            .sum();
        // Retain recent usable frames instead of filling the budget with obsolete previews.
        while job_used.saturating_add(bytes.len()) > MAX_JOB_ASSET_BYTES
            || guard.total_asset_bytes.saturating_add(bytes.len()) > MAX_GLOBAL_ASSET_BYTES
        {
            let candidate = guard
                .assets
                .iter()
                .filter(|(_, a)| {
                    job_used.saturating_add(bytes.len()) <= MAX_JOB_ASSET_BYTES
                        || a.request_id == request_id
                })
                .min_by_key(|(_, a)| a.created_at)
                .map(|(id, _)| id.clone())?;
            let asset = guard.assets.remove(&candidate)?;
            guard.total_asset_bytes = guard.total_asset_bytes.saturating_sub(asset.bytes.len());
            if asset.request_id == request_id {
                job_used = job_used.saturating_sub(asset.bytes.len());
            }
        }
        let id = Uuid::new_v4().to_string();
        let len = bytes.len();
        guard.assets.insert(
            id.clone(),
            PreviewAsset {
                id: id.clone(),
                request_id: request_id.to_owned(),
                mime,
                bytes,
                created_at: Instant::now(),
            },
        );
        guard.total_asset_bytes = guard.total_asset_bytes.saturating_add(len);
        Some((id, mime))
    }

    /// Retrieve an unexpired preview asset by opaque ID.
    pub fn get_asset(&self, id: &str) -> Option<PreviewAsset> {
        let mut guard = self.state.lock().ok()?;
        Self::evict_expired(&mut guard);
        guard.assets.get(id).cloned()
    }

    /// Dispose ephemeral preview assets owned by `request_id` on terminal state or cancel.
    pub fn clear_job_assets(&self, request_id: &str) {
        if let Ok(mut guard) = self.state.lock() {
            Self::remove_job_assets(&mut guard, request_id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        &self,
        request_id: &str,
        modality: &str,
        phase: &str,
        progress: Option<VerifiedProgress>,
        preview_asset: Option<(String, &'static str)>,
        label: &str,
        is_real_preview: bool,
        terminal_reason: Option<&str>,
    ) -> PreviewEvent {
        self.publish_inner(
            request_id,
            modality,
            phase,
            progress,
            preview_asset,
            label,
            is_real_preview,
            terminal_reason,
            false,
        )
    }

    /// Only a freshly read persisted receipt may reconcile or reopen a terminal preview feed.
    pub fn publish_durable(
        &self,
        request_id: &str,
        modality: &str,
        phase: &str,
        label: &str,
    ) -> PreviewEvent {
        self.publish_inner(
            request_id, modality, phase, None, None, label, false, None, true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn publish_inner(
        &self,
        request_id: &str,
        modality: &str,
        phase: &str,
        progress: Option<VerifiedProgress>,
        preview_asset: Option<(String, &'static str)>,
        label: &str,
        is_real_preview: bool,
        terminal_reason: Option<&str>,
        authoritative: bool,
    ) -> PreviewEvent {
        let phase = validate_phase(phase).to_owned();
        let event = {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            Self::ensure_feed(&mut guard, request_id);
            if authoritative
                && let Some(latest) = guard
                    .jobs
                    .get(request_id)
                    .and_then(|feed| feed.events.back())
                && latest.phase == phase
                && latest.modality == modality
            {
                return latest.clone();
            }
            if !authoritative
                && let Some(latest) = guard
                    .jobs
                    .get(request_id)
                    .and_then(|feed| feed.events.back())
                && is_terminal_phase(&latest.phase)
            {
                return latest.clone();
            }
            let preview_asset = preview_asset.filter(|(id, mime)| {
                !is_terminal_phase(&phase)
                    && guard
                        .assets
                        .get(id)
                        .is_some_and(|asset| asset.request_id == request_id && asset.mime == *mime)
            });
            let (preview_asset_id, preview_mime) = match preview_asset {
                Some((id, mime)) => (Some(id), Some(mime.to_owned())),
                None => (None, None),
            };
            guard.next_seq = guard.next_seq.saturating_add(1);
            let seq = guard.next_seq;
            let feed = guard.jobs.get_mut(request_id).expect("feed was inserted");
            if authoritative
                && feed
                    .events
                    .back()
                    .is_some_and(|ev| is_terminal_phase(&ev.phase) && ev.phase != phase)
            {
                // Recovered durable state starts a fresh replay window; stale terminal events
                // must not close a newly reconnected client's subscription.
                feed.events.clear();
            }
            let ev = PreviewEvent {
                seq,
                request_id: request_id.to_owned(),
                modality: if matches!(modality, "image" | "video" | "audio" | "3d") {
                    modality
                } else {
                    "generic"
                }
                .to_owned(),
                phase: phase.clone(),
                progress: progress
                    .and_then(|p| validate_progress(p.current, p.total, &p.unit, &p.source)),
                is_real_preview: is_real_preview && preview_asset_id.is_some(),
                preview_asset_id,
                preview_mime,
                label: sanitize_label(label),
                timestamp: utc_now(),
                terminal_reason: terminal_reason.map(sanitize_label),
            };
            if feed.events.len() >= MAX_EVENTS_PER_JOB {
                feed.events.pop_front();
            }
            feed.events.push_back(ev.clone());
            if is_terminal_phase(&phase) {
                Self::remove_job_assets(&mut guard, request_id);
            }
            ev
        };
        let _ = self.tx.send(event.clone());
        event
    }

    pub fn events_after(&self, request_id: &str, after_seq: u64) -> Vec<PreviewEvent> {
        self.event_page(request_id, after_seq).events
    }

    pub fn event_page(&self, request_id: &str, after_seq: u64) -> EventPage {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Self::evict_expired(&mut guard);
        let feed = guard.jobs.get(request_id);
        let oldest_seq = feed.and_then(|f| f.events.front()).map_or(0, |ev| ev.seq);
        let latest_seq = feed.and_then(|f| f.events.back()).map_or(0, |ev| ev.seq);
        // A future cursor means server restart or feed eviction; never strand the client.
        let cursor_reset =
            after_seq > latest_seq || (after_seq > 0 && oldest_seq > after_seq.saturating_add(1));
        let events = feed
            .into_iter()
            .flat_map(|f| &f.events)
            .filter(|ev| cursor_reset || ev.seq > after_seq)
            .cloned()
            .map(|mut ev| {
                if ev.preview_asset_id.as_ref().is_some_and(|id| {
                    !guard
                        .assets
                        .get(id)
                        .is_some_and(|asset| asset.request_id == request_id)
                }) {
                    ev.preview_asset_id = None;
                    ev.preview_mime = None;
                    ev.is_real_preview = false;
                }
                ev
            })
            .collect();
        EventPage {
            events,
            oldest_seq,
            latest_seq,
            cursor_reset,
        }
    }

    pub fn snapshot(&self, request_id: &str) -> serde_json::Value {
        let events = self.events_after(request_id, 0);
        let latest = events.last().cloned();
        json!({
            "request_id": request_id,
            "latest": latest,
            "events": events,
        })
    }
}

tokio::task_local! {
    static ACTIVE_PREVIEW: (PreviewHub, String, &'static str);
}

/// Explicitly carry the same authenticated request context into a bounded worker task.
pub fn active_preview() -> Option<(PreviewHub, String, &'static str)> {
    ACTIVE_PREVIEW.try_with(Clone::clone).ok()
}

pub fn has_active_preview() -> bool {
    ACTIVE_PREVIEW.try_with(|_| ()).is_ok()
}

/// Bind an active request's `PreviewHub` across async adapter/poller calls without altering `Generation`.
pub async fn with_active_preview<F: std::future::Future>(
    hub: PreviewHub,
    request_id: String,
    modality: &'static str,
    fut: F,
) -> F::Output {
    ACTIVE_PREVIEW.scope((hub, request_id, modality), fut).await
}

/// Emit a phase/progress update for the currently bound task-local request, if any.
pub fn emit_active_phase(phase: &str, progress: Option<VerifiedProgress>, label: &str) {
    let _ = ACTIVE_PREVIEW.try_with(|(hub, request_id, modality)| {
        hub.publish(
            request_id, modality, phase, progress, None, label, false, None,
        );
    });
}

/// Store and emit a genuine provider-supplied partial preview frame for the bound request, if any.
pub fn emit_active_partial_image(bytes: Vec<u8>, label: &str) {
    let _ = ACTIVE_PREVIEW.try_with(|(hub, request_id, modality)| {
        if let Some(asset) = hub.store_asset(request_id, bytes) {
            hub.publish(
                request_id,
                modality,
                "running",
                None,
                Some(asset),
                label,
                true,
                None,
            );
        }
    });
}

#[cfg(test)]
#[path = "preview_events_tests.rs"]
mod tests;
