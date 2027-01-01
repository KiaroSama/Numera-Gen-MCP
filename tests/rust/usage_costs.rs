//! Integration tests for v2.2.0 usage/cost tracking, budget caps, ANSI TTY logs, and path healing.
use numera_gen_mcp::{
    compat::value::json as cjson,
    config::Config,
    jobs::{Receipt, Store},
    router::{
        catalog::Model,
        usage::{
            check_budget, compute_budget_status, estimate_cost, infer_provider,
            lookup_catalog_model, resolve_actual_cost, save_budget, summarize_usage,
        },
    },
};
use serde_json::json;
use std::{collections::HashMap, fs, path::PathBuf};
use uuid::Uuid;

struct TempDir {
    path: PathBuf,
}
impl TempDir {
    fn new(tag: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work/usage-tests")
            .join(format!("{tag}-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn set_private(path: &std::path::Path, dir: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if dir { 0o700 } else { 0o600 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(not(unix))]
    {
        let _ = (path, dir);
    }
}

fn minimal_config(root: &std::path::Path) -> serde_json::Value {
    let out = root.join("outputs");
    let state = root.join("state");
    let logs = root.join("logs");
    for d in [&out, &state, &logs] {
        fs::create_dir_all(d).unwrap();
        set_private(d, true);
    }
    json!({
        "schemaVersion": 1,
        "outputDir": out.to_string_lossy(),
        "stateDir": state.to_string_lossy(),
        "logging": { "directory": logs.to_string_lossy(), "level": "INFO" },
        "files": { "allowedInputRoots": [] },
        "defaultConnection": "openrouter",
        "connections": {
            "openrouter": {
                "adapter": "openrouter-images",
                "provider": "openrouter",
                "enabled": true,
                "baseUrl": "https://openrouter.ai/api/v1",
                "defaultModel": "openai/gpt-image-2.6-sunburst",
                "configuredModels": [{ "id": "openai/gpt-image-2.6-sunburst", "name": "GPT Image" }],
                "auth": { "type": "bearer", "secretEnv": "OPENROUTER_KEY" }
            }
        }
    })
}

#[test]
fn cost_estimation_actual_resolution_and_provider_inference() {
    let model = Model {
        provider: "openrouter".into(),
        id: "test-img".into(),
        name: "Test".into(),
        modes: vec!["text-to-image".into()],
        engine: "openrouter-images".into(),
        limits: json!({ "unit_usd": 0.05 }),
        note: None,
    };
    let est = estimate_cost(Some(&model), "test-img", &json!({ "n": 2 }));
    assert_eq!(est.estimated_usd, Some(0.10));
    assert_eq!(est.source, "catalog_unit_usd");

    // A familiar model name is not an exact provider quote.
    let fb = estimate_cost(
        None,
        "openai/gpt-image-1",
        &json!({ "quality": "high", "size": "2048x2048", "n": 1 }),
    );
    assert_eq!(fb.estimated_usd, None);
    assert_eq!(fb.source, "unknown");

    // Direct provider-reported USD (OpenRouter usage.cost)
    let direct = resolve_actual_cost(
        Some(&json!({ "cost": 0.0123, "prompt_tokens": 120, "completion_tokens": 250 })),
        None,
        "openai/gpt-image-1",
        &json!({}),
        1,
    );
    assert_eq!(direct.cost_usd, Some(0.0123));
    assert_eq!(direct.source, "provider_reported");
    assert_eq!(direct.input_tokens, Some(120));
    assert_eq!(direct.output_tokens, Some(250));

    // Exact route token pricing details (synthetic fixture, not a live rate card).
    let token_model = Model {
        provider: "openai".into(),
        id: "gpt-image-1".into(),
        name: "Fixture".into(),
        modes: vec!["text-to-image".into()],
        engine: "openai-image".into(),
        limits: json!({"token_rates_usd":{"input_text":5.0,"input_image":10.0,"output_image":40.0}}),
        note: None,
    };
    let tok_detail = resolve_actual_cost(
        Some(&json!({
            "input_tokens_details": { "text_tokens": 1000, "image_tokens": 500 },
            "output_tokens_details": { "image_tokens": 2000 }
        })),
        Some(&token_model),
        "gpt-image-1",
        &json!({}),
        1,
    );
    assert_eq!(tok_detail.source, "token_pricing");
    assert_eq!(tok_detail.cost_usd, Some(0.09));

    // Simple input/output tokens (Gemini style)
    let simple_tok = resolve_actual_cost(
        Some(&json!({ "promptTokenCount": 1000, "candidatesTokenCount": 1000 })),
        None,
        "gemini-2.5-flash-image",
        &json!({}),
        1,
    );
    assert_eq!(simple_tok.source, "unknown");
    assert_eq!(simple_tok.cost_usd, None);

    // Serving-provider inference (never guesses from model developer prefix; unknown -> "generic")
    assert_eq!(infer_provider("", "fal-queue", "fal-ai/flux/dev"), "fal");
    assert_eq!(
        infer_provider("", "openai-images", "cx/gpt-6.2-sol"),
        "openai"
    );
    assert_eq!(
        infer_provider("", "openai-images", "deepinfra/ByteDance/Seedream-4.5"),
        "openai"
    );
    assert_eq!(
        infer_provider("", "openai-images", "antigravity/gemini-3.1-flash-image"),
        "openai"
    );
    assert_eq!(
        infer_provider("venice", "openai-images", "anything"),
        "venice"
    );
    let _ = lookup_catalog_model("fal-ai/flux/dev");
}

#[test]
fn wire_model_is_authoritative_for_receipt_estimates_without_rewriting_history() {
    let dir = TempDir::new("wire-model-pricing");
    let mut store = Store::open(&dir.path.join("state")).unwrap();
    let today = numera_gen_mcp::time_utc::rfc3339_millis();
    for (id, wire, stored, expected) in [
        ("override", Some("recraftv4"), None, Some(0.06)),
        ("unknown-override", Some("opaque/edit"), None, None),
        ("legacy", None, None, Some(0.04)),
        ("reported", Some("recraftv4"), Some(0.02), Some(0.02)),
    ] {
        let mut value = cjson!({
            "request_id": id, "connection": "test", "provider": "recraft",
            "adapter": "openai-images", "requested_model": "recraftv3",
            "status": "completed", "outputs": [{"output_id": id}],
            "created_at": today, "updated_at": today
        });
        if let Some(wire) = wire {
            value["wire_model"] = cjson!(wire);
        }
        if let Some(stored) = stored {
            value["cost_usd"] = cjson!(stored);
            value["cost_source"] = cjson!("provider_reported");
        }
        store.prepare(Receipt::new(value), id, "account").unwrap();
        let (model, _, cost, _) = store.receipt_meta_for_request(id).unwrap();
        assert_eq!(model, "recraftv3");
        assert_eq!(cost, expected, "{id}");
        store
            .add_output(&cjson!({"output_id":id,"request_id":id}))
            .unwrap();
    }
    let summary = summarize_usage(&store, &cjson!({})).unwrap();
    assert_eq!(summary.total_cost_usd, 0.12);
    assert_eq!(summary.costed_requests, 3);
    let rows = store.list_outputs_enriched(0, 10).unwrap();
    for (id, expected) in [
        ("override", Some(0.06)),
        ("unknown-override", None),
        ("legacy", Some(0.04)),
        ("reported", Some(0.02)),
    ] {
        let row = rows.iter().find(|row| row["output_id"] == id).unwrap();
        assert_eq!(row["model"], "recraftv3");
        assert_eq!(row["cost_usd"].as_f64(), expected, "{id}");
    }
}

#[test]
fn budget_caps_summary_and_save_budget_roundtrip() {
    let dir = TempDir::new("budget");
    let cfg_dir = dir.path.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    set_private(&cfg_dir, true);
    let cfg_val = minimal_config(&dir.path);
    let cfg_path = cfg_dir.join("router.json");
    fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_val).unwrap()).unwrap();
    set_private(&cfg_path, false);

    // Save budget caps and verify validation errors
    assert!(save_budget(&dir.path, Some(-1.0), None, false).is_err());
    assert!(save_budget(&dir.path, Some(2_000_000.0), None, false).is_err());
    let saved = save_budget(&dir.path, Some(1.0), Some(10.0), true).unwrap();
    assert_eq!(saved["saved"], true);

    let loaded = Config::parse(
        &fs::read_to_string(&cfg_path).unwrap(),
        &cfg_path,
        &[],
        &HashMap::new(),
    )
    .unwrap();
    let mut store = Store::open(&dir.path.join("state")).unwrap();

    // Insert a receipt for today with $0.85 spend
    let today = numera_gen_mcp::time_utc::rfc3339_millis();
    let req_id = Uuid::new_v4().to_string();
    let rec = Receipt::new(cjson!({
        "request_id": req_id,
        "connection": "openrouter",
        "adapter": "openrouter-images",
        "requested_model": "openai/gpt-image-2.6-sunburst",
        "status": "completed",
        "cost_usd": 0.85,
        "cost_source": "provider_reported",
        "outputs": [{ "output_id": Uuid::new_v4().to_string() }],
        "errors": [],
        "warnings": [],
        "deviations": [],
        "created_at": today,
        "updated_at": today
    }));
    let mut rec = store
        .prepare_submission(
            rec.clone(),
            "hash-usage-1",
            "id-usage-1",
            numera_gen_mcp::jobs::SubmissionLimits {
                queued: 8,
                global: 4,
                connection: 2,
                bytes: 10_000_000,
                journal: 20_000_000,
            },
        )
        .unwrap()
        .receipt;
    rec.value["status"] = cjson!("completed");
    rec.value["cost_usd"] = cjson!(0.85);
    rec.value["cost_source"] = cjson!("provider_reported");
    rec.value["outputs"] = cjson!([{ "output_id": Uuid::new_v4().to_string() }]);
    store.update(&mut rec).unwrap();

    let summary = summarize_usage(&store, &loaded.value).unwrap();
    assert!(summary.daily_cost_usd >= 0.84);
    assert!(summary.monthly_cost_usd >= 0.84);
    assert_eq!(summary.costed_requests, 1);
    assert_eq!(summary.output_count, 1);
    assert!(summary.budget.warning);
    assert!(!summary.budget.exceeded);

    // Hard enforce blocks when $0.85 + $0.30 > $1.00
    assert!(check_budget(&store, &loaded.value, 0.30).is_err());

    // Soft mode warns instead of blocking
    let mut soft = loaded.value.clone();
    soft["budget"]["enforce"] = cjson!(false);
    let warn = check_budget(&store, &soft, 0.30).unwrap();
    assert!(warn.is_some());

    let exceeded_status = compute_budget_status(&loaded.value["budget"], 1.5, 1.5);
    assert!(exceeded_status.exceeded);

    // Monthly-only cap warning & hard block
    let mut monthly_only = loaded.value.clone();
    monthly_only["budget"]["dailyLimitUsd"] = cjson!(null);
    monthly_only["budget"]["monthlyLimitUsd"] = cjson!(1.0);
    monthly_only["budget"]["enforce"] = cjson!(true);
    assert!(check_budget(&store, &monthly_only, 0.30).is_err());
    monthly_only["budget"]["enforce"] = cjson!(false);
    assert!(check_budget(&store, &monthly_only, 0.30).unwrap().is_some());

    // No-limit budget returns Ok(None)
    let mut no_lim = loaded.value.clone();
    no_lim["budget"] = cjson!({ "enforce": false });
    assert!(check_budget(&store, &no_lim, 99.0).unwrap().is_none());

    // Invalid budget values rejected
    assert!(save_budget(&dir.path, Some(0.0), None, false).is_err());
    assert!(save_budget(&dir.path, None, Some(-5.0), false).is_err());
}

#[tokio::test]
async fn comprehensive_pricing_balance_and_cli_usage_branches() {
    use numera_gen_mcp::{
        cli::usage as cli_usage, config::Environment, router::usage::fetch_provider_balances,
        runtime_paths::RuntimePaths,
    };

    // Every model family must remain unknown without a provider-scoped rate.
    for (model, params, _former_estimate_source) in [
        (
            "openai/gpt-image-1",
            json!({"quality":"low","size":"1024x1024"}),
            "openai_image_tier",
        ),
        (
            "openai/gpt-image-1",
            json!({"quality":"high","size":"1024x1024"}),
            "openai_image_tier",
        ),
        (
            "openai/gpt-image-1",
            json!({"quality":"high","size":"2048x2048"}),
            "openai_image_tier",
        ),
        (
            "openai/gpt-image-1",
            json!({"quality":"medium","size":"1024x1024"}),
            "openai_image_tier",
        ),
        (
            "openai/gpt-image-1",
            json!({"quality":"medium","size":"4k"}),
            "openai_image_tier",
        ),
        ("cx/gpt-6.2-sol", json!({"size":"8k"}), "openai_image_tier"),
        (
            "dall-e-3",
            json!({"quality":"hd","size":"1792x1024"}),
            "openai_dalle3_tier",
        ),
        (
            "dall-e-3",
            json!({"quality":"hd","size":"1024x1024"}),
            "openai_dalle3_tier",
        ),
        (
            "dall-e-3",
            json!({"quality":"standard","size":"1792x1024"}),
            "openai_dalle3_tier",
        ),
        (
            "dall-e-3",
            json!({"quality":"standard","size":"1024x1024"}),
            "openai_dalle3_tier",
        ),
        (
            "fal-ai/kling-video/v2.5",
            json!({"duration":6}),
            "video_per_second_est",
        ),
        (
            "fal-ai/mmaudio-v2",
            json!({"duration_seconds":10}),
            "audio_estimate",
        ),
        ("meshy-5", json!({}), "3d_estimate"),
        (
            "deepinfra/ByteDance/Seedream-4.5",
            json!({"size":"2k"}),
            "seedream_estimate",
        ),
        (
            "antigravity/gemini-3.1-flash-image",
            json!({}),
            "gemini_image_estimate",
        ),
        ("bfl/flux-2-pro", json!({}), "flux_pro_estimate"),
        ("fal-ai/flux/dev", json!({}), "flux_dev_estimate"),
        ("fal-ai/flux/schnell", json!({}), "flux_schnell_estimate"),
        ("ideogram-v3", json!({}), "ideogram_estimate"),
        ("completely-unknown-xyz-999", json!({}), "unknown"),
    ] {
        let est = estimate_cost(None, model, &params);
        assert_eq!(est.source, "unknown", "model={model}");
        assert_eq!(est.estimated_usd, None, "model={model}");
    }

    // Direct usage.total_cost + token details + unknown
    assert_eq!(
        resolve_actual_cost(Some(&json!({"total_cost": 0.25})), None, "x", &json!({}), 1).source,
        "provider_reported"
    );
    assert_eq!(
        resolve_actual_cost(
            Some(&json!({"input_tokens": 100, "output_tokens": 200})),
            None,
            "gemini-pro",
            &json!({}),
            1
        )
        .source,
        "unknown"
    );
    assert_eq!(
        resolve_actual_cost(None, None, "completely-unknown-xyz-999", &json!({}), 1).source,
        "unknown"
    );
    assert_eq!(
        resolve_actual_cost(None, None, "fal-ai/flux/dev", &json!({}), 2).source,
        "unknown"
    );

    // Serving-provider inference: explicit provider/adapter wins over model prefix; unknown -> "generic"
    for (p, a, m, expect) in [
        ("bfl", "openai-images", "bfl/flux-2", "bfl"),
        ("xai", "openai-images", "xai/grok", "xai"),
        ("meta", "openai-images", "meta/muse", "meta"),
        ("venice", "openai-images", "venice/img", "venice"),
        (
            "openrouter",
            "openai-images",
            "openrouter/img",
            "openrouter",
        ),
        ("kling", "openai-images", "kling/v2", "kling"),
        ("elevenlabs", "openai-images", "elevenlabs/v1", "elevenlabs"),
        ("meshy", "openai-images", "meshy/v1", "meshy"),
        ("tripo", "openai-images", "tripo/v1", "tripo"),
        ("stability", "openai-images", "stability/sd", "stability"),
        ("ideogram", "openai-images", "ideogram/v3", "ideogram"),
        ("runway", "openai-images", "runway/gen4", "runway"),
        ("midjourney", "openai-images", "midjourney/v7", "midjourney"),
        ("", "openai-images", "bfl/flux-2", "openai"),
        ("", "gemini", "plain", "google"),
        ("", "openrouter-images", "plain", "openrouter"),
        ("", "comfyui", "plain", "comfyui"),
        ("", "openai-images", "plain", "openai"),
        ("", "other", "plain", "generic"),
    ] {
        assert_eq!(infer_provider(p, a, m), expect, "{p}|{a}|{m}");
    }

    // CLI usage subcommand branches + fetch_provider_balances non-canonical/unsupported
    let dir = TempDir::new("cli-usage");
    let cfg_dir = dir.path.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    set_private(&cfg_dir, true);
    let mut cfg_val = minimal_config(&dir.path);
    cfg_val["connections"]["openrouter"]["baseUrl"] = json!("https://custom-proxy.invalid/api/v1");
    let cfg_path = cfg_dir.join("router.json");
    fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_val).unwrap()).unwrap();
    set_private(&cfg_path, false);

    let rt = RuntimePaths::new(&dir.path).unwrap();
    let cfg_str = cfg_path.to_string_lossy().into_owned();
    let env_map = HashMap::from([("OPENROUTER_KEY".to_owned(), "fake-test-key".to_owned())]);
    let loaded = Config::parse(
        &fs::read_to_string(&cfg_path).unwrap(),
        &cfg_path,
        &[],
        &env_map,
    )
    .unwrap();
    let balances = fetch_provider_balances(&loaded, &Environment::from(env_map.clone()), &rt).await;
    assert_eq!(balances.len(), 1);
    assert!(balances[0].detail.contains("non-canonical"));

    let out = cli_usage::run(
        &["--config".into(), cfg_str.clone(), "--balance".into()],
        &dir.path,
        &env_map,
        &rt,
    )
    .await
    .unwrap();
    assert!(out.contains("daily_cost_usd") && out.contains("balances"));
    let set = cli_usage::run(
        &[
            "--config".into(),
            cfg_str.clone(),
            "--set-daily".into(),
            "5".into(),
            "--set-monthly".into(),
            "50".into(),
            "--enforce".into(),
            "true".into(),
        ],
        &dir.path,
        &env_map,
        &rt,
    )
    .await
    .unwrap();
    assert!(set.contains("true"));
    let clear = cli_usage::run(
        &[
            "--config".into(),
            cfg_str.clone(),
            "--set-daily".into(),
            "none".into(),
            "--enforce".into(),
            "false".into(),
        ],
        &dir.path,
        &env_map,
        &rt,
    )
    .await
    .unwrap();
    assert!(clear.contains("false"));
    assert!(
        cli_usage::run(&["--bad-flag".into()], &dir.path, &env_map, &rt)
            .await
            .is_err()
    );
    assert!(
        cli_usage::run(
            &["--set-daily".into(), "abc".into()],
            &dir.path,
            &env_map,
            &rt
        )
        .await
        .is_err()
    );
    assert!(
        cli_usage::run(
            &["--enforce".into(), "maybe".into()],
            &dir.path,
            &env_map,
            &rt
        )
        .await
        .is_err()
    );

    // MCP application wiring: plan_generation cost fields, health_check include_usage, configure_connection set_budget
    let app = numera_gen_mcp::mcp::application::Application::new(
        loaded,
        None,
        std::sync::Arc::new(numera_gen_mcp::logging::Logger::new(
            &dir.path.join("logs"),
            "ERROR",
        )),
        rt.clone(),
        env_map,
        tokio_util::sync::CancellationToken::new(),
    )
    .unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let planned = app
        .call(
            "plan_generation",
            cjson!({"connection":"openrouter","model":"openai/gpt-image-2.6-sunburst","prompt":"A sunset"}),
            &cancel,
        )
        .await
        .unwrap();
    assert!(planned.get("estimated_cost_usd").is_some());
    assert!(planned.get("budget_status").is_some());
    let health = app
        .call(
            "health_check",
            cjson!({"probe":false,"include_usage":true,"include_balance":false}),
            &cancel,
        )
        .await
        .unwrap();
    assert!(health.get("usage_summary").is_some());
    let budget_res = app
        .call(
            "configure_connection",
            cjson!({"change":{"action":"set_budget","connection":"openrouter","daily_limit_usd":12.5,"monthly_limit_usd":120.0,"enforce":true}}),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(budget_res["saved"], true);
}

#[path = "usage_costs/studio_cov.rs"]
mod studio_cov;

#[path = "usage_costs/pricing_cov.rs"]
mod pricing_cov;

#[path = "usage_costs/v23_cov.rs"]
mod v23_cov;
