use crate::error::{NumeraError, Result};
use rmcp::model::{Tool, ToolAnnotations};
use serde_json::{Value, json};
use std::sync::Arc;

pub const INSTRUCTIONS: &str = "Use router_catalog and plan_generation to review modes. Call check_route before any test. Only run confirm_test after the user approves that exact cost. Discover connection/model capabilities and documented maximum dimensions before images. Never treat route safety pixel limits as model support or promise native 4K/8K without evidence. Verify original returned dimensions. Reuse one request_id per logical operation. Never resubmit unknown outcomes. References require verified forwarding; files are reliable outputs and local paths may not be accessible to remote hosts. Media generation additionally requires explicit model output kinds, exact modes and typed reference roles; format structure is not semantic quality. Do not replace the host chat model.";

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}
fn string() -> Value {
    json!({"type":"string"})
}
fn pagination() -> Value {
    json!({"limit":{"type":"integer","minimum":1,"maximum":100,"default":25},"offset":{"type":"integer","minimum":0,"maximum":100000,"default":0}})
}

pub fn definitions() -> Result<Vec<Tool>> {
    let image: Value = serde_json::from_str(include_str!(
        "../../schemas/image-request.schema.json"
    ))
    .map_err(|_| {
        NumeraError::new(
            "invalid_configuration",
            "Invalid bundled image request schema.",
        )
    })?;
    let media: Value = serde_json::from_str(include_str!(
        "../../schemas/media-request.schema.json"
    ))
    .map_err(|_| {
        NumeraError::new(
            "invalid_configuration",
            "Invalid bundled media request schema.",
        )
    })?;
    let mut models = pagination();
    models["connection"] = string();
    models["refresh"] = json!({"type":"boolean","default":false});
    let mut catalog = pagination();
    for field in ["provider", "model", "query", "mode"] {
        catalog[field] = string();
    }
    catalog["available_only"] = json!({"type":"boolean","default":false});
    let connection = object(
        json!({"action":{"enum":["save","remove","default","enable","disable","deploy_cloudflare_relay","update_cloudflare_relay_domain","check_cloudflare_relay","set_budget"]},"connection":string(),
        "provider":string(),
        "models":{"type":"array","minItems":1,"maxItems":100,"items":string()},
        "default":{"type":"boolean"},"enabled":{"type":"boolean"},"base_url":string(),"adapter":string(),
        "project_id":string(),"location":string(),"client_id":string(),"account_id":string(),"worker_name":string(),"custom_domain":string(),"zone_id":string(),"relay_url":string(),"token_env":string(),"api_base":string(),
        "daily_limit_usd":{"type":["number","null"],"minimum":0},"monthly_limit_usd":{"type":["number","null"],"minimum":0},"enforce":{"type":"boolean"},
        "workflow":{"type":"object"},"edit":{"type":["object","null"]},"proxy":{"type":["object","null"]}}),
        &["action", "connection"],
    );
    let entries = vec![
        (
            "router_catalog",
            "Browse the packaged generation catalog offline. Filter by provider, route, input mode or text. Website entries include instructions and cannot submit jobs.",
            object(catalog, &[]),
        ),
        (
            "plan_generation",
            "Choose a mode from your prompt and ordered reference types. Check the proposed provider, model, controls and limits. This never reads media or submits a request.",
            object(
                json!({"connection":string(),"provider":string(),"model":string(),"prompt":string(),"output":string(),"mode":string(),
                "parameters":{"type":"object"},"references":{"type":"array","maxItems":50,"items":{"type":"object","properties":{"kind":string(),"role":string()},"required":["kind","role"]}}}),
                &[],
            ),
        ),
        (
            "configure_connection",
            "Preview a change to the managed router. Show the proposed change to the user. To save, repeat that exact change with the revision from the preview. Enter service keys locally in Studio.",
            object(
                json!({"change":connection,"revision":string()}),
                &["change"],
            ),
        ),
        (
            "check_route",
            "Check credentials locally and request metadata where the provider documents a safe GET. No media, prompts or billable jobs are sent. A test offer is a preview only.",
            object(
                json!({"connection":string(),"model":string()}),
                &["connection"],
            ),
        ),
        (
            "confirm_test",
            "Run one short test from check_route. Show the single request and its cost warning first. Requires the user's separate approval. Never retry an uncertain outcome.",
            object(
                json!({"test_id":{"type":"string","format":"uuid"},"confirm_cost":{"type":"boolean","const":true}}),
                &["test_id", "confirm_cost"],
            ),
        ),
        (
            "cleanup_storage",
            "Preview expired router scratch files. Set apply to true to remove only those files. Originals, receipts, configuration and keys stay in place.",
            object(json!({"apply":{"type":"boolean","default":false}}), &[]),
        ),
        (
            "plan_handoff",
            "Plan a consumer handoff locally. Check page or patch capacity, crop coordinates, placement bindings or scientific extraction. Optional pixel checks take three approved local input paths. Never sends media.",
            object(
                json!({"profile":{"type":"string","enum":crate::router::handoff::PROFILES},"connection":string(),"model":string(),
                "references":{"type":"array","maxItems":256,"items":object(json!({"id":string(),"sha256":string()}),&["sha256"])},
                "variant":{"enum":["clean","lettered"]},"zones":{"type":"integer","minimum":0,"maximum":4},"sheet_size":{"type":"integer"},
                "block_id":string(),"asset_id":string(),"dpi":{"type":"integer","minimum":72,"maximum":2400},
                "figures":{"type":"array","maxItems":256,"items":object(json!({"figure_id":string(),"pdf_page":{"type":"integer"},"x0":{"type":"number"},"y0":{"type":"number"},"x1":{"type":"number"},"y1":{"type":"number"}}),&["figure_id","pdf_page","x0","y0","x1","y1"])},
                "pixel_check":object(json!({"source":string(),"edited":string(),"mask":string()}),&["source","edited","mask"])}),
                &["profile"],
            ),
        ),
        (
            "health_check",
            "Check local runtime/configuration/storage; optional read-only connection probe, usage summary, and provider balance fetch. Never verifies generation without an actual generation.",
            object(
                json!({
                    "probe":{"type":"boolean","default":false},
                    "include_usage":{"type":"boolean","default":false},
                    "include_balance":{"type":"boolean","default":false}
                }),
                &[],
            ),
        ),
        (
            "list_connections",
            "List redacted configured connections and credential readiness; no provider generation.",
            object(json!({}), &[]),
        ),
        (
            "list_models",
            "List configured model IDs/names without network when present; refresh additionally discovers bounded provider catalogs with evidence. A failed catalog does not prove explicit models unavailable.",
            object(models, &[]),
        ),
        (
            "get_model_capabilities",
            "List ratio presets, documented model resolution tiers/pixel sizes and custom-dimension status; separate selected-route forwarding, account availability and verification evidence for one model.",
            object(
                json!({"connection":string(),"model":{"type":"string","minLength":1}}),
                &["model"],
            ),
        ),
        (
            "generate_image",
            "Submit one authorized image generation, saving validated original files. Reuse request_id for duplicates; never retry an unknown outcome.",
            image.clone(),
        ),
        (
            "edit_image",
            "Image-to-image, comic editing, in-image translation and authorized watermark removal. Provide reference_images and an explicit prompt; edit_region={x,y,width,height} selects a pixel rectangle on the first reference and requires native mask support. target_language requests in-image translation. upscale=true requests a larger native size through the same model, with exactly one reference and numeric size; no local resizing. Unsupported references/masks fail before submission; no paid fallback.",
            image,
        ),
        (
            "generate_media",
            "Generate or transform explicitly configured image, video, audio or 3D media. Typed references require evidenced forwarding; persist one request_id and never replay unknown outcomes. No automatic upload, conversion or paid fallback.",
            media,
        ),
        (
            "get_media_output_info",
            "Verify an owned original media file, kind, format, byte hash and structural metadata. Does not decode/render video or 3D or establish model quality.",
            object(
                json!({"output_id":{"type":"string","format":"uuid"}}),
                &["output_id"],
            ),
        ),
        (
            "get_job",
            "Inspect an owned persistent receipt, optionally refresh an existing upstream job; never resubmit.",
            object(
                json!({"request_id":string(),"refresh":{"type":"boolean","default":false}}),
                &["request_id"],
            ),
        ),
        (
            "cancel_job",
            "Stop local waiting for an owned request; request targeted upstream cancellation only when supported. Does not prove a refund.",
            object(json!({"request_id":string()}), &["request_id"]),
        ),
        (
            "list_jobs",
            "List redacted summaries of owned persistent job receipts with optional status filter and bounded pagination.",
            object(
                json!({
                    "status": {
                        "type": "string",
                        "enum": ["running", "outcome_unknown", "completed", "partial", "failed", "cancelled"]
                    },
                    "offset": { "type": "integer", "minimum": 0, "default": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50, "default": 20 }
                }),
                &[],
            ),
        ),
        (
            "list_outputs",
            "List only Numera-owned output records with bounded pagination.",
            object(pagination(), &[]),
        ),
        (
            "get_output_info",
            "Verify owned image bytes/hash/metadata and optionally return a bounded derivative preview.",
            object(
                json!({"output_id":{"type":"string","format":"uuid"},"preview":{"type":"boolean","default":false}}),
                &["output_id"],
            ),
        ),
    ];
    entries
        .into_iter()
        .map(|(name, description, schema)| {
            let schema = schema
                .as_object()
                .cloned()
                .ok_or_else(NumeraError::runtime)?;
            let read = !matches!(
                name,
                "generate_image"
                    | "edit_image"
                    | "generate_media"
                    | "get_job"
                    | "cancel_job"
                    | "check_route"
                    | "confirm_test"
                    | "cleanup_storage"
                    | "configure_connection"
            );
            let annotations = ToolAnnotations::new()
                .read_only(read)
                .destructive(matches!(name, "configure_connection" | "cleanup_storage"))
                .idempotent(read || name == "cancel_job")
                .open_world(!matches!(
                    name,
                    "list_connections"
                        | "router_catalog"
                        | "plan_generation"
                        | "plan_handoff"
                        | "cleanup_storage"
                        | "configure_connection"
                        | "list_jobs"
                        | "list_outputs"
                        | "get_output_info"
                        | "get_media_output_info"
                ));
            Ok(Tool::new(name, description, Arc::new(schema))
                .with_annotations(annotations)
                .with_raw_output_schema(Arc::new(
                    json!({"type":"object","additionalProperties":{}})
                        .as_object()
                        .cloned()
                        .ok_or_else(NumeraError::runtime)?,
                )))
        })
        .collect()
}

pub fn validate_fields(name: &str, args: &crate::compat::value::Value) -> Result<()> {
    static TOOLS: std::sync::OnceLock<Vec<Tool>> = std::sync::OnceLock::new();
    if TOOLS.get().is_none() {
        let _ = TOOLS.set(definitions()?);
    }
    let tool = TOOLS
        .get()
        .ok_or_else(NumeraError::runtime)?
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| NumeraError::new("invalid_input", "Unknown tool name."))?;
    if !matches!(name, "generate_image" | "edit_image") {
        let invalid = || {
            NumeraError::new(
                "invalid_input",
                "Tool arguments do not match the public schema.",
            )
        };
        let obj = args.as_object().ok_or_else(invalid)?;
        let properties = tool.input_schema["properties"]
            .as_object()
            .ok_or_else(NumeraError::runtime)?;
        if obj
            .keys()
            .any(|key| key.as_str().is_none_or(|s| !properties.contains_key(s)))
        {
            return Err(invalid());
        }
    }
    Ok(())
}
