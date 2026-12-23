use super::{
    Compat, Form, Html, Result, Studio, Value,
    forms::url,
    invalid,
    shell::{self, frame, hidden, icon, rows, select, string, tag},
};
use crate::{
    config,
    router::{
        catalog::{self, Model},
        plan, wire,
    },
    services::media_request::Request,
};
use maud::html;
use serde_json::json;
use uuid::Uuid;

fn model_row<'a>(c: &Compat, model: &str) -> Option<&'a Model> {
    let provider = c["provider"]
        .as_str()
        .or_else(|| (c["adapter"] == "fal-queue").then_some("fal"))?;
    catalog::get().ok()?.model(provider, model).ok()
}

fn value_text(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string())
}

fn setting(model: &Model, key: &str, q: &Form) -> Html {
    let name = format!("p.{key}");
    let shown = q.get(&name);
    let spec = &model.limits["parameters"][key];
    let key_name = match key {
        "resolution" => "resolutions",
        "aspect_ratio" => "aspect_ratios",
        "output_format" | "response_format" | "format" => "formats",
        "quality" => "qualities",
        "duration" => "durations",
        "size" => "sizes",
        "voice" => "voices",
        "prompt_mode" => "prompt_modes",
        _ => "",
    };
    let values = spec["values"]
        .as_array()
        .or_else(|| model.limits[key_name].as_array());
    let value = |key: &str| model.limits[key].as_u64().map(|n| n.to_string());
    let number = matches!(
        key,
        "seed"
            | "duration"
            | "duration_seconds"
            | "width"
            | "height"
            | "n"
            | "steps"
            | "num_images"
            | "batchSize"
            | "n_samples"
            | "num_outputs"
            | "variants"
            | "num_inference_steps"
            | "target_polycount"
            | "image_width"
            | "image_height"
            | "samplingSteps"
            | "num_frames"
            | "output_quality"
            | "face_limit"
            | "output_compression"
    ) || spec["type"] == "integer";
    let flag = matches!(
        key,
        "audio"
            | "generate_audio"
            | "safe_mode"
            | "hide_watermark"
            | "prompt_upsampling"
            | "hdr"
            | "grounding"
            | "embed_exif_metadata"
            | "return_binary"
            | "loop"
            | "enable_pbr"
            | "enhance"
            | "should_texture"
            | "force_instrumental"
            | "pbr"
            | "texture"
            | "use_speaker_boost"
    ) || spec["type"] == "boolean";
    let min = spec["min"]
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| match key {
            "duration" => value("min_duration"),
            "width" | "height" => value("min_side"),
            _ => None,
        });
    let max = spec["max"]
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| match key {
            "duration" => value("max_duration"),
            "width" | "height" => value("max_side"),
            _ => None,
        });
    let caption = match key {
        "n" | "num_images" | "n_samples" | "variants" => "Images".into(),
        "duration" | "duration_seconds" => "Duration (seconds)".into(),
        _ => shell::label(key),
    };
    html! {label{(caption)
        @if let Some(values)=values.filter(|v|!v.is_empty()){
            select name=(name){
                option value=""{"Provider default"}
                @for item in values{
                    @let v=value_text(item);
                    option value=(v) selected[shown==v]{(v)}
                }
            }
        }@else if flag{
            select name=(name){option value=""{"Provider default"}option value="true" selected[shown=="true"]{"On"}option value="false" selected[shown=="false"]{"Off"}}
        }@else if number{
            input type="number" step="1" name=(name) min=[min] max=[max] value=(shown) placeholder="Default";
        }@else{
            input name=(name) value=(shown) placeholder=(if key=="size"{"Width x height"}else{"Optional"});
        }
    }}
}

