//! NovelAI's image API requires a deliberate human action for each submission.
use super::{Input, Operation, data, invalid, media_role};
use crate::{error::Result, media::Kind};
use serde_json::{Value, json};

pub const FIELDS: &str = "human_confirmed width height n_samples steps scale sampler seed negative_prompt image_format noise_schedule params_version cfg_rescale dynamic_thresholding qualityToggle sm sm_dyn ucPreset prefer_brownian deliberate_euler_ancestral_bug skip_cfg_above_sigma legacy legacy_v3_extend add_original_image strength noise extra_noise_seed color_correct straight_alpha transparent_background effort prefer_same_outfit director_reference_type tag_hint_qt tag_hint_transparent_background tag_hint_uc_preset v4_prompt v4_negative_prompt characters director_reference_descriptions director_reference_strength_values director_reference_secondary_strength_values director_reference_information_extracted controlnet_model controlnet_strength reference_image_multiple reference_information_extracted_multiple reference_strength_multiple upscale upscaled_enhance img2img";

fn points(value: &Value) -> bool {
    value.as_array().is_some_and(|list| {
        !list.is_empty()
            && list.len() <= 16
            && list.iter().all(|point| {
                point.as_object().is_some_and(|o| o.len() == 2)
                    && ["x", "y"].iter().all(|axis| unit(&point[*axis]))
            })
    })
}
fn unit(v: &Value) -> bool {
    v.as_f64().is_some_and(|x| (0.0..=1.0).contains(&x))
}
fn text(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.len() <= 65536 && !s.contains('\0'))
}

fn captions(value: &Value) -> bool {
    captions_with_limit(value, 16)
}

fn character_limit(model: &str) -> usize {
    match model {
        "nai-diffusion-5-full" | "nai-diffusion-5-curated" | "nai-diffusion-5-full-inpainting" => 22,
        id if id.starts_with("nai-diffusion-4-") => 6,
        _ => 0,
    }
}

fn captions_with_limit(value: &Value, max_characters: usize) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    object.iter().all(|(key, v)| match key.as_str() {
        "use_coords" | "use_order" | "legacy_uc" => v.is_boolean(),
        "caption" => v.as_object().is_some_and(|cap| {
            cap.iter().all(|(key, v)| match key.as_str() {
                "base_caption" => text(v),
                "char_captions" => v.as_array().is_some_and(|a| {
                    a.len() <= max_characters
                        && a.iter().all(|item| {
                            text(&item["char_caption"])
                                && points(&item["centers"])
                                && item.as_object().is_some_and(|o| o.len() == 2)
                        })
                }),
                _ => false,
            })
        }),
        _ => false,
    }) && value["caption"].is_object()
}

fn expand_characters(params: &mut Value, prompt: &str, max_characters: usize) -> Result<()> {
    let Some(people) = params
        .as_object_mut()
        .and_then(|map| map.remove("characters"))
    else {
        return Ok(());
    };
    if max_characters == 0 {
        return Err(invalid("This model does not support character prompting."));
    }
    let people = people
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= max_characters)
        .ok_or_else(|| {
            invalid(&format!(
                "Add between 1 and {max_characters} distinct character descriptions."
            ))
        })?;
    if params.get("v4_prompt").is_some() || params.get("v4_negative_prompt").is_some() {
        return Err(invalid(
            "Supply character cards or native caption objects, not both.",
        ));
    }
    let mut positive = vec![];
    let mut negative = vec![];
    for person in people {
        if !text(&person["description"])
            || !points(&person["centers"])
            || person.get("avoid").is_some_and(|v| !text(v))
            || person.as_object().is_none_or(|v| {
                v.keys()
                    .any(|k| !matches!(k.as_str(), "description" | "centers" | "avoid"))
            })
        {
            return Err(invalid(
                "Give each character a description and a center with x and y between 0 and 1.",
            ));
        }
        positive.push(json!({"char_caption":person["description"],"centers":person["centers"]}));
        negative.push(json!({"char_caption":person["avoid"].as_str().unwrap_or_default(),"centers":person["centers"]}));
    }
    params["v4_prompt"] = json!({"caption":{"base_caption":prompt,"char_captions":positive},"use_coords":true,"use_order":true});
    params["v4_negative_prompt"] = json!({"caption":{"base_caption":params["negative_prompt"].as_str().unwrap_or_default(),"char_captions":negative},"use_coords":true,"use_order":true});
    Ok(())
}

