use super::{
    Compat, Form, Html, Result, Studio, Value,
    compose_controls::full_controls,
    forms::url,
    icons, invalid,
    shell::{self, frame, hidden, icon, rows, select, string, tag},
};
use crate::{
    config,
    router::{
        catalog::{self, Model},
        plan, usage,
    },
    services::media_request::Request,
};
use maud::html;
use serde_json::json;
use uuid::Uuid;

/// Smart catalog match: resolves exact provider/model IDs AND stripped gateway prefixes
/// (`openai/`, `cx/`, `deepinfra/`, `google/`, `antigravity/`, `bfl/`, `fal-ai/`, etc.).
fn model_row<'a>(c: &Compat, model: &str) -> Option<&'a Model> {
    let cat = catalog::get().ok()?;
    let provider = c["provider"]
        .as_str()
        .or_else(|| (c["adapter"] == "fal-queue").then_some("fal"));
    if let Some(p) = provider
        && let Ok(row) = cat.model(p, model)
    {
        return Some(row);
    }
    if let Some(row) = usage::lookup_catalog_model(model) {
        return Some(row);
    }
    let stripped = model
        .trim()
        .split_once('/')
        .map(|(_, rest)| rest)
        .unwrap_or(model.trim());
    let stripped2 = stripped
        .split_once('/')
        .map(|(_, rest)| rest)
        .unwrap_or(stripped);
    cat.all().find(|m| {
        let mid = m.id.to_ascii_lowercase();
        mid == stripped.to_ascii_lowercase()
            || mid == stripped2.to_ascii_lowercase()
            || mid.ends_with(&format!("/{}", stripped2.to_ascii_lowercase()))
    })
}

fn max_resolution_badge(model: Option<&Model>) -> Option<String> {
    let m = model?;
    if let Some(arr) = m.limits["resolutions"].as_array()
        && let Some(last) = arr.last().and_then(|v| v.as_str())
    {
        return Some(format!("Max {last}"));
    }
    if let Some(arr) = m.limits["sizes"].as_array()
        && let Some(last) = arr.last().and_then(|v| v.as_str())
    {
        return Some(format!("Max {last}"));
    }
    m.limits["max_side"].as_u64().map(|s| format!("Max {s}px"))
}

fn placeholder() -> Html {
    html! {
        section.stage aria-label="Output preview"{
            div.scopetop{span{"Preview"}span{"Original media"}}
            div.blank{
                (icon("image"))
                h2{"Your next result goes here"}
                p{"Review the request, parameters, and estimated cost before sending. Studio saves the original file and its receipt."}
            }
            div.scopebottom{
                @for (key,title) in [("image","Image"),("video","Video"),("audio","Audio"),("3d","3D")]{
                    a href=(url("models",&[("mode",&format!("text-to-{key}"))])){(icon(key))(title)}
                }
            }
        }
    }
}

