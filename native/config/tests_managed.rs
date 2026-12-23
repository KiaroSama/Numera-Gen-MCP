use super::managed;
use crate::{
    compat::value::json as cjson, devtools::private_files::Secret, runtime_paths::RuntimePaths,
};
use serde_json::json;
use std::{fs, path::PathBuf};
use uuid::Uuid;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("managed-{}", Uuid::new_v4()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn initialize_is_idempotent_and_tracks_managed_path() {
    let dir = TempDir::new();
    let file = managed::initialize(&dir.0).unwrap();
    assert_eq!(file, managed::path(&dir.0).canonicalize().unwrap());
    let second = managed::initialize(&dir.0).unwrap();
    assert_eq!(file, second);
    let cfg = super::load_config(&[], &std::collections::HashMap::new(), &dir.0).unwrap();
    assert!(managed::is_managed(&cfg, &dir.0.canonicalize().unwrap()));
}

#[test]
fn change_covers_save_update_enable_default_remove_and_errors() {
    let dir = TempDir::new();
    let _rt = RuntimePaths::new(&dir.0).unwrap();
    managed::initialize(&dir.0).unwrap();

    // Unknown key, bad connection name, bad action, nonexistent connection
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"save","connection":"ok","extra":1}),
            None,
            None
        )
        .is_err()
    );
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"save","connection":"bad name!"}),
            None,
            None
        )
        .is_err()
    );
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"delete","connection":"c1"}),
            None,
            None
        )
        .is_err()
    );
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"remove","connection":"missing"}),
            None,
            None
        )
        .is_err()
    );

    // Review + save OpenAI generator connection with DPAPI/file secret
    let save_openai = json!({
        "action": "save",
        "connection": "oa1",
        "provider": "openai",
        "models": ["gpt-image-2"],
        "default": true,
        "enabled": true,
    });
    let review = managed::change(&dir.0, &save_openai, None, None).unwrap();
    assert_eq!(review["saved"], false);
    let rev = review["revision"].as_str().unwrap().to_owned();

    // Stale revision rejected
    assert!(managed::change(&dir.0, &save_openai, Some("stale-rev"), None).is_err());

    // Commit with valid secret
    let saved = managed::change(
        &dir.0,
        &save_openai,
        Some(&rev),
        Some(Secret(b"sk-test-123".to_vec())),
    )
    .unwrap();
    assert_eq!(saved["saved"], true);
    assert_eq!(saved["model_count"], 1);

    // Destination cannot change on update
    let bad_update = json!({
        "action": "save",
        "connection": "oa1",
        "provider": "google",
        "models": ["gemini-2.5-flash-image"],
    });
    assert!(managed::change(&dir.0, &bad_update, None, None).is_err());

    // Bad model list (empty + duplicate)
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"save","connection":"oa1","provider":"openai","models":[]}),
            None,
            None
        )
        .is_err()
    );
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"oa1","provider":"openai","models":["gpt-image-2","gpt-image-2"]}), None, None).is_err());

    // Reject workflow on non-comfy, edit on non-custom, proxy secretEnv, foreign provider setting
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"oa1","provider":"openai","models":["gpt-image-2"],"workflow":{}}), None, None).is_err());
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"oa1","provider":"openai","models":["gpt-image-2"],"edit":{}}), None, None).is_err());
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"oa1","provider":"openai","models":["gpt-image-2"],"proxy":{"url":"http://127.0.0.1:8080","secretEnv":"P"}}), None, None).is_err());
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"oa1","provider":"openai","models":["gpt-image-2"],"project_id":"p1"}), None, None).is_err());

    // Disable default clears defaultConnection; default on disabled fails
    let disable = json!({"action":"disable","connection":"oa1"});
    let r = managed::change(&dir.0, &disable, None, None).unwrap();
    managed::change(
        &dir.0,
        &disable,
        Some(r["revision"].as_str().unwrap()),
        None,
    )
    .unwrap();
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"default","connection":"oa1"}),
            None,
            None
        )
        .is_err()
    );

    // Enable with extra fields / secret rejected
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"enable","connection":"oa1","extra":true}),
            None,
            None
        )
        .is_err()
    );
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"enable","connection":"oa1"}),
            None,
            Some(Secret(b"x".to_vec()))
        )
        .is_err()
    );
    let enable = json!({"action":"enable","connection":"oa1"});
    let r = managed::change(&dir.0, &enable, None, None).unwrap();
    managed::change(&dir.0, &enable, Some(r["revision"].as_str().unwrap()), None).unwrap();

    // Unknown action on existing connection
    assert!(
        managed::change(
            &dir.0,
            &json!({"action":"explode","connection":"oa1"}),
            None,
            None
        )
        .is_err()
    );

    // ComfyUI local connection + invalid remote URL + missing workflow
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"cf","provider":"comfyui","base_url":"https://remote.example","models":["workflow"]}), None, None).is_err());
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"cf","provider":"comfyui","base_url":"http://127.0.0.1:8188","models":["workflow"]}), None, None).is_err());
    let comfy = json!({"action":"save","connection":"cf","provider":"comfyui","base_url":"http://127.0.0.1:8188","models":["workflow"],"workflow":{"graph":{"1":{"class_type":"KSampler"}},"bindings":{"prompt":{"node":"1","input":"text"}},"outputNodes":["1"],"requireGpu":false}});
    let r = managed::change(&dir.0, &comfy, None, None).unwrap();
    assert_eq!(
        managed::change(&dir.0, &comfy, Some(r["revision"].as_str().unwrap()), None).unwrap()["saved"],
        true
    );

    // Custom connection + edit mode + bad adapter + bad URL
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"cu","provider":"custom","base_url":"http://evil.example","models":["m"]}), None, None).is_err());
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"cu","provider":"custom","base_url":"https://api.example.com/v1","adapter":"bad","models":["m"]}), None, None).is_err());
    let custom = json!({"action":"save","connection":"cu","provider":"custom","base_url":"https://api.example.com/v1","adapter":"openai-images","models":["m1"],"edit":{"mode":"multipart","encoding":"image","maxReferences":1,"masks":false}});
    assert_eq!(
        managed::change(&dir.0, &custom, None, None).unwrap()["model_count"],
        1
    );

    // Vertex requires project_id & location; Adobe requires client_id
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"vx","provider":"vertex","models":["veo-3.1-generate-001"]}), None, None).is_err());
    assert!(managed::change(&dir.0, &json!({"action":"save","connection":"ad","provider":"adobe","models":["video1_standard"]}), None, None).is_err());

    // Fal queue connection
    let fal =
        json!({"action":"save","connection":"fl","provider":"fal","models":["fal-ai/flux/dev"]});
    assert_eq!(
        managed::change(&dir.0, &fal, None, None).unwrap()["provider"],
        "fal"
    );

    // Remove oa1
    let rm = json!({"action":"remove","connection":"oa1"});
    let r = managed::change(&dir.0, &rm, None, None).unwrap();
    assert_eq!(
        managed::change(&dir.0, &rm, Some(r["revision"].as_str().unwrap()), None).unwrap()["saved"],
        true
    );
}

