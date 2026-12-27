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

fn run_gflow_artifact(
    bin: Option<&str>,
    model_id: &str,
    mode: &str,
    prompt: Option<&str>,
    aspect: Option<&str>,
) -> Result<crate::media::fal::Artifact> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let is_video = mode.ends_with("-video");
    let (ext, mime, kind) = if is_video {
        ("mp4", "video/mp4", Kind::Video)
    } else {
        ("png", "image/png", Kind::Image)
    };
    let prompt = prompt.ok_or_else(|| invalid("A prompt is required for Google Flow."))?;
    let out_file =
        std::env::temp_dir().join(format!("numera-gflow-{}.{ext}", uuid::Uuid::new_v4()));
    let args = super::gflow::build_media_args(model_id, mode, prompt, &out_file, aspect)?;
    let _ = super::gflow::run_media_with(bin, &args, std::time::Duration::from_secs(240))?;
    let bytes = std::fs::read(&out_file).map_err(|_| {
        let _ = std::fs::remove_file(&out_file);
        NumeraError::new(
            "invalid_response",
            "Google Flow CLI finished without writing the expected output file.",
        )
    })?;
    let _ = std::fs::remove_file(&out_file);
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
            let artifact = tokio::task::spawn_blocking(move || {
                let bin = super::gflow::default_bin();
                run_gflow_artifact(
                    bin.as_deref(),
                    &model_id,
                    &mode,
                    prompt.as_deref(),
                    aspect.as_deref(),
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
mod tests {
    use super::*;
    use crate::services::media_request::Reference as InputRef;
    use serde_json::json as sjson;

    #[test]
    fn lookup_and_preflight_validate_generator_models() {
        let conn = json!({
            "adapter": "generator",
            "provider": "openai",
            "configuredModels": [{"id": "gpt-image-2"}]
        });
        let row = lookup(&conn, "gpt-image-2").unwrap();
        assert!(lookup(&conn, "missing").is_err());
        let non_gen = json!({"adapter":"fal-queue","configuredModels":[{"id":"gpt-image-2"}]});
        assert!(lookup(&non_gen, "gpt-image-2").is_err());

        let req = Request {
            request_id: Some("r1".into()),
            connection: None,
            model: Some("gpt-image-2".into()),
            mode: "text-to-image".into(),
            prompt: Some("cat".into()),
            parameters: sjson!({}),
            references: vec![],
            wait: true,
            output_subdirectory: None,
            filename_prefix: None,
        };
        assert!(
            preflight(
                &conn,
                row,
                &req,
                &sjson!({}),
                &json!({"files":{"maxReferences":4}})
            )
            .is_ok()
        );

        let too_many = Request {
            references: vec![InputRef {
                kind: Kind::Image,
                role: "image".into(),
                path: None,
                output_id: None,
                url: Some("https://example.com/a.png".into()),
                data_url: None,
            }],
            ..req
        };
        assert!(
            preflight(
                &conn,
                row,
                &too_many,
                &sjson!({}),
                &json!({"files":{"maxReferences":0}})
            )
            .is_err()
        );
    }

    #[test]
    fn geometry_checks_mask_kling_adobe_director_and_durations() {
        let info = |kind: Kind, mime: &str, meta: serde_json::Value| Inspected {
            kind,
            mime: mime.into(),
            format: "png".into(),
            metadata: meta,
        };
        let mk_model = |provider: &str, id: &str, engine: &str| Model {
            provider: provider.into(),
            id: id.into(),
            name: id.into(),
            modes: vec!["image-to-video".into()],
            engine: engine.into(),
            limits: sjson!({}),
            note: None,
        };

        // Mask dimension & MIME check
        let mut g = Geometry::default();
        let om = mk_model("openai", "gpt-image-2", "openai-image");
        g.check(
            &om,
            &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
            "image",
            100,
        )
        .unwrap();
        assert!(
            g.check(
                &om,
                &info(
                    Kind::Image,
                    "image/jpeg",
                    sjson!({"width":512,"height":512})
                ),
                "mask",
                100
            )
            .is_err()
        );
        assert!(
            g.check(
                &om,
                &info(Kind::Image, "image/png", sjson!({"width":256,"height":256})),
                "mask",
                100
            )
            .is_err()
        );
        g.check(
            &om,
            &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
            "mask",
            100,
        )
        .unwrap();

        // Kling size / ratio
        let mut g = Geometry::default();
        let kl = mk_model("kling", "kling-4.5-preview", "kling");
        assert!(
            g.check(
                &kl,
                &info(Kind::Image, "image/png", sjson!({"width":200,"height":200})),
                "image",
                100
            )
            .is_err()
        );
        g.check(
            &kl,
            &info(Kind::Image, "image/png", sjson!({"width":600,"height":600})),
            "image",
            100,
        )
        .unwrap();

        // Adobe 10MB cap
        let mut g = Geometry::default();
        let ad = mk_model("adobe", "ff", "firefly-image");
        assert!(
            g.check(
                &ad,
                &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
                "image",
                11 * 1024 * 1024
            )
            .is_err()
        );

        // Director exact dimensions
        let mut g = Geometry::default();
        let nai = mk_model("novelai", "nai", "novel-image");
        assert!(
            g.check(
                &nai,
                &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
                "director",
                100
            )
            .is_err()
        );
        g.check(
            &nai,
            &info(
                Kind::Image,
                "image/png",
                sjson!({"width":1024,"height":1536}),
            ),
            "director",
            100,
        )
        .unwrap();

        // Higgsfield video/audio duration caps
        let mut g = Geometry::default();
        let hf = mk_model("higgsfield", "hf", "higgsfield");
        assert!(
            g.check(
                &hf,
                &info(Kind::Video, "video/mp4", sjson!({"duration_ms":35000})),
                "video",
                100
            )
            .is_err()
        );
        let mut g = Geometry::default();
        g.check(
            &hf,
            &info(Kind::Video, "video/mp4", sjson!({"duration_ms":5000})),
            "video",
            100,
        )
        .unwrap();
        g.check(
            &hf,
            &info(Kind::Audio, "audio/wav", sjson!({"duration_ms":10000})),
            "audio",
            100,
        )
        .unwrap();

        // Meta Muse minimum 4s
        let mut g = Geometry::default();
        let mv = mk_model("meta", "muse", "meta-video");
        assert!(
            g.check(
                &mv,
                &info(Kind::Video, "video/mp4", sjson!({"duration_ms":2000})),
                "video",
                100
            )
            .is_err()
        );
        g.check(
            &mv,
            &info(Kind::Video, "video/mp4", sjson!({"duration_ms":5000})),
            "video",
            100,
        )
        .unwrap();
    }

    #[test]
    fn run_gflow_artifact_validates_prompt_and_missing_bin() {
        assert_eq!(
            run_gflow_artifact(None, "imagen-4", "text-to-image", None, None)
                .unwrap_err()
                .code,
            "invalid_input"
        );
        assert_eq!(
            run_gflow_artifact(None, "imagen-4", "text-to-image", Some("cat"), None)
                .unwrap_err()
                .code,
            "setup_required"
        );
        assert_eq!(
            run_gflow_artifact(None, "veo-3.1-fast", "text-to-video", Some("cat"), None)
                .unwrap_err()
                .code,
            "setup_required"
        );
    }

    #[cfg(unix)]
    #[test]
    fn run_gflow_artifact_reads_output_and_reports_missing_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("numera-prov-gflow-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            let mut perms = std::fs::metadata(&p).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&p, perms).unwrap();
            p.to_string_lossy().into_owned()
        };
        let writer = make(
            "gflow-write",
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"--out-file\" ]; then shift; printf 'ok' > \"$1\"; fi\n  shift\ndone\necho '{}'\n",
        );
        let art = run_gflow_artifact(
            Some(&writer),
            "imagen-4",
            "text-to-image",
            Some("cat"),
            Some("16:9"),
        )
        .unwrap();
        assert_eq!(art.kind, Kind::Image);
        assert!(art.url.starts_with("data:image/png;base64,"));
        let vid = run_gflow_artifact(
            Some(&writer),
            "veo-3.1-fast",
            "text-to-video",
            Some("cat"),
            None,
        )
        .unwrap();
        assert_eq!(vid.kind, Kind::Video);
        assert!(vid.url.starts_with("data:video/mp4;base64,"));
        let noop = make("gflow-noop", "#!/bin/sh\necho '{}'\n");
        assert_eq!(
            run_gflow_artifact(Some(&noop), "imagen-4", "text-to-image", Some("cat"), None)
                .unwrap_err()
                .code,
            "invalid_response"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
