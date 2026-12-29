use super::{TempDir, minimal_config, set_private};
use numera_gen_mcp::{
    cli::usage as cli_usage,
    compat::value::json as cjson,
    config::{Config, Environment},
    files::output,
    jobs::{Receipt, Store, SubmissionLimits},
    logging::format_tty_line,
    router::{
        catalog::Model,
        usage::{
            check_budget, estimate_cost, fetch_provider_balances, infer_provider,
            lookup_catalog_model, resolve_actual_cost, save_budget, summarize_usage,
        },
    },
    runtime_paths::RuntimePaths,
};
use serde_json::json;
use std::{collections::HashMap, fs};
use uuid::Uuid;

#[test]
fn usage_inference_estimation_tokens_and_summary_edge_branches() {
    for (p, a, m, expect) in [
        ("", "openai-images", "openai/gpt-image-1", "openai"),
        ("", "openai-images", "google/imagen-4", "openai"),
        ("", "openai-images", "black-forest-labs/flux", "openai"),
        ("xai", "openai-images", "grok/2", "xai"),
        ("replicate", "openai-images", "replicate/sdxl", "replicate"),
        (
            "huggingface",
            "openai-images",
            "huggingface/sd",
            "huggingface",
        ),
        ("", "gemini", "unknown/m", "google"),
        ("", "gemini-interactions", "unknown/m", "google"),
        ("", "openrouter-images", "unknown/m", "openrouter"),
        ("", "comfyui", "unknown/m", "comfyui"),
        ("", "other", "unknown/m", "generic"),
        ("", "gemini-interactions", "plain", "google"),
        ("", "fal-queue", "fal-ai/flux/dev", "fal"),
    ] {
        assert_eq!(infer_provider(p, a, m), expect, "{p}|{a}|{m}");
    }

    let neg_model = Model {
        provider: "x".into(),
        id: "m".into(),
        name: "M".into(),
        modes: vec![],
        engine: "x".into(),
        limits: json!({ "unit_usd": -1.0 }),
        note: None,
    };
    assert_eq!(
        estimate_cost(
            Some(&neg_model),
            "fal-ai/flux/dev",
            &json!({ "num_images": 3 })
        )
        .source,
        "unknown"
    );
    assert_eq!(
        estimate_cost(None, "fal-ai/flux/schnell", &json!({ "num_outputs": 2 })).estimated_usd,
        None
    );

    assert_eq!(
        resolve_actual_cost(
            Some(&json!({ "cost": -0.5 })),
            None,
            "completely-unknown-xyz-999",
            &json!({}),
            1,
        )
        .source,
        "unknown"
    );
    assert_eq!(
        resolve_actual_cost(
            Some(&json!({ "input_tokens_details": { "image_tokens": 500 } })),
            None,
            "gpt-image-1",
            &json!({}),
            1,
        )
        .source,
        "unknown"
    );
    assert_eq!(
        resolve_actual_cost(
            Some(&json!({ "output_tokens_details": { "image_tokens": 500 } })),
            None,
            "gpt-image-1",
            &json!({}),
            1,
        )
        .source,
        "unknown"
    );
    assert_eq!(
        resolve_actual_cost(
            Some(&json!({ "input_tokens": 0, "output_tokens": 0 })),
            None,
            "fal-ai/flux/dev",
            &json!({}),
            1,
        )
        .source,
        "unknown"
    );
    assert_eq!(
        resolve_actual_cost(
            Some(&json!({ "input_tokens": 100, "output_tokens": 200 })),
            None,
            "other-model",
            &json!({}),
            1,
        )
        .source,
        "unknown"
    );

    assert!(lookup_catalog_model("completely-unknown-xyz-999").is_none());
    if let Some(m) = lookup_catalog_model("fal-ai/flux/dev") {
        assert!(lookup_catalog_model(&m.id).is_some());
    }

    // Empty store summary + populated 26-receipt summary exercising sorting & recent cap
    let dir = TempDir::new("summary-edge");
    let cfg_dir = dir.path.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    set_private(&cfg_dir, true);
    let mut cfg_val = minimal_config(&dir.path);
    cfg_val["budget"] =
        json!({ "dailyLimitUsd": 500.0, "monthlyLimitUsd": 500.0, "enforce": true });
    let cfg_path = cfg_dir.join("router.json");
    assert!(save_budget(&dir.path, Some(1.0), None, false).is_err());
    fs::write(&cfg_path, "{broken-json").unwrap();
    set_private(&cfg_path, false);
    assert!(save_budget(&dir.path, Some(1.0), None, false).is_err());

    fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_val).unwrap()).unwrap();
    set_private(&cfg_path, false);
    let loaded = Config::parse(
        &fs::read_to_string(&cfg_path).unwrap(),
        &cfg_path,
        &[],
        &HashMap::new(),
    )
    .unwrap();
    let mut store = Store::open(&dir.path.join("state")).unwrap();
    let empty_summary = summarize_usage(&store, &loaded.value).unwrap();
    assert_eq!(empty_summary.request_count, 0);
    assert!(empty_summary.avg_cost_per_output_usd.is_none());
    assert!(check_budget(&store, &loaded.value, 1.0).unwrap().is_none());

    let limits = SubmissionLimits {
        queued: 64,
        global: 8,
        connection: 4,
        bytes: 10_000_000,
        journal: 20_000_000,
    };
    let old_ts = "2020-01-01T00:00:00.000Z";
    // Receipt with no outputs and no usage -> (None, "none")
    let mut r_none = store
        .prepare_submission(
            Receipt::new(cjson!({
                "request_id": Uuid::new_v4().to_string(),
                "connection": "openrouter",
                "adapter": "openrouter-images",
                "model": "openai/gpt-image-1",
                "status": "failed",
                "outputs": [],
                "errors": [],
                "warnings": [],
                "deviations": [],
                "created_at": old_ts
            })),
            "h-sum-none",
            "id-sum-none",
            limits,
        )
        .unwrap()
        .receipt;
    r_none.value["status"] = cjson!("failed");
    store.update(&mut r_none).unwrap();

    // Receipt with output and no cost_usd -> dynamically resolved via resolve_actual_cost
    let mut r_dyn = store
        .prepare_submission(
            Receipt::new(cjson!({
                "request_id": Uuid::new_v4().to_string(),
                "connection": "unknown-conn",
                "adapter": "fal-queue",
                "requested_model": "fal-ai/flux/dev",
                "status": "completed",
                "outputs": [],
                "errors": [],
                "warnings": [],
                "deviations": [],
                "created_at": old_ts,
                "updated_at": old_ts
            })),
            "h-sum-dyn",
            "id-sum-dyn",
            limits,
        )
        .unwrap()
        .receipt;
    r_dyn.value["status"] = cjson!("completed");
    r_dyn.value["outputs"] = cjson!([{ "output_id": Uuid::new_v4().to_string() }]);
    store.update(&mut r_dyn).unwrap();

    // 26 costed receipts across 2 providers/models to hit recent.len() >= 25 and sorting
    for i in 0..26u32 {
        let model = if i % 2 == 0 {
            "openai/gpt-image-1"
        } else {
            "bfl/flux-2-pro"
        };
        let mut r = store
            .prepare_submission(
                Receipt::new(cjson!({
                    "request_id": Uuid::new_v4().to_string(),
                    "connection": "openrouter",
                    "provider": if i % 2 == 0 { "openrouter" } else { "bfl" },
                    "adapter": "openrouter-images",
                    "requested_model": model,
                    "status": "completed",
                    "outputs": [],
                    "errors": [],
                    "warnings": [],
                    "deviations": [],
                    "created_at": old_ts,
                    "updated_at": old_ts
                })),
                &format!("h-sum-b-{i}"),
                &format!("id-sum-b-{i}"),
                limits,
            )
            .unwrap()
            .receipt;
        r.value["status"] = cjson!("completed");
        r.value["cost_usd"] = cjson!(0.05);
        r.value["outputs"] = cjson!([{ "output_id": Uuid::new_v4().to_string() }]);
        store.update(&mut r).unwrap();
    }

    let full = summarize_usage(&store, &loaded.value).unwrap();
    assert_eq!(full.recent.len(), 25);
    assert!(full.by_provider.len() >= 2);
    assert!(full.by_model.len() >= 2);
    assert!(save_budget(&dir.path, None, None, false).is_ok());
}

