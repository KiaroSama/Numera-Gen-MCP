use super::*;
use crate::{compat::value::json as cjson, config::Config, services::generation::Generation};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn empty_gen(tmp: &std::path::Path, cfg_val: Compat) -> Generation {
    let state = tmp.join("state");
    fs::create_dir_all(&state).unwrap();
    let rt = crate::runtime_paths::RuntimePaths::new(tmp).unwrap();
    let config = Config {
        file: tmp.join("config.json"),
        root: tmp.to_path_buf(),
        value: cfg_val,
    };
    let store = Arc::new(Mutex::new(crate::jobs::Store::open(&state).unwrap()));
    Generation {
        config: Arc::new(config),
        store,
        logger: Arc::new(crate::logging::Logger::new(&tmp.join("logs"), "INFO")),
        runtime: rt,
        env: crate::config::Environment::from(HashMap::new()),
        active: Arc::new(Mutex::new(HashMap::new())),
    }
}

#[test]
fn preview_and_consume_cover_ticket_validation_and_error_branches() {
    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".ci-work")
        .join(format!("probe-extra-{}", Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let cfg = cjson!({
        "connections": {
            "oa": {
                "adapter": "generator",
                "provider": "openai",
                "baseUrl": "https://api.openai.com/v1",
                "configuredModels": [{"id": "gpt-image-2"}],
                "defaults": { "background": "transparent" }
            },
            "fq": {
                "adapter": "fal-queue",
                "configuredModels": [{"id": "fal-ai/flux/dev"}],
                "modelOverrides": {
                    "fal-ai/flux/dev": {
                        "falContract": { "inputSchema": { "type": "object" } }
                    }
                }
            }
        }
    });
    let g = empty_gen(&tmp, cfg.clone());
    let oa_row = catalog::get()
        .unwrap()
        .model("openai", "gpt-image-2")
        .unwrap();
    let id = Uuid::new_v4();
    // Connection default changes the cost-test parameters -> rejected.
    assert!(preview(&g, "oa", &cfg["connections"]["oa"], oa_row, id).is_err());

    // fal-queue with falContract override -> rejected.
    let fal_row = catalog::get()
        .unwrap()
        .model("fal", "fal-ai/flux/dev")
        .unwrap();
    assert!(preview(&g, "fq", &cfg["connections"]["fq"], fal_row, id).is_err());

    // Valid audio prompt in preview (without overriding defaults).
    let clean_cfg = cjson!({
        "connections": {
            "oa": {
                "enabled": true,
                "adapter": "generator",
                "provider": "openai",
                "baseUrl": "https://api.openai.com/v1",
                "configuredModels": [
                    {"id": "gpt-image-2"},
                    {"id": "gpt-4o-mini-tts"}
                ]
            }
        }
    });
    let g2 = empty_gen(&tmp.join("clean"), clean_cfg.clone());
    let tts_row = catalog::get()
        .unwrap()
        .model("openai", "gpt-4o-mini-tts")
        .unwrap();
    let pv = preview(&g2, "oa", &clean_cfg["connections"]["oa"], tts_row, id).unwrap();
    assert_eq!(pv["prompt"], "Hello.");

    // Model with no text-to-* mode -> rejected in preview.
    let no_t2 = Model {
        provider: "openai".into(),
        id: "img-only".into(),
        name: "img-only".into(),
        modes: vec!["image-to-image".into()],
        engine: "openai-image".into(),
        limits: json!({}),
        note: None,
    };
    assert!(preview(&g2, "oa", &clean_cfg["connections"]["oa"], &no_t2, id).is_err());

    // consume() error clauses: wrong arg count, invalid uuid, missing ticket, corrupt ticket, expired ticket, mismatch.
    assert!(consume(&g2, &json!({"confirm_cost": true})).is_err());
    assert!(consume(&g2, &json!({"confirm_cost": true, "test_id": "bad"})).is_err());
    assert!(
        consume(
            &g2,
            &json!({"confirm_cost": true, "test_id": Uuid::new_v4()})
        )
        .is_err()
    );

    let corrupt_id = Uuid::new_v4();
    private_files::write_new(
        &managed_path(&g2.runtime, "test", corrupt_id).unwrap(),
        b"not-json",
    )
    .unwrap();
    assert!(consume(&g2, &json!({"confirm_cost": true, "test_id": corrupt_id})).is_err());

    let exp_id = Uuid::new_v4();
    let old = json!({"connection":"oa","model":"gpt-4o-mini-tts","identity":"id","created":0,"preview":"p","profile":"p"});
    private_files::write_new(
        &managed_path(&g2.runtime, "test", exp_id).unwrap(),
        old.to_string().as_bytes(),
    )
    .unwrap();
    assert!(consume(&g2, &json!({"confirm_cost": true, "test_id": exp_id})).is_err());

    let mm_id = Uuid::new_v4();
    let now = crate::time_utc::now_millis();
    let mm = json!({"connection":"oa","model":"gpt-4o-mini-tts","identity":"id","created":now,"preview":"wrong","profile":"wrong"});
    private_files::write_new(
        &managed_path(&g2.runtime, "test", mm_id).unwrap(),
        mm.to_string().as_bytes(),
    )
    .unwrap();
    assert!(consume(&g2, &json!({"confirm_cost": true, "test_id": mm_id})).is_err());

    // Valid single-use ticket succeeds once then fails on replay.
    let ok_id = Uuid::new_v4();
    let req = preview(&g2, "oa", &clean_cfg["connections"]["oa"], tts_row, ok_id).unwrap();
    let ticket = json!({
        "connection": "oa",
        "model": "gpt-4o-mini-tts",
        "identity": "test-ident",
        "created": crate::time_utc::now_millis(),
        "preview": fingerprint(&Compat::from_serde(&req).unwrap()).unwrap(),
        "profile": fingerprint(&clean_cfg["connections"]["oa"]).unwrap()
    });
    private_files::write_new(
        &managed_path(&g2.runtime, "test", ok_id).unwrap(),
        ticket.to_string().as_bytes(),
    )
    .unwrap();
    let (_, ident) = consume(&g2, &json!({"confirm_cost": true, "test_id": ok_id})).unwrap();
    assert_eq!(ident, "test-ident");
    assert!(consume(&g2, &json!({"confirm_cost": true, "test_id": ok_id})).is_err());

    let _ = fs::remove_dir_all(&tmp);
}
