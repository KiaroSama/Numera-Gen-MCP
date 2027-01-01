//! Deterministic serving-provider brand resolution.
//! Distinguishes the serving gateway/connection from the upstream model developer
//! and falls back to `"generic"` whenever identity cannot be proven.
use crate::router::catalog;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteBrand {
    /// Canonical serving provider ID (`"generic"` when unknown or custom without a catalog match).
    pub provider_id: String,
    /// Validated HTTPS custom icon URL configured on the connection or persisted on a receipt.
    pub custom_icon_url: Option<String>,
    /// Optional model developer ID derived from model prefix, solely for secondary metadata.
    pub developer_id: Option<String>,
}

/// Normalize a known catalog provider or alias to its canonical ID; returns `None` for unknowns.
pub fn known_provider_id(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "adobe" => Some("adobe"),
        "bfl" | "flux" | "black-forest-labs" => Some("bfl"),
        "civitai" => Some("civitai"),
        "civitai-red" => Some("civitai-red"),
        "cloudflare" | "cloudflare-relay" => Some("cloudflare"),
        "comfyui" => Some("comfyui"),
        "deepinfra" => Some("deepinfra"),
        "elevenlabs" => Some("elevenlabs"),
        "fal" | "fal-queue" => Some("fal"),
        "fireworks" => Some("fireworks"),
        "flow" => Some("flow"),
        "google" | "gemini" => Some("google"),
        "higgsfield" => Some("higgsfield"),
        "huggingface" => Some("huggingface"),
        "ideogram" => Some("ideogram"),
        "kling" => Some("kling"),
        "lovart" => Some("lovart"),
        "luma" | "luma-dark" | "luma-light" => Some("luma"),
        "luma-agents" => Some("luma-agents"),
        "meshy" => Some("meshy"),
        "meta" => Some("meta"),
        "midjourney" => Some("midjourney"),
        "minimax" | "hailuo" => Some("minimax"),
        "nebius" => Some("nebius"),
        "novelai" => Some("novelai"),
        "openai" | "openai-images" => Some("openai"),
        "openrouter" | "openrouter-images" => Some("openrouter"),
        "pika" => Some("pika"),
        "pixai" => Some("pixai"),
        "pollinations" => Some("pollinations"),
        "qwen" | "wan" | "dashscope" => Some("qwen"),
        "recraft" => Some("recraft"),
        "relay-fast" | "relayfast" => Some("relay-fast"),
        "replicate" => Some("replicate"),
        "runway" | "runway-dark" | "runway-light" => Some("runway"),
        "stability" => Some("stability"),
        "suno" => Some("suno"),
        "surplus" => Some("surplus"),
        "together" => Some("together"),
        "topaz" | "topazlabs" => Some("topaz"),
        "tripo" => Some("tripo"),
        "udio" => Some("udio"),
        "uncensored" => Some("uncensored"),
        "venice" => Some("venice"),
        "vertex" => Some("vertex"),
        "vidu" => Some("vidu"),
        "xai" | "grok" => Some("xai"),
        _ => None,
    }
}

