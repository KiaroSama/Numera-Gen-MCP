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

fn budget_receipt(id: &str) -> crate::jobs::Receipt {
    crate::jobs::Receipt::new(crate::compat::value::json!({
        "request_id": id,
        "connection": "fixture",
        "status": "prepared",
        "generation_outcome": "not_submitted",
        "outputs": [], "errors": [], "warnings": [], "deviations": [],
        "created_at": crate::time_utc::rfc3339_millis()
    }))
}

fn budget_limits(global: usize) -> crate::jobs::SubmissionLimits {
    crate::jobs::SubmissionLimits {
        queued: 8,
        global,
        connection: global,
        bytes: 1024,
        journal: 8192,
    }
}

#[test]
fn concurrent_stores_cannot_consume_the_same_spending_cap() {
    use crate::jobs::BudgetAdmission;
    let dir = std::env::temp_dir().join(format!("numera-spending-race-{}", uuid::Uuid::new_v4()));
    let first_store = Store::open(&dir).unwrap();
    let second_store = Store::open(&dir).unwrap();
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let run = |mut store: Store, id: &'static str| {
            let config = crate::compat::value::json!({
                "budget":{"dailyLimitUsd":0.05,"enforce":true}
            });
            let budget = BudgetAdmission {
                config: &config,
                estimated_usd: Some(0.04),
            };
            barrier.wait();
            store
                .prepare_budgeted_submission(
                    budget_receipt(id),
                    id,
                    "identity",
                    budget_limits(2),
                    Some(budget),
                )
                .and_then(|prepared| prepared.admission)
                .map_err(|e| e.code)
        };
        let first = scope.spawn(move || run(first_store, "first"));
        let second = scope.spawn(move || run(second_store, "second"));
        [first.join().unwrap(), second.join().unwrap()]
    });
    assert_eq!(
        results.iter().filter(|r| matches!(r, Ok(true))).count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(code) if code == "budget_exceeded"))
            .count(),
        1
    );
    let mut reopened = Store::open(&dir).unwrap();
    let config = crate::compat::value::json!({"budget":{"dailyLimitUsd":0.05,"enforce":true}});
    let budget = BudgetAdmission {
        config: &config,
        estimated_usd: Some(0.04),
    };
    let rows = reopened.list_receipts_for_usage().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0]["budget_reservation"]["estimated_usd"].as_f64(),
        Some(0.04)
    );
    assert_eq!(
        summarize_usage(&reopened, &config).unwrap().daily_cost_usd,
        0.0
    );
    assert!(check_budget(&reopened, &config, 0.04).is_err());
    let id = rows[0]["request_id"].as_str().unwrap();
    let replay = reopened
        .prepare_budgeted_submission(
            budget_receipt(id),
            id,
            "identity",
            budget_limits(2),
            Some(budget),
        )
        .unwrap();
    assert!(!replay.fresh && !replay.admission.unwrap());
    drop(reopened);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn queued_spend_is_rechecked_and_final_actual_replaces_reservation() {
    use crate::jobs::BudgetAdmission;
    let dir = std::env::temp_dir().join(format!("numera-spending-queue-{}", uuid::Uuid::new_v4()));
    let config = crate::compat::value::json!({"budget":{"dailyLimitUsd":0.05,"enforce":true}});
    let mut first = Store::open(&dir).unwrap();
    let mut second = Store::open(&dir).unwrap();
    let limits = budget_limits(1);
    let mut admitted = first
        .prepare_budgeted_submission(
            budget_receipt("first"),
            "first",
            "identity",
            limits,
            Some(BudgetAdmission {
                config: &config,
                estimated_usd: Some(0.03),
            }),
        )
        .unwrap();
    assert!(admitted.admission.unwrap());
    let budget = BudgetAdmission {
        config: &config,
        estimated_usd: Some(0.02),
    };
    let queued = second
        .prepare_budgeted_submission(
            budget_receipt("queued"),
            "queued",
            "identity",
            limits,
            Some(budget),
        )
        .unwrap();
    assert!(!queued.admission.unwrap());
    assert!(queued.receipt.value["budget_reservation"].is_null());
    admitted.receipt.value["status"] = crate::compat::value::json!("completed");
    admitted.receipt.value["generation_outcome"] = crate::compat::value::json!("completed");
    admitted.receipt.value["cost_usd"] = crate::compat::value::json!(0.04);
    admitted.receipt.value["cost_source"] = crate::compat::value::json!("provider_reported");
    first.update_and_release(&mut admitted.receipt).unwrap();
    let mut receipt = queued.receipt;
    assert_eq!(
        second
            .admit_budgeted_submission(&mut receipt, limits, Some(budget))
            .unwrap_err()
            .code,
        "budget_exceeded"
    );
    assert_eq!(second.get("queued").unwrap().status(), "prepared");
    assert!(check_budget(&second, &config, 0.005).is_ok());
    drop(first);
    drop(second);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn uncertain_charge_survives_release_but_confirmed_no_submission_does_not() {
    use crate::jobs::BudgetAdmission;
    let dir = std::env::temp_dir().join(format!(
        "numera-spending-uncertain-{}",
        uuid::Uuid::new_v4()
    ));
    let config = crate::compat::value::json!({"budget":{"dailyLimitUsd":0.05,"enforce":true}});
    let budget = BudgetAdmission {
        config: &config,
        estimated_usd: Some(0.04),
    };
    let mut store = Store::open(&dir).unwrap();
    let mut receipt = store
        .prepare_budgeted_submission(
            budget_receipt("cancelled"),
            "cancelled",
            "identity",
            budget_limits(2),
            Some(budget),
        )
        .unwrap()
        .receipt;
    receipt.value["status"] = crate::compat::value::json!("cancelled");
    receipt.value["generation_outcome"] = crate::compat::value::json!("not_submitted");
    store.update_and_release(&mut receipt).unwrap();
    assert!(check_budget(&store, &config, 0.04).is_ok());
    let mut unknown = store
        .prepare_budgeted_submission(
            budget_receipt("uncertain"),
            "uncertain",
            "identity",
            budget_limits(2),
            Some(budget),
        )
        .unwrap()
        .receipt;
    unknown.value["status"] = crate::compat::value::json!("outcome_unknown");
    store.update_and_release(&mut unknown).unwrap();
    drop(store);
    let reopened = Store::open(&dir).unwrap();
    assert!(check_budget(&reopened, &config, 0.04).is_err());
    drop(reopened);
    std::fs::remove_dir_all(&dir).unwrap();
}
