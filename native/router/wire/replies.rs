//! Interpret only documented response fields. Never follow a callback supplied by a model.
use super::{Outcome, safe_id, unexpected};
use crate::{
    error::{NumeraError, Result},
    http::api::ApiResponse,
    media::{Kind, fal::Artifact},
    router::catalog::Model,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::io::{Cursor, Read};

pub(super) fn output(row: &Model) -> Result<Kind> {
    match row.outputs().as_slice() {
        ["image"] => Ok(Kind::Image),
        ["video"] => Ok(Kind::Video),
        ["audio"] => Ok(Kind::Audio),
        ["3d"] => Ok(Kind::Model3d),
        _ => Err(unexpected()),
    }
}

fn mime(kind: Kind, bytes: &[u8]) -> Result<&'static str> {
    match kind {
        Kind::Image if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => Ok("image/png"),
        Kind::Image if bytes.starts_with(&[0xff, 0xd8, 0xff]) => Ok("image/jpeg"),
        Kind::Image if bytes.get(8..12) == Some(b"WEBP") => Ok("image/webp"),
        Kind::Image if bytes.starts_with(b"GIF8") => Ok("image/gif"),
        Kind::Video if bytes.get(4..8) == Some(b"ftyp") => Ok("video/mp4"),
        Kind::Audio if bytes.starts_with(b"RIFF") => Ok("audio/wav"),
        Kind::Audio if bytes.starts_with(b"fLaC") => Ok("audio/flac"),
        Kind::Audio if bytes.starts_with(b"ID3") || matches!(bytes,[0xff,b,..] if b&0xe0==0xe0) => {
            Ok("audio/mpeg")
        }
        Kind::Model3d if bytes.starts_with(b"glTF") => Ok("model/gltf-binary"),
        _ => Err(unexpected()),
    }
}

pub(super) fn artifact(kind: Kind, url: &str) -> Result<Artifact> {
    if !url.starts_with("data:") {
        let parsed = url::Url::parse(url).map_err(|_| unexpected())?;
        if url.len() > 16384
            || parsed.scheme() != "https"
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.fragment().is_some()
            || url.chars().any(char::is_control)
        {
            return Err(unexpected());
        }
    }
    Ok(Artifact {
        kind,
        role: kind.as_str().into(),
        url: url.into(),
        reported_mime: None,
        error: None,
    })
}

pub(super) fn bytes(kind: Kind, bytes: &[u8]) -> Result<Artifact> {
    let mime = mime(kind, bytes)?;
    Ok(Artifact {
        kind,
        role: kind.as_str().into(),
        url: format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
        reported_mime: None,
        error: None,
    })
}

pub(super) fn encoded(kind: Kind, s: &str) -> Result<Artifact> {
    if s.starts_with("data:") {
        return artifact(kind, s);
    }
    let decoded = STANDARD.decode(s).map_err(|_| unexpected())?;
    bytes(kind, &decoded)
}

fn archive(data: &[u8], max: usize) -> Result<Vec<Artifact>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| unexpected())?;
    if zip.is_empty() || zip.len() > 10 || zip.has_duplicate_names() {
        return Err(unexpected());
    }
    let mut remaining = max;
    let mut result = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|_| unexpected())?;
        if !file.is_file()
            || file.is_symlink()
            || file.enclosed_name().is_none()
            || file.size() == 0
            || file.size() > remaining as u64
        {
            return Err(unexpected());
        }
        let expected = file.size() as usize;
        let mut buffer = Vec::new();
        file.take(expected as u64 + 1)
            .read_to_end(&mut buffer)
            .map_err(|_| unexpected())?;
        if buffer.len() != expected {
            return Err(unexpected());
        }
        remaining -= buffer.len();
        result.push(bytes(Kind::Image, &buffer)?);
    }
    Ok(result)
}

pub(super) fn values(v: &Value) -> Result<&[Value]> {
    v.as_array()
        .filter(|a| !a.is_empty() && a.len() <= 32)
        .map(Vec::as_slice)
        .ok_or_else(unexpected)
}

