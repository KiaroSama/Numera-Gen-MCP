//! Modality-aware, single-emission generation controls for `Create` (catalog AND custom models).
use super::{Form, shell};
use crate::router::{catalog::Model, wire};
use maud::{Html, html};
use serde_json::Value;
use std::collections::BTreeSet;

const GEMINI_VOICES: &[&str] = &[
    "Zephyr",
    "Puck",
    "Charon",
    "Kore",
    "Fenrir",
    "Leda",
    "Orus",
    "Aoede",
    "Callirrhoe",
    "Autonoe",
    "Enceladus",
    "Iapetus",
    "Umbriel",
    "Algieba",
    "Despina",
    "Erinome",
    "Algenib",
    "Rasalgethi",
    "Laomedeia",
    "Achernar",
    "Alnilam",
    "Schedar",
    "Gacrux",
    "Pulcherrima",
    "Achird",
    "Zubenelgenubi",
    "Vindemiatrix",
    "Sadachbia",
    "Sadaltager",
    "Sulafat",
];

const OPENAI_VOICES: &[&str] = &[
    "alloy", "ash", "ballad", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer", "verse",
    "marin", "cedar",
];

const LANG_PRESETS: &[(&str, &str)] = &[
    ("en-US", "English (US)"),
    ("en-GB", "English (UK)"),
    ("fa-IR", "Persian (Iran)"),
    ("ar-XA", "Arabic"),
    ("de-DE", "German"),
    ("es-US", "Spanish (US)"),
    ("fr-FR", "French"),
    ("hi-IN", "Hindi"),
    ("id-ID", "Indonesian"),
    ("it-IT", "Italian"),
    ("ja-JP", "Japanese"),
    ("ko-KR", "Korean"),
    ("nl-NL", "Dutch"),
    ("pl-PL", "Polish"),
    ("pt-BR", "Portuguese (BR)"),
    ("ru-RU", "Russian"),
    ("tr-TR", "Turkish"),
    ("zh-CN", "Chinese (CN)"),
];

fn value_text(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string())
}

/// Determines the primary output modality for the Create workspace.
pub(super) fn detect_modality(model: Option<&Model>, fallback: &str) -> &'static str {
    if let Some(m) = model {
        let outs = m.outputs();
        if let Some(first) = outs.first().copied() {
            return match first {
                "audio" => "audio",
                "video" => "video",
                "3d" => "3d",
                _ => "image",
            };
        }
        let eng = m.engine.as_str();
        if eng.contains("speech") || eng.contains("audio") || eng.contains("music") {
            return "audio";
        }
        if eng.contains("video") || eng == "veo" || eng == "sora" || eng == "kling" {
            return "video";
        }
        if matches!(eng, "meshy" | "tripo" | "hunyuan-3d") {
            return "3d";
        }
    }
    match fallback {
        "video" => "video",
        "audio" => "audio",
        "3d" => "3d",
        _ => "image",
    }
}

fn is_speech_model(model: Option<&Model>) -> bool {
    let Some(m) = model else {
        return true;
    };
    let eng = m.engine.as_str();
    let id_low = m.id.to_ascii_lowercase();
    eng.contains("speech")
        || eng == "openai-audio"
        || id_low.contains("tts")
        || id_low.contains("cosyvoice")
        || m.modes.iter().any(|md| md == "text-to-speech")
        || wire::controls(m)
            .iter()
            .any(|k| k == "voice" || k == "voice_id")
}

fn claim(emitted: &mut BTreeSet<String>, key: &str) -> bool {
    emitted.insert(key.to_owned())
}

fn preset_select(name: &str, caption: &str, shown: &str, values: &[&str]) -> Html {
    html! {
        label {
            (caption)
            select name=(name) {
                option value="" { "Provider default" }
                @for v in values {
                    option value=(*v) selected[shown == *v] { (*v) }
                }
            }
        }
    }
}