fn validate(key: &str, value: &Value) -> bool {
    let int = |min, max| value.as_u64().is_some_and(|n| (min..=max).contains(&n));
    match key {
        "width" | "height" => int(1, 16384),
        "steps" => int(1, 250),
        "n_samples" => int(1, 8),
        "seed" | "extra_noise_seed" | "params_version" | "ucPreset" | "tag_hint_qt"
        | "tag_hint_uc_preset" => value.is_u64(),
        "scale" | "skip_cfg_above_sigma" => {
            value.as_f64().is_some_and(|n| (0.0..=100.0).contains(&n))
        }
        "strength" | "noise" | "cfg_rescale" | "controlnet_strength" => unit(value),
        "image_format" => matches!(value.as_str(), Some("png" | "webp")),
        "effort" => matches!(value.as_str(), Some("medium" | "high")),
        "director_reference_type" => matches!(
            value.as_str(),
            Some("character" | "style" | "character&style" | "outfit")
        ),
        "transparent_background" | "prefer_same_outfit" => value.is_boolean(),
        "sampler" | "noise_schedule" | "negative_prompt" | "controlnet_model" => text(value),
        "v4_prompt" | "v4_negative_prompt" => captions(value),
        "director_reference_descriptions" => {
            value.as_array().is_some_and(|vs| vs.iter().all(captions))
        }
        "director_reference_strength_values"
        | "director_reference_secondary_strength_values"
        | "director_reference_information_extracted"
        | "reference_strength_multiple"
        | "reference_information_extracted_multiple" => {
            value.as_array().is_some_and(|vs| vs.iter().all(unit))
        }
        "reference_image_multiple" => value.as_array().is_some_and(|vs| {
            !vs.is_empty()
                && vs.len() <= 16
                && vs.iter().all(|item| {
                    item.as_str().is_some_and(|s| {
                        !s.is_empty()
                            && s.len() <= 2_000_000
                            && s.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
                    })
                })
        }),
        "upscale" => value
            .as_object()
            .is_some_and(|o| o.len() == 1 && value["declared_blur_sigma"].is_number()),
        "img2img" => value.as_object().is_some_and(|o| {
            o.iter().all(|(k, v)| {
                matches!(
                    k.as_str(),
                    "strength" | "noise" | "extra_noise_seed" | "color_correct"
                ) && validate(k, v)
            })
        }),
        _ => value.is_boolean(),
    }
}

pub(super) fn tool_fields(model: &str) -> Option<&'static str> {
    match model {
        "augment-image" => Some("human_confirmed req_type width height defry"),
        "remove-background" => Some("human_confirmed model seed effort"),
        "upscale" => Some("human_confirmed model declared_blur_sigma"),
        _ => None,
    }
}

pub(super) fn control_specs() -> Value {
    let mut specs = json!({});
    for key in FIELDS.split_ascii_whitespace() {
        let kind = match key {
            "v4_prompt" | "v4_negative_prompt" | "upscale" | "img2img" => "object",
            "characters"
            | "director_reference_descriptions"
            | "director_reference_strength_values"
            | "director_reference_secondary_strength_values"
            | "director_reference_information_extracted"
            | "reference_image_multiple"
            | "reference_strength_multiple"
            | "reference_information_extracted_multiple" => "array",
            "width" | "height" | "n_samples" | "steps" | "seed" | "extra_noise_seed"
            | "params_version" | "ucPreset" | "tag_hint_qt" | "tag_hint_uc_preset" => "integer",
            "scale"
            | "noise"
            | "strength"
            | "cfg_rescale"
            | "controlnet_strength"
            | "skip_cfg_above_sigma" => "number",
            "image_format"
            | "effort"
            | "director_reference_type"
            | "sampler"
            | "noise_schedule"
            | "negative_prompt"
            | "controlnet_model" => "string",
            _ => "boolean",
        };
        specs[key] = json!({"type":kind});
    }
    specs["image_format"]["values"] = json!(["png", "webp"]);
    specs["effort"]["values"] = json!(["medium", "high"]);
    specs["director_reference_type"]["values"] =
        json!(["character", "style", "character&style", "outfit"]);
    specs
}

