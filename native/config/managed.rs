//! The router owns one configuration file. Review and save use the same validation.
use super::{Config, MAX_CONFIG_BYTES, invalid};
use crate::{
    cli::http_settings::{atomic_write, config_directory, read_private, settings_lock},
    compat::{hash::sha256, value::Value as Compat},
    devtools::private_files::{self, Secret},
    error::{NumeraError, Result},
    router::catalog::{self, opt, required},
    runtime_paths::command_path,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub fn path(root: &Path) -> PathBuf {
    root.join("config/router.json")
}

pub fn initialize(root: &Path) -> Result<PathBuf> {
    let directory = config_directory(root).map_err(|e| e.stage("configuration_directory"))?;
    let file = directory.join("router.json");
    let _lock = settings_lock(&directory).map_err(|e| e.stage("configuration_lock"))?;
    if let Some(text) =
        read_private(&file, MAX_CONFIG_BYTES).map_err(|e| e.stage("configuration_read"))?
    {
        verify(&file, &text)?;
        return Ok(file);
    }
    let home = command_path(&directory)
        .parent()
        .ok_or_else(NumeraError::storage)?
        .join("data/active");
    let value = json!({"schemaVersion":1,"connections":{}, "logging":{"directory":home.join("logs")},
        "outputDir":home.join("outputs"),"stateDir":home.join("state"),
        "files":{"allowedInputRoots":[home.join("inputs")],"maxReferences":50,
                 "maxPixels":67108864,"maxOutputBytes":134217728,"maxAggregateBytes":268435456,"maxJournalBytes":536870912}});
    let text = encode(&file, &value)?;
    atomic_write(&directory, &file, &text, None)?;
    Ok(file)
}

fn verify(file: &Path, text: &str) -> Result<()> {
    Config::parse(text, file, &[], &HashMap::new()).map(drop)
}

fn encode(file: &Path, value: &Value) -> Result<String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|_| NumeraError::storage())?;
    text.push('\n');
    verify(file, &text)?;
    Ok(text)
}

fn check_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(invalid(
            "Use letters, numbers, hyphens or underscores in a connection name.",
        ));
    }
    Ok(())
}

fn check_custom(url: &str, local: bool) -> Result<()> {
    let u = url::Url::parse(url).map_err(|_| invalid("Enter a valid API base URL."))?;
    let loopback = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (!loopback && (u.scheme() != "https" || local))
        || !matches!(u.scheme(), "http" | "https")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err(invalid(
            "Use HTTPS or an explicit loopback address. Keep credentials out of URLs.",
        ));
    }
    Ok(())
}

/// Validates an optional user-supplied provider icon URL: strict public HTTPS only.
pub use super::validate::check_icon_url;

fn auth(provider: &catalog::Provider, base: &str) -> Result<Value> {
    let auth_type = provider.credential.as_deref().unwrap_or("none");
    let mut auth = match auth_type {
        "none" | "gflow" => return Ok(json!({"type":"none"})),
        kind @ ("bearer" | "key" | "cookie") => json!({"type":kind}),
        header => json!({"type":"header","header":header}),
    };
    auth["origin"] = json!(super::validate::url_origin(base)?);
    auth["secretEnv"] = json!(format!(
        "NUMERA_{}_API_KEY",
        provider.id.to_ascii_uppercase()
    ));
    Ok(auth)
}

