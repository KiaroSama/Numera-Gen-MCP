//! Realtime WebSocket audio contracts (OpenAI Realtime, Google Gemini Live, Qwen Realtime).
use super::{Input, Operation, Outcome, replies, unexpected};
use crate::{
    config::PinnedConnection,
    error::{NumeraError, Result},
    media::Kind,
    router::catalog::{Model, invalid},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest, http::HeaderValue},
};
use tokio_util::sync::CancellationToken;

pub const ENGINES: &[&str] = &["openai-realtime", "gemini-live", "qwen-realtime"];

pub fn handles(engine: &str) -> bool {
    ENGINES.contains(&engine)
}

pub fn supports_mode(engine: &str, mode: &str) -> bool {
    handles(engine) && matches!(mode, "text-to-audio" | "audio-to-audio")
}

pub fn allowed_fields(engine: &str) -> &'static str {
    match engine {
        "openai-realtime" | "qwen-realtime" => "voice instructions",
        "gemini-live" => "voice language_code",
        _ => "",
    }
}

pub fn prepare(input: &Input<'_>) -> Result<Operation> {
    if input.model.engine == "openai-realtime"
        && ["output_format", "response_format", "format"]
            .iter()
            .any(|key| input.parameters.get(*key).is_some_and(|value| value != "wav"))
    {
        return Err(invalid("OpenAI Realtime currently returns WAV only."));
    }
    let prompt = input
        .request
        .prompt
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid("A prompt is required for realtime audio."))?;
    let mut body = json!({
        "model": input.model.id,
        "mode": input.request.mode,
        "prompt": prompt,
    });
    if let Some(v) = input.parameters.get("voice") {
        body["voice"] = v.clone();
    }
    if let Some(ins) = input.parameters.get("instructions") {
        body["instructions"] = ins.clone();
    }
    if let Some(lang) = input.parameters.get("language_code") {
        body["language_code"] = lang.clone();
    }
    if input.request.mode == "audio-to-audio" {
        let r = input.one(Kind::Audio, &["audio", "base"])?;
        body["audio"] = json!(r.url);
    } else if !input.refs.is_empty() {
        return Err(invalid(
            "Realtime text-to-audio accepts no reference files.",
        ));
    }
    Ok(Operation::new(
        format!("realtime-ws:{}", input.model.engine),
        body,
    ))
}

fn ws_url(engine: &str, base: &str, model_id: &str) -> Result<String> {
    let parsed = url::Url::parse(base).map_err(|_| invalid("Invalid base URL for WebSocket."))?;
    let is_loopback = matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "::1"));
    let scheme = match (parsed.scheme(), is_loopback) {
        ("https" | "wss", _) => "wss",
        ("http" | "ws", true) => "ws",
        _ => {
            return Err(invalid(
                "Realtime WebSocket requires HTTPS/WSS (or loopback WS for local tests).",
            ));
        }
    };
    let host = parsed
        .host_str()
        .ok_or_else(|| invalid("Missing host in WebSocket URL."))?;
    let authority = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };
    let url = match engine {
        "openai-realtime" => {
            let prefix = parsed.path().trim_end_matches('/');
            format!("{scheme}://{authority}{prefix}/realtime?model={model_id}")
        }
        "qwen-realtime" => format!("{scheme}://{authority}/api-ws/v1/realtime?model={model_id}"),
        "gemini-live" => {
            format!(
                "{scheme}://{authority}/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
            )
        }
        _ => return Err(invalid("Unsupported realtime WebSocket engine.")),
    };
    Ok(url)
}

