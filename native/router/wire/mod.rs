//! Build a single provider operation. Bind all user inputs before a billable request.
mod audio_ext;
pub(super) mod contracts_ext;
mod gemini_speech;
mod image;
pub(super) mod legacy_ext;
mod media;
mod novel;
pub(super) mod realtime_ws;
mod replicate;
mod replies;
mod tasks;
#[cfg(test)]
mod tests_catalog_matrix;
#[cfg(test)]
mod tests_image;
#[cfg(test)]
mod tests_media_more;
#[cfg(test)]
mod tests_prepare;
#[cfg(test)]
mod tests_prepare_media;
#[cfg(test)]
mod tests_pixai_tsubaki;
#[cfg(test)]
mod tests_preview;
#[cfg(test)]
mod tests_replies;
#[cfg(test)]
mod tests_replies_more;
#[cfg(test)]
mod tests_shape_audio;
#[cfg(test)]
mod tests_transport;
mod transport;

use super::catalog::{Model, invalid};
use crate::{
    compat::value::Value as ConfigValue,
    error::{NumeraError, Result},
    media::{
        Kind,
        fal::{Artifact, Reference},
    },
    services::media_request::Request,
};
use serde_json::{Value, json};
use std::collections::HashMap;

pub use tasks::{cancel, minimum_poll_ms, poll};
pub use transport::submit;

#[derive(Debug)]
pub enum Outcome {
    Pending(Value),
    Complete(Vec<Artifact>),
    Draft(Vec<Artifact>, String),
    Failed(&'static str),
}

pub struct Operation {
    path: String,
    data: Value,
    query: Value,
    headers: HashMap<String, String>,
    multipart: bool,
    files: Vec<(String, String)>,
}

impl Operation {
    pub fn data(&self) -> &Value {
        &self.data
    }

    fn new(path: impl Into<String>, data: Value) -> Self {
        Self {
            path: path.into(),
            data,
            query: json!({}),
            headers: HashMap::new(),
            multipart: false,
            files: Vec::new(),
        }
    }
    fn multipart(mut self) -> Self {
        self.multipart = true;
        self
    }
    fn file(&mut self, field: &str, r: &Reference) {
        self.files.push((field.into(), r.url.clone()));
    }
    pub fn identity(&self) -> Value {
        let files = self.files.iter().map(|(name, _)| name).collect::<Vec<_>>();
        json!({"operation":self.path,"query":self.query,"headers":self.headers,"multipart":self.multipart,
            "parts":files,"body":self.data})
    }
}

pub struct Input<'a> {
    pub model: &'a Model,
    pub request: &'a Request,
    pub refs: &'a [Reference],
    pub parameters: &'a Value,
    pub connection: &'a ConfigValue,
}

// Only the four documented direct PixAI DiT routes have this contract.
fn pixai_tsubaki_flash(model: &Model) -> Option<bool> {
    if model.provider != "pixai" || model.engine != "pixai-image" {
        return None;
    }
    match model.id.as_str() {
        "2024383379556065549" | "2084181602237314823" => Some(false),
        "2050048243034896798" | "2088487252071792482" => Some(true),
        _ => None,
    }
}

