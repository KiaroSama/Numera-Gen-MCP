//! Embedded official brand icons for all 45 catalog providers plus Cloudflare Relay.
use maud::{Html, html};

pub struct IconAsset {
    pub content_type: &'static str,
    pub bytes: &'static [u8],
}

pub fn asset(id: &str) -> Option<IconAsset> {
    let clean = id.trim().to_ascii_lowercase();
    let (ct, bytes): (&'static str, &'static [u8]) = match clean.as_str() {
        "adobe" => ("image/png", include_bytes!("provider_icons/adobe.png")),
        "bfl" | "flux" | "black-forest-labs" => {
            ("image/png", include_bytes!("provider_icons/bfl.png"))
        }
        "civitai" => ("image/png", include_bytes!("provider_icons/civitai.png")),
        "civitai-red" => (
            "image/png",
            include_bytes!("provider_icons/civitai-red.png"),
        ),
        "cloudflare" | "cloudflare-relay" => (
            "image/svg+xml; charset=utf-8",
            include_bytes!("provider_icons/cloudflare.svg"),
        ),
        "comfyui" => ("image/png", include_bytes!("provider_icons/comfyui.png")),
        "deepinfra" => ("image/png", include_bytes!("provider_icons/deepinfra.png")),
        "elevenlabs" => ("image/png", include_bytes!("provider_icons/elevenlabs.png")),
        "fal" | "fal-queue" => ("image/png", include_bytes!("provider_icons/fal.png")),
        "fireworks" => (
            "image/svg+xml; charset=utf-8",
            include_bytes!("provider_icons/fireworks.svg"),
        ),
        "flow" => ("image/png", include_bytes!("provider_icons/flow.png")),
        "google" | "gemini" => ("image/png", include_bytes!("provider_icons/google.png")),
        "higgsfield" => ("image/png", include_bytes!("provider_icons/higgsfield.png")),
        "huggingface" => (
            "image/svg+xml; charset=utf-8",
            include_bytes!("provider_icons/huggingface.svg"),
        ),
        "ideogram" => ("image/png", include_bytes!("provider_icons/ideogram.png")),
        "kling" => ("image/png", include_bytes!("provider_icons/kling.png")),
        "lovart" => ("image/png", include_bytes!("provider_icons/lovart.png")),
        "luma" | "luma-dark" => ("image/png", include_bytes!("provider_icons/luma-dark.png")),
        "luma-light" => ("image/png", include_bytes!("provider_icons/luma-light.png")),
        "meshy" => ("image/png", include_bytes!("provider_icons/meshy.png")),
        "meta" => ("image/png", include_bytes!("provider_icons/meta.png")),
        "midjourney" => (
            "image/svg+xml; charset=utf-8",
            include_bytes!("provider_icons/midjourney.svg"),
        ),
        "minimax" | "hailuo" => ("image/png", include_bytes!("provider_icons/minimax.png")),
        "nebius" => ("image/png", include_bytes!("provider_icons/nebius.png")),
        "novelai" => ("image/png", include_bytes!("provider_icons/novelai.png")),
        "openai" | "openai-images" => (
            "image/svg+xml; charset=utf-8",
            include_bytes!("provider_icons/openai.svg"),
        ),
        "openrouter" | "openrouter-images" => {
            ("image/png", include_bytes!("provider_icons/openrouter.png"))
        }
        "pika" => ("image/png", include_bytes!("provider_icons/pika.png")),
        "pixai" => ("image/png", include_bytes!("provider_icons/pixai.png")),
        "pollinations" => (
            "image/png",
            include_bytes!("provider_icons/pollinations.png"),
        ),
        "qwen" | "wan" | "dashscope" => ("image/png", include_bytes!("provider_icons/qwen.png")),
        "recraft" => ("image/png", include_bytes!("provider_icons/recraft.png")),
        "relay-fast" | "relayfast" => (
            "image/svg+xml; charset=utf-8",
            include_bytes!("provider_icons/relay-fast.svg"),
        ),
        "replicate" => ("image/png", include_bytes!("provider_icons/replicate.png")),
        "runway" | "runway-dark" => (
            "image/png",
            include_bytes!("provider_icons/runway-dark.png"),
        ),
        "runway-light" => (
            "image/png",
            include_bytes!("provider_icons/runway-light.png"),
        ),
        "stability" => ("image/png", include_bytes!("provider_icons/stability.png")),
        "suno" => ("image/png", include_bytes!("provider_icons/suno.png")),
        "surplus" => ("image/png", include_bytes!("provider_icons/surplus.png")),
        "together" => ("image/png", include_bytes!("provider_icons/together.png")),
        "topaz" | "topazlabs" => ("image/png", include_bytes!("provider_icons/topaz.png")),
        "tripo" => ("image/png", include_bytes!("provider_icons/tripo.png")),
        "udio" => ("image/png", include_bytes!("provider_icons/udio.png")),
        "uncensored" => ("image/png", include_bytes!("provider_icons/uncensored.png")),
        "venice" => ("image/png", include_bytes!("provider_icons/venice.png")),
        "vertex" => ("image/png", include_bytes!("provider_icons/vertex.png")),
        "vidu" => (
            "image/svg+xml; charset=utf-8",
            include_bytes!("provider_icons/vidu.svg"),
        ),
        "xai" | "grok" => ("image/png", include_bytes!("provider_icons/xai.png")),
        _ => return None,
    };
    Some(IconAsset {
        content_type: ct,
        bytes,
    })
}