fn form_sources(model: Option<&Model>, active_tab: &str, q: &Form) -> Html {
    let public = model.is_some_and(|m| m.limits["public_urls"] == true);
    let is_pure_text_audio = model.is_some_and(|m| {
        super::compose_controls::detect_modality(Some(m), active_tab) == "audio"
            && !m.modes.iter().any(|md| {
                md.starts_with("audio-to-")
                    || md.starts_with("image-to-")
                    || md.starts_with("video-to-")
            })
            && !public
    });
    if is_pure_text_audio {
        return html! {};
    }
    let frames = model.is_some_and(|m| m.modes.iter().any(|v| v == "image-to-video"));
    html! {
        details open[public||q.opt("source_id").is_some()]{
            summary{"Source media & references"}
            @if public{
                p.hint{"Use public HTTPS links you have permission to share. Studio won’t upload private files to a hosting service."}
                @for (name,title) in [("image","Images"),("video","Video clips"),("audio","Audio clips")]{
                    label{(title)" · one URL per line" textarea name=(format!("urls.{name}")) rows="2"{(q.get(&format!("urls.{name}")))}}
                }
            }@else{
                @if frames{
                    div.pair{
                        label{"First frame" input type="file" name="first_frame" accept="image/*";}
                        label{"Last frame" input type="file" name="last_frame" accept="image/*";}
                    }
                }
                div.sources-grid {
                    label{"Reference files" input type="file" name="sources" multiple accept="image/png,image/jpeg,image/webp,image/gif,video/mp4,audio/mpeg,audio/wav,audio/flac,.glb";}
                    @if model.is_none_or(|m|m.limits["mask"]==true||m.engine=="comfy"){
                        label{"Mask (PNG, optional)" input type="file" name="mask" accept="image/png";}
                    }
                }
                label{"Saved output ID" input name="source_id" value=(q.get("source_id")) placeholder="Use an original from the library";}
            }
            label{"Ordered references (JSON), optional" textarea class="code" name="references" rows="2" placeholder="[{\"kind\":\"image\",\"role\":\"image\",\"output_id\":\"…\"}]"{(q.get("references"))}}
            p.hint{"Files stay local until you approve the request. Use only the roles supported by this route."}
        }
    }
}