fn allowed(model: &Model) -> &'static str {
    match model.engine.as_str() {
        "openai-image" | "relay-image" => {
            "size quality n background output_format output_compression moderation input_fidelity user"
        }
        "surplus-image" => "size n quality response_format",
        "deep-image" => {
            "size n response_format negative_prompt seed num_inference_steps guidance_scale"
        }
        "meta-image" => "size n",
        "grok-image" => "resolution aspect_ratio n",
        "openrouter-image" => {
            "resolution aspect_ratio output_format n size background quality output_compression seed"
        }
        "venice-image" => {
            "resolution aspect_ratio width height steps seed format quality variants negative_prompt style_preset cfg_scale safe_mode hide_watermark embed_exif_metadata return_binary"
        }
        "venice-edit" => "resolution aspect_ratio quality output_format",
        "venice-upscale" => "scale enhance enhanceCreativity enhancePrompt replication",
        "gemini-image" => "resolution aspect_ratio seed temperature",
        "vertex-imagen" => {
            "aspect_ratio n negative_prompt seed enhance_prompt person_generation output_format"
        }
        "bfl-image" if model.id == "flux-3.1-image" => {
            "width height resolution aspect_ratio output_format safety_tolerance grounding mode"
        }
        "bfl-image" => {
            "width height seed aspect_ratio output_format safety_tolerance prompt_upsampling"
        }
        "ideogram" if model.id == "ideogram-4" || model.id == "ideogram-4-0" => {
            "size quality background seed num_images magic_prompt rendering_speed enable_copyright_detection"
        }
        "ideogram" => {
            "size quality background seed num_images magic_prompt enable_copyright_detection"
        }
        "pixai-image" if pixai_tsubaki_flash(model) == Some(false) => {
            "width height negativePrompt negativePrompts seed batchSize contextImages"
        }
        "pixai-image" if pixai_tsubaki_flash(model) == Some(true) => {
            "width height seed batchSize contextImages"
        }
        "pixai-image" => {
            "width height negativePrompts samplingSteps samplingMethod cfgScale seed batchSize contextImages"
        }
        "pixai-video" => "firstFrameMediaId lastFrameMediaId duration",
        "firefly-image" => "resolution aspect_ratio seed",
        "firefly-video" => "size seed",
        "civitai" => {
            "width height modelVersion cfgScale steps seed negativePrompt engine model operation"
        }
        "hf-image" => "width height num_inference_steps guidance_scale negative_prompt seed",
        "uncensored-image" => "image_width image_height",
        "kling" => "resolution duration aspect_ratio prompt_mode",
        "kling-draft" => "draft_id",
        "higgsfield" => {
            "duration resolution aspect_ratio generate_audio camera_movement camera_lens camera_aperture camera_model era genre pacing light color_palette"
        }
        "openrouter-video" => {
            "duration resolution quality size aspect_ratio seed generate_audio task upscale_factor creativity"
        }
        "venice-video" => "duration resolution aspect_ratio audio hdr bitrate_mode negative_prompt",
        "venice-music" => "duration_seconds lyrics_prompt force_instrumental loop",
        "grok-video" => "aspect_ratio duration resolution",
        "grok-edit" => "operation duration resolution",
        "meta-video" | "relay-video" => "duration ratio size aspect_ratio",
        "veo" => "aspect_ratio duration resolution generate_audio negative_prompt seed",
        "surplus-video" => "duration_seconds aspect_ratio resolution",
        "surplus-music" => "duration_seconds lyrics",
        "deep-video" => {
            "num_frames height width num_inference_steps guidance_scale negative_prompt seed"
        }
        "bfl-video" => "duration resolution aspect_ratio seed",
        "runway" => "ratio duration seed",
        "openai-speech" | "relay-speech" => "voice response_format speed instructions",
        "openai-audio" => "voice response_format format instructions",
        "gemini-speech" if model.id.starts_with("gemini-3.8-") => {
            "voice language_code speakers speech_style"
        }
        "gemini-speech" => "voice language_code speakers",
        "gemini-music" => {
            if model.provider == "vertex" {
                "negative_prompt seed"
            } else {
                "output_format"
            }
        }
        "together-speech" => "voice response_format speed",
        "qwen-speech" if model.id.contains("cosyvoice") || model.id.contains("qwen-audio-") => {
            "voice response_format sample_rate speed"
        }
        "qwen-speech" => "voice response_format speed",
        "eleven-sfx" | "eleven-music" => "duration duration_seconds",
        "venice-speech" | "surplus-speech" => "voice response_format speed",
        "grok-speech" => "voice_id language",
        "deep-speech" => "voice speed",
        "eleven" => {
            "voice_id output_format language_code stability similarity_boost style use_speaker_boost speed"
        }
        "stable-audio" => "duration seed output_format negative_prompt",
        "meshy" => "ai_model should_texture enable_pbr topology target_polycount",
        "tripo" => "texture pbr face_limit geometry_preset texture_quality",
        "novel-tool" => novel::tool_fields(&model.id).unwrap_or(""),
        "novel-image" => novel::FIELDS,
        "gflow" if model.modes.iter().any(|m| m.ends_with("-video")) => {
            "aspect_ratio duration resolution"
        }
        "gflow" => "aspect_ratio resolution",
        "pollinations-image" => "width height seed response_format n",
        eng if legacy_ext::handles(eng) => legacy_ext::allowed_fields(eng),
        eng if contracts_ext::handles(eng) => contracts_ext::allowed_fields(eng),
        eng if realtime_ws::handles(eng) => realtime_ws::allowed_fields(eng),
        _ => "",
    }
}

