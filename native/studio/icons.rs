//! Embedded official brand icons for all 46 catalog providers, Cloudflare Relay, and generic fallback.
use crate::router::brand;
#[cfg(test)]
use crate::router::brand::RouteBrand;
#[cfg(test)]
use maud::{Html, html};
use std::collections::HashMap;
use std::sync::OnceLock;

pub struct IconAsset {
    pub filename: &'static str,
    pub content_type: &'static str,
    pub bytes: &'static [u8],
}

const PNG: &str = "image/png";
const SVG: &str = "image/svg+xml; charset=utf-8";

pub const ASSETS: &[IconAsset] = &[
    IconAsset {
        filename: "adobe.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/adobe.png"),
    },
    IconAsset {
        filename: "bfl.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/bfl.png"),
    },
    IconAsset {
        filename: "civitai.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/civitai.png"),
    },
    IconAsset {
        filename: "civitai-red.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/civitai-red.png"),
    },
    IconAsset {
        filename: "cloudflare.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/cloudflare.svg"),
    },
    IconAsset {
        filename: "comfyui.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/comfyui.png"),
    },
    IconAsset {
        filename: "deepinfra.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/deepinfra.png"),
    },
    IconAsset {
        filename: "elevenlabs.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/elevenlabs.png"),
    },
    IconAsset {
        filename: "fal.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/fal.png"),
    },
    IconAsset {
        filename: "fireworks.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/fireworks.svg"),
    },
    IconAsset {
        filename: "flow.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/flow.png"),
    },
    IconAsset {
        filename: "generic.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/generic.svg"),
    },
    IconAsset {
        filename: "google.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/google.png"),
    },
    IconAsset {
        filename: "higgsfield.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/higgsfield.png"),
    },
    IconAsset {
        filename: "huggingface.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/huggingface.svg"),
    },
    IconAsset {
        filename: "ideogram.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/ideogram.png"),
    },
    IconAsset {
        filename: "kling.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/kling.png"),
    },
    IconAsset {
        filename: "lovart.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/lovart.png"),
    },
    IconAsset {
        filename: "luma-dark.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/luma-dark.png"),
    },
    IconAsset {
        filename: "luma-light.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/luma-light.png"),
    },
    IconAsset {
        filename: "meshy.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/meshy.png"),
    },
    IconAsset {
        filename: "meta.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/meta.png"),
    },
    IconAsset {
        filename: "midjourney.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/midjourney.svg"),
    },
    IconAsset {
        filename: "midjourney-dark.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/midjourney-dark.svg"),
    },
    IconAsset {
        filename: "midjourney-light.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/midjourney-light.svg"),
    },
    IconAsset {
        filename: "minimax.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/minimax.png"),
    },
    IconAsset {
        filename: "nebius.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/nebius.png"),
    },
    IconAsset {
        filename: "novelai.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/novelai.png"),
    },
    IconAsset {
        filename: "openai.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/openai.svg"),
    },
    IconAsset {
        filename: "openrouter.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/openrouter.png"),
    },
    IconAsset {
        filename: "pika.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/pika.png"),
    },
    IconAsset {
        filename: "pixai.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/pixai.png"),
    },
    IconAsset {
        filename: "pollinations.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/pollinations.png"),
    },
    IconAsset {
        filename: "qwen.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/qwen.png"),
    },
    IconAsset {
        filename: "recraft.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/recraft.png"),
    },
    IconAsset {
        filename: "relay-fast.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/relay-fast.svg"),
    },
    IconAsset {
        filename: "replicate.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/replicate.png"),
    },
    IconAsset {
        filename: "runway-dark.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/runway-dark.png"),
    },
    IconAsset {
        filename: "runway-light.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/runway-light.png"),
    },
    IconAsset {
        filename: "stability.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/stability.png"),
    },
    IconAsset {
        filename: "suno.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/suno.png"),
    },
    IconAsset {
        filename: "surplus.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/surplus.png"),
    },
    IconAsset {
        filename: "together.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/together.png"),
    },
    IconAsset {
        filename: "topaz.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/topaz.png"),
    },
    IconAsset {
        filename: "tripo.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/tripo.png"),
    },
    IconAsset {
        filename: "udio.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/udio.png"),
    },
    IconAsset {
        filename: "uncensored.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/uncensored.png"),
    },
    IconAsset {
        filename: "venice.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/venice.png"),
    },
    IconAsset {
        filename: "vertex.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/vertex.png"),
    },
    IconAsset {
        filename: "vidu.svg",
        content_type: SVG,
        bytes: include_bytes!("provider_icons/vidu.svg"),
    },
    IconAsset {
        filename: "xai.png",
        content_type: PNG,
        bytes: include_bytes!("provider_icons/xai.png"),
    },
];

fn asset_hashes() -> &'static HashMap<&'static str, String> {
    static MAP: OnceLock<HashMap<&'static str, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(ASSETS.len());
        for a in ASSETS {
            let hex = crate::compat::hash::sha256(a.bytes);
            m.insert(a.filename, hex[..8].to_owned());
        }
        m
    })
}

/// Short 8-hex SHA-256 tag for cache invalidation (`?v=` and `ETag`).
pub fn asset_version(filename: &str) -> &'static str {
    asset_hashes()
        .get(filename)
        .map(String::as_str)
        .unwrap_or("0")
}

/// Strictly match an exact embedded filename (including extension); rejects mismatched extensions and unknowns.
pub fn asset_by_filename(filename: &str) -> Option<&'static IconAsset> {
    ASSETS.iter().find(|a| a.filename == filename)
}

