use crate::{
    compat::{
        canonical_json::fingerprint,
        value::{JsString, Value, json},
    },
    config::{Config, ConfigReload, snapshot_credentials},
    error::{NumeraError, Result},
    files::{images, output},
    jobs::Store,
    logging::Logger,
    runtime_paths::RuntimePaths,
    services::{
        discovery::Discovery,
        finalization::{SharedStore, locked},
        generation::Generation,
        health,
        identity::connection_identity,
        jobs,
    },
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};
use tokio_util::sync::CancellationToken;

struct Snapshots {
    reload: Option<ConfigReload>,
    generations: Vec<Arc<Generation>>,
    current: Arc<Generation>,
    owners: HashMap<String, Arc<Generation>>,
    discoveries: HashMap<u64, Arc<Discovery>>,
    generation_ids: HashMap<usize, u64>,
    next_id: u64,
}
pub struct Application {
    snapshots: Mutex<Snapshots>,
    pub store: SharedStore,
    pub logger: Arc<Logger>,
    pub stop: CancellationToken,
}
impl Application {
    pub fn new(
        config: Config,
        reload: Option<ConfigReload>,
        logger: Arc<Logger>,
        runtime: RuntimePaths,
        env: HashMap<String, String>,
        stop: CancellationToken,
    ) -> Result<Self> {
        crate::router::storage::auto(&runtime);
        let store = Arc::new(Mutex::new(Store::open(std::path::Path::new(
            config.value["stateDir"]
                .as_str()
                .ok_or_else(NumeraError::runtime)?,
        ))?));
        let generation = Arc::new(Generation {
            config: Arc::new(config),
            store: store.clone(),
            logger: logger.clone(),
            runtime,
            env: env.into(),
            active: Arc::new(Mutex::new(HashMap::new())),
        });
        let initial_ptr = Arc::as_ptr(&generation) as usize;
        Ok(Self {
            snapshots: Mutex::new(Snapshots {
                reload,
                generations: vec![generation.clone()],
                current: generation,
                owners: HashMap::new(),
                discoveries: HashMap::from([(1, Arc::new(Discovery::default()))]),
                generation_ids: HashMap::from([(initial_ptr, 1)]),
                next_id: 2,
            }),
            store,
            logger,
            stop,
        })
    }
    pub fn current(&self) -> Result<Arc<Generation>> {
        let mut snapshots = self.snapshots.lock().map_err(|_| NumeraError::runtime())?;
        if let Some(reload) = snapshots.reload.as_mut() {
            let config = reload.refresh(&self.logger, |_| true)?;
            if !Arc::ptr_eq(&config, &snapshots.current.config)
                && fingerprint(&config.value)? != fingerprint(&snapshots.current.config.value)?
            {
                let old = &snapshots.current;
                let generation = Arc::new(Generation {
                    config,
                    store: self.store.clone(),
                    logger: self.logger.clone(),
                    runtime: old.runtime.clone(),
                    env: old.env.clone(),
                    active: Arc::new(Mutex::new(HashMap::new())),
                });
                let id = snapshots.next_id;
                snapshots.next_id = snapshots.next_id.saturating_add(1);
                snapshots
                    .generation_ids
                    .insert(Arc::as_ptr(&generation) as usize, id);
                snapshots
                    .discoveries
                    .insert(id, Arc::new(Discovery::default()));
                snapshots.generations.push(generation.clone());
                snapshots.current = generation;
            }
            if snapshots.generations.len() >= 64 {
                let current = snapshots.current.clone();
                snapshots.generations.retain(|g| {
                    Arc::ptr_eq(g, &current)
                        || Arc::strong_count(g) > 1
                        || g.active.lock().is_ok_and(|a| !a.is_empty())
                });
                let live_ptrs: HashSet<usize> = snapshots
                    .generations
                    .iter()
                    .map(|g| Arc::as_ptr(g) as usize)
                    .collect();
                snapshots
                    .generation_ids
                    .retain(|ptr, _| live_ptrs.contains(ptr));
                let live_ids: HashSet<u64> = snapshots.generation_ids.values().copied().collect();
                snapshots.discoveries.retain(|id, _| live_ids.contains(id));
                if let Some(reload) = snapshots.reload.as_mut() {
                    reload.prune_unused();
                }
            }
        }
        Ok(snapshots.current.clone())
    }
    pub fn shutdown(&self) {
        self.stop.cancel();
        if let Ok(snapshots) = self.snapshots.lock() {
            for g in &snapshots.generations {
                if let Ok(active) = g.active.lock() {
                    for token in active.values() {
                        token.cancel();
                    }
                }
            }
        }
    }
    async fn owner(&self, id: &str, upstream: bool) -> Result<Arc<Generation>> {
        let (generations, preferred, current) = {
            let snapshots = self.snapshots.lock().map_err(|_| NumeraError::runtime())?;
            let active = snapshots
                .generations
                .iter()
                .find(|g| g.active.lock().is_ok_and(|a| a.contains_key(id)))
                .cloned();
            (
                snapshots.generations.clone(),
                snapshots.owners.get(id).cloned().or(active),
                snapshots.current.clone(),
            )
        };
        if !upstream {
            return Ok(preferred.unwrap_or(current));
        }
        let receipt = locked(&self.store)?.get(id)?;
        let identity = locked(&self.store)?.identity(id)?;
        let name = receipt.value["connection"]
            .as_str()
            .ok_or_else(NumeraError::runtime)?;
        let candidates = preferred.map_or(generations, |g| vec![g]);
        let mut matches = Vec::new();
        let mut routes = HashSet::new();
        for g in candidates {
            if let Ok((_, c)) = g.config.select(Some(name))
                && let Ok(pinned) = snapshot_credentials(&c, &g.env, &g.runtime).await
                && connection_identity(name, &pinned)? == identity
            {
                let mut route =
                    json!({"paths":c["paths"],"query":c["query"],"baseUrlMode":c["baseUrlMode"]});
                for key in ["proxy", "workflow"] {
                    if let Some(value) = c.get(key) {
                        route[key] = value.clone();
                    }
                }
                routes.insert(fingerprint(&route)?);
                matches.push(g);
            }
        }
        if routes.len() == 1
            && let Some(g) = matches.into_iter().next()
        {
            return Ok(g);
        }
        Err(NumeraError::new(
            "permission_denied",
            "Existing job connection identity is unavailable or ambiguous; no upstream request was sent.",
        ))
    }

