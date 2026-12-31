//! The planner never fetches a reference, reads a key or submits a job.
use super::catalog::{self, Model, invalid, opt};
use crate::{config::Config, error::Result, media::Kind, services::media_request::Request};
use serde_json::{Value, json};

fn output(prompt: &str) -> &'static str {
    let text = prompt.to_lowercase();
    let words = text
        .split(|c: char| !c.is_alphanumeric())
        .collect::<std::collections::HashSet<_>>();
    for (kind, terms) in [
        ("3d", &["3d", "mesh", "glb", "مجسمه", "سه‌بعدی"][..]),
        (
            "video",
            &[
                "video",
                "movie",
                "animate",
                "footage",
                "clip",
                "ویدیو",
                "ویدئو",
                "فیلم",
                "انیمیشن",
            ][..],
        ),
        (
            "audio",
            &[
                "audio",
                "music",
                "speech",
                "narrate",
                "sound",
                "voice",
                "sfx",
                "صدا",
                "موسیقی",
                "گفتار",
            ][..],
        ),
    ] {
        if terms.iter().any(|t| words.contains(t))
            || (kind == "3d" && (text.contains("سه بعدی") || text.contains("سه‌بعدی")))
        {
            return kind;
        }
    }
    "image"
}

pub fn propose_mode(args: &Value, row: Option<&Model>) -> Result<String> {
    if let Some(mode) = opt(args, "mode")?.filter(|s| *s != "auto") {
        if !crate::config::media::MODES.contains(&mode) {
            return Err(invalid("Choose a supported generation mode."));
        }
        return Ok(mode.to_owned());
    }
    let prompt = args["prompt"].as_str().unwrap_or("");
    let output = opt(args, "output")?
        .filter(|s| *s != "auto")
        .unwrap_or_else(|| {
            let inferred = output(prompt);
            if inferred == "image"
                && let Some(row) = row
            {
                let kinds = row.outputs();
                if kinds.len() == 1 {
                    return kinds[0];
                }
            }
            inferred
        });
    if !crate::config::media::OUTPUT_TYPES.contains(&output) {
        return Err(invalid("Choose image, video, audio or 3D output."));
    }
    let refs = args
        .get("references")
        .map(|v| {
            v.as_array()
                .ok_or_else(|| invalid("References must be an ordered list."))
        })
        .transpose()?
        .map_or(&[][..], Vec::as_slice);
    let mut input = refs
        .iter()
        .find(|v| v["role"] != "mask")
        .and_then(|r| r["kind"].as_str())
        .unwrap_or("text");
    if refs.iter().any(|r| r["kind"] == "3d") {
        input = "3d";
    } else if refs.iter().any(|r| r["kind"] == "video") {
        input = "video";
    } else if refs.iter().any(|r| r["kind"] == "image") {
        input = "image";
    }
    if args["parameters"]["draft_id"].is_string() {
        input = "video";
    }
    if args["parameters"]["firstFrameMediaId"].is_string() {
        input = "image";
    }
    if let Some(row) = row
        && row.engine == "replicate"
        && row.modes.len() == 1
        && row.modes[0].ends_with(&format!("-to-{output}"))
        && refs
            .iter()
            .any(|r| r["kind"].as_str() == row.modes[0].split_once("-to-").map(|m| m.0))
    {
        return Ok(row.modes[0].clone());
    }
    let mode = format!("{input}-to-{output}");
    if !crate::config::media::MODES.contains(&mode.as_str()) {
        return Err(invalid(
            "No supported mode matches this input. Select a mode explicitly.",
        ));
    }
    Ok(mode)
}