/// Match a connection `baseUrl` host against known provider API endpoints.
pub fn provider_from_base_url(base_url: &str) -> Option<&'static str> {
    let parsed = url::Url::parse(base_url.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let matched = match host.as_str() {
        "firefly-api.adobe.io" => "adobe",
        "api.bfl.ai" => "bfl",
        "orchestration.civitai.com" | "civitai.com" => "civitai",
        "civitai.red" => "civitai-red",
        "api.deepinfra.com" => "deepinfra",
        "api.elevenlabs.io" => "elevenlabs",
        "queue.fal.run" | "fal.run" => "fal",
        "api.fireworks.ai" => "fireworks",
        "aiplatform.googleapis.com" => "vertex",
        "labs.google" | "flow.google.com" => "flow",
        "generativelanguage.googleapis.com" => "google",
        "api.higgsfield.ai" => "higgsfield",
        "router.huggingface.co" => "huggingface",
        "api.ideogram.ai" => "ideogram",
        "api-singapore.klingai.com" | "api.klingai.com" => "kling",
        "www.lovart.ai" | "lovart.ai" => "lovart",
        "api.lumalabs.ai" => "luma",
        "agents.lumalabs.ai" => "luma-agents",
        "api.meshy.ai" => "meshy",
        "api.meta.ai" => "meta",
        "www.midjourney.com" | "midjourney.com" => "midjourney",
        "api.minimax.io" => "minimax",
        "api.studio.nebius.ai" => "nebius",
        "image.novelai.net" | "api.novelai.net" => "novelai",
        "api.openai.com" => "openai",
        "openrouter.ai" => "openrouter",
        "api.dev.pika.art" | "api.pika.art" => "pika",
        "api.pixai.art" => "pixai",
        "gen.pollinations.ai" | "image.pollinations.ai" => "pollinations",
        "dashscope-intl.aliyuncs.com" | "dashscope.aliyuncs.com" => "qwen",
        "external.api.recraft.ai" => "recraft",
        "relay.fast" | "api.relay.fast" => "relay-fast",
        "api.replicate.com" => "replicate",
        "api.dev.runwayml.com" => "runway",
        "api.stability.ai" => "stability",
        "api.sunoapi.org" => "suno",
        "api.surplusintelligence.ai" => "surplus",
        "api.together.xyz" => "together",
        "api.topazlabs.com" => "topaz",
        "openapi.tripo3d.ai" => "tripo",
        "www.udio.com" | "udio.com" => "udio",
        "api.uncensored.com" => "uncensored",
        "api.venice.ai" => "venice",
        "api.vidu.com" => "vidu",
        "api.grok.com" | "api.x.ai" => "xai",
        _ if host.ends_with(".bfl.ai") => "bfl",
        _ if host.ends_with("-aiplatform.googleapis.com") => "vertex",
        _ => {
            // Check exact match against catalog base URLs in case new providers were added.
            if let Ok(cat) = catalog::get() {
                for p in &cat.providers {
                    if let Some(b) = p.base.as_deref()
                        && let Ok(u) = url::Url::parse(b)
                        && u.host_str().is_some_and(|h| h.eq_ignore_ascii_case(&host))
                    {
                        return known_provider_id(&p.id);
                    }
                }
            }
            return None;
        }
    };
    Some(matched)
}

/// Map a unique wire engine stored in a legacy receipt's `upstream_job.engine` to its provider.
pub fn provider_from_engine(engine: &str) -> Option<&'static str> {
    let e = engine.trim().to_ascii_lowercase();
    match e.as_str() {
        "replicate" => Some("replicate"),
        "openrouter-image" | "openrouter-video" => Some("openrouter"),
        "venice-image" | "venice-edit" | "venice-upscale" | "venice-video" | "venice-music"
        | "venice-speech" => Some("venice"),
        "relay-image" | "relay-video" | "relay-speech" => Some("relay-fast"),
        "gflow" => Some("flow"),
        "bfl-image" | "bfl-video" => Some("bfl"),
        "ideogram" => Some("ideogram"),
        "kling" | "kling-draft" => Some("kling"),
        "higgsfield" => Some("higgsfield"),
        "luma-agents-image" => Some("luma-agents"),
        "runway" => Some("runway"),
        "eleven" | "eleven-sfx" | "eleven-music" => Some("elevenlabs"),
        "meshy" => Some("meshy"),
        "tripo" => Some("tripo"),
        "novel-image" | "novel-tool" => Some("novelai"),
        "civitai" => Some("civitai"),
        "firefly-image" | "firefly-video" => Some("adobe"),
        "pixai-image" | "pixai-video" => Some("pixai"),
        "grok-image" | "grok-video" | "grok-edit" | "grok-speech" => Some("xai"),
        "together-speech" => Some("together"),
        "qwen-speech" => Some("qwen"),
        "deep-image" | "deep-video" | "deep-speech" => Some("deepinfra"),
        "surplus-image" | "surplus-video" | "surplus-music" | "surplus-speech" => Some("surplus"),
        "uncensored-image" => Some("uncensored"),
        "stable-audio" => Some("stability"),
        "hf-image" => Some("huggingface"),
        "meta-image" | "meta-video" => Some("meta"),
        "vertex-imagen" => Some("vertex"),
        "openai-image" | "openai-speech" | "openai-audio" => Some("openai"),
        _ => None,
    }
}

