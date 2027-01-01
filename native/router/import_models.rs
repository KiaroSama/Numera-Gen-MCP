//! Read-only model discovery (`GET /models`) for OpenAI-compatible and Anthropic-compatible connections.
use crate::{
    config::PinnedConnection,
    error::{NumeraError, Result},
    http::api::{self, Body, Operation},
    router::catalog::invalid,
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredModel {
    pub id: String,
    pub display_name: String,
    pub is_media: bool,
    pub modality: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryPage {
    pub models: Vec<DiscoveredModel>,
    pub truncated: bool,
    pub pages_fetched: usize,
    pub reason: Option<String>,
}

const MEDIA_TOKENS: &[&str] = &[
    "image",
    "img",
    "imagen",
    "flux",
    "dall-e",
    "dalle",
    "sdxl",
    "stable-diffusion",
    "diffusion",
    "recraft",
    "ideogram",
    "midjourney",
    "niji",
    "seedream",
    "seededit",
    "qwen-image",
    "hidream",
    "chroma",
    "kontext",
    "bagel",
    "video",
    "sora",
    "veo",
    "kling",
    "wan",
    "hailuo",
    "minimax",
    "runway",
    "luma",
    "pika",
    "hunyuan",
    "audio",
    "tts",
    "speech",
    "voice",
    "music",
    "suno",
    "udio",
    "lyria",
    "whisper",
    "elevenlabs",
    "3d",
    "meshy",
    "tripo",
    "rodin",
    "trellis",
    "nanobanana",
    "nano-banana",
    "banana",
    "gpt-image",
    "grok-2-image",
    "anima",
    "nai-diffusion",
    "pixai",
    "tsubaki",
    "haruka",
    "inpaint",
    "upscale",
    "outpaint",
    "bg-remove",
    "rembg",
    "erase",
];

/// Classifies a remote model ID so the import modal can highlight image/video/audio/3D models.
pub fn classify_modality(id: &str) -> &'static str {
    let low = id.to_ascii_lowercase();
    if [
        "whisper",
        "embed",
        "rerank",
        "transcribe",
        "speech-to-text",
        "stt",
        "moderation",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        return "other";
    }
    if [
        "3d",
        "meshy",
        "tripo",
        "rodin",
        "trellis",
        "hunyuan-3d",
        "hunyuan3d",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        "3d"
    } else if [
        "audio",
        "tts",
        "speech",
        "voice",
        "music",
        "suno",
        "udio",
        "lyria",
        "elevenlabs",
        "cosyvoice",
        "acestep",
        "ace-step",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        "audio"
    } else if [
        "qwen-image",
        "photon",
        "wan2.1-t2i",
        "wan2.2-t2i",
        "wan2.5-t2i",
        "wan2.5-i2i",
        "wan-2.5-t2i",
        "wan-2.5-i2i",
        "wan2.6-image",
        "wan-2.6-image",
        "wan2.6-t2i",
        "wan-2.6-t2i",
        "wan2.7-image",
        "wan-2.7-image",
        "wanx2.1-imageedit",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        "image"
    } else if [
        "video", "sora", "veo", "kling", "wan", "hailuo", "runway", "luma", "pika", "hunyuan",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        "video"
    } else if MEDIA_TOKENS
        .iter()
        .any(|t| *t != "minimax" && low.contains(t))
    {
        "image"
    } else {
        "other"
    }
}

pub fn parse_model_list(payload: &Value) -> Vec<DiscoveredModel> {
    let items = payload
        .as_array()
        .or_else(|| payload["data"].as_array())
        .or_else(|| payload["models"].as_array());
    let Some(list) = items else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(list.len());
    let mut seen = std::collections::HashSet::new();
    for entry in list {
        let raw_id = entry["id"]
            .as_str()
            .or_else(|| entry["model_id"].as_str())
            .or_else(|| entry["name"].as_str())
            .or_else(|| entry.as_str());
        let Some(raw) = raw_id else { continue };
        let id = raw.strip_prefix("models/").unwrap_or(raw).trim();
        if id.is_empty()
            || id.len() > 300
            || id.chars().any(char::is_control)
            || !seen.insert(id.to_owned())
        {
            continue;
        }
        let display_name = entry["display_name"]
            .as_str()
            .or_else(|| entry["displayName"].as_str())
            .or_else(|| entry["name"].as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(id)
            .chars()
            .take(120)
            .collect();
        let meta_modality = entry["output_modalities"]
            .as_array()
            .or_else(|| entry["architecture"]["output_modalities"].as_array())
            .and_then(|arr| {
                if arr.iter().any(|v| v == "video") {
                    Some("video")
                } else if arr.iter().any(|v| v == "audio" || v == "speech") {
                    Some("audio")
                } else if arr.iter().any(|v| v == "3d") {
                    Some("3d")
                } else if arr.iter().any(|v| v == "image") {
                    Some("image")
                } else if !arr.is_empty() {
                    Some("other")
                } else {
                    None
                }
            });
        // Method names alone do not establish output modality.
        let modality = meta_modality.unwrap_or_else(|| classify_modality(id));
        let is_media = modality != "other";
        out.push(DiscoveredModel {
            id: id.to_owned(),
            display_name,
            is_media,
            modality,
        });
    }
    // Sort media models first, then alphabetically.
    out.sort_by(|a, b| {
        b.is_media
            .cmp(&a.is_media)
            .then_with(|| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()))
    });
    out
}

// The direct OpenRouter catalogue defaults to text-output models. Limit discovery
// to media-producing models, without modifying the contract of custom relays.
fn openrouter_media_query(base: Option<&str>) -> Option<crate::compat::value::Value> {
    (base.map(|s| s.trim_end_matches('/')) == Some("https://openrouter.ai/api/v1"))
        .then(|| crate::compat::value::json!({"output_modalities": "image,video,audio,speech"}))
}

/// Fetches models with explicit pagination/truncation metadata.
pub async fn fetch_models_page(
    pin: &PinnedConnection,
    cancel: &CancellationToken,
) -> Result<DiscoveryPage> {
    let c = pin.value();
    if c["adapter"] == "comfyui" {
        return Err(invalid(
            "ComfyUI uses local workflow graphs instead of /models.",
        ));
    }
    let prefix = if c["adapter"] == "generator" {
        ""
    } else {
        crate::services::discovery::prefix(c)
    };
    let mut all_models = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    let mut seen_cursors = std::collections::HashSet::new();
    let mut next_token: Option<String> = None;
    let mut truncated = false;
    let mut reason: Option<String> = None;
    let mut pages_fetched = 0usize;
    let is_google = c["baseUrl"]
        .as_str()
        .and_then(|u| url::Url::parse(u).ok())
        .is_some_and(|u| u.host_str() == Some("generativelanguage.googleapis.com"));
    let openrouter_query = openrouter_media_query(c["baseUrl"].as_str());
    for page in 0..10 {
        let query = if let Some(ref tok) = next_token {
            if is_google {
                Some(crate::compat::value::json!({"pageSize": "1000", "pageToken": tok}))
            } else if openrouter_query.is_some() {
                // The unpaginated OpenRouter request returns the full filtered catalogue.
                // Preserve the media filter if a cursor is provided by a compatible response.
                Some(crate::compat::value::json!({"cursor": tok, "output_modalities": "image,video,audio,speech"}))
            } else {
                Some(crate::compat::value::json!({"cursor": tok}))
            }
        } else if is_google {
            Some(crate::compat::value::json!({"pageSize": "1000"}))
        } else {
            openrouter_query.clone()
        };
        let response = api::json_with_proxy(
            c,
            &pin.headers(),
            pin.proxy_auth(),
            Operation {
                operation: "models",
                prefix,
                method: Method::GET,
                body: Body::Empty,
                query: query.as_ref(),
            },
            cancel,
        )
        .await
        .map_err(|_| {
            if page == 0 {
                NumeraError::new(
                    "probe_failed",
                    "Could not fetch /models from this provider.",
                )
            } else {
                NumeraError::new(
                    "probe_failed",
                    "Could not fetch the next page of /models from this provider.",
                )
            }
        })?
        .to_serde()?;
        pages_fetched += 1;
        for item in parse_model_list(&response) {
            if openrouter_query.is_some() && !item.is_media {
                continue;
            }
            if seen_ids.insert(item.id.clone()) {
                if all_models.len() < 2000 {
                    all_models.push(item);
                } else {
                    truncated = true;
                    reason = Some("Reached the 2,000-model discovery bound.".to_owned());
                }
            }
        }
        let cursor = response["nextPageToken"]
            .as_str()
            .or_else(|| response["next_cursor"].as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        if all_models.len() >= 2000 && cursor.is_some() {
            truncated = true;
            reason = Some("Reached the 2,000-model discovery bound.".to_owned());
            break;
        }
        match cursor {
            None => break,
            Some(tok) if !seen_cursors.insert(tok.clone()) => {
                truncated = true;
                reason = Some("Provider repeated a pagination cursor.".to_owned());
                break;
            }
            Some(tok) if page == 9 => {
                truncated = true;
                reason = Some("Reached the 10-page discovery limit.".to_owned());
                next_token = Some(tok);
                break;
            }
            Some(tok) => next_token = Some(tok),
        }
    }
    let _ = next_token;
    all_models.sort_by(|a, b| {
        b.is_media
            .cmp(&a.is_media)
            .then_with(|| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()))
    });
    Ok(DiscoveryPage {
        models: all_models,
        truncated,
        pages_fetched,
        reason,
    })
}

/// Fetches models from an OpenAI-compatible or Anthropic-compatible connection using only GET.
pub async fn fetch_models(
    pin: &PinnedConnection,
    cancel: &CancellationToken,
) -> Result<Vec<DiscoveredModel>> {
    Ok(fetch_models_page(pin, cancel).await?.models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_sorts_and_classifies_media_models() {
        let payload = json!({
            "data": [
                {"id": "gpt-4o-mini"},
                {"id": "black-forest-labs/flux-3.1-image"},
                {"id": "models/veo-3-video"},
                {"id": "elevenlabs-tts-v2"},
                {"id": "meshy-5-3d"},
                {"id": "gpt-image-2"},
                {"id": "gpt-image-2"},
                {"id": "bad\nid"}
            ]
        });
        let list = parse_model_list(&payload);
        assert_eq!(list.len(), 6);
        assert!(list[0].is_media);
        assert_eq!(list.last().unwrap().id, "gpt-4o-mini");
        assert!(!list.last().unwrap().is_media);
        assert_eq!(classify_modality("veo-3-video"), "video");
        assert_eq!(classify_modality("elevenlabs-tts-v2"), "audio");
        assert_eq!(classify_modality("meshy-5-3d"), "3d");
        assert_eq!(classify_modality("gpt-image-2"), "image");
        assert_eq!(classify_modality("llama-3.3-70b"), "other");
        assert_eq!(classify_modality("openai/whisper-large-v3"), "other");
        assert_eq!(classify_modality("text-embedding-3-large"), "other");
        assert_eq!(classify_modality("bge-reranker-v2-m3"), "other");
        assert_eq!(classify_modality("tencent/hunyuan-3d-3.6"), "3d");
        assert_eq!(classify_modality("alibaba/wan-2.6-image"), "image");
        assert_eq!(classify_modality("minimax"), "other");
        assert_eq!(classify_modality("luma/photon-1"), "image");
        assert_eq!(classify_modality("luma/ray-2"), "video");
        assert!(parse_model_list(&json!({})).is_empty());
        let alt = parse_model_list(
            &json!({"models": ["flux-dev", "", "x".repeat(301), {"name": "models/kling-v2", "display_name": "Kling"}]}),
        );
        assert_eq!(alt.len(), 2);
        assert_eq!(alt[0].id, "flux-dev");
        assert_eq!(alt[1].id, "kling-v2");
        assert_eq!(alt[1].display_name, "Kling");

        let meta = parse_model_list(&json!({
            "data": [
                {"id": "m-vid", "output_modalities": ["video"]},
                {"id": "m-aud", "output_modalities": ["audio"]},
                {"id": "m-3d", "output_modalities": ["3d"]},
                {"id": "m-img", "output_modalities": ["image"]},
                {"id": "m-txt", "output_modalities": ["text"]},
                {"id": "m-empty-mod", "output_modalities": []},
                {"id": "m-lro", "supportedGenerationMethods": ["predictLongRunning"]},
                {"id": "m-pred", "supportedGenerationMethods": ["predict"]},
                {"id": "m-gen", "supportedGenerationMethods": ["generateContent"]}
            ]
        }));
        let by_id = |id: &str| meta.iter().find(|m| m.id == id).unwrap().modality;
        assert_eq!(by_id("m-vid"), "video");
        assert_eq!(by_id("m-aud"), "audio");
        assert_eq!(by_id("m-3d"), "3d");
        assert_eq!(by_id("m-img"), "image");
        assert_eq!(by_id("m-txt"), "other");
        assert_eq!(by_id("m-lro"), "other");
        assert_eq!(by_id("m-pred"), "other");
        assert_eq!(by_id("m-gen"), "other");
        assert_eq!(by_id("m-empty-mod"), "other");
    }

    #[test]
    fn openrouter_discovery_requests_only_generative_modalities() {
        for base in ["https://openrouter.ai/api/v1", "https://openrouter.ai/api/v1/"] {
            let query = openrouter_media_query(Some(base)).unwrap();
            assert_eq!(query["output_modalities"], "image,video,audio,speech");
        }
        for base in [
            "https://relay.example/v1",
            "https://openrouter.ai.example/api/v1",
        ] {
            assert!(openrouter_media_query(Some(base)).is_none());
        }
        let data = parse_model_list(&json!({"data": [
            {"id": "speech-generator", "architecture": {"output_modalities": ["speech"]}},
            {"id": "image-understanding", "architecture": {"output_modalities": ["text"]}},
            {"id": "transcriber", "output_modalities": ["transcription"]}
        ]}));
        assert_eq!(data.iter().filter(|m| m.is_media).count(), 1);
        assert_eq!(data[0].modality, "audio");
    }

    #[tokio::test]
    async fn fetch_models_page_paginates_and_detects_repeated_cursor() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let responses = [
                r#"{"data":[{"id":"flux-1"}],"next_cursor":"c1"}"#,
                r#"{"data":[{"id":"flux-2"}],"next_cursor":"c1"}"#,
            ];
            for body in responses {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes()).await;
            }
        });
        let conn = crate::compat::value::Value::from_serde(&json!({
            "adapter": "openai-images",
            "baseUrl": format!("http://{addr}/v1"),
            "auth": { "type": "none" },
            "timeoutMs": 5000
        }))
        .unwrap();
        let dir = std::env::temp_dir().join(format!("numera-imp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let rt = crate::runtime_paths::RuntimePaths::new(&dir).unwrap();
        let pin = crate::config::snapshot_credentials(
            &conn,
            &std::collections::HashMap::<String, String>::new(),
            &rt,
        )
        .await
        .unwrap();
        let tok = CancellationToken::new();
        let page = fetch_models_page(&pin, &tok).await.unwrap();
        assert_eq!(page.pages_fetched, 2);
        assert!(page.truncated);
        assert!(page.models.iter().any(|m| m.id == "flux-1"));
        assert!(page.models.iter().any(|m| m.id == "flux-2"));
        srv.await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