impl Studio {
    pub(super) async fn composer(&self, q: &Form, error: Option<&str>) -> Result<Html> {
        let snapshot = self.app.current()?;
        let config = &snapshot.config.value;
        let connections = config["connections"]
            .as_object()
            .ok_or_else(crate::error::NumeraError::runtime)?;
        let enabled = connections
            .iter()
            .filter(|(_, c)| c["enabled"] != false)
            .filter_map(|(id, _)| id.as_str())
            .collect::<Vec<_>>();
        if enabled.is_empty() {
            return Ok(frame(
                "create",
                "Create",
                html! {
                    div.studio{
                        section.compose{
                            h2{"Connect a model to start"}
                            p.lead{"Choose a hosted generator or a local ComfyUI workflow. You can check access before spending anything."}
                            div.actions {
                                a.btn.primary href="setup"{(icon("plus"))"Add connection"}
                                a.btn href="providers"{(icon("providers"))"Providers Hub"}
                                a.btn href="models"{"Browse models"}
                            }
                            h3{"How it works"}
                            ol.steps{
                                li{"Choose the model and describe what you want."}
                                li{"Review the inputs, mode and estimated cost before you send it."}
                                li{"Open the original in your library."}
                            }
                        }
                        (placeholder())
                    }
                },
            ));
        }
        let name = q
            .opt("connection")
            .or_else(|| config["defaultConnection"].as_str())
            .filter(|n| enabled.contains(n))
            .unwrap_or(enabled[0]);
        let c = &config["connections"][name];
        let models = crate::error::array(&c["configuredModels"]);
        let selected = q
            .opt("model")
            .or_else(|| c["defaultModel"].as_str())
            .or_else(|| models.first()?.get("id")?.as_str())
            .unwrap_or("");
        let row = model_row(c, selected);
        let conn_serde = c.to_serde().ok();
        let brand_info =
            crate::router::brand::resolve_route_brand(conn_serde.as_ref(), None, selected);
        let provider_id = brand_info.provider_id.clone();
        let modes = row
            .map(|m| m.modes.iter().map(String::as_str).collect::<Vec<_>>())
            .unwrap_or_else(|| {
                vec![
                    "text-to-image",
                    "image-to-image",
                    "text-to-video",
                    "image-to-video",
                    "text-to-audio",
                    "text-to-3d",
                ]
            });
        let detected_mod =
            super::compose_controls::detect_modality(row, q.opt("tab").unwrap_or("image"));
        let active_tab = match q.opt("tab") {
            Some("edit") => "edit",
            Some(_) => detected_mod,
            None => detected_mod,
        };
        let prompt_required = !row.is_some_and(|m| {
            matches!(m.engine.as_str(), "kling-draft")
                || m.id == "tencent/hunyuan-3d-3.6"
                || (matches!(m.engine.as_str(), "meshy" | "tripo")
                    && m.modes.iter().any(|md| md == "image-to-3d"))
        });
        let cat_opt = crate::router::catalog::get().ok();
        let conn_label = |cid: &str| -> String {
            let co = &config["connections"][cid];
            let pid = co["provider"].as_str().unwrap_or("");
            let pname = cat_opt
                .as_ref()
                .and_then(|cat| cat.provider(pid).ok())
                .map(|p| p.name.as_str())
                .or_else(|| co["displayName"].as_str())
                .unwrap_or(pid);
            if pname.is_empty() || pname.eq_ignore_ascii_case(cid) {
                cid.to_owned()
            } else {
                format!("{pname} · {cid}")
            }
        };
        let est = usage::estimate_cost(
            row,
            selected,
            &json!({
                "n": q.get("p.n").parse::<u64>().unwrap_or(1),
                "num_images": q.get("p.num_images").parse::<u64>().unwrap_or(1),
                "variants": q.get("p.variants").parse::<u64>().unwrap_or(1),
                "quality": q.get("p.quality"),
                "resolution": q.get("p.resolution"),
                "size": q.get("p.size"),
                "duration": q.get("p.duration").parse::<f64>().unwrap_or(5.0),
            }),
        );
        let all = self.call("list_outputs", json!({"limit":1})).await?;
        let latest = rows(&all, "outputs").first();
        let tab_links = [
            ("image", "Image"),
            ("video", "Video"),
            ("audio", "Audio"),
            ("3d", "3D"),
            ("edit", "Edit / Inpaint"),
        ];
        let tab_model = |tk: &str| -> String {
            let want = if tk == "edit" { "image" } else { tk };
            if super::compose_controls::detect_modality(row, want) == want {
                return selected.to_owned();
            }
            for entry in models {
                let mid = entry["id"].as_str().unwrap_or("");
                if let Some(mrow) = model_row(c, mid)
                    && super::compose_controls::detect_modality(Some(mrow), want) == want
                {
                    return mid.to_owned();
                }
            }
            selected.to_owned()
        };
        Ok(frame(
            "create",
            "Create",
            html! {
                nav.pillbar aria-label="Generation modality" {
                    @for (tk, tl) in tab_links {
                        @let tm = tab_model(tk);
                        a.pill aria-current=[(tk == active_tab).then_some("true")] href=(url("create", &[("connection", name), ("model", &tm), ("tab", tk)])) {
                            (icon(if tk == "edit" { "create" } else { tk })) (tl)
                        }
                    }
                }
                div.studio{
                    div.compose{
                        div.pick-row {
                            form method="get" action="create" class="pick"{
                                label.pick-label {
                                    "Provider / Connection"
                                    input type="search" id="create-conn-search" class="picker-search" placeholder="Filter providers…" aria-label="Filter connections by provider" autocomplete="off";
                                    select name="connection" id="create-conn-select" {
                                        @for id in &enabled {
                                            @let clbl = conn_label(id);
                                            option value=(*id) selected[*id==name] { (clbl) }
                                        }
                                    }
                                }
                                button.small type="submit"{"Switch"}
                            }
                            form method="get" action="create" class="pick"{
                                (hidden("connection",name))
                                label.pick-label {
                                    (format!("Model ({})", models.len()))
                                    input type="search" id="create-model-search" class="picker-search" placeholder="Search all models…" aria-label="Search configured models" autocomplete="off";
                                    select name="model" id="create-model-select" required {
                                        @let has_selected = models.iter().any(|entry| entry["id"].as_str() == Some(selected));
                                        @if !selected.is_empty() && !has_selected {
                                            option value=(selected) selected { (row.map(|m| m.name.as_str()).unwrap_or(selected)) " · " (selected) }
                                        }
                                        @for entry in models{
                                            @let key=entry["id"].as_str().unwrap_or("");
                                            option value=(key) selected[key==selected]{(entry["name"].as_str().unwrap_or(key))" · " (key)}
                                        }
                                    }
                                }
                                button.small type="submit"{"Load"}
                            }
                        }
                        @if let Some(e)=error{p.warnbox role="alert"{(e)" Check your fields and reselect local files."}}
                        form.stack id="create-compose-form" method="post" action="action" enctype="multipart/form-data"{
                            (self.security("compose")) (hidden("connection",name))(hidden("model",selected))
                            div.model-banner {
                                div.model-banner-id {
                                    (icons::route_badge(&brand_info, "md", &provider_id))
                                    div {
                                        strong{(row.map(|m|m.name.as_str()).unwrap_or(selected))}
                                        small class="path-text" {(conn_label(name)) " · " (selected)}
                                    }
                                }
                                div.actions {
                                    @if let Some(max_res) = max_resolution_badge(row) {
                                        (tag(&max_res))
                                    }
                                    span.cost-chip title=(est.breakdown) {
                                        (icon("dollar"))
                                        @if let Some(usd) = est.estimated_usd {
                                            (format!("Est. ${usd:.4}"))
                                        } @else {
                                            "Est. unavailable"
                                        }
                                    }
                                }
                            }
                            label {
                                (if active_tab == "audio" { "Text / Script" } else { "Prompt" })
                                textarea class="prompt-input" id="create-prompt" name="prompt" rows="5" dir="auto" required[prompt_required] placeholder=(if active_tab == "audio" { "Enter the text to speak or describe the sound or music…" } else { "Describe the scene, style, lighting, motion, sound or 3D object…" }){(q.get("prompt"))}
                            }
                            p.warnbox id="create-prompt-error" role="alert" hidden { "Enter a prompt before reviewing your request." }
                            (select("mode","Mode",&modes,q.get("mode"),"Auto · infer from prompt and sources"))
                            (full_controls(row, active_tab, q))
                            (form_sources(row, active_tab, q))
                            details{
                                summary{"Advanced settings & output naming"}
                                label{"Additional parameters (JSON)" textarea class="code" name="parameters" rows="3" placeholder="{}"{(q.get("parameters"))}}
                                div.pair {
                                    label{"File name prefix" input name="filename_prefix" value=(q.get("filename_prefix")) placeholder="Optional";}
                                    label{"Output subfolder" input name="output_subdirectory" value=(q.get("output_subdirectory")) placeholder="Optional";}
                                }
                            }
                            div.actions{
                                button.primary type="submit"{"Review request"(icon("next"))}
                                a.btn href=(url("models",&[("query",selected)])){"Model details"}
                            }
                        }
                    }
                    div.canvas{
                        @if let Some(item)=latest{(self.preview(item,true))}@else{(placeholder())}
                        section.routefacts{
                            div.between{
                                div.modelhead { (icons::route_badge(&brand_info, "sm", &provider_id)) h2{"Selected route"} }
                                span.tag{(name)}
                            }
                            p.mono{(selected)}
                            @if let Some(m)=row{
                                @if let Some(note)=&m.note{p.hint{(note)}}
                                (super::pages::limits(m))
                            } @else {
                                p.hint{"Gateway or custom model ID not pinned in local catalog; universal controls remain enabled."}
                            }
                            div.between {
                                form method="post" action="action"{
                                    (self.security("check"))(hidden("connection",name))(hidden("model",selected))
                                    button.small type="submit"{"Check access"}
                                }
                                small.hint{"No generation charge · " (est.source)}
                            }
                        }
                    }
                }
            },
        ))
    }
}