/// Shared prompt requirement rule across Studio HTML, JS, CLI, MCP, and wire preflight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptRule {
    Required,
    Optional,
    Forbidden,
}

pub fn prompt_rule(model: Option<&Model>) -> PromptRule {
    let Some(m) = model else {
        return PromptRule::Required;
    };
    if m.engine == "replicate" {
        return replicate::prompt_rule(m);
    }
    if m.engine == "novel-tool" {
        return if m.id == "augment-image" {
            PromptRule::Optional
        } else {
            PromptRule::Forbidden
        };
    }
    if m.engine == "venice-upscale" || contracts_ext::prompt_forbidden(m) {
        return PromptRule::Forbidden;
    }
    if matches!(m.engine.as_str(), "kling-draft")
        || (matches!(m.engine.as_str(), "meshy" | "tripo")
            && m.modes.iter().any(|md| md == "image-to-3d"))
        || contracts_ext::prompt_optional(m)
        || (m.engine == "venice-video" && m.modes.iter().any(|md| md == "video-to-video"))
    {
        return PromptRule::Optional;
    }
    PromptRule::Required
}

/// Per-model maximum output count bound enforced in both HTML controls and wire validation.
pub fn max_output_count(model: Option<&Model>) -> u64 {
    let Some(m) = model else {
        return 10;
    };
    if m.provider == "fireworks" {
        return 1;
    }
    if m.provider == "venice" && matches!(m.id.as_str(), "flux-3-1-image" | "muse-image-2") {
        return 4;
    }
    m.limits["max_outputs"].as_u64().unwrap_or(10)
}

pub fn control_specs(model: &Model) -> Value {
    match model.engine.as_str() {
        "novel-image" => novel::control_specs(),
        "kling" => json!({
            "duration":{"type":"integer","min":model.limits["min_duration"],"max":model.limits["max_duration"]},
            "resolution":{"type":"string","values":model.limits["resolutions"]},
            "aspect_ratio":{"type":"string","values":model.limits["aspect_ratios"]},
            "prompt_mode":{"type":"string","values":model.limits["prompt_modes"]},
        }),
        "gemini-music" if model.provider == "google" => {
            json!({"output_format":{"type":"string","values":model.limits["formats"]}})
        }
        "novel-tool" if model.id == "augment-image" => {
            json!({"req_type":{"type":"string","values":["lineart","sketch","declutter","colorize","emotion","bg-removal"]}})
        }
        _ => model.limits["parameters"].clone(),
    }
}

pub fn controls(model: &Model) -> Vec<String> {
    if let Some(fields) = model.limits["parameters"].as_object() {
        return fields
            .keys()
            .filter(|s| s.as_str() != "input_references")
            .cloned()
            .collect();
    }
    allowed(model)
        .split_ascii_whitespace()
        .filter(|key| *key != "negativePrompts" || pixai_tsubaki_flash(model) != Some(false))
        .map(str::to_owned)
        .collect()
}