fn build_wav_pcm16(pcm: &[u8], sample_rate: u32, channels: u16) -> Vec<u8> {
    let byte_rate = sample_rate * u32::from(channels) * 2;
    let block_align = channels * 2;
    let data_len = pcm.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

fn strip_data_uri(uri: &str) -> (&str, &str) {
    if let Some((head, tail)) = uri.split_once(";base64,") {
        let mime = head.strip_prefix("data:").unwrap_or("audio/wav");
        (mime, tail)
    } else {
        ("audio/pcm", uri)
    }
}

fn build_qwen_frames(op_data: &Value) -> Vec<Value> {
    let mut session = json!({
        "modalities": ["audio", "text"],
        "output_audio_format": "pcm16",
    });
    if let Some(v) = op_data["voice"].as_str() {
        session["voice"] = json!(v);
    }
    if let Some(ins) = op_data["instructions"].as_str() {
        session["instructions"] = json!(ins);
    }
    let mut frames = vec![json!({"type": "session.update", "session": session})];
    let mut content = vec![json!({"type": "input_text", "text": op_data["prompt"]})];
    if let Some(audio) = op_data["audio"].as_str() {
        let (_, b64) = strip_data_uri(audio);
        content.push(json!({"type": "input_audio", "audio": b64}));
    }
    frames.push(json!({
        "type": "conversation.item.create",
        "item": {"type": "message", "role": "user", "content": content}
    }));
    frames.push(json!({"type": "response.create"}));
    frames
}

// OpenAI GA input_audio expects raw PCM, not a base64 WAV container.
fn openai_input_pcm(uri: &str) -> Result<String> {
    let (mime, encoded) = strip_data_uri(uri);
    let bytes = STANDARD.decode(encoded).map_err(|_| {
        invalid("OpenAI Realtime requires a local 24 kHz mono PCM16 WAV audio reference.")
    })?;
    if mime != "audio/wav" {
        return Err(invalid(
            "OpenAI Realtime requires a local 24 kHz mono PCM16 WAV audio reference.",
        ));
    }
    let info = crate::media::inspect(Kind::Audio, &bytes, bytes.len(), 0)?;
    let meta = info.metadata;
    if info.format != "wav"
        || meta["sample_rate"] != 24000
        || meta["channels"] != 1
        || meta["bits_per_sample"] != 16
        || meta["encoding"] != "pcm"
    {
        return Err(invalid(
            "OpenAI Realtime requires 24 kHz mono PCM16 WAV, without resampling.",
        ));
    }
    // The shared WAV inspector already verified all chunk boundaries and padding.
    let mut offset = 12usize;
    while offset < bytes.len() {
        let size = u32::from_le_bytes(
            bytes[offset + 4..offset + 8].try_into().map_err(|_| unexpected())?,
        ) as usize;
        let start = offset + 8;
        let stop = start + size;
        if &bytes[offset..offset + 4] == b"data" {
            return Ok(STANDARD.encode(&bytes[start..stop]));
        }
        offset = stop + size % 2;
    }
    Err(unexpected())
}

fn build_openai_ga_frame(model: &Model, op_data: &Value) -> Result<Value> {
    let mut output = json!({"format":{"type":"audio/pcm","rate":24000}});
    if let Some(voice) = op_data["voice"].as_str() {
        output["voice"] = json!(voice);
    }
    let mut content = vec![json!({"type":"input_text","text":op_data["prompt"]})];
    if let Some(audio) = op_data["audio"].as_str() {
        content.push(json!({"type":"input_audio","audio":openai_input_pcm(audio)?}));
    }
    let mut response = json!({
        "output_modalities": ["audio"],
        "audio": {"output": output},
        "input": [{"type":"message","role":"user","content":content}]
    });
    if let Some(instructions) = op_data["instructions"].as_str() {
        response["instructions"] = json!(instructions);
    } else if model.id == "gpt-realtime-2.1-mini" && op_data.get("audio").is_none() {
        response["instructions"] = json!("Read the supplied text aloud exactly as written.");
    }
    Ok(json!({"type":"response.create","response":response}))
}

fn build_gemini_frames(model: &Model, op_data: &Value) -> (Value, Value) {
    let mut gen_cfg = json!({"responseModalities": ["AUDIO"]});
    if let Some(v) = op_data["voice"].as_str() {
        gen_cfg["speechConfig"] = json!({
            "voiceConfig": {"prebuiltVoiceConfig": {"voiceName": v}}
        });
    }
    let setup = json!({
        "setup": {
            "model": format!("models/{}", model.id),
            "generationConfig": gen_cfg,
        }
    });
    let mut parts = vec![json!({"text": op_data["prompt"]})];
    if let Some(audio) = op_data["audio"].as_str() {
        let (mime, b64) = strip_data_uri(audio);
        parts.push(json!({"inlineData": {"mimeType": mime, "data": b64}}));
    }
    let turn = json!({
        "clientContent": {
            "turns": [{"role": "user", "parts": parts}],
            "turnComplete": true
        }
    });
    (setup, turn)
}

pub async fn submit(
    model: &Model,
    pinned: &PinnedConnection,
    operation: &Operation,
    max: usize,
    cancel: &CancellationToken,
) -> Result<Outcome> {
    let base = pinned.value()["baseUrl"].as_str().ok_or_else(unexpected)?;
    let url = ws_url(&model.engine, base, &model.id)?;
    let mut req = url
        .into_client_request()
        .map_err(|_| invalid("Could not construct WebSocket request."))?;
    for (k, v) in pinned.headers() {
        if let (Ok(name), Ok(val)) = (
            tokio_tungstenite::tungstenite::http::HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&v),
        ) {
            req.headers_mut().insert(name, val);
        }
    }
    let is_openai = model.engine == "openai-realtime";
    let openai_frame = if is_openai {
        req.headers_mut().remove("OpenAI-Beta");
        Some(build_openai_ga_frame(model, &operation.data)?)
    } else {
        None
    };

    let (mut ws, _) = tokio::select! {
        _ = cancel.cancelled() => return Err(NumeraError::new("cancelled", "Cancelled.")),
        conn = connect_async(req) => conn.map_err(|_| {
            NumeraError::new("provider_unavailable", "Could not connect to realtime WebSocket endpoint.")
        })?,
    };

    let mut pcm: Vec<u8> = Vec::new();
    let is_gemini = model.engine == "gemini-live";
    let mut turn_sent = false;
    let gemini_turn = if is_gemini {
        let (setup, turn) = build_gemini_frames(model, &operation.data);
        ws.send(Message::Text(setup.to_string().into()))
            .await
            .map_err(|_| NumeraError::new("provider_unavailable", "Failed to send setup frame."))?;
        Some(turn)
    } else if let Some(frame) = openai_frame {
        ws.send(Message::Text(frame.to_string().into()))
            .await
            .map_err(|_| {
                NumeraError::new("provider_unavailable", "Failed to send realtime frame.")
            })?;
        None
    } else {
        for frame in build_qwen_frames(&operation.data) {
            ws.send(Message::Text(frame.to_string().into()))
                .await
                .map_err(|_| {
                    NumeraError::new("provider_unavailable", "Failed to send realtime frame.")
                })?;
        }
        None
    };

    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(120);
    let mut openai_completed = false;
    loop {
        let msg = tokio::select! {
            _ = cancel.cancelled() => return Err(NumeraError::new("cancelled", "Cancelled.")),
            _ = tokio::time::sleep_until(deadline) => {
                return Err(NumeraError::new("timeout", "Realtime WebSocket timed out."));
            }
            next = ws.next() => match next {
                Some(Ok(m)) => m,
                Some(Err(_)) => return Err(unexpected()),
                None => break,
            }
        };
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Binary(b) => match String::from_utf8(b.to_vec()) {
                Ok(s) => s,
                Err(_) => continue,
            },
            Message::Close(_) => break,
            _ => continue,
        };
        let val: Value = serde_json::from_str(&text).map_err(|_| unexpected())?;
        if val.get("error").is_some_and(|e| !e.is_null()) {
            let msg = val["error"]["message"]
                .as_str()
                .or_else(|| val["error"].as_str())
                .unwrap_or("Realtime session reported an error.");
            return Err(NumeraError::new(
                "provider_rejection",
                &msg.chars().take(240).collect::<String>(),
            ));
        }
        if is_gemini {
            if !turn_sent && val.get("setupComplete").is_some() {
                if let Some(turn) = &gemini_turn {
                    ws.send(Message::Text(turn.to_string().into()))
                        .await
                        .map_err(|_| unexpected())?;
                }
                turn_sent = true;
                continue;
            }
            if let Some(parts) = val["serverContent"]["modelTurn"]["parts"].as_array() {
                for p in parts {
                    if let Some(b64) = p["inlineData"]["data"].as_str() {
                        let chunk = STANDARD.decode(b64).map_err(|_| unexpected())?;
                        if pcm.len().saturating_add(chunk.len()).saturating_add(44) > max {
                            return Err(NumeraError::new(
                                "payload_too_large",
                                "Realtime audio exceeded the byte limit.",
                            ));
                        }
                        pcm.extend_from_slice(&chunk);
                    }
                }
            }
            if val["serverContent"]["turnComplete"] == true {
                break;
            }
        } else {
            match val["type"].as_str() {
                Some("response.audio.delta" | "response.output_audio.delta") => {
                    if let Some(b64) = val["delta"].as_str() {
                        let chunk = STANDARD.decode(b64).map_err(|_| unexpected())?;
                        if pcm.len().saturating_add(chunk.len()).saturating_add(44) > max {
                            return Err(NumeraError::new(
                                "payload_too_large",
                                "Realtime audio exceeded the byte limit.",
                            ));
                        }
                        pcm.extend_from_slice(&chunk);
                    }
                }
                Some("response.done") => {
                    if is_openai {
                        if val["response"]["status"] != "completed" {
                            return Err(NumeraError::new(
                                "provider_rejection",
                                "OpenAI Realtime did not complete the audio response.",
                            ));
                        }
                        openai_completed = true;
                    }
                    break;
                }
                Some("error") => {
                    return Err(NumeraError::new(
                        "provider_rejection",
                        "Realtime session returned an error event.",
                    ));
                }
                _ => {}
            }
        }
    }
    let _ = ws.close(None).await;
    if is_openai && (!openai_completed || pcm.is_empty() || !pcm.len().is_multiple_of(2)) {
        return Err(NumeraError::new(
            "invalid_response",
            "OpenAI Realtime did not return complete PCM audio.",
        ));
    }
    if pcm.is_empty() {
        return Err(unexpected());
    }
    let wav = build_wav_pcm16(&pcm, 24_000, 1);
    Ok(Outcome::Complete(vec![replies::bytes(Kind::Audio, &wav)?]))
}

#[cfg(test)]
#[path = "realtime_ws_tests.rs"]
mod tests;
