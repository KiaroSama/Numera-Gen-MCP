use super::{invalid, js_trim};
use crate::compat::{
    js_schema::Schema,
    value::{Value, json},
};
use crate::error::Result;
use std::{collections::HashSet, path::Path, sync::OnceLock};
use url::Url;

static ADVANCED: OnceLock<std::result::Result<serde_json::Value, crate::error::NumeraError>> =
    OnceLock::new();
static SIMPLE: OnceLock<std::result::Result<serde_json::Value, crate::error::NumeraError>> =
    OnceLock::new();

/// Validates an optional user-supplied provider icon URL: strict public HTTPS only.
pub fn check_icon_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.chars().any(char::is_control)
        || trimmed.contains(' ')
    {
        return Err(invalid("Enter a valid public HTTPS icon URL."));
    }
    let u = Url::parse(trimmed).map_err(|_| invalid("Enter a valid HTTPS icon URL."))?;
    let host = u
        .host_str()
        .ok_or_else(|| invalid("Icon URL must include a hostname."))?;
    let lower = host.to_ascii_lowercase();
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
        || lower == "localhost"
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return Err(invalid("Icon URL must use a public HTTPS address."));
    }
    if let Ok(ip) = host
        .trim_matches(|c| c == '[' || c == ']')
        .parse::<std::net::IpAddr>()
    {
        let blocked = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
                    || v4.is_multicast()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || v6.is_unique_local()
                    || v6.is_unicast_link_local()
            }
        };
        if blocked {
            return Err(invalid(
                "Icon URL cannot point to a private or loopback IP.",
            ));
        }
    }
    Ok(())
}

pub(crate) fn default_and_validate(value: &mut Value, simple: bool) -> Result<()> {
    let cached = if simple { &SIMPLE } else { &ADVANCED };
    let schema = cached
        .get_or_init(|| {
            let text = if simple {
                include_str!("../../schemas/simple-config.schema.json")
            } else {
                include_str!("../../schemas/config.schema.json")
            };
            let schema: serde_json::Value = serde_json::from_str(text)
                .map_err(|_| invalid("Invalid bundled config schema."))?;
            Schema::compile(&schema)?;
            Ok(schema)
        })
        .as_ref()
        .map_err(Clone::clone)?;
    if !simple && value.is_object() && value.get("files").is_none() {
        value["files"] = json!({});
    }
    let mut authoritative = value.to_js();
    let result = Schema::compile(schema)?.default_and_validate(&mut authoritative);
    *value = Value::from_js(&authoritative);
    result.map_err(|_| {
        invalid(if simple {
            "Simple configuration requires api_endpoint, api_key and models with id/name."
        } else {
            "Configuration does not match schemaVersion 1. Check the generated JSON Schema."
        })
    })
}

/// Refresh only the prior canonical catalog-generated declaration, in memory.
fn refresh_deepinfra_p_image_edit(connection: &mut Value) -> Result<()> {
    if connection["adapter"] != "generator"
        || connection["provider"] != "deepinfra"
        || connection["baseUrl"] != "https://api.deepinfra.com/v1"
    {
        return Ok(());
    }
    let Some(entry) = connection
        .get_mut("modelOverrides")
        .and_then(|models| models.get_mut("PrunaAI/p-image-Edit"))
    else {
        return Ok(());
    };
    if entry["evidence"] == "https://docs.deepinfra.com/apis/image-generation"
        && entry.get("falContract").is_none()
        && entry["modes"].to_serde()? == serde_json::json!(["text-to-image"])
        && entry["outputTypes"].to_serde()? == serde_json::json!(["image"])
    {
        entry["modes"] = json!(["image-to-image"]);
    }
    Ok(())
}