fn valid_field(key: &str, value: &Value) -> bool {
    let int = |a: u64, b: u64| value.as_u64().is_some_and(|n| (a..=b).contains(&n));
    let num = |a: f64, b: f64| {
        value
            .as_f64()
            .is_some_and(|n| n.is_finite() && (a..=b).contains(&n))
    };
    let string = |n| {
        value
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= n && !s.contains('\0'))
    };
    match key {
        "speakers" => value.is_array(),
        "duration" | "duration_seconds" => {
            int(1, 86_400)
                || value.as_str() == Some("Auto")
                || value.as_str().is_some_and(|s| {
                    s.strip_suffix('s')
                        .and_then(|v| v.parse::<u64>().ok())
                        .is_some_and(|n| (1..=86400).contains(&n))
                })
        }
        "seed" | "extra_noise_seed" => int(0, u32::MAX.into()),
        "output_compression" | "output_quality" => int(0, 100),
        "width" | "height" => int(1, 32768),
        "n" | "num_outputs" | "variants" | "n_samples" => int(1, 10),
        "steps" | "samplingSteps" | "num_inference_steps" | "num_frames" => int(1, 512),
        "stability" | "similarity_boost" | "style" | "enhanceCreativity" => num(0., 1.),
        "speed" => num(0.25, 4.),
        "sample_rate" => matches!(
            value.as_u64(),
            Some(8000 | 12000 | 16000 | 22050 | 24000 | 44100 | 48000)
        ),
        "bit_rate" => int(8, 512),
        "face_count" => int(40_000, 1_500_000),
        "lora_scale" => num(0., 2.),
        "pitch" => value.as_i64().is_some_and(|n| (-12..=12).contains(&n)),
        "volume" => num(0., 10.),
        "keep_original_sound" => value.is_boolean(),
        "temperature"
        | "cfg_scale"
        | "cfgScale"
        | "guidance_scale"
        | "scale"
        | "upscale_factor"
        | "creativity"
        | "declared_blur_sigma" => num(0., 100.),
        "grounding"
        | "enable_copyright_detection"
        | "audio"
        | "generate_audio"
        | "hdr"
        | "enhance"
        | "should_texture"
        | "enable_pbr"
        | "pbr"
        | "texture"
        | "prompt_upsampling"
        | "force_instrumental"
        | "loop"
        | "safe_mode"
        | "hide_watermark"
        | "embed_exif_metadata"
        | "return_binary"
        | "use_speaker_boost"
        | "human_confirmed" => value.is_boolean(),
        "batchSize" => matches!(value.as_u64(), Some(1 | 4)),
        "image_width" | "image_height" => int(256, 2048),
        "num_images" => int(1, 8),
        "safety_tolerance" => int(0, 6),
        "target_polycount" | "face_limit" => int(1, 10_000_000),
        "contextImages" => value.as_array().is_some_and(|a| {
            !a.is_empty() && a.len() <= 3 && a.iter().all(|v| v.as_str().is_some_and(safe_id))
        }),
        "draft_id" | "voice_id" | "firstFrameMediaId" | "lastFrameMediaId" => {
            value.as_str().is_some_and(safe_id)
        }
        "negative_prompt" | "negativePrompts" | "instructions" | "enhancePrompt" | "lyrics"
        | "lyrics_prompt" => string(32768),
        "defry" => int(0, 5),
        "output_format" | "format" | "response_format" => matches!(
            value.as_str(),
            Some(
                "png"
                    | "jpeg"
                    | "webp"
                    | "wav"
                    | "mp3"
                    | "pcm"
                    | "opus"
                    | "flac"
                    | "mp3_44100_128"
                    | "b64_json"
                    | "url"
            )
        ),
        _ => string(256),
    }
}

fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
        && !matches!(value, "." | "..")
}

fn field(obj: &Value, key: &str) -> Result<()> {
    if obj.get(key).is_none() {
        return Err(invalid("Fill in all required controls for this model."));
    }
    Ok(())
}

fn rename(obj: &mut Value, old: &str, new: &str) {
    if let Some(v) = obj.as_object_mut().and_then(|o| o.remove(old)) {
        obj[new] = v;
    }
}

fn data(url: &str) -> Result<&str> {
    url.split_once(";base64,")
        .map(|(_, tail)| tail)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Supply an encoded, verified source file."))
}

fn media_role(r: &Reference, kind: Kind, roles: &[&str]) -> Result<()> {
    if r.kind != kind || !roles.contains(&r.role.as_str()) {
        return Err(invalid(
            "Choose a reference kind and role supported by this operation.",
        ));
    }
    Ok(())
}