pub(super) fn json_body(response: &ApiResponse) -> Result<Value> {
    // Some providers (e.g. relay.fast) emit leading keepalive newlines before JSON.
    let trimmed = response
        .bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map_or(&[][..], |i| &response.bytes[i..]);
    serde_json::from_slice(trimmed).map_err(|_| unexpected())
}

pub(super) fn single(kind: Kind, raw: &Value) -> Result<Outcome> {
    Ok(Outcome::Complete(vec![artifact(
        kind,
        raw.as_str().ok_or_else(unexpected)?,
    )?]))
}

fn image_response(row: &Model, obj: &Value) -> Result<Vec<Artifact>> {
    let image = Kind::Image;
    let mut artifacts = Vec::new();
    match row.engine.as_str() {
        "novel-image" | "novel-tool" => {
            if let Some(raw) = obj["image"].as_str() {
                artifacts.push(encoded(image, raw)?);
            } else {
                for entry in values(&obj["images"])? {
                    artifacts.push(encoded(
                        image,
                        entry["image"].as_str().ok_or_else(unexpected)?,
                    )?);
                }
            }
        }
        "vertex-imagen" | "vertex-imagen-edit" => {
            for pred in values(&obj["predictions"])? {
                let raw = pred["bytesBase64Encoded"].as_str().ok_or_else(unexpected)?;
                let mut item = encoded(image, raw)?;
                item.reported_mime = pred["mimeType"].as_str().map(str::to_owned);
                artifacts.push(item);
            }
        }
        "gemini-image" => {
            for candidate in values(&obj["candidates"])? {
                for part in values(&candidate["content"]["parts"])? {
                    if part["thought"] == true {
                        continue;
                    }
                    if let Some(inline) = part.get("inlineData").or_else(|| part.get("inline_data"))
                    {
                        let mut original =
                            encoded(image, inline["data"].as_str().ok_or_else(unexpected)?)?;
                        original.reported_mime = inline
                            .get("mimeType")
                            .or_else(|| inline.get("mime_type"))
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        artifacts.push(original);
                    }
                }
            }
        }
        "venice-image" | "venice-edit" | "venice-upscale" => {
            for raw in values(&obj["images"])? {
                artifacts.push(encoded(image, raw.as_str().ok_or_else(unexpected)?)?);
            }
        }
        _ => {
            for entry in values(&obj["data"])? {
                if entry["is_image_safe"] == false {
                    return Err(NumeraError::new(
                        "provider_rejection",
                        "The provider withheld an image.",
                    ));
                }
                artifacts.push(if let Some(raw) = entry["b64_json"].as_str() {
                    encoded(image, raw)?
                } else {
                    artifact(image, entry["url"].as_str().ok_or_else(unexpected)?)?
                });
            }
        }
    }
    if artifacts.is_empty() || artifacts.len() > 32 {
        return Err(unexpected());
    }
    Ok(artifacts)
}

fn validate_poll(base: &str, path: &str, url: &str) -> Result<()> {
    let expected = format!("{}/{path}", base.trim_end_matches('/'));
    if url != expected && url != expected.strip_prefix(base).unwrap_or("") {
        return Err(unexpected());
    }
    Ok(())
}

