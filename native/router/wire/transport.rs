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
    let deferred = super::grok_deferred::supports(input.model) && operation.data["deferred"] == true;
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
    let response = api::request_with_proxy(
        pinned.value(),
        &headers,
        pinned.proxy_auth(),
        wire,
        cancel,
        max,
    )
    .await?;
    if deferred {
        return super::grok_deferred::submitted(input.model, &response);
    }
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