#[tokio::test]
async fn balance_cli_tty_and_output_path_edge_branches() {
    let dir = TempDir::new("cli-edge");
    let cfg_dir = dir.path.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    set_private(&cfg_dir, true);
    let mut cfg_val = minimal_config(&dir.path);
    cfg_val["connections"]["openai-with-key"] = json!({
        "adapter": "openai-images",
        "provider": "openai",
        "enabled": true,
        "baseUrl": "https://api.openai.com/v1",
        "defaultModel": "gpt-image-1",
        "configuredModels": [{ "id": "gpt-image-1", "name": "GPT Image" }],
        "auth": { "type": "bearer", "secretEnv": "FAKE_OAI_KEY" }
    });
    cfg_val["connections"]["openai-no-key"] = json!({
        "adapter": "openai-images",
        "provider": "openai",
        "enabled": true,
        "baseUrl": "https://api.openai.com/v1",
        "defaultModel": "gpt-image-1",
        "configuredModels": [{ "id": "gpt-image-1", "name": "GPT Image" }],
        "auth": { "type": "bearer", "secretEnv": "MISSING_KEY" }
    });
    let cfg_path = cfg_dir.join("router.json");
    fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_val).unwrap()).unwrap();
    set_private(&cfg_path, false);

    let rt = RuntimePaths::new(&dir.path).unwrap();
    let env_map = HashMap::from([("FAKE_OAI_KEY".to_owned(), "sk-test-fake".to_owned())]);
    let loaded = Config::parse(
        &fs::read_to_string(&cfg_path).unwrap(),
        &cfg_path,
        &[],
        &env_map,
    )
    .unwrap();
    let balances = fetch_provider_balances(&loaded, &Environment::from(env_map.clone()), &rt).await;
    assert_eq!(balances.len(), 3);

    // No-connections config value returns empty vec
    let mut empty_cfg = loaded.clone();
    empty_cfg.value = cjson!({});
    assert!(
        fetch_provider_balances(&empty_cfg, &Environment::from(env_map.clone()), &rt)
            .await
            .is_empty()
    );

    let eq_cfg = format!("--config={}", cfg_path.to_string_lossy());
    for args in [
        vec![eq_cfg.clone(), "--set-daily".into(), "off".into()],
        vec![eq_cfg.clone(), "--set-daily".into(), "clear".into()],
        vec![eq_cfg.clone(), "--enforce".into(), "1".into()],
        vec![eq_cfg.clone(), "--enforce".into(), "yes".into()],
        vec![eq_cfg.clone(), "--enforce".into(), "on".into()],
        vec![eq_cfg.clone(), "--enforce".into(), "0".into()],
        vec![eq_cfg.clone(), "--enforce".into(), "no".into()],
        vec![eq_cfg.clone(), "--enforce".into(), "off".into()],
    ] {
        assert!(
            cli_usage::run(&args, &dir.path, &env_map, &rt)
                .await
                .is_ok()
        );
    }
    for bad in [
        vec![eq_cfg.clone(), "--set-daily".into(), "0".into()],
        vec![eq_cfg.clone(), "--set-daily".into()],
        vec![eq_cfg.clone(), "--set-monthly".into()],
        vec![eq_cfg.clone(), "--enforce".into()],
    ] {
        assert!(
            cli_usage::run(&bad, &dir.path, &env_map, &rt)
                .await
                .is_err()
        );
    }

    // format_tty_line edge branches
    let no_ts = format_tty_line(&cjson!({}));
    assert!(no_ts.contains("INFO"));
    let plain_ts = format_tty_line(&cjson!({
        "timestamp": "2026-12-23",
        "level": "INFO",
        "component": "c",
        "message": "m",
        "count": 5,
        "ok": true,
        "": "skip"
    }));
    assert!(plain_ts.contains("2026-12-23") && plain_ts.contains("count=5"));
    assert!(!format_tty_line(&cjson!(42)).is_empty());

    // resolve_owned_path forward-slash healing & rejection branches
    let out = dir.path.join("outputs");
    fs::create_dir_all(out.join("2026-12-23")).unwrap();
    use base64::{Engine, engine::general_purpose::STANDARD};
    let img_bytes = STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .unwrap();
    let sample = out.join("2026-12-23/sample.png");
    fs::write(&sample, &img_bytes).unwrap();
    let sha = numera_gen_mcp::compat::hash::sha256(&img_bytes);
    let cfg = cjson!({ "outputDir": out.to_string_lossy().into_owned() });
    let mk_rec = |p: &str| {
        cjson!({
            "output_id": Uuid::new_v4().to_string(),
            "path": p,
            "sha256": sha,
            "bytes": img_bytes.len(),
            "mime_type": "image/png"
        })
    };
    assert!(output::owned_from_record(&cfg, mk_rec("/old/outputs/2026-12-23/sample.png")).is_ok());
    for bad_path in [
        "/old/outputs/./sample.png",
        "/old/outputs/a:b/sample.png",
        "/old/outputs//sample.png",
        "/old/outputs/missing.png",
        "/unrelated/missing.png",
    ] {
        assert!(
            output::owned_from_record(&cfg, mk_rec(bad_path)).is_err(),
            "expected error for {bad_path}"
        );
    }
}

