//! JSON API handlers for providers, models catalog, connections, and Google Flow actions.
use super::{Result, Studio, icons, invalid};
use crate::{
    compat::value::json as compat_json,
    config::managed,
    error::NumeraError,
    router::{catalog, typed},
    services::gflow,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

// Keep the selected provider identity for validation, but resolve its displayed
// brand using the configured endpoint instead of mistaking a wire protocol for
// a provider. Do not expose private base URLs in Studio response metadata.
fn studio_identity(provider: &str, adapter: &str, base_url: &str) -> (String, String) {
    use crate::router::brand;
    let explicit = provider.trim();
    let adapter = adapter.trim();
    let resolved = brand::resolve_serving_provider(explicit, adapter, base_url, "");
    let pid = if !explicit.is_empty() {
        explicit.to_owned()
    } else if resolved != "generic" || !base_url.trim().is_empty() {
        resolved.clone()
    } else {
        match adapter {
            "openai-responses" => "openai",
            "google-gemini" => "google",
            "" => "generic",
            other => other,
        }
        .to_owned()
    };
    let icon_id = if explicit.eq_ignore_ascii_case("custom") {
        resolved
    } else {
        icons::canonical_id(&pid).to_owned()
    };
    (pid, icon_id)
}

pub(super) fn enrich_connection(c: &mut Value, base_url: &str) {
    let (pid, icon_id) = studio_identity(
        c["provider"].as_str().unwrap_or(""),
        c["adapter"].as_str().unwrap_or(""),
        base_url,
    );
    c["provider"] = json!(pid);
    c["icon"] = icons::icon_meta(&icon_id);
}

pub(super) fn configured_models(
    c: &crate::compat::value::Value,
    provider: &str,
    mode: Option<&str>,
) -> Vec<Value> {
    use crate::router::{probe, wire};
    let (_, icon_id) = studio_identity(
        c["provider"].as_str().unwrap_or(""),
        c["adapter"].as_str().unwrap_or(""),
        c["baseUrl"].as_str().unwrap_or(""),
    );
    crate::error::array(&c["configuredModels"])
        .iter()
        .filter_map(|entry| {
            let id = entry["id"].as_str()?;
            let row = probe::eligible(c, id).ok()?;
            let declared = crate::config::media::declaration(c, &id.into())?;
            let modes: Vec<_> = crate::error::array(&declared["modes"])
                .iter()
                .filter_map(|v| v.as_str())
                .filter(|m| row.is_none_or(|r| r.require(m).is_ok()))
                .collect();
            if modes.is_empty() || mode.is_some_and(|m| !modes.contains(&m)) {
                return None;
            }
            Some(json!({
                "provider":provider,"id":id,"name":row.map_or(id,|r|r.name.as_str()),"modes":modes,
                "engine":row.map(|r|r.engine.as_str()).or_else(||c["adapter"].as_str()),
                "availability":row.map_or("configured",|r|r.availability()),
                "prompt_rule":format!("{:?}",wire::prompt_rule(row)).to_ascii_lowercase(),
                "controls":row.map(wire::controls).unwrap_or_default(),
                "required":row.and_then(|r|r.limits.get("required")),
                "bindings":row.and_then(|r|r.limits.get("bindings")),
                "public_urls":row.is_some_and(|r|r.limits["public_urls"]==true),
                "parameters":row.map(wire::control_specs),
                "icon":icons::icon_meta(&icon_id),
            }))
        })
        .collect()
}

fn category_for_provider(p: &catalog::Provider) -> &'static str {
    if p.id == "flow" {
        "CLI / Browser"
    } else if p.id == "comfyui" {
        "Local workflow"
    } else if p.credential.is_some() {
        "API"
    } else {
        "Discovery"
    }
}

fn summary_json(s: &catalog::ProviderSummary, api_count: usize) -> Value {
    let modalities: Vec<&String> = s.outputs.iter().collect();
    json!({
        "total": s.model_count,
        "api": api_count,
        "max_tier": s.max_tier,
        "modalities": modalities,
        "has_api": s.has_api,
        "has_local": s.has_local,
        "has_cookie": s.has_cookie,
    })
}

struct CachedProvider {
    id: String,
    id_lower: String,
    name_lower: String,
    category_lower: String,
    base: Value,
}

