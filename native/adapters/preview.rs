//! Negotiate previews only for the exact documented OpenAI destination and image contract.
use super::types::{Input, Prepared};
use crate::{
    compat::value::{Value, json},
    http::{api::Body, url::operation_url},
};

pub(crate) const PARTIAL_IMAGES: u8 = 2;

pub(crate) fn supported(
    connection: &Value,
    model: &str,
    endpoint: &str,
    prefix: &str,
    format: Option<&str>,
) -> bool {
    if !matches!(
        model,
        "gpt-image-1"
            | "gpt-image-1-mini"
            | "gpt-image-1.5"
            | "gpt-image-2"
            | "gpt-image-2-2026-04-21"
            | "gpt-image-2.5-sunburst"
            | "gpt-image-2.5-sunburst-2026-09-08"
            | "gpt-image-2.5-flare"
            | "gpt-image-2.5-flare-2026-09-08"
            | "gpt-image-2.6-sunburst"
            | "gpt-image-2.6-flare"
    ) || format.is_some_and(|v| !matches!(v, "png" | "jpeg" | "webp"))
        || connection.get("gateway").is_some_and(|v| !v.is_null())
        || connection["proxy"]["type"] == "cloudflare-relay"
        || !matches!(
            endpoint,
            "images/generations" | "images/edits" | "responses"
        )
    {
        return false;
    }
    let Some(base) = connection["baseUrl"].as_str() else {
        return false;
    };
    let mapped = connection["paths"][endpoint].as_str().unwrap_or(endpoint);
    let Ok(url) = operation_url(
        base,
        connection["baseUrlMode"].as_str().unwrap_or("api-prefix"),
        mapped,
        prefix,
        &json!({}),
    ) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("api.openai.com")
        && url.port_or_known_default() == Some(443)
        && url.path() == format!("/v1/{endpoint}")
        && connection["query"].as_object().is_none_or(|o| o.is_empty())
}

/// This runs at the execution boundary, after pure adapter preflight and persisted admission.
/// An explicit caller stream setting is preserved; gateways never inherit native capabilities.
pub(crate) fn negotiate(input: &Input<'_>, prepared: &mut Prepared) {
    if !crate::services::preview_events::has_active_preview()
        || input.request["wait"] == false
        || input.request["provider_options"].get("stream").is_some()
        || input.request["provider_options"]
            .get("partial_images")
            .is_some()
        || !supported(
            input.connection,
            input.model.as_str().unwrap_or(""),
            &prepared.operation,
            prepared.prefix,
            input.request["output_format"]
                .as_str()
                .or_else(|| input.request["provider_options"]["output_format"].as_str()),
        )
    {
        return;
    }
    match &mut prepared.body {
        Body::Json(body) if prepared.operation == "responses" => {
            if body["background"] == true {
                return;
            }
            body["stream"] = json!(true);
            body["tools"][0]["partial_images"] = json!(PARTIAL_IMAGES);
        }
        Body::Json(body) => {
            body["stream"] = json!(true);
            body["partial_images"] = json!(PARTIAL_IMAGES);
        }
        Body::Multipart(form) => {
            let owned = std::mem::replace(form, reqwest::multipart::Form::new());
            *form = owned
                .text("stream", "true")
                .text("partial_images", PARTIAL_IMAGES.to_string());
        }
        Body::Empty => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_are_destination_model_format_and_endpoint_specific() {
        let c = json!({"baseUrl":"https://api.openai.com/v1"});
        for endpoint in ["images/generations", "images/edits", "responses"] {
            assert!(supported(&c, "gpt-image-2", endpoint, "/v1", Some("png")));
        }
        let origin = json!({"baseUrl":"https://api.openai.com","baseUrlMode":"origin"});
        assert!(supported(
            &origin,
            "gpt-image-2",
            "images/generations",
            "/v1",
            None
        ));
        assert!(!supported(
            &origin,
            "gpt-image-2",
            "images/generations",
            "",
            None
        ));
        for model in ["dall-e-3", "relay/gpt-image-2", "gpt-image-future"] {
            assert!(!supported(&c, model, "images/generations", "/v1", None));
        }
        for format in ["gif", "svg"] {
            assert!(!supported(
                &c,
                "gpt-image-2.6-flare",
                "images/generations",
                "/v1",
                Some(format)
            ));
        }
        for c in [
            json!({"baseUrl":"https://gateway.example/v1"}),
            json!({"baseUrl":"https://api.openai.com/v1","gateway":"omniroute"}),
            json!({"baseUrl":"https://api.openai.com/v1","proxy":{"type":"cloudflare-relay"}}),
            json!({"baseUrl":"https://api.openai.com/v1","paths":{"images/generations":"custom"}}),
            json!({"baseUrl":"http://api.openai.com/v1"}),
        ] {
            assert!(!supported(
                &c,
                "gpt-image-2",
                "images/generations",
                "/v1",
                None
            ));
        }
    }

    #[tokio::test]
    async fn scoped_previews_negotiate_without_changing_headless_or_background_calls() {
        let c = json!({"baseUrl":"https://api.openai.com/v1"});
        let r = json!({"prompt":"fixture","wait":true});
        let model = "gpt-image-2".into();
        let input = Input {
            connection: &c,
            request: &r,
            model: &model,
            operation: "generate",
            references: &[],
            mask: None,
        };
        let mut prepared = Prepared::json("images/generations", "/v1", json!({}));
        negotiate(&input, &mut prepared);
        let Body::Json(body) = &prepared.body else {
            panic!("json body")
        };
        assert!(body.get("stream").is_none());
        crate::services::preview_events::with_active_preview(
            crate::services::preview_events::PreviewHub::new(),
            "fixture".into(),
            "image",
            async {
                negotiate(&input, &mut prepared);
                let Body::Json(body) = &prepared.body else {
                    panic!("json body")
                };
                assert_eq!(body["stream"], true);
                assert_eq!(body["partial_images"], 2);
                let mut response = Prepared::json(
                    "responses",
                    "/v1",
                    json!({"tools":[{"type":"image_generation"}]}),
                );
                negotiate(&input, &mut response);
                let Body::Json(body) = &response.body else {
                    panic!("json body")
                };
                assert_eq!(body["tools"][0]["partial_images"], 2);
                let mut background = Prepared::json("responses", "/v1", json!({"background":true}));
                negotiate(&input, &mut background);
                let Body::Json(body) = &background.body else {
                    panic!("json body")
                };
                assert!(body.get("stream").is_none());
            },
        )
        .await;
    }
}