pub(super) fn job(row: &Model, base: &str, obj: &Value) -> Result<Value> {
    let engine = row.engine.as_str();
    let mut detail = json!({});
    let raw = match engine {
        "kling" | "kling-draft" => &obj["data"]["id"],
        "grok-video" | "grok-edit" | "higgsfield" => &obj["request_id"],
        "venice-video" | "venice-music" => &obj["queue_id"],
        "tripo" => &obj["data"]["task_id"],
        "uncensored-image" => &obj["job_id"],
        "veo" => {
            let name = obj["name"].as_str().ok_or_else(unexpected)?;
            if name.len() > 512 || !name.contains("/operations/") {
                return Err(unexpected());
            }
            detail["operation"] = json!(name);
            let id = name
                .rsplit('/')
                .next()
                .filter(|v| safe_id(v))
                .ok_or_else(unexpected)?;
            return Ok(json!({"kind":"generator","id":id,"engine":engine,"detail":detail}));
        }
        "firefly-image" | "firefly-video" => {
            let link = obj["statusUrl"]
                .as_str()
                .or_else(|| obj["links"]["result"]["href"].as_str())
                .ok_or_else(unexpected)?;
            let path = link
                .strip_prefix(base)
                .and_then(|l| l.strip_prefix('/'))
                .ok_or_else(unexpected)?;
            let id = path
                .rsplit('/')
                .next()
                .filter(|s| safe_id(s))
                .ok_or_else(unexpected)?;
            if !["v3/status/", "v4/status/", "v4/jobs/", "v4/images/jobs/"]
                .iter()
                .any(|prefix| path.strip_prefix(prefix) == Some(id))
                || obj["jobId"].as_str().is_some_and(|v| v != id)
            {
                return Err(unexpected());
            }
            return Ok(
                json!({"kind":"generator","id":id,"engine":engine,"detail":{"status":path}}),
            );
        }
        "minimax-video" | "vidu-video" => &obj["task_id"],
        "topaz-image" => &obj["process_id"],
        "qwen-image" | "qwen-video" => &obj["output"]["task_id"],
        "luma-image" | "luma-video" | "pika-video" => &obj["id"],
        _ => &obj["id"],
    };
    let id = raw.as_str().filter(|s| safe_id(s)).ok_or_else(unexpected)?;
    match engine {
        "venice-video" => {
            if let Some(download) = obj["download_url"].as_str() {
                let url = url::Url::parse(download).map_err(|_| unexpected())?;
                if url.scheme() != "https"
                    || url.host_str() != Some("private-share.venice.ai")
                    || url.port().is_some()
                    || !url.path().starts_with("/v1/share/read/")
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || download.len() > 16384
                {
                    return Err(unexpected());
                }
                detail["download"] = json!(download);
            }
        }
        "bfl-image" | "bfl-video" => {
            let link = obj["polling_url"].as_str().ok_or_else(unexpected)?;
            let url = url::Url::parse(link).map_err(|_| unexpected())?;
            let origin = url.origin().ascii_serialization();
            if url.scheme() != "https"
                || url.port().is_some()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.fragment().is_some()
                || !url.host_str().is_some_and(|s| {
                    s == "api.bfl.ai"
                        || s.strip_prefix("api.")
                            .and_then(|s| s.strip_suffix(".bfl.ai"))
                            .is_some_and(|prefix| {
                                !prefix.is_empty()
                                    && prefix.len() <= 28
                                    && prefix
                                        .bytes()
                                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                            })
                })
                || url.path() != "/v1/get_result"
                || url.query_pairs().count() != 1
                || !url.query_pairs().any(|(k, v)| k == "id" && v == id)
            {
                return Err(unexpected());
            }
            detail["origin"] = json!(origin);
        }
        "openrouter-video" => {
            if let Some(url) = obj["polling_url"].as_str() {
                validate_poll(base, &format!("videos/{id}"), url)?;
            }
        }
        "higgsfield" => {
            if let Some(url) = obj["status_url"].as_str() {
                validate_poll(base, &format!("requests/{id}/status"), url)?;
            }
        }
        "surplus-video" | "surplus-music" => {
            if let Some(url) = obj["poll_url"].as_str() {
                let kind = if engine == "surplus-video" {
                    "video"
                } else {
                    "music"
                };
                validate_poll(base, &format!("{kind}/generations/{id}"), url)?;
            }
        }
        _ => {}
    }
    Ok(json!({"kind":"generator","id":id,"engine":engine,"detail":detail}))
}

