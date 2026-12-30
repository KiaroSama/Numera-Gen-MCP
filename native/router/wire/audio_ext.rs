//! Extended audio/music generation helpers for Google Gemini TTS/Lyria, OpenAI Chat Audio,
//! Together TTS, ElevenLabs SFX/Music, and Qwen/DashScope Speech.
use super::{Input, Operation, field, image, invalid, replies, unexpected};
use crate::{
    error::Result,
    media::{Kind, fal::Artifact},
    router::catalog::Model,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

/// Extract sample rate from mime parameters like `audio/L16;codec=pcm;rate=24000`.
pub fn parse_sample_rate(mime: &str) -> u32 {
    mime.split(';')
        .filter_map(|part| part.trim().strip_prefix("rate="))
        .find_map(|r| r.trim().parse::<u32>().ok())
        .filter(|&r| (8_000..=192_000).contains(&r))
        .unwrap_or(24_000)
}

/// Wrap raw little-endian linear PCM bytes in a canonical 44-byte RIFF/WAVE header.
pub fn wrap_pcm_wav(pcm: &[u8], sample_rate: u32, channels: u16, bits_per_sample: u16) -> Vec<u8> {
    let byte_rate = sample_rate
        .saturating_mul(u32::from(channels))
        .saturating_mul(u32::from(bits_per_sample) / 8);
    let block_align = channels.saturating_mul(bits_per_sample / 8);
    let data_len = u32::try_from(pcm.len()).unwrap_or(u32::MAX);
    let riff_len = 36u32.saturating_add(data_len);
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

pub(super) fn is_extended_audio(engine: &str) -> bool {
    matches!(
        engine,
        "gemini-speech"
            | "gemini-music"
            | "openai-audio"
            | "together-speech"
            | "eleven-sfx"
            | "eleven-music"
            | "qwen-speech"
    )
}

pub(super) fn prepare_audio(input: &Input<'_>) -> Result<Operation> {
    let model = &input.model.id;
    let engine = input.model.engine.as_str();
    let prompt = input.prompt()?;
    let obj = input.parameters;
    match engine {
        "gemini-speech" => {
            let mut speech_cfg = if let Some(speakers) = obj.get("speakers") {
                let arr = speakers.as_array().ok_or_else(|| {
                    invalid("speakers must be an array of { speaker, voice } entries.")
                })?;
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
                        .ok_or_else(|| {
                            invalid("Each speaker requires a non-empty name (max 64 chars).")
                        })?;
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
                "contents": [{ "parts": [{ "text": prompt }] }],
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
        "gemini-music" => {
            if input.model.provider == "vertex" {
                let mut instance = json!({ "prompt": prompt });
                if let Some(neg) = obj.get("negative_prompt") {
                    instance["negative_prompt"] = neg.clone();
                }
                let mut params = json!({});
                if let Some(seed) = obj.get("seed") {
                    params["seed"] = seed.clone();
                }
                let body = json!({ "instances": [instance], "parameters": params });
                Ok(Operation::new(
                    format!("{}:predict", image::vertex(input)?),
                    body,
                ))
            } else {
                if obj.get("seed").is_some() || obj.get("negative_prompt").is_some() {
                    return Err(invalid(
                        "Direct Gemini API Lyria does not accept seed or negative_prompt. Use Vertex AI or remove those fields.",
                    ));
                }
                let mut parts = vec![json!({ "text": prompt })];
                if let Some(sig) = obj["thought_signature"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if model != "lyria-4" {
                        return Err(invalid(
                            "Multi-turn thought_signature editing is supported only on Lyria 4.",
                        ));
                    }
                    parts[0]["thoughtSignature"] = json!(sig);
                }
                if input.request.mode == "image-to-audio"
                    && matches!(model.as_str(), "lyria-3.5" | "lyria-3-clip-preview")
                {
                    for url in input.images()? {
                        let data = super::data(url)?;
                        let mime = url
                            .strip_prefix("data:")
                            .and_then(|s| s.split_once(';'))
                            .map(|(mime, _)| mime)
                            .filter(|s| matches!(*s, "image/png" | "image/jpeg" | "image/webp"))
                            .ok_or_else(|| invalid("Use a PNG, JPEG or WebP image for Lyria."))?;
                        parts.push(json!({"inlineData":{"mimeType":mime,"data":data}}));
                    }
                } else if !input.refs.is_empty() {
                    if model != "lyria-4" || input.refs.len() != 1 {
                        return Err(invalid(
                            "Only Lyria 4 accepts one instrumental audio reference on this route.",
                        ));
                    }
                    let r = &input.refs[0];
                    if r.kind != Kind::Audio || !matches!(r.role.as_str(), "audio" | "reference") {
                        return Err(invalid("Use one instrumental audio reference for Lyria 4."));
                    }
                    let (meta, b64) = r.url.split_once(";base64,").ok_or_else(|| {
                        invalid("Supply an inline WAV or MP3 instrumental audio reference.")
                    })?;
                    let mime = meta.strip_prefix("data:").unwrap_or("");
                    if !matches!(mime, "audio/wav" | "audio/mpeg") || b64.is_empty() {
                        return Err(invalid("Lyria 4 references must be WAV or MP3."));
                    }
                    parts.push(json!({ "inlineData": { "mimeType": mime, "data": b64 } }));
                }
                let mut body = json!({
                    "contents": [{ "parts": parts }]
                });
                match obj["output_format"].as_str() {
                    None | Some("mp3") => {}
                    Some("wav") if model != "lyria-3-clip-preview" => {
                        body["generationConfig"] =
                            json!({"responseFormat":{"audio":{"mimeType":"AUDIO_WAV"}}});
                    }
                    _ => {
                        return Err(invalid(
                            "The selected Lyria model does not support that output format.",
                        ));
                    }
                }
                Ok(Operation::new(
                    format!("models/{model}:generateContent"),
                    body,
                ))
            }
        }
        "openai-audio" => {
            let voice = obj["voice"].as_str().unwrap_or("alloy");
            let format = obj["response_format"]
                .as_str()
                .or_else(|| obj["format"].as_str())
                .unwrap_or("wav");
            if !matches!(format, "wav" | "mp3" | "flac") {
                return Err(invalid("Choose a supported WAV, MP3 or FLAC output."));
            }
            let mut body = json!({
                "model": model,
                "modalities": ["text", "audio"],
                "audio": { "voice": voice, "format": format },
                "messages": [{ "role": "user", "content": prompt }]
            });
            if let Some(sys) = obj.get("instructions") {
                body["messages"] = json!([
                    { "role": "system", "content": sys },
                    { "role": "user", "content": prompt }
                ]);
            }
            Ok(Operation::new("chat/completions", body))
        }
        "together-speech" => {
            let mut body = obj.clone();
            body["model"] = json!(model);
            body["input"] = json!(prompt);
            let low = model.to_ascii_lowercase();
            if body.get("voice").is_none() {
                if low.contains("kokoro") {
                    body["voice"] = json!("af_alloy");
                } else if low.contains("qwen") {
                    body["voice"] = json!("Cherry");
                } else {
                    return Err(invalid(
                        "Select a compatible voice ID for this Together speech model.",
                    ));
                }
            }
            if body.get("response_format").is_none() {
                body["response_format"] = json!("wav");
            }
            Ok(Operation::new("audio/speech", body))
        }
        "eleven-sfx" => {
            let mut body = json!({ "text": prompt });
            if let Some(dur) = obj.get("duration_seconds").or_else(|| obj.get("duration")) {
                body["duration_seconds"] = dur.clone();
            }
            Ok(Operation::new("sound-generation", body))
        }
        "eleven-music" => {
            let mut body = json!({ "prompt": prompt });
            if let Some(dur) = obj.get("duration_seconds").or_else(|| obj.get("duration")) {
                let ms = dur
                    .as_u64()
                    .map(|s| s.saturating_mul(1000))
                    .unwrap_or(30_000);
                body["music_length_ms"] = json!(ms);
            }
            Ok(Operation::new("music", body))
        }
        "qwen-speech" => {
            let low = model.to_ascii_lowercase();
            let is_synthesizer = low.contains("cosyvoice") || low.contains("qwen-audio-");
            let voice = match obj["voice"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(v) => v.to_owned(),
                None if is_synthesizer => {
                    return Err(invalid(
                        "Select a voice ID supported by this Qwen-Audio-TTS or CosyVoice model.",
                    ));
                }
                None => "Cherry".to_owned(),
            };
            if is_synthesizer {
                let fmt = obj["response_format"].as_str().unwrap_or("mp3");
                if !matches!(fmt, "mp3" | "wav" | "opus") {
                    return Err(invalid(
                        "Select mp3, wav, or opus for Alibaba SpeechSynthesizer (raw headerless PCM requires explicit framing).",
                    ));
                }
                let sr = obj["sample_rate"].as_u64().unwrap_or(if fmt == "opus" {
                    24_000
                } else {
                    22_050
                });
                let sr_ok = match fmt {
                    "opus" => matches!(sr, 8000 | 12000 | 16000 | 24000 | 48000),
                    _ => matches!(sr, 8000 | 12000 | 16000 | 22050 | 24000 | 44100 | 48000),
                };
                if !sr_ok {
                    return Err(invalid(
                        "Selected sample_rate is not supported for this Alibaba audio format.",
                    ));
                }
                let mut input_obj = json!({
                    "text": prompt,
                    "voice": voice,
                    "format": fmt,
                    "sample_rate": sr,
                });
                if let Some(br) = obj.get("bit_rate") {
                    if fmt != "opus" {
                        return Err(invalid(
                            "Alibaba HTTP synthesis bit_rate applies only to Opus.",
                        ));
                    }
                    let rate = br.as_u64().unwrap_or(0);
                    if !(6..=510).contains(&rate) {
                        return Err(invalid(
                            "Alibaba Opus bit_rate must be between 6 and 510 kbps.",
                        ));
                    }
                    input_obj["bit_rate"] = json!(rate);
                }
                if let Some(speed) = obj.get("speed") {
                    let rate = speed.as_f64().unwrap_or(-1.0);
                    if !rate.is_finite() || !(0.5..=2.0).contains(&rate) {
                        return Err(invalid(
                            "Alibaba SpeechSynthesizer speed must be between 0.5 and 2.0.",
                        ));
                    }
                    input_obj["rate"] = speed.clone();
                }
                Ok(Operation::new(
                    "services/audio/tts/SpeechSynthesizer",
                    json!({ "model": model, "input": input_obj }),
                ))
            } else {
                let mut payload = json!({
                    "text": prompt,
                    "voice": voice,
                    "language_type": "Auto"
                });
                if let Some(speed) = obj.get("speed") {
                    payload["rate"] = speed.clone();
                }
                if let Some(fmt) = obj["response_format"].as_str() {
                    payload["format"] = json!(fmt);
                }
                Ok(Operation::new(
                    "services/aigc/multimodal-generation/generation",
                    json!({
                        "model": model,
                        "input": payload
                    }),
                ))
            }
        }
        _ => {
            let _ = field;
            Err(invalid("No extended audio contract for this model."))
        }
    }
}

pub(super) fn parse_audio(row: &Model, obj: &Value) -> Result<Vec<Artifact>> {
    match row.engine.as_str() {
        "gemini-speech" | "gemini-music" => {
            let mut out = Vec::new();
            if let Some(preds) = obj["predictions"].as_array() {
                for p in preds {
                    if let Some(raw) = p["bytesBase64Encoded"].as_str() {
                        let decoded = STANDARD.decode(raw).map_err(|_| unexpected())?;
                        let mime = p["mimeType"].as_str().unwrap_or("audio/wav");
                        let final_bytes = if mime.contains("pcm") || mime.contains("L16") {
                            wrap_pcm_wav(&decoded, parse_sample_rate(mime), 1, 16)
                        } else {
                            decoded
                        };
                        out.push(replies::bytes(Kind::Audio, &final_bytes)?);
                    }
                }
            }
            if out.is_empty() {
                for candidate in replies::values(&obj["candidates"])? {
                    for part in replies::values(&candidate["content"]["parts"])? {
                        if part["thought"] == true {
                            continue;
                        }
                        if let Some(inline) =
                            part.get("inlineData").or_else(|| part.get("inline_data"))
                        {
                            let raw = inline["data"].as_str().ok_or_else(unexpected)?;
                            let mime = inline
                                .get("mimeType")
                                .or_else(|| inline.get("mime_type"))
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let decoded = STANDARD.decode(raw).map_err(|_| unexpected())?;
                            let lower_mime = mime.to_ascii_lowercase();
                            let looks_encoded = decoded.starts_with(b"RIFF")
                                || decoded.starts_with(b"fLaC")
                                || decoded.starts_with(b"ID3")
                                || matches!(decoded.as_slice(), [0xff, b, ..] if b & 0xe0 == 0xe0);
                            let is_explicit_pcm = lower_mime.starts_with("audio/pcm")
                                || lower_mime.starts_with("audio/l16");
                            let final_bytes =
                                if !looks_encoded && is_explicit_pcm && !decoded.is_empty() {
                                    wrap_pcm_wav(&decoded, parse_sample_rate(mime), 1, 16)
                                } else if looks_encoded {
                                    decoded
                                } else {
                                    return Err(unexpected());
                                };
                            out.push(replies::bytes(Kind::Audio, &final_bytes)?);
                        }
                    }
                }
            }
            if out.is_empty() {
                return Err(unexpected());
            }
            Ok(out)
        }
        "openai-audio" => {
            let b64 = obj["choices"][0]["message"]["audio"]["data"]
                .as_str()
                .ok_or_else(unexpected)?;
            let decoded = STANDARD.decode(b64).map_err(|_| unexpected())?;
            Ok(vec![replies::bytes(Kind::Audio, &decoded)?])
        }
        "qwen-speech" => {
            let audio = &obj["output"]["audio"];
            if let Some(url) = audio["url"].as_str().filter(|s| !s.is_empty()) {
                return Ok(vec![replies::artifact(Kind::Audio, url)?]);
            }
            if let Some(b64) = audio["data"].as_str().filter(|s| !s.is_empty()) {
                let decoded = STANDARD.decode(b64).map_err(|_| unexpected())?;
                return Ok(vec![replies::bytes(Kind::Audio, &decoded)?]);
            }
            Err(unexpected())
        }
        _ => Err(unexpected()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_wav_header_and_sample_rate_parser() {
        assert_eq!(parse_sample_rate("audio/L16;codec=pcm;rate=24000"), 24_000);
        assert_eq!(parse_sample_rate("audio/pcm;rate=16000"), 16_000);
        assert_eq!(parse_sample_rate("audio/pcm"), 24_000);
        assert_eq!(parse_sample_rate("audio/pcm;rate=100"), 24_000);
        assert_eq!(parse_sample_rate("audio/pcm;rate=500000"), 24_000);
        assert_eq!(parse_sample_rate("audio/pcm;rate=bad"), 24_000);
        assert!(!is_extended_audio("other"));
        let pcm = vec![0u8, 1, 2, 3];
        let wav = wrap_pcm_wav(&pcm, 24_000, 1, 16);
        assert_eq!(wav.len(), 48);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(&wav[44..48], &pcm[..]);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 24_000);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 4);
    }

    #[test]
    fn parse_audio_wraps_gemini_pcm_and_decodes_openai_wav() {
        let g = Model {
            provider: "google".into(),
            id: "gemini-3.8-flash-tts".into(),
            name: "Gemini 3.8 Flash TTS".into(),
            modes: vec!["text-to-audio".into()],
            engine: "gemini-speech".into(),
            limits: json!({}),
            note: None,
        };
        let body = json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "inlineData": {
                            "mimeType": "audio/L16;codec=pcm;rate=24000",
                            "data": STANDARD.encode([10u8, 20, 30, 40])
                        }
                    }]
                }
            }]
        });
        let arts = parse_audio(&g, &body).unwrap();
        assert_eq!(arts.len(), 1);
        assert!(arts[0].url.starts_with("data:audio/wav;base64,"));

        let o = Model {
            provider: "openai".into(),
            id: "gpt-audio-1.5".into(),
            name: "GPT Audio 1.5".into(),
            modes: vec!["text-to-audio".into()],
            engine: "openai-audio".into(),
            limits: json!({}),
            note: None,
        };
        let wav = wrap_pcm_wav(&[1, 2, 3, 4], 24_000, 1, 16);
        let obody = json!({
            "choices": [{ "message": { "audio": { "data": STANDARD.encode(&wav) } } }]
        });
        let oarts = parse_audio(&o, &obody).unwrap();
        assert_eq!(oarts.len(), 1);
        assert!(oarts[0].url.starts_with("data:audio/wav;base64,"));

        // Vertex Lyria predictions (both PCM wrapped to WAV and raw WAV) + thought skipping + empty error
        let v = Model {
            provider: "vertex".into(),
            id: "lyria-002".into(),
            name: "Lyria 002".into(),
            modes: vec!["text-to-audio".into()],
            engine: "gemini-music".into(),
            limits: json!({}),
            note: None,
        };
        let vbody = json!({
            "predictions": [
                { "mimeType": "audio/pcm;rate=24000", "bytesBase64Encoded": STANDARD.encode([1u8, 2, 3, 4]) },
                { "mimeType": "audio/L16", "bytesBase64Encoded": STANDARD.encode([5u8, 6]) },
                { "mimeType": "audio/wav", "bytesBase64Encoded": STANDARD.encode(&wav) },
                { "ignored": true }
            ]
        });
        let varts = parse_audio(&v, &vbody).unwrap();
        assert_eq!(varts.len(), 3);
        assert!(varts[0].url.starts_with("data:audio/wav;base64,"));
        assert!(parse_audio(&v, &json!({"predictions":[{"bytesBase64Encoded":"!!!"}]})).is_err());

        for encoded in [
            b"fLaC\x00\x00\x00\x22".as_slice(),
            b"ID3\x03\x00\x00\x00\x00",
            [0xffu8, 0xfb, 0x90, 0x00].as_slice(),
        ] {
            let b = json!({"candidates":[{"content":{"parts":[{"inlineData":{"mimeType":"audio/mpeg","data":STANDARD.encode(encoded)}}]}}]});
            assert_eq!(parse_audio(&g, &b).unwrap().len(), 1);
        }
        assert!(
            parse_audio(
                &g,
                &json!({"candidates":[{"content":{"parts":[{"inlineData":{"data":"!!!"}}]}}]})
            )
            .is_err()
        );
        assert!(
            parse_audio(
                &g,
                &json!({"candidates":[{"content":{"parts":[{"inlineData":{}}]}}]})
            )
            .is_err()
        );
        assert!(
            parse_audio(
                &o,
                &json!({"choices":[{"message":{"audio":{"data":"!!!"}}}]})
            )
            .is_err()
        );

        let thought_body = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        { "thought": true, "text": "thinking" },
                        { "inline_data": { "mime_type": "audio/wav", "data": STANDARD.encode(&wav) } }
                    ]
                }
            }]
        });
        assert_eq!(parse_audio(&g, &thought_body).unwrap().len(), 1);
        assert!(
            parse_audio(
                &g,
                &json!({"candidates":[{"content":{"parts":[{"thought":true}]}}]})
            )
            .is_err()
        );
        assert!(
            parse_audio(
                &g,
                &json!({"candidates":[{"content":{"parts":[{"inlineData":{"mimeType":"text/plain","data":STANDARD.encode(b"not-audio-bytes")}}]}}]})
            )
            .is_err()
        );
        let qwen_m = Model {
            provider: "qwen".into(),
            id: "qwen3-tts-flash".into(),
            name: "Qwen3 TTS".into(),
            modes: vec!["text-to-audio".into()],
            engine: "qwen-speech".into(),
            limits: json!({}),
            note: None,
        };
        assert_eq!(
            parse_audio(
                &qwen_m,
                &json!({"output":{"audio":{"url":"https://dashscope-result.oss-cn-beijing.aliyuncs.com/out.wav"}}})
            )
            .unwrap()[0]
                .url,
            "https://dashscope-result.oss-cn-beijing.aliyuncs.com/out.wav"
        );
        assert!(parse_audio(&qwen_m, &json!({"output":{"audio":{}}})).is_err());
        assert!(parse_audio(&o, &json!({"choices":[]})).is_err());
        assert!(
            parse_audio(
                &Model {
                    engine: "other".into(),
                    ..o
                },
                &json!({})
            )
            .is_err()
        );
    }

    #[test]
    fn qwen_synthesizer_validates_voice_format_and_speed() {
        use crate::services::media_request::Request;
        let conn = crate::compat::value::Value::from_serde(&json!({})).unwrap();
        let m = Model {
            provider: "qwen".into(),
            id: "cosyvoice-v3.5-flash".into(),
            name: "CosyVoice 3.5".into(),
            modes: vec!["text-to-audio".into()],
            engine: "qwen-speech".into(),
            limits: json!({}),
            note: None,
        };
        let req = Request {
            request_id: None,
            connection: None,
            model: Some(m.id.clone()),
            mode: "text-to-audio".into(),
            prompt: Some("Hello world".into()),
            parameters: json!({}),
            references: vec![],
            wait: true,
            output_subdirectory: None,
            filename_prefix: None,
        };
        let ok_params = json!({"voice":"custom-voice-id","response_format":"wav","sample_rate":24000,"speed":1.5});
        let op = prepare_audio(&Input {
            model: &m,
            request: &req,
            parameters: &ok_params,
            refs: &[],
            connection: &conn,
        })
        .unwrap();
        assert_eq!(op.path, "services/audio/tts/SpeechSynthesizer");
        assert_eq!(op.data()["input"]["format"], "wav");
        assert_eq!(op.data()["input"]["sample_rate"], 24000);
        assert_eq!(op.data()["input"]["rate"], 1.5);
        assert!(op.data()["input"].get("bit_rate").is_none());

        let opus_ok = prepare_audio(&Input {
            model: &m,
            request: &req,
            parameters: &json!({"voice":"custom-voice-id","response_format":"opus","sample_rate":24000,"bit_rate":32}),
            refs: &[],
            connection: &conn,
        })
        .unwrap();
        assert_eq!(opus_ok.data()["input"]["format"], "opus");
        assert_eq!(opus_ok.data()["input"]["bit_rate"], 32);

        for bad in [
            json!({"voice":"custom-voice-id","response_format":"opus","sample_rate":22050}),
            json!({"voice":"custom-voice-id","response_format":"opus","sample_rate":24000,"bit_rate":999}),
            json!({"voice":"custom-voice-id","response_format":"pcm"}),
            json!({"voice":"custom-voice-id","response_format":"wav","bit_rate":64}),
            json!({"voice":"custom-voice-id","response_format":"mp3","sample_rate":12345}),
            json!({"voice":"longxiaochun","speed":0.4}),
            json!({"voice":"longxiaochun","speed":2.1}),
            json!({}),
        ] {
            assert!(
                prepare_audio(&Input {
                    model: &m,
                    request: &req,
                    parameters: &bad,
                    refs: &[],
                    connection: &conn,
                })
                .is_err(),
                "expected error for {bad}"
            );
        }
    }

    #[test]
    fn gemini_music_inline_refs_and_output_format_validation() {
        use crate::services::media_request::Request;
        let conn = crate::compat::value::Value::from_serde(&json!({})).unwrap();
        let m = Model {
            provider: "google".into(),
            id: "lyria-4".into(),
            name: "Lyria 4".into(),
            modes: vec!["text-to-audio".into(), "audio-to-audio".into()],
            engine: "gemini-music".into(),
            limits: json!({}),
            note: None,
        };
        let req = Request {
            request_id: None,
            connection: None,
            model: Some(m.id.clone()),
            mode: "audio-to-audio".into(),
            prompt: Some("Ambient piano".into()),
            parameters: json!({}),
            references: vec![],
            wait: true,
            output_subdirectory: None,
            filename_prefix: None,
        };
        let iref = crate::media::fal::Reference {
            kind: Kind::Audio,
            role: "reference".into(),
            url: "data:audio/wav;base64,AA==".into(),
        };
        let op_wav = prepare_audio(&Input {
            model: &m,
            request: &req,
            parameters: &json!({"output_format":"wav"}),
            refs: std::slice::from_ref(&iref),
            connection: &conn,
        })
        .unwrap();
        assert_eq!(
            op_wav.data()["generationConfig"]["responseFormat"]["audio"]["mimeType"],
            "AUDIO_WAV"
        );
        assert_eq!(
            op_wav.data()["contents"][0]["parts"][1]["inlineData"]["mimeType"],
            "audio/wav"
        );

        let op_mp3 = prepare_audio(&Input {
            model: &m,
            request: &req,
            parameters: &json!({"output_format":"mp3"}),
            refs: &[],
            connection: &conn,
        })
        .unwrap();
        assert!(op_mp3.data().get("generationConfig").is_none());

        for bad in [
            json!({"seed": 1}),
            json!({"negative_prompt": "drums"}),
            json!({"output_format": "flac"}),
        ] {
            assert!(
                prepare_audio(&Input {
                    model: &m,
                    request: &req,
                    parameters: &bad,
                    refs: &[],
                    connection: &conn,
                })
                .is_err(),
                "expected error for {bad}"
            );
        }
    }
}

#[cfg(test)]
#[path = "audio_ext_tests.rs"]
mod extra_tests;
