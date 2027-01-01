//! Access, metadata and generation are separate observations. A probe can only send a GET.
use super::{
    catalog::{self, Model, invalid, opt, required},
    storage::managed_path,
};
use crate::{
    compat::{canonical_json::fingerprint, value::Value as Compat},
    config::{PinnedConnection, snapshot_credentials},
    devtools::private_files,
    error::{NumeraError, Result},
    http::api::{self, Body, Operation},
    services::{generation::Generation, identity::connection_identity, media_request::Request},
};
use reqwest::Method;
use serde_json::{Value, json};
use std::{fs, time::Duration};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn packed(items: &Value, model: &str) -> Option<bool> {
    let list = items
        .as_array()
        .or_else(|| items["data"].as_array())
        .or_else(|| items["models"].as_array())?;
    Some(list.iter().any(|m| {
        let name = m["id"]
            .as_str()
            .or_else(|| m["model_id"].as_str())
            .or_else(|| m["name"].as_str())
            .or_else(|| m.as_str());
        name.is_some_and(|n| n.strip_prefix("models/").unwrap_or(n) == model)
    }))
}

async fn inspect(pin: &PinnedConnection, model: &str, cancel: &CancellationToken) -> Result<Value> {
    let c = pin.value();
    let provider = c["provider"].as_str().unwrap_or("");
    let route = match c["adapter"].as_str() {
        Some("comfyui") => "system_stats",
        Some("generator") => {
            let info = catalog::get()?.provider(provider)?;
            // Only documented reads on the credential's exact origin. Paid hosts such as
            // fal and NovelAI use a different authority for billing or subscriptions.
            match info.probe.as_deref() {
                Some(op @ ("models" | "key" | "account"))
                    if info.base.as_deref() == c["baseUrl"].as_str() =>
                {
                    op
                }
                _ => {
                    return Ok(
                        json!({"access":"unknown","reason":"No read-only check on this credential's endpoint."}),
                    );
                }
            }
        }
        Some("fal-queue") if c["gateway"] == "omniroute" => "fal/models",
        Some("fal-queue") => {
            return Ok(
                json!({"access":"unknown","reason":"The queue key stays on the queue host. Check pricing on the model page."}),
            );
        }
        Some("openai-images") if c["gateway"] == "omniroute" => "images/generations",
        Some("openai-images") if c["gateway"] == "9router" => "models/image",
        _ => "models",
    };
    let prefix = if c["adapter"] == "generator" {
        ""
    } else {
        crate::services::discovery::prefix(c)
    };
    let response = api::json_with_proxy(
        c,
        &pin.headers(),
        pin.proxy_auth(),
        Operation {
            operation: route,
            prefix,
            method: Method::GET,
            body: Body::Empty,
            query: None,
        },
        cancel,
    )
    .await?
    .to_serde()?;
    let is_catalog = route.ends_with("models")
        || matches!(route, "images/generations" | "models/image");
    let listed = if is_catalog {
        packed(&response, model)
    } else {
        None
    };
    if !response.is_object() && !response.is_array()
        || response.get("error").is_some_and(|err| !err.is_null())
        || (is_catalog && listed.is_none())
    {
        return Err(NumeraError::new(
            "invalid_response",
            "The service did not return a usable access check.",
        ));
    }
    Ok(
        json!({"access":"responded","lookup":route,"model_listed":listed,
        "authentication_checked":matches!(route,"key"|"account"),"generation_verified":false}),
    )
}

