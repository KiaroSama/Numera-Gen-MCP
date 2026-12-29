//! Modality-aware, single-emission generation controls for `Create` (catalog AND custom models).
use super::{Form, shell};
use crate::router::{catalog::Model, wire};
use maud::{Html, html};
use serde_json::Value;
use std::collections::BTreeSet;

#[path = "compose_presets.rs"]
mod presets;
use presets::{GEMINI_VOICES, LANG_PRESETS, OPENAI_VOICES};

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
    if let Some(m) = model.filter(|m| m.engine == "replicate")
        && let Some(values) = m.limits["parameters"][key]["values"].as_array()
    {
        let vals = values.iter().map(value_text).collect::<Vec<_>>();
        return preset_select(
            &name,
            &shell::label(key),
            shown,
            &vals.iter().map(String::as_str).collect::<Vec<_>>(),
        );
    }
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
    if key == "speed" && model.is_none_or(|m| m.engine != "replicate") {
        let is_qwen = model.is_some_and(|m| m.engine == "qwen-speech");
        let (min_s, max_s, lbl) = if is_qwen {
            ("0.5", "2", "Speed (0.5x–2.0x)")
        } else {
            ("0.25", "4", "Speed (0.25x–4.0x)")
        };
        return html! {
            label {
                (lbl)
                input type="number" step="0.05" min=(min_s) max=(max_s) name=(name) value=(shown) placeholder="1.0";
            }
        };
    }
    if key == "instructions" {
        return html! {
            label.neg-prompt-field {
                "Voice style & delivery instructions"
                textarea class="prompt-input neg-prompt" name=(name) rows="2" dir="auto" placeholder="e.g. Warm, calm narrator pace…"{(shown)}
            }
        };
    }
    if matches!(
        key,
        "negative_prompt" | "negativePrompts" | "negativePrompt"
    ) {
        return html! {
            label.neg-prompt-field {
                (shell::label(key))
                textarea class="prompt-input neg-prompt" name=(name) rows="2" dir="auto" placeholder="Things to avoid in the output…"{(shown)}
            }
        };
    }
    if key == "sample_rate" && model.is_none_or(|m| m.engine != "replicate") {
        return preset_select(
            &name,
            "Sample rate (Hz)",
            shown,
            &["8000", "12000", "16000", "22050", "24000", "44100", "48000"],
        );
    }
    if key == "generate_type" {
        return preset_select(
            &name,
            "Generate type",
            shown,
            &["Normal", "LowPoly", "Geometry", "Sketch"],
        );
    }
    if key == "character_orientation" {
        return preset_select(&name, "Character orientation", shown, &["image", "video"]);
    }
    if key == "rendering_speed" {
        return preset_select(
            &name,
            "Rendering speed",
            shown,
            &["TURBO", "DEFAULT", "QUALITY"],
        );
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
    let max = spec
        .and_then(|s| s["max"].as_u64())
        .map(|n| n.to_string())
        .or_else(|| match key {
            "duration" => lim_u64("max_duration"),
            "width" | "height" => lim_u64("max_side"),
            "n" | "num_images" | "variants" | "num_outputs" | "n_samples" => {
                Some(wire::max_output_count(model).to_string())
            }
            "face_count" => Some("1500000".to_owned()),
            _ => None,
        });
    let min = spec
        .and_then(|s| s["min"].as_u64())
        .map(|n| n.to_string())
        .or_else(|| match key {
            "duration" => lim_u64("min_duration"),
            "width" | "height" => lim_u64("min_side"),
            "n" | "num_images" | "variants" | "num_outputs" | "n_samples" => Some("1".to_owned()),
            "face_count" => Some("40000".to_owned()),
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
            } @else if spec.is_some_and(|v| v["type"]=="number") {
                input type="number" step="any" name=(name) min=[min] max=[max] value=(shown) placeholder="Default";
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
        .and_then(|m| {
            m.limits["parameters"]["aspect_ratio"]["values"]
                .as_array()
                .or_else(|| m.limits["aspect_ratios"].as_array())
        })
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
            m.limits["parameters"]["size"]["values"]
                .as_array()
                .or_else(|| m.limits["sizes"].as_array())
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
        let keys: &[&str] = if open_schema {
            &["quality", "output_format", "n"]
        } else {
            &[
                "quality",
                "output_format",
                "format",
                "n",
                "num_images",
                "variants",
                "num_outputs",
                "n_samples",
                "batchSize",
            ]
        };
        for k in keys {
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
            if open_schema {
                &[
                    "voice",
                    "language_code",
                    "speed",
                    "response_format",
                    "instructions",
                ]
            } else {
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
            }
        } else if open_schema {
            &[
                "duration_seconds",
                "output_format",
                "negative_prompt",
                "seed",
                "lyrics",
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
        let keys: &[&str] = if open_schema {
            &["duration", "fps", "generate_audio", "camera_fixed"]
        } else {
            &["duration", "fps", "generate_audio", "audio", "camera_fixed"]
        };
        keys.iter().filter_map(|k| emit_if(k)).collect()
    } else {
        Vec::new()
    };

    let mesh_nodes: Vec<Html> = if modality == "3d" {
        let keys: &[&str] = if open_schema {
            &[
                "target_polycount",
                "enable_pbr",
                "should_texture",
                "output_format",
                "seed",
            ]
        } else {
            &[
                "target_polycount",
                "enable_pbr",
                "pbr",
                "should_texture",
                "texture",
                "output_format",
                "format",
                "seed",
            ]
        };
        keys.iter().filter_map(|k| emit_if(k)).collect()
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
#[path = "compose_controls_tests.rs"]
mod tests;
