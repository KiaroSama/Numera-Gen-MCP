//! fal endpoint rules from OmniRoute d0bc2234. See THIRD_PARTY_NOTICES.md.
#![forbid(unsafe_code)]

const ALIASES: &[(&str, &str)] = &[
    ("flux-2-max", "fal-ai/flux-2-max"),
    ("flux-2-pro", "fal-ai/flux-2-pro"),
    ("flux-2-flex", "fal-ai/flux-2-flex"),
    ("flux-pro/v1.1", "fal-ai/flux-pro/v1.1"),
    ("flux-pro/v1.1-ultra", "fal-ai/flux-pro/v1.1-ultra"),
    ("flux/dev", "fal-ai/flux/dev"),
    ("flux/schnell", "fal-ai/flux/schnell"),
    ("ideogram/v3", "fal-ai/ideogram/v3"),
    ("bria/text-to-image/3.2", "fal-ai/bria/text-to-image/3.2"),
    (
        "bytedance/seedream/v4.5/text-to-image",
        "fal-ai/bytedance/seedream/v4.5/text-to-image",
    ),
    (
        "bytedance/dreamina/v3.1/text-to-image",
        "fal-ai/bytedance/dreamina/v3.1/text-to-image",
    ),
    (
        "recraft/v4/pro/text-to-image",
        "fal-ai/recraft/v4/pro/text-to-image",
    ),
    (
        "recraft/v4/text-to-image",
        "fal-ai/recraft/v4/text-to-image",
    ),
    (
        "stable-diffusion-v35-medium",
        "fal-ai/stable-diffusion-v35-medium",
    ),
    ("nano-banana-pro", "fal-ai/nano-banana-pro"),
    ("nano-banana-2", "fal-ai/nano-banana-2"),
    ("veo3.1/lite", "fal-ai/veo3.1/lite"),
    ("ace-step", "fal-ai/ace-step"),
];

const OWNERS: &[&str] = &[
    "fal-ai",
    "alibaba",
    "argil",
    "blackforestlabs",
    "bria",
    "bytedance",
    "cassetteai",
    "clarityai",
    "creatify",
    "decart",
    "elevenlabs",
    "google",
    "lightricks",
    "luma",
    "meta",
    "minimax",
    "mirage-api",
    "mirelo-ai",
    "moonvalley",
    "nvidia",
    "pixelcut",
    "sonilo",
    "topaz",
    "veed",
    "wan",
    "xai",
];

fn alias(value: &str) -> Option<&'static str> {
    ALIASES
        .iter()
        .find_map(|&(id, path)| (id == value).then_some(path))
}

pub fn fal_model_path(resolved_model: String) -> Result<String, String> {
    let owner = resolved_model.split('/').next().unwrap_or_default();
    Ok(if OWNERS.contains(&owner) {
        resolved_model
    } else {
        format!("fal-ai/{resolved_model}")
    })
}

pub fn is_legacy_fal_endpoint(value: String) -> Result<bool, String> {
    // The original lookup uses JS `in`. These inherited keys never pass endpoint validation.
    Ok(ALIASES
        .iter()
        .any(|&(id, path)| value == id || value == path)
        || inherited(&value))
}

