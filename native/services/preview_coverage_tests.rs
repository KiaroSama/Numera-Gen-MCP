use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn every_catalog_mode_has_honest_endpoint_transport_and_fixture_evidence() {
    let manifest: Value = serde_json::from_str(include_str!(
        "../../docs/testing/provider-preview-coverage.json"
    ))
    .unwrap();
    let catalog = crate::router::catalog::get().unwrap();
    let rows = manifest["routes"].as_array().unwrap();
    assert_eq!(manifest["schema_version"], 2);
    assert_eq!(rows.len(), catalog.all().count());
    let mut seen = BTreeSet::new();
    let mut summary: BTreeMap<&str, usize> = BTreeMap::new();
    let mut contract_count = 0;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for row in rows {
        let provider = row["provider"].as_str().unwrap();
        let model = row["model"].as_str().unwrap();
        let status = row["support_status"].as_str().unwrap();
        assert!(
            seen.insert((provider, model)),
            "duplicate {provider}/{model}"
        );
        let catalog_model = catalog.model(provider, model).unwrap();
        assert_eq!(row["modes"], serde_json::json!(catalog_model.modes));
        assert_eq!(row["engine"], catalog_model.engine);
        assert!(matches!(
            status,
            "real_media" | "real_progress" | "status_only" | "unknown"
        ));
        *summary.entry(status).or_default() += 1;
        let contracts = row["contracts"].as_array().unwrap();
        assert_eq!(contracts.len(), catalog_model.modes.len());
        let mut modes = BTreeSet::new();
        for contract in contracts {
            let mode = contract["mode"].as_str().unwrap();
            assert!(modes.insert(mode));
            assert!(catalog_model.modes.iter().any(|m| m == mode));
            assert_eq!(contract["support_status"], status);
            assert_eq!(contract["transport"], row["transport"]);
            contract_count += 1;
            if status != "unknown" {
                assert!(!contract["endpoint"].as_str().unwrap().is_empty());
            }
            if provider == "openai" && status == "real_media" {
                let endpoint = if mode == "image-to-image" {
                    "images/edits"
                } else {
                    "images/generations"
                };
                assert!(crate::adapters::preview::supported(
                    &crate::compat::value::json!({"baseUrl":"https://api.openai.com/v1"}),
                    model,
                    endpoint,
                    "",
                    Some("png")
                ));
            }
        }
        if status == "unknown" {
            assert!(row["pinned_revision"].is_null());
            assert!(row["fixture_path"].is_null());
        } else {
            let revision = row["pinned_revision"].as_str().unwrap();
            assert_eq!(
                revision.len(),
                40,
                "an application release is not an upstream revision"
            );
            assert!(revision.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(row["source_url"].as_str().unwrap().contains(revision));
            assert!(root.join(row["fixture_path"].as_str().unwrap()).is_file());
            assert!(!row["conditions"].as_array().unwrap().is_empty());
            for path in row["implementation_paths"].as_array().unwrap() {
                assert!(root.join(path.as_str().unwrap()).is_file());
            }
        }
        if provider == "fal" {
            assert_ne!(status, "real_progress");
        }
    }
    for status in ["real_media", "real_progress", "status_only", "unknown"] {
        assert_eq!(
            manifest["summary"][status].as_u64().unwrap() as usize,
            summary.get(status).copied().unwrap_or_default()
        );
    }
    assert_eq!(
        manifest["mode_contract_count"].as_u64().unwrap() as usize,
        contract_count
    );
}