pub(super) fn parse(
    row: &Model,
    base: &str,
    response: ApiResponse,
    limit: usize,
) -> Result<Outcome> {
    let engine = row.engine.as_str();
    let kind = output(row)?;
    if engine == "openai-image"
        && response
            .mime
            .to_ascii_lowercase()
            .starts_with("text/event-stream")
    {
        let normalized = crate::adapters::normalize::response_with_limit(
            &crate::compat::value::json!({"adapter":"openai-images"}),
            response.bytes,
            &response.mime,
            limit,
        )?;
        let artifacts = normalized
            .images
            .into_iter()
            .map(|item| {
                if item.error.is_some() {
                    return Err(unexpected());
                }
                if let Some(data) = item.bytes {
                    return bytes(Kind::Image, &data);
                }
                if let Some(data) = item.base64 {
                    return encoded(Kind::Image, data.checked_str()?);
                }
                if let Some(url) = item.url {
                    return artifact(Kind::Image, url.checked_str()?);
                }
                Err(unexpected())
            })
            .collect::<Result<Vec<_>>>()?;
        return Ok(Outcome::Complete(artifacts));
    }
    if response.bytes.starts_with(b"PK\x03\x04") && matches!(engine, "novel-image" | "novel-tool") {
        return Ok(Outcome::Complete(archive(&response.bytes, limit)?));
    }
    if matches!(
        engine,
        "venice-image"
            | "venice-edit"
            | "venice-upscale"
            | "hf-image"
            | "deep-speech"
            | "grok-speech"
            | "openai-speech"
            | "relay-speech"
            | "venice-speech"
            | "surplus-speech"
            | "together-speech"
            | "qwen-speech"
            | "eleven-sfx"
            | "eleven-music"
            | "stable-audio"
            | "eleven"
            | "novel-tool"
    ) && mime(kind, &response.bytes).is_ok()
    {
        return Ok(Outcome::Complete(vec![bytes(kind, &response.bytes)?]));
    }
    let obj = json_body(&response)?;
    if obj["is_fallback"] == true {
        return Err(unexpected());
    }
    // relay.fast may return HTTP 200 with a JSON `error` payload after keepalive whitespace.
    if matches!(engine, "relay-image" | "relay-video" | "relay-speech")
        && let Some(err) = obj.get("error").filter(|v| !v.is_null())
    {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| err.as_str())
            .unwrap_or("The provider returned an error in a 200 response.");
        return Err(NumeraError::new(
            "provider_rejection",
            &msg.chars().take(240).collect::<String>(),
        ));
    }
    match engine {
        "openai-image" | "relay-image" | "deep-image" | "meta-image" | "grok-image"
        | "surplus-image" | "openrouter-image" | "ideogram" | "ideogram-v2"
        | "pollinations-image" | "novel-image" | "novel-tool" | "venice-image" | "venice-edit"
        | "venice-upscale" | "gemini-image" | "vertex-imagen" | "vertex-imagen-edit" => {
            Ok(Outcome::Complete(image_response(row, &obj)?))
        }
        "minimax-image"
        | "minimax-speech"
        | "deep-bria-image"
        | "deep-music"
        | "eleven-voice-design"
        | "openrouter-audio" => Ok(Outcome::Complete(super::legacy_ext::parse_sync(
            engine, kind, &obj,
        )?)),
        "gemini-speech" | "gemini-music" | "openai-audio" | "qwen-speech" => {
            Ok(Outcome::Complete(super::audio_ext::parse_audio(row, &obj)?))
        }
        eng if super::contracts_ext::handles(eng) => {
            super::contracts_ext::parse_sync_or_pending(row, kind, &obj)
        }
        "deep-p-image-edit" => {
            if obj.get("inference_status").is_some()
                && obj["inference_status"]["status"] != "succeeded"
            {
                return Err(unexpected());
            }
            let images = obj["images"]
                .as_array()
                .filter(|v| !v.is_empty() && v.len() <= 64)
                .ok_or_else(unexpected)?;
            let artifacts = images
                .iter()
                .map(|item| {
                    let url = item.as_str().ok_or_else(unexpected)?;
                    let (head, _) = url.split_once(',').ok_or_else(unexpected)?;
                    let declared = head
                        .strip_prefix("data:")
                        .and_then(|s| s.strip_suffix(";base64"))
                        .filter(|s| matches!(*s, "image/png" | "image/jpeg" | "image/webp"))
                        .ok_or_else(unexpected)?;
                    let decoded = crate::services::media_request::decode_data(url, kind, limit)?;
                    if mime(kind, &decoded)? != declared {
                        return Err(unexpected());
                    }
                    artifact(kind, url)
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Outcome::Complete(artifacts))
        }
        "deep-video" => single(Kind::Video, &obj["video_url"]),
        _ => Ok(Outcome::Pending(job(row, base, &obj)?)),
    }
}

