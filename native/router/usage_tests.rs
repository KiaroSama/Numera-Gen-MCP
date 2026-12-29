//! Branch coverage unit tests for `router::usage`.
use super::*;

#[test]
fn helpers_cover_every_clause() {
    assert_eq!(round6(f64::NAN), 0.0);
    assert_eq!(round6(f64::INFINITY), 0.0);
    assert_eq!(round6(-0.5), 0.0);
    assert_eq!(round6(0.1234567), 0.123457);

    assert_eq!(token_rates("gpt-image-1"), (5.0, 10.0, 40.0));
    assert_eq!(token_rates("gemini-2.5-flash"), (0.30, 0.30, 30.0));
    assert_eq!(token_rates("gemini-2.5-pro"), (1.25, 1.25, 30.0));
    assert_eq!(token_rates("other-model"), (5.0, 10.0, 40.0));

    let res_1536 = json!({ "resolution": "1536x1024" });
    for (model, params, expected) in [
        ("my-sol", json!({}), Some("openai_image_tier")),
        ("my-flare", res_1536, Some("openai_image_tier")),
        ("veo-3", json!({}), Some("video_per_second_est")),
        ("runway-turbo", json!({}), Some("video_per_second_est")),
        ("gen-4-alpha", json!({}), Some("video_per_second_est")),
        ("music-gen", json!({}), Some("audio_estimate")),
        ("eleven-sfx", json!({}), Some("audio_estimate")),
        ("tripo-v2", json!({}), Some("3d_estimate")),
        ("model-3d", json!({}), Some("3d_estimate")),
        ("nano-banana-pro", json!({}), Some("gemini_image_estimate")),
        ("gemini-pro", json!({}), None),
        ("flux/pro", json!({}), Some("flux_pro_estimate")),
        ("flux-pro", json!({}), Some("flux_pro_estimate")),
        ("flux-dev", json!({}), Some("flux_dev_estimate")),
        ("my-schnell", json!({}), Some("flux_schnell_estimate")),
    ] {
        assert_eq!(
            fallback_unit_usd(model, &params).map(|(_, s)| s),
            expected,
            "model={model}"
        );
    }

    assert_eq!(
        infer_provider("", "", "black-forest-labs/flux-2-pro"),
        "generic"
    );
    assert_eq!(
        infer_provider("replicate", "generator", "black-forest-labs/flux-2-pro"),
        "replicate"
    );
    assert_eq!(infer_provider("", "fal-queue", "fal-ai/flux"), "fal");
}

#[test]
fn estimate_cost_scales_with_output_count_and_provider_lookup() {
    let m = lookup_catalog_model_for("google", "imagen-4.0-fast-generate-001")
        .or_else(|| lookup_catalog_model_for("openai", "gpt-image-1"));
    let base = estimate_cost(m, "gpt-image-1", &json!({}));
    let multi = estimate_cost(m, "gpt-image-1", &json!({"n": 3}));
    let variants = estimate_cost(m, "gpt-image-1", &json!({"variants": 2}));
    if let (Some(b), Some(x3), Some(x2)) = (
        base.estimated_usd,
        multi.estimated_usd,
        variants.estimated_usd,
    ) {
        assert!((x3 - b * 3.0).abs() < 1e-6, "base={b}, x3={x3}");
        assert!((x2 - b * 2.0).abs() < 1e-6, "base={b}, x2={x2}");
    }
    assert!(lookup_catalog_model_for("nonexistent-provider", "gpt-image-1").is_none());
}

#[test]
fn estimate_cost_unclamped_and_unknown_budget_enforcement() {
    let m = lookup_catalog_model_for("openai", "gpt-image-1");
    let one = estimate_cost(m, "gpt-image-1", &json!({"n": 1}));
    let twenty = estimate_cost(m, "gpt-image-1", &json!({"n": 20}));
    if let (Some(b), Some(x20)) = (one.estimated_usd, twenty.estimated_usd) {
        assert!((x20 - b * 20.0).abs() < 1e-6, "base={b}, x20={x20}");
    }
    let dir = std::env::temp_dir().join(format!("numera-budget-test-{}", uuid::Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&dir);
    let store = Store::open(&dir.join("jobs.db")).unwrap();
    let enforced = crate::compat::value::Value::from_serde(&json!({
        "budget": { "dailyLimitUsd": 5.0, "enforce": true }
    }))
    .unwrap();
    let err = check_budget_opt(&store, &enforced, None).unwrap_err();
    assert_eq!(err.code, "budget_exceeded");
    let warn_only = crate::compat::value::Value::from_serde(&json!({
        "budget": { "dailyLimitUsd": 5.0, "enforce": false }
    }))
    .unwrap();
    assert!(
        check_budget_opt(&store, &warn_only, None)
            .unwrap()
            .is_some()
    );
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}