fn sample(row: &Model) -> Option<(&str, Value)> {
    let mode = row.modes.iter().find(|s| s.starts_with("text-to-"))?;
    let min = |field: &str| {
        row.limits[field]
            .as_array()
            .and_then(|a| a.first())
            .cloned()
    };
    let params = match row.engine.as_str() {
        "fal-queue" if row.id == "fal-ai/flux/dev" => {
            json!({"image_size":{"width":512,"height":512},"num_images":1})
        }
        "novel-image" => {
            json!({"human_confirmed":true,"width":512,"height":512,"steps":8,"n_samples":1})
        }
        "openai-image" if row.limits["step"] == 16 => {
            json!({"size":"1024x640","quality":"low","n":1})
        }
        "openai-image" => json!({"size":"1024x1024","quality":"low","n":1}),
        "meta-image" => json!({"size":"512x512","n":1}),
        "openai-speech" => json!({"voice":"alloy"}),
        "gemini-image" | "grok-image" | "venice-image" if min("resolutions").is_some() => {
            json!({"resolution":min("resolutions")?})
        }
        "kling" => json!({"duration":3,"resolution":"480p"}),
        "higgsfield" => json!({"duration":4,"resolution":"480p","generate_audio":false}),
        "veo" => {
            json!({"duration":min("durations")?,"resolution":min("resolutions")?,"generate_audio":false})
        }
        "meta-video" => json!({"duration":4}),
        "firefly-image" => json!({"resolution":"1MP"}),
        "replicate" => json!({}),
        "bfl-image" => json!({"width":512,"height":512}),
        "pixai-image" => json!({"width":512,"height":512,"batchSize":1}),
        "uncensored-image" => json!({"image_width":256,"image_height":256}),
        "grok-speech" => json!({"language":"en"}),
        "deep-image" | "surplus-image" => json!({"n":1}),
        "civitai" | "hf-image" => json!({"width":512,"height":512}),
        "grok-image" | "gemini-image" | "venice-image" | "openrouter-image" | "deep-speech"
        | "surplus-speech" | "venice-speech" => json!({}),
        _ => return None,
    };
    Some((mode, params))
}

// The request is rebuilt on confirmation. Callers cannot substitute settings, media or text.
fn preview(g: &Generation, name: &str, c: &Compat, row: &Model, id: Uuid) -> Result<Value> {
    let (mode, parameters) = sample(row)
        .ok_or_else(|| invalid("Choose a sample with this model's required inputs in Studio."))?;
    row.require(mode)?;
    let prompt = match mode {
        "text-to-audio" => "Hello.",
        "text-to-video" => "A blue ball rolls across a white floor.",
        _ => "A blue circle on white.",
    };
    let value = json!({"request_id":id,"connection":name,"model":row.id,"mode":mode,"prompt":prompt,
        "parameters":parameters,"wait":false,"filename_prefix":"access-test"});
    let req = Request::parse_with_limits(Compat::from_serde(&value)?, c["adapter"] == "generator")?;
    let effective = crate::services::media_request::effective_parameters(c, &row.id, &req)?;
    if crate::router::typed(&Compat::from_serde(&effective)?)? != parameters {
        return Err(invalid("A connection default would change the cost test."));
    }
    if c["adapter"] == "generator" {
        crate::services::provider::preflight(c, row, &req, &effective, &g.config.value)?;
    } else if c["adapter"] == "fal-queue"
        && c["modelOverrides"][row.id.as_str()]
            .get("falContract")
            .is_none()
    {
        crate::services::media_request::preflight(&row.id, &req, &effective, &g.config.value)?;
    } else {
        return Err(invalid("Use a documented API connection for a cost test."));
    }
    Ok(value)
}

pub(crate) fn eligible(c: &Compat, model: &str) -> Result<Option<&'static Model>> {
    let configured = crate::error::array(&c["configuredModels"]);
    let in_configured = if !configured.is_empty() {
        configured.iter().any(|v| v["id"] == model)
    } else {
        c["defaultModel"] == model || c["modelOverrides"].get(model).is_some()
    };
    if !in_configured
        || c["allowedModels"]
            .as_array()
            .is_some_and(|a| !a.iter().any(|id| id == model))
        || c["deniedModels"]
            .as_array()
            .is_some_and(|a| a.iter().any(|id| id == model))
    {
        return Err(invalid("Select a model enabled on this connection."));
    }
    let provider = if c["adapter"] == "fal-queue" {
        "fal"
    } else {
        c["provider"].as_str().unwrap_or("")
    };
    Ok(catalog::get()?.model(provider, model).ok())
}

fn expired() -> NumeraError {
    NumeraError::new(
        "permission_denied",
        "This cost check expired, was used or changed. Run a new free check.",
    )
}

