//! Regression contracts for v2.9.0: managed Flow auth and wire PromptRule/max_output_count.
use crate::{Fixture, edit};
use numera_gen_mcp::{
    config::{Config, managed},
    router::{
        catalog::Model,
        wire::{PromptRule, max_output_count, prompt_rule},
    },
};
use serde_json::json;

#[test]
fn managed_flow_auth_none_is_scoped_strictly_to_flow() {
    let f = Fixture::new();
    let file = managed::initialize(&f.0).unwrap();
    let ok = edit(
        &f.0,
        json!({
            "action": "save",
            "connection": "flow",
            "provider": "flow",
            "models": ["nano-banana-2"]
        }),
    );
    assert!(ok.is_ok(), "flow managed setup failed: {:?}", ok.err());
    let cfg = Config::parse(
        &std::fs::read_to_string(&file).unwrap(),
        &file,
        &[],
        &Default::default(),
    )
    .unwrap();
    let (_, conn) = cfg.select(Some("flow")).unwrap();
    assert_eq!(conn["auth"]["type"], "none");
    assert_eq!(conn["adapter"], "generator");

    let bad = edit(
        &f.0,
        json!({
            "action": "save",
            "connection": "fake-openai",
            "provider": "custom",
            "base_url": "https://example.org/v1",
            "adapter": "gflow",
            "models": ["m"]
        }),
    );
    assert!(bad.is_err(), "gflow adapter must be rejected outside flow");
}

#[test]
fn prompt_rule_and_max_output_count_contracts() {
    let upscale = Model {
        provider: "venice".into(),
        id: "upscale".into(),
        name: "Upscale".into(),
        modes: vec!["image-to-image".into()],
        engine: "venice-upscale".into(),
        limits: json!({}),
        note: None,
    };
    assert_eq!(prompt_rule(Some(&upscale)), PromptRule::Forbidden);

    let fw = Model {
        provider: "fireworks".into(),
        id: "flux".into(),
        name: "Flux".into(),
        modes: vec!["text-to-image".into()],
        engine: "openai-image".into(),
        limits: json!({"max_outputs": 10}),
        note: None,
    };
    assert_eq!(max_output_count(Some(&fw)), 1);

    let ven = Model {
        provider: "venice".into(),
        id: "flux-3-1-image".into(),
        name: "Flux 3.1".into(),
        modes: vec!["text-to-image".into()],
        engine: "venice-image".into(),
        limits: json!({"max_outputs": 10}),
        note: None,
    };
    assert_eq!(max_output_count(Some(&ven)), 4);
}
