//! Gemini 3.8 reads each text part verbatim. Speaker labels belong in metadata.
use super::{Input, Operation, image, invalid};
use crate::error::Result;
use serde_json::{Value, json};

fn content(model: &str, prompt: &str, params: &Value) -> Result<Value> {
    if !model.starts_with("gemini-3.8-") {
        return Ok(json!({"parts":[{"text":prompt}]}));
    }
    let mut parts = Vec::new();
    let mut seen = [false; 2];
    if let Some(speakers) = params["speakers"].as_array() {
        for line in prompt.lines().filter(|line| !line.trim().is_empty()) {
            let (name, text) = line
                .split_once(':')
                .filter(|(_, text)| !text.trim().is_empty())
                .ok_or_else(|| invalid("Use one Name: dialogue line per speaker turn."))?;
            let index = speakers
                .iter()
                .position(|s| s["speaker"].as_str().map(str::trim) == Some(name.trim()))
                .ok_or_else(|| invalid("Each line must start with a configured speaker name."))?;
            seen[index] = true;
            parts.push(json!({"text":text.trim(),"speech_metadata":{"speaker":name.trim()}}));
        }
        if seen.contains(&false) {
            return Err(invalid(
                "Include a dialogue line for both configured speakers.",
            ));
        }
    } else {
        parts.push(json!({"text":prompt}));
    }
    if let Some(style) = params.get("speech_style") {
        for part in &mut parts {
            part["speech_metadata"]["style"] = style.clone();
        }
    }
    Ok(json!({"role":"user","parts":parts}))
}

pub(super) fn prepare(input: &Input<'_>, prompt: &str) -> Result<Operation> {
    let model = &input.model.id;
    let obj = input.parameters;
    let mut speech_cfg = if let Some(speakers) = obj.get("speakers") {
        let arr = speakers
            .as_array()
            .ok_or_else(|| invalid("speakers must be an array of { speaker, voice } entries."))?;
        if arr.len() != 2 || obj.get("voice").is_some() {
            return Err(invalid(
                "Multi-speaker Gemini TTS requires exactly two speakers and no single voice.",
            ));
        }
        let mut configs = Vec::with_capacity(arr.len());
        let mut seen = std::collections::BTreeSet::new();
        for entry in arr {
            if !entry.as_object().is_some_and(|o| o.len() == 2) {
                return Err(invalid("Each entry must contain only speaker and voice."));
            }
            let name = entry["speaker"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 64)
                .ok_or_else(|| invalid("Each speaker requires a non-empty name (max 64 chars)."))?;
            let voice = entry["voice"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 64)
                .ok_or_else(|| invalid("Each speaker requires a valid voice ID."))?;
            if !seen.insert(name.to_ascii_lowercase()) {
                return Err(invalid("Duplicate speaker names are not allowed."));
            }
            configs.push(json!({
                "speaker": name,
                "voiceConfig": {
                    "prebuiltVoiceConfig": {
                        "voiceName": voice
                    }
                }
            }));
        }
        json!({
            "multiSpeakerVoiceConfig": {
                "speakerVoiceConfigs": configs
            }
        })
    } else {
        let voice = obj["voice"].as_str().unwrap_or("Kore");
        json!({
            "voiceConfig": {
                "prebuiltVoiceConfig": {
                    "voiceName": voice
                }
            }
        })
    };
    if let Some(lang) = obj.get("language_code") {
        speech_cfg["languageCode"] = lang.clone();
    }
    let body = json!({
        "contents": [content(model,prompt,obj)?],
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": speech_cfg
        }
    });
    let path = if input.model.provider == "vertex" {
        format!("{}:generateContent", image::vertex(input)?)
    } else {
        format!("models/{model}:generateContent")
    };
    Ok(Operation::new(path, body))
}
