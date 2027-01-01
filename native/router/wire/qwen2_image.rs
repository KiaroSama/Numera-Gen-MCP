//! Synchronous DashScope Qwen-Image 2.0 contracts, kept apart from legacy Wan tasks.
use super::{Input, Operation, replies::artifact, unexpected};
use crate::{
    error::Result,
    media::{Kind, fal::Artifact},
    router::catalog::{Model, invalid},
};
use serde_json::{Value, json};

pub(super) const FIELDS: &str = "size resolution n seed negative_prompt prompt_extend watermark";

pub(super) fn handles(row: &Model) -> bool {
    row.provider == "qwen"
        && row.engine == "qwen-image"
        && matches!(
            row.id.as_str(),
            "qwen-image-2.0-pro"
                | "qwen-image-2.0-pro-2026-06-22"
                | "qwen-image-2.0-pro-2026-04-22"
                | "qwen-image-2.0-pro-2026-03-03"
                | "qwen-image-2.0"
                | "qwen-image-2.0-2026-03-03"
        )
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    let p = input.parameters;
    let bad = || invalid("Choose valid Qwen-Image 2.0 image controls.");
    let obj = p.as_object().ok_or_else(bad)?;
    if obj
        .keys()
        .any(|k| !FIELDS.split_ascii_whitespace().any(|field| field == k))
        || p.get("n")
            .is_some_and(|v| !v.as_u64().is_some_and(|n| (1..=6).contains(&n)))
        || p.get("seed")
            .is_some_and(|v| !v.as_u64().is_some_and(|n| n <= 2_147_483_647))
        || p.get("negative_prompt")
            .is_some_and(|v| !v.as_str().is_some_and(|s| s.chars().count() <= 500))
        || ["prompt_extend", "watermark"]
            .iter()
            .any(|k| p.get(*k).is_some_and(|v| !v.is_boolean()))
        || (p.get("size").is_some() && p.get("resolution").is_some())
    {
        return Err(bad());
    }
    let mut params = json!({});
    for k in ["n", "seed", "negative_prompt", "prompt_extend", "watermark"] {
        if let Some(v) = p.get(k) {
            params[k] = v.clone();
        }
    }
    if let Some(size) = p.get("size") {
        let (w, h) = size
            .as_str()
            .and_then(|s| s.split_once('*').or_else(|| s.split_once('x')))
            .ok_or_else(bad)?;
        let w = w.parse::<u64>().map_err(|_| bad())?;
        let h = h.parse::<u64>().map_err(|_| bad())?;
        if !(1..=32768).contains(&w)
            || !(1..=32768).contains(&h)
            || !w
                .checked_mul(h)
                .is_some_and(|n| (262_144..=4_194_304).contains(&n))
        {
            return Err(bad());
        }
        params["size"] = json!(format!("{w}*{h}"));
    } else if let Some(resolution) = p.get("resolution") {
        params["size"] = json!(match resolution.as_str() {
            Some("1K") => "1024*1024",
            Some("2K") => "2048*2048",
            _ => return Err(bad()),
        });
    }
    let mut content = Vec::new();
    if input.request.mode == "image-to-image" {
        let images = input.images()?;
        if !(1..=3).contains(&images.len()) {
            return Err(invalid(
                "Qwen-Image 2.0 accepts one to three source images.",
            ));
        }
        for image in images {
            if image.starts_with("data:")
                && super::data(image)?.len() > 10_000_000usize.div_ceil(3) * 4
            {
                return Err(invalid(
                    "Qwen-Image 2.0 source images must be at most 10 MB.",
                ));
            }
            content.push(json!({"image":image}));
        }
    }
    content.push(json!({"text":input.prompt()?}));
    Ok(Operation::new(
        "services/aigc/multimodal-generation/generation",
        json!({"model":input.model.id,"input":{"messages":[{"role":"user","content":content}]},"parameters":params}),
    ))
}

pub(super) fn parse(obj: &Value) -> Result<Vec<Artifact>> {
    let choices = obj["output"]["choices"]
        .as_array()
        .ok_or_else(unexpected)?;
    let [choice] = choices.as_slice() else {
        return Err(unexpected());
    };
    if choice["finish_reason"] != "stop" || choice["message"]["role"] != "assistant" {
        return Err(unexpected());
    }
    let content = choice["message"]["content"]
        .as_array()
        .ok_or_else(unexpected)?;
    if !(1..=6).contains(&content.len())
        || obj["usage"]["image_count"].as_u64() != Some(content.len() as u64)
        || obj["code"].as_str().is_some_and(|s| !s.is_empty())
    {
        return Err(unexpected());
    }
    content
        .iter()
        .map(|part| {
            let url = part["image"]
                .as_str()
                .filter(|s| s.starts_with("https://"))
                .ok_or_else(unexpected)?;
            let mut image = artifact(Kind::Image, url)?;
            image.reported_mime = Some("image/png".into());
            Ok(image)
        })
        .collect()
}

#[cfg(test)]
#[path = "qwen2_image_tests.rs"]
mod tests;
