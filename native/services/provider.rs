//! Reuse Numera's durable queue, local journal and connection identity for official services.
use super::{
    finalization::locked, generation::Generation, media_finalization, media_request::Request,
    media_wire,
};
use crate::{
    compat::value::{Value, json},
    config::PinnedConnection,
    error::{NumeraError, Result},
    jobs::Receipt,
    media::{Inspected, Kind, fal::Reference},
    router::{
        catalog::{self, Model, invalid},
        wire::{self, Input, Outcome},
    },
};
use tokio_util::sync::CancellationToken;

pub fn lookup(connection: &Value, id: &str) -> Result<&'static Model> {
    if connection["adapter"] != "generator"
        || !crate::error::array(&connection["configuredModels"])
            .iter()
            .any(|v| v["id"] == id)
    {
        return Err(invalid(
            "Enable this generator and model on the connection first.",
        ));
    }
    catalog::get()?.model(
        connection["provider"]
            .as_str()
            .ok_or_else(NumeraError::runtime)?,
        id,
    )
}

pub fn preflight(
    connection: &Value,
    row: &Model,
    request: &Request,
    parameters: &serde_json::Value,
    config: &Value,
) -> Result<()> {
    if request.references.len() as u64 > config["files"]["maxReferences"].as_u64().unwrap_or(14) {
        return Err(invalid(
            "The source count exceeds the local reference limit.",
        ));
    }
    let refs = request
        .references
        .iter()
        .map(|r| Reference {
            kind: r.kind,
            role: r.role.clone(),
            url: format!(
                "data:{};base64,AA==",
                match r.kind {
                    Kind::Image => "image/png",
                    Kind::Audio => "audio/wav",
                    Kind::Video => "video/mp4",
                    Kind::Model3d => "model/gltf-binary",
                }
            ),
        })
        .collect::<Vec<_>>();
    Input {
        model: row,
        request,
        refs: &refs,
        parameters,
        connection,
    }
    .prepare()
    .map(drop)
}

#[derive(Default)]
pub struct Geometry {
    pub base: Option<(u64, u64)>,
    video_ms: u64,
    audio_ms: u64,
}

impl Geometry {
    pub fn check(&mut self, row: &Model, info: &Inspected, role: &str, bytes: usize) -> Result<()> {
        let meta = &info.metadata;
        if info.kind == Kind::Image {
            let w = meta["width"].as_u64().ok_or_else(NumeraError::runtime)?;
            let h = meta["height"].as_u64().ok_or_else(NumeraError::runtime)?;
            if role == "mask" && (self.base != Some((w, h)) || info.mime != "image/png") {
                return Err(invalid(
                    "Use a PNG mask with the same dimensions as the first source image.",
                ));
            }
            if (row.engine == "kling" || row.id.contains("kling-video/v4.5-preview"))
                && (!matches!(info.mime.as_str(), "image/jpeg" | "image/png")
                    || w.min(h) < 300
                    || w.max(h) * 2 > w.min(h) * 5
                    || bytes > 30_000_000)
            {
                return Err(invalid(
                    "Kling needs a JPEG or PNG of at least 300 pixels per side, up to 30 MB, between 2:5 and 5:2.",
                ));
            }

            if row.provider == "adobe" && bytes > 10 * 1024 * 1024 {
                return Err(invalid(
                    "Firefly reference images must fit the 10 MB limit.",
                ));
            }
            if role == "director" && !matches!((w, h), (1024, 1536) | (1536, 1024) | (1472, 1472)) {
                return Err(invalid(
                    "Prepare director references at 1024×1536, 1536×1024 or 1472×1472. Add padding before submitting.",
                ));
            }
            self.base.get_or_insert((w, h));
        }
        if matches!(info.kind, Kind::Audio | Kind::Video) {
            let ms = meta["duration_ms"].as_u64().unwrap_or_default();
            if info.kind == Kind::Video {
                self.video_ms = self.video_ms.saturating_add(ms);
            } else {
                self.audio_ms = self.audio_ms.saturating_add(ms);
            }
            if row.engine == "higgsfield"
                && (ms == 0 || self.video_ms > 30_000 || self.audio_ms > 30_000)
            {
                return Err(invalid(
                    "Limit reference clips to 30 seconds of audio and 30 seconds of video in total.",
                ));
            }
            if row.engine == "meta-video"
                && info.kind == Kind::Video
                && (ms < 4000 || self.video_ms > 30000)
            {
                return Err(invalid(
                    "Muse requires a minimum of four seconds per video and up to 30 seconds combined.",
                ));
            }
        }
        Ok(())
    }
}