fn lang_select(name: &str, shown: &str) -> Html {
    html! {
        label {
            "Language"
            select name=(name) {
                option value="" { "Auto-detect" }
                @for (code, title) in LANG_PRESETS {
                    option value=(*code) selected[shown == *code] { (*title) " (" (*code) ")" }
                }
            }
        }
    }
}

pub(super) fn setting(model: Option<&Model>, key: &str, q: &Form) -> Html {
    let name = format!("p.{key}");
    let shown = q.get(&name);
    if key == "voice" {
        if let Some(m) = model {
            if let Some(arr) = m.limits["voices"].as_array().filter(|a| !a.is_empty()) {
                let vals: Vec<String> = arr.iter().map(value_text).collect();
                return html! {
                    label {
                        "Voice"
                        select name=(name) {
                            option value="" { "Provider default" }
                            @for v in &vals {
                                option value=(v) selected[shown == v.as_str()] { (v) }
                            }
                        }
                    }
                };
            }
            if m.engine == "gemini-speech" || m.id.to_ascii_lowercase().contains("gemini") {
                return preset_select(&name, "Voice (Gemini)", shown, GEMINI_VOICES);
            }
            if matches!(
                m.engine.as_str(),
                "openai-speech" | "openai-audio" | "relay-speech"
            ) {
                return preset_select(&name, "Voice", shown, OPENAI_VOICES);
            }
        } else {
            return preset_select(&name, "Voice", shown, GEMINI_VOICES);
        }
    }
    if key == "language_code" || key == "language" {
        return lang_select(&name, shown);
    }
    if key == "speed" {
        return html! {
            label {
                "Speed (0.25x–4.0x)"
                input type="number" step="0.05" min="0.25" max="4" name=(name) value=(shown) placeholder="1.0";
            }
        };
    }
    if key == "instructions" {
        return html! {
            label {
                "Voice style & delivery instructions"
                textarea class="prompt-input neg-prompt" name=(name) rows="2" dir="auto" placeholder="e.g. Warm, calm narrator pace…"{(shown)}
            }
        };
    }
    if key == "response_format"
        && model.is_some_and(|m| m.engine.contains("speech") || m.engine == "openai-audio")
    {
        let fmts = model
            .and_then(|m| m.limits["formats"].as_array())
            .filter(|a| !a.is_empty());
        if let Some(arr) = fmts {
            let vals: Vec<String> = arr.iter().map(value_text).collect();
            return html! {
                label {
                    "Audio format"
                    select name=(name) {
                        option value="" { "Provider default" }
                        @for v in &vals {
                            option value=(v) selected[shown == v.as_str()] { (v.to_ascii_uppercase()) }
                        }
                    }
                }
            };
        }
        return preset_select(
            &name,
            "Audio format",
            shown,
            &["mp3", "wav", "opus", "flac", "pcm"],
        );
    }
    if key == "quality" && model.is_some_and(|m| m.engine == "ideogram" && m.id.contains("4.6")) {
        return preset_select(
            &name,
            "Quality",
            shown,
            &["very_low", "low", "medium", "high"],
        );
    }

    let spec = model.map(|m| &m.limits["parameters"][key]);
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
    let values = spec
        .and_then(|s| s["values"].as_array())
        .or_else(|| model.and_then(|m| m.limits[key_name].as_array()));
    let lim_u64 = |k: &str| {
        model
            .and_then(|m| m.limits[k].as_u64())
            .map(|n| n.to_string())
    };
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
            | "fps"
    ) || spec.is_some_and(|s| s["type"] == "integer");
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
            | "camera_fixed"
    ) || spec.is_some_and(|s| s["type"] == "boolean");
    let min = spec
        .and_then(|s| s["min"].as_u64())
        .map(|n| n.to_string())
        .or_else(|| match key {
            "duration" => lim_u64("min_duration"),
            "width" | "height" => lim_u64("min_side"),
            _ => None,
        });
    let max = spec
        .and_then(|s| s["max"].as_u64())
        .map(|n| n.to_string())
        .or_else(|| match key {
            "duration" => lim_u64("max_duration"),
            "width" | "height" => lim_u64("max_side"),
            _ => None,
        });
    let caption = match key {
        "n" | "num_images" | "n_samples" | "variants" | "num_outputs" => "Output count".into(),
        "duration" | "duration_seconds" => "Duration (seconds)".into(),
        _ => shell::label(key),
    };
    html! {
        label {
            (caption)
            @if let Some(values) = values.filter(|v| !v.is_empty()) {
                select name=(name) {
                    option value="" { "Provider default" }
                    @for item in values {
                        @let v = value_text(item);
                        option value=(v) selected[shown == v] { (v) }
                    }
                }
            } @else if flag {
                select name=(name) {
                    option value="" { "Provider default" }
                    option value="true" selected[shown == "true"] { "On" }
                    option value="false" selected[shown == "false"] { "Off" }
                }
            } @else if number {
                input type="number" step="1" name=(name) min=[min] max=[max] value=(shown) placeholder="Default";
            } @else {
                input name=(name) value=(shown) placeholder=(if key == "size" { "e.g. 1024x1024" } else { "Optional" });
            }
        }
    }
}