    pub async fn call(&self, name: &str, args: Value, cancel: &CancellationToken) -> Result<Value> {
        self.call_snapshot(self.current()?, name, args, cancel)
            .await
    }
    pub async fn call_snapshot(
        &self,
        generation: Arc<Generation>,
        name: &str,
        args: Value,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        super::tools::validate_fields(name, &args)?;
        let config = &generation.config;
        crate::router::storage::auto(&generation.runtime);
        match name {
            "router_catalog" => Value::from_serde(
                &crate::router::catalog::get()?.list(&crate::router::typed(&args)?)?,
            ),
            "plan_generation" => {
                let typed = crate::router::typed(&args)?;
                let mut plan = crate::router::plan::plan(config, &typed)?;
                if let Some(model_id) = plan["model"]
                    .as_str()
                    .or_else(|| typed["model"].as_str())
                    .map(str::to_owned)
                {
                    let params = typed
                        .get("parameters")
                        .cloned()
                        .unwrap_or(serde_json::json!({}));
                    let est = crate::router::usage::estimate_cost(
                        crate::router::usage::lookup_catalog_model(&model_id),
                        &model_id,
                        &params,
                    );
                    plan["estimated_cost_usd"] = serde_json::json!(est.estimated_usd);
                    plan["cost_source"] = serde_json::json!(est.source);
                    plan["cost_breakdown"] = serde_json::json!(est.breakdown);
                    if let Ok(store) = self.store.lock()
                        && let Ok(summary) =
                            crate::router::usage::summarize_usage(&store, &config.value)
                    {
                        plan["budget_status"] = serde_json::to_value(&summary.budget)
                            .unwrap_or(serde_json::Value::Null);
                    }
                }
                Value::from_serde(&plan)
            }
            "plan_handoff" => Value::from_serde(&crate::router::handoff::plan(
                config,
                &crate::router::typed(&args)?,
            )?),
            "cleanup_storage" => Value::from_serde(&crate::router::storage::clean(
                &generation.runtime,
                boolean(&args, "apply", false)?,
            )?),
            "configure_connection" => {
                if !crate::config::managed::is_managed(config, &generation.runtime.root) {
                    return Err(NumeraError::new(
                        "permission_denied",
                        "Open the managed router to change its connections.",
                    ));
                }
                let change = crate::router::typed(&args["change"])?;
                match change["action"].as_str() {
                    Some("deploy_cloudflare_relay") => {
                        let conn_id = change["connection"].as_str().ok_or_else(|| {
                            NumeraError::new("invalid_input", "Specify a target connection.")
                        })?;
                        let account_id = change["account_id"].as_str().ok_or_else(|| {
                            NumeraError::new("invalid_input", "Specify a Cloudflare account_id.")
                        })?;
                        let worker_name = change["worker_name"]
                            .as_str()
                            .unwrap_or(crate::router::cloudflare_relay::DEFAULT_WORKER_NAME);
                        let custom_domain = change["custom_domain"].as_str();
                        let zone_id = change["zone_id"].as_str();
                        let token_env = change["token_env"]
                            .as_str()
                            .unwrap_or(crate::router::cloudflare_relay::DEFAULT_TOKEN_ENV);
                        let api_base = change["api_base"]
                            .as_str()
                            .unwrap_or(crate::router::cloudflare_relay::CLOUDFLARE_API_BASE);
                        let token =
                            crate::config::EnvironmentSource::value(&generation.env, token_env)?
                                .ok_or_else(|| {
                                    NumeraError::new(
                                        "missing_credentials",
                                        &format!(
                                            "Set {token_env} in the environment before deploying."
                                        ),
                                    )
                                })?;
                        let deployed = crate::router::cloudflare_relay::deploy_worker_with_domain(
                            api_base,
                            account_id,
                            &token,
                            worker_name,
                            custom_domain,
                            zone_id,
                        )
                        .await?;
                        let probe_auth = String::from_utf8(deployed.relay_auth.0.clone())
                            .map_err(|_| NumeraError::runtime())?;
                        let saved = crate::router::cloudflare_relay::save_relay_for_connection(
                            &generation.runtime.root,
                            conn_id,
                            &deployed.relay_url,
                            deployed.relay_auth,
                        )?;
                        let health = crate::router::cloudflare_relay::check_relay(
                            &deployed.relay_url,
                            &probe_auth,
                        )
                        .await?;
                        Value::from_serde(&serde_json::json!({
                            "deployed": true,
                            "worker_name": deployed.worker_name,
                            "saved": saved,
                            "health": health,
                        }))
                    }
                    Some("update_cloudflare_relay_domain") => {
                        let conn_id = change["connection"].as_str().ok_or_else(|| {
                            NumeraError::new("invalid_input", "Specify a target connection.")
                        })?;
                        let endpoint = change["relay_url"]
                            .as_str()
                            .or_else(|| change["custom_domain"].as_str())
                            .ok_or_else(|| {
                                NumeraError::new(
                                    "invalid_input",
                                    "Specify relay_url or custom_domain.",
                                )
                            })?;
                        let saved =
                            crate::router::cloudflare_relay::update_relay_url_for_connection(
                                &generation.runtime.root,
                                conn_id,
                                endpoint,
                            )?;
                        let relay_url = saved["relay_url"].as_str().unwrap_or(endpoint);
                        let (_, conn) = config.select(Some(conn_id))?;
                        let auth = crate::config::resolve_proxy_auth(&conn, &generation.env)?
                            .ok_or_else(|| {
                                NumeraError::new(
                                    "missing_credentials",
                                    "Cloudflare Relay auth secret is missing.",
                                )
                            })?;
                        let health =
                            crate::router::cloudflare_relay::check_relay(relay_url, &auth).await?;
                        Value::from_serde(&serde_json::json!({
                            "saved": saved,
                            "health": health,
                        }))
                    }
                    Some("check_cloudflare_relay") => {
                        let conn_id = change["connection"].as_str().ok_or_else(|| {
                            NumeraError::new("invalid_input", "Specify a target connection.")
                        })?;
                        let (_, conn) = config.select(Some(conn_id))?;
                        if conn["proxy"]["type"].as_str() != Some("cloudflare-relay") {
                            return Err(NumeraError::new(
                                "invalid_configuration",
                                "This connection does not use a Cloudflare Relay.",
                            ));
                        }
                        let relay_url = conn["proxy"]["url"].as_str().ok_or_else(|| {
                            NumeraError::new(
                                "invalid_configuration",
                                "Cloudflare Relay URL is missing.",
                            )
                        })?;
                        let auth = crate::config::resolve_proxy_auth(&conn, &generation.env)?
                            .ok_or_else(|| {
                                NumeraError::new(
                                    "missing_credentials",
                                    "Cloudflare Relay auth secret is missing.",
                                )
                            })?;
                        let health =
                            crate::router::cloudflare_relay::check_relay(relay_url, &auth).await?;
                        Value::from_serde(&serde_json::json!({
                            "connection": conn_id,
                            "relay_url": relay_url,
                            "health": health,
                        }))
                    }
                    Some("set_budget") => {
                        let daily = change.get("daily_limit_usd").and_then(|v| v.as_f64());
                        let monthly = change.get("monthly_limit_usd").and_then(|v| v.as_f64());
                        let enforce = change
                            .get("enforce")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        Value::from_serde(&crate::router::usage::save_budget(
                            &generation.runtime.root,
                            daily,
                            monthly,
                            enforce,
                        )?)
                    }
                    _ => Value::from_serde(&crate::config::managed::change(
                        &generation.runtime.root,
                        &change,
                        optional_string(&args, "revision")?,
                        None,
                    )?),
                }
            }
            "check_route" => {
                let data = crate::router::typed(&args)?;
                Value::from_serde(&crate::router::probe::check(&generation, &data, cancel).await?)
            }
            "health_check" => {
                let mut report = health::health(
                    config,
                    &generation.env,
                    &generation.runtime,
                    boolean(&args, "probe", false)?,
                    cancel,
                )
                .await?;
                if boolean(&args, "include_usage", false)?
                    && let Ok(store) = self.store.lock()
                    && let Ok(summary) =
                        crate::router::usage::summarize_usage(&store, &config.value)
                    && let Ok(val) =
                        Value::from_serde(&serde_json::to_value(&summary).unwrap_or_default())
                {
                    report["usage_summary"] = val;
                }
                if boolean(&args, "include_balance", false)? {
                    let balances = crate::router::usage::fetch_provider_balances(
                        config,
                        &generation.env,
                        &generation.runtime,
                    )
                    .await;
                    if let Ok(val) =
                        Value::from_serde(&serde_json::to_value(&balances).unwrap_or_default())
                    {
                        report["balances"] = val;
                    }
                }
                Ok(report)
            }
            "list_connections" => Ok(
                json!({"connections":health::connections(config,&generation.env,&generation.runtime).await?}),
            ),
            "list_models" => {
                let (offset, limit) = pagination(&args)?;
                let discovery = {
                    let mut snapshots =
                        self.snapshots.lock().map_err(|_| NumeraError::runtime())?;
                    let ptr = Arc::as_ptr(&generation) as usize;
                    let id = if let Some(&id) = snapshots.generation_ids.get(&ptr) {
                        id
                    } else {
                        let id = snapshots.next_id;
                        snapshots.next_id = snapshots.next_id.saturating_add(1);
                        snapshots.generation_ids.insert(ptr, id);
                        id
                    };
                    snapshots
                        .discoveries
                        .entry(id)
                        .or_insert_with(|| Arc::new(Discovery::default()))
                        .clone()
                };
                let mut result = discovery
                    .list_shared(
                        config,
                        &generation.runtime,
                        &generation.env,
                        optional_string(&args, "connection")?,
                        boolean(&args, "refresh", false)?,
                        cancel,
                    )
                    .await?;
                let all = result["models"]
                    .as_array()
                    .ok_or_else(NumeraError::runtime)?;
                let next = if all.len() > offset + limit {
                    json!(offset + limit)
                } else {
                    Value::Null
                };
                result["models"] = json!(
                    all.iter()
                        .skip(offset)
                        .take(limit)
                        .cloned()
                        .collect::<Vec<_>>()
                );
                result["next_offset"] = next;
                Ok(result)
            }
            "get_model_capabilities" => {
                Discovery::model(
                    config,
                    &generation.runtime,
                    &generation.env,
                    optional_string(&args, "connection")?,
                    required_js_string(&args, "model")?,
                    cancel,
                )
                .await
            }
            "generate_media" | "confirm_test" => {
                if name == "generate_media" && args["mode"] == "image-to-gif" {
                    let typed_args: serde_json::Value = crate::router::typed(&args)?;
                    let params = &typed_args["parameters"];
                    let refs = typed_args["references"].as_array().ok_or_else(invalid)?;
                    let mut ids = Vec::with_capacity(refs.len());
                    for r in refs {
                        if r["kind"] != "image" {
                            return Err(invalid());
                        }
                        let oid = r["output_id"].as_str().ok_or_else(invalid)?;
                        if uuid::Uuid::parse_str(oid).is_err() {
                            return Err(invalid());
                        }
                        ids.push(oid.to_owned());
                    }
                    let cols = params["columns"].as_u64().map(|v| v as u32);
                    let rows = params["rows"].as_u64().map(|v| v as u32);
                    let sheet = match (cols, rows) {
                        (Some(c), Some(r)) => Some((c, r)),
                        (None, None) => None,
                        _ => return Err(invalid()),
                    };
                    let fps = params["fps"]
                        .as_u64()
                        .unwrap_or(crate::media::gif::DEFAULT_FPS as u64)
                        as u16;
                    let loop_count = params["loop_count"].as_u64().unwrap_or(0) as u16;
                    let max_width = params["max_width"].as_u64().map(|v| v as u32);
                    let built = {
                        let mut store = locked(&self.store)?;
                        crate::cli::gif::build_and_save(
                            &config.value,
                            &mut store,
                            &ids,
                            sheet,
                            fps,
                            loop_count,
                            max_width,
                        )?
                    };
                    return crate::compat::value::Value::from_serde(&built);
                }
                let receipt = if name == "confirm_test" {
                    let (request, identity) =
                        crate::router::probe::consume(&generation, &crate::router::typed(&args)?)?;
                    crate::services::media::run_bound(&generation, request, cancel, Some(&identity))
                        .await?
                } else {
                    crate::services::media::run(&generation, args, cancel).await?
                };
                if !receipt.value["upstream_job"].is_null()
                    && !matches!(
                        receipt.status(),
                        "completed" | "partial" | "failed" | "cancelled"
                    )
                {
                    self.snapshots
                        .lock()
                        .map_err(|_| NumeraError::runtime())?
                        .owners
                        .insert(receipt.id()?.into(), generation);
                }
                Ok(receipt.value)
            }
            "get_media_output_info" => {
                let id = required_string(&args, "output_id")?;
                if uuid::Uuid::parse_str(id).is_err() {
                    return Err(invalid());
                }
                let record = locked(&self.store)?.output(id)?;
                let (mut metadata, _) = output::owned_media_from_record(&config.value, record)?;
                metadata["verified"] = json!(true);
                Ok(metadata)
            }
            "generate_image" | "edit_image" => {
                let operation = if name == "generate_image" {
                    "generate"
                } else {
                    "edit"
                };
                let receipt = if crate::services::fal_image::selected(&generation.config, &args) {
                    let (_, connection) =
                        config.select_for_model(args["connection"].as_str(), args.get("model"))?;
                    let row = if connection["adapter"] == "generator" {
                        let model = args["model"]
                            .as_str()
                            .or_else(|| connection["defaultModel"].as_str())
                            .ok_or_else(invalid)?;
                        Some(crate::services::provider::lookup(&connection, model)?)
                    } else {
                        None
                    };
                    let media = crate::services::fal_image::map_request(&args, operation, row)?;
                    crate::services::media::run(&generation, media, cancel).await?
                } else {
                    generation.run(args, operation, cancel).await?
                };
                if !receipt.value["upstream_job"].is_null()
                    && !matches!(
                        receipt.status(),
                        "completed" | "partial" | "failed" | "cancelled"
                    )
                {
                    self.snapshots
                        .lock()
                        .map_err(|_| NumeraError::runtime())?
                        .owners
                        .insert(receipt.id()?.into(), generation);
                }
                Ok(receipt.value)
            }
            "get_job" => {
                let id = required_string(&args, "request_id")?;
                let refresh = boolean(&args, "refresh", false)?;
                let mut receipt = locked(&self.store)?.get(id)?;
                if receipt.value["operation"] == "media" {
                    let local = locked(&self.store)?.needs_local_recovery(id)?;
                    let upstream = refresh
                        && !local
                        && !receipt.value["upstream_job"].is_null()
                        && !matches!(
                            receipt.status(),
                            "completed" | "partial" | "failed" | "cancelled"
                        );
                    let owner = self.owner(id, upstream).await?;
                    let done =
                        crate::services::media_jobs::get(&owner, id, refresh, cancel).await?;
                    if matches!(
                        done.status(),
                        "completed" | "partial" | "failed" | "cancelled"
                    ) && let Ok(mut snapshots) = self.snapshots.lock()
                    {
                        snapshots.owners.remove(id);
                    }
                    return Ok(done.value);
                }
                let local = refresh && { locked(&self.store)?.needs_local_recovery(id)? };
                if local {
                    let owner = self.owner(id, false).await?;
                    receipt = jobs::recover_local(owner.as_ref(), id, cancel).await?;
                }
                let pending = { locked(&self.store)?.needs_local_recovery(id)? };
                let upstream = refresh
                    && !pending
                    && !receipt.value["upstream_job"].is_null()
                    && !matches!(receipt.status(), "completed" | "partial" | "failed");
                let owner = self.owner(id, upstream).await?;
                let done = jobs::get(owner.as_ref(), id, refresh, cancel, None).await?;
                if matches!(
                    done.status(),
                    "completed" | "partial" | "failed" | "cancelled"
                ) && let Ok(mut snapshots) = self.snapshots.lock()
                {
                    snapshots.owners.remove(id);
                }
                Ok(done.value)
            }
            "cancel_job" => {
                let id = required_string(&args, "request_id")?;
                let receipt = locked(&self.store)?.get(id)?;
                if receipt.value["operation"] == "media" {
                    crate::services::media_jobs::cancel_local(&generation, id)?;
                    let upstream = !receipt.value["upstream_job"].is_null()
                        && !matches!(
                            receipt.status(),
                            "completed" | "partial" | "failed" | "cancelled"
                        );
                    let owner = self.owner(id, upstream).await?;
                    let outcome = crate::services::media_jobs::cancel(&owner, id, cancel).await?;
                    if let Ok(mut snapshots) = self.snapshots.lock() {
                        snapshots.owners.remove(id);
                    }
                    return Ok(outcome);
                }
                locked(&self.store)?.cancel(id)?;
                let owner = self
                    .owner(id, receipt.value["upstream_job"]["kind"] == "comfyui")
                    .await?;
                let outcome = jobs::cancel(&owner, id, cancel).await?;
                if let Ok(mut snapshots) = self.snapshots.lock() {
                    snapshots.owners.remove(id);
                }
                Ok(outcome)
            }
            "list_jobs" => {
                let status = optional_string(&args, "status")?;
                if let Some(status) = status
                    && !matches!(
                        status,
                        "running"
                            | "outcome_unknown"
                            | "completed"
                            | "partial"
                            | "failed"
                            | "cancelled"
                    )
                {
                    return Err(invalid());
                }
                let (offset, limit) = pagination(&args)?;
                let all = locked(&self.store)?.list_jobs(status, offset as u32, limit as u32)?;
                Ok(json!({
                    "jobs": all.iter().take(limit).collect::<Vec<_>>(),
                    "next_offset": if all.len() > limit { json!(offset + limit) } else { Value::Null }
                }))
            }
            "list_outputs" => {
                let (offset, limit) = pagination(&args)?;
                let all = locked(&self.store)?.list_outputs(offset as u32, limit as u32)?;
                Ok(
                    json!({"outputs":all.iter().take(limit).collect::<Vec<_>>(),"next_offset":if all.len()>limit{json!(offset+limit)}else{Value::Null}}),
                )
            }
            "get_output_info" => {
                let id = required_string(&args, "output_id")?;
                if uuid::Uuid::parse_str(id).is_err() {
                    return Err(invalid());
                }
                let record = locked(&self.store)?.output(id)?;
                let (mut result, _) = output::owned_from_record(&config.value, record)?;
                result["verified"] = json!(true);
                Ok(result)
            }
            _ => Err(NumeraError::new("invalid_input", "Unknown tool name.")),
        }
    }