#[test]
fn validate_provider_and_secret_errors() {
    let dir = TempDir::new();
    let _rt = RuntimePaths::new(&dir.0).unwrap();

    // Whitespace / control char secret rejected
    assert!(managed::write_secret(&dir.0, Secret(b" bad".to_vec())).is_err());
    assert!(managed::write_secret(&dir.0, Secret(b"".to_vec())).is_err());

    let valid = cjson!({
        "provider": "openai",
        "adapter": "generator",
        "baseUrl": "https://api.openai.com/v1",
        "auth": {"type": "bearer", "origin": "https://api.openai.com", "secretEnv": "K"},
        "configuredModels": [{"id": "gpt-image-2"}],
        "modelOverrides": {
            "gpt-image-2": {"modes": ["text-to-image"], "outputTypes": ["image"]}
        }
    });
    assert!(managed::validate_provider(&valid).is_ok());

    for bad in [
        cjson!({"adapter":"generator"}),
        cjson!({"provider":"openai","adapter":"generator","baseUrl":"https://evil.example","auth":{"type":"bearer"}}),
        cjson!({"provider":"openai","adapter":"generator","baseUrl":"https://api.openai.com/v1","gateway":"omniroute","auth":{"type":"bearer"}}),
        cjson!({"provider":"openai","adapter":"generator","baseUrl":"https://api.openai.com/v1","auth":{"type":"key"},"configuredModels":[{"id":"gpt-image-2"}]}),
        cjson!({"provider":"openai","adapter":"generator","baseUrl":"https://api.openai.com/v1","auth":{"type":"bearer"},"configuredModels":[]}),
        cjson!({"provider":"openai","adapter":"generator","baseUrl":"https://api.openai.com/v1","auth":{"type":"bearer"},"configuredModels":[{"id":"gpt-image-2"}],"modelOverrides":{"gpt-image-2":{"modes":["text-to-image"],"outputTypes":["video"]}}}),
        cjson!({"provider":"openai","adapter":"generator","baseUrl":"https://api.openai.com/v1","auth":{"type":"bearer"},"configuredModels":[{"id":"gpt-image-2"}],"modelOverrides":{"gpt-image-2":{"modes":["text-to-image"],"outputTypes":["image"],"falContract":{}}}}),
    ] {
        assert!(managed::validate_provider(&bad).is_err(), "{bad}");
    }
}