pub fn limit(generation: &Generation) -> usize {
    let files = &generation.config.value["files"];
    let bytes = files["maxAggregateBytes"].as_u64().unwrap_or(104857600);
    bytes
        .saturating_mul(4)
        .div_ceil(3)
        .saturating_add(1048576)
        .min(512 * 1024 * 1024) as usize
}

async fn settle(
    g: &Generation,
    mut receipt: Receipt,
    outcome: Outcome,
    cancel: &CancellationToken,
    observe_cancel: bool,
) -> Result<Receipt> {
    let id = receipt.id()?.to_owned();
    match outcome {
        Outcome::Pending(mut handle) => {
            let store = locked(&g.store)?;
            if !handle.is_null() {
                let private = handle
                    .as_object_mut()
                    .and_then(|m| m.remove("detail"))
                    .unwrap_or_default();
                receipt.value["upstream_job"] = Value::from_serde(&handle)?;
                if !private.is_null() && private != serde_json::json!({}) {
                    let identity = store.identity(&id)?;
                    store.save_continuation(&id, &identity, &Value::from_serde(&private)?)?;
                }
            }
            receipt.value["status"] = json!("running");
            receipt.value["generation_outcome"] = json!("running");
            store.update(&mut receipt)?;
            Ok(receipt)
        }
        Outcome::Complete(artifacts) => {
            media_finalization::finalize(g, receipt, Some(artifacts), cancel, observe_cancel).await
        }
        Outcome::Draft(artifacts, draft) => {
            receipt.value["draft_id"] = json!(draft);
            media_finalization::finalize(g, receipt, Some(artifacts), cancel, observe_cancel).await
        }
        Outcome::Failed(status) => locked(&g.store)?.terminate(
            &id,
            status,
            &json!(
                NumeraError::new(
                    "provider_rejection",
                    "The provider ended the existing job without returning media."
                )
                .stage("generation")
            ),
            Some(&receipt),
            Some(&receipt.value["upstream_job"]),
        ),
    }
}

pub struct Submission<'a> {
    pub input: Input<'a>,
    pub operation: wire::Operation,
}

impl Submission<'_> {
    pub async fn run(
        self,
        g: &Generation,
        receipt: Receipt,
        pinned: &PinnedConnection,
        cancel: &CancellationToken,
    ) -> Result<Receipt> {
        let outcome = wire::submit(
            &self.input,
            pinned,
            self.operation,
            receipt.id()?,
            limit(g),
            cancel,
        )
        .await?;
        settle(g, receipt, outcome, cancel, true).await
    }
}

pub async fn refresh(
    g: &Generation,
    receipt: Receipt,
    pinned: &PinnedConnection,
    cancel: &CancellationToken,
    observe_cancel: bool,
    deadline: tokio::time::Instant,
) -> Result<Receipt> {
    let model = receipt.value["requested_model"]
        .as_str()
        .ok_or_else(NumeraError::storage)?;
    let row = lookup(pinned.value(), model)?;
    let id = receipt.id()?;
    let mut handle = receipt.value["upstream_job"].to_serde()?;
    let private = {
        let store = locked(&g.store)?;
        store.continuation(id, &store.identity(id)?)?
    };
    handle["detail"] = private.to_serde()?;
    tokio::time::timeout_at(deadline, async {
        let outcome = wire::poll(row, &handle, pinned, limit(g), cancel).await?;
        settle(g, receipt, outcome, cancel, observe_cancel).await
    })
    .await
    .map_err(|_| media_wire::deadline_error())?
}