pub(crate) fn cross_validate(config: &mut Value, timeout: Option<&str>) -> Result<()> {
    let connections = config["connections"]
        .as_object_mut()
        .ok_or_else(|| invalid("Invalid connections."))?;
    for connection in connections.values_mut() {
        let auth = &connection["auth"];
        if auth["apiKey"].as_utf16().is_some_and(|key| {
            super::js_trim_utf16(key).is_empty() || key.iter().any(|u| matches!(*u, 0 | 10 | 13))
        }) {
            return Err(invalid(
                "Inline credential must be nonempty and cannot contain control characters.",
            ));
        }
        let mut ids = HashSet::new();
        if connection["configuredModels"]
            .as_array()
            .is_some_and(|models| {
                models
                    .iter()
                    .any(|m| !ids.insert(m["id"].as_utf16().unwrap_or(&[]).to_vec()))
            })
        {
            return Err(invalid("Configured model IDs must be unique."));
        }
        if let Some(proxy) = connection.get("proxy") {
            crate::router::proxy_binding(proxy)?;
            let url = Url::parse(&String::from_utf16_lossy(
                proxy["url"]
                    .as_utf16()
                    .ok_or_else(|| invalid("Invalid proxy URL."))?,
            ))
            .map_err(|_| invalid("Invalid proxy URL."))?;
            let is_relay = proxy["type"].as_str() == Some("cloudflare-relay");
            let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
            if !["http", "https"].contains(&url.scheme())
                || (is_relay && url.scheme() != "https" && !loopback)
                || !url.username().is_empty()
                || url.password().is_some_and(|p| !p.is_empty())
                || url.query().is_some_and(|q| !q.is_empty())
                || url.fragment().is_some_and(|f| !f.is_empty())
            {
                return Err(invalid(
                    "Proxy URL must not contain credentials, query or fragments; Cloudflare Relay requires HTTPS (or loopback HTTP for tests).",
                ));
            }
            let secret_sources = ["secretEnv", "secretFile", "secretDpapiFile"]
                .iter()
                .filter(|field| proxy[**field].as_utf16().is_some_and(|v| !v.is_empty()))
                .count();
            if is_relay && secret_sources != 1 {
                return Err(invalid(
                    "Cloudflare Relay requires exactly one secret source (secretEnv, secretFile, or secretDpapiFile).",
                ));
            }
            if !is_relay && secret_sources > 1 {
                return Err(invalid("Select at most one proxy secret source."));
            }
        }
        validate_base(connection)?;
        if let Some(origin) = auth["origin"].as_utf16().filter(|v| !v.is_empty())
            && url_origin(&String::from_utf16_lossy(origin))?
                != url_origin(&String::from_utf16_lossy(
                    connection["baseUrl"]
                        .as_utf16()
                        .ok_or_else(|| invalid("Invalid API base URL."))?,
                ))?
        {
            return Err(invalid("Credential destination origin mismatch."));
        }
        if auth["type"] != "none"
            && ["apiKey", "secretEnv", "secretFile", "secretDpapiFile"]
                .iter()
                .filter(|field| auth[**field].as_utf16().is_some_and(|v| !v.is_empty()))
                .count()
                != 1
        {
            return Err(invalid(
                "Select exactly one secret source per authenticated connection.",
            ));
        }
        if auth["type"] == "header" {
            let header = auth["header"].as_str().unwrap_or("");
            if header.is_empty()
                || !header
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || ["host", "content-length", "cookie"]
                    .contains(&header.to_ascii_lowercase().as_str())
            {
                return Err(invalid("Invalid authentication header."));
            }
        }
        if let Some(edit) = connection.get("edit") {
            let multipart = edit["mode"] == "multipart";
            let encoding = edit["encoding"].as_str().unwrap_or("");
            if (multipart && !["image", "image[]"].contains(&encoding))
                || (!multipart && encoding == "image[]")
                || (!multipart
                    && encoding == "image"
                    && edit["maxReferences"].as_u64().unwrap_or(0) > 1)
            {
                return Err(invalid(
                    "Edit mode, encoding and reference capacity are incompatible.",
                ));
            }
        }
        super::replicate::refresh(connection)?;
        refresh_deepinfra_p_image_edit(connection)?;
        super::media::validate_connection(connection)?;
        if let Some(timeout) = timeout {
            let n = js_number(timeout).ok_or_else(|| invalid("Invalid request timeout."))?;
            if n.fract() != 0.0 || !(1.0..=3600000.0).contains(&n) {
                return Err(invalid("Invalid request timeout."));
            }
            connection["requestTimeoutMs"] = json!(n as u64);
        }
    }
    let mut paths = vec![
        &config["outputDir"],
        &config["stateDir"],
        &config["logging"]["directory"],
    ];
    if let Some(roots) = config["files"]["allowedInputRoots"].as_array() {
        paths.extend(roots);
    }
    if paths
        .iter()
        .any(|v| v.as_str().is_none_or(|path| !absolute(Path::new(path))))
    {
        return Err(invalid("Storage and input roots must be absolute paths."));
    }
    if config["defaultConnection"].is_string() && config["defaultConnection"].as_str().is_none() {
        return Err(invalid("Default connection does not exist."));
    }
    if let Some(name) = config["defaultConnection"]
        .as_str()
        .filter(|s| !s.is_empty())
        && config["connections"].get(name).is_none()
    {
        return Err(invalid("Default connection does not exist."));
    }
    Ok(())
}