pub fn extension(cid: &str) -> &'static str {
    match cid {
        "cloudflare" | "fireworks" | "huggingface" | "midjourney" | "openai" | "relay-fast"
        | "vidu" => "svg",
        _ => "png",
    }
}

/// Preserve exact original brand asset colors across all themes (no destructive invert filter).
pub fn is_monochrome(_cid: &str) -> bool {
    false
}

/// Transparent or dark-glyph icons that need a crisp white rounded tile in Dark mode.
pub fn needs_light_backdrop(cid: &str) -> bool {
    matches!(
        cid,
        "midjourney" | "pika" | "fal" | "qwen" | "deepinfra" | "udio"
    )
}

/// Ultra-light icons that need a subtle dark slate tile in Light mode for contrast.
pub fn needs_dark_backdrop_light_mode(cid: &str) -> bool {
    matches!(cid, "pollinations" | "surplus")
}

fn has_theme_pair(cid: &str) -> bool {
    matches!(cid, "luma" | "runway")
}

pub fn infer_provider_id(provider: &str, adapter: &str, model: &str) -> String {
    let p = provider.trim().to_ascii_lowercase();
    if asset(&p).is_some() {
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
        "luma" | "luma-dark" | "luma-light" => "luma",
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
        "relay-fast" | "relayfast" => "relay-fast",
        "replicate" => "replicate",
        "runway" | "runway-dark" | "runway-light" => "runway",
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

/// Renders an authentic brand icon tile preserving original colors and dark/light pairs.
pub fn badge(provider_id: &str, size_class: &str, alt: &str) -> Html {
    let cid = canonical_id(provider_id);
    let base = super::current_base();
    let cls = format!("prov-icon {size_class}");
    let mono = is_monochrome(cid).then_some("1");
    if has_theme_pair(cid) {
        let dark_src = format!("{base}provider-icon/{cid}-dark.png");
        let light_src = format!("{base}provider-icon/{cid}-light.png");
        return html! {
            span class=(cls) data-provider=(cid) data-paired="1" {
                img.icon-dark src=(dark_src) alt=(alt) loading="eager" decoding="async";
                img.icon-light src=(light_src) alt=(alt) loading="eager" decoding="async";
            }
        };
    }
    let ext = extension(cid);
    let src = format!("{base}provider-icon/{cid}.{ext}");
    let light_bg = needs_light_backdrop(cid).then_some("1");
    let dark_light_bg = needs_dark_backdrop_light_mode(cid).then_some("1");
    html! {
        span class=(cls) data-provider=(cid) data-mono=[mono] data-light-bg=[light_bg] data-dark-light-bg=[dark_light_bg] {
            img src=(src) alt=(alt) loading="eager" decoding="async";
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_catalog_providers_have_authentic_icons() {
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
                assert!(!svg.to_ascii_lowercase().contains("<script"));
            } else {
                assert!(
                    item.bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
                    "invalid PNG for {}",
                    provider.id
                );
            }
        }
        assert!(asset("cloudflare").is_some());
        assert!(asset("luma-light").is_some());
        assert!(asset("runway-light").is_some());
        assert!(asset("relay-fast").is_some());
        assert_eq!(canonical_id("nonexistent-xyz"), "openai");
        assert!(asset("nonexistent-xyz").is_none());
        let fal_html = badge("fal", "md", "fal").into_string();
        assert!(fal_html.contains("provider-icon/fal.png"));
        assert!(!fal_html.contains("data-mono=\"1\""));
        let runway_html = badge("runway", "md", "Runway").into_string();
        assert!(runway_html.contains("runway-dark.png"));
        assert!(runway_html.contains("runway-light.png"));
        let mj_html = badge("midjourney", "md", "Midjourney").into_string();
        assert!(mj_html.contains("data-light-bg=\"1\""));
        assert!(!mj_html.contains("data-mono=\"1\""));
        let pika_html = badge("pika", "md", "Pika").into_string();
        assert!(pika_html.contains("data-light-bg=\"1\""));
        let poll_html = badge("pollinations", "md", "Pollinations").into_string();
        assert!(poll_html.contains("data-dark-light-bg=\"1\""));
        assert!(
            !badge("ideogram", "md", "Ideogram")
                .into_string()
                .contains("data-light-bg=\"1\"")
        );
        assert!(
            !badge("xai", "md", "xAI")
                .into_string()
                .contains("data-light-bg=\"1\"")
        );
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
        assert_eq!(infer_provider_id("google", "", ""), "google");
        assert_eq!(
            infer_provider_id("", "openai-images", "gpt-image-2"),
            "openai"
        );
    }
}