/// Derive the upstream model developer ID from a `developer/model` prefix for secondary metadata only.
pub fn model_developer_id(model_id: &str) -> Option<&'static str> {
    let (prefix, _) = model_id.split_once('/')?;
    known_provider_id(prefix)
}

fn valid_custom_icon(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    crate::config::managed::check_icon_url(s).ok()?;
    Some(s.to_owned())
}

/// Resolve the serving provider ID strictly from connection/receipt route metadata.
/// Never guesses the serving provider from `model_id`'s developer prefix.
pub fn resolve_serving_provider(
    conn_provider: &str,
    adapter: &str,
    base_url: &str,
    engine: &str,
) -> String {
    if let Some(known) = known_provider_id(conn_provider) {
        return known.to_owned();
    }
    // Custom compatible gateways should stay "generic" unless their host matches a known catalog provider.
    if conn_provider.trim().eq_ignore_ascii_case("custom") {
        return provider_from_base_url(base_url)
            .unwrap_or("generic")
            .to_owned();
    }
    if let Some(from_host) = provider_from_base_url(base_url) {
        return from_host.to_owned();
    }
    if let Some(from_engine) = provider_from_engine(engine) {
        return from_engine.to_owned();
    }
    match adapter.trim().to_ascii_lowercase().as_str() {
        "fal-queue" => "fal",
        "comfyui" => "comfyui",
        "openrouter-images" => "openrouter",
        "gemini" | "gemini-interactions" => "google",
        // `openai-images` is also used by OpenAI-compatible custom gateways; only treat as OpenAI when no custom base URL is set.
        "openai-images" if base_url.trim().is_empty() => "openai",
        _ => "generic",
    }
    .to_owned()
}

