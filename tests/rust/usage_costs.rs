//! Integration tests for v2.2.0 usage/cost tracking, budget caps, ANSI TTY logs, and path healing.
use numera_gen_mcp::{
    compat::value::json as cjson,
    config::Config,
    files::output,
    jobs::{Receipt, Store},
    logging::format_tty_line,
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

fn minimal_config(root: &std::path::Path) -> serde_json::Value {
    let out = root.join("outputs");
    let state = root.join("state");
    let logs = root.join("logs");
    for d in [&out, &state, &logs] {
        fs::create_dir_all(d).unwrap();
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

    // Fallback table for known model families
    let fb = estimate_cost(
        None,
        "openai/gpt-image-1",
        &json!({ "quality": "high", "size": "2048x2048", "n": 1 }),
    );
    assert!(fb.estimated_usd.is_some());
    assert_eq!(fb.source, "openai_image_tier");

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

    // OpenAI token pricing details
    let tok_detail = resolve_actual_cost(
        Some(&json!({
            "input_tokens_details": { "text_tokens": 1000, "image_tokens": 500 },
            "output_tokens_details": { "image_tokens": 2000 }
        })),
        None,
        "gpt-image-1",
        &json!({}),
        1,
    );
    assert_eq!(tok_detail.source, "token_pricing");
    assert!(tok_detail.cost_usd.unwrap() > 0.08);

    // Simple input/output tokens (Gemini style)
    let simple_tok = resolve_actual_cost(
        Some(&json!({ "promptTokenCount": 1000, "candidatesTokenCount": 1000 })),
        None,
        "gemini-2.5-flash-image",
        &json!({}),
        1,
    );
    assert_eq!(simple_tok.source, "token_pricing");
    assert!(simple_tok.cost_usd.unwrap() > 0.0);

    // Provider fallback inference
    assert_eq!(infer_provider("", "fal-queue", "fal-ai/flux/dev"), "fal");
    assert_eq!(
        infer_provider("", "openai-images", "cx/gpt-6.2-sol"),
        "openai"
    );
    assert_eq!(
        infer_provider("", "openai-images", "deepinfra/ByteDance/Seedream-4.5"),
        "deepinfra"
    );
    assert_eq!(
        infer_provider("", "openai-images", "antigravity/gemini-3.1-flash-image"),
        "google"
    );
    assert_eq!(
        infer_provider("venice", "openai-images", "anything"),
        "venice"
    );
    let _ = lookup_catalog_model("fal-ai/flux/dev");
}

#[test]
fn budget_caps_summary_and_save_budget_roundtrip() {
    let dir = TempDir::new("budget");
    let cfg_dir = dir.path.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    let cfg_val = minimal_config(&dir.path);
    let cfg_path = cfg_dir.join("router.json");
    fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_val).unwrap()).unwrap();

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
}

#[test]
fn tty_log_formatter_emits_ansi_levels_and_fields() {
    for (level, msg) in [
        ("INFO", "Studio ready"),
        ("WARNING", "Request rejected"),
        ("ERROR", "Fatal error"),
        ("DEBUG", "Trace detail"),
    ] {
        let line = format_tty_line(&cjson!({
            "timestamp": "2026-12-23T17:00:00.123Z",
            "level": level,
            "component": "studio",
            "message": msg,
            "code": "sample_code"
        }));
        assert!(line.contains("\x1b["), "expected ANSI escape in {line}");
        assert!(line.contains("[studio]"));
        assert!(line.contains(msg));
        assert!(line.contains("code=sample_code"));
    }
}

#[test]
fn relocated_output_recovery_stays_strictly_inside_output_root() {
    let dir = TempDir::new("reloc");
    let out = dir.path.join("outputs");
    let state = dir.path.join("state");
    fs::create_dir_all(out.join("2026-12-23")).unwrap();
    fs::create_dir_all(&state).unwrap();
    use base64::{Engine, engine::general_purpose::STANDARD};
    let img_bytes = STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .unwrap();
    let actual_file = out.join("2026-12-23/sample.png");
    fs::write(&actual_file, &img_bytes).unwrap();
    let sha = numera_gen_mcp::compat::hash::sha256(&img_bytes);
    let legacy_path =
        "C:\\old-install\\bin\\releases\\numera-gen-mcp-1.0.0\\outputs\\2026-12-23\\sample.png";
    let cfg = cjson!({ "outputDir": out.to_string_lossy().into_owned() });
    let rec = cjson!({
        "output_id": Uuid::new_v4().to_string(),
        "path": legacy_path,
        "sha256": sha,
        "bytes": img_bytes.len(),
        "mime_type": "image/png"
    });
    let recovered = output::owned_from_record(&cfg, rec);
    assert!(recovered.is_ok(), "relocated output should recover safely");

    // Traversal must be rejected!
    let bad = cjson!({
        "output_id": Uuid::new_v4().to_string(),
        "path": "C:\\old\\outputs\\..\\secret.png",
        "sha256": sha,
        "bytes": img_bytes.len(),
        "mime_type": "image/png"
    });
    assert!(output::owned_from_record(&cfg, bad).is_err());
}