fn controls(model: &Model, q: &Form) -> Html {
    let keys = wire::controls(model);
    let mut main = Vec::new();
    let mut other = Vec::new();
    for key in &keys {
        if matches!(
            key.as_str(),
            "human_confirmed"
                | "v4_prompt"
                | "v4_negative_prompt"
                | "director_reference_images"
                | "characterPrompts"
                | "characters"
                | "contextImages"
                | "reference_image_multiple"
                | "reference_strength_multiple"
                | "reference_information_extracted_multiple"
        ) {
            continue;
        }
        if matches!(
            key.as_str(),
            "aspect_ratio"
                | "size"
                | "resolution"
                | "duration"
                | "duration_seconds"
                | "quality"
                | "voice"
                | "voice_id"
                | "draft_id"
                | "width"
                | "height"
                | "generate_audio"
                | "firstFrameMediaId"
                | "prompt_mode"
                | "language"
                | "output_format"
        ) {
            main.push(key);
        } else {
            other.push(key);
        }
    }
    html! {
        @if !main.is_empty(){div.pair.controls{@for name in main{(setting(model,name,q))}}}
        @if !other.is_empty(){details{summary{(if model.engine=="higgsfield"{"Camera, lighting and direction"}else{"More model controls"})}
            div.pair.controls{@for name in other{(setting(model,name,q))}}
        }}
        @if model.engine.starts_with("novel-"){
            p.notice{"NovelAI requires you to start each request yourself. Confirmation applies to this request only."}
        }
    }
}

fn placeholder() -> Html {
    html! {
        section.stage aria-label="Output preview"{
            div.scopetop{span{"Preview"}span{"Original media"}}
            div.sample{
                svg class="wave" viewBox="0 0 420 240" fill="none" aria-hidden="true"{
                    @for i in 0..42 {
                        @let n=i*2;
                        path d=(format!("M 14 {} C 104 {} 132 {} 210 {} S 328 {} 406 {}",116+n/2,221-n,16+n,70+n,222-n,114-n/2))
                            stroke=(format!("hsl({} 90% {}%)",193+i*2,63+i/3)) stroke-width="1.15" opacity="0.82"{}
                    }
                }
                h2{"Your next result goes here"}
                p{"Review the request before sending it. Studio saves the original file and its receipt."}
            }
            div.scopebottom{
                @for (key,title) in [("image","Image"),("video","Video"),("audio","Audio"),("3d","3D")]{
                    a href=(url("models",&[("mode",&format!("text-to-{key}"))])){(icon(key))(title)}
                }
            }
        }
    }
}