fn bind_models(conn: &mut Value, provider: &str, models: &[Value]) -> Result<()> {
    let catalog = catalog::get()?;
    let mut configured = vec![];
    let mut overrides = json!({});
    let mut seen = std::collections::HashSet::new();
    for value in models {
        let id = value
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 300 && !s.chars().any(char::is_control))
            .ok_or_else(|| invalid("Choose a valid model identifier."))?;
        if !seen.insert(id) {
            return Err(invalid("Choose each model only once."));
        }
        let name = if provider == "custom" {
            let mut modes = vec!["text-to-image"];
            if conn.get("edit").is_some()
                || matches!(
                    conn["adapter"].as_str(),
                    Some(
                        "gemini" | "gemini-interactions" | "openrouter-images" | "openai-responses"
                    )
                )
            {
                modes.push("image-to-image");
            }
            overrides[id] = json!({"modes":modes,"outputTypes":["image"]});
            id.chars().take(100).collect()
        } else {
            let row = catalog.model(provider, id)?;
            let first = row.modes.first().ok_or_else(NumeraError::runtime)?;
            row.require(first)?;
            let mut outputs = row
                .outputs()
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if row.engine == "fal-queue" {
                for mode in &row.modes {
                    for kind in crate::media::fal::contract(id, mode)?.output_types {
                        if !outputs.iter().any(|s| s == kind.as_str()) {
                            outputs.push(kind.as_str().into());
                        }
                    }
                }
            }
            let mut entry = json!({"modes":row.modes,"outputTypes":outputs,"evidence":catalog.provider(provider)?.docs});
            if let Some(max) = row.limits["max_references"].as_u64().filter(|v| *v > 0) {
                entry["maxReferences"] = json!(max.min(50));
            }
            overrides[id] = entry;
            row.name.clone()
        };
        configured.push(json!({"id":id,"name":name}));
    }
    conn["defaultModel"] = models[0].clone();
    conn["configuredModels"] = json!(configured);
    conn["allowedModels"] = Value::Array(models.to_vec());
    conn["modelOverrides"] = overrides;
    Ok(())
}

