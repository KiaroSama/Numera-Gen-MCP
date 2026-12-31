//! Optional, bounded ComfyUI WebSocket previews. Durable history remains authoritative.
use crate::{
    compat::value::{Value, json},
    http::{api, url::operation_url},
    services::preview_events::{self, MAX_ASSET_BYTES, PreviewHub},
};
use futures_util::{SinkExt, StreamExt};
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        handshake::{client::generate_key, derive_accept_key},
        protocol::{Role, WebSocketConfig},
    },
};
use tokio_util::sync::CancellationToken;

type Socket = WebSocketStream<reqwest::Upgraded>;
const MAX_MESSAGE: usize = MAX_ASSET_BYTES + 16 * 1024;
const MAX_SOCKETS: usize = 32;

pub(super) struct PreviewSocket {
    socket: Socket,
    client_id: String,
    binding: (PreviewHub, String, &'static str),
    lifetime: Duration,
    permit: tokio::sync::OwnedSemaphorePermit,
}

/// Establish the socket before the single paid prompt submission so fast previews are not lost.
/// Failure affects only optional live feedback; the original history poll is always retained.
pub(super) async fn connect(
    connection: &Value,
    headers: &HashMap<String, String>,
    client_id: &str,
    cancel: &CancellationToken,
) -> Option<PreviewSocket> {
    let binding = preview_events::active_preview()?;
    static SLOTS: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    let permit = SLOTS
        .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(MAX_SOCKETS)))
        .clone()
        .try_acquire_owned()
        .ok()?;
    let client = api::preview_client(connection).ok()?;
    let base = connection["baseUrl"].as_str()?;
    // Cloud sockets may broadcast every user's job and ignore clientId. They must not
    // inherit the isolated local-server binary-preview contract.
    if url::Url::parse(base).ok()?.host_str() == Some("cloud.comfy.org") {
        return None;
    }
    let path = connection["paths"]["ws"].as_str().unwrap_or("ws");
    let mut query = connection["query"].clone();
    if !query.is_object() {
        query = json!({});
    }
    query["clientId"] = json!(client_id);
    let url = operation_url(
        base,
        connection["baseUrlMode"].as_str().unwrap_or("api-prefix"),
        path,
        "",
        &query,
    )
    .ok()?;
    let key = generate_key();
    let accepted = derive_accept_key(key.as_bytes());
    let mut request = client.get(url).version(reqwest::Version::HTTP_11);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let request = request
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", key);
    let handshake = async {
        let response = request.send().await.ok()?;
        if response.status() != reqwest::StatusCode::SWITCHING_PROTOCOLS
            || response
                .headers()
                .get("sec-websocket-accept")?
                .to_str()
                .ok()?
                != accepted
            || !response
                .headers()
                .get("upgrade")?
                .to_str()
                .ok()?
                .eq_ignore_ascii_case("websocket")
            || !response
                .headers()
                .get("connection")?
                .to_str()
                .ok()?
                .split(',')
                .any(|v| v.trim().eq_ignore_ascii_case("upgrade"))
            || response.headers().contains_key("sec-websocket-extensions")
        {
            return None;
        }
        let upgraded = response.upgrade().await.ok()?;
        let config = WebSocketConfig::default()
            .read_buffer_size(16 * 1024)
            .write_buffer_size(1024)
            .max_write_buffer_size(128 * 1024)
            .max_message_size(Some(MAX_MESSAGE))
            .max_frame_size(Some(MAX_MESSAGE));
        Some(WebSocketStream::from_raw_socket(upgraded, Role::Client, Some(config)).await)
    };
    let socket = tokio::select! {
        _ = cancel.cancelled() => return None,
        result = tokio::time::timeout(Duration::from_secs(3), handshake) => result.ok()??,
    };
    Some(PreviewSocket {
        socket,
        client_id: client_id.to_owned(),
        binding,
        permit,
        lifetime: Duration::from_millis(
            connection["requestTimeoutMs"]
                .as_u64()
                .unwrap_or(300000)
                .clamp(1000, 600000),
        ),
    })
}

