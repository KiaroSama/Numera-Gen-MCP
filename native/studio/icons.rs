//! Embedded brand SVG icons for all 44 catalog providers plus Cloudflare Relay.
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
        "deepinfra" => Some(include_str!("provider_icons/deepinfra.svg")),
        "elevenlabs" => Some(include_str!("provider_icons/elevenlabs.svg")),
        "fal" | "fal-queue" => Some(include_str!("provider_icons/fal.svg")),
        "fireworks" => Some(include_str!("provider_icons/fireworks.svg")),
        "flow" => Some(include_str!("provider_icons/flow.svg")),
        "google" | "gemini" => Some(include_str!("provider_icons/google.svg")),
        "higgsfield" => Some(include_str!("provider_icons/higgsfield.svg")),
        "huggingface" => Some(include_str!("provider_icons/huggingface.svg")),
        "ideogram" => Some(include_str!("provider_icons/ideogram.svg")),
        "kling" => Some(include_str!("provider_icons/kling.svg")),
        "lovart" => Some(include_str!("provider_icons/lovart.svg")),
        "luma" => Some(include_str!("provider_icons/luma.svg")),
        "meshy" => Some(include_str!("provider_icons/meshy.svg")),
        "meta" => Some(include_str!("provider_icons/meta.svg")),
        "midjourney" => Some(include_str!("provider_icons/midjourney.svg")),
        "minimax" | "hailuo" => Some(include_str!("provider_icons/minimax.svg")),
        "nebius" => Some(include_str!("provider_icons/nebius.svg")),
        "novelai" => Some(include_str!("provider_icons/novelai.svg")),
        "openai" | "openai-images" => Some(include_str!("provider_icons/openai.svg")),
        "openrouter" | "openrouter-images" => Some(include_str!("provider_icons/openrouter.svg")),
        "pika" => Some(include_str!("provider_icons/pika.svg")),
        "pixai" => Some(include_str!("provider_icons/pixai.svg")),
        "pollinations" => Some(include_str!("provider_icons/pollinations.svg")),
        "qwen" | "wan" | "dashscope" => Some(include_str!("provider_icons/qwen.svg")),
        "recraft" => Some(include_str!("provider_icons/recraft.svg")),
        "replicate" => Some(include_str!("provider_icons/replicate.svg")),
        "runway" => Some(include_str!("provider_icons/runway.svg")),
        "stability" => Some(include_str!("provider_icons/stability.svg")),
        "suno" => Some(include_str!("provider_icons/suno.svg")),
        "surplus" => Some(include_str!("provider_icons/surplus.svg")),
        "together" => Some(include_str!("provider_icons/together.svg")),
        "topaz" | "topazlabs" => Some(include_str!("provider_icons/topaz.svg")),
        "tripo" => Some(include_str!("provider_icons/tripo.svg")),
        "udio" => Some(include_str!("provider_icons/udio.svg")),
        "uncensored" => Some(include_str!("provider_icons/uncensored.svg")),
        "venice" => Some(include_str!("provider_icons/venice.svg")),
        "vertex" => Some(include_str!("provider_icons/vertex.svg")),
        "vidu" => Some(include_str!("provider_icons/vidu.svg")),
        "xai" | "grok" => Some(include_str!("provider_icons/xai.svg")),
        _ => None,
    }
}

pub fn is_monochrome(cid: &str) -> bool {
    matches!(
        cid,
        "bfl"
            | "elevenlabs"
            | "fal"
            | "fireworks"
            | "higgsfield"
            | "ideogram"
            | "luma"
            | "midjourney"
            | "nebius"
            | "novelai"
            | "openai"
            | "openrouter"
            | "pika"
            | "pollinations"
            | "qwen"
            | "recraft"
            | "replicate"
            | "runway"
            | "suno"
            | "surplus"
            | "together"
            | "topaz"
            | "udio"
            | "uncensored"
            | "vidu"
            | "xai"
    )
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
        "fireworks" => "fireworks",
        "flow" => "flow",
        "google" | "gemini" => "google",
        "higgsfield" => "higgsfield",
        "huggingface" => "huggingface",
        "ideogram" => "ideogram",
        "kling" => "kling",
        "lovart" => "lovart",
        "luma" => "luma",
        "meshy" => "meshy",
        "meta" => "meta",
        "midjourney" => "midjourney",
        "minimax" | "hailuo" => "minimax",
        "nebius" => "nebius",
        "novelai" => "novelai",
        "openai" | "openai-images" => "openai",
        "openrouter" | "openrouter-images" => "openrouter",
        "pika" => "pika",
        "pixai" => "pixai",
        "pollinations" => "pollinations",
        "qwen" | "wan" | "dashscope" => "qwen",
        "recraft" => "recraft",
        "replicate" => "replicate",
        "runway" => "runway",
        "stability" => "stability",
        "suno" => "suno",
        "surplus" => "surplus",
        "together" => "together",
        "topaz" | "topazlabs" => "topaz",
        "tripo" => "tripo",
        "udio" => "udio",
        "uncensored" => "uncensored",
        "venice" => "venice",
        "vertex" => "vertex",
        "vidu" => "vidu",
        "xai" | "grok" => "xai",
        _ => "openai",
    }
}

/// Renders a crisp theme-aware brand icon tile without dark opaque boxes.
pub fn badge(provider_id: &str, size_class: &str, alt: &str) -> Html {
    let cid = canonical_id(provider_id);
    let base = super::current_base();
    let src = format!("{base}provider-icon/{cid}.svg");
    let cls = format!("prov-icon {size_class}");
    let mono = is_monochrome(cid).then_some("1");
    html! {
        span class=(cls) data-provider=(cid) data-mono=[mono] {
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
        assert_eq!(catalog.providers.len(), 44);
        for provider in &catalog.providers {
            let svg = svg_bytes(&provider.id).unwrap_or_else(|| {
                panic!("missing SVG for provider {}", provider.id);
            });
            assert!(svg.contains("<svg"), "invalid SVG for {}", provider.id);
            assert!(!svg.to_ascii_lowercase().contains("<script"));
        }
        assert!(svg_bytes("cloudflare").is_some());
        assert_eq!(canonical_id("nonexistent-xyz"), "openai");
        assert!(svg_bytes("nonexistent-xyz").is_none());
        let html = badge("openai", "md", "OpenAI").into_string();
        assert!(html.contains("provider-icon/openai.svg"));
        assert!(html.contains("data-mono=\"1\""));
        let ghtml = badge("google", "md", "Google").into_string();
        assert!(!ghtml.contains("data-mono=\"1\""));
    }
}
