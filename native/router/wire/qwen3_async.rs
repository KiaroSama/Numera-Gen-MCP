//! Native asynchronous DashScope contract for the two direct Qwen-Image 3.0 models.
use super::{Input, Operation, Outcome, replies::{artifact, values}, unexpected};
use crate::{error::Result, media::Kind, router::catalog::{Model, invalid}};
use serde_json::{Value, json};

pub(super) fn handles(model: &Model) -> bool {
    model.provider == "qwen"
        && model.engine == "qwen-image"
        && matches!(model.id.as_str(), "qwen-image-3.0" | "qwen-image-3.0-pro")
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    let p = input.parameters;
    let bad = || invalid("Choose valid Qwen-Image 3.0 parameters.");
    let fields = ["size", "n", "seed", "negative_prompt", "prompt_extend", "watermark"];
    let map = p.as_object().ok_or_else(bad)?;
    if map.keys().any(|k| !fields.contains(&k.as_str()))
        || p.get("n").is_some_and(|v| !v.as_u64().is_some_and(|n| (1..=6).contains(&n)))
        || p.get("seed").is_some_and(|v| !v.as_u64().is_some_and(|n| n <= 2_147_483_647))
        || p.get("negative_prompt").is_some_and(|v| !v.is_string())
        || ["prompt_extend", "watermark"].iter().any(|k| p.get(*k).is_some_and(|v| !v.is_boolean()))
    {
        return Err(bad());
    }
    let mut params = p.clone();
    if let Some(size) = p.get("size") {
        let (w, h) = size.as_str()
            .and_then(|s| s.split_once('*').or_else(|| s.split_once('x')))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?)))
            .ok_or_else(bad)?;
        let area = w.checked_mul(h).ok_or_else(bad)?;
        if !(262_144..=4_194_304).contains(&area)
            || w.max(h) > 8 * w.min(h)
        {
            return Err(bad());
        }
        params["size"] = json!(format!("{w}*{h}"));
    }
    let mut content = Vec::new();
    match input.request.mode.as_str() {
        "text-to-image" if input.refs.is_empty() => {}
        "image-to-image" if (1..=3).contains(&input.refs.len()) => {
            for image in input.images()? {
                content.push(json!({"image":image}));
            }
        }
        _ => return Err(invalid("Qwen-Image 3.0 accepts one to three edit references.")),
    }
    content.push(json!({"text": input.prompt()?}));
    let mut op = Operation::new(
        "services/aigc/image-generation/generation",
        json!({"model":input.model.id,"input":{"messages":[{"role":"user","content":content}]},"parameters":params}),
    );
    op.headers.insert("X-DashScope-Async".into(), "enable".into());
    Ok(op)
}

/// An already-issued task keeps its original engine and poll path. The legacy results
/// envelope is still handled by the existing decoder; the documented 3.0 choices
/// envelope is decoded here and never interpreted as a legacy result.
pub(super) fn parse_choices(obj: &Value, handle: &Value) -> Result<Outcome> {
    if obj["output"]["task_id"] != handle["id"] {
        return Err(unexpected());
    }
    let mut items = Vec::new();
    for choice in values(&obj["output"]["choices"])? {
        if choice["finish_reason"] != "stop" || choice["message"]["role"] != "assistant" {
            return Err(unexpected());
        }
        for part in values(&choice["message"]["content"])? {
            let image = part["image"].as_str().ok_or_else(unexpected)?;
            if !image.starts_with("https://") {
                return Err(unexpected());
            }
            items.push(artifact(Kind::Image, image)?);
        }
    }
    if items.is_empty() || items.len() > 6
        || obj["usage"]["output_image_count"].as_u64() != Some(items.len() as u64)
    {
        return Err(unexpected());
    }
    Ok(Outcome::Complete(items))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compat::value::Value as ConfigValue, router::wire::Reference, services::media_request::{Request, Reference as RequestRef}};

    #[test]
    fn direct_qwen3_phases_use_documented_envelopes() {
        for id in ["qwen-image-3.0", "qwen-image-3.0-pro"] {
            let catalog = crate::router::catalog::get().unwrap();
            let row = catalog.model("qwen", id).unwrap();
            let conn = ConfigValue::from_serde(&json!({})).unwrap();
            let mut req = Request {
                request_id: Some("fixture".into()),
                connection: Some("qwen".into()),
                model: Some(id.into()),
                mode: "text-to-image".into(),
                prompt: Some("a cat".into()),
                parameters: json!({}),
                references: Vec::new(),
                wait: true,
                output_subdirectory: None,
                filename_prefix: None,
            };
            let p = json!({"size":"1024x1024","n":2,"prompt_extend":false});
            let op = Input { model:row, request:&req, refs:&[], parameters:&p, connection:&conn }.prepare().unwrap();
            assert_eq!(op.path, "services/aigc/image-generation/generation");
            assert_eq!(op.headers["X-DashScope-Async"], "enable");
            assert_eq!(op.data(), &json!({"model":id,"input":{"messages":[{"role":"user","content":[{"text":"a cat"}]}]},"parameters":{"size":"1024*1024","n":2,"prompt_extend":false}}));
            req.mode = "image-to-image".into();
            let urls = ["https://example.com/a.png", "https://example.com/b.png"];
            req.references = urls.iter().map(|s| RequestRef { kind:Kind::Image, role:"image".into(), output_id:None, path:None, url:Some((*s).into()), data_url:None }).collect();
            let refs: Vec<_> = urls.iter().map(|s| Reference {kind:Kind::Image, role:"image".into(), url:(*s).into()}).collect();
            let op = prepare(&Input {model:row,request:&req,refs:&refs,parameters:&p,connection:&conn}).unwrap();
            assert_eq!(op.data()["input"]["messages"][0]["content"], json!([{"image":urls[0]},{"image":urls[1]},{"text":"a cat"}]));
            assert!(prepare(&Input {model:row,request:&req,refs:&[],parameters:&p,connection:&conn}).is_err());
            for bad in [json!({"n":7}),json!({"seed":-1}),json!({"size":"1*10"}),json!({"stream":true})] {
                assert!(prepare(&Input {model:row,request:&req,refs:&refs,parameters:&bad,connection:&conn}).is_err());
            }
        }
        let obj = json!({"output":{"task_id":"task1","choices":[{"finish_reason":"stop","message":{"role":"assistant","content":[{"image":"https://example.com/a.png"},{"image":"https://example.com/b.png"}]}}]},"usage":{"output_image_count":2}});
        let handle = json!({"id":"task1"});
        let Outcome::Complete(items) = parse_choices(&obj,&handle).unwrap() else { panic!("expected images") };
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].url, "https://example.com/b.png");
        assert!(parse_choices(&obj,&json!({"id":"wrong"})).is_err());
        let mut bad = obj;
        bad["usage"]["output_image_count"] = json!(1);
        assert!(parse_choices(&bad,&handle).is_err());
    }
}