/// Resolve full route brand info from an active connection and/or persisted job receipt.
pub fn resolve_route_brand(
    conn: Option<&Value>,
    receipt: Option<&Value>,
    model_id: &str,
) -> RouteBrand {
    let receipt_provider = receipt.and_then(|r| r["provider"].as_str()).unwrap_or("");
    let conn_provider = conn.and_then(|c| c["provider"].as_str()).unwrap_or("");
    // Honor an immutable persisted receipt identity (including explicit "generic") before consulting mutable connection state.
    let provider_id = if receipt_provider.eq_ignore_ascii_case("generic") {
        "generic".to_owned()
    } else if !receipt_provider.is_empty() {
        resolve_serving_provider(
            receipt_provider,
            receipt.and_then(|r| r["adapter"].as_str()).unwrap_or(""),
            receipt.and_then(|r| r["base_url"].as_str()).unwrap_or(""),
            receipt
                .and_then(|r| r["upstream_job"]["engine"].as_str())
                .or_else(|| receipt.and_then(|r| r["engine"].as_str()))
                .unwrap_or(""),
        )
    } else {
        let adapter = receipt
            .and_then(|r| r["adapter"].as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| conn.and_then(|c| c["adapter"].as_str()))
            .unwrap_or("");
        let base_url = conn
            .and_then(|c| c["baseUrl"].as_str())
            .or_else(|| receipt.and_then(|r| r["base_url"].as_str()))
            .unwrap_or("");
        let engine = receipt
            .and_then(|r| r["upstream_job"]["engine"].as_str())
            .or_else(|| receipt.and_then(|r| r["engine"].as_str()))
            .unwrap_or("");
        resolve_serving_provider(conn_provider, adapter, base_url, engine)
    };
    let receipt_has_icon_key =
        receipt.is_some_and(|r| r.get("icon_url").is_some() || r.get("iconUrl").is_some());
    let custom_icon_url = if receipt_has_icon_key {
        valid_custom_icon(
            receipt
                .and_then(|r| r["icon_url"].as_str())
                .or_else(|| receipt.and_then(|r| r["iconUrl"].as_str())),
        )
    } else {
        valid_custom_icon(
            conn.and_then(|c| c["iconUrl"].as_str())
                .or_else(|| conn.and_then(|c| c["icon_url"].as_str())),
        )
    };
    let developer_id = model_developer_id(model_id)
        .filter(|dev| *dev != provider_id.as_str())
        .map(str::to_owned);
    RouteBrand {
        provider_id,
        custom_icon_url,
        developer_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unknown_and_deleted_routes_never_default_to_openai() {
        assert_eq!(resolve_serving_provider("", "", "", ""), "generic");
        assert_eq!(
            resolve_serving_provider("unknown-gw", "", "", ""),
            "generic"
        );
        assert_eq!(
            resolve_serving_provider("custom", "openai-images", "https://my-gw.example/v1", ""),
            "generic"
        );
        assert_eq!(
            resolve_serving_provider("", "openai-images", "https://my-gw.example/v1", ""),
            "generic"
        );
        assert_eq!(
            resolve_serving_provider("", "openai-images", "", ""),
            "openai"
        );
    }

    #[test]
    fn gateway_serving_provider_overrides_model_developer_prefix() {
        let rep = json!({"provider": "replicate", "adapter": "generator", "baseUrl": "https://api.replicate.com/v1"});
        let brand = resolve_route_brand(Some(&rep), None, "black-forest-labs/flux-2-pro");
        assert_eq!(brand.provider_id, "replicate");
        assert_eq!(brand.developer_id.as_deref(), Some("bfl"));

        let or = json!({"provider": "openrouter", "adapter": "openrouter-images", "baseUrl": "https://openrouter.ai/api/v1"});
        assert_eq!(
            resolve_route_brand(Some(&or), None, "black-forest-labs/flux-2-max").provider_id,
            "openrouter"
        );
        assert_eq!(
            resolve_route_brand(Some(&or), None, "openai/gpt-image-2").provider_id,
            "openrouter"
        );

        let fal =
            json!({"provider": "fal", "adapter": "fal-queue", "baseUrl": "https://queue.fal.run"});
        assert_eq!(
            resolve_route_brand(Some(&fal), None, "fal-ai/flux-pro/v1.1-ultra").provider_id,
            "fal"
        );
    }

    #[test]
    fn historical_receipts_and_custom_icons_survive_deleted_connection() {
        let receipt = json!({
            "provider": "custom",
            "adapter": "openai-images",
            "icon_url": "https://cdn.example.com/gw.png",
            "requested_model": "black-forest-labs/flux-2-pro"
        });
        let b = resolve_route_brand(None, Some(&receipt), "black-forest-labs/flux-2-pro");
        assert_eq!(b.provider_id, "generic");
        assert_eq!(
            b.custom_icon_url.as_deref(),
            Some("https://cdn.example.com/gw.png")
        );
        assert_eq!(b.developer_id.as_deref(), Some("bfl"));

        let legacy = json!({
            "adapter": "generator",
            "upstream_job": { "engine": "venice-video" },
            "requested_model": "unknown-model"
        });
        assert_eq!(
            resolve_route_brand(None, Some(&legacy), "unknown-model").provider_id,
            "venice"
        );

        let orphan = json!({
            "adapter": "generator",
            "requested_model": "black-forest-labs/flux-2-pro"
        });
        assert_eq!(
            resolve_route_brand(None, Some(&orphan), "black-forest-labs/flux-2-pro").provider_id,
            "generic"
        );

        let generic_receipt = json!({
            "provider": "generic",
            "icon_url": null
        });
        let mutable_conn = json!({
            "provider": "openai",
            "iconUrl": "https://example.com/new.png"
        });
        let res = resolve_route_brand(Some(&mutable_conn), Some(&generic_receipt), "any-model");
        assert_eq!(res.provider_id, "generic");
        assert!(res.custom_icon_url.is_none());
    }
}