// Model the JS object type used for the alias lookup. Plain prototype members
// and the legacy double-underscore accessors have different property names.
// https://tc39.es/ecma262/#sec-properties-of-the-object-prototype-object
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum ObjectMember {
    Constructor,
    ToString,
    ValueOf,
    ToLocaleString,
    HasOwnProperty,
    IsPrototypeOf,
    PropertyIsEnumerable,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum LegacyAccessor {
    DefineGetter,
    DefineSetter,
    LookupGetter,
    LookupSetter,
    Proto,
}

fn inherited(value: &str) -> bool {
    use serde::{
        Deserialize,
        de::value::{Error, StrDeserializer},
    };
    if let Some(name) = value.strip_prefix("__").and_then(|s| s.strip_suffix("__")) {
        LegacyAccessor::deserialize(StrDeserializer::<Error>::new(name)).is_ok()
    } else {
        ObjectMember::deserialize(StrDeserializer::<Error>::new(value)).is_ok()
    }
}

fn id_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

pub fn canonical_fal_endpoint(value: String) -> Result<String, String> {
    let endpoint = alias(&value).map_or(value, str::to_owned);
    let valid = endpoint.len() <= 300
        && endpoint.contains('/')
        && endpoint.split('/').enumerate().all(|(i, part)| {
            !matches!(part, "" | "." | "..")
                && part.bytes().all(|b| id_byte(b) || (i > 0 && b == b'.'))
        });
    if valid {
        Ok(endpoint)
    } else {
        Err("A fal endpoint must be an owner/app[/subpath] ID".into())
    }
}

pub fn fal_selection_endpoint(value: String) -> Result<String, String> {
    // An inherited JS value isn't a string and cannot identify a provider route.
    if inherited(&value) {
        return Err("A fal endpoint must be an owner/app[/subpath] ID".into());
    }
    if let Some(path) = alias(&value) {
        return Ok(path.to_owned());
    }
    canonical_fal_endpoint(if value.starts_with("openai/") {
        value
    } else {
        fal_model_path(value)?
    })
}

pub fn fal_edit_endpoint(value: String) -> Result<String, String> {
    if inherited(&value) {
        return Err("TypeError: endpoint.endsWith is not a function".into());
    }
    let endpoint = fal_selection_endpoint(value)?;
    if let Some(root) = endpoint.strip_suffix("/text-to-image") {
        return Ok(format!("{root}/edit"));
    }
    if matches!(
        endpoint.as_str(),
        "fal-ai/flux-2-max" | "fal-ai/flux-2-pro" | "fal-ai/flux-2-flex"
    ) {
        return Ok(format!("{endpoint}/edit"));
    }
    Ok(endpoint)
}

pub fn fal_realtime_path(definition: serde_json::Value) -> Result<Option<String>, String> {
    if definition.is_null() {
        return Err("TypeError: Cannot read properties of null (reading 'openapi')".into());
    }
    let api = definition
        .get("openapi")
        .ok_or("TypeError: Cannot read properties of undefined (reading 'x-fal-realtime')")?;
    if api.is_null() {
        return Err("TypeError: Cannot read properties of null (reading 'x-fal-realtime')".into());
    }
    let id = definition["endpoint_id"].as_str();
    let Some(path) = api["x-fal-realtime"]["path"]
        .as_str()
        .or_else(|| (id == Some("fal-ai/fast-lcm-diffusion")).then_some("/realtime"))
    else {
        return Ok(None);
    };
    if path.len() < 2
        || !path.starts_with('/')
        || path.contains("//")
        || !path.bytes().all(|b| id_byte(b) || b == b'/')
    {
        return Err("Invalid documented fal realtime path".into());
    }
    let endpoint = match id {
        Some(id) => canonical_fal_endpoint(id.to_owned())?,
        None if definition.get("endpoint_id").is_none_or(|v| v.is_null()) => {
            let kind = if definition.get("endpoint_id").is_some() {
                "null"
            } else {
                "undefined"
            };
            return Err(format!(
                "TypeError: Cannot read properties of {kind} (reading 'length')"
            ));
        }
        None => return Err("A fal endpoint must be an owner/app[/subpath] ID".into()),
    };
    Ok(Some(format!("{endpoint}{path}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_publishers_and_distinguishes_edits() -> Result<(), String> {
        assert_eq!(
            fal_selection_endpoint("bytedance/example".into())?,
            "bytedance/example"
        );
        assert_eq!(
            fal_edit_endpoint("flux-2-flex".into())?,
            "fal-ai/flux-2-flex/edit"
        );
        assert_eq!(
            fal_edit_endpoint("bria/sample/text-to-image".into())?,
            "bria/sample/edit"
        );
        assert_eq!(
            fal_edit_endpoint("openai/image/edit".into())?,
            "openai/image/edit"
        );
        assert!(canonical_fal_endpoint("owner/../app".into()).is_err());
        assert!(canonical_fal_endpoint(format!("owner/{}", "x".repeat(295))).is_err());
        Ok(())
    }

    #[test]
    fn reserved_properties_never_become_routes() -> Result<(), String> {
        assert!(is_legacy_fal_endpoint("constructor".into())?);
        assert!(fal_selection_endpoint("__proto__".into()).is_err());
        assert!(fal_edit_endpoint("toString".into()).is_err());
        assert!(!is_legacy_fal_endpoint("proto".into())?);
        assert_eq!(
            fal_selection_endpoint("constructor/v2".into())?,
            "fal-ai/constructor/v2"
        );
        Ok(())
    }

    #[test]
    fn realtime_requires_documented_path() -> Result<(), String> {
        let definition = serde_json::json!({"endpoint_id":"owner/app","openapi":{}});
        assert_eq!(fal_realtime_path(definition.clone())?, None);
        let mut custom = definition;
        custom["openapi"]["x-fal-realtime"] = serde_json::json!({"path":"/rt"});
        assert_eq!(
            fal_realtime_path(custom.clone())?.as_deref(),
            Some("owner/app/rt")
        );
        custom["openapi"]["x-fal-realtime"]["path"] = "//remote".into();
        assert!(fal_realtime_path(custom).is_err());
        Ok(())
    }
}
