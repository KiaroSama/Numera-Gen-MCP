use super::{Input, Operation, Outcome, replies, unexpected};
use crate::{
    compat::value::Value as ConfigValue,
    config::PinnedConnection,
    error::{NumeraError, Result},
    http::api::{self, ApiResponse, Body},
    router::catalog::Model,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{
    Method,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn form(mut operation: Operation) -> Result<Body> {
    let mut form = Form::new();
    for (key, value) in operation.data.as_object().ok_or_else(unexpected)? {
        let value = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        form = form.text(key.clone(), value);
    }
    for (i, (name, url)) in operation.files.drain(..).enumerate() {
        let (head, encoded) = url.split_once(";base64,").ok_or_else(unexpected)?;
        let mime = head
            .strip_prefix("data:")
            .filter(|m| matches!(*m, "image/png" | "image/jpeg" | "image/webp"))
            .ok_or_else(unexpected)?;
        let bytes = STANDARD.decode(encoded).map_err(|_| unexpected())?;
        let ext = mime.split_once('/').ok_or_else(unexpected)?.1;
        let part = Part::bytes(bytes)
            .file_name(format!("source-{i}.{ext}"))
            .mime_str(mime)
            .map_err(|_| unexpected())?;
        form = form.part(name, part);
    }
    Ok(Body::Multipart(form))
}

// Derive the H3 versioned prefix from the pinned connection, never a response URL.
pub(super) fn minimax_v2_connection(conn: &ConfigValue) -> Result<ConfigValue> {
    let mut v2 = conn.clone();
    let base = conn["baseUrl"].as_str().ok_or_else(unexpected)?;
    if conn["baseUrlMode"] == "origin" {
        v2["baseUrl"] = format!("{}/v2", base.trim_end_matches('/')).into();
        v2["baseUrlMode"] = "api-prefix".into();
    } else if let Some(prefix) = base.trim_end_matches('/').strip_suffix("/v1") {
        v2["baseUrl"] = format!("{prefix}/v2").into();
    }
    Ok(v2)
}

pub(super) struct Session<'a> {
    pub model: &'a Model,
    pub pinned: &'a PinnedConnection,
    pub cancel: &'a CancellationToken,
    pub max: usize,
}

impl Session<'_> {
    pub fn base(&self) -> Result<&str> {
        self.pinned.value()["baseUrl"]
            .as_str()
            .ok_or_else(unexpected)
    }

    pub fn headers(&self) -> Result<std::collections::HashMap<String, String>> {
        let mut headers = self.pinned.headers();
        if self.model.provider == "adobe" {
            let id = self.pinned.value()["clientId"].as_str().ok_or_else(|| {
                NumeraError::new("missing_credentials", "Supply a Firefly client ID.")
            })?;
            headers.insert("x-api-key".into(), id.to_owned());
        }
        if self.model.provider == "runway" {
            headers.insert("X-Runway-Version".into(), "2024-11-06".into());
        }
        Ok(headers)
    }

    pub async fn read(
        &self,
        method: Method,
        path: &str,
        query: Value,
        body: Value,
    ) -> Result<ApiResponse> {
        self.read_at(self.pinned.value(), method, path, query, body)
            .await
    }

    pub async fn read_at(
        &self,
        conn: &ConfigValue,
        method: Method,
        path: &str,
        query: Value,
        body: Value,
    ) -> Result<ApiResponse> {
        let query = ConfigValue::from_serde(&query)?;
        let wire = api::Operation {
            prefix: "",
            operation: path,
            method,
            body: if body.is_null() {
                Body::Empty
            } else {
                Body::Json(ConfigValue::from_serde(&body)?)
            },
            query: Some(&query),
        };
        api::request_with_proxy(
            conn,
            &self.headers()?,
            self.pinned.proxy_auth(),
            wire,
            self.cancel,
            self.max,
        )
        .await
    }
    pub async fn get(&self, path: &str) -> Result<ApiResponse> {
        self.read(Method::GET, path, json!({}), Value::Null).await
    }
}

/// The caller has committed admission, the request fingerprint and submission intent.
pub async fn submit(
    input: &Input<'_>,
    pinned: &PinnedConnection,
    mut operation: Operation,
    request_id: &str,
    max: usize,
    cancel: &CancellationToken,
) -> Result<Outcome> {
    if super::realtime_ws::handles(&input.model.engine) {
        return super::realtime_ws::submit(input.model, pinned, &operation, max, cancel).await;
    }
    let session = Session {
        model: input.model,
        pinned,
        cancel,
        max,
    };
    negotiate_preview(input, pinned.value(), &mut operation);
    let mut headers = session.headers()?;
    if matches!(input.model.provider.as_str(), "higgsfield" | "uncensored") {
        headers.insert("Idempotency-Key".into(), request_id.to_owned());
    }
    headers.extend(operation.headers.clone());
    let path = operation.path.clone();
    let query = ConfigValue::from_serde(&operation.query)?;
    let body = if operation.multipart {
        form(operation)?
    } else {
        Body::Json(ConfigValue::from_serde(&operation.data)?)
    };
    let wire = api::Operation {
        prefix: "",
        operation: &path,
        method: Method::POST,
        body,
        query: Some(&query),
    };
    let v2_connection = if super::legacy_ext::minimax_h3_video(input.model) {
        Some(minimax_v2_connection(pinned.value())?)
    } else {
        None
    };
    let response = api::request_with_proxy(
        v2_connection.as_ref().unwrap_or(pinned.value()),
        &headers,
        pinned.proxy_auth(),
        wire,
        cancel,
        max,
    )
    .await?;
    replies::parse(input.model, session.base()?, response, max)
}

pub(super) fn negotiate_preview(
    input: &Input<'_>,
    connection: &ConfigValue,
    operation: &mut Operation,
) {
    if input.model.provider == "openai"
        && input.model.engine == "openai-image"
        && input.request.wait
        && crate::services::preview_events::has_active_preview()
        && crate::adapters::preview::supported(
            connection,
            &input.model.id,
            &operation.path,
            "",
            operation.data["output_format"].as_str(),
        )
    {
        operation.data["stream"] = json!(true);
        operation.data["partial_images"] = json!(crate::adapters::preview::PARTIAL_IMAGES);
    }
}

#[cfg(test)]
mod minimax_tests {
    use super::*;

    #[test]
    fn minimax_v2_uses_pinned_origin_and_does_not_mutate_connection() {
        for (base, mode, expected) in [
            ("https://api.minimax.io/v1", "api-prefix", "https://api.minimax.io/v2"),
            ("https://proxy.example.invalid/api/v1/", "api-prefix", "https://proxy.example.invalid/api/v2"),
            ("https://api.minimax.io", "origin", "https://api.minimax.io/v2"),
            ("https://proxy.example.invalid/custom", "api-prefix", "https://proxy.example.invalid/custom"),
        ] {
            let conn = ConfigValue::from_serde(&json!({"baseUrl":base,"baseUrlMode":mode})).unwrap();
            let v2 = minimax_v2_connection(&conn).unwrap();
            assert_eq!(v2["baseUrl"], expected);
            assert_eq!(v2["baseUrlMode"], "api-prefix");
            assert_eq!(conn["baseUrl"], base);
            let query = ConfigValue::from_serde(&json!({})).unwrap();
            for operation in ["video_generation", "query/video_generation/job_1"] {
                let url = crate::http::url::operation_url(
                    v2["baseUrl"].as_str().unwrap(), "api-prefix", operation, "", &query
                ).unwrap();
                assert_eq!(url.as_str(), format!("{expected}/{operation}"));
            }
        }
    }
}