fn tool(input: &Input<'_>, mut params: Value) -> Result<Operation> {
    let model = &input.model.id;
    let source = input.one(Kind::Image, &["image", "base"])?;
    let allowed = tool_fields(model).ok_or_else(|| invalid("Choose an image tool."))?;
    if params.as_object().is_none_or(|m| {
        m.iter().any(|(k, v)| {
            !allowed.split_ascii_whitespace().any(|key| key == k)
                || !(super::valid_field(k, v) || k == "effort" && v.is_u64())
        })
    }) {
        return Err(invalid("Check the settings for the selected image tool."));
    }
    if model == "augment-image" {
        if !matches!(
            params["req_type"].as_str(),
            Some("lineart" | "sketch" | "declutter" | "colorize" | "emotion" | "bg-removal")
        ) {
            return Err(invalid("Select an available Director Tool."));
        }
        for key in ["width", "height"] {
            super::field(&params, key)?;
        }
        if let Some(prompt) = &input.request.prompt {
            params["prompt"] = json!(prompt);
        }
    } else {
        super::field(&params, "model")?;
        if input.request.prompt.is_some() {
            return Err(invalid("This operation cannot receive a prompt."));
        }
    }
    params["image"] = json!(data(&source.url)?);
    Ok(Operation::new(format!("ai/{model}"), params))
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    if input.request.parameters["human_confirmed"] != true || input.request.request_id.is_none() {
        return Err(invalid(
            "A person must start each NovelAI request. Confirm this request and keep its ID.",
        ));
    }
    let mut params = input.parameters.clone();
    params
        .as_object_mut()
        .ok_or_else(|| invalid("Expected a settings object."))?
        .remove("human_confirmed");
    let mut op = if input.model.engine == "novel-tool" {
        tool(input, params)?
    } else {
        let id = &input.model.id;
        let prompt = input.prompt()?;
        let max_characters = character_limit(id);
        expand_characters(&mut params, prompt, max_characters)?;
        if !params.as_object().is_some_and(|m| {
            m.iter().all(|(k, v)| {
                FIELDS.split_ascii_whitespace().any(|field| field == k)
                    && if matches!(k.as_str(), "v4_prompt" | "v4_negative_prompt") {
                        captions_with_limit(v, max_characters)
                    } else {
                        validate(k, v)
                    }
            })
        }) {
            return Err(invalid(
                "Check the NovelAI setting names, caption fields and numeric ranges.",
            ));
        }
        for (key, value) in [
            ("width", json!(832)),
            ("height", json!(1216)),
            ("n_samples", json!(1)),
            ("steps", json!(28)),
            ("scale", json!(5.)),
            ("image_format", json!("png")),
        ] {
            if params.get(key).is_none() {
                params[key] = value;
            }
        }
        let mut directors = vec![];
        for r in input.refs {
            media_role(
                r,
                Kind::Image,
                &["image", "base", "mask", "director", "control"],
            )?;
            let field = match r.role.as_str() {
                "mask" => "mask",
                "control" => "controlnet_condition",
                "director" => {
                    directors.push(data(&r.url)?);
                    continue;
                }
                _ => "image",
            };
            if params.get(field).is_some() {
                return Err(invalid(
                    "Use one base image, mask and control image at most.",
                ));
            }
            params[field] = json!(data(&r.url)?);
        }
        for (prefix, count) in [
            ("director_reference_", directors.len()),
            (
                "reference_",
                params["reference_image_multiple"]
                    .as_array()
                    .map_or(0, Vec::len),
            ),
        ] {
            for (key, value) in params
                .as_object()
                .ok_or_else(|| invalid("Check NovelAI controls."))?
            {
                if key.starts_with(prefix) && value.as_array().is_some_and(|a| a.len() != count) {
                    return Err(invalid(
                        "Keep reference descriptions and weights in source order, one per reference.",
                    ));
                }
            }
        }
        if !directors.is_empty() {
            params["director_reference_images"] = json!(directors);
        }
        let inpaint = id.ends_with("-inpainting");
        let base = params.get("image").is_some();
        if (inpaint && (!base || params.get("mask").is_none()))
            || (!inpaint && params.get("mask").is_some())
        {
            return Err(invalid(
                "Use an inpainting model with both a base image and a mask.",
            ));
        }
        let action = if inpaint {
            "infill"
        } else if base {
            "img2img"
        } else {
            "generate"
        };
        Operation::new(
            "ai/generate-image",
            json!({"model":id,"input":prompt,"action":action,"parameters":params}),
        )
    };
    op.headers
        .insert("Accept".into(), "application/json".into());
    Ok(op)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::wire::tests_prepare::{model, png_data, prep, ref_item, req};

    #[test]
    fn novel_validators_cover_every_clause() {
        assert!(points(&json!([{"x":0.5,"y":0.5}])));
        assert!(!points(&json!([])));
        assert!(!points(&json!(
            (0..17)
                .map(|_| json!({"x":0.5,"y":0.5}))
                .collect::<Vec<_>>()
        )));
        assert!(!points(&json!([{"x":0.5}])));
        assert!(!points(&json!([{"x":1.5,"y":0.5}])));
        assert!(!points(&json!([{"x":-0.1,"y":0.5}])));
        assert!(!points(&json!("bad")));

        assert!(text(&json!("ok")));
        assert!(!text(&json!("a\0b")));
        assert!(!text(&json!("x".repeat(65537))));
        assert!(!text(&json!(12)));

        let cap = json!({"caption":{"base_caption":"b","char_captions":[{"char_caption":"c","centers":[{"x":0.2,"y":0.8}]}]},"use_coords":true,"use_order":false,"legacy_uc":false});
        assert!(captions(&cap));
        assert!(!captions(&json!("nope")));
        assert!(!captions(&json!({"use_coords":true})));
        assert!(!captions(
            &json!({"caption":{"base_caption":"b","extra":1}})
        ));
        assert!(!captions(
            &json!({"caption":{"char_captions":[{"char_caption":"c","centers":[{"x":0.5,"y":0.5}],"extra":1}]}})
        ));
        assert!(!captions(
            &json!({"caption":{"char_captions":(0..17).map(|_| json!({"char_caption":"c","centers":[{"x":0.5,"y":0.5}]})).collect::<Vec<_>>()}})
        ));
        assert!(!captions(&json!({"caption":{},"bogus":true})));

        assert!(validate("width", &json!(512)));
        assert!(!validate("width", &json!(0)));
        assert!(validate("steps", &json!(28)));
        assert!(validate("n_samples", &json!(1)));
        assert!(validate("seed", &json!(42)));
        assert!(validate("scale", &json!(5.0)));
        assert!(!validate("scale", &json!(101.0)));
        assert!(validate("strength", &json!(0.5)));
        assert!(validate("image_format", &json!("png")));
        assert!(!validate("image_format", &json!("bmp")));
        assert!(validate("sampler", &json!("k_euler")));
        assert!(validate("v4_prompt", &cap));
        assert!(validate("director_reference_descriptions", &json!([cap])));
        assert!(validate(
            "director_reference_strength_values",
            &json!([0.5])
        ));
        assert!(validate("reference_image_multiple", &json!(["QUJD"])));
        assert!(!validate("reference_image_multiple", &json!([])));
        assert!(!validate("reference_image_multiple", &json!(["*"])));
        assert!(!validate("reference_image_multiple", &json!([""])));
        assert!(validate("upscale", &json!({"declared_blur_sigma":1.0})));
        assert!(!validate(
            "upscale",
            &json!({"declared_blur_sigma":1.0,"x":2})
        ));
        assert!(validate(
            "img2img",
            &json!({"strength":0.4,"color_correct":true})
        ));
        assert!(!validate("img2img", &json!({"bad":1})));
        assert!(validate("sm", &json!(true)));
        assert!(!validate("sm", &json!(1)));
    }

    #[test]
    fn novel_prepare_and_tools_cover_every_branch() {
        let png = png_data();
        let img = ref_item(Kind::Image, "image", &png);
        let mask = ref_item(Kind::Image, "mask", &png);
        let ctrl = ref_item(Kind::Image, "control", &png);
        let dir = ref_item(Kind::Image, "director", &png);
        let conn = crate::compat::value::json!({});
        let nai = model(
            "novelai",
            "nai-diffusion-4-full",
            "novel-image",
            &["text-to-image", "image-to-image"],
            json!({"max_references":4,"mask":true}),
        );
        let inp = model(
            "novelai",
            "nai-diffusion-4-inpainting",
            "novel-image",
            &["image-to-image"],
            json!({"max_references":4,"mask":true}),
        );
        let tool_aug = model(
            "novelai",
            "augment-image",
            "novel-tool",
            &["image-to-image"],
            json!({"max_references":2}),
        );
        let tool_rm = model(
            "novelai",
            "remove-background",
            "novel-tool",
            &["image-to-image"],
            json!({"max_references":2}),
        );
        let tool_bad = model(
            "novelai",
            "unknown-tool",
            "novel-tool",
            &["image-to-image"],
            json!({"max_references":2}),
        );
        let iref = |r: &crate::media::fal::Reference| {
            crate::router::wire::tests_prepare::input_ref(
                r.kind,
                &r.role,
                "https://example.com/a.png",
            )
        };
        let call = |m: &crate::router::catalog::Model,
                    base: &crate::services::media_request::Request,
                    refs: &[crate::media::fal::Reference]| {
            let mut r = base.clone();
            r.references = refs.iter().map(iref).collect();
            prep(m, &r, refs, &conn)
        };

        let mut r = req(
            "text-to-image",
            Some("hero"),
            json!({"human_confirmed":true}),
            vec![],
        );
        r.request_id = None;
        assert!(prep(&nai, &r, &[], &conn).is_err());
        r.request_id = Some("id-1".into());
        assert!(prep(&nai, &r, &[], &conn).is_ok());

        let mut rc = r.clone();
        rc.parameters = json!({"human_confirmed":true,"characters":[{"description":"a","centers":[{"x":0.5,"y":0.5}],"avoid":"blur"}]});
        assert!(prep(&nai, &rc, &[], &conn).is_ok());
        rc.parameters = json!({"human_confirmed":true,"characters":[]});
        assert!(prep(&nai, &rc, &[], &conn).is_err());
        rc.parameters = json!({"human_confirmed":true,"characters":[{"description":"a","centers":[{"x":0.5,"y":0.5}]}],"v4_prompt":{}});
        assert!(prep(&nai, &rc, &[], &conn).is_err());
        rc.parameters = json!({"human_confirmed":true,"characters":[{"description":"a","centers":[{"x":0.5,"y":0.5}],"extra":1}]});
        assert!(prep(&nai, &rc, &[], &conn).is_err());
        rc.parameters = json!({"human_confirmed":true,"characters":[{"description":"a","centers":[{"x":0.5,"y":0.5}],"avoid":1}]});
        assert!(prep(&nai, &rc, &[], &conn).is_err());
        rc.parameters = json!({"human_confirmed":true,"bogus":1});
        assert!(prep(&nai, &rc, &[], &conn).is_err());
        rc.parameters = json!({"human_confirmed":true,"director_reference_strength_values":[0.5]});
        assert!(prep(&nai, &rc, &[], &conn).is_err());

        // refs: duplicate image, director, control, inpaint errors, valid infill & img2img
        let mut ri = req(
            "image-to-image",
            Some("hero"),
            json!({"human_confirmed":true}),
            vec![],
        );
        ri.request_id = Some("id-2".into());
        assert!(call(&nai, &ri, &[img.clone(), dir, ctrl]).is_ok());
        assert!(call(&nai, &ri, &[img.clone(), img.clone()]).is_err());
        assert!(call(&nai, &ri, &[img.clone(), mask.clone()]).is_err());
        assert!(call(&inp, &ri, std::slice::from_ref(&img)).is_err());
        assert!(call(&inp, &ri, &[img.clone(), mask]).is_ok());

        // novel-tool branches
        let mut rt = req(
            "image-to-image",
            Some("tint"),
            json!({"human_confirmed":true,"req_type":"lineart","width":64,"height":64}),
            vec![],
        );
        rt.request_id = Some("id-3".into());
        assert!(call(&tool_aug, &rt, std::slice::from_ref(&img)).is_ok());
        rt.parameters = json!({"human_confirmed":true,"req_type":"bad","width":64,"height":64});
        assert!(call(&tool_aug, &rt, std::slice::from_ref(&img)).is_err());
        rt.parameters = json!({"human_confirmed":true,"bad":1});
        assert!(call(&tool_aug, &rt, std::slice::from_ref(&img)).is_err());
        assert!(call(&tool_bad, &rt, std::slice::from_ref(&img)).is_err());
        rt.parameters = json!({"human_confirmed":true,"model":"rm","effort":1});
        assert!(call(&tool_rm, &rt, std::slice::from_ref(&img)).is_err());
        rt.prompt = None;
        assert!(call(&tool_rm, &rt, &[img]).is_ok());
    }

    #[test]
    fn novel_character_counts_follow_catalog_model_family() {
        let cat = crate::router::catalog::get().unwrap();
        let conn = crate::compat::value::json!({});
        let cards = |count| {
            (0..count)
                .map(|i| json!({"description":format!("person {i}"),"centers":[{"x":0.5,"y":0.5}],"avoid":format!("avoid {i}")}))
                .collect::<Vec<_>>()
        };
        let native_captions = |count| {
            json!({
                "caption":{"base_caption":"scene","char_captions":(0..count)
                    .map(|i| json!({"char_caption":format!("person {i}"),"centers":[{"x":0.5,"y":0.5}]}))
                    .collect::<Vec<_>>()},
                "use_coords":true,"use_order":true
            })
        };

        for (id, max) in [
            ("nai-diffusion-5-full", 22),
            ("nai-diffusion-5-curated", 22),
            ("nai-diffusion-4-5-full", 6),
            ("nai-diffusion-4-curated-preview", 6),
        ] {
            let m = cat.model("novelai", id).unwrap();
            assert_eq!(m.limits["max_characters"], json!(max));
            let mut r = req(
                "text-to-image",
                Some("scene"),
                json!({"human_confirmed":true,"characters":cards(max)}),
                vec![],
            );
            let op = prep(m, &r, &[], &conn).unwrap();
            let params = &op.data()["parameters"];
            let pos = params["v4_prompt"]["caption"]["char_captions"]
                .as_array()
                .unwrap();
            let neg = params["v4_negative_prompt"]["caption"]["char_captions"]
                .as_array()
                .unwrap();
            assert_eq!(pos.len(), max);
            assert_eq!(neg.len(), max);
            for i in 0..max {
                assert_eq!(pos[i]["char_caption"], format!("person {i}"));
                assert_eq!(neg[i]["char_caption"], format!("avoid {i}"));
            }
            r.parameters["characters"] = json!(cards(max + 1));
            assert!(prep(m, &r, &[], &conn).is_err());
            r.parameters = json!({
                "human_confirmed":true,
                "v4_prompt":native_captions(max),
                "v4_negative_prompt":native_captions(max)
            });
            assert!(prep(m, &r, &[], &conn).is_ok());
            for key in ["v4_prompt", "v4_negative_prompt"] {
                r.parameters[key] = native_captions(max + 1);
                assert!(prep(m, &r, &[], &conn).is_err());
                r.parameters[key] = native_captions(max);
            }
        }

        let legacy = cat.model("novelai", "nai-diffusion-3").unwrap();
        let mut r = req(
            "text-to-image",
            Some("scene"),
            json!({"human_confirmed":true,"characters":cards(1)}),
            vec![],
        );
        assert!(prep(legacy, &r, &[], &conn).is_err());
        r.parameters = json!({"human_confirmed":true,"v4_prompt":native_captions(1)});
        assert!(prep(legacy, &r, &[], &conn).is_err());
        r.parameters["v4_prompt"] = native_captions(0);
        assert!(prep(legacy, &r, &[], &conn).is_ok());

        let infill = cat.model("novelai", "nai-diffusion-5-full-inpainting").unwrap();
        let png = png_data();
        let refs = [
            ref_item(Kind::Image, "base", &png),
            ref_item(Kind::Image, "mask", &png),
        ];
        let mut r = req(
            "image-to-image",
            Some("scene"),
            json!({"human_confirmed":true,"characters":cards(22)}),
            vec![
                crate::router::wire::tests_prepare::input_ref(Kind::Image, "base", &png),
                crate::router::wire::tests_prepare::input_ref(Kind::Image, "mask", &png),
            ],
        );
        let op = prep(infill, &r, &refs, &conn).unwrap();
        assert_eq!(op.data()["action"], "infill");
        assert_eq!(
            op.data()["parameters"]["v4_prompt"]["caption"]["char_captions"]
                .as_array()
                .unwrap()
                .len(),
            22
        );
        r.parameters["characters"] = json!(cards(23));
        assert!(prep(infill, &r, &refs, &conn).is_err());
    }
}