pub fn plan(config: &Config, args: &Value) -> Result<Value> {
    let catalog = catalog::get()?;
    let connected = opt(args, "connection")?
        .map(|id| config.select(Some(id)))
        .transpose()?;
    let conn = connected.as_ref().map(|p| &p.1);
    let preset = conn.and_then(|v| {
        v["provider"]
            .as_str()
            .or_else(|| (v["adapter"] == "fal-queue").then_some("fal"))
    });
    let provider = opt(args, "provider")?.or(preset);
    if preset.is_some() && preset != provider {
        return Err(invalid("Choose a connection from the named provider."));
    }
    if let Some(provider) = provider {
        catalog.provider(provider)?;
    }
    let selected = opt(args, "model")?.or_else(|| conn.and_then(|v| v["defaultModel"].as_str()));
    let canonical = if provider == Some("fal") {
        selected
            .map(|id| {
                super::fal_path::fal_selection_endpoint(id.into())
                    .map_err(|_| invalid("Choose a valid fal endpoint."))
            })
            .transpose()?
    } else {
        None
    };
    let selected = canonical.as_deref().or(selected);
    let row = match (provider, selected) {
        (Some(p), Some(m)) if p != "custom" => Some(catalog.model(p, m)?),
        _ => None,
    };
    let mode = propose_mode(args, row)?;
    let mut warnings = Vec::new();
    let suggested = catalog
        .all()
        .filter(|m| {
            provider.is_none_or(|p| p == m.provider)
                && m.modes.contains(&mode)
                && matches!(m.availability(), "api" | "local_workflow" | "gflow")
        })
        .filter(|m| {
            conn.is_none_or(|v| {
                crate::error::array(&v["configuredModels"])
                    .iter()
                    .any(|e| e["id"] == m.id.as_str())
            })
        })
        .take(12)
        .map(|m| json!({"provider":m.provider,"model":m.id,"name":m.name,"mode":mode}))
        .collect::<Vec<_>>();
    if row.is_some_and(|m| !m.modes.contains(&mode)) {
        warnings.push("This model does not accept the proposed mode. Choose a matching route.");
    }
    if row.is_some_and(|m| !matches!(m.availability(), "api" | "local_workflow" | "gflow")) {
        warnings.push("Open the provider page. This entry cannot submit a job.");
    }
    if let (Some(c), Some(name)) = (conn, selected)
        && !crate::error::array(&c["configuredModels"])
            .iter()
            .any(|m| m["id"] == name)
    {
        warnings.push("Enable this model on the connection before submitting.");
    }
    let supplied = args.get("parameters").cloned().unwrap_or_else(|| json!({}));
    let params = &match (conn, selected) {
        (Some(c), Some(id)) => crate::services::media_request::merge_parameters(c, id, &supplied)?,
        _ => supplied,
    };
    if let Some(m) = row
        && let Err(error) = check_dimensions(m, params)
    {
        warnings.push(if error.code == "invalid_input" {
            "Choose a size or duration listed for this route."
        } else {
            "Check this route's limits."
        });
    }
    let refs = args["references"].as_array().map_or(0, Vec::len);
    if !mode.starts_with("text-")
        && refs == 0
        && !params["draft_id"].is_string()
        && !params["firstFrameMediaId"].is_string()
    {
        warnings.push("Add a source in the role required by this mode.");
    }
    if mode.starts_with("text-") && refs > 0 {
        warnings.push("The selected text mode cannot silently discard your references.");
    }
    if let Some(m) = row {
        if m.limits["max_references"]
            .as_u64()
            .is_some_and(|limit| refs as u64 > limit)
        {
            warnings.push("The selected route has too few reference slots.");
        }
        if m.limits["public_urls"] == true && refs != 0 {
            warnings
                .push("Use existing public URLs. Local inputs are never uploaded automatically.");
        }
    }
    let fal_choice = if provider == Some("fal") {
        selected.and_then(|id| {
            let path = if mode == "image-to-image" {
                super::fal_path::fal_edit_endpoint(id.into())
            } else {
                super::fal_path::fal_selection_endpoint(id.into())
            }
            .ok()?;
            catalog
                .model("fal", &path)
                .ok()
                .filter(|m| m.modes.contains(&mode))
                .map(|m| m.id.clone())
        })
    } else {
        None
    };
    let reference_roles = if let Some(id) = selected
        && provider == Some("fal")
    {
        crate::media::fal::contract(id, &mode)
            .map(|c| c.required_roles)
            .unwrap_or_default()
    } else {
        roles(&mode)
    };
    let cost = selected.map(|id| super::usage::estimate_cost(row, id, params));
    let estimate = row.and_then(|m| {
        params["resolution"]
            .as_str()
            .and_then(|key| m.limits["hint_usd"][key].as_f64())
            .or_else(|| m.limits["unit_usd"].as_f64())
    });
    Ok(
        json!({"mode":mode,"provider":provider,"connection":connected.as_ref().map(|(id,_)|id),"model":selected,
        "route":row.map(Model::info),"required_roles":reference_roles,"suggestions":suggested,"fal_endpoint":fal_choice,
        "estimated_cost_usd":cost.as_ref().and_then(|v|v.estimated_usd),
        "cost_source":cost.as_ref().map(|v|&v.source),"cost_breakdown":cost.as_ref().map(|v|&v.breakdown),
        "warnings":warnings,"estimated_unit_usd":estimate,"checked":catalog::CHECKED,
        "documentation":provider.and_then(|p|catalog.provider(p).ok()).map(|p|&p.docs),
        "cost_confirmed":false,"submitted":false,"reference_count":refs}),
    )
}

