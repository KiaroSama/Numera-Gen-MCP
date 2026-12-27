//! Regression and provenance verification tests for Studio provider icons.
use super::*;
use serde_json::{Value, json};

#[test]
fn all_catalog_providers_manifest_and_aliases_verify() {
    let catalog = crate::router::catalog::get().unwrap();
    assert_eq!(catalog.providers.len(), 45);
    for provider in &catalog.providers {
        let item = asset(&provider.id).unwrap_or_else(|| {
            panic!("missing icon for provider {}", provider.id);
        });
        assert!(!item.bytes.is_empty(), "empty icon for {}", provider.id);
        if item.content_type.starts_with("image/svg+xml") {
            let svg = std::str::from_utf8(item.bytes).unwrap();
            assert!(svg.contains("<svg"), "invalid SVG for {}", provider.id);
            let low = svg.to_ascii_lowercase();
            assert!(!low.contains("<script"));
            assert!(!low.contains("onerror="));
            assert!(!low.contains("onload="));
        } else {
            assert!(
                item.bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
                "invalid PNG for {}",
                provider.id
            );
        }
    }

    // Verify manifest checksums, MIME types, and exact asset coverage.
    let manifest_raw = include_str!("provider_icons/manifest.json");
    let manifest: Value = serde_json::from_str(manifest_raw).unwrap();
    let entries = manifest["assets"].as_array().unwrap();
    assert_eq!(entries.len(), ASSETS.len());
    for entry in entries {
        let fn_name = entry["filename"].as_str().unwrap();
        let a = asset_by_filename(fn_name).unwrap_or_else(|| {
            panic!("manifest file {fn_name} missing from embedded ASSETS");
        });
        assert_eq!(entry["mime_type"].as_str().unwrap(), a.content_type);
        let actual_sha = crate::compat::hash::sha256(a.bytes);
        assert_eq!(
            entry["sha256"].as_str().unwrap(),
            actual_sha,
            "SHA-256 mismatch for {fn_name}"
        );
        assert_eq!(entry["bytes"].as_u64().unwrap() as usize, a.bytes.len());
    }

    // Strict filename/extension matching rejects mismatched extensions and unknowns.
    assert!(asset_by_filename("openai.svg").is_some());
    assert!(asset_by_filename("openai.png").is_none());
    assert!(asset_by_filename("fal.png").is_some());
    assert!(asset_by_filename("fal.svg").is_none());
    assert!(asset_by_filename("generic.svg").is_some());
    assert!(asset_by_filename("missing.png").is_none());

    // Unknown providers fall back to neutral "generic", NEVER "openai".
    assert_eq!(canonical_id("nonexistent-xyz"), "generic");
    assert!(asset("nonexistent-xyz").is_none());
    assert!(asset("generic").is_some());
    assert!(
        badge("nonexistent-xyz", "md", "Unknown")
            .into_string()
            .contains("generic.svg?v=")
    );

    // Midjourney V26-001 regression: paired dark (#f8fafc) and light (#18181b) SVGs.
    let mj_html = badge("midjourney", "md", "Midjourney").into_string();
    assert!(mj_html.contains("midjourney-dark.svg?v="));
    assert!(mj_html.contains("midjourney-light.svg?v="));
    assert!(!mj_html.contains("data-light-bg=\"1\""));
    let mj_dark =
        std::str::from_utf8(asset_by_filename("midjourney-dark.svg").unwrap().bytes).unwrap();
    let mj_light =
        std::str::from_utf8(asset_by_filename("midjourney-light.svg").unwrap().bytes).unwrap();
    assert!(mj_dark.contains("fill=\"#f8fafc\"") && !mj_dark.contains("fill=\"#18181b\""));
    assert!(mj_light.contains("fill=\"#18181b\"") && !mj_light.contains("fill=\"#f8fafc\""));

    // Paired Luma/Runway and backdrop flags.
    let runway_html = badge("runway", "md", "Runway").into_string();
    assert!(runway_html.contains("runway-dark.png?v="));
    assert!(runway_html.contains("runway-light.png?v="));
    assert!(
        badge("pika", "md", "Pika")
            .into_string()
            .contains("data-light-bg=\"1\"")
    );
    assert!(
        badge("pollinations", "md", "Pollinations")
            .into_string()
            .contains("data-dark-light-bg=\"1\"")
    );
    assert!(!is_monochrome("fal"));

    // Custom iconUrl honored when valid; falls back to generic when invalid.
    let custom = RouteBrand {
        provider_id: "generic".into(),
        custom_icon_url: Some("https://cdn.example.com/icon.png".into()),
        developer_id: None,
    };
    assert!(
        route_badge(&custom, "md", "Custom")
            .into_string()
            .contains("https://cdn.example.com/icon.png")
    );
    let bad_custom = RouteBrand {
        provider_id: "generic".into(),
        custom_icon_url: Some("javascript:alert(1)".into()),
        developer_id: None,
    };
    assert!(
        route_badge(&bad_custom, "md", "Bad")
            .into_string()
            .contains("generic.svg?v=")
    );

    // All aliases map cleanly.
    for (alias, canon) in [
        ("flux", "bfl"),
        ("black-forest-labs", "bfl"),
        ("cloudflare-relay", "cloudflare"),
        ("fal-queue", "fal"),
        ("gemini", "google"),
        ("luma-dark", "luma"),
        ("luma-light", "luma"),
        ("hailuo", "minimax"),
        ("openai-images", "openai"),
        ("openrouter-images", "openrouter"),
        ("wan", "qwen"),
        ("dashscope", "qwen"),
        ("relayfast", "relay-fast"),
        ("runway-dark", "runway"),
        ("runway-light", "runway"),
        ("topazlabs", "topaz"),
        ("grok", "xai"),
    ] {
        assert!(asset(alias).is_some(), "missing alias asset {alias}");
        assert_eq!(canonical_id(alias), canon, "bad canonical id for {alias}");
    }

    // Serving provider beats model developer prefix.
    let rep_conn = json!({"provider": "replicate", "adapter": "generator", "baseUrl": "https://api.replicate.com/v1"});
    let b = brand::resolve_route_brand(Some(&rep_conn), None, "black-forest-labs/flux-2-pro");
    assert_eq!(b.provider_id, "replicate");
    assert!(
        route_badge(&b, "sm", "Replicate")
            .into_string()
            .contains("replicate.png?v=")
    );
}