fn preset(change: &Value, previous: &Value) -> Result<Value> {
    let provider = required(change, "provider")?;
    let custom = provider == "custom";
    let local = provider == "comfyui";
    let info_opt = if custom {
        None
    } else {
        Some(catalog::get()?.provider(provider)?)
    };
    let is_cookie = info_opt
        .and_then(|i| i.credential.as_deref())
        .is_some_and(|c| c == "cookie");
    let catalog_base = info_opt.and_then(|i| i.base.as_deref());
    let base = match (opt(change, "base_url")?, catalog_base) {
        (Some(value), _) if custom || local || is_cookie => {
            check_custom(value, local)?;
            value
        }
        (None, Some(base)) => base,
        (Some(value), Some(base)) if base == value => base,
        _ => {
            return Err(invalid(
                "This provider has no matching API origin. Check its setup instructions.",
            ));
        }
    };
    let adapter = if custom {
        let kind = opt(change, "adapter")?.unwrap_or("openai-images");
        if !matches!(
            kind,
            "openai-images"
                | "openai-responses"
                | "gemini"
                | "gemini-interactions"
                | "openrouter-images"
        ) {
            return Err(invalid(
                "Select an image generation protocol for a custom connection.",
            ));
        }
        kind
    } else if local {
        "comfyui"
    } else if provider == "fal" {
        "fal-queue"
    } else {
        "generator"
    };
    let auth_obj = match info_opt {
        Some(info) => auth(info, base)?,
        None => {
            let conn_id = opt(change, "connection")?.unwrap_or("custom");
            let slug: String = conn_id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            json!({
                "type": "bearer",
                "origin": super::validate::url_origin(base)?,
                "secretEnv": format!("NUMERA_{slug}_API_KEY"),
            })
        }
    };
    let mut connection =
        json!({"provider":provider,"adapter":adapter,"baseUrl":base,"auth":auth_obj});
    if !previous.is_null() {
        if previous["provider"] != provider
            || previous["baseUrl"] != base
            || previous["adapter"] != adapter
        {
            return Err(invalid(
                "A saved connection cannot change destinations. Choose a new connection name.",
            ));
        }
        connection = previous.clone();
    }
    if let Some(enabled) = change.get("enabled") {
        connection["enabled"] = json!(
            enabled
                .as_bool()
                .ok_or_else(|| invalid("Enable must be a boolean."))?
        );
    } else if previous.is_null() {
        connection["enabled"] = json!(true);
    }
    if let Some(edit) = change.get("edit") {
        if !custom || adapter != "openai-images" {
            return Err(invalid(
                "Select the custom OpenAI Images protocol for explicit edit bindings.",
            ));
        }
        if edit.is_null() {
            connection
                .as_object_mut()
                .ok_or_else(NumeraError::runtime)?
                .remove("edit");
        } else {
            connection["edit"] = edit.clone();
        }
    }
    // A credential or display change must not replace the reviewed model policy.
    if change.get("models").is_some()
        || change.get("edit").is_some()
        || previous["configuredModels"]
            .as_array()
            .is_none_or(Vec::is_empty)
    {
        let models = change["models"]
            .as_array()
            .filter(|list| !list.is_empty() && list.len() <= 1000)
            .ok_or_else(|| invalid("Select at least 1 model (up to 1,000) for this connection."))?;
        bind_models(&mut connection, provider, models)?;
    }
    if local {
        if let Some(graph) = change.get("workflow") {
            connection["workflow"] = graph.clone();
        }
        if !connection["workflow"].is_object() {
            return Err(invalid("Import a ComfyUI workflow in API format."));
        }
    } else if change.get("workflow").is_some() {
        return Err(invalid("A workflow requires the local ComfyUI connection."));
    }
    if let Some(proxy) = change.get("proxy") {
        if proxy.is_null() {
            connection
                .as_object_mut()
                .ok_or_else(NumeraError::runtime)?
                .remove("proxy");
        } else {
            if proxy.get("secretEnv").is_some() {
                return Err(invalid(
                    "Select proxy credentials in the local settings file.",
                ));
            }
            if previous["proxy"].get("secretEnv").is_some() && previous["proxy"] != *proxy {
                return Err(invalid(
                    "Remove the authenticated proxy locally before replacing it.",
                ));
            }
            connection["proxy"] = proxy.clone();
        }
    }
    for (argument, setting, owner) in [
        ("project_id", "projectId", "vertex"),
        ("location", "location", "vertex"),
        ("client_id", "clientId", "adobe"),
    ] {
        if let Some(value) = opt(change, argument)? {
            if owner != provider {
                return Err(invalid("That setting belongs to another provider."));
            }
            check_id(value)?;
            connection[setting] = json!(value);
        }
        if owner == provider && connection.get(setting).is_none() {
            return Err(invalid(
                "Provide the required project, location or client identifier.",
            ));
        }
    }
    if let Some(name) = opt(change, "display_name")? {
        if name.len() > 80 || name.chars().any(char::is_control) {
            return Err(invalid("Display name must be 1–80 characters."));
        }
        connection["displayName"] = json!(name);
    }
    if let Some(prefix) = opt(change, "prefix")? {
        if prefix.len() > 40
            || !prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(invalid(
                "Prefix uses letters, numbers, hyphens or underscores.",
            ));
        }
        connection["prefix"] = json!(prefix);
    }
    if let Some(kind) = opt(change, "compatible_type")? {
        if !matches!(kind, "openai-compatible" | "anthropic-compatible") {
            return Err(invalid("Select openai-compatible or anthropic-compatible."));
        }
        connection["compatibleType"] = json!(kind);
    }
    if let Some(icon) = opt(change, "icon_url")? {
        check_icon_url(icon)?;
        connection["iconUrl"] = json!(icon);
    } else if change.get("icon_url").is_some_and(Value::is_null)
        && let Some(obj) = connection.as_object_mut()
    {
        obj.remove("iconUrl");
    }
    Ok(connection)
}

pub(crate) fn write_secret(directory: &Path, secret: Secret) -> Result<PathBuf> {
    let value = std::str::from_utf8(&secret.0).map_err(|_| invalid("Use a UTF-8 API key."))?;
    if value.trim() != value
        || value.is_empty()
        || value.len() > 65536
        || value.chars().any(char::is_control)
    {
        return Err(invalid(
            "Check the key for whitespace or control characters.",
        ));
    }
    let folder = directory.join("credentials");
    if !folder.try_exists().map_err(|_| NumeraError::storage())? {
        private_files::create_directory(&folder).map_err(|_| NumeraError::storage())?;
    }
    if folder.canonicalize().map_err(|_| NumeraError::storage())? != folder {
        return Err(NumeraError::storage());
    }
    let file = folder.join(format!("{}.key", Uuid::new_v4()));
    #[cfg(windows)]
    let protected = crate::devtools::protect_secret::encrypt_value(value)
        .map_err(|_| NumeraError::storage())?;
    #[cfg(not(windows))]
    let protected = &secret.0;
    private_files::write_new(&file, protected.as_slice()).map_err(|_| NumeraError::storage())?;
    Ok(file)
}

