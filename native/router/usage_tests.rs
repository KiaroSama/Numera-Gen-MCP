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
fn native_count_and_aliases_are_not_underestimated() {
    let m = lookup_catalog_model_for("venice", "venice-sd35").unwrap();
    let raw = crate::services::request::parse(crate::compat::value::json!({
        "prompt": "Synthetic budget test",
        "count": 4
    }))
    .unwrap();
    let params = crate::router::typed(&raw).unwrap();
    let estimate = estimate_cost(Some(m), &m.id, &params);
    assert_eq!(estimate.estimated_usd, Some(0.04));
    let dir = std::env::temp_dir().join(format!("numera-quantity-budget-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir.join("jobs.db")).unwrap();
    let budget = crate::compat::value::json!({
        "budget": {"dailyLimitUsd": 0.03, "enforce": true}
    });
    assert_eq!(
        check_budget_opt(&store, &budget, estimate.estimated_usd)
            .unwrap_err()
            .code,
        "budget_exceeded"
    );
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
    for field in OUTPUT_COUNT_FIELDS {
        let mut params = json!({});
        params[*field] = json!(4);
        assert_eq!(
            estimate_cost(Some(m), &m.id, &params).estimated_usd,
            Some(0.04),
            "{field}"
        );
    }
    assert_eq!(
        estimate_cost(Some(m), &m.id, &json!({"n": 4, "variants": 4})).estimated_usd,
        Some(0.04)
    );
}

#[test]
fn invalid_or_overflowing_quantities_are_unknown_and_actual_outputs_are_independent() {
    let mut m = Model {
        provider: "fixture".into(),
        id: "test".into(),
        name: "Fixture".into(),
        modes: vec!["text-to-image".into()],
        engine: "fixture".into(),
        limits: json!({"unit_usd": 0.01}),
        note: None,
    };
    let invalid = [
        json!({"count": 0}),
        json!({"count": -1}),
        json!({"count": 1.5}),
        json!({"count": "4"}),
        json!({"count": null}),
        json!({"n": 1, "variants": 4}),
        json!({"variants": 1, "batchSize": 4}),
    ];
    for params in invalid {
        assert_eq!(
            estimate_cost(Some(&m), &m.id, &params).estimated_usd,
            None,
            "{params}"
        );
    }
    let actual = resolve_actual_cost(None, Some(&m), &m.id, &json!({"count": 4, "n": 4}), 2);
    assert_eq!(actual.cost_usd, Some(0.02));
    assert_eq!(actual.source, "unit_estimate");
    m.limits["unit_usd"] = json!(f64::MAX);
    assert_eq!(
        estimate_cost(Some(&m), &m.id, &json!({"count": 2})).estimated_usd,
        None
    );
    assert_eq!(
        estimate_cost(Some(&m), &m.id, &json!({"count": 1})).estimated_usd,
        Some(f64::MAX)
    );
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
