//! Embedded brand SVG icons for all 32 catalog providers plus Cloudflare Relay.
use maud::{Html, html};

pub fn svg_bytes(id: &str) -> Option<&'static str> {
    let clean = id.trim().to_ascii_lowercase();
    match clean.as_str() {
        "adobe" => Some(include_str!("provider_icons/adobe.svg")),
        "bfl" | "flux" | "black-forest-labs" => Some(include_str!("provider_icons/bfl.svg")),
        "civitai" => Some(include_str!("provider_icons/civitai.svg")),
        "civitai-red" => Some(include_str!("provider_icons/civitai-red.svg")),
        "cloudflare" | "cloudflare-relay" => Some(include_str!("provider_icons/cloudflare.svg")),
        "comfyui" => Some(include_str!("provider_icons/comfyui.svg")),
        "custom" => Some(include_str!("provider_icons/custom.svg")),
        "deepinfra" => Some(include_str!("provider_icons/deepinfra.svg")),
        "elevenlabs" => Some(include_str!("provider_icons/elevenlabs.svg")),
        "fal" | "fal-queue" => Some(include_str!("provider_icons/fal.svg")),
        "flow" => Some(include_str!("provider_icons/flow.svg")),
        "google" | "gemini" => Some(include_str!("provider_icons/google.svg")),
        "higgsfield" => Some(include_str!("provider_icons/higgsfield.svg")),
        "huggingface" => Some(include_str!("provider_icons/huggingface.svg")),
        "ideogram" => Some(include_str!("provider_icons/ideogram.svg")),
        "kling" => Some(include_str!("provider_icons/kling.svg")),
        "lovart" => Some(include_str!("provider_icons/lovart.svg")),
        "meshy" => Some(include_str!("provider_icons/meshy.svg")),
        "meta" => Some(include_str!("provider_icons/meta.svg")),
        "midjourney" => Some(include_str!("provider_icons/midjourney.svg")),
        "novelai" => Some(include_str!("provider_icons/novelai.svg")),
        "openai" | "openai-images" => Some(include_str!("provider_icons/openai.svg")),
        "openrouter" | "openrouter-images" => Some(include_str!("provider_icons/openrouter.svg")),
        "pixai" => Some(include_str!("provider_icons/pixai.svg")),
        "replicate" => Some(include_str!("provider_icons/replicate.svg")),
        "runway" => Some(include_str!("provider_icons/runway.svg")),
        "stability" => Some(include_str!("provider_icons/stability.svg")),
        "surplus" => Some(include_str!("provider_icons/surplus.svg")),
        "tripo" => Some(include_str!("provider_icons/tripo.svg")),
        "uncensored" => Some(include_str!("provider_icons/uncensored.svg")),
        "venice" => Some(include_str!("provider_icons/venice.svg")),
        "vertex" => Some(include_str!("provider_icons/vertex.svg")),
        "xai" => Some(include_str!("provider_icons/xai.svg")),
        _ => None,
    }
}

pub fn infer_provider_id(provider: &str, adapter: &str, model: &str) -> String {
    let p = provider.trim().to_ascii_lowercase();
    if svg_bytes(&p).is_some() {
        return p;
    }
    crate::router::usage::infer_provider(provider, adapter, model)
}

pub fn canonical_id(id: &str) -> &'static str {
    match id.trim().to_ascii_lowercase().as_str() {
        "adobe" => "adobe",
        "bfl" | "flux" | "black-forest-labs" => "bfl",
        "civitai" => "civitai",
        "civitai-red" => "civitai-red",
        "cloudflare" | "cloudflare-relay" => "cloudflare",
        "comfyui" => "comfyui",
        "deepinfra" => "deepinfra",
        "elevenlabs" => "elevenlabs",
        "fal" | "fal-queue" => "fal",
        "flow" => "flow",
        "google" | "gemini" => "google",
        "higgsfield" => "higgsfield",
        "huggingface" => "huggingface",
        "ideogram" => "ideogram",
        "kling" => "kling",
        "lovart" => "lovart",
        "meshy" => "meshy",
        "meta" => "meta",
        "midjourney" => "midjourney",
        "novelai" => "novelai",
        "openai" | "openai-images" => "openai",
        "openrouter" | "openrouter-images" => "openrouter",
        "pixai" => "pixai",
        "replicate" => "replicate",
        "runway" => "runway",
        "stability" => "stability",
        "surplus" => "surplus",
        "tripo" => "tripo",
        "uncensored" => "uncensored",
        "venice" => "venice",
        "vertex" => "vertex",
        "xai" => "xai",
        _ => "custom",
    }
}

/// Renders a crisp brand icon tile (`<span class="prov-icon"><img ...></span>`).
pub fn badge(provider_id: &str, size_class: &str, alt: &str) -> Html {
    let cid = canonical_id(provider_id);
    let base = super::current_base();
    let src = format!("{base}provider-icon/{cid}.svg");
    let cls = format!("prov-icon {size_class}");
    html! {
        span class=(cls) data-provider=(cid) {
            img src=(src) alt=(alt) loading="eager" decoding="async";
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_catalog_providers_have_brand_svg_without_scripts() {
        let catalog = crate::router::catalog::get().unwrap();
        assert_eq!(catalog.providers.len(), 32);
        for provider in &catalog.providers {
            let svg = svg_bytes(&provider.id).unwrap_or_else(|| {
                panic!("missing SVG for provider {}", provider.id);
            });
            assert!(svg.contains("<svg"), "invalid SVG for {}", provider.id);
            assert!(!svg.to_ascii_lowercase().contains("<script"));
        }
        let cf = svg_bytes("cloudflare").expect("cloudflare svg");
        assert!(cf.contains("<svg"));
        for alias in [
            "adobe",
            "bfl",
            "flux",
            "black-forest-labs",
            "civitai",
            "civitai-red",
            "cloudflare",
            "cloudflare-relay",
            "comfyui",
            "custom",
            "deepinfra",
            "elevenlabs",
            "fal",
            "fal-queue",
            "flow",
            "google",
            "gemini",
            "higgsfield",
            "huggingface",
            "ideogram",
            "kling",
            "lovart",
            "meshy",
            "meta",
            "midjourney",
            "novelai",
            "openai",
            "openai-images",
            "openrouter",
            "openrouter-images",
            "pixai",
            "replicate",
            "runway",
            "stability",
            "surplus",
            "tripo",
            "uncensored",
            "venice",
            "vertex",
            "xai",
        ] {
            assert!(svg_bytes(alias).is_some(), "missing {alias}");
            assert!(!canonical_id(alias).is_empty());
        }
        assert_eq!(canonical_id("nonexistent-xyz"), "custom");
        assert!(svg_bytes("nonexistent-xyz").is_none());
        let html = badge("openai", "md", "OpenAI").into_string();
        assert!(html.contains("provider-icon/openai.svg"));
        assert_eq!(infer_provider_id("fal", "", ""), "fal");
        assert_eq!(infer_provider_id("", "fal-queue", "fal-ai/flux/dev"), "fal");
    }
}