pub(crate) fn bind_secret(connection: &mut Value, file: &Path) -> Result<()> {
    let base = connection["baseUrl"]
        .as_str()
        .ok_or_else(NumeraError::runtime)?;
    let origin = super::validate::url_origin(base)?;
    let method = connection["adapter"].as_str();
    if method == Some("comfyui") {
        return Err(invalid("The local ComfyUI preset uses no service key."));
    }
    let auth = connection["auth"]
        .as_object_mut()
        .ok_or_else(NumeraError::runtime)?;
    if auth.get("type").and_then(Value::as_str) == Some("none") {
        auth.insert("type".into(), json!("bearer"));
    }
    for key in ["apiKey", "secretFile", "secretDpapiFile", "secretEnv"] {
        auth.remove(key);
    }
    auth.insert("origin".into(), json!(origin));
    auth.insert(
        if cfg!(windows) {
            "secretDpapiFile"
        } else {
            "secretFile"
        }
        .into(),
        json!(command_path(file)),
    );
    Ok(())
}

/// A revision binds the proposed change to the current file. A different edit needs a fresh review.
pub fn change(
    root: &Path,
    change: &Value,
    revision: Option<&str>,
    secret: Option<Secret>,
) -> Result<Value> {
    const KEYS: &[&str] = &[
        "action",
        "connection",
        "provider",
        "models",
        "default",
        "enabled",
        "base_url",
        "adapter",
        "project_id",
        "location",
        "client_id",
        "workflow",
        "edit",
        "proxy",
        "display_name",
        "prefix",
        "compatible_type",
        "icon_url",
    ];
    if change
        .as_object()
        .is_none_or(|o| o.keys().any(|key| !KEYS.contains(&key.as_str())))
    {
        return Err(invalid(
            "Remove unknown settings. Supply service keys only in the local credential field.",
        ));
    }
    let id = required(change, "connection")?;
    check_id(id)?;
    let action = required(change, "action")?;
    let directory = config_directory(root).map_err(|e| e.stage("configuration_directory"))?;
    let _lock = settings_lock(&directory).map_err(|e| e.stage("configuration_lock"))?;
    let file = directory.join("router.json");
    let original = read_private(&file, MAX_CONFIG_BYTES)
        .map_err(|e| e.stage("configuration_read"))?
        .ok_or_else(|| invalid("Initialize the managed router first."))?;
    verify(&file, &original)?;
    let mut raw: Value =
        serde_json::from_str(&original).map_err(|_| invalid("The router file cannot be read."))?;
    let digest = sha256(format!("{}\n{}", original, change).as_bytes());
    if revision.is_some_and(|v| v != digest) {
        return Err(NumeraError::new(
            "configuration_changed",
            "This connection changed after review. Reload and review it again.",
        ));
    }
    let existing = &raw["connections"][id];
    if existing.is_null() && action != "save" {
        return Err(invalid("The connection does not exist."));
    }
    if action != "save" && (secret.is_some() || change.as_object().is_none_or(|obj| obj.len() != 2))
    {
        return Err(invalid("Supply only the action and connection name."));
    }
    match action {
        "save" => {
            let next = preset(change, existing)?;
            raw["connections"][id] = next;
            if let Some(default) = change.get("default")
                && default
                    .as_bool()
                    .ok_or_else(|| invalid("Default must be a boolean."))?
            {
                raw["defaultConnection"] = json!(id);
            }
        }
        "remove" => {
            raw["connections"]
                .as_object_mut()
                .ok_or_else(NumeraError::runtime)?
                .remove(id);
        }
        "default" => raw["defaultConnection"] = json!(id),
        "enable" | "disable" => raw["connections"][id]["enabled"] = json!(action == "enable"),
        _ => return Err(invalid("Choose a connection action.")),
    }
    if raw["defaultConnection"] == id
        && (raw["connections"][id].is_null() || raw["connections"][id]["enabled"] == false)
    {
        if action == "default" {
            return Err(invalid(
                "Enable the connection before making it the default.",
            ));
        }
        raw.as_object_mut()
            .ok_or_else(NumeraError::runtime)?
            .remove("defaultConnection");
    }
    let mut text = encode(&file, &raw)?;
    let mut result = json!({"action":action,"connection":id,"revision":digest,"saved":false,
        "provider":raw["connections"][id].get("provider"),"model_count":raw["connections"][id]["configuredModels"].as_array().map_or(0,Vec::len)});
    if revision.is_none() {
        return Ok(result);
    }
    let key = if let Some(secret) = secret {
        let path = write_secret(&directory, secret)?;
        Some(path)
    } else {
        None
    };
    let saved = (|| {
        if let Some(path) = key.as_ref() {
            bind_secret(&mut raw["connections"][id], path)?;
            text = encode(&file, &raw)?;
        }
        atomic_write(&directory, &file, &text, Some(&original))
    })();
    if let Err(error) = saved {
        // A late sync failure can happen after publication. Keep any key referenced by the new file.
        if let Some(path) = key
            && read_private(&file, MAX_CONFIG_BYTES)
                .ok()
                .flatten()
                .as_deref()
                == Some(&original)
        {
            fs::remove_file(path).map_err(|_| NumeraError::storage())?;
        }
        return Err(error);
    }
    result["saved"] = json!(true);
    Ok(result)
}