impl PreviewSocket {
    pub(super) fn bind(self, prompt_id: String, cancel: CancellationToken) {
        let (hub, request_id, modality) = self.binding;
        let mut terminal = hub.subscribe();
        let mut socket = self.socket;
        let lifetime = self.lifetime;
        let permit = self.permit;
        let mut decoder = Decoder::new(self.client_id, prompt_id);
        tokio::spawn(async move {
            let _permit = permit;
            preview_events::with_active_preview(hub, request_id.clone(), modality, async {
                let lifetime = tokio::time::sleep(lifetime);
                tokio::pin!(lifetime);
                loop {
                    tokio::select! {
                        _ = cancel.cancelled() => break,
                        _ = &mut lifetime => break,
                        event = terminal.recv() => match event {
                            Ok(event) if event.request_id == request_id
                                && preview_events::is_terminal_phase(&event.phase) => break,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                            _ => {}
                        },
                        message = socket.next() => match message {
                            Some(Ok(Message::Text(text))) => {
                                if decoder.text(text.as_str()) { break; }
                            }
                            Some(Ok(Message::Binary(bytes))) => decoder.binary(&bytes),
                            Some(Ok(Message::Ping(_))) => {
                                if !matches!(tokio::time::timeout(Duration::from_secs(1), socket.flush())
                                    .await, Ok(Ok(()))) { break; }
                            }
                            Some(Ok(Message::Pong(_) | Message::Frame(_))) => {}
                            _ => break,
                        }
                    }
                }
                let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
            }).await;
        });
    }
}

struct Decoder {
    client_id: String,
    prompt_id: String,
    isolated: bool,
    executing: bool,
}
impl Decoder {
    fn new(client_id: String, prompt_id: String) -> Self {
        Self {
            client_id,
            prompt_id,
            isolated: false,
            executing: false,
        }
    }
    /// Return true only to close the optional feed; never declare a durable result.
    fn text(&mut self, text: &str) -> bool {
        if text.len() > 64 * 1024 {
            return false;
        }
        let Ok(message) = serde_json::from_str::<serde_json::Value>(text) else {
            return false;
        };
        let data = &message["data"];
        let kind = message["type"].as_str().unwrap_or("");
        if kind == "status" {
            if let Some(sid) = data["sid"].as_str() {
                self.isolated = sid == self.client_id;
            }
            return false;
        }
        let Some(prompt) = data["prompt_id"].as_str() else {
            return false;
        };
        if prompt != self.prompt_id {
            self.executing = false;
            return false;
        }
        if !self.isolated {
            return false;
        }
        match kind {
            "execution_start" | "executing" | "progress" => {
                if kind == "executing" && data.get("node").is_some_and(|v| v.is_null()) {
                    self.executing = false;
                    preview_events::emit_active_phase(
                        "finalizing",
                        None,
                        "ComfyUI execution ended; verifying history.",
                    );
                    return true;
                }
                self.executing = true;
                let progress = if kind == "progress" {
                    data["value"]
                        .as_f64()
                        .zip(data["max"].as_f64())
                        .and_then(|(current, total)| {
                            preview_events::validate_progress(
                                current,
                                Some(total),
                                "steps",
                                "ComfyUI node",
                            )
                        })
                } else {
                    None
                };
                preview_events::emit_active_phase("running", progress, "ComfyUI node executing.");
            }
            "execution_success" | "execution_error" | "execution_interrupted" => {
                self.executing = false;
                preview_events::emit_active_phase(
                    "finalizing",
                    None,
                    "ComfyUI execution ended; verifying history.",
                );
                return true;
            }
            _ => {}
        }
        false
    }
    fn binary(&self, data: &[u8]) {
        if !self.isolated || !self.executing || data.len() > MAX_MESSAGE {
            return;
        }
        let Some(kind) = data
            .get(..4)
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map(u32::from_be_bytes)
        else {
            return;
        };
        let image = if kind == 1 {
            preview_events::parse_comfy_binary_preview(data).map(|(_, bytes)| bytes)
        } else if kind == 4 {
            let Some(size) = data
                .get(4..8)
                .and_then(|b| <[u8; 4]>::try_from(b).ok())
                .map(u32::from_be_bytes)
            else {
                return;
            };
            if size as usize > 16 * 1024 {
                return;
            }
            let Some(end) = 8usize.checked_add(size as usize) else {
                return;
            };
            let Some(meta) = data
                .get(8..end)
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
            else {
                return;
            };
            if meta["prompt_id"].as_str() != Some(self.prompt_id.as_str()) {
                return;
            }
            let Some(image) = data.get(end..) else {
                return;
            };
            if preview_events::sniff_preview_mime(image) != meta["image_type"].as_str()
                || !matches!(
                    meta["image_type"].as_str(),
                    Some("image/png" | "image/jpeg")
                )
            {
                return;
            }
            Some(image.to_vec())
        } else {
            None
        };
        if let Some(image) = image {
            preview_events::emit_active_partial_image(image, "ComfyUI preview frame.");
        }
    }
}

#[cfg(test)]
#[path = "comfy_preview_tests.rs"]
mod tests;