impl Input<'_> {
    fn prompt(&self) -> Result<&str> {
        self.request
            .prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| invalid("A prompt is required."))
    }

    fn images(&self) -> Result<Vec<&str>> {
        self.refs
            .iter()
            .map(|r| {
                media_role(r, Kind::Image, &["image", "reference", "base"])?;
                Ok(r.url.as_str())
            })
            .collect()
    }

    fn public(&self, index: usize) -> Result<&str> {
        let value = self
            .request
            .references
            .get(index)
            .and_then(|r| r.url.as_deref())
            .ok_or_else(|| {
                invalid("This service requires an existing public HTTPS URL. No upload was made.")
            })?;
        let url = url::Url::parse(value).map_err(|_| invalid("Check the media URL."))?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.host_str().is_none()
        {
            return Err(invalid(
                "Supply an HTTPS media URL without embedded credentials or a fragment.",
            ));
        }
        Ok(value)
    }

    fn one(&self, kind: Kind, roles: &[&str]) -> Result<&Reference> {
        let [r] = self.refs else {
            return Err(invalid("Select exactly one reference for this operation."));
        };
        media_role(r, kind, roles)?;
        Ok(r)
    }

    pub fn prepare(&self) -> Result<Operation> {
        super::plan::validate(self.model, self.request, self.parameters)?;
        if self.request.references.len() != self.refs.len() {
            return Err(invalid("The reference set changed during preparation."));
        }
        let engine = self.model.engine.as_str();
        if engine == "novel-image" || engine == "novel-tool" {
            return novel::prepare(self);
        }
        if engine == "replicate" {
            return replicate::prediction(self);
        }
        if legacy_ext::handles(engine) {
            return legacy_ext::prepare(self);
        }
        if contracts_ext::handles(engine) {
            return contracts_ext::prepare(self);
        }
        if realtime_ws::handles(engine) {
            return realtime_ws::prepare(self);
        }
        let fields = allowed(self.model);
        let map = self
            .parameters
            .as_object()
            .filter(|o| o.len() <= 32)
            .ok_or_else(|| invalid("Enter up to 32 parameter values."))?;
        for (key, value) in map {
            let valid = if pixai_tsubaki_flash(self.model) == Some(false)
                && matches!(key.as_str(), "negativePrompt" | "negativePrompts")
            {
                value
                    .as_str()
                    .is_some_and(|s| !s.contains('\0') && s.chars().count() <= 4096)
            } else {
                valid_field(key, value)
            };
            if !fields.split_ascii_whitespace().any(|name| name == key) || !valid {
                return Err(invalid(
                    "This route cannot accept one or more supplied parameters. Check the model controls.",
                ));
            }
            if let Some(spec) = self.model.limits["parameters"].get(key)
                && (spec["min"]
                    .as_f64()
                    .zip(value.as_f64())
                    .is_some_and(|(a, b)| b < a)
                    || spec["max"]
                        .as_f64()
                        .zip(value.as_f64())
                        .is_some_and(|(a, b)| b > a)
                    || spec["values"]
                        .as_array()
                        .is_some_and(|list| !list.contains(value)))
            {
                return Err(invalid("A parameter is outside the published model range."));
            }
        }
        if engine == "gflow" {
            let prompt = self.prompt()?;
            let mut body = json!({
                "model": self.model.id,
                "mode": self.request.mode,
                "prompt": prompt,
                "aspect_ratio": self.parameters.get("aspect_ratio"),
            });
            if let Some(d) = self.parameters.get("duration") {
                body["duration"] = d.clone();
            }
            if let Some(res) = self.parameters.get("resolution") {
                body["resolution"] = res.clone();
            }
            // Validate gflow alias, aspect ratio, and reference roles offline before spawning any child process.
            let _ = crate::services::gflow::validate_request_args(
                &self.model.id,
                &self.request.mode,
                prompt,
                self.parameters["aspect_ratio"].as_str(),
                self.parameters["duration"].as_u64(),
                self.parameters["resolution"].as_str(),
            )?;
            if self.refs.iter().any(|r| r.kind != Kind::Image) {
                return Err(invalid("Google Flow accepts image references only."));
            }
            let ordered_refs: Vec<String> = if self.request.mode == "image-to-video" {
                let mut first = Vec::new();
                let mut last = Vec::new();
                for r in self.refs {
                    match r.role.as_str() {
                        "last_frame" | "end_frame" => last.push(r.url.clone()),
                        "first_frame" | "image" | "base" => first.push(r.url.clone()),
                        _ => {
                            return Err(invalid(
                                "Google Flow image-to-video accepts first_frame/image and optional last_frame roles only.",
                            ));
                        }
                    }
                }
                if first.is_empty() && !last.is_empty() {
                    return Err(invalid(
                        "Google Flow image-to-video requires an initial frame before last_frame.",
                    ));
                }
                if first.len() > 1 || last.len() > 1 || first.len() + last.len() > 2 {
                    return Err(invalid(
                        "Google Flow image-to-video accepts at most 2 frames (initial and optional end frame).",
                    ));
                }
                first.extend(last);
                first
            } else {
                self.refs.iter().map(|r| r.url.clone()).collect()
            };
            if !ordered_refs.is_empty() {
                body["references"] = json!(ordered_refs);
            }
            return Ok(Operation::new("gflow-cli", body));
        }
        if self.request.mode.ends_with("-image") {
            image::prepare(self)
        } else {
            media::prepare(self)
        }
    }
}

fn unexpected() -> NumeraError {
    NumeraError::new(
        "invalid_response",
        "The provider returned an incomplete or mismatched result. Check the original request before taking any further action.",
    )
}