fn roles(mode: &str) -> Vec<String> {
    match mode {
        "image-to-video" => vec!["first_frame".into()],
        "image-to-image" | "image-to-3d" | "image-to-audio" => vec!["image".into()],
        "audio-to-audio" | "audio-to-video" => vec!["audio".into()],
        "video-to-video" | "video-to-audio" => vec!["video".into()],
        "3d-to-3d" => vec!["mesh".into()],
        _ => Vec::new(),
    }
}

fn dimensions(row: &Model, w: u64, h: u64) -> Result<()> {
    let l = &row.limits;
    if !(1..=32768).contains(&w) || !(1..=32768).contains(&h) {
        return Err(invalid("Use positive bounded dimensions."));
    }
    let step = l["step"].as_u64().unwrap_or(1);
    let quantum = l["round_budget"].as_u64().unwrap_or(1);
    let pixels = w.div_ceil(quantum) * quantum * h.div_ceil(quantum) * quantum;
    if !w.is_multiple_of(step)
        || !h.is_multiple_of(step)
        || l["min_side"].as_u64().is_some_and(|v| w.min(h) < v)
        || l["max_side"].as_u64().is_some_and(|v| w.max(h) > v)
        || l["max_ratio"]
            .as_f64()
            .is_some_and(|v| w.max(h) as f64 / w.min(h) as f64 > v)
        || l["min_pixels"].as_u64().is_some_and(|v| pixels < v)
        || l["max_pixels"].as_u64().is_some_and(|v| pixels > v)
    {
        return Err(invalid(
            "Dimensions exceed the selected route's aspect ratio, step or pixel limits.",
        ));
    }
    Ok(())
}

