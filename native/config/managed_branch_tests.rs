use super::*;

#[test]
fn settings_only_changes_preserve_routes_and_overrides() {
    let mut old = preset(
        &json!({"provider":"openai","models":["gpt-image-2"]}),
        &Value::Null,
    )
    .unwrap();
    old["deniedModels"] = json!(["example"]);
    old["modelOverrides"]["gpt-image-2"]["modes"] = json!(["text-to-image"]);
    let mut expected = old.clone();
    expected["enabled"] = json!(false);
    assert_eq!(
        preset(&json!({"provider":"openai","enabled":false}), &old).unwrap(),
        expected
    );
    assert!(preset(&json!({"provider":"openai","models":[]}), &old).is_err());
}

#[test]
fn id_custom_auth_and_bind_models_cover_every_clause() {
    assert!(check_id("ok_id-1").is_ok());
    assert!(check_id("").is_err());
    assert!(check_id(&"a".repeat(65)).is_err());
    assert!(check_id("bad id!").is_err());

    assert!(check_custom("https://example.com/v1", false).is_ok());
    assert!(check_custom("http://127.0.0.1:8188", true).is_ok());
    assert!(check_custom("http://example.com/v1", false).is_err());
    assert!(check_custom("https://example.com/v1", true).is_err());
    assert!(check_custom("ftp://example.com/v1", false).is_err());
    assert!(check_custom("https://user@example.com/v1", false).is_err());
    assert!(check_custom("https://:pass@example.com/v1", false).is_err());
    assert!(check_custom("https://example.com/v1?a=1", false).is_err());
    assert!(check_custom("https://example.com/v1#frag", false).is_err());

    let cat = catalog::get().unwrap();
    let oa = cat.provider("openai").unwrap();
    assert!(auth(oa, "https://api.openai.com/v1").is_ok());
    let local = cat.provider("comfyui").unwrap();
    assert!(auth(local, "http://127.0.0.1:8188").is_ok());

    let mut custom = json!({"adapter":"openai-responses"});
    assert!(bind_models(&mut custom, "custom", &[json!("m1")]).is_ok());
    assert!(bind_models(&mut custom, "custom", &[json!("m1"), json!("m1")]).is_err());
    assert!(bind_models(&mut custom, "custom", &[json!("   ")]).is_err());
    assert!(bind_models(&mut custom, "custom", &[json!("a".repeat(301))]).is_err());
    assert!(bind_models(&mut custom, "custom", &[json!("a\nb")]).is_err());

    let mut fal = json!({"adapter":"fal-queue"});
    assert!(bind_models(&mut fal, "fal", &[json!("fal-ai/flux/dev")]).is_ok());

    // write_secret clauses
    let raw_tmp = std::env::temp_dir().join(format!("numera-managed-sec-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&raw_tmp).unwrap();
    let tmp = std::fs::canonicalize(&raw_tmp).unwrap();
    assert!(write_secret(&tmp, Secret(" ".into())).is_err());
    assert!(write_secret(&tmp, Secret(" lead".into())).is_err());
    assert!(write_secret(&tmp, Secret("a\nb".into())).is_err());
    assert!(write_secret(&tmp, Secret("x".repeat(65537).into())).is_err());
    let written = write_secret(&tmp, Secret("valid-token-value".into())).unwrap();
    assert!(written.exists());
    let mut none_conn = json!({"baseUrl":"https://api.openai.com/v1","auth":{"type":"none"}});
    assert!(bind_secret(&mut none_conn, &written).is_ok());
    let mut comfy_conn =
        json!({"baseUrl":"http://127.0.0.1:8188","adapter":"comfyui","auth":{"type":"none"}});
    assert!(bind_secret(&mut comfy_conn, &written).is_err());
    let mut bearer_conn = json!({"baseUrl":"https://api.openai.com/v1","auth":{"type":"bearer"}});
    assert!(bind_secret(&mut bearer_conn, &written).is_ok());

    // preset clauses
    let prev =
        json!({"provider":"openai","baseUrl":"https://api.openai.com/v1","adapter":"generator"});
    assert!(
        preset(
            &json!({"provider":"fal","models":["fal-ai/flux/dev"]}),
            &prev
        )
        .is_err()
    );
    assert!(
        preset(
            &json!({"provider":"openai","enabled":"yes","models":["gpt-image-2"]}),
            &json!(null)
        )
        .is_err()
    );
    assert!(preset(&json!({"provider":"openai","models":[]}), &json!(null)).is_err());
    assert!(
        preset(
            &json!({"provider":"openai","models":["gpt-image-2"],"edit":{}}),
            &json!(null)
        )
        .is_err()
    );
    assert!(
        preset(
            &json!({"provider":"openai","models":["gpt-image-2"],"workflow":{}}),
            &json!(null)
        )
        .is_err()
    );
    assert!(
        preset(
            &json!({"provider":"comfyui","base_url":"http://127.0.0.1:8188","models":["m1"]}),
            &json!(null)
        )
        .is_err()
    );
    assert!(
        preset(
            &json!({"provider":"openai","models":["gpt-image-2"],"proxy":{"secretEnv":"X"}}),
            &json!(null)
        )
        .is_err()
    );
    assert!(
        preset(
            &json!({"provider":"openai","models":["gpt-image-2"],"proxy":null}),
            &json!(null)
        )
        .is_ok()
    );
    assert!(
        preset(
            &json!({"provider":"vertex","models":["gemini-nano-banana-3"]}),
            &json!(null)
        )
        .is_err()
    );
    assert!(
        preset(
            &json!({"provider":"adobe","models":["firefly-image-5"]}),
            &json!(null)
        )
        .is_err()
    );
    assert!(
        preset(
            &json!({"provider":"openai","models":["gpt-image-2"],"project_id":"p1"}),
            &json!(null)
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn icon_url_and_compatible_metadata_validate_strictly() {
    assert!(check_icon_url("https://cdn.example.com/icon.png").is_ok());
    for bad in [
        "",
        "http://cdn.example.com/icon.png",
        "javascript:alert(1)",
        "data:image/png;base64,AAAA",
        "https://localhost/icon.png",
        "https://127.0.0.1/icon.png",
        "https://192.168.1.5/icon.png",
        "https://[::1]/icon.png",
        "https://user@example.com/icon.png",
        "https://example.com/icon.png#frag",
        "https://example.com/a b.png",
    ] {
        assert!(check_icon_url(bad).is_err(), "expected error for {bad}");
    }
    let saved = preset(
        &json!({
            "provider": "custom",
            "base_url": "https://relay.example.com/v1",
            "adapter": "openai-images",
            "display_name": "My Relay",
            "prefix": "relay",
            "compatible_type": "openai-compatible",
            "icon_url": "https://relay.example.com/logo.png",
            "models": ["gpt-image-2"]
        }),
        &json!(null),
    )
    .unwrap();
    assert_eq!(saved["displayName"], "My Relay");
    assert_eq!(saved["prefix"], "relay");
    assert_eq!(saved["compatibleType"], "openai-compatible");
    assert_eq!(saved["iconUrl"], "https://relay.example.com/logo.png");
}

#[test]
fn managed_gateway_profiles_preserve_explicit_image_protocol() {
    for gateway in ["omniroute", "9router"] {
        let change = json!({
            "provider":"custom",
            "base_url":"http://127.0.0.1:20128/v1",
            "adapter":gateway,
            "models":["cx/gpt-5.6-sol-image"]
        });
        let saved = preset(&change, &Value::Null).unwrap();
        assert_eq!(saved["adapter"], "openai-images");
        assert_eq!(saved["gateway"], gateway);
        assert_eq!(saved["auth"]["type"], "bearer");
        assert_eq!(saved["modelOverrides"]["cx/gpt-5.6-sol-image"]["modes"], json!(["text-to-image"]));
        // Updating a saved route must not replace its gateway transport implicitly.
        let mut ordinary = change.clone();
        ordinary["adapter"] = json!("openai-images");
        assert!(preset(&ordinary, &saved).is_err());
        assert!(preset(&change, &saved).is_ok());
        let plain = preset(&ordinary, &Value::Null).unwrap();
        assert!(plain.get("gateway").is_none());
    }
}
