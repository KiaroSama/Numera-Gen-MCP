use super::{Fixture, edit};
use numera_gen_mcp::{
    config::{self, managed},
    router::{catalog, handoff, plan},
};
use serde_json::json;
use std::collections::HashMap;

#[test]
fn managed_custom_proxy_vertex_adobe_and_boolean_guards() {
    let f = Fixture::new();
    managed::initialize(&f.0).unwrap();

    // Custom protocols + edit clear
    for adapter in ["gemini", "openrouter-images", "openai-responses"] {
        let ch = json!({"action":"save","connection":adapter,"provider":"custom","base_url":"https://api.example.com/v1","adapter":adapter,"models":["m1"]});
        assert_eq!(edit(&f.0, ch).unwrap()["saved"], true);
    }
    let ce = json!({"action":"save","connection":"ce","provider":"custom","base_url":"https://api.example.com/v1","adapter":"openai-images","models":["m1"],"edit":{"mode":"multipart","encoding":"image","maxReferences":1,"masks":false}});
    edit(&f.0, ce).unwrap();
    let ce_clear = json!({"action":"save","connection":"ce","provider":"custom","base_url":"https://api.example.com/v1","adapter":"openai-images","models":["m1"],"edit":null});
    assert_eq!(edit(&f.0, ce_clear).unwrap()["saved"], true);

    // Invalid boolean fields
    assert!(edit(&f.0, json!({"action":"save","connection":"b1","provider":"openai","models":["gpt-image-2"],"default":"yes"})).is_err());
    assert!(edit(&f.0, json!({"action":"save","connection":"b2","provider":"openai","models":["gpt-image-2"],"enabled":"yes"})).is_err());

    // Proxy add & clear
    let px = json!({"action":"save","connection":"px","provider":"openai","models":["gpt-image-2"],"proxy":{"url":"http://127.0.0.1:8080"}});
    edit(&f.0, px).unwrap();
    let px_clear = json!({"action":"save","connection":"px","provider":"openai","models":["gpt-image-2"],"proxy":null});
    assert_eq!(edit(&f.0, px_clear).unwrap()["saved"], true);

    // Vertex & Adobe required identifiers
    assert!(edit(&f.0, json!({"action":"save","connection":"vx","provider":"vertex","models":["veo-3.1-generate-001"],"project_id":"p1","location":"us-central1"})).is_ok());
    assert!(edit(&f.0, json!({"action":"save","connection":"ad","provider":"adobe","models":["video1_standard"],"client_id":"cid-1"})).is_ok());
}

#[test]
fn handoff_checks_all_five_profiles_valid_and_invalid() {
    let f = Fixture::new();
    managed::initialize(&f.0).unwrap();
    edit(&f.0, json!({"action":"save","connection":"oa","provider":"openai","models":["gpt-image-2"],"default":true})).unwrap();
    let cfg = config::load_config(&[], &HashMap::new(), &f.0).unwrap();

    // Comic Builder / Colorizer / Revayat Comic / Revayat Novel / Revayat Scientific
    assert!(handoff::plan(&cfg, &json!({"profile":"comic-builder","references":[]})).is_ok());
    assert!(handoff::plan(&cfg, &json!({"profile":"comic-colorizer","references":[]})).is_ok());
    assert!(
        handoff::plan(
            &cfg,
            &json!({"profile":"revayat-comic","variant":"clean","zones":1})
        )
        .is_ok()
    );
    assert!(
        handoff::plan(
            &cfg,
            &json!({"profile":"revayat-comic","variant":"lettered","zones":2})
        )
        .is_err()
    );
    assert!(
        handoff::plan(
            &cfg,
            &json!({"profile":"revayat-comic","variant":"bad","zones":1})
        )
        .is_err()
    );
    assert!(
        handoff::plan(
            &cfg,
            &json!({"profile":"revayat-novel","block_id":"chapter-1","asset_id":"illustration-1"})
        )
        .is_ok()
    );
    assert!(handoff::plan(&cfg, &json!({"profile":"revayat-novel"})).is_ok());
    assert!(handoff::plan(&cfg, &json!({"profile":"revayat-scientific","dpi":300,"figures":[{"figure_id":"fig1","pdf_page":1,"x0":10,"y0":10,"x1":82,"y1":154}]})).is_ok());
    assert!(
        handoff::plan(
            &cfg,
            &json!({"profile":"revayat-scientific","dpi":1,"figures":[]})
        )
        .is_err()
    );
    assert!(handoff::plan(&cfg, &json!({"profile":"unknown"})).is_err());
}

#[test]
fn catalog_search_and_plan_warning_branches() {
    let f = Fixture::new();
    managed::initialize(&f.0).unwrap();
    edit(&f.0, json!({"action":"save","connection":"oa","provider":"openai","models":["gpt-image-2"],"default":true})).unwrap();
    let cfg = config::load_config(&[], &HashMap::new(), &f.0).unwrap();
    let cat = catalog::get().unwrap();

    let res = cat
        .list(&json!({"provider":"openai","mode":"text-to-image","query":"gpt","available_only":true,"limit":5,"offset":0}))
        .unwrap();
    assert!(res["models"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(cat.list(&json!({"provider":"nonexistent"})).is_err());
    assert!(
        cat.list(&json!({"mode":"bad-mode"})).unwrap()["models"]
            .as_array()
            .is_some_and(Vec::is_empty)
    );

    // Manual-only provider & unconfigured model warnings
    let out = plan::plan(
        &cfg,
        &json!({"provider":"lovart","model":"studio","prompt":"poster"}),
    )
    .unwrap();
    assert!(out["warnings"].as_array().is_some_and(|w| !w.is_empty()));
    let out = plan::plan(&cfg, &json!({"connection":"oa","provider":"openai","model":"gpt-image-2","mode":"text-to-image","parameters":{"width":1,"height":1}})).unwrap();
    assert!(out["warnings"].is_array());
}