pub fn check_dimensions(row: &Model, params: &Value) -> Result<()> {
    let limits = &row.limits;
    for (parameter, key) in [
        ("resolution", "resolutions"),
        ("aspect_ratio", "aspect_ratios"),
        ("quality", "qualities"),
        ("size", "sizes"),
        ("output_format", "formats"),
        ("voice", "voices"),
    ] {
        if let Some(v) = params.get(parameter)
            && (!v.is_string() || limits[key].as_array().is_some_and(|list| !list.contains(v)))
        {
            return Err(invalid(
                "An option is outside this provider's model-specific limits.",
            ));
        }
    }
    if row.engine != "replicate"
        && let Some(value) = params
            .get("duration")
            .or_else(|| params.get("duration_seconds"))
        && !(value.as_str() == Some("Auto")
            && limits["durations"]
                .as_array()
                .is_some_and(|list| list.iter().any(|item| item == "Auto")))
    {
        let number = value
            .as_u64()
            .or_else(|| value.as_str()?.strip_suffix('s')?.parse().ok())
            .filter(|n| *n > 0 && *n <= 86400)
            .ok_or_else(|| invalid("Use a whole duration in seconds."))?;
        if limits["min_duration"].as_u64().is_some_and(|v| number < v)
            || limits["max_duration"].as_u64().is_some_and(|v| number > v)
            || limits["durations"].as_array().is_some_and(|list| {
                !list.iter().any(|item| {
                    item.as_u64() == Some(number)
                        || item.as_str().is_some_and(|s| {
                            s.trim_end_matches('s').parse::<u64>().ok() == Some(number)
                        })
                })
            })
        {
            return Err(invalid("Select a duration supported by this model."));
        }
    }
    if let Some(size) = params["size"].as_str().filter(|s| s.contains('x')) {
        let (w, h) = size
            .split_once('x')
            .ok_or_else(|| invalid("Supply size as WIDTHxHEIGHT."))?;
        dimensions(
            row,
            w.parse().map_err(|_| invalid("Invalid width."))?,
            h.parse().map_err(|_| invalid("Invalid height."))?,
        )?;
    }
    if params.get("image_width").is_some() || params.get("image_height").is_some() {
        dimensions(
            row,
            params["image_width"]
                .as_u64()
                .ok_or_else(|| invalid("Supply a numeric width."))?,
            params["image_height"]
                .as_u64()
                .ok_or_else(|| invalid("Supply a numeric height."))?,
        )?;
    }
    if params.get("width").is_some() || params.get("height").is_some() {
        if params.get("size").is_some() || params.get("aspect_ratio").is_some() {
            return Err(invalid("Choose either dimensions or a preset size."));
        }
        dimensions(
            row,
            params["width"]
                .as_u64()
                .ok_or_else(|| invalid("Supply a numeric width."))?,
            params["height"]
                .as_u64()
                .ok_or_else(|| invalid("Supply a numeric height."))?,
        )?;
    }
    Ok(())
}

