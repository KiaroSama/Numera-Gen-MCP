use super::*;

#[test]
fn receipt_meta_resolves_nested_model_and_fallback_cost() {
    let dir = std::env::temp_dir().join(format!("numera-store-meta-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir).unwrap();
    for (id, payload) in [
        (
            "r1",
            serde_json::json!({
                "request_id": "r1",
                "model": "gpt-image-2",
                "connection": "c1",
                "cost": { "cost_usd": 0.04, "source": "reported" }
            }),
        ),
        (
            "r2",
            serde_json::json!({
                "request_id": "r2",
                "effective": { "model": "gpt-image-1.5", "connection": "c2" },
                "cost_usd": 0.02,
                "cost_source": "estimated"
            }),
        ),
        (
            "r3",
            serde_json::json!({
                "request_id": "r3",
                "route": { "model": "gpt-image-1", "connection": "c3" }
            }),
        ),
        (
            "r4",
            serde_json::json!({
                "request_id": "r4",
                "requested_model": "unknown-xyz"
            }),
        ),
    ] {
        store
            .db
            .execute(
                "INSERT INTO requests(id,fingerprint,identity,receipt,owner,lease,cancel,generation,reservation) VALUES(?,?,?,?,?,?,?,?,?)",
                params![id, "h1", "id1", payload.to_string(), Option::<String>::None, Option::<i64>::None, 0i64, 1i64, 0i64],
            )
            .unwrap();
    }
    for (oid, rid, meta) in [
        (
            "o1",
            "r1",
            serde_json::json!({
                "output_id": "o1",
                "request_id": "r1",
                "path": r"\\?\G:\out\a.png",
                "model": "preset",
                "connection": "preset-c",
                "cost_usd": 0.09,
                "cost_source": "preset"
            }),
        ),
        (
            "o2",
            "r2",
            serde_json::json!({ "output_id": "o2", "request_id": "r2", "path": r"\\?\G:\out\b.png" }),
        ),
        (
            "o3",
            "r3",
            serde_json::json!({ "output_id": "o3", "request_id": "r3", "path": r"G:\out\c.png" }),
        ),
    ] {
        store
            .db
            .execute(
                "INSERT INTO outputs(id,request_id,metadata) VALUES(?,?,?)",
                params![oid, rid, meta.to_string()],
            )
            .unwrap();
    }
    let (m1, c1, u1, s1) = store.receipt_meta_for_request("r1").unwrap();
    assert_eq!(
        (m1.as_str(), c1.as_str(), u1, s1.as_str()),
        ("gpt-image-2", "c1", Some(0.04), "reported")
    );
    let (m2, c2, u2, s2) = store.receipt_meta_for_request("r2").unwrap();
    assert_eq!(
        (m2.as_str(), c2.as_str(), u2, s2.as_str()),
        ("gpt-image-1.5", "c2", Some(0.02), "estimated")
    );
    let (m3, c3, _u3, _s3) = store.receipt_meta_for_request("r3").unwrap();
    assert_eq!((m3.as_str(), c3.as_str()), ("gpt-image-1", "c3"));
    let (m4, _c4, u4, _s4) = store.receipt_meta_for_request("r4").unwrap();
    assert_eq!((m4.as_str(), u4), ("unknown-xyz", None));
    assert!(store.receipt_meta_for_request("missing").is_none());
    let enriched = store.list_outputs_enriched(0, 10).unwrap();
    assert_eq!(enriched.len(), 3);
    assert!(
        enriched
            .iter()
            .all(|o| !o["path"].as_str().unwrap().starts_with(r"\\?\"))
    );
    assert!(
        enriched
            .iter()
            .any(|o| o["output_id"] == "o1" && o["model"] == "preset")
    );
    assert!(
        enriched.iter().any(|o| o["output_id"] == "o2"
            && o["model"] == "gpt-image-1.5"
            && o["cost_usd"] == 0.02)
    );
    assert!(
        enriched
            .iter()
            .any(|o| o["output_id"] == "o3" && o["model"] == "gpt-image-1")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn usage_receipt_scan_reads_all_rows_past_5000() {
    let dir = std::env::temp_dir().join(format!("numera-usage-5k-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir).unwrap();
    let tx = store.db.unchecked_transaction().unwrap();
    for i in 0..5_050 {
        let id = format!("r-{i:05}");
        let receipt = format!(r#"{{"request_id":"{id}","status":"completed"}}"#);
        tx.execute(
            "INSERT INTO requests (id, fingerprint, identity, receipt) VALUES (?1, 'fp', 'id', ?2)",
            params![id, receipt],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    let all = store.list_receipts_for_usage().unwrap();
    assert_eq!(all.len(), 5_050);
    assert_eq!(all[0]["request_id"], "r-05049");
    assert_eq!(all[5_049]["request_id"], "r-00000");
    let _ = std::fs::remove_dir_all(&dir);
}