    pub fn original_media(&self, id: &str) -> Result<(Value, Vec<u8>)> {
        let generation = self.current()?;
        let record = locked(&self.store)?.output(id)?;
        output::owned_media_from_record(&generation.config.value, record)
    }
    pub fn original(&self, id: &str) -> Result<images::Image> {
        let generation = self.current()?;
        let record = locked(&self.store)?.output(id)?;
        Ok(output::owned_from_record(&generation.config.value, record)?.1)
    }
    pub fn preview(&self, id: &str) -> Result<Value> {
        let generation = self.current()?;
        let record = locked(&self.store)?.output(id)?;
        let image = output::owned_from_record(&generation.config.value, record)?.1;
        images::preview(&image, &generation.config.value)
    }
    pub fn return_mode(&self) -> Result<String> {
        Ok(self.current()?.config.value["returnMode"]
            .as_str()
            .unwrap_or("files")
            .into())
    }
}
fn invalid() -> NumeraError {
    NumeraError::new(
        "invalid_input",
        "Tool arguments do not match the public schema.",
    )
}
pub fn optional_string<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.checked_str().map_err(|_| invalid())?)),
        _ => Err(invalid()),
    }
}
pub fn required_js_string<'a>(args: &'a Value, key: &str) -> Result<&'a JsString> {
    match args.get(key) {
        Some(Value::String(value)) if !value.is_empty() => Ok(value),
        _ => Err(invalid()),
    }
}
pub fn required_string<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    optional_string(args, key)?
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)
}
pub fn boolean(args: &Value, key: &str, default: bool) -> Result<bool> {
    match args.get(key) {
        None => Ok(default),
        Some(Value::Bool(v)) => Ok(*v),
        _ => Err(invalid()),
    }
}
fn pagination(args: &Value) -> Result<(usize, usize)> {
    let parse = |key: &str, default: u64, min: u64, max: u64| -> Result<usize> {
        let n = args
            .get(key)
            .map_or(Some(default as f64), Value::as_f64)
            .ok_or_else(invalid)?;
        if n.fract() != 0.0 || n < min as f64 || n > max as f64 {
            return Err(invalid());
        }
        Ok(n as usize)
    };
    Ok((parse("offset", 0, 0, 100000)?, parse("limit", 25, 1, 100)?))
}