pub async fn check(g: &Generation, args: &Value, cancel: &CancellationToken) -> Result<Value> {
    let (name, c) = g.config.select(Some(required(args, "connection")?))?;
    let model = opt(args, "model")?
        .or_else(|| c["defaultModel"].as_str())
        .ok_or_else(|| invalid("Select a model."))?;
    let row = eligible(&c, model)?;
    let mut result = json!({"connection":name,"model":model,"generation_verified":false,"submissions":0,
        "docs":row.and_then(|r|catalog::get().ok()?.provider(&r.provider).ok()).map(|p|&p.docs),
        "unit_usd":row.and_then(|m|m.limits["unit_usd"].as_f64())});
    let pin = match snapshot_credentials(&c, &g.env, &g.runtime).await {
        Ok(pin) => pin,
        Err(error) => {
            result["probe"] = json!({"access":"setup_required","error":error.code});
            return Ok(result);
        }
    };
    let observed =
        tokio::time::timeout(Duration::from_secs(15), inspect(&pin, model, cancel)).await;
    result["probe"] = match observed {
        Ok(Ok(v)) => v,
        Ok(Err(error)) => {
            json!({"access":"failed","error":error.code,"http_status":error.http_status})
        }
        Err(_) => json!({"access":"failed","error":"request_timeout"}),
    };
    if cancel.is_cancelled() || result["probe"]["access"] == "failed" {
        return Ok(result);
    }
    let id = Uuid::new_v4();
    if let Some(row) = row
        && let Ok(request) = preview(g, &name, &c, row, id)
    {
        let identity = connection_identity(&name, &pin)?;
        let now = crate::time_utc::now_millis();
        let ticket = json!({"connection":name,"model":model,"identity":identity,"created":now,
            "preview":fingerprint(&Compat::from_serde(&request)?)?,"profile":fingerprint(&c)?});
        private_files::write_new(
            &managed_path(&g.runtime, "test", id)?,
            ticket.to_string().as_bytes(),
        )
        .map_err(|_| NumeraError::storage())?;
        result["test"] = json!({"test_id":id,"expires_after_seconds":900,"max_submissions":1,"request":request,
            "notice":"One request may cost money. Check the provider's rate before confirming. The final price may vary."});
    }
    Ok(result)
}