#[test]
fn budget_opt_unknown_price_and_warning_edge_branches() {
    use numera_gen_mcp::router::usage::{check_budget_opt, compute_budget_status};
    let dir = super::TempDir::new("budget-opt-cov");
    let state = dir.path.join("state");
    fs::create_dir_all(&state).unwrap();
    let store = numera_gen_mcp::jobs::Store::open(&state).unwrap();

    // No cap -> Ok(None).
    assert!(
        check_budget_opt(&store, &cjson!({}), None)
            .unwrap()
            .is_none()
    );
    // Unknown price with soft vs enforced cap.
    let soft_cfg = cjson!({ "budget": { "dailyLimitUsd": 5.0, "enforce": false } });
    assert!(check_budget_opt(&store, &soft_cfg, None).unwrap().is_some());
    let hard_cfg = cjson!({ "budget": { "dailyLimitUsd": 5.0, "enforce": true } });
    assert_eq!(
        check_budget_opt(&store, &hard_cfg, None).unwrap_err().code,
        "budget_exceeded"
    );
    assert!(check_budget_opt(&store, &hard_cfg, Some(f64::NAN)).is_err());
    assert!(check_budget_opt(&store, &hard_cfg, Some(-1.0)).is_err());
    // Exceeded daily & monthly caps under soft vs enforced.
    assert!(
        check_budget_opt(&store, &soft_cfg, Some(10.0))
            .unwrap()
            .is_some()
    );
    assert!(check_budget_opt(&store, &hard_cfg, Some(10.0)).is_err());
    let monthly_hard = cjson!({ "budget": { "monthlyLimitUsd": 2.0, "enforce": true } });
    assert!(check_budget_opt(&store, &monthly_hard, Some(3.0)).is_err());

    // 80% warning boundary & exceeded remaining clamp.
    let b = compute_budget_status(
        &cjson!({ "dailyLimitUsd": 10.0, "monthlyLimitUsd": 100.0 }),
        8.0,
        10.0,
    );
    assert!(b.warning && !b.exceeded);
    assert_eq!(b.daily_remaining_usd, Some(2.0));
    let b2 = compute_budget_status(&cjson!({ "dailyLimitUsd": 10.0 }), 15.0, 15.0);
    assert!(b2.warning && b2.exceeded);
    assert_eq!(b2.daily_remaining_usd, Some(0.0));
}