/// Look up an embedded icon by provider ID, alias, or variant stem (e.g. `luma-light`).
#[cfg(test)]
pub fn asset(id: &str) -> Option<&'static IconAsset> {
    let clean = id.trim().to_ascii_lowercase();
    let filename = match clean.as_str() {
        "luma-dark" => "luma-dark.png",
        "luma-light" => "luma-light.png",
        "runway-dark" => "runway-dark.png",
        "runway-light" => "runway-light.png",
        "midjourney-dark" => "midjourney-dark.svg",
        "midjourney-light" => "midjourney-light.svg",
        "generic" => "generic.svg",
        _ => {
            let canon = brand::known_provider_id(&clean)?;
            if matches!(canon, "luma" | "luma-agents") {
                "luma-dark.png"
            } else if canon == "runway" {
                "runway-dark.png"
            } else {
                return ASSETS
                    .iter()
                    .find(|a| a.filename == format!("{canon}.{}", extension(canon)));
            }
        }
    };
    asset_by_filename(filename)
}

pub fn extension(cid: &str) -> &'static str {
    match cid {
        "cloudflare" | "fireworks" | "generic" | "huggingface" | "midjourney" | "openai"
        | "relay-fast" | "vidu" => "svg",
        _ => "png",
    }
}

/// Preserve exact original brand asset colors across all themes (no destructive invert filter).
#[cfg(test)]
pub fn is_monochrome(_cid: &str) -> bool {
    false
}

/// Transparent dark-glyph icons that need a crisp white rounded tile in Dark mode.
pub fn needs_light_backdrop(cid: &str) -> bool {
    matches!(cid, "pika" | "fal" | "qwen" | "deepinfra" | "udio")
}

/// Ultra-light icons that need a subtle dark slate tile in Light mode for contrast.
pub fn needs_dark_backdrop_light_mode(cid: &str) -> bool {
    matches!(cid, "pollinations" | "surplus")
}

fn has_theme_pair(cid: &str) -> bool {
    matches!(cid, "luma" | "luma-agents" | "runway" | "midjourney")
}

/// Map any provider ID or alias to its canonical icon key; unknown IDs fall back to `"generic"`.
pub fn canonical_id(id: &str) -> &'static str {
    brand::known_provider_id(id).unwrap_or("generic")
}

#[cfg(test)]
/// Render an authentic brand icon tile preserving original colors and dark/light pairs.
pub fn badge(provider_id: &str, size_class: &str, alt: &str) -> Html {
    let cid = canonical_id(provider_id);
    let base = String::new();
    let cls = format!("prov-icon {size_class}");
    if has_theme_pair(cid) {
        let ext = extension(cid);
        let asset_id = if cid == "luma-agents" { "luma" } else { cid };
        let dark_file = format!("{asset_id}-dark.{ext}");
        let light_file = format!("{asset_id}-light.{ext}");
        let dark_src = format!(
            "{base}provider-icon/{dark_file}?v={}",
            asset_version(&dark_file)
        );
        let light_src = format!(
            "{base}provider-icon/{light_file}?v={}",
            asset_version(&light_file)
        );
        return html! {
            span class=(cls) data-provider=(cid) data-paired="1" {
                img.icon-dark src=(dark_src) alt=(alt) loading="eager" decoding="async";
                img.icon-light src=(light_src) alt=(alt) loading="eager" decoding="async";
            }
        };
    }
    let file = format!("{cid}.{}", extension(cid));
    let src = format!("{base}provider-icon/{file}?v={}", asset_version(&file));
    let light_bg = needs_light_backdrop(cid).then_some("1");
    let dark_light_bg = needs_dark_backdrop_light_mode(cid).then_some("1");
    html! {
        span class=(cls) data-provider=(cid) data-light-bg=[light_bg] data-dark-light-bg=[dark_light_bg] {
            img src=(src) alt=(alt) loading="eager" decoding="async";
        }
    }
}

/// Return JSON icon metadata for the Next.js Studio frontend without empty URLs.
pub fn icon_meta(provider_id: &str) -> serde_json::Value {
    let cid = canonical_id(provider_id);
    let ext = extension(cid);
    if has_theme_pair(cid) {
        let asset_id = if cid == "luma-agents" { "luma" } else { cid };
        let dark_file = format!("{asset_id}-dark.{ext}");
        let light_file = format!("{asset_id}-light.{ext}");
        serde_json::json!({
            "provider_id": cid,
            "paired": true,
            "dark_file": format!("provider-icon/{dark_file}?v={}", asset_version(&dark_file)),
            "light_file": format!("provider-icon/{light_file}?v={}", asset_version(&light_file)),
            "light_bg": false,
            "dark_light_bg": false,
        })
    } else {
        let file = format!("{cid}.{ext}");
        serde_json::json!({
            "provider_id": cid,
            "paired": false,
            "file": format!("provider-icon/{file}?v={}", asset_version(&file)),
            "light_bg": needs_light_backdrop(cid),
            "dark_light_bg": needs_dark_backdrop_light_mode(cid),
        })
    }
}

#[cfg(test)]
/// Render a route's serving provider icon, honoring a validated custom `iconUrl` when present.
pub fn route_badge(brand_info: &RouteBrand, size_class: &str, alt: &str) -> Html {
    if let Some(src) = brand_info
        .custom_icon_url
        .as_deref()
        .filter(|u| crate::config::managed::check_icon_url(u).is_ok())
    {
        let fallback = format!(
            "provider-icon/generic.svg?v={}",
            asset_version("generic.svg")
        );
        return html! {
            span class=(format!("prov-icon {size_class}")) data-provider="custom" data-custom-icon="1" {
                img src=(src) alt=(alt) loading="eager" decoding="async" referrerpolicy="no-referrer" data-fallback-src=(fallback);
            }
        };
    }
    badge(&brand_info.provider_id, size_class, alt)
}

#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;
