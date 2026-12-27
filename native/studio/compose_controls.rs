//! Always-visible full generation controls for `Create` (works for catalog AND gateway/custom models).
use super::{Form, shell};
use crate::router::{catalog::Model, wire};
use maud::{Html, html};
use serde_json::Value;
use std::collections::BTreeSet;

fn value_text(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string())
}

pub(super) fn setting(model: Option<&Model>, key: &str, q: &Form) -> Html {
    let name = format!("p.{key}");
    let shown = q.get(&name);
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
        "n" | "num_images" | "n_samples" | "variants" => "Output count".into(),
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
            input name=(name) value=(shown) placeholder=(if key=="size"{"e.g. 1024x1024"}else{"Optional"});
        }
    }}
}

fn ratio_pills(current: &str, options: &[String]) -> Html {
    html! {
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

fn size_pills(current: &str, options: &[String]) -> Html {
    html! {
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

/// Renders rich, always-visible generation controls across Image, Video, Audio, and 3D modes.
pub(super) fn full_controls(model: Option<&Model>, active_tab: &str, q: &Form) -> Html {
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

    let handled: BTreeSet<&str> = [
        "aspect_ratio",
        "size",
        "resolution",
        "width",
        "height",
        "quality",
        "output_format",
        "format",
        "n",
        "num_images",
        "background",
        "seed",
        "negative_prompt",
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

    let extra_keys: Vec<String> = model
        .map(|m| {
            wire::controls(m)
                .into_iter()
                .filter(|k| !handled.contains(k.as_str()))
                .collect()
        })
        .unwrap_or_default();

    let out_guess = model
        .and_then(|m| m.outputs().first().copied())
        .unwrap_or(match active_tab {
            "video" => "video",
            "audio" => "audio",
            "3d" => "3d",
            _ => "image",
        });

    let formats: &[&str] = match out_guess {
        "video" => &["mp4", "webm"],
        "audio" => &["wav", "mp3", "flac"],
        "3d" => &["glb"],
        _ => &["png", "jpeg", "webp"],
    };

    html! {
        section.ctrl-section {
            div.ctrl-section-head {
                span { "Dimensions & Aspect Ratio" }
                @if model.is_none() {
                    span.tag { "Universal presets" }
                }
            }
            label { "Aspect ratio" (ratio_pills(q.get("p.aspect_ratio"), &ratios)) }
            label { "Resolution / Size preset" (size_pills(q.get("p.size"), &sizes)) }
            div.ctrl-grid-3 {
                label { "Custom size" input name="p.resolution" value=(q.get("p.resolution")) placeholder="1K / 2K / 4K / 8K"; }
                label { "Width (px)" input type="number" step="1" min="64" max="8192" name="p.width" value=(q.get("p.width")) placeholder="Auto"; }
                label { "Height (px)" input type="number" step="1" min="64" max="8192" name="p.height" value=(q.get("p.height")) placeholder="Auto"; }
            }
        }

        section.ctrl-section {
            div.ctrl-section-head { span { "Quality & Output" } }
            div.ctrl-grid {
                label {
                    "Quality"
                    select name="p.quality" {
                        option value="" { "Provider default" }
                        @for qv in ["low", "medium", "high", "standard", "hd"] {
                            option value=(qv) selected[q.get("p.quality") == qv] { (if qv == "hd" { "HD".to_owned() } else { shell::label(qv) }) }
                        }
                    }
                }
                label {
                    "Output format"
                    select name="p.output_format" {
                        option value="" { "Provider default" }
                        @for fv in formats {
                            option value=(*fv) selected[q.get("p.output_format") == *fv] { (fv.to_ascii_uppercase()) }
                        }
                    }
                }
                label {
                    "Output count (n)"
                    input type="number" step="1" min="1" max="10" name="p.n" value=(q.get("p.n")) placeholder="1";
                }
                label {
                    "Background"
                    select name="p.background" {
                        option value="" { "Provider default" }
                        @for bv in ["auto", "opaque", "transparent"] {
                            option value=(bv) selected[q.get("p.background") == bv] { (shell::label(bv)) }
                        }
                    }
                }
                label {
                    "Seed"
                    input type="number" step="1" min="0" name="p.seed" value=(q.get("p.seed")) placeholder="Random";
                }
                label {
                    "Negative prompt"
                    textarea class="prompt-input neg-prompt" name="p.negative_prompt" rows="3" dir="auto" placeholder="What to avoid…"{(q.get("p.negative_prompt"))}
                }
            }
        }

        @if out_guess == "video" || active_tab == "video" {
            details open {
                summary { "Video controls" }
                div.ctrl-grid {
                    (setting(model, "duration", q))
                    (setting(model, "fps", q))
                    (setting(model, "generate_audio", q))
                    (setting(model, "camera_fixed", q))
                }
            }
        }
        @if out_guess == "audio" || active_tab == "audio" {
            details open {
                summary { "Audio controls" }
                div.ctrl-grid {
                    (setting(model, "duration_seconds", q))
                    (setting(model, "voice", q))
                    label { "Lyrics / script" input name="p.lyrics" value=(q.get("p.lyrics")) placeholder="Optional"; }
                }
            }
        }
        @if out_guess == "3d" || active_tab == "3d" {
            details open {
                summary { "3D mesh controls" }
                div.ctrl-grid {
                    (setting(model, "target_polycount", q))
                    (setting(model, "enable_pbr", q))
                    (setting(model, "should_texture", q))
                }
            }
        }

        details open[active_tab == "image" && !extra_keys.is_empty()] {
            summary {
                (if model.is_some_and(|m| m.engine == "higgsfield") {
                    "Camera, lighting and direction"
                } else {
                    "Sampling & provider-specific controls"
                })
            }
            div.ctrl-grid {
                @if extra_keys.is_empty() {
                    label { "Inference steps" input type="number" step="1" min="1" max="150" name="p.steps" value=(q.get("p.steps")) placeholder="Default"; }
                    label { "Guidance / CFG scale" input type="number" step="0.1" min="0" max="30" name="p.cfg_scale" value=(q.get("p.cfg_scale")) placeholder="Default"; }
                    label { "Sampler" input name="p.sampler" value=(q.get("p.sampler")) placeholder="Provider default"; }
                    label { "Input fidelity" select name="p.input_fidelity" {
                        option value="" { "Default" }
                        option value="low" selected[q.get("p.input_fidelity") == "low"] { "Low" }
                        option value="high" selected[q.get("p.input_fidelity") == "high"] { "High" }
                    }}
                } @else {
                    @for key in &extra_keys {
                        (setting(model, key, q))
                    }
                }
            }
        }

        @if model.is_some_and(|m| m.engine.starts_with("novel-")) {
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
        assert!(aud.contains("Audio controls"));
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
}