fn ratio_pills(current: &str, options: &[String]) -> Html {
    html! {
        fieldset.pill-group {
            legend { "Aspect ratio" }
            div.ratio-pills role="radiogroup" aria-label="Aspect ratio" {
                label.ratio-pill {
                    input type="radio" name="p.aspect_ratio" value="" checked[current.is_empty()];
                    span { "Auto" }
                }
                @for r in options {
                    label.ratio-pill {
                        input type="radio" name="p.aspect_ratio" value=(r) checked[current == r.as_str()];
                        span { (r) }
                    }
                }
            }
        }
    }
}

fn size_pills(current: &str, options: &[String]) -> Html {
    html! {
        fieldset.pill-group {
            legend { "Resolution / Size preset" }
            div.ratio-pills role="radiogroup" aria-label="Resolution preset" {
                label.ratio-pill {
                    input type="radio" name="p.size" value="" checked[current.is_empty()];
                    span { "Default" }
                }
                @for s in options {
                    label.ratio-pill {
                        input type="radio" name="p.size" value=(s) checked[current == s.as_str()];
                        span { (s) }
                    }
                }
            }
        }
    }
}

/// Renders modality-aware generation controls with strict zero duplicate `p.<key>` fields.
pub(super) fn full_controls(model: Option<&Model>, active_tab: &str, q: &Form) -> Html {
    let modality = detect_modality(model, active_tab);
    let supported: BTreeSet<String> = model
        .map(|m| wire::controls(m).into_iter().collect())
        .unwrap_or_default();
    let open_schema = model.is_none()
        || (supported.is_empty()
            && matches!(
                model.map(|m| m.engine.as_str()),
                Some("fal-queue" | "comfy")
            ));
    let allow = |k: &str| open_schema || supported.contains(k);

    let default_ratios: Vec<String> = ["1:1", "16:9", "9:16", "4:3", "3:4", "3:2", "2:3", "21:9"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let ratios: Vec<String> = model
        .and_then(|m| m.limits["aspect_ratios"].as_array())
        .filter(|a| !a.is_empty())
        .map(|a| a.iter().map(value_text).collect())
        .unwrap_or(default_ratios);

    let default_sizes: Vec<String> = [
        "1024x1024",
        "1024x1536",
        "1536x1024",
        "1792x1024",
        "2048x2048",
        "1K",
        "2K",
        "4K",
        "8K",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let sizes: Vec<String> = model
        .and_then(|m| {
            m.limits["sizes"]
                .as_array()
                .filter(|a| !a.is_empty())
                .or_else(|| m.limits["resolutions"].as_array().filter(|a| !a.is_empty()))
        })
        .map(|a| a.iter().map(value_text).collect())
        .unwrap_or(default_sizes);

    let skip_internal: BTreeSet<&str> = [
        "human_confirmed",
        "v4_prompt",
        "v4_negative_prompt",
        "director_reference_images",
        "characterPrompts",
        "characters",
        "contextImages",
        "reference_image_multiple",
        "reference_strength_multiple",
        "reference_information_extracted_multiple",
    ]
    .into_iter()
    .collect();

    let mut emitted = BTreeSet::new();
    let dim_aspect = (modality == "image" || modality == "video")
        && allow("aspect_ratio")
        && claim(&mut emitted, "aspect_ratio");
    let dim_size = (modality == "image" || modality == "video")
        && allow("size")
        && claim(&mut emitted, "size");
    let dim_res = if (modality == "image" || modality == "video")
        && allow("resolution")
        && claim(&mut emitted, "resolution")
    {
        Some(setting(model, "resolution", q))
    } else {
        None
    };
    let dim_w = if modality == "image" && allow("width") && claim(&mut emitted, "width") {
        Some(setting(model, "width", q))
    } else {
        None
    };
    let dim_h = if modality == "image" && allow("height") && claim(&mut emitted, "height") {
        Some(setting(model, "height", q))
    } else {
        None
    };
    let has_dims =
        dim_aspect || dim_size || dim_res.is_some() || dim_w.is_some() || dim_h.is_some();

    let mut emit_if = |key: &str| -> Option<Html> {
        if allow(key) && claim(&mut emitted, key) {
            Some(setting(model, key, q))
        } else {
            None
        }
    };

    let quality_nodes: Vec<Html> = if modality == "audio" || modality == "3d" {
        Vec::new()
    } else {
        let mut nodes = Vec::new();
        for k in [
            "quality",
            "output_format",
            "format",
            "n",
            "num_images",
            "variants",
            "num_outputs",
            "n_samples",
            "batchSize",
        ] {
            if let Some(h) = emit_if(k) {
                nodes.push(h);
            }
        }
        if modality == "image"
            && let Some(h) = emit_if("background")
        {
            nodes.push(h);
        }
        if let Some(h) = emit_if("seed") {
            nodes.push(h);
        }
        if let Some(h) = emit_if("negative_prompt") {
            nodes.push(h);
        }
        nodes
    };

    let speech = modality == "audio" && is_speech_model(model);
    let audio_nodes: Vec<Html> = if modality == "audio" {
        let keys: &[&str] = if speech {
            &[
                "voice",
                "voice_id",
                "language_code",
                "language",
                "speed",
                "response_format",
                "output_format",
                "format",
                "instructions",
            ]
        } else {
            &[
                "duration_seconds",
                "duration",
                "output_format",
                "format",
                "negative_prompt",
                "seed",
                "lyrics",
            ]
        };
        keys.iter().filter_map(|k| emit_if(k)).collect()
    } else {
        Vec::new()
    };

    let video_nodes: Vec<Html> = if modality == "video" {
        ["duration", "fps", "generate_audio", "audio", "camera_fixed"]
            .iter()
            .filter_map(|k| emit_if(k))
            .collect()
    } else {
        Vec::new()
    };

    let mesh_nodes: Vec<Html> = if modality == "3d" {
        [
            "target_polycount",
            "enable_pbr",
            "pbr",
            "should_texture",
            "texture",
            "output_format",
            "format",
            "seed",
        ]
        .iter()
        .filter_map(|k| emit_if(k))
        .collect()
    } else {
        Vec::new()
    };

    let novel_panel = model.is_some_and(|m| m.engine.starts_with("novel-"));
    if novel_panel {
        for k in [
            "effort",
            "director_reference_type",
            "prefer_same_outfit",
            "transparent_background",
        ] {
            claim(&mut emitted, k);
        }
    }

    let extra_keys: Vec<String> = model
        .map(|m| {
            wire::controls(m)
                .into_iter()
                .filter(|k| !skip_internal.contains(k.as_str()) && claim(&mut emitted, k))
                .collect()
        })
        .unwrap_or_default();

    html! {
        @if has_dims {
            section.ctrl-section {
                div.ctrl-section-head {
                    span { "Dimensions & Aspect Ratio" }
                    @if model.is_none() {
                        span.tag { "Universal presets" }
                    }
                }
                @if dim_aspect { (ratio_pills(q.get("p.aspect_ratio"), &ratios)) }
                @if dim_size { (size_pills(q.get("p.size"), &sizes)) }
                @if dim_res.is_some() || dim_w.is_some() || dim_h.is_some() {
                    div.ctrl-grid-3 {
                        @if let Some(h) = dim_res { (h) }
                        @if let Some(h) = dim_w { (h) }
                        @if let Some(h) = dim_h { (h) }
                    }
                }
            }
        }

        @if !quality_nodes.is_empty() {
            section.ctrl-section {
                div.ctrl-section-head { span { "Quality & Output" } }
                div.ctrl-grid {
                    @for h in quality_nodes { (h) }
                }
            }
        }

        @if !video_nodes.is_empty() {
            details open {
                summary { "Video controls" }
                div.ctrl-grid { @for h in video_nodes { (h) } }
            }
        }

        @if !audio_nodes.is_empty() {
            details open {
                summary { (if speech { "Speech / TTS controls" } else { "Audio & Music controls" }) }
                div.ctrl-grid { @for h in audio_nodes { (h) } }
            }
        }

        @if !mesh_nodes.is_empty() {
            details open {
                summary { "3D mesh controls" }
                div.ctrl-grid { @for h in mesh_nodes { (h) } }
            }
        }

        @if (open_schema && modality == "image") || !extra_keys.is_empty() {
            details open[modality == "image" && !extra_keys.is_empty()] {
                summary {
                    (if model.is_some_and(|m| m.engine == "higgsfield") {
                        "Camera, lighting and direction"
                    } else {
                        "Sampling & provider-specific controls"
                    })
                }
                div.ctrl-grid {
                    @if extra_keys.is_empty() {
                        @if claim(&mut emitted, "steps") { (setting(None, "steps", q)) }
                        @if claim(&mut emitted, "cfg_scale") {
                            label { "Guidance / CFG scale" input type="number" step="0.1" min="0" max="30" name="p.cfg_scale" value=(q.get("p.cfg_scale")) placeholder="Default"; }
                        }
                        @if claim(&mut emitted, "sampler") { (setting(None, "sampler", q)) }
                        @if claim(&mut emitted, "input_fidelity") {
                            label { "Input fidelity" select name="p.input_fidelity" {
                                option value="" { "Default" }
                                option value="low" selected[q.get("p.input_fidelity") == "low"] { "Low" }
                                option value="high" selected[q.get("p.input_fidelity") == "high"] { "High" }
                            }}
                        }
                    } @else {
                        @for key in &extra_keys {
                            (setting(model, key, q))
                        }
                    }
                }
            }
        }

        @if novel_panel {
            section.ctrl-section {
                h3 { "NovelAI V5 & Director controls" }
                div.pair {
                    label {
                        "Effort level (V5 Full)"
                        select name="p.effort" {
                            option value="" { "Default (High)" }
                            option value="high" selected[q.get("p.effort")=="high"] { "High (full steps & controls)" }
                            option value="medium" selected[q.get("p.effort")=="medium"] { "Medium (14 steps, ~42% lower cost)" }
                        }
                    }
                    label {
                        "Precise reference type"
                        select name="p.director_reference_type" {
                            option value="" { "Auto" }
                            option value="character" selected[q.get("p.director_reference_type")=="character"] { "Character" }
                            option value="style" selected[q.get("p.director_reference_type")=="style"] { "Style" }
                            option value="character&style" selected[q.get("p.director_reference_type")=="character&style"] { "Character & Style" }
                            option value="outfit" selected[q.get("p.director_reference_type")=="outfit"] { "Outfit (V5)" }
                        }
                    }
                }
                div.pair {
                    label.check { input type="checkbox" name="p.prefer_same_outfit" value="true" checked[q.get("p.prefer_same_outfit")=="true"]; "Prefer same outfit" }
                    label.check { input type="checkbox" name="p.transparent_background" value="true" checked[q.get("p.transparent_background")=="true"]; "Transparent background" }
                }
            }
            p.notice { "NovelAI requires you to start each request yourself. Confirmation applies to this request only." }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_controls_render_presets_even_without_catalog_model() {
        let q = Form::query("p.aspect_ratio=16:9&p.size=1024x1024&p.quality=high").unwrap();
        let html = full_controls(None, "image", &q).into_string();
        assert!(html.contains("16:9"));
        assert!(html.contains("1024x1024"));
        assert!(html.contains("4K"));
        assert!(html.contains("Output count"));
        assert!(html.contains("Negative prompt"));
        assert!(html.contains("Seed"));

        let vid = full_controls(None, "video", &Form::default()).into_string();
        assert!(vid.contains("Video controls"));
        let aud = full_controls(None, "audio", &Form::default()).into_string();
        assert!(aud.contains("Speech / TTS controls"));
        assert!(aud.contains("Zephyr"));
        assert!(!aud.contains("Dimensions & Aspect Ratio"));
        let td = full_controls(None, "3d", &Form::default()).into_string();
        assert!(td.contains("3D mesh controls"));

        // Catalog-backed Higgsfield & NovelAI models cover every setting() branch
        let higgs = Model {
            provider: "higgsfield".into(),
            id: "h1".into(),
            name: "Higgs".into(),
            modes: vec!["text-to-video".into()],
            engine: "higgsfield".into(),
            limits: serde_json::json!({
                "resolutions": ["720p", "1080p"],
                "aspect_ratios": ["16:9", "9:16"],
                "durations": [5, 10],
                "min_side": 256,
                "max_side": 2048,
                "parameters": {
                    "resolution": {"type": "string", "values": ["720p", "1080p"]},
                    "duration": {"type": "integer", "values": [5, 10]},
                    "camera_fixed": {"type": "boolean"},
                    "fps": {"type": "integer", "min": 12, "max": 60},
                    "strength": {"type": "string"}
                }
            }),
            note: None,
        };
        let hh = full_controls(Some(&higgs), "video", &q).into_string();
        assert!(hh.contains("Camera, lighting and direction"));
        assert!(hh.contains("1080p"));
        let nai = Model {
            provider: "novelai".into(),
            id: "nai".into(),
            name: "NAI".into(),
            modes: vec!["text-to-image".into()],
            engine: "novel-image".into(),
            limits: serde_json::json!({ "sizes": ["832x1216"] }),
            note: None,
        };
        assert!(
            full_controls(Some(&nai), "image", &q)
                .into_string()
                .contains("NovelAI requires")
        );
    }

    #[test]
    fn full_controls_emit_zero_duplicate_param_fields_across_catalog() {
        let cat = crate::router::catalog::get().unwrap();
        let q = Form::default();
        for p in &cat.providers {
            for m in cat.group(&p.id) {
                let tab = detect_modality(Some(m), "image");
                let markup = full_controls(Some(m), tab, &q).into_string();
                let mut seen = BTreeSet::new();
                for tag in markup.split('<').skip(1) {
                    let is_radio = tag.starts_with("input") && tag.contains("type=\"radio\"");
                    if let Some(pos) = tag.find("name=\"p.") {
                        let rest = &tag[pos + 8..];
                        if let Some(key) = rest.split('"').next() {
                            if is_radio {
                                let val = tag
                                    .find("value=\"")
                                    .and_then(|vp| tag[vp + 7..].split('"').next())
                                    .unwrap_or("");
                                assert!(
                                    seen.insert(format!("radio:{key}={val}")),
                                    "duplicate radio p.{key}={val} in {} / {}",
                                    p.id,
                                    m.id
                                );
                            } else {
                                assert!(
                                    seen.insert(format!("field:{key}")),
                                    "duplicate p.{key} in {} / {}",
                                    p.id,
                                    m.id
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