fn validate_base(connection: &Value) -> Result<()> {
    let base = String::from_utf16_lossy(
        connection["baseUrl"]
            .as_utf16()
            .ok_or_else(|| invalid("Invalid API base URL."))?,
    );
    let url = Url::parse(&base).map_err(|_| invalid("Invalid API base URL."))?;
    let lower = base.to_ascii_lowercase();
    if !["http", "https"].contains(&url.scheme())
        || !url.username().is_empty()
        || url.password().is_some_and(|p| !p.is_empty())
        || url.query().is_some_and(|q| !q.is_empty())
        || url.fragment().is_some_and(|f| !f.is_empty())
        || ["%2e", "%2f", "%5c"].iter().any(|s| lower.contains(s))
        || base.split('/').any(|part| part == "..")
    {
        return Err(invalid(
            "API base must not contain credentials, query, fragments or traversal.",
        ));
    }
    let path = url.path().strip_suffix('/').unwrap_or(url.path());
    if [
        "generations",
        "edits",
        "generateContent",
        "responses",
        "interactions",
        "images",
        "chat/completions",
    ]
    .iter()
    .any(|endpoint| path.ends_with(&format!("/{endpoint}")))
    {
        return Err(invalid("Supply an API prefix, not a full endpoint URL."));
    }
    if connection["baseUrlMode"] == "origin" && url.path() != "/" {
        return Err(invalid("Origin mode requires an origin without a path."));
    }
    if let Some(query) = connection["query"].as_object() {
        for key in query.keys() {
            let lower: Vec<u16> = key
                .as_utf16()
                .iter()
                .map(|u| if (65..=90).contains(u) { *u + 32 } else { *u })
                .collect();
            if key != "pageToken"
                && ["key", "token", "secret", "auth", "signature"]
                    .iter()
                    .any(|s| {
                        lower
                            .windows(s.len())
                            .any(|w| w.iter().copied().eq(s.encode_utf16()))
                    })
            {
                return Err(invalid("Credentials must not be query parameters."));
            }
        }
    }
    Ok(())
}

pub(crate) fn url_origin(value: &str) -> Result<String> {
    let url = Url::parse(value).map_err(|_| invalid("Invalid destination URL."))?;
    Ok(url.origin().ascii_serialization())
}