fn cached_providers() -> Result<&'static [CachedProvider]> {
    static CACHE: std::sync::OnceLock<Vec<CachedProvider>> = std::sync::OnceLock::new();
    if let Some(items) = CACHE.get() {
        return Ok(items);
    }
    let cat = catalog::get()?;
    let built: Vec<CachedProvider> = cat
        .providers
        .iter()
        .map(|p| {
            let summary = cat.summary(&p.id);
            let category = category_for_provider(p);
            let modalities: Vec<String> = summary
                .map(|s| s.outputs.iter().cloned().collect())
                .unwrap_or_default();
            let api_models = cat
                .group(&p.id)
                .filter(|m| m.availability() == "api")
                .count();
            let base = json!({
                "id": p.id,
                "name": p.name,
                "category": category,
                "docs": p.docs,
                "website": p.docs,
                "icon": icons::icon_meta(&p.id),
                "total_models": summary.map_or(0, |s| s.model_count),
                "api_models": api_models,
                "max_tier": summary.and_then(|s| s.max_tier.clone()),
                "modalities": modalities,
                "auth_kinds": p.credential.as_slice(),
            });
            CachedProvider {
                id: p.id.clone(),
                id_lower: p.id.to_ascii_lowercase(),
                name_lower: p.name.to_ascii_lowercase(),
                category_lower: category.to_ascii_lowercase(),
                base,
            }
        })
        .collect();
    let _ = CACHE.set(built);
    Ok(CACHE.get().map(Vec::as_slice).unwrap_or(&[]))
}

impl Studio {
    pub(super) async fn api_providers(&self, params: &BTreeMap<String, String>) -> Result<Value> {
        let providers = cached_providers()?;
        let q = params
            .get("q")
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let filter_q = if q.chars().count() >= 2 {
            q.as_str()
        } else {
            ""
        };
        let conns_val = self
            .app
            .call("list_connections", compat_json!({}), &self.app.stop)
            .await
            .ok()
            .and_then(|v| typed(&v).ok())
            .unwrap_or_else(|| json!({"connections": []}));
        let mut conn_counts: BTreeMap<&str, usize> = BTreeMap::new();
        if let Some(arr) = conns_val["connections"].as_array() {
            for c in arr {
                if let Some(pid) = c["provider"].as_str() {
                    *conn_counts.entry(pid).or_insert(0) += 1;
                }
            }
        }
        let mut items = Vec::with_capacity(providers.len());
        for p in providers {
            if !filter_q.is_empty()
                && !p.name_lower.contains(filter_q)
                && !p.id_lower.contains(filter_q)
                && !p.category_lower.contains(filter_q)
            {
                continue;
            }
            let mut row = p.base.clone();
            row["connection_count"] = json!(conn_counts.get(p.id.as_str()).copied().unwrap_or(0));
            items.push(row);
        }
        Ok(json!({ "providers": items, "total": items.len() }))
    }

    pub(super) async fn api_provider_detail(&self, id: &str) -> Result<Value> {
        let cat = catalog::get()?;
        let p = cat.provider(id)?;
        let summary = cat.summary(&p.id);
        let models: Vec<Value> = cat
            .group(&p.id)
            .map(|m| {
                json!({
                    "id": m.id,
                    "name": m.name,
                    "modes": m.modes,
                    "engine": m.engine,
                    "availability": m.availability(),
                    "unit_usd": m.limits["unit_usd"],
                    "note": m.note,
                    "prompt_rule": format!("{:?}", crate::router::wire::prompt_rule(Some(m))).to_lowercase(),
                })
            })
            .collect();
        let conns_val = self
            .app
            .call("list_connections", compat_json!({}), &self.app.stop)
            .await
            .ok()
            .and_then(|v| typed(&v).ok())
            .unwrap_or_else(|| json!({"connections": []}));
        let conns: Vec<Value> = conns_val["connections"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|c| c["provider"].as_str() == Some(id))
            .collect();
        let gflow_status = if id == "flow" {
            let snap = self.app.current()?;
            Some(self.local_or_cached_gflow_status(&snap.runtime.root).await)
        } else {
            None
        };
        Ok(json!({
            "provider": {
                "id": p.id,
                "name": p.name,
                "category": category_for_provider(p),
                "docs": p.docs,
                "website": p.docs,
                "base_url": p.base,
                "auth_kinds": p.credential.as_slice(),
                "icon": icons::icon_meta(&p.id),
                "summary": summary.map(|s|summary_json(s,models.iter().filter(|m|m["availability"]=="api").count())),
            },
            "models": models,
            "connections": conns,
            "gflow": gflow_status,
        }))
    }

