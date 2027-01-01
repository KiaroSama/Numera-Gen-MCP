use super::{Input, Operation, data, invalid, media_role, rename};
use crate::{error::Result, media::Kind};
use serde_json::json;

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    let id = &input.model.id;
    let engine = input.model.engine.as_str();
    let edit = input.request.mode == "image-to-image";
    let mut obj = input.parameters.clone();
    if input.model.provider == "fireworks" && obj["n"].as_u64().is_some_and(|n| n > 1) {
        return Err(invalid(
            "Fireworks serverless FLUX supports 1 image per request (n=1).",
        ));
    }
    if super::direct_fireworks_schnell(input.model, input.connection["baseUrl"].as_str()) {
        // The direct Fireworks workflow is not an OpenAI Images endpoint.
        if edit || !input.refs.is_empty() {
            return Err(invalid("Fireworks Schnell is text-to-image only."));
        }
        let data = obj.as_object_mut().ok_or_else(|| invalid("Enter image parameters."))?;
        if data.remove("n").is_some_and(|n| n != json!(1)) {
            return Err(invalid("Fireworks Schnell generates one image per request."));
        }
        if data.remove("output_format").is_some_and(|f| f != json!("png")) {
            return Err(invalid("Fireworks Schnell JSON returns PNG. Select PNG output."));
        }
        if let Some(size) = data.remove("size") {
            if size != json!("1024x1024")
                || data.get("aspect_ratio").is_some_and(|a| a != "1:1")
            {
                return Err(invalid("Use aspect_ratio instead of explicit dimensions for Fireworks Schnell."));
            }
            data.insert("aspect_ratio".into(), json!("1:1"));
        }
        if data.keys().any(|k| !matches!(
            k.as_str(),
            "aspect_ratio" | "guidance_scale" | "num_inference_steps" | "seed"
        )) {
            return Err(invalid("Choose only controls documented for Fireworks Schnell."));
        }
        if data.get("aspect_ratio").is_some_and(|a| !matches!(
            a.as_str(),
            Some("1:1" | "21:9" | "16:9" | "3:2" | "5:4" | "4:5" | "2:3" | "9:16" | "9:21" | "4:3" | "3:4")
        )) {
            return Err(invalid("Choose a documented Fireworks Schnell aspect ratio."));
        }
        data.insert("prompt".into(), json!(input.prompt()?));
        let mut op = Operation::new(format!("workflows/{id}/text_to_image"), obj);
        op.headers.insert("Accept".into(), "application/json".into());
        return Ok(op);
    }
    let path = if edit {
        "images/edits"
    } else {
        "images/generations"
    };
    if !matches!(engine, "venice-upscale") {
        obj["prompt"] = json!(input.prompt()?);
    }
    match engine {
        "openai-image" | "relay-image" | "ideogram" => {
            let ideogram = engine == "ideogram";
            if !ideogram {
                obj["model"] = json!(id);
            }
            let endpoint = if ideogram {
                match id.as_str() {
                    "ideogram-4.6" | "ideogram-4-6" => {
                        if let Some(q) = obj["quality"].as_str()
                            && !matches!(q, "very_low" | "low" | "medium" | "high")
                        {
                            return Err(invalid(
                                "Ideogram 4.6 quality must be very_low, low, medium, or high.",
                            ));
                        }
                        if input.refs.len() > 5 {
                            return Err(invalid("Ideogram 4.6 accepts up to 5 reference images."));
                        }
                        let mask_count = input.refs.iter().filter(|r| r.role == "mask").count();
                        if mask_count > 0 {
                            let non_mask_count = input.refs.len() - mask_count;
                            if mask_count > 1 || non_mask_count == 0 || non_mask_count > 4 {
                                return Err(invalid(
                                    "Ideogram 4.6 mask edits accept 1 base image, 1 mask, and up to 3 references.",
                                ));
                            }
                            if obj.get("size").is_some()
                                || obj.get("resolution").is_some()
                                || obj.get("aspect_ratio").is_some()
                            {
                                return Err(invalid(
                                    "Ideogram 4.6 mask edits derive dimensions from the base image; omit size, resolution, and aspect_ratio.",
                                ));
                            }
                        }
                        "v2/image/generate/ideogram-4-6"
                    }
                    "ideogram-4.5" | "ideogram-4-5" => "v2/image/generate/ideogram-4-5",
                    "ideogram-4.0" | "ideogram-4" => {
                        if edit {
                            return Err(invalid(
                                "Ideogram 4.0 supports text-to-image only. Select Ideogram 4.5 or 4.6 for edits.",
                            ));
                        }
                        "v2/image/generate/ideogram-4"
                    }
                    _ => {
                        return Err(invalid("This Ideogram model ID has no mapped v2 endpoint."));
                    }
                }
            } else {
                path
            };
            let mut op = Operation::new(endpoint, obj);
            op.multipart = edit || ideogram;
            let mut mask = false;
            for (index, r) in input.refs.iter().enumerate() {
                media_role(r, Kind::Image, &["base", "reference", "image", "mask"])?;
                if r.role == "mask" {
                    if index == 0 || mask || !r.url.starts_with("data:image/png;base64,") {
                        return Err(invalid("Place a single PNG mask after the source image."));
                    }
                    op.file("mask", r);
                    mask = true;
                } else {
                    op.file(if ideogram { "images" } else { "image[]" }, r);
                }
            }
            Ok(op)
        }
        "surplus-image" | "meta-image" | "grok-image" | "deep-image" | "uncensored-image" => {
            obj["model"] = json!(id);
            if engine == "grok-image" {
                obj["response_format"] = json!("b64_json");
            }
            if edit {
                let images = input.images()?;
                match engine {
                    "meta-image" => {
                        obj["images"] = json!(
                            images
                                .iter()
                                .map(|url| json!({"image_url":url}))
                                .collect::<Vec<_>>()
                        )
                    }
                    "grok-image" => {
                        let images = images
                            .iter()
                            .map(|url| json!({"type":"image_url","url":url}))
                            .collect::<Vec<_>>();
                        if images.len() == 1 {
                            obj["image"] = images[0].clone();
                        } else {
                            obj["images"] = json!(images);
                        }
                    }
                    "surplus-image" => {
                        if images.len() == 1 {
                            obj["image"] = json!(images[0]);
                        } else {
                            obj["input_images"] = json!(images);
                        }
                    }
                    _ => return Err(invalid("This model does not have an edit contract.")),
                }
            }
            Ok(Operation::new(
                if engine == "deep-image" && !edit {
                    "openai/images/generations"
                } else {
                    path
                },
                obj,
            ))
        }
        "openrouter-image" => {
            require_advertised_options(input)?;
            obj["model"] = json!(id);
            obj["provider"] = json!({"allow_fallbacks":false});
            if edit {
                let urls = input.images()?;
                obj["input_references"] = json!(
                    urls.iter()
                        .map(|url| json!({"type":"image_url","image_url":{"url":url}}))
                        .collect::<Vec<_>>()
                );
            }
            Ok(Operation::new("images", obj))
        }
        "vertex-imagen" => {
            if edit {
                return Err(invalid(
                    "Use Vertex Imagen edit-capable routes for image-to-image inputs.",
                ));
            }
            let mut params = json!({
                "sampleCount": obj["n"].as_u64().unwrap_or(1)
            });
            for (from, to) in [
                ("aspect_ratio", "aspectRatio"),
                ("negative_prompt", "negativePrompt"),
                ("seed", "seed"),
                ("enhance_prompt", "enhancePrompt"),
                ("person_generation", "personGeneration"),
            ] {
                if let Some(v) = obj.get(from) {
                    params[to] = v.clone();
                }
            }
            if let Some(fmt) = obj["output_format"].as_str() {
                let mime = match fmt {
                    "png" => "image/png",
                    "jpeg" | "jpg" => "image/jpeg",
                    _ => return Err(invalid("Choose PNG or JPEG output for Vertex Imagen.")),
                };
                params["outputOptions"] = json!({"mimeType": mime});
            }
            Ok(Operation::new(
                format!("{}:predict", vertex(input)?),
                json!({
                    "instances": [{"prompt": input.prompt()?}],
                    "parameters": params
                }),
            ))
        }
        "gemini-image" => {
            let mut parts = vec![json!({"text":input.prompt()?})];
            for r in input.refs {
                media_role(r, Kind::Image, &["image", "reference", "base"])?;
                let mime = r
                    .url
                    .strip_prefix("data:")
                    .and_then(|s| s.split_once(';'))
                    .map(|(s, _)| s)
                    .ok_or_else(|| invalid("Expected an inline reference."))?;
                parts.push(json!({"inlineData":{"mimeType":mime,"data":data(&r.url)?}}));
            }
            let mut image = json!({});
            let mut config = json!({"responseModalities":["IMAGE"]});
            for (key, dest) in [("resolution", "imageSize"), ("aspect_ratio", "aspectRatio")] {
                if let Some(value) = obj.get(key) {
                    image[dest] = value.clone();
                }
            }
            for key in ["seed", "temperature"] {
                if let Some(value) = obj.get(key) {
                    config[key] = value.clone();
                }
            }
            if image != json!({}) {
                config["imageConfig"] = image;
            }
            let path = if input.model.provider == "vertex" {
                format!("{}:generateContent", vertex(input)?)
            } else {
                format!("models/{id}:generateContent")
            };
            Ok(Operation::new(
                path,
                json!({"contents":[{"role":"user","parts":parts}],"generationConfig":config}),
            ))
        }
        "bfl-image" => {
            if edit && id == "flux-2-pro" {
                for (i, url) in input.images()?.into_iter().enumerate() {
                    let field = if i == 0 {
                        "input_image".to_owned()
                    } else {
                        format!("input_image_{}", i + 1)
                    };
                    obj[field] = json!(data(url)?);
                }
            } else if edit {
                let mut images = Vec::new();
                for r in input.refs {
                    media_role(r, Kind::Image, &["image", "reference", "mask", "base"])?;
                    if r.role == "mask" {
                        if images.is_empty() {
                            return Err(invalid("Place the mask after the source."));
                        }
                        obj["mask"] = json!(data(&r.url)?);
                    } else {
                        images.push(data(&r.url)?);
                    }
                }
                obj["images"] = json!(images);
            }
            Ok(Operation::new(id.as_str(), obj))
        }
        "venice-image" => {
            obj["model"] = json!(id);
            if obj["return_binary"] == true && obj["variants"].as_u64().is_some_and(|n| n > 1) {
                return Err(invalid("Choose JSON results for several images."));
            }
            if input.model.limits["resolutions"].is_null() && obj.get("resolution").is_some() {
                return Err(invalid("This model does not advertise resolution tiers."));
            }
            Ok(Operation::new("image/generate", obj))
        }
        "venice-edit" => {
            if id == "venice-bg-remove" {
                let images = input.images()?;
                obj["image"] = json!(images[0]);
                return Ok(Operation::new("image/background-remove", obj));
            }
            if id == "venice-multi-edit" {
                let images = input.images()?;
                obj["images"] = json!(images);
                return Ok(Operation::new("image/multi-edit", obj));
            }
            let images = input.images()?;
            if images.len() == 1 {
                obj["model"] = json!(id);
                obj["image"] = json!(images[0]);
                Ok(Operation::new("image/edit", obj))
            } else {
                if input.model.limits["combineImages"] != true {
                    return Err(invalid("This model accepts one source image."));
                }
                obj["modelId"] = json!(id);
                obj["images"] = json!(images);
                Ok(Operation::new("image/multi-edit", obj))
            }
        }
        "venice-upscale" => {
            if input.request.prompt.is_some() {
                return Err(invalid("Use enhancePrompt for upscaling."));
            }
            let r = input.one(Kind::Image, &["image", "base"])?;
            obj["image"] = json!(data(&r.url)?);
            if !matches!(obj["scale"].as_u64(), Some(2 | 4)) {
                return Err(invalid("Choose 2× or 4× upscaling."));
            }
            Ok(Operation::new("image/upscale", obj))
        }
        "pixai-image" => {
            if id == "tsubaki-inpaint" {
                let img = input.one(Kind::Image, &["image", "base"])?;
                obj["image"] = json!(img.url);
                if let Some(mask) = input.refs.iter().find(|r| r.role == "mask") {
                    obj["mask"] = json!(mask.url);
                }
                return Ok(Operation::new("image/inpaint", obj));
            }
            obj["modelVersionId"] = json!(id);
            if obj.get("batchSize").is_none() {
                obj["batchSize"] = json!(1);
            }
            Ok(Operation::new("image/create", obj))
        }
        "firefly-image" => {
            obj["modelId"] = json!("firefly_image");
            rename(&mut obj, "resolution", "resolutionLevel");
            rename(&mut obj, "aspect_ratio", "aspectRatio");
            if edit {
                input.one(Kind::Image, &["image", "base", "reference"])?;
                if obj.get("aspectRatio").is_some() && obj["aspectRatio"] != "auto" {
                    return Err(invalid("Use auto aspect ratio for Firefly instruct edits."));
                }
                obj["referenceBlobs"] = json!([{"source":{"url":input.public(0)?}}]);
            }
            let mut op = Operation::new("v4/images/generate-async", obj);
            op.headers.insert("x-model-version".into(), "image5".into());
            Ok(op)
        }
        "civitai" => {
            let (default_engine, default_model) = match id.split_once('/') {
                Some(("flux1", _)) => ("flux1", "dev"),
                Some(("sdxl", _)) => ("sdxl", "base"),
                Some(("pony", _)) => ("sdxl", "pony"),
                Some(("illustrious", _)) => ("sdxl", "illustrious"),
                _ => ("flux2", "klein"),
            };
            let mut settings = json!({"engine":default_engine,"model":default_model,"operation":"createImage","modelVersion":"4b","width":1024,"height":1024,"cfgScale":5,"steps":20});
            for (k, v) in obj
                .as_object()
                .ok_or_else(|| invalid("Expected parameters."))?
            {
                settings[k] = v.clone();
            }
            let mut op = Operation::new(
                "consumer/workflows",
                json!({"steps":[{"$type":"imageGen","input":settings}]}),
            );
            op.query = json!({"whatif":"false","wait":"0"});
            Ok(op)
        }
        "hf-image" => Ok(Operation::new(
            id.as_str(),
            json!({"inputs":input.prompt()?,"parameters":input.parameters}),
        )),
        _ => Err(invalid(
            "The selected provider has no image request contract.",
        )),
    }
}

fn require_advertised_options(input: &Input<'_>) -> Result<()> {
    for key in input
        .parameters
        .as_object()
        .ok_or_else(|| invalid("Use an object for image options."))?
        .keys()
    {
        if input.model.limits["parameters"].get(key).is_none() {
            return Err(invalid(
                "This endpoint does not advertise that image option.",
            ));
        }
    }
    Ok(())
}

pub(super) fn vertex(input: &Input<'_>) -> Result<String> {
    let field = |key: &str| {
        input.connection[key]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 128
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .ok_or_else(|| invalid("Check the Vertex project and location."))
    };
    Ok(format!(
        "projects/{}/locations/{}/publishers/google/models/{}",
        field("projectId")?,
        field("location")?,
        input.model.id
    ))
}