pub fn consume(g: &Generation, args: &Value) -> Result<(Compat, String)> {
    if args["confirm_cost"] != true || args.as_object().is_none_or(|o| o.len() != 2) {
        return Err(invalid(
            "Confirm the cost of this single request before running it.",
        ));
    }
    let id = Uuid::parse_str(required(args, "test_id")?).map_err(|_| expired())?;
    let path = managed_path(&g.runtime, "test", id)?;
    let bytes = private_files::read_private(&path, 4096).map_err(|_| expired())?;
    let ticket: Value = serde_json::from_slice(&bytes.0).map_err(|_| expired())?;
    let age = crate::time_utc::now_millis()
        .saturating_sub(ticket["created"].as_i64().ok_or_else(expired)?);
    if !(0..900000).contains(&age) {
        return Err(expired());
    }
    let (name, c) = g.config.select(Some(required(&ticket, "connection")?))?;
    let row = eligible(&c, required(&ticket, "model")?)?.ok_or_else(expired)?;
    let request = Compat::from_serde(&preview(g, &name, &c, row, id)?)?;
    if ticket["profile"] != fingerprint(&c)? || ticket["preview"] != fingerprint(&request)? {
        return Err(expired());
    }
    let identity = required(&ticket, "identity")?.to_owned();
    // Only one concurrent consumer can unlink this immutable ticket. The receipt uses its UUID too.
    fs::remove_file(path).map_err(|_| expired())?;
    Ok((request, identity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[test]
    fn packed_and_sample_cover_catalog_shapes() {
        assert_eq!(
            packed(&json!([{"id":"models/gpt-image-2"}]), "gpt-image-2"),
            Some(true)
        );
        assert_eq!(
            packed(&json!({"data":[{"model_id":"m1"}]}), "m1"),
            Some(true)
        );
        assert_eq!(packed(&json!({"models":[{"name":"m2"}]}), "m2"), Some(true));
        assert_eq!(packed(&json!(["plain"]), "plain"), Some(true));
        assert_eq!(
            packed(&json!({"data":[{"id":"other"}]}), "missing"),
            Some(false)
        );
        assert_eq!(packed(&json!({"nope":1}), "m"), None);

        for (eng, id, mode, limits) in [
            ("fal-queue", "fal-ai/flux/dev", "text-to-image", json!({})),
            ("novel-image", "nai", "text-to-image", json!({})),
            ("openai-image", "gpt", "text-to-image", json!({"step":16})),
            ("openai-image", "gpt", "text-to-image", json!({})),
            ("meta-image", "m", "text-to-image", json!({})),
            ("openai-speech", "tts", "text-to-audio", json!({})),
            (
                "gemini-image",
                "g",
                "text-to-image",
                json!({"resolutions":["1K"]}),
            ),
            ("kling", "k", "text-to-video", json!({})),
            ("higgsfield", "h", "text-to-video", json!({})),
            (
                "veo",
                "v",
                "text-to-video",
                json!({"durations":[4],"resolutions":["720p"]}),
            ),
            ("meta-video", "mv", "text-to-video", json!({})),
            ("firefly-image", "f", "text-to-image", json!({})),
            ("replicate", "r", "text-to-image", json!({})),
            ("bfl-image", "b", "text-to-image", json!({})),
            ("pixai-image", "p", "text-to-image", json!({})),
            ("uncensored-image", "u", "text-to-image", json!({})),
            ("grok-speech", "gs", "text-to-audio", json!({})),
            ("deep-image", "d", "text-to-image", json!({})),
            ("civitai", "c", "text-to-image", json!({})),
            ("openrouter-image", "o", "text-to-image", json!({})),
        ] {
            let row = Model {
                provider: "p".into(),
                id: id.into(),
                name: id.into(),
                modes: vec![mode.into()],
                engine: eng.into(),
                limits,
                note: None,
            };
            assert!(sample(&row).is_some(), "{eng}/{id}");
        }
        let img_only = Model {
            provider: "p".into(),
            id: "x".into(),
            name: "x".into(),
            modes: vec!["image-to-image".into()],
            engine: "openai-image".into(),
            limits: json!({}),
            note: None,
        };
        assert!(sample(&img_only).is_none());
    }

    #[test]
    fn eligible_checks_allow_and_deny_lists() {
        let base = crate::compat::value::json!({
            "adapter": "fal-queue",
            "configuredModels": [{"id": "fal-ai/flux/dev"}],
        });
        assert!(eligible(&base, "fal-ai/flux/dev").is_ok());
        assert!(eligible(&base, "fal-ai/other").is_err());

        let denied = crate::compat::value::json!({
            "adapter": "fal-queue",
            "configuredModels": [{"id": "fal-ai/flux/dev"}],
            "deniedModels": ["fal-ai/flux/dev"],
        });
        assert!(eligible(&denied, "fal-ai/flux/dev").is_err());

        let allowed = crate::compat::value::json!({
            "adapter": "fal-queue",
            "configuredModels": [{"id": "fal-ai/flux/dev"}],
            "allowedModels": ["fal-ai/other"],
        });
        assert!(eligible(&allowed, "fal-ai/flux/dev").is_err());
    }

    #[tokio::test]
    async fn inspect_handles_loopback_and_unknown_routes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for body in [
                json!({"system":{"os":"test"}}).to_string(),
                json!({"data":[{"id":"m1"}]}).to_string(),
                json!({"error":"boom"}).to_string(),
            ] {
                let Ok((mut s, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(body.as_bytes()).await;
            }
        });

        let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("probe-{}", Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let rt = crate::runtime_paths::RuntimePaths::new(&tmp).unwrap();
        let env = std::collections::HashMap::<String, String>::new();
        let tok = CancellationToken::new();

        // comfyui -> system_stats
        let comfy = crate::compat::value::json!({
            "adapter":"comfyui","baseUrl":base,"auth":{"type":"none"},
            "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000
        });
        let pin = snapshot_credentials(&comfy, &env, &rt).await.unwrap();
        let r = inspect(&pin, "m1", &tok).await.unwrap();
        assert_eq!(r["access"], "responded");
        assert_eq!(r["lookup"], "system_stats");

        // omniroute fal-queue -> fal/models
        let omni = crate::compat::value::json!({
            "adapter":"fal-queue","gateway":"omniroute","baseUrl":base,
            "auth":{"type":"bearer","apiKey":"k"},
            "allowLocalHttp":true,"allowInsecureLocalhost":true,"timeoutMs":5000
        });
        let pin = snapshot_credentials(&omni, &env, &rt).await.unwrap();
        let r = inspect(&pin, "m1", &tok).await.unwrap();
        assert_eq!(r["model_listed"], true);

        // error field rejected
        let r = inspect(&pin, "m1", &tok).await;
        assert!(r.is_err());

        // direct fal-queue -> unknown without network call
        let fal = crate::compat::value::json!({
            "adapter":"fal-queue","baseUrl":"https://queue.fal.run",
            "auth":{"type":"key","apiKey":"k"}
        });
        let pin = snapshot_credentials(&fal, &env, &rt).await.unwrap();
        assert_eq!(
            inspect(&pin, "m1", &tok).await.unwrap()["access"],
            "unknown"
        );

        // generator with mismatched origin -> unknown
        let generator = crate::compat::value::json!({
            "adapter":"generator","provider":"openai","baseUrl":"https://other.example",
            "auth":{"type":"bearer","apiKey":"k"}
        });
        let pin = snapshot_credentials(&generator, &env, &rt).await.unwrap();
        assert_eq!(
            inspect(&pin, "gpt-image-2", &tok).await.unwrap()["access"],
            "unknown"
        );

        server.await.unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }


    #[tokio::test]
    async fn inspect_image_gateways_use_specialty_catalogs_not_text_catalogs() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for (path, body) in [
                ("/v1/images/generations", r#"{"data":[{"id":"cx/gpt-5.6-sol-image"}]}"#),
                ("/v1/models/image", r#"{"data":[{"id":"cx/gpt-5.6-sol-image"}]}"#),
                ("/v1/models/image", r#"{"data":[]}"#),
                ("/v1/models", r#"{"data":[{"id":"gpt-5.6-sol"}]}"#),
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let size = socket.read(&mut buf).await.unwrap();
                let request = String::from_utf8_lossy(&buf[..size]);
                assert_eq!(request.lines().next(), Some(format!("GET {path} HTTP/1.1").as_str()));
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("gateway-probe-{}", Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let rt = crate::runtime_paths::RuntimePaths::new(&tmp).unwrap();
        let env = std::collections::HashMap::<String, String>::new();
        let tok = CancellationToken::new();
        for (gateway, model, listed) in [
            (Some("omniroute"), "cx/gpt-5.6-sol-image", true),
            (Some("9router"), "cx/gpt-5.6-sol-image", true),
            (Some("9router"), "gpt-5.6-sol", false),
            (None, "gpt-5.6-sol", true),
        ] {
            let mut connection = crate::compat::value::json!({
                "adapter":"openai-images","baseUrl":base,
                "auth":{"type":"none"},"allowLocalHttp":true,
                "allowInsecureLocalhost":true,"timeoutMs":5000
            });
            if let Some(gateway) = gateway {
                connection["gateway"] = crate::compat::value::json!(gateway);
            }
            let pin = snapshot_credentials(&connection, &env, &rt).await.unwrap();
            let result = inspect(&pin, model, &tok).await.unwrap();
            assert_eq!(result["model_listed"], listed);
            assert_eq!(result["generation_verified"], false);
        }
        server.await.unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn check_setup_required_and_consume_guards() {
        let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("probe-c-{}", Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let rt = crate::runtime_paths::RuntimePaths::new(&tmp).unwrap();
        let file = crate::config::managed::initialize(&tmp).unwrap();
        let _ = file;
        let change = json!({
            "action": "save",
            "connection": "oa",
            "provider": "openai",
            "models": ["gpt-image-2"],
            "default": true,
        });
        let rev = crate::config::managed::change(&tmp, &change, None, None).unwrap();
        crate::config::managed::change(&tmp, &change, rev["revision"].as_str(), None).unwrap();
        let cfg = crate::config::load_config(&[], &std::collections::HashMap::new(), &tmp).unwrap();
        let state = tmp.join("state");
        fs::create_dir_all(&state).unwrap();
        let store = std::sync::Arc::new(std::sync::Mutex::new(
            crate::jobs::Store::open(&state).unwrap(),
        ));
        let gen_ctx = Generation {
            config: std::sync::Arc::new(cfg),
            store,
            logger: std::sync::Arc::new(crate::logging::Logger::new(&tmp.join("logs"), "INFO")),
            runtime: rt,
            env: crate::config::Environment::from(std::collections::HashMap::new()),
            active: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        };
        let tok = CancellationToken::new();
        let res = check(
            &gen_ctx,
            &json!({"connection":"oa","model":"gpt-image-2"}),
            &tok,
        )
        .await
        .unwrap();
        assert_eq!(res["probe"]["access"], "setup_required");
        assert!(consume(&gen_ctx, &json!({"confirm_cost":false,"test_id":"x"})).is_err());
        assert!(
            consume(
                &gen_ctx,
                &json!({"confirm_cost":true,"test_id":"x","extra":1})
            )
            .is_err()
        );
        assert!(
            consume(
                &gen_ctx,
                &json!({"confirm_cost":true,"test_id":"not-a-uuid"})
            )
            .is_err()
        );
        assert!(
            consume(
                &gen_ctx,
                &json!({"confirm_cost":true,"test_id":Uuid::new_v4()})
            )
            .is_err()
        );
        assert!(
            eligible(
                &crate::compat::value::json!({"adapter":"generator","provider":"openai","configuredModels":[{"id":"other"}]}),
                "gpt-image-2"
            )
            .is_err()
        );
        assert!(
            eligible(
                &crate::compat::value::json!({"adapter":"generator","provider":"openai","configuredModels":[{"id":"gpt-image-2"}],"allowedModels":["other"]}),
                "gpt-image-2"
            )
            .is_err()
        );
        assert!(
            eligible(
                &crate::compat::value::json!({"adapter":"generator","provider":"openai","configuredModels":[{"id":"gpt-image-2"}],"deniedModels":["gpt-image-2"]}),
                "gpt-image-2"
            )
            .is_err()
        );
        assert!(
            eligible(
                &crate::compat::value::json!({"adapter":"fal-queue","configuredModels":[{"id":"fal-ai/flux/dev"}]}),
                "fal-ai/flux/dev"
            )
            .is_ok()
        );
        assert_eq!(expired().code, "permission_denied");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn eligible_fallback_and_packed_and_sample_branches() {
        let default_only = crate::compat::value::json!({
            "adapter": "openai-images",
            "defaultModel": "image",
        });
        assert!(eligible(&default_only, "image").is_ok());
        assert!(eligible(&default_only, "other").is_err());

        let override_only = crate::compat::value::json!({
            "adapter": "openai-images",
            "modelOverrides": { "custom-img": { "modes": ["text-to-image"] } },
        });
        assert!(eligible(&override_only, "custom-img").is_ok());
        assert!(eligible(&override_only, "missing").is_err());

        assert_eq!(packed(&json!(["m1", "m2"]), "m2"), Some(true));
        assert_eq!(
            packed(&json!({"data": [{"model_id": "m3"}]}), "m3"),
            Some(true)
        );
        assert_eq!(
            packed(&json!({"models": [{"name": "m4"}]}), "m4"),
            Some(true)
        );
        assert_eq!(
            packed(&json!({"data": [{"id": "m1"}]}), "nope"),
            Some(false)
        );
        assert_eq!(packed(&json!({"other": []}), "m1"), None);

        let cat = catalog::get().unwrap();
        if let Ok(flux) = cat.model("fal", "fal-ai/flux/dev") {
            let s = sample(flux).unwrap();
            assert_eq!(s.0, "text-to-image");
        }
        if let Ok(gpt) = cat.model("openai", "gpt-image-2") {
            assert!(sample(gpt).is_some());
        }
        let fake = Model {
            provider: "openai".into(),
            id: "fake-step".into(),
            name: "Fake".into(),
            modes: vec!["text-to-image".into()],
            engine: "openai-image".into(),
            limits: json!({"step": 16, "sizes": ["1024x1024"], "formats": ["png"]}),
            note: None,
        };
        let _ = sample(&fake);
        let gemini_fake = Model {
            provider: "google".into(),
            id: "fake-gem".into(),
            name: "Fake".into(),
            modes: vec!["text-to-image".into()],
            engine: "gemini-image".into(),
            limits: json!({"resolutions": ["1K", "2K"]}),
            note: None,
        };
        assert!(sample(&gemini_fake).is_some());
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod extra_tests;
