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

struct TempDirGuard(std::path::PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const MAX_GFLOW_OUTPUT_BYTES: u64 = 128 * 1024 * 1024;

fn sniff_gflow_mime(bytes: &[u8], is_video: bool) -> Result<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok("image/png");
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Ok("image/jpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok("image/webp");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Ok("video/mp4");
    }
    if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Ok("video/webm");
    }
    let _ = is_video;
    Err(NumeraError::new(
        "invalid_response",
        "Google Flow CLI returned an unrecognized or non-media output file.",
    ))
}

fn validate_inside_dir(
    root: &std::path::Path,
    candidate: &std::path::Path,
) -> Result<std::path::PathBuf> {
    let meta = std::fs::symlink_metadata(candidate).map_err(|_| {
        NumeraError::new(
            "invalid_response",
            "Google Flow CLI finished without writing the expected output file.",
        )
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(NumeraError::new(
            "invalid_response",
            "Google Flow CLI output must be a regular file inside the working directory.",
        ));
    }
    let canon_root = std::fs::canonicalize(root).map_err(|_| NumeraError::storage())?;
    let canon_file = std::fs::canonicalize(candidate).map_err(|_| NumeraError::storage())?;
    if !canon_file.starts_with(&canon_root) {
        return Err(NumeraError::new(
            "invalid_response",
            "Google Flow CLI output escaped the temporary working directory.",
        ));
    }
    Ok(canon_file)
}

fn json_output_candidate(cli_out: &serde_json::Value) -> Option<std::path::PathBuf> {
    let direct = cli_out["output"]
        .as_str()
        .or_else(|| cli_out["path"].as_str())
        .or_else(|| cli_out["file"].as_str());
    if let Some(s) = direct {
        return Some(std::path::PathBuf::from(s));
    }
    cli_out["files"]
        .as_array()
        .or_else(|| cli_out["outputs"].as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str().or_else(|| v["path"].as_str()))
        .map(std::path::PathBuf::from)
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn run_gflow_artifact(
    bin: Option<&str>,
    model_id: &str,
    mode: &str,
    prompt: Option<&str>,
    aspect: Option<&str>,
    duration: Option<u64>,
    resolution: Option<&str>,
    ref_urls: &[String],
    cancel: &CancellationToken,
) -> Result<crate::media::fal::Artifact> {
    run_gflow_artifact_with_credit_limit(
        bin, model_id, mode, prompt, aspect, duration, resolution, ref_urls, cancel, None,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_gflow_artifact_with_credit_limit(
    bin: Option<&str>,
    model_id: &str,
    mode: &str,
    prompt: Option<&str>,
    aspect: Option<&str>,
    duration: Option<u64>,
    resolution: Option<&str>,
    ref_urls: &[String],
    cancel: &CancellationToken,
    max_credits: Option<u32>,
) -> Result<crate::media::fal::Artifact> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if max_credits.is_some() && !matches!(mode, "text-to-video" | "image-to-video") {
        return Err(invalid("Google Flow credit limits apply to video only."));
    }
    let is_video = mode.ends_with("-video");
    let kind = if is_video { Kind::Video } else { Kind::Image };
    let prompt = prompt.ok_or_else(|| invalid("A prompt is required for Google Flow."))?;
    let work_dir = std::env::temp_dir().join(format!("numera-gflow-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&work_dir).map_err(|_| NumeraError::storage())?;
    let _guard = TempDirGuard(work_dir.clone());
    let mut ref_paths = Vec::with_capacity(ref_urls.len());
    for (idx, url) in ref_urls.iter().enumerate() {
        let Some((meta, b64)) = url.split_once(";base64,") else {
            return Err(invalid("Google Flow references must be inline image data."));
        };
        let ext = match meta {
            "data:image/png" => "png",
            "data:image/jpeg" => "jpg",
            "data:image/webp" => "webp",
            _ => {
                return Err(invalid(
                    "Use PNG, JPEG, or WebP reference images for Google Flow.",
                ));
            }
        };
        let bytes = STANDARD
            .decode(b64)
            .map_err(|_| invalid("Could not decode reference image for Google Flow."))?;
        let p = work_dir.join(format!("ref-{idx}.{ext}"));
        std::fs::write(&p, bytes).map_err(|_| NumeraError::storage())?;
        ref_paths.push(p);
    }
    let out_target = if is_video {
        work_dir.join("out.mp4")
    } else {
        let d = work_dir.join("out");
        std::fs::create_dir_all(&d).map_err(|_| NumeraError::storage())?;
        d
    };
    let mut args = super::gflow::build_media_args_with_refs(
        model_id,
        mode,
        prompt,
        &out_target,
        aspect,
        duration,
        resolution,
        &ref_paths,
    )?;
    if let Some(cap) = max_credits {
        args.push("--max-credits".to_owned());
        args.push(cap.to_string());
    }
    let cli_out = super::gflow::run_media_with_cancel(
        bin,
        &args,
        std::time::Duration::from_secs(240),
        Some(cancel),
    )?;
    let picked = if let Some(candidate) = json_output_candidate(&cli_out) {
        let full = if candidate.is_absolute() {
            candidate
        } else {
            work_dir.join(candidate)
        };
        validate_inside_dir(&work_dir, &full)?
    } else if is_video {
        validate_inside_dir(&work_dir, &out_target)?
    } else {
        let mut media_files: Vec<std::path::PathBuf> = std::fs::read_dir(&out_target)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| {
                p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    matches!(
                        e.to_ascii_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "webp"
                    )
                })
            })
            .collect();
        media_files.sort();
        let first = media_files.into_iter().next().ok_or_else(|| {
            NumeraError::new(
                "invalid_response",
                "Google Flow CLI finished without writing an output image.",
            )
        })?;
        validate_inside_dir(&work_dir, &first)?
    };
    let meta = std::fs::metadata(&picked).map_err(|_| {
        NumeraError::new(
            "invalid_response",
            "Google Flow CLI finished without writing the expected output file.",
        )
    })?;
    if meta.len() == 0 || meta.len() > MAX_GFLOW_OUTPUT_BYTES {
        return Err(NumeraError::new(
            "invalid_response",
            "Google Flow CLI output file is empty or exceeds the size limit.",
        ));
    }
    let bytes = std::fs::read(&picked).map_err(|_| NumeraError::storage())?;
    let mime = sniff_gflow_mime(&bytes, is_video)?;
    Ok(crate::media::fal::Artifact {
        kind,
        role: kind.as_str().into(),
        url: format!("data:{mime};base64,{}", STANDARD.encode(&bytes)),
        reported_mime: Some(mime.to_owned()),
        error: None,
    })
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
        if self.input.model.engine == "gflow" {
            let model_id = self.input.model.id.clone();
            let mode = self.input.request.mode.clone();
            let prompt = self.input.request.prompt.clone();
            let aspect = self.input.parameters["aspect_ratio"]
                .as_str()
                .map(str::to_owned);
            let duration = self.input.parameters["duration"].as_u64();
            let resolution = self.input.parameters["resolution"]
                .as_str()
                .map(str::to_owned);
            // Use the prepared operation so the submitted cap is also part of
            // its reviewed identity. An absent cap preserves gflow's default.
            let max_credits = self
                .operation
                .data()
                .get("max_credits")
                .map(|v| {
                    v.as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or_else(|| invalid("Use a nonnegative whole Flow credit limit."))
                })
                .transpose()?;
            let ref_urls = self.operation.data()["references"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| self.input.refs.iter().map(|r| r.url.clone()).collect());
            let cancel_clone = cancel.clone();
            let artifact = tokio::task::spawn_blocking(move || {
                let bin = super::gflow::default_bin();
                run_gflow_artifact_with_credit_limit(
                    bin.as_deref(),
                    &model_id,
                    &mode,
                    prompt.as_deref(),
                    aspect.as_deref(),
                    duration,
                    resolution.as_deref(),
                    &ref_urls,
                    &cancel_clone,
                    max_credits,
                )
            })
            .await
            .map_err(|_| NumeraError::runtime())??;
            return settle(g, receipt, Outcome::Complete(vec![artifact]), cancel, true).await;
        }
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

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
