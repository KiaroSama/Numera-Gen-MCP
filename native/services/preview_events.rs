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

#[derive(Default)]
struct JobFeed {
    next_seq: u64,
    events: VecDeque<PreviewEvent>,
}

#[derive(Default)]
struct HubState {
    jobs: HashMap<String, JobFeed>,
    assets: HashMap<String, PreviewAsset>,
    total_asset_bytes: usize,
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
    if lower.contains("bearer ") || lower.contains("sk-") || lower.contains("api_key=") {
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
        "queued" => "queued",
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
        Some(t) if t.is_finite() && t > 0.0 && current <= t * 1.0001 => Some(t),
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
    let v: serde_json::Value = serde_json::from_str(data_json).ok()?;
    let event_type = v["type"].as_str().unwrap_or("");
    let is_partial = matches!(
        event_type,
        "image_generation.partial_image" | "response.image_generation_call.partial_image"
    );
    if !is_partial {
        return None;
    }
    let b64 = v["b64_json"]
        .as_str()
        .or_else(|| v["partial_image_b64"].as_str())?;
    let bytes = STANDARD.decode(b64).ok()?;
    if bytes.len() > MAX_ASSET_BYTES || sniff_preview_mime(&bytes).is_none() {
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
    if !matches!(mime, "image/jpeg" | "image/png") {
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

    /// Store a validated preview frame/chunk bound to `request_id`. Returns `(id, mime)` or `None`.
    pub fn store_asset(&self, request_id: &str, bytes: Vec<u8>) -> Option<(String, &'static str)> {
        if request_id.is_empty() || bytes.is_empty() || bytes.len() > MAX_ASSET_BYTES {
            return None;
        }
        let mime = sniff_preview_mime(&bytes)?;
        let mut guard = self.state.lock().ok()?;
        Self::evict_expired(&mut guard);
        let job_used: usize = guard
            .assets
            .values()
            .filter(|a| a.request_id == request_id)
            .map(|a| a.bytes.len())
            .sum();
        if job_used.saturating_add(bytes.len()) > MAX_JOB_ASSET_BYTES {
            return None;
        }
        if guard.total_asset_bytes.saturating_add(bytes.len()) > MAX_GLOBAL_ASSET_BYTES {
            return None;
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
            let remove_ids: Vec<String> = guard
                .assets
                .iter()
                .filter(|(_, a)| a.request_id == request_id)
                .map(|(k, _)| k.clone())
                .collect();
            for key in remove_ids {
                if let Some(a) = guard.assets.remove(&key) {
                    guard.total_asset_bytes = guard.total_asset_bytes.saturating_sub(a.bytes.len());
                }
            }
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
        let phase = validate_phase(phase).to_owned();
        let (preview_asset_id, preview_mime) = match preview_asset {
            Some((id, mime)) => (Some(id), Some(mime.to_owned())),
            None => (None, None),
        };
        let event = {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let feed = guard.jobs.entry(request_id.to_owned()).or_default();
            feed.next_seq = feed.next_seq.saturating_add(1);
            let ev = PreviewEvent {
                seq: feed.next_seq,
                request_id: request_id.to_owned(),
                modality: modality.to_owned(),
                phase: phase.clone(),
                progress,
                preview_asset_id,
                preview_mime,
                label: sanitize_label(label),
                is_real_preview,
                timestamp: utc_now(),
                terminal_reason: terminal_reason.map(sanitize_label),
            };
            if feed.events.len() >= MAX_EVENTS_PER_JOB {
                feed.events.pop_front();
            }
            feed.events.push_back(ev.clone());
            ev
        };
        if is_terminal_phase(&phase) {
            self.clear_job_assets(request_id);
        }
        let _ = self.tx.send(event.clone());
        event
    }

    pub fn events_after(&self, request_id: &str, after_seq: u64) -> Vec<PreviewEvent> {
        let Ok(guard) = self.state.lock() else {
            return Vec::new();
        };
        guard
            .jobs
            .get(request_id)
            .map(|feed| {
                feed.events
                    .iter()
                    .filter(|ev| ev.seq > after_seq)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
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
mod tests {
    use super::*;

    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52,
    ];

    #[test]
    fn preview_hub_enforces_sequence_sanitization_and_isolation() {
        let hub = PreviewHub::new();
        let (asset_id, mime) = hub.store_asset("req-1", PNG_1X1.to_vec()).unwrap();
        assert_eq!(mime, "image/png");
        assert!(hub.get_asset(&asset_id).is_some());
        let e1 = hub.publish(
            "req-1",
            "image",
            "running",
            validate_progress(2.0, Some(4.0), "steps", "comfyui"),
            Some((asset_id.clone(), mime)),
            "Authorization: Bearer secret-token",
            true,
            None,
        );
        assert_eq!(e1.seq, 1);
        assert_eq!(e1.label, "Provider status updated.");
        assert_eq!(hub.events_after("req-2", 0).len(), 0);
        assert!(validate_progress(5.0, Some(4.0), "steps", "test").is_none());
        assert!(validate_progress(f64::NAN, None, "steps", "test").is_none());
        let e2 = hub.publish(
            "req-1",
            "image",
            "completed",
            None,
            None,
            "Final image ready.",
            false,
            None,
        );
        assert_eq!(e2.seq, 2);
        assert!(
            hub.get_asset(&asset_id).is_none(),
            "assets clear on terminal"
        );
        assert_eq!(hub.events_after("req-1", 1).len(), 1);
    }

    #[test]
    fn parsers_reject_malformed_and_decode_valid_previews() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let valid_sse = json!({
            "type": "image_generation.partial_image",
            "partial_image_index": 1,
            "b64_json": STANDARD.encode(PNG_1X1),
        })
        .to_string();
        let (idx, bytes) = parse_openai_partial_image_sse(&valid_sse).unwrap();
        assert_eq!(idx, Some(1));
        assert_eq!(bytes, PNG_1X1);
        assert!(parse_openai_partial_image_sse(r#"{"type":"other"}"#).is_none());
        assert!(parse_openai_partial_image_sse("not json").is_none());

        let mut frame = Vec::from([0, 0, 0, 1, 0, 0, 0, 2]);
        frame.extend_from_slice(PNG_1X1);
        let (mime, payload) = parse_comfy_binary_preview(&frame).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(payload, PNG_1X1);
        assert!(parse_comfy_binary_preview(&[0, 0, 0, 9, 0, 0, 0, 2, 1, 2, 3, 4]).is_none());
        assert_eq!(
            classify_modality("video-to-audio", "generate_media"),
            "audio"
        );
        assert_eq!(classify_modality("image-to-image", "edit_image"), "image");
        assert_eq!(
            classify_modality("text-to-video", "generate_media"),
            "video"
        );
        assert_eq!(classify_modality("text-to-3d", "generate_media"), "3d");
        assert_eq!(classify_modality("unknown", "generate_image"), "image");
        assert_eq!(classify_modality("unknown", "other"), "generic");

        // Exercise magic-byte sniffers, sanitization, and phase validation branches.
        assert_eq!(sniff_preview_mime(b"short"), None);
        assert_eq!(
            sniff_preview_mime(b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01"),
            Some("image/jpeg")
        );
        assert_eq!(
            sniff_preview_mime(b"RIFF\x00\x00\x00\x00WEBP"),
            Some("image/webp")
        );
        assert_eq!(
            sniff_preview_mime(b"GIF89a\x01\x00\x01\x00\x00\x00"),
            Some("image/gif")
        );
        assert_eq!(
            sniff_preview_mime(b"RIFF\x00\x00\x00\x00WAVE"),
            Some("audio/wav")
        );
        assert_eq!(
            sniff_preview_mime(b"fLaC\x00\x00\x00\x22\x00\x00\x00\x00"),
            Some("audio/flac")
        );
        assert_eq!(
            sniff_preview_mime(b"OggS\x00\x02\x00\x00\x00\x00\x00\x00"),
            Some("audio/ogg")
        );
        assert_eq!(
            sniff_preview_mime(b"ID3\x03\x00\x00\x00\x00\x00\x00\x00\x00"),
            Some("audio/mpeg")
        );
        assert_eq!(
            sniff_preview_mime(b"\x00\x00\x00\x18ftypisom"),
            Some("video/mp4")
        );
        assert_eq!(
            sniff_preview_mime(b"glTF\x02\x00\x00\x00\x00\x00\x00\x00"),
            Some("model/gltf-binary")
        );
        assert_eq!(sniff_preview_mime(b"unknownbytes123"), None);

        assert_eq!(sanitize_label("   "), "Waiting for provider updates.");
        assert_eq!(sanitize_label("sk-123456"), "Provider status updated.");
        assert_eq!(sanitize_label("api_key=abc"), "Provider status updated.");
        for ph in [
            "queued",
            "submitting",
            "running",
            "finalizing",
            "completed",
            "partial",
            "failed",
            "cancelled",
            "outcome_unknown",
        ] {
            assert_eq!(validate_phase(ph), ph);
        }
        assert_eq!(validate_phase("bogus"), "running");
        assert!(validate_progress(-1.0, None, "s", "t").is_none());
        assert!(validate_progress(1.0, Some(0.0), "s", "t").is_none());
        assert!(validate_progress(1.0, None, "s", "t").is_some());
        assert!(
            PreviewHub::default()
                .store_asset("", PNG_1X1.to_vec())
                .is_none()
        );
        assert!(PreviewHub::default().store_asset("r1", vec![]).is_none());
        assert!(
            PreviewHub::default()
                .store_asset("r1", b"not-media-bytes!".to_vec())
                .is_none()
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let hub = PreviewHub::new();
            let _rx = hub.subscribe();
            with_active_preview(hub.clone(), "tl-1".into(), "image", async {
                emit_active_phase("running", None, "Polling");
                emit_active_partial_image(PNG_1X1.to_vec(), "Frame 1");
            })
            .await;
            let snap = hub.snapshot("tl-1");
            assert_eq!(snap["events"].as_array().unwrap().len(), 2);
            hub.clear_job_assets("tl-1");
        });

        // Exercise ring eviction, partial_image_b64, invalid base64, non-media SSE, and short/JPEG ComfyUI frames.
        let hub = PreviewHub::new();
        for i in 0..(MAX_EVENTS_PER_JOB + 4) {
            hub.publish(
                "ring",
                "image",
                "running",
                None,
                None,
                &format!("step {i}"),
                false,
                None,
            );
        }
        assert_eq!(hub.events_after("ring", 0).len(), MAX_EVENTS_PER_JOB);
        let resp_sse = json!({
            "type": "response.image_generation_call.partial_image",
            "partial_image_b64": STANDARD.encode(PNG_1X1),
        })
        .to_string();
        assert!(parse_openai_partial_image_sse(&resp_sse).is_some());
        let bad_b64 = json!({
            "type": "image_generation.partial_image",
            "b64_json": "!!!not-base64!!!",
        })
        .to_string();
        assert!(parse_openai_partial_image_sse(&bad_b64).is_none());
        let non_media = json!({
            "type": "image_generation.partial_image",
            "b64_json": STANDARD.encode(b"plain text bytes!!"),
        })
        .to_string();
        assert!(parse_openai_partial_image_sse(&non_media).is_none());
        let missing_b64 = json!({"type": "image_generation.partial_image"}).to_string();
        assert!(parse_openai_partial_image_sse(&missing_b64).is_none());

        assert!(parse_comfy_binary_preview(&[0; 4]).is_none());
        let mut jpeg_frame = Vec::from([0, 0, 0, 1, 0, 0, 0, 1]);
        jpeg_frame.extend_from_slice(b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01");
        assert_eq!(
            parse_comfy_binary_preview(&jpeg_frame).unwrap().0,
            "image/jpeg"
        );
        let mut bad_payload = Vec::from([0, 0, 0, 1, 0, 0, 0, 2]);
        bad_payload.extend_from_slice(b"RIFF\x00\x00\x00\x00WAVE");
        assert!(parse_comfy_binary_preview(&bad_payload).is_none());
        assert!(is_terminal_phase("partial"));
        assert!(is_terminal_phase("failed"));
        assert!(is_terminal_phase("cancelled"));
        assert!(is_terminal_phase("outcome_unknown"));
        assert!(!is_terminal_phase("running"));
    }

    #[test]
    fn provider_preview_coverage_manifest_covers_every_catalog_route() {
        let cat = crate::router::catalog::get().expect("catalog loads");
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../docs/testing/provider-preview-coverage.json"
        ))
        .expect("valid provider-preview-coverage.json");
        let rows = manifest["routes"].as_array().expect("routes array");
        assert_eq!(rows.len(), cat.all().count());
        let mut seen = std::collections::BTreeSet::new();
        for row in rows {
            let prov = row["provider"].as_str().expect("provider");
            let model = row["model"].as_str().expect("model");
            let status = row["support_status"].as_str().expect("support_status");
            assert!(
                matches!(
                    status,
                    "real_media" | "real_progress" | "status_only" | "unknown"
                ),
                "invalid support_status {status} for {prov}/{model}"
            );
            assert!(
                seen.insert((prov.to_owned(), model.to_owned())),
                "duplicate preview coverage row {prov}/{model}"
            );
        }
        for model in cat.all() {
            assert!(
                seen.contains(&(model.provider.clone(), model.id.clone())),
                "missing preview coverage row for {}/{}",
                model.provider,
                model.id
            );
        }
    }
}