fn form_sources(model: Option<&Model>, q: &Form) -> Html {
    let public = model.is_some_and(|m| m.limits["public_urls"] == true);
    let frames = model.is_some_and(|m| m.modes.iter().any(|v| v == "image-to-video"));
    html! {
        details open[public||q.opt("source_id").is_some()]{
            summary{"Source media"}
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
                label{"Reference files" input type="file" name="sources" multiple accept="image/png,image/jpeg,image/webp,image/gif,video/mp4,audio/mpeg,audio/wav,audio/flac,.glb";}
                @if model.is_none_or(|m|m.limits["mask"]==true||m.engine=="comfy"){
                    label{"Mask, if supported" input type="file" name="mask" accept="image/png";}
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
            .filter(|(_, c)| c["enabled"] == true)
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
                            a.btn.primary href="setup"{(icon("plus"))"Add connection"}
                            a.btn href="models"{"Browse models"}
                            h3{"How it works"}
                            ol.steps{
                                li{"Choose the model and describe what you want."}
                                li{"Review the inputs, mode and cost before you send it."}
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
        let modes = row
            .map(|m| m.modes.iter().map(String::as_str).collect::<Vec<_>>())
            .unwrap_or_else(|| vec!["text-to-image", "image-to-image"]);
        let all = self.call("list_outputs", json!({"limit":1})).await?;
        let latest = rows(&all, "outputs").first();
        Ok(frame(
            "create",
            "Create",
            html! {
                div.studio{
                    div.compose{
                        form method="get" action="create" class="pick"{
                            label{"Connection" select name="connection"{@for id in &enabled{option value=(*id) selected[*id==name]{(*id)}}}}
                            button.small type="submit"{"Switch"}
                        }
                        form method="get" action="create" class="pick"{
                            (hidden("connection",name))
                            label{"Model" select name="model" required{
                                @for entry in models{
                                    @let key=entry["id"].as_str().unwrap_or("");
                                    option value=(key) selected[key==selected]{(entry["name"].as_str().unwrap_or(key))" · " (key)}
                                }
                            }}
                            button.small type="submit"{"Load"}
                        }
                        @if let Some(e)=error{p.warnbox role="alert"{(e)" Check your fields and reselect local files."}}
                        form.stack method="post" action="action" enctype="multipart/form-data"{
                            (self.security("compose")) (hidden("connection",name))(hidden("model",selected))
                            div.between{strong{(row.map(|m|m.name.as_str()).unwrap_or(selected))}(tag("selected"))}
                            label{"Prompt" textarea name="prompt" rows="5" dir="auto" placeholder="Describe the scene, motion, sound or object…"{(q.get("prompt"))}}
                            (select("mode","Mode",&modes,q.get("mode"),"Auto · use prompt and sources"))
                            @if let Some(m)=row{(controls(m,q))}
                            (form_sources(row,q))
                            details{
                                summary{"Advanced settings"}
                                label{"Additional parameters (JSON)" textarea class="code" name="parameters" rows="3" placeholder="{}"{(q.get("parameters"))}}
                                label{"File name prefix" input name="filename_prefix" value=(q.get("filename_prefix")) placeholder="Optional";}
                                label{"Output subfolder" input name="output_subdirectory" value=(q.get("output_subdirectory")) placeholder="Optional";}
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
                            div.between{h2{"Selected route"}span{(name)}}
                            p.mono{(selected)}
                            @if let Some(m)=row{
                                @if let Some(note)=&m.note{p{(note)}}
                                (super::pages::limits(m))
                            }
                            form method="post" action="action"{
                                (self.security("check"))(hidden("connection",name))(hidden("model",selected))
                                button type="submit"{"Check access"}
                                small{"No generation charge"}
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
            @if let Some(m)=row{
                @let provider=catalog::get()?.provider(&m.provider)?;
                p{(provider.name) " · " (m.name)}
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
    fn compose_helpers_cover_every_clause() {
        assert_eq!(value_text(&json!("hi")), "hi");
        assert_eq!(value_text(&json!(42)), "42");
        assert_eq!(value_text(&json!(true)), "true");

        let m_higgs = Model {
            provider: "higgsfield".into(),
            id: "h1".into(),
            name: "Higgs".into(),
            modes: vec!["text-to-video".into(), "image-to-video".into()],
            engine: "higgsfield".into(),
            limits: json!({
                "durations": [5, 10],
                "resolutions": ["720p"],
                "aspect_ratios": ["16:9"],
                "parameters": {
                    "strength": {"type": "number"},
                    "audio": {"type": "boolean"},
                    "size": {"type": "string"},
                    "count": {"type": "integer"},
                    "prompt_mode": {"type": "string", "values": ["a", "b"]}
                }
            }),
            note: None,
        };
        let m_novel = Model {
            provider: "novelai".into(),
            id: "nai".into(),
            name: "NAI".into(),
            modes: vec!["text-to-image".into(), "image-to-image".into()],
            engine: "novel-image".into(),
            limits: json!({"mask": true}),
            note: None,
        };

        assert_eq!(
            parse_control(Some(&m_higgs), "draft_id", "123").unwrap(),
            json!("123")
        );
        assert_eq!(
            parse_control(Some(&m_higgs), "size", "1024x1024").unwrap(),
            json!("1024x1024")
        );
        assert_eq!(
            parse_control(Some(&m_higgs), "count", "3").unwrap(),
            json!(3)
        );
        assert!(parse_control(Some(&m_higgs), "count", "notnum").is_err());
        assert_eq!(parse_control(None, "flag", "true").unwrap(), json!(true));
        assert_eq!(parse_control(None, "arr", "[1,2]").unwrap(), json!([1, 2]));
        assert_eq!(
            parse_control(None, "obj", "{\"a\":1}").unwrap(),
            json!({"a": 1})
        );
        assert_eq!(parse_control(None, "bad", "{oops").unwrap(), json!("{oops"));
        assert_eq!(
            parse_control(None, "plain", "hello").unwrap(),
            json!("hello")
        );

        let q = Form::query("source_id=abc&p.size=1024x1024").unwrap();
        assert!(!controls(&m_higgs, &q).into_string().is_empty());
        assert!(!controls(&m_novel, &q).into_string().is_empty());
        assert!(!form_sources(Some(&m_higgs), &q).into_string().is_empty());
        assert!(!form_sources(Some(&m_novel), &q).into_string().is_empty());
        assert!(
            !form_sources(None, &Form::default())
                .into_string()
                .is_empty()
        );
        assert!(!placeholder().into_string().is_empty());
    }
}
