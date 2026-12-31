#[path = "router/coverage_extra.rs"]
mod coverage_extra;
#[path = "router/flows.rs"]
mod flows;
#[path = "router/studio.rs"]
mod studio;
#[path = "router/studio_admission.rs"]
mod studio_admission;
#[path = "router/studio_extra.rs"]
mod studio_extra;
#[path = "router/studio_populated.rs"]
mod studio_populated;
#[path = "router/v29_contracts.rs"]
mod v29_contracts;
use numera_gen_mcp::{
    config::{Config, managed},
    router::{catalog, proxy},
    runtime_paths::RuntimePaths,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".scratch/router-tests")
            .join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&base).unwrap();
        Self(base.canonicalize().unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap()
    }
}

fn edit(root: &Path, change: Value) -> numera_gen_mcp::error::Result<Value> {
    let review = managed::change(root, &change, None, None)?;
    assert_eq!(review["saved"], false);
    managed::change(root, &change, review["revision"].as_str(), None)
}

#[test]
fn empty_install_and_revision_checked_configuration() {
    let f = Fixture::new();
    let rt = RuntimePaths::new(&f.0).unwrap();
    let file = managed::initialize(&f.0).unwrap();
    assert_eq!(managed::initialize(&f.0).unwrap(), file);
    let change = json!({"action":"save","connection":"art","provider":"google","models":["gemini-nano-banana-3"],"default":true});
    let first = managed::change(&f.0, &change, None, None).unwrap();
    assert!(first["revision"].is_string());
    assert!(
        edit(&f.0, change.clone()).unwrap()["saved"]
            .as_bool()
            .unwrap()
    );
    assert!(managed::change(&f.0, &change, first["revision"].as_str(), None).is_err());
    let config = numera_gen_mcp::config::load_config(&[], &Default::default(), &rt.root).unwrap();
    let (_, c) = config.select(None).unwrap();
    assert_eq!(c["provider"], "google");
    assert_eq!(c["auth"]["header"], "x-goog-api-key");
    assert!(c["auth"].get("apiKey").is_none());
    assert!(edit(&f.0,json!({"action":"save","connection":"art","provider":"custom","base_url":"https://example.org/v1","models":["redirect"]})).is_err());
    assert!(
        edit(
            &f.0,
            json!({"action":"save","connection":"other","provider":"lovart","models":["studio"]})
        )
        .is_ok()
    );
    edit(&f.0, json!({"action":"remove","connection":"other"})).unwrap();
    assert!(
        edit(
            &f.0,
            json!({"action":"save","connection":"bad","provider":"google","models":["unknown"]})
        )
        .is_err()
    );
    assert!(edit(&f.0,json!({"action":"save","connection":"bad","provider":"google","apiKey":"test","models":["gemini-nano-banana-3"]})).is_err());
    assert!(edit(&f.0,json!({"action":"save","connection":"../bad","provider":"custom","models":["m"],"base_url":"https://example.org/v1"})).is_err());
    for action in ["disable", "enable", "default", "remove"] {
        edit(&f.0, json!({"action":action,"connection":"art"}))
            .unwrap_or_else(|e| panic!("{action}: {} {}", e.code, e.stage));
    }
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert!(doc["connections"].as_object().unwrap().is_empty());
    assert!(doc.get("defaultConnection").is_none());
}

#[test]
fn available_presets_form_valid_pinned_connections() {
    let f = Fixture::new();
    let file = managed::initialize(&f.0).unwrap();
    let cat = catalog::get().unwrap();
    for p in &cat.providers {
        let ids = cat
            .group(&p.id)
            .filter(|m| m.availability() == "api")
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>();
        for part in ids.chunks(75) {
            let mut change =
                json!({"action":"save","connection":p.id,"provider":p.id,"models":part});
            if p.id == "vertex" {
                change["project_id"] = json!("example-123");
                change["location"] = json!("us-central1");
            }
            if p.id == "adobe" {
                change["client_id"] = json!("example-client");
            }
            let result = edit(&f.0, change);
            assert!(
                result.is_ok(),
                "{} {:?}",
                p.id,
                result.err().map(|e| e.message)
            );
            let config = Config::parse(
                &std::fs::read_to_string(&file).unwrap(),
                &file,
                &[],
                &Default::default(),
            )
            .unwrap();
            let (_, conn) = config.select(Some(&p.id)).unwrap();
            assert_eq!(
                conn["configuredModels"].as_array().unwrap().len(),
                part.len()
            );
            assert_eq!(conn["baseUrl"].as_str(), p.base.as_deref());
            if p.credential.as_deref() != Some("none") {
                assert!(
                    conn["auth"]["origin"]
                        .as_str()
                        .unwrap()
                        .starts_with("https://")
                );
            }
        }
    }
}

#[test]
fn proxy_family_and_latin_hostnames() {
    for (s, family) in [
        ("[fe80::1%3]", 6),
        ("127.0.0.1", 4),
        ("localhost", 0),
        ("example.org", 0),
        ("01.002.3.4", 0),
        ("[::ffff:192.0.2.128]", 6),
    ] {
        assert_eq!(
            proxy::detect_ip_literal_family(s.to_owned())
                .unwrap()
                .as_u64()
                .unwrap_or_default(),
            family
        );
    }
    assert_eq!(proxy::parse_proxy_family(json!("IPV6")).unwrap(), "auto");
    assert_eq!(proxy::parse_proxy_family(json!("ipv4")).unwrap(), "ipv4");
    let f = Fixture::new();
    managed::initialize(&f.0).unwrap();
    for (url, family, ok) in [
        ("http://[::1]:8080", "ipv4", false),
        ("http://127.0.0.1:88", "ipv4", true),
        ("http://u:p@proxy.test", "auto", false),
        ("https://proxy.test", "ipv6", true),
    ] {
        let change = json!({"action":"save","connection":"proxy","provider":"custom","models":["m"],"base_url":"https://example.org/v1","proxy":{"url":url,"family":family}});
        let outcome = edit(&f.0, change);
        assert_eq!(
            outcome.is_ok(),
            ok,
            "{url} {:?}",
            outcome.err().map(|error| (error.code, error.message))
        );
    }
}

#[test]
fn consecutive_changes_have_consistent_revisions() {
    let f = Fixture::new();
    managed::initialize(&f.0).unwrap();
    edit(&f.0,json!({"action":"save","connection":"art","provider":"google","models":["gemini-nano-banana-3"]})).unwrap();
    for i in 0..30 {
        let action = if i % 2 == 0 { "disable" } else { "enable" };
        let change = json!({"connection":"art","action":action});
        let proposal = managed::change(&f.0, &change, None, None)
            .unwrap_or_else(|e| panic!("review {i} {} {}", e.code, e.stage));
        managed::change(&f.0, &change, proposal["revision"].as_str(), None)
            .unwrap_or_else(|e| panic!("save {i} {} {}", e.code, e.stage));
    }
}