pub fn is_managed(config: &Config, root: &Path) -> bool {
    config
        .file
        .canonicalize()
        .is_ok_and(|file| file == path(root))
}

pub fn validate_provider(connection: &Compat) -> Result<()> {
    let provider = connection["provider"]
        .as_str()
        .ok_or_else(|| invalid("Select a provider for this generator."))?;
    let info = catalog::get()?.provider(provider)?;
    if info.base.is_none()
        || info.base.as_deref() != connection["baseUrl"].as_str()
        || matches!(provider, "fal" | "comfyui")
        || connection.get("gateway").is_some()
        || connection.get("workflow").is_some()
        || ["query", "paths"]
            .iter()
            .any(|key| connection[*key].as_object().is_some_and(|o| !o.is_empty()))
    {
        return Err(invalid(
            "Use the documented origin and request paths for this provider.",
        ));
    }
    let auth = &connection["auth"];
    match info.credential.as_deref() {
        Some("none") => {}
        Some("gflow") if provider == "flow" && auth["type"] == "none" => {}
        Some("bearer") if auth["type"] == "bearer" => {}
        Some("key") if auth["type"] == "key" => {}
        Some("cookie") if auth["type"] == "cookie" => {}
        Some(h) if auth["type"] == "header" && auth["header"] == h => {}
        _ => {
            return Err(invalid(
                "The selected credentials do not match this provider.",
            ));
        }
    }
    let models = connection["configuredModels"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or_else(|| invalid("Choose at least one model."))?;
    for entry in models {
        let id = entry["id"]
            .as_str()
            .ok_or_else(|| invalid("Check the model ID."))?;
        let row = catalog::get()?.model(provider, id)?;
        let declaration = &connection["modelOverrides"][id];
        if provider == "replicate"
            && row.engine == "catalog"
            && super::replicate::legacy(row, declaration)?
        {
            continue;
        }
        let modes = declaration["modes"]
            .as_array()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("Select an input mode."))?;
        for mode in modes {
            row.require(
                mode.as_str()
                    .ok_or_else(|| invalid("Check the selected mode."))?,
            )?;
        }
        if declaration.get("falContract").is_some()
            || declaration["outputTypes"].to_serde()? != json!(row.outputs())
        {
            return Err(invalid(
                "The selected model does not provide those outputs.",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod branch_tests {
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
        let mut bearer_conn =
            json!({"baseUrl":"https://api.openai.com/v1","auth":{"type":"bearer"}});
        assert!(bind_secret(&mut bearer_conn, &written).is_ok());

        // preset clauses
        let prev = json!({"provider":"openai","baseUrl":"https://api.openai.com/v1","adapter":"generator"});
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
}