#[cfg(test)]
mod relay_tests {
    use super::*;

    fn model(provider: &str, id: &str, mode: &str, engine: &str) -> Model {
        Model {
            provider: provider.into(),
            id: id.into(),
            name: id.into(),
            modes: vec![mode.into()],
            engine: engine.into(),
            limits: json!({}),
            note: None,
        }
    }

    #[test]
    fn relay_image_handles_keepalive_whitespace_and_200_error() {
        let m = model(
            "relay-fast",
            "gpt-image-2.5",
            "text-to-image",
            "relay-image",
        );
        let resp = ApiResponse {
            status: 200,
            bytes: b"\n\n  {\"error\":{\"message\":\"quota exceeded\"}}\n".to_vec(),
            mime: "application/json".into(),
            request_id: None,
        };
        let err = parse(&m, "https://relay.fast/v1", resp, 4_000_000).unwrap_err();
        assert_eq!(err.code, "provider_rejection");
        assert!(err.message.contains("quota exceeded"));
    }

    #[test]
    fn relay_speech_accepts_raw_mp3_bytes() {
        let m = model("relay-fast", "grok-voice", "text-to-audio", "relay-speech");
        let resp = ApiResponse {
            status: 200,
            bytes: b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec(),
            mime: "audio/mpeg".into(),
            request_id: None,
        };
        match parse(&m, "https://relay.fast/v1", resp, 4_000_000).unwrap() {
            Outcome::Complete(items) => {
                assert_eq!(items.len(), 1);
                assert!(items[0].url.starts_with("data:audio/mpeg;base64,"));
            }
            _ => panic!("expected complete raw audio"),
        }
    }

    #[test]
    fn relay_image_valid_url_and_string_error_and_video_error() {
        let img = model(
            "relay-fast",
            "gpt-image-2.5",
            "text-to-image",
            "relay-image",
        );
        let ok = ApiResponse {
            status: 200,
            bytes: br#"  {"data":[{"url":"https://cdn.example/img.png"}]}"#.to_vec(),
            mime: "application/json".into(),
            request_id: None,
        };
        match parse(&img, "https://relay.fast/v1", ok, 4_000_000).unwrap() {
            Outcome::Complete(items) => assert_eq!(items[0].url, "https://cdn.example/img.png"),
            _ => panic!("expected complete relay image"),
        }
        let str_err = ApiResponse {
            status: 200,
            bytes: br#"{"error":"rate limit"}"#.to_vec(),
            mime: "application/json".into(),
            request_id: None,
        };
        let e1 = parse(&img, "https://relay.fast/v1", str_err, 4_000_000).unwrap_err();
        assert_eq!(e1.code, "provider_rejection");
        assert!(e1.message.contains("rate limit"));

        let vid = model("relay-fast", "kling-3.0", "text-to-video", "relay-video");
        let vid_err = ApiResponse {
            status: 200,
            bytes: br#"{"error":{"message":"video failed"}}"#.to_vec(),
            mime: "application/json".into(),
            request_id: None,
        };
        let e2 = parse(&vid, "https://relay.fast/v1", vid_err, 4_000_000).unwrap_err();
        assert_eq!(e2.code, "provider_rejection");
        assert!(e2.message.contains("video failed"));
    }
}