pub(crate) fn absolute(path: &Path) -> bool {
    #[cfg(windows)]
    {
        let s = path.as_os_str().to_string_lossy();
        s.starts_with(['/', '\\'])
            || (s.as_bytes().get(1) == Some(&b':')
                && s.as_bytes().get(2).is_some_and(|b| b"/\\".contains(b)))
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}

pub(crate) fn js_number(text: &str) -> Option<f64> {
    let text = js_trim(text);
    if text.is_empty() {
        return Some(0.0);
    }
    let radix = if text.starts_with("0x") || text.starts_with("0X") {
        Some(16)
    } else if text.starts_with("0o") || text.starts_with("0O") {
        Some(8)
    } else if text.starts_with("0b") || text.starts_with("0B") {
        Some(2)
    } else {
        None
    };
    if let Some(radix) = radix {
        let digits = &text[2..];
        if digits.is_empty() {
            return None;
        }
        let mut value = 0.0;
        for c in digits.chars() {
            value = value * f64::from(radix) + f64::from(c.to_digit(radix)?);
        }
        return value.is_finite().then_some(value);
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-eE.".contains(&b))
    {
        return None;
    }
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod icon_url_tests {
    use super::check_icon_url;

    #[test]
    fn validates_public_https_icon_urls_and_blocks_private_targets() {
        assert!(check_icon_url("https://cdn.example.com/icons/model.png").is_ok());
        assert!(check_icon_url("  https://icons.example.org/a.svg  ").is_ok());
        assert!(check_icon_url("https://8.8.8.8/icon.png").is_ok());
        assert!(check_icon_url("https://[2606:4700:4700::1111]/icon.png").is_ok());

        for bad in [
            "",
            "   ",
            "https://cdn.example.com/has space.png",
            "https://cdn.example.com/\n.png",
            "not a url",
            "http://cdn.example.com/icon.png",
            "https://user:pass@cdn.example.com/icon.png",
            "https://cdn.example.com/icon.png#frag",
            "https://localhost/icon.png",
            "https://service.local/icon.png",
            "https://api.internal/icon.png",
            "https://127.0.0.1/icon.png",
            "https://10.0.0.1/icon.png",
            "https://192.168.1.1/icon.png",
            "https://169.254.169.254/icon.png",
            "https://0.0.0.0/icon.png",
            "https://224.0.0.1/icon.png",
            "https://[::1]/icon.png",
            "https://[::]/icon.png",
            "https://[fc00::1]/icon.png",
            "https://[fe80::1]/icon.png",
            "https://[ff02::1]/icon.png",
        ] {
            assert!(check_icon_url(bad).is_err(), "expected error for {bad:?}");
        }
        let too_long = format!("https://cdn.example.com/{}", "a".repeat(600));
        assert!(check_icon_url(&too_long).is_err());
    }
}

#[cfg(test)]
mod deepinfra_p_image_edit_tests {
    use super::*;

    #[test]
    fn generated_p_image_edit_modes_refresh_without_mutating_other_declarations() {
        let id = "PrunaAI/p-image-Edit";
        let original = json!({
            "adapter":"generator","provider":"deepinfra",
            "baseUrl":"https://api.deepinfra.com/v1",
            "auth":{"type":"bearer"},
            "configuredModels":[{"id":id}],
            "modelOverrides":{
                (id):{"modes":["text-to-image"],"outputTypes":["image"],
                    "evidence":"https://docs.deepinfra.com/apis/image-generation",
                    "defaults":{"custom":42}},
                "PrunaAI/p-image":{"modes":["text-to-image"],"outputTypes":["image"]}
            }
        });
        let mut current = original.clone();
        refresh_deepinfra_p_image_edit(&mut current).unwrap();
        assert_eq!(
            current["modelOverrides"][id]["modes"],
            json!(["image-to-image"])
        );
        assert_eq!(
            current["modelOverrides"][id]["defaults"],
            original["modelOverrides"][id]["defaults"]
        );
        assert_eq!(
            current["modelOverrides"]["PrunaAI/p-image"],
            original["modelOverrides"]["PrunaAI/p-image"]
        );
        assert!(super::super::managed::validate_provider(&current).is_ok());
        let once = current.clone();
        refresh_deepinfra_p_image_edit(&mut current).unwrap();
        assert_eq!(current, once);
        for (key, value) in [
            ("evidence", json!("https://example.invalid")),
            ("modes", json!(["text-to-image","image-to-image"])),
            ("outputTypes", json!(["video"])),
            ("falContract", json!({})),
        ] {
            let mut custom = original.clone();
            custom["modelOverrides"][id][key] = value;
            let before = custom.clone();
            refresh_deepinfra_p_image_edit(&mut custom).unwrap();
            assert_eq!(custom, before);
        }
        let mut custom = original.clone();
        custom["provider"] = json!("custom");
        let before = custom.clone();
        refresh_deepinfra_p_image_edit(&mut custom).unwrap();
        assert_eq!(custom, before);
        let mut custom = original.clone();
        custom["adapter"] = json!("openai-images");
        let before = custom.clone();
        refresh_deepinfra_p_image_edit(&mut custom).unwrap();
        assert_eq!(custom, before);
        let mut absent = json!({
            "provider":"deepinfra","adapter":"generator",
            "baseUrl":"https://api.deepinfra.com/v1"
        });
        let before = absent.clone();
        refresh_deepinfra_p_image_edit(&mut absent).unwrap();
        assert_eq!(absent, before);
    }
}