pub fn validate(row: &Model, request: &Request, params: &Value) -> Result<()> {
    row.require(&request.mode)?;
    check_dimensions(row, params)?;
    let mut counts = [0u64; 4];
    let mut masks = 0;
    for r in &request.references {
        if r.role == "mask" {
            masks += 1;
        }
        counts[match r.kind {
            Kind::Image => 0,
            Kind::Video => 1,
            Kind::Audio => 2,
            Kind::Model3d => 3,
        }] += 1;
    }
    let l = &row.limits;
    for (n, key) in counts
        .iter()
        .zip(["max_images", "max_videos", "max_audio", "max_meshes"])
    {
        if l[key].as_u64().is_some_and(|limit| *n > limit) {
            return Err(invalid("Too many references of this kind."));
        }
    }
    if masks > 1
        || (masks > 0 && row.engine != "deep-bria-video" && (l["mask"] != true || counts[0] < 2))
        || l["max_references"]
            .as_u64()
            .is_some_and(|max| request.references.len() as u64 > max)
    {
        return Err(invalid(
            "The selected mode cannot use all references or masks.",
        ));
    }
    let needs = match request.mode.split_once("-to-").map(|p| p.0) {
        Some("image") => Some(0),
        Some("video") => Some(1),
        Some("audio") => Some(2),
        Some("3d") => Some(3),
        _ => None,
    };
    if let Some(index) = needs {
        if counts[index] == 0 && !matches!(row.engine.as_str(), "kling-draft" | "pixai-video") {
            return Err(invalid("Add a source matching the selected mode."));
        }
    } else if !request.references.is_empty() {
        return Err(invalid("A text-only mode cannot use supplied references."));
    }
    let prompt_optional = matches!(
        row.engine.as_str(),
        "venice-voice-changer" | "deep-bria-video" | "runway-upscale"
    ) || crate::router::wire::contracts_ext::prompt_optional(row)
        || (row.engine == "venice-video" && request.mode == "video-to-video");
    let prompt_ok = match &request.prompt {
        None => true,
        Some(prompt) => {
            (!prompt.trim().is_empty() || prompt_optional)
                && !prompt.contains('\0')
                && !l["max_prompt"]
                    .as_u64()
                    .is_some_and(|v| prompt.chars().count() as u64 > v)
        }
    };
    if !prompt_ok {
        return Err(invalid(
            "The prompt is empty or exceeds this route's length limit.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::media_request::Reference as InputRef;

    fn mk_model(modes: &[&str], limits: Value) -> Model {
        Model {
            provider: "openai".into(),
            id: "gpt-image-2".into(),
            name: "gpt-image-2".into(),
            modes: modes.iter().map(|s| (*s).into()).collect(),
            engine: "openai-image".into(),
            limits,
            note: None,
        }
    }

    fn mk_req(mode: &str, prompt: Option<&str>, params: Value, refs: Vec<InputRef>) -> Request {
        Request {
            request_id: Some("r1".into()),
            connection: None,
            model: Some("gpt-image-2".into()),
            mode: mode.into(),
            prompt: prompt.map(str::to_owned),
            parameters: params,
            references: refs,
            wait: true,
            output_subdirectory: None,
            filename_prefix: None,
        }
    }

    fn iref(kind: Kind, role: &str) -> InputRef {
        InputRef {
            kind,
            role: role.into(),
            path: None,
            output_id: None,
            url: Some("https://example.com/a".into()),
            data_url: None,
        }
    }

    #[test]
    fn propose_mode_handles_keywords_precedence_and_errors() {
        assert_eq!(
            propose_mode(&json!({"mode":"text-to-video"}), None).unwrap(),
            "text-to-video"
        );
        assert!(propose_mode(&json!({"mode":"bad-mode"}), None).is_err());
        assert!(propose_mode(&json!({"output":"invalid"}), None).is_err());
        assert!(propose_mode(&json!({"references":"not-array"}), None).is_err());
        assert_eq!(
            propose_mode(&json!({"prompt":"make a video clip"}), None).unwrap(),
            "text-to-video"
        );
        assert_eq!(
            propose_mode(&json!({"prompt":"یک ویدیو بساز"}), None).unwrap(),
            "text-to-video"
        );
        assert_eq!(
            propose_mode(&json!({"prompt":"narrate speech"}), None).unwrap(),
            "text-to-audio"
        );
        assert_eq!(
            propose_mode(&json!({"prompt":"موسیقی"}), None).unwrap(),
            "text-to-audio"
        );
        assert_eq!(
            propose_mode(&json!({"prompt":"3d mesh"}), None).unwrap(),
            "text-to-3d"
        );
        assert_eq!(
            propose_mode(&json!({"prompt":"مدل سه‌بعدی"}), None).unwrap(),
            "text-to-3d"
        );
        assert_eq!(
            propose_mode(
                &json!({"prompt":"cat","references":[{"kind":"image","role":"image"}]}),
                None
            )
            .unwrap(),
            "image-to-image"
        );
        assert_eq!(
            propose_mode(
                &json!({"prompt":"video","references":[{"kind":"video","role":"video"}]}),
                None
            )
            .unwrap(),
            "video-to-video"
        );
        assert_eq!(
            propose_mode(
                &json!({"prompt":"3d","references":[{"kind":"3d","role":"model"}]}),
                None
            )
            .unwrap(),
            "3d-to-3d"
        );
        assert_eq!(
            propose_mode(
                &json!({"prompt":"video","parameters":{"draft_id":"d1"}}),
                None
            )
            .unwrap(),
            "video-to-video"
        );
        assert_eq!(
            propose_mode(
                &json!({"prompt":"video","parameters":{"firstFrameMediaId":"m1"}}),
                None
            )
            .unwrap(),
            "image-to-video"
        );
        let vid_row = mk_model(&["text-to-video"], json!({}));
        assert_eq!(
            propose_mode(&json!({"prompt":"sunset"}), Some(&vid_row)).unwrap(),
            "text-to-video"
        );
        assert!(
            propose_mode(
                &json!({"prompt":"music","references":[{"kind":"3d","role":"model"}]}),
                None
            )
            .is_err()
        );
    }

    #[test]
    fn check_dimensions_and_validate_cover_all_guards() {
        let m = mk_model(
            &["text-to-image", "image-to-image"],
            json!({
                "min_duration": 2,
                "max_duration": 10,
                "durations": [2, "5s", 10],
                "max_images": 2,
                "max_references": 2,
                "mask": false,
                "max_prompt": 10,
            }),
        );
        assert!(
            validate(
                &m,
                &mk_req("text-to-image", Some("cat"), json!({"duration":5}), vec![]),
                &json!({"duration":5})
            )
            .is_ok()
        );
        assert!(
            validate(
                &m,
                &mk_req("text-to-image", Some("cat"), json!({"duration":1}), vec![]),
                &json!({"duration":1})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req("text-to-image", Some("cat"), json!({"duration":7}), vec![]),
                &json!({"duration":7})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "text-to-image",
                    Some("cat"),
                    json!({"size":"10xbad"}),
                    vec![]
                ),
                &json!({"size":"10xbad"})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "text-to-image",
                    Some("cat"),
                    json!({"size":"1024x1024"}),
                    vec![]
                ),
                &json!({"size":"1024x1024"})
            )
            .is_ok()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "text-to-image",
                    Some("cat"),
                    json!({"image_width":512,"image_height":512}),
                    vec![]
                ),
                &json!({"image_width":512,"image_height":512})
            )
            .is_ok()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "text-to-image",
                    Some("cat"),
                    json!({"width":512,"height":512,"size":"512x512"}),
                    vec![]
                ),
                &json!({"width":512,"height":512,"size":"512x512"})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "text-to-image",
                    Some("cat"),
                    json!({}),
                    vec![iref(Kind::Image, "image")]
                ),
                &json!({})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req("image-to-image", Some("cat"), json!({}), vec![]),
                &json!({})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "image-to-image",
                    Some("cat"),
                    json!({}),
                    vec![iref(Kind::Image, "image"), iref(Kind::Image, "mask")]
                ),
                &json!({})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "image-to-image",
                    Some("cat"),
                    json!({}),
                    vec![
                        iref(Kind::Image, "image"),
                        iref(Kind::Image, "image"),
                        iref(Kind::Image, "image")
                    ]
                ),
                &json!({})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req("text-to-image", Some(" "), json!({}), vec![]),
                &json!({})
            )
            .is_err()
        );
        assert!(
            validate(
                &m,
                &mk_req(
                    "text-to-image",
                    Some("this prompt is far too long"),
                    json!({}),
                    vec![]
                ),
                &json!({})
            )
            .is_err()
        );
    }

    #[test]
    fn plan_reports_warnings_for_provider_limits_and_fal_routes() {
        let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("plan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        crate::config::managed::initialize(&tmp).unwrap();
        let change = json!({
            "action": "save",
            "connection": "oa",
            "provider": "openai",
            "models": ["gpt-image-2"],
            "default": true,
        });
        let rev = crate::config::managed::change(&tmp, &change, None, None).unwrap();
        crate::config::managed::change(&tmp, &change, rev["revision"].as_str(), None).unwrap();
        let cfg = crate::config::load_config(&[], &std::collections::HashMap::new(), &tmp).unwrap();
        let plan_venue = plan(
            &cfg,
            &json!({"provider":"venice","model":"venice-sd35","parameters":{"variants":4}}),
        )
        .unwrap();
        assert_eq!(plan_venue["estimated_cost_usd"], json!(0.04));
        let unscoped = plan(&cfg, &json!({"model":"venice-sd35"})).unwrap();
        assert!(unscoped["estimated_cost_usd"].is_null());
        // Provider mismatch
        assert!(plan(&cfg, &json!({"connection":"oa","provider":"google"})).is_err());
        // Valid plan with warnings: refs on text-to-image
        let out = plan(&cfg, &json!({"provider":"openai","model":"gpt-image-2","mode":"text-to-image","references":[{"kind":"image","role":"image"}]})).unwrap();
        assert!(out["warnings"].as_array().is_some_and(|w| !w.is_empty()));
        // Missing ref on image-to-image
        let out = plan(
            &cfg,
            &json!({"provider":"openai","model":"gpt-image-2","mode":"image-to-image"}),
        )
        .unwrap();
        assert!(out["warnings"].as_array().is_some_and(|w| !w.is_empty()));
        // Fal canonical edit route
        let out = plan(
            &cfg,
            &json!({"provider":"fal","model":"fal-ai/flux/dev","mode":"image-to-image"}),
        )
        .unwrap();
        assert!(out["warnings"].is_array());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