fn parse_control(model: Option<&Model>, key: &str, s: &str) -> Result<Value> {
    let kind = model
        .and_then(|m| m.limits["parameters"][key]["type"].as_str())
        .unwrap_or("");
    if kind == "string"
        || matches!(
            key,
            "draft_id"
                | "firstFrameMediaId"
                | "lastFrameMediaId"
                | "voice_id"
                | "voice"
                | "model"
                | "input_fidelity"
                | "user"
                | "negative_prompt"
                | "negativePrompts"
                | "instructions"
                | "lyrics"
                | "lyrics_prompt"
                | "system_prompt"
                | "sampler"
                | "resolution"
                | "aspect_ratio"
                | "size"
                | "quality"
                | "output_format"
                | "background"
        )
    {
        return Ok(json!(s));
    }
    if matches!(kind, "number" | "integer" | "boolean")
        || matches!(s, "true" | "false")
        || s.parse::<f64>().is_ok()
        || s.starts_with(['[', '{'])
    {
        if let Ok(value) = serde_json::from_str(s) {
            return Ok(value);
        }
        if kind == "number" || kind == "integer" {
            return Err(invalid("Enter a valid number for this control."));
        }
    }
    Ok(json!(s))
}

impl Studio {
    fn media_request(&self, form: &mut Form) -> Result<(&'static str, Value, Html)> {
        let snapshot = self.app.current()?;
        let cfg = &snapshot.config;
        let name = form.required("connection")?.to_owned();
        let model = form.required("model")?.to_owned();
        let (_, c) = cfg.select(Some(&name))?;
        let row = model_row(&c, &model);
        let mut parameters = form.parse("parameters", json!({}))?;
        if !parameters.is_object() {
            return Err(invalid("Supply model parameters as a JSON object."));
        }
        for (field, value) in &form.fields {
            if let Some(key) = field.strip_prefix("p.")
                && !value.trim().is_empty()
            {
                if parameters.get(key).is_some() {
                    return Err(invalid(
                        "Use either the named control or JSON for each option.",
                    ));
                }
                parameters[key] = parse_control(row, key, value.trim())?;
            }
        }
        if row.is_some_and(|m| m.provider == "novelai") {
            parameters["human_confirmed"] = json!(true);
        }
        let mut refs = std::mem::take(&mut form.files);
        if let Some(id) = form.opt("source_id") {
            let (meta, _) = self.app.original_media(id)?;
            let kind = meta["kind"].as_str().unwrap_or("image");
            refs.insert(
                0,
                json!({"kind":kind,"role":if kind=="3d"{"mesh"}else{kind},"output_id":id}),
            );
        }
        for kind in ["image", "video", "audio"] {
            if let Some(text) = form.opt(&format!("urls.{kind}")) {
                for link in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
                    refs.push(json!({"kind":kind,"role":kind,"url":link}));
                }
            }
        }
        if let Value::Array(extra) = form.parse("references", json!([]))? {
            refs.extend(extra);
        } else {
            return Err(invalid("Ordered references must be a JSON array."));
        }
        let mut draft = json!({"connection":name,"model":model,"mode":form.opt("mode").unwrap_or("auto"),"parameters":parameters,
            "request_id":Uuid::new_v4(),"wait":!matches!(c["adapter"].as_str(),Some("generator"|"fal-queue"|"comfyui"))});
        draft["references"] = Value::Array(refs);
        if form.opt("prompt").is_some() {
            draft["prompt"] = json!(form.get("prompt"));
        }
        for field in ["filename_prefix", "output_subdirectory"] {
            if let Some(value) = form.opt(field) {
                draft[field] = json!(value);
            }
        }
        let mode = plan::propose_mode(&draft, row)?;
        draft["mode"] = json!(mode);
        let parsed =
            Request::parse_with_limits(Compat::from_serde(&draft)?, c["adapter"] == "generator")?;
        let effective = crate::services::media_request::effective_parameters(&c, &model, &parsed)?;
        let est = usage::estimate_cost(row, &model, &parameters);
        let mut operation = "generate_media";
        if c["adapter"] == "generator" {
            let route = crate::services::provider::lookup(&c, &model)?;
            crate::services::provider::preflight(&c, route, &parsed, &effective, &cfg.value)?;
        } else if c["adapter"] == "fal-queue" {
            crate::services::media_request::preflight_with_contract(
                &model,
                &parsed,
                &effective,
                &cfg.value,
                c["modelOverrides"][model.as_str()].get("falContract"),
            )?;
        } else if config::media::declaration(&c, &model.as_str().into()).is_none() {
            if !matches!(mode.as_str(), "text-to-image" | "image-to-image") {
                return Err(invalid("This connection supports images only."));
            }
            let mut image = json!({"model":model,"connection":name,"prompt":draft["prompt"],"request_id":draft["request_id"],"wait":draft["wait"]});
            let mut sources = vec![];
            for source in rows(&draft, "references") {
                let key = ["url", "path", "data_url", "output_id"]
                    .iter()
                    .find(|k| source[**k].is_string())
                    .ok_or_else(|| invalid("Select a valid image source."))?;
                let value = json!({"type":key,(*key):source[*key]});
                if source["kind"] != "image" {
                    return Err(invalid("Use an image reference on this connection."));
                }
                match source["role"].as_str() {
                    Some("image") => sources.push(value),
                    Some("mask") if image.get("mask").is_none() => image["mask"] = value,
                    _ => {
                        return Err(invalid(
                            "This image connection cannot forward that reference role.",
                        ));
                    }
                }
            }
            if (mode == "image-to-image") == sources.is_empty() {
                return Err(invalid(
                    "The selected mode does not match the source files.",
                ));
            }
            operation = if sources.is_empty() {
                "generate_image"
            } else {
                "edit_image"
            };
            image["reference_images"] = Value::Array(sources);
            for (key, value) in parameters
                .as_object()
                .ok_or_else(|| invalid("Invalid parameters."))?
            {
                if image.get(key).is_some() {
                    return Err(invalid("A control conflicts with the request."));
                }
                image[key] = value.clone();
            }
            for key in ["filename_prefix", "output_subdirectory"] {
                if let Some(v) = draft.get(key) {
                    image[key] = v.clone();
                }
            }
            draft = image;
        }
        let details = html! {
            div.notice {
                span { "Estimated cost before submission" }
                strong.cost-chip {
                    (icon("dollar"))
                    @if let Some(usd) = est.estimated_usd {
                        (format!("~${usd:.4} ({})", est.breakdown))
                    } @else {
                        "Unknown rate card"
                    }
                }
            }
            @if let Some(m)=row{
                @let provider=catalog::get()?.provider(&m.provider)?;
                p.modelhead { (icons::badge(&provider.id, "sm", &provider.name)) (provider.name) " · " (m.name) }
                (super::pages::limits(m))
                (shell::external(&provider.docs,"Provider details"))
            }
            @if let Some(list)=draft["references"].as_array().filter(|l|!l.is_empty()){
                ol.sources{
                    @for item in list{
                        li{(shell::label(string(item,"role"))) " · " (string(item,"kind"))
                            @if let Some(host)=item["url"].as_str().and_then(|s|url::Url::parse(s).ok()).and_then(|v|v.host_str().map(str::to_owned)){
                                " · " (host)
                            }
                        }
                    }
                }
            }
        };
        Ok((operation, draft, details))
    }

    pub(super) async fn composition_review(&self, mut form: Form) -> Result<Html> {
        match self.media_request(&mut form) {
            Ok((operation, draft, details)) => self.review_page(operation, draft, None, details),
            Err(e) => self.composer(&form, Some(&e.message)).await,
        }
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn compose_helpers_cover_prefix_lookup_and_parsing() {
        let mut c = Compat::from_serde(&json!({"adapter": "openai-images"})).unwrap();
        let _ = model_row(&c, "openai/gpt-image-2.6-sunburst");
        let _ = model_row(&c, "deepinfra/google/nano-banana-pro");
        assert!(model_row(&c, "nope/unknown/xyz-999").is_none());
        c = Compat::from_serde(&json!({"provider": "fal", "adapter": "fal-queue"})).unwrap();
        let _ = model_row(&c, "fal-ai/flux/dev");

        let mk_model = |limits: Value, modes: Vec<&str>, engine: &str| Model {
            provider: "test".into(),
            id: "m".into(),
            name: "M".into(),
            modes: modes.into_iter().map(str::to_owned).collect(),
            engine: engine.into(),
            limits,
            note: None,
        };
        assert!(max_resolution_badge(None).is_none());
        assert_eq!(
            max_resolution_badge(Some(&mk_model(
                json!({"resolutions": ["720p", "1080p"]}),
                vec![],
                "x"
            ))),
            Some("Max 1080p".into())
        );
        assert_eq!(
            max_resolution_badge(Some(&mk_model(
                json!({"sizes": ["512x512", "1536x1024"]}),
                vec![],
                "x"
            ))),
            Some("Max 1536x1024".into())
        );
        assert_eq!(
            max_resolution_badge(Some(&mk_model(json!({"max_side": 2048}), vec![], "x"))),
            Some("Max 2048px".into())
        );
        assert_eq!(
            max_resolution_badge(Some(&mk_model(json!({}), vec![], "x"))),
            None
        );

        let typed = mk_model(
            json!({
                "parameters": {
                    "s": { "type": "string" },
                    "n": { "type": "number" },
                    "i": { "type": "integer" },
                    "b": { "type": "boolean" }
                }
            }),
            vec![],
            "x",
        );
        assert_eq!(parse_control(Some(&typed), "s", "hi").unwrap(), json!("hi"));
        assert_eq!(parse_control(Some(&typed), "n", "3.5").unwrap(), json!(3.5));
        assert!(parse_control(Some(&typed), "n", "abc").is_err());
        assert_eq!(parse_control(Some(&typed), "i", "4").unwrap(), json!(4));
        assert!(parse_control(Some(&typed), "i", "bad").is_err());
        assert_eq!(
            parse_control(Some(&typed), "b", "false").unwrap(),
            json!(false)
        );
        assert_eq!(
            parse_control(None, "size", "1024x1024").unwrap(),
            json!("1024x1024")
        );
        assert_eq!(parse_control(None, "flag", "true").unwrap(), json!(true));
        assert_eq!(parse_control(None, "flag2", "false").unwrap(), json!(false));
        assert_eq!(parse_control(None, "obj", "{}").unwrap(), json!({}));
        assert_eq!(parse_control(None, "arr", "[1,2]").unwrap(), json!([1, 2]));
        assert_eq!(parse_control(None, "bad", "{oops").unwrap(), json!("{oops"));
        assert_eq!(
            parse_control(None, "plain", "hello").unwrap(),
            json!("hello")
        );

        let public_m = mk_model(json!({"public_urls": true}), vec![], "x");
        let video_m = mk_model(json!({"mask": true}), vec!["image-to-video"], "x");
        let comfy_m = mk_model(json!({}), vec![], "comfy");
        let q_src = Form {
            fields: std::collections::BTreeMap::from([("source_id".into(), "out-1".into())]),
            ..Form::default()
        };
        assert!(
            form_sources(Some(&public_m), "image", &Form::default())
                .into_string()
                .contains("public HTTPS")
        );
        assert!(
            form_sources(Some(&video_m), "video", &Form::default())
                .into_string()
                .contains("First frame")
        );
        assert!(
            form_sources(Some(&comfy_m), "image", &q_src)
                .into_string()
                .contains("Mask (PNG")
        );
        assert!(
            !form_sources(None, "image", &Form::default())
                .into_string()
                .is_empty()
        );
        assert!(!placeholder().into_string().is_empty());
    }
}
