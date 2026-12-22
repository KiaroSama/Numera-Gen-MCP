use crate::compat::value::{JsString, Value, json};
use crate::{
    capabilities,
    config::{Config, EnvironmentSource, snapshot_credentials},
    dimensions,
    error::{NumeraError, Result, array, object},
    http::api::{self, Body},
    runtime_paths::RuntimePaths,
};
use reqwest::Method;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

pub fn prefix(c: &Value) -> &'static str {
    if c["gateway"] == "omniroute" {
        return "/v1";
    }
    match c["adapter"].as_str().unwrap_or("") {
        "comfyui" | "fal-queue" => "",
        "gemini" | "gemini-interactions" => "/v1beta",
        "openrouter-images" => "/api/v1",
        _ => "/v1",
    }
}
fn time() -> String {
    crate::time_utc::rfc3339_millis()
}
#[derive(Default)]
pub struct Discovery {
    cache: std::sync::Mutex<HashMap<String, (Instant, Value)>>,
}

impl Discovery {
    pub async fn list(
        &mut self,
        config: &Config,
        runtime: &RuntimePaths,
        env: &impl EnvironmentSource,
        name: Option<&str>,
        refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        self.list_shared(config, runtime, env, name, refresh, cancel)
            .await
    }

    pub async fn list_shared(
        &self,
        config: &Config,
        runtime: &RuntimePaths,
        env: &impl EnvironmentSource,
        name: Option<&str>,
        refresh: bool,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let (id, c) = config.select(name)?;
        let old = self
            .cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&id).cloned());
        if !refresh
            && let Some((until, catalog)) =
                old.as_ref().filter(|(until, _)| *until > Instant::now())
        {
            let _ = until;
            let mut catalog = catalog.clone();
            catalog["cached"] = json!(true);
            return Ok(catalog);
        }
        let configured = array(&c["configuredModels"])
            .iter()
            .map(|model| {
                let mut item = json!({"id":model["id"],"name":model["name"],"configured":true,
                    "metadata":{"source":"configured","account_availability":"unknown","generation_verified":false}});
                if let Some(declaration) = model["id"]
                    .as_js_string()
                    .and_then(|id| crate::config::media::declaration(&c, id))
                {
                    item["output_types"] = declaration["outputTypes"].clone();
                    item["modes"] = declaration["modes"].clone();
                }
                item
            })
            .collect::<Vec<_>>();
        if c["adapter"] == "generator" {
            return Ok(
                json!({"models":configured,"complete":true,"warnings":["These are your enabled models. Run check_route to check access without submitting a job."],"cached":false,"checked_at":time()}),
            );
        }
        if c["adapter"] == "fal-queue" {
            return Ok(
                json!({"models":configured,"complete":true,"warnings":["Configured fal endpoints only; provider discovery and account availability are not verified."],"cached":false,"checked_at":time()}),
            );
        }
        if !refresh && !configured.is_empty() {
            return Ok(
                json!({"models":configured,"complete":true,"warnings":["Configured model list only; provider availability is unverified. Use refresh for provider discovery."],"cached":false,"checked_at":time()}),
            );
        }
        let mut result = json!({"models":configured,"complete":true,"warnings":[],"cached":false,"checked_at":time()});
        let route = if c["gateway"] == "omniroute" {
            "images/generations"
        } else if c["gateway"] == "9router" {
            "models/image"
        } else if c["adapter"] == "openrouter-images" {
            "images/models"
        } else if c["adapter"] == "comfyui" {
            "object_info"
        } else {
            "models"
        };
        let mut operation = route.to_owned();
        let mut cursor: Option<JsString> = None;
        let mut seen = HashSet::new();
        let action=async {
            let pinned=snapshot_credentials(&c,env,runtime).await?;
            let headers=pinned.headers();
            let mut model_indices: HashMap<JsString, usize> = result["models"]
                .as_array()
                .map(|models| {
                    models
                        .iter()
                        .enumerate()
                        .filter_map(|(i, m)| {
                            m["id"].as_js_string().map(|id| (id.clone(), i))
                        })
                        .collect()
                })
                .unwrap_or_default();
            for page in 0..20 {
                let mut query=json!({});
                if let Some(cursor)=&cursor {query[if c["adapter"].as_str().is_some_and(|s|s.starts_with("gemini")){"pageToken"}else{"after"}]=json!(cursor);}
                if c["gateway"]=="omniroute" && operation=="models" {query["limit"]=json!("100");}
                let value=api::json_with_proxy(
                    pinned.value(),
                    &headers,
                    pinned.proxy_auth(),
                    api::Operation {
                        operation: &operation,
                        prefix: prefix(&c),
                        method: Method::GET,
                        body: Body::Empty,
                        query: Some(&query),
                    },
                    cancel,
                ).await?;
                object(&value)?;
                if c["adapter"]=="comfyui" {
                    let mut models=Vec::new();for (id,value) in object(&value)?{object(value)?;models.push(json!({"id":id,"metadata":value}));}
                    result["models"]=json!(models);break;
                }
                for item in array(value.get("data").filter(|v|!v.is_null()).unwrap_or(&value["models"])) {
                    object(item)?;
                    let Some(model)=item["id"].as_js_string().or_else(||item["name"].as_js_string()) else {continue;};
                    if model.is_empty() || (c["gateway"]=="omniroute" && operation=="models" && item["type"]!="image"){continue;}
                    let models=result["models"].as_array_mut().ok_or_else(NumeraError::runtime)?;
                    if let Some(&idx) = model_indices.get(model) {
                        models[idx]["metadata"]["advertised"] = item.clone();
                    } else {
                        model_indices.insert(model.clone(), models.len());
                        models.push(json!({"id":model,"metadata":item}));
                    }
                }
                if c["gateway"]=="omniroute" && operation==route {
                    operation="models".into();result["warnings"].as_array_mut().ok_or_else(NumeraError::runtime)?.push(json!("Image specialty catalog does not preserve pagination; explicitly supplementing with paginated unified image entries."));continue;
                }
                let next=value.get("nextPageToken").filter(|v|!v.is_null()).or_else(||value.get("next_page_token").filter(|v|!v.is_null())).or_else(||if value["has_more"]==true{value.get("last_id")}else{None});
                let Some(next)=next.filter(|v|!v.is_null() && **v!=false && **v!="") else {break;};
                let token=next.as_js_string().cloned().unwrap_or_else(||next.to_string().into());
                if !seen.insert(token.clone()){result["complete"]=json!(false);result["warnings"].as_array_mut().ok_or_else(NumeraError::runtime)?.push(json!("Repeated catalog cursor."));break;}
                cursor=Some(token);
                if c["adapter"].as_str().is_some_and(|s|s.starts_with("gemini")){operation=c["paths"]["models"].as_str().unwrap_or("models").into();}
                if page==19 {result["complete"]=json!(false);result["warnings"].as_array_mut().ok_or_else(NumeraError::runtime)?.push(json!("Catalog page limit reached."));}
            }
            Ok::<(),NumeraError>(())
        }.await;
        let succeeded = action.is_ok();
        if let Err(error) = action {
            result["complete"] = json!(false);
            result["warnings"]
                .as_array_mut()
                .ok_or_else(NumeraError::runtime)?
                .push(json!(error));
            if let Some((_, old)) = old {
                result["models"] = old["models"].clone();
                result["warnings"]
                    .as_array_mut()
                    .ok_or_else(NumeraError::runtime)?
                    .push(json!("Using stale catalog; availability is unknown."));
            }
        }
        if succeeded
            && !cancel.is_cancelled()
            && let Ok(mut cache) = self.cache.lock()
        {
            cache.insert(
                id,
                (Instant::now() + Duration::from_secs(60), result.clone()),
            );
        }
        Ok(result)
    }

    pub async fn model(
        config: &Config,
        runtime: &RuntimePaths,
        env: &impl EnvironmentSource,
        name: Option<&str>,
        model: &JsString,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let (id, c) = config.select_for_model(name, Some(&Value::from(model.clone())))?;
        if c["adapter"] == "generator" {
            let route = super::provider::lookup(&c, model.checked_str()?)?;
            let provider = crate::router::catalog::get()?.provider(&route.provider)?;
            let mut cap = Value::from_serde(&route.info())?;
            cap["connection"] = json!(id);
            cap["model_id"] = json!(model);
            cap["display_name"] = json!(route.name);
            cap["output_types"] = json!(route.outputs());
            cap["controls"] = json!(crate::router::wire::controls(route));
            cap["dimensions"] = json!({"documented_limits":cap["limits"],"safety_max_pixels":config.value["files"]["maxPixels"]});
            cap["evidence"] = json!({"documentation":provider.docs,"checked":crate::router::catalog::CHECKED,"account_availability":"unknown","generation_verified":false});
            return Ok(cap);
        }
        let mut cap = capabilities::capabilities(&c, model);
        let mut advertised = Value::Null;
        if (c["gateway"] == "9router" || c["adapter"] == "openrouter-images")
            && let Ok(pinned) = snapshot_credentials(&c, env, runtime).await
        {
            let operation = if c["gateway"] == "9router" {
                "models/info".into()
            } else {
                format!(
                    "images/models/{}/endpoints",
                    model
                        .checked_str()?
                        .split('/')
                        .map(crate::adapters::encode_component)
                        .collect::<Vec<_>>()
                        .join("/")
                )
            };
            let query = (c["gateway"] == "9router").then(|| json!({"id":model}));
            if let Ok(value) = api::json_with_proxy(
                pinned.value(),
                &pinned.headers(),
                pinned.proxy_auth(),
                api::Operation {
                    operation: &operation,
                    prefix: if c["gateway"] == "9router" {
                        "/v1"
                    } else {
                        "/api/v1"
                    },
                    method: Method::GET,
                    body: Body::Empty,
                    query: query.as_ref(),
                },
                cancel,
            )
            .await
            {
                advertised = value;
            }
        }
        let dimensions = if c["adapter"] != "fal-queue"
            && crate::config::media::has_image_output(&c, model)
        {
            let mut dimensions = dimensions::image_dimensions(
                &c,
                model,
                config.value["files"]["maxPixels"]
                    .as_u64()
                    .unwrap_or(64000000),
            );
            dimensions["documented_limits"] = dimensions::evidence(&c, model);
            dimensions["guidance"] = json!(
                "Inspect documented model limits before generation. Route safety max_pixels is not a model maximum; verify original returned dimensions and do not infer account entitlement."
            );
            Some(dimensions)
        } else {
            None
        };
        cap["connection"] = json!(id);
        cap["model_id"] = json!(model);
        cap["display_name"] = array(&c["configuredModels"])
            .iter()
            .find(|m| m["id"] == model)
            .map_or(Value::Null, |m| m["name"].clone());
        if let Some(dimensions) = dimensions {
            cap["dimensions"] = dimensions;
        }
        cap["advertised"] = advertised;
        Ok(cap)
    }
}