    pub(super) async fn api_models(&self, params: &BTreeMap<String, String>) -> Result<Value> {
        let cat = catalog::get()?;
        if let Some(name) = params.get("connection") {
            let (_, c) = self.app.current()?.config.select(Some(name))?;
            let mut meta =
                json!({"provider":c["provider"].as_str(),"adapter":c["adapter"].as_str()});
            enrich_connection(&mut meta, c["baseUrl"].as_str().unwrap_or(""));
            let models = configured_models(
                &c,
                meta["provider"].as_str().unwrap_or("generic"),
                params
                    .get("mode")
                    .map(String::as_str)
                    .filter(|s| !s.is_empty()),
            );
            return Ok(json!({"total":models.len(),"models":models}));
        }
        let mut args = json!({
            "offset": params.get("offset").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0),
            "limit": params.get("limit").and_then(|v| v.parse::<u64>().ok()).unwrap_or(100).clamp(1, 100),
            "sort": params.get("sort").map(String::as_str).unwrap_or("provider_asc"),
            "available_only": params.get("available_only").map(String::as_str) == Some("true"),
        });
        for key in ["provider", "mode", "model", "query"] {
            if let Some(v) = params.get(key).filter(|s| !s.trim().is_empty()) {
                args[key] = json!(v.trim());
            }
        }
        let mut res = cat.list(&args)?;
        if let Some(arr) = res["models"].as_array_mut() {
            for m in arr {
                if let Some(pid) = m["provider"].as_str().map(str::to_owned) {
                    m["icon"] = icons::icon_meta(&pid);
                    m["unit_usd"] = m["limits"]["unit_usd"].clone();
                }
            }
        }
        Ok(res)
    }

    pub(super) async fn api_models_test(&self, body: &Value) -> Result<Value> {
        let connection = body["connection"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| invalid("Select a connection to test."))?;
        let model = body["model"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| invalid("Select a model to test."))?;
        let res = self
            .app
            .call(
                "check_route",
                compat_json!({ "connection": connection, "model": model }),
                &self.app.stop,
            )
            .await?;
        typed(&res)
    }

    pub(super) async fn api_connections(&self) -> Result<Value> {
        let snap = self.app.current()?;
        let res = self
            .app
            .call_snapshot(
                snap.clone(),
                "list_connections",
                compat_json!({}),
                &self.app.stop,
            )
            .await?;
        let mut v = typed(&res)?;
        if let Some(arr) = v["connections"].as_array_mut() {
            for c in arr {
                let selected = c["name"]
                    .as_str()
                    .and_then(|name| snap.config.select(Some(name)).ok());
                enrich_connection(
                    c,
                    selected
                        .as_ref()
                        .and_then(|(_, cfg)| cfg["baseUrl"].as_str())
                        .unwrap_or(""),
                );
                if let Some((_, cfg)) = selected {
                    let routes =
                        configured_models(&cfg, c["provider"].as_str().unwrap_or("generic"), None);
                    c["routes"] = Value::Object(
                        routes
                            .into_iter()
                            .filter_map(|r| {
                                Some((r["id"].as_str()?.to_owned(), r["modes"].clone()))
                            })
                            .collect(),
                    );
                }
            }
        }
        Ok(v)
    }

    pub(super) async fn api_connections_save(&self, body: &Value) -> Result<Value> {
        let snap = self.app.current()?;
        let raw_action = body["action"].as_str().unwrap_or("save");
        let action = match raw_action {
            "upsert" => "save",
            "delete" => "remove",
            other => other,
        };
        let name = body["name"]
            .as_str()
            .or_else(|| body["connection"].as_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        if name.is_empty() {
            return Err(invalid("Enter a connection name."));
        }
        let secret = body["api_key"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| crate::devtools::private_files::Secret(s.as_bytes().to_vec()));
        let mut payload = json!({
            "action": action,
            "connection": name,
        });
        for key in [
            "provider",
            "base_url",
            "models",
            "default",
            "enabled",
            "adapter",
            "project_id",
            "location",
            "client_id",
            "workflow",
            "edit",
            "proxy",
            "display_name",
            "prefix",
            "compatible_type",
            "icon_url",
        ] {
            if let Some(v) = body.get(key).filter(|x| !x.is_null()) {
                payload[key] = v.clone();
            }
        }
        if action == "save"
            && payload.get("models").is_none()
            && snap.config.value["connections"]
                .get(name.as_str())
                .is_none()
            && let Some(pid) = payload["provider"].as_str()
            && let Ok(cat) = catalog::get()
        {
            let defaults: Vec<String> = cat
                .group(pid)
                .filter(|m| {
                    matches!(
                        m.availability(),
                        "api" | "gflow" | "local_workflow" | "cookie"
                    )
                })
                .map(|m| m.id.clone())
                .collect();
            if !defaults.is_empty() {
                payload["models"] = json!(defaults);
            }
        }
        let res = match body["revision"].as_str() {
            Some(rev) => managed::change(&snap.runtime.root, &payload, Some(rev), secret)?,
            None => {
                let review = managed::change(&snap.runtime.root, &payload, None, None)?;
                if review["saved"] == false
                    && let Some(rev) = review["revision"].as_str()
                {
                    managed::change(&snap.runtime.root, &payload, Some(rev), secret)?
                } else {
                    review
                }
            }
        };
        Ok(res)
    }

    pub(super) async fn api_flow_action(&self, body: &Value) -> Result<Value> {
        let snap = self.app.current()?;
        let root = snap.runtime.root.clone();
        let action = body["action"].as_str().unwrap_or("check");
        match action {
            "check" => {
                let st = gflow::status(&root, true).await;
                self.store_gflow_status(st.clone());
                Ok(json!({ "action": "check", "gflow": st }))
            }
            "install" => {
                let res = gflow::install_or_update(&root, false).await?;
                let st = gflow::status(&root, false).await;
                self.store_gflow_status(st.clone());
                Ok(json!({ "action": "install", "result": res, "gflow": st }))
            }
            "update" => {
                let res = gflow::install_or_update(&root, true).await?;
                let st = gflow::status(&root, false).await;
                self.store_gflow_status(st.clone());
                Ok(json!({ "action": "update", "result": res, "gflow": st }))
            }
            "login" => {
                let browser = gflow::normalize_login_browser(body["browser"].as_str());
                let browser_owned = browser.to_owned();
                let login_res =
                    tokio::task::spawn_blocking(move || gflow::run_login_browser(&browser_owned))
                        .await
                        .map_err(|_| NumeraError::runtime())??;
                let st = gflow::status(&root, false).await;
                self.store_gflow_status(st.clone());
                Ok(
                    json!({ "action": "login", "browser": browser, "result": login_res, "gflow": st }),
                )
            }
            _ => Err(invalid(
                "Choose check, install, update, or login for Google Flow.",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_category_summary_and_cache_cover_all_branches() {
        let cat = catalog::get().unwrap();
        assert_eq!(
            category_for_provider(cat.provider("flow").unwrap()),
            "CLI / Browser"
        );
        assert_eq!(
            category_for_provider(cat.provider("comfyui").unwrap()),
            "Local workflow"
        );
        assert_eq!(
            category_for_provider(cat.provider("openai").unwrap()),
            "API"
        );
        let items = cached_providers().unwrap();
        assert!(items.len() >= 20);
        assert!(items.iter().any(|p| p.id == "flow"));
        if let Some(s) = cat.summary("openai") {
            let j = summary_json(s, 9);
            assert_eq!(j["api"], 9);
            assert!(j["total"].as_u64().unwrap() > 0);
        }
    }

    #[test]
    fn enrich_connection_normalizes_missing_provider_by_adapter() {
        for (adapter, provider, expected) in [
            ("fal-queue", None, "fal"),
            ("comfyui", None, "comfyui"),
            ("openai-images", None, "openai"),
            ("openai-responses", None, "openai"),
            ("google-gemini", None, "google"),
            ("custom-adapter", None, "custom-adapter"),
            ("", None, "generic"),
            ("fal-queue", Some("fal"), "fal"),
            ("generator", Some("google"), "google"),
        ] {
            let mut c = json!({ "adapter": adapter });
            if let Some(p) = provider {
                c["provider"] = json!(p);
            }
            enrich_connection(&mut c, "");
            assert_eq!(c["provider"], expected);
            assert!(c["icon"].is_object());
        }
    }
    #[test]
    fn studio_brand_uses_endpoint_for_unbranded_compatible_connections() {
        for adapter in ["openai-images", "openai-responses"] {
            for (provider, base, expected_provider, expected_icon) in [
                ("", "https://example.org/v1", "generic", "generic"),
                ("", "https://api.openai.com.example.org/v1", "generic", "generic"),
                ("", "https://api.openai.com/v1", "openai", "openai"),
                ("", "https://openrouter.ai/api/v1", "openrouter", "openrouter"),
                ("custom", "https://example.org/v1", "custom", "generic"),
                ("custom", "https://openrouter.ai/api/v1", "custom", "openrouter"),
                ("openai", "https://example.org/v1", "openai", "openai"),
            ] {
                let mut metadata = json!({"provider": provider, "adapter": adapter});
                enrich_connection(&mut metadata, base);
                assert_eq!(metadata["provider"], expected_provider);
                assert_eq!(metadata["icon"]["provider_id"], expected_icon);
                assert!(metadata.get("baseUrl").is_none());
            }
        }
    }

}
