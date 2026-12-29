//! Branch coverage unit tests for `router::usage`.
use super::*;

#[test]
fn helpers_cover_every_clause() {
    assert_eq!(round6(f64::NAN), 0.0);
    assert_eq!(round6(f64::INFINITY), 0.0);
    assert_eq!(round6(-0.5), 0.0);
    assert_eq!(round6(0.1234567), 0.123457);

    let mut m = Model {
        provider: "test".into(),
        id: "exact-model".into(),
        name: "Fixture".into(),
        modes: vec!["text-to-image".into()],
        engine: "test".into(),
        limits: json!({"unit_usd":0.05,"token_rates_usd":{
            "input_text":5.0,"input_image":10.0,"output_image":40.0
        }}),
        note: None,
    };
    assert_eq!(token_rates(Some(&m), &m.id), Some((5.0, 10.0, 40.0)));
    assert_eq!(token_rates(None, &m.id), None);
    assert_eq!(token_rates(Some(&m), "another-model"), None);
    m.limits["token_rates_usd"]["input_text"] = json!(-1.0);
    assert_eq!(token_rates(Some(&m), &m.id), None);
    for name in [
        "my-sol",
        "veo-3",
        "music-gen",
        "tripo-v2",
        "nano-banana-pro",
        "flux/dev",
    ] {
        assert_eq!(estimate_cost(None, name, &json!({})).estimated_usd, None);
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
    let m = Model {
        provider: "fixture".into(),
        id: "gpt-image-1".into(),
        name: "Fixture".into(),
        modes: vec!["text-to-image".into()],
        engine: "fixture".into(),
        limits: json!({"unit_usd":0.05}),
        note: None,
    };
    let base = estimate_cost(Some(&m), "gpt-image-1", &json!({}));
    let multi = estimate_cost(Some(&m), "gpt-image-1", &json!({"n": 3}));
    let variants = estimate_cost(Some(&m), "gpt-image-1", &json!({"variants": 2}));
    assert_eq!(base.estimated_usd, Some(0.05));
    assert_eq!(multi.estimated_usd, Some(0.15));
    assert_eq!(variants.estimated_usd, Some(0.10));
    assert_eq!(
        estimate_cost(Some(&m), "other", &json!({})).estimated_usd,
        None
    );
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
