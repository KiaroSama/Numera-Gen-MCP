use super::*;
use crate::compat::value::json as cjson;

#[test]
fn summarize_filtered_covers_generic_explicit_provider_model_skip_and_date_bounds() {
    let dir = std::env::temp_dir().join(format!("numera-urep-extra-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut store = Store::open(&dir).unwrap();
    let cfg = cjson!({
        "connections": {
            "g1": {"provider": "openai", "adapter": "generator"},
            "f1": {"provider": "fal", "adapter": "fal-queue"}
        }
    });
    let r_gen = cjson!({
        "request_id": "rg1",
        "status": "completed",
        "connection": "g1",
        "provider": "generic",
        "requested_model": "model-a",
        "updated_at": "2026-06-15T12:00:00.000Z",
        "cost_usd": 0.10,
        "outputs": [],
    });
    let r_exp = cjson!({
        "request_id": "re1",
        "status": "completed",
        "connection": "g1",
        "provider": "openai",
        "adapter": "generator",
        "base_url": "https://api.openai.com/v1",
        "requested_model": "gpt-image-2",
        "updated_at": "2026-06-10T12:00:00.000Z",
        "cost_usd": 0.05,
        "outputs": [{"output_id": "o1"}, {"output_id": "o2"}],
    });
    let r_nodate = cjson!({
        "request_id": "rn1",
        "status": "completed",
        "connection": "f1",
        "requested_model": "fal-ai/flux/dev",
        "outputs": [],
    });
    for (id, rec) in [("rg1", r_gen), ("re1", r_exp), ("rn1", r_nodate)] {
        store
            .prepare(crate::jobs::Receipt::new(rec), id, id)
            .unwrap();
    }

    // All: covers "generic" provider, explicit provider, 0-output avg cost, multi-output avg cost.
    let all = summarize_filtered(&store, &cfg, &UsageFilter::default()).unwrap();
    assert_eq!(all.request_count, 3);
    assert!(all.by_provider.iter().any(|p| p.provider == "generic"));
    assert_eq!(all.avg_cost_per_output_usd, Some(0.075));

    // Only from_date set (excludes 2026-06-10 and empty day).
    let only_from = summarize_filtered(
        &store,
        &cfg,
        &UsageFilter {
            range: "custom".into(),
            from_date: Some("2026-06-12".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(only_from.request_count, 1);

    // Only to_date set (excludes 2026-06-15 and empty day).
    let only_to = summarize_filtered(
        &store,
        &cfg,
        &UsageFilter {
            range: "custom".into(),
            to_date: Some("2026-06-12".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(only_to.request_count, 1);

    // Model filter mismatch.
    let miss_model = summarize_filtered(
        &store,
        &cfg,
        &UsageFilter {
            model: Some("does-not-exist".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(miss_model.request_count, 0);
    assert_eq!(miss_model.avg_cost_per_output_usd, None);

    // Invalid date formats in custom range.
    let (_, bad_f, bad_t) = resolve_bounds(
        &UsageFilter {
            range: "custom".into(),
            from_date: Some("2026/06/12".into()),
            to_date: Some("bad".into()),
            ..Default::default()
        },
        "2026-06-15",
    );
    assert_eq!(bad_f, None);
    assert_eq!(bad_t, None);

    // Export CSV with special characters.
    let csv = export_csv(&all);
    assert!(csv.contains("generic"));
    assert_eq!(csv_escape("a\nb"), "\"a\nb\"");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_includes_more_than_recent_preview_limit() {
    let dir = std::env::temp_dir().join(format!("numera-urep-export-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut store = Store::open(&dir).unwrap();
    let cfg = cjson!({});
    for i in 0..45 {
        let id = format!("export-{i}");
        store
            .prepare(
                crate::jobs::Receipt::new(cjson!({
                    "request_id": id,
                    "status": "completed",
                    "provider": if i % 2 == 0 { "openai" } else { "fal" },
                    "requested_model": "shared-model",
                    "updated_at": "2026-12-20T12:00:00Z",
                    "cost_usd": 0.1,
                    "outputs": []
                })),
                &id,
                &id,
            )
            .unwrap();
    }
    let filter = UsageFilter {
        range: "custom".into(),
        from_date: Some("2026-12-20".into()),
        to_date: Some("2026-12-20".into()),
        ..Default::default()
    };
    let preview = summarize_filtered(&store, &cfg, &filter).unwrap();
    let export = summarize_filtered_for_export(&store, &cfg, &filter).unwrap();
    assert_eq!(preview.request_count, 45);
    assert_eq!(preview.recent.len(), 40);
    assert_eq!(export.recent.len(), 45);
    assert_eq!(export.period_cost_usd, 4.5);
    assert_eq!(export.by_model.len(), 2);
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}
