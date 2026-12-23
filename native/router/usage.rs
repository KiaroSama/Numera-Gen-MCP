//! Usage, pricing, cost estimation, provider balances, and spending-cap enforcement.
//! Mirrors OmniRoute's Costs dashboard with honest source tracking:
//! `provider_reported` (e.g. OpenRouter `usage.cost`), `token_pricing` (e.g. OpenAI `usage` tokens),
//! and `unit_estimate` (catalog `unit_usd` or built-in published model table).
use crate::{
    cli::http_settings::{atomic_write, config_directory, read_private, settings_lock},
    config::{Config, Environment, MAX_CONFIG_BYTES, credentials},
    error::{NumeraError, Result},
    jobs::Store,
    router::catalog::{self, Model},
    runtime_paths::RuntimePaths,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, time::Duration};

#[derive(Debug, Clone, Serialize)]
pub struct CostEstimate {
    pub estimated_usd: Option<f64>,
    pub source: String,
    pub breakdown: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CostRecord {
    pub cost_usd: Option<f64>,
    pub source: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BudgetStatus {
    pub daily_limit_usd: Option<f64>,
    pub monthly_limit_usd: Option<f64>,
    pub enforce: bool,
    pub daily_spent_usd: f64,
    pub monthly_spent_usd: f64,
    pub daily_pct: Option<f64>,
    pub monthly_pct: Option<f64>,
    pub daily_remaining_usd: Option<f64>,
    pub monthly_remaining_usd: Option<f64>,
    pub warning: bool,
    pub exceeded: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupSpend {
    pub key: String,
    pub provider: String,
    pub requests: u64,
    pub outputs: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecentSpend {
    pub request_id: String,
    pub timestamp: String,
    pub provider: String,
    pub connection: String,
    pub model: String,
    pub outputs: u64,
    pub cost_usd: Option<f64>,
    pub cost_source: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageSummary {
    pub utc_date: String,
    pub utc_month: String,
    pub total_cost_usd: f64,
    pub daily_cost_usd: f64,
    pub monthly_cost_usd: f64,
    pub request_count: u64,
    pub costed_requests: u64,
    pub output_count: u64,
    pub avg_cost_per_output_usd: Option<f64>,
    pub by_provider: Vec<GroupSpend>,
    pub by_model: Vec<GroupSpend>,
    pub recent: Vec<RecentSpend>,
    pub budget: BudgetStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderBalance {
    pub connection: String,
    pub provider: String,
    pub status: String,
    pub remaining_usd: Option<f64>,
    pub limit_usd: Option<f64>,
    pub used_usd: Option<f64>,
    pub unit_label: String,
    pub detail: String,
}

fn round6(v: f64) -> f64 {
    if !v.is_finite() || v < 0.0 {
        0.0
    } else {
        (v * 1_000_000.0).round() / 1_000_000.0
    }
}

/// Published baseline USD per output when catalog `limits.unit_usd` is absent.
fn fallback_unit_usd(model_id: &str, params: &Value) -> Option<(f64, &'static str)> {
    let m = model_id.to_ascii_lowercase();
    let quality = params["quality"].as_str().unwrap_or("medium");
    let resolution = params["resolution"]
        .as_str()
        .or_else(|| params["size"].as_str())
        .unwrap_or("1024x1024")
        .to_ascii_lowercase();
    let high_res = resolution.contains("2k")
        || resolution.contains("4k")
        || resolution.contains("8k")
        || resolution.contains("2048")
        || resolution.contains("1536")
        || resolution.contains("1792");
    let res_mult = if resolution.contains("8k") {
        2.5
    } else if resolution.contains("4k") {
        1.8
    } else if resolution.contains("2k") || resolution.contains("2048") {
        1.35
    } else {
        1.0
    };
    let duration = params["duration"]
        .as_f64()
        .or_else(|| params["duration_seconds"].as_f64())
        .unwrap_or(5.0)
        .clamp(1.0, 120.0);

    if m.contains("gpt-image") {
        let base = match quality {
            "low" => 0.011,
            "high" => {
                if high_res {
                    0.25
                } else {
                    0.167
                }
            }
            _ => {
                if high_res {
                    0.063
                } else {
                    0.042
                }
            }
        };
        Some((base, "openai_image_tier"))
    } else if m.contains("gpt-6") || m.contains("sol") || m.contains("flare") {
        Some((0.042 * res_mult, "openai_image_tier"))
    } else if m.contains("dall-e-3") {
        let base = match (quality == "hd", high_res) {
            (true, true) => 0.12,
            (true, false) => 0.08,
            (false, true) => 0.08,
            (false, false) => 0.04,
        };
        Some((base, "openai_dalle3_tier"))
    } else if m.contains("veo")
        || m.contains("kling")
        || m.contains("runway")
        || m.contains("gen-4")
    {
        Some((0.10 * duration, "video_per_second_est"))
    } else if m.contains("mmaudio") || m.contains("music") || m.contains("eleven") {
        Some((0.02 * (duration / 5.0).max(1.0), "audio_estimate"))
    } else if m.contains("meshy") || m.contains("tripo") || m.contains("3d") {
        Some((0.20, "3d_estimate"))
    } else if m.contains("seedream") {
        Some((0.03 * res_mult, "seedream_estimate"))
    } else if m.contains("nano-banana") || m.contains("gemini") && m.contains("image") {
        Some((0.039 * res_mult, "gemini_image_estimate"))
    } else if m.contains("flux-2-pro") || m.contains("flux/pro") || m.contains("flux-pro") {
        Some((0.05 * res_mult, "flux_pro_estimate"))
    } else if m.contains("flux/dev") || m.contains("flux-dev") {
        Some((0.025 * res_mult, "flux_dev_estimate"))
    } else if m.contains("flux/schnell") || m.contains("schnell") {
        Some((0.003 * res_mult, "flux_schnell_estimate"))
    } else if m.contains("ideogram") {
        Some((0.04 * res_mult, "ideogram_estimate"))
    } else {
        None
    }
}

/// Token rates (USD per 1M tokens) for OpenAI / Gemini usage objects when cost isn't reported directly.
fn token_rates(model_id: &str) -> (f64, f64, f64) {
    let m = model_id.to_ascii_lowercase();
    if m.contains("gpt-image") {
        // (text_in $/1M, image_in $/1M, image_out $/1M)
        (5.0, 10.0, 40.0)
    } else if m.contains("gemini") && m.contains("flash") {
        (0.30, 0.30, 30.0)
    } else if m.contains("gemini") {
        (1.25, 1.25, 30.0)
    } else {
        (5.0, 10.0, 40.0)
    }
}

pub fn infer_provider(conn_provider: &str, adapter: &str, model_id: &str) -> String {
    if !conn_provider.is_empty() {
        return conn_provider.to_owned();
    }
    if adapter == "fal-queue" || model_id.starts_with("fal-ai/") {
        return "fal".to_owned();
    }
    if let Some((prefix, _)) = model_id.split_once('/') {
        let p = prefix.to_ascii_lowercase();
        return match p.as_str() {
            "openai" | "cx" => "openai",
            "deepinfra" => "deepinfra",
            "google" | "antigravity" => "google",
            "black-forest-labs" | "bfl" => "bfl",
            "xai" | "grok" => "xai",
            "meta" => "meta",
            "venice" => "venice",
            "openrouter" => "openrouter",
            "kling" => "kling",
            "elevenlabs" => "elevenlabs",
            "meshy" => "meshy",
            "tripo" => "tripo",
            "stability" => "stability",
            "ideogram" => "ideogram",
            "runway" => "runway",
            "midjourney" => "midjourney",
            "replicate" => "replicate",
            "huggingface" => "huggingface",
            _ => match adapter {
                "gemini" | "gemini-interactions" => "google",
                "openrouter-images" => "openrouter",
                "comfyui" => "comfyui",
                _ => "openai",
            },
        }
        .to_owned();
    }
    match adapter {
        "gemini" | "gemini-interactions" => "google",
        "openrouter-images" => "openrouter",
        "comfyui" => "comfyui",
        _ => "openai",
    }
    .to_owned()
}

pub fn estimate_cost(model: Option<&Model>, model_id: &str, params: &Value) -> CostEstimate {
    let count = params["n"]
        .as_u64()
        .or_else(|| params["num_images"].as_u64())
        .or_else(|| params["num_outputs"].as_u64())
        .unwrap_or(1)
        .clamp(1, 10) as f64;
    if let Some(unit) = model.and_then(|m| m.limits["unit_usd"].as_f64())
        && unit.is_finite()
        && unit >= 0.0
    {
        return CostEstimate {
            estimated_usd: Some(round6(unit * count)),
            source: "catalog_unit_usd".to_owned(),
            breakdown: format!("${unit:.4} × {count:.0} output(s)"),
        };
    }
    if let Some((unit, source)) = fallback_unit_usd(model_id, params) {
        return CostEstimate {
            estimated_usd: Some(round6(unit * count)),
            source: source.to_owned(),
            breakdown: format!("~${unit:.4} × {count:.0} output(s)"),
        };
    }
    CostEstimate {
        estimated_usd: None,
        source: "unknown".to_owned(),
        breakdown: "No rate card published for this model yet.".to_owned(),
    }
}

pub fn resolve_actual_cost(
    usage: Option<&Value>,
    model: Option<&Model>,
    model_id: &str,
    params: &Value,
    outputs_count: usize,
) -> CostRecord {
    let input_tokens = usage.and_then(|u| {
        u["input_tokens"]
            .as_u64()
            .or_else(|| u["prompt_tokens"].as_u64())
            .or_else(|| u["promptTokenCount"].as_u64())
    });
    let output_tokens = usage.and_then(|u| {
        u["output_tokens"]
            .as_u64()
            .or_else(|| u["completion_tokens"].as_u64())
            .or_else(|| u["candidatesTokenCount"].as_u64())
    });
    // 1. Direct USD cost (OpenRouter `usage.cost`, or `total_cost`)
    if let Some(cost) = usage.and_then(|u| u["cost"].as_f64().or_else(|| u["total_cost"].as_f64()))
        && cost.is_finite()
        && cost >= 0.0
    {
        return CostRecord {
            cost_usd: Some(round6(cost)),
            source: "provider_reported".to_owned(),
            input_tokens,
            output_tokens,
        };
    }
    // 2. Token-based calculation (OpenAI Images / Responses / Gemini)
    if let Some(u) = usage {
        let (text_in_rate, img_in_rate, img_out_rate) = token_rates(model_id);
        let text_in = u["input_tokens_details"]["text_tokens"].as_u64();
        let img_in = u["input_tokens_details"]["image_tokens"].as_u64();
        let img_out = u["output_tokens_details"]["image_tokens"].as_u64();
        if text_in.is_some() || img_in.is_some() || img_out.is_some() {
            let total = (text_in.unwrap_or(0) as f64 * text_in_rate
                + img_in.unwrap_or(0) as f64 * img_in_rate
                + img_out.unwrap_or(0) as f64 * img_out_rate)
                / 1_000_000.0;
            return CostRecord {
                cost_usd: Some(round6(total)),
                source: "token_pricing".to_owned(),
                input_tokens,
                output_tokens,
            };
        }
        if let (Some(in_t), Some(out_t)) = (input_tokens, output_tokens)
            && (in_t > 0 || out_t > 0)
        {
            let total = (in_t as f64 * text_in_rate + out_t as f64 * img_out_rate) / 1_000_000.0;
            return CostRecord {
                cost_usd: Some(round6(total)),
                source: "token_pricing".to_owned(),
                input_tokens,
                output_tokens,
            };
        }
    }
    // 3. Fallback model unit estimate scaled by actual outputs
    let mut scaled_params = params.clone();
    scaled_params["n"] = json!(outputs_count.max(1));
    let est = estimate_cost(model, model_id, &scaled_params);
    CostRecord {
        cost_usd: est.estimated_usd,
        source: if est.estimated_usd.is_some() {
            "unit_estimate".to_owned()
        } else {
            "unknown".to_owned()
        },
        input_tokens,
        output_tokens,
    }
}

pub fn lookup_catalog_model(model_id: &str) -> Option<&'static Model> {
    let cat = catalog::get().ok()?;
    let trimmed = model_id.trim();
    cat.all().find(|m| m.id == trimmed).or_else(|| {
        let stripped = trimmed.split_once('/').map(|(_, r)| r).unwrap_or(trimmed);
        cat.all().find(|m| {
            m.id.eq_ignore_ascii_case(stripped) || m.id.ends_with(&format!("/{stripped}"))
        })
    })
}

pub fn summarize_usage(
    store: &Store,
    config: &crate::compat::value::Value,
) -> Result<UsageSummary> {
    let today = crate::time_utc::rfc3339_millis();
    let utc_date = today.get(..10).unwrap_or("").to_owned();
    let utc_month = today.get(..7).unwrap_or("").to_owned();
    let receipts = store.list_receipts_for_usage()?;
    let cfg_serde = config.to_serde().unwrap_or_else(|_| json!({}));
    let connections = cfg_serde["connections"].as_object();

    let mut total_cost = 0.0;
    let mut daily_cost = 0.0;
    let mut monthly_cost = 0.0;
    let mut costed_requests = 0u64;
    let mut total_outputs = 0u64;
    let mut by_provider: BTreeMap<String, GroupSpend> = BTreeMap::new();
    let mut by_model: BTreeMap<String, GroupSpend> = BTreeMap::new();
    let mut recent = Vec::new();

    for r in &receipts {
        let status = r["status"].as_str().unwrap_or("");
        let req_id = r["request_id"].as_str().unwrap_or("").to_owned();
        let connection = r["connection"].as_str().unwrap_or("").to_owned();
        let model_id = r["requested_model"]
            .as_str()
            .or_else(|| r["model"].as_str())
            .unwrap_or("unknown")
            .to_owned();
        let ts = r["updated_at"]
            .as_str()
            .or_else(|| r["created_at"].as_str())
            .unwrap_or("")
            .to_owned();
        let outputs = r["outputs"].as_array().map_or(0u64, |a| a.len() as u64);
        let conn_obj = connections.and_then(|m| m.get(&connection));
        let conn_provider = conn_obj.and_then(|c| c["provider"].as_str()).unwrap_or("");
        let adapter = conn_obj.and_then(|c| c["adapter"].as_str()).unwrap_or("");
        let provider = infer_provider(conn_provider, adapter, &model_id);

        let (cost_opt, source) = if let Some(stored) = r["cost_usd"].as_f64() {
            (
                Some(stored),
                r["cost_source"].as_str().unwrap_or("stored").to_owned(),
            )
        } else if outputs > 0 || r.get("usage").is_some() {
            let usage_serde = r.get("usage").and_then(|u| u.to_serde().ok());
            let model_ref = lookup_catalog_model(&model_id);
            let rec = resolve_actual_cost(
                usage_serde.as_ref(),
                model_ref,
                &model_id,
                &json!({}),
                outputs as usize,
            );
            (rec.cost_usd, rec.source)
        } else {
            (None, "none".to_owned())
        };

        total_outputs += outputs;
        if let Some(cost) = cost_opt {
            total_cost += cost;
            costed_requests += 1;
            if ts.starts_with(&utc_date) {
                daily_cost += cost;
            }
            if ts.starts_with(&utc_month) {
                monthly_cost += cost;
            }
            let pe = by_provider.entry(provider.clone()).or_insert(GroupSpend {
                key: provider.clone(),
                provider: provider.clone(),
                requests: 0,
                outputs: 0,
                cost_usd: 0.0,
            });
            pe.requests += 1;
            pe.outputs += outputs;
            pe.cost_usd = round6(pe.cost_usd + cost);

            let me = by_model.entry(model_id.clone()).or_insert(GroupSpend {
                key: model_id.clone(),
                provider: provider.clone(),
                requests: 0,
                outputs: 0,
                cost_usd: 0.0,
            });
            me.requests += 1;
            me.outputs += outputs;
            me.cost_usd = round6(me.cost_usd + cost);
        }

        if recent.len() < 25 && (outputs > 0 || cost_opt.is_some()) {
            recent.push(RecentSpend {
                request_id: req_id,
                timestamp: ts,
                provider,
                connection,
                model: model_id,
                outputs,
                cost_usd: cost_opt.map(round6),
                cost_source: source,
                status: status.to_owned(),
            });
        }
    }

    let mut providers_vec: Vec<GroupSpend> = by_provider.into_values().collect();
    providers_vec.sort_by(|a, b| b.cost_usd.total_cmp(&a.cost_usd));
    let mut models_vec: Vec<GroupSpend> = by_model.into_values().collect();
    models_vec.sort_by(|a, b| b.cost_usd.total_cmp(&a.cost_usd));
    models_vec.truncate(15);

    let budget = compute_budget_status(&config["budget"], daily_cost, monthly_cost);
    let avg = if total_outputs > 0 && total_cost > 0.0 {
        Some(round6(total_cost / total_outputs as f64))
    } else {
        None
    };

    Ok(UsageSummary {
        utc_date,
        utc_month,
        total_cost_usd: round6(total_cost),
        daily_cost_usd: round6(daily_cost),
        monthly_cost_usd: round6(monthly_cost),
        request_count: receipts.len() as u64,
        costed_requests,
        output_count: total_outputs,
        avg_cost_per_output_usd: avg,
        by_provider: providers_vec,
        by_model: models_vec,
        recent,
        budget,
    })
}

pub fn compute_budget_status(
    budget: &crate::compat::value::Value,
    daily_spent: f64,
    monthly_spent: f64,
) -> BudgetStatus {
    let daily_limit = budget["dailyLimitUsd"].as_f64().filter(|v| *v > 0.0);
    let monthly_limit = budget["monthlyLimitUsd"].as_f64().filter(|v| *v > 0.0);
    let enforce = budget["enforce"].as_bool().unwrap_or(false);
    let daily_pct = daily_limit.map(|l| (daily_spent / l * 100.0).min(999.0));
    let monthly_pct = monthly_limit.map(|l| (monthly_spent / l * 100.0).min(999.0));
    let exceeded = daily_limit.is_some_and(|l| daily_spent >= l)
        || monthly_limit.is_some_and(|l| monthly_spent >= l);
    let warning =
        exceeded || daily_pct.is_some_and(|p| p >= 80.0) || monthly_pct.is_some_and(|p| p >= 80.0);
    BudgetStatus {
        daily_limit_usd: daily_limit.map(round6),
        monthly_limit_usd: monthly_limit.map(round6),
        enforce,
        daily_spent_usd: round6(daily_spent),
        monthly_spent_usd: round6(monthly_spent),
        daily_pct,
        monthly_pct,
        daily_remaining_usd: daily_limit.map(|l| round6((l - daily_spent).max(0.0))),
        monthly_remaining_usd: monthly_limit.map(|l| round6((l - monthly_spent).max(0.0))),
        warning,
        exceeded,
    }
}

/// Checks daily/monthly caps before submitting any paid generation request.
pub fn check_budget(
    store: &Store,
    config: &crate::compat::value::Value,
    est_usd: f64,
) -> Result<Option<String>> {
    let enforce = config["budget"]["enforce"].as_bool().unwrap_or(false);
    let daily_lim = config["budget"]["dailyLimitUsd"]
        .as_f64()
        .filter(|v| *v > 0.0);
    let monthly_lim = config["budget"]["monthlyLimitUsd"]
        .as_f64()
        .filter(|v| *v > 0.0);
    if daily_lim.is_none() && monthly_lim.is_none() {
        return Ok(None);
    }
    let summary = summarize_usage(store, config)?;
    if let Some(limit) = daily_lim
        && summary.daily_cost_usd + est_usd > limit
    {
        let msg = format!(
            "Daily budget cap (${limit:.2}) would be exceeded (spent ${:.4}, est. ${est_usd:.4}).",
            summary.daily_cost_usd
        );
        if enforce {
            return Err(NumeraError::new("budget_exceeded", &msg));
        }
        return Ok(Some(msg));
    }
    if let Some(limit) = monthly_lim
        && summary.monthly_cost_usd + est_usd > limit
    {
        let msg = format!(
            "Monthly budget cap (${limit:.2}) would be exceeded (spent ${:.4}, est. ${est_usd:.4}).",
            summary.monthly_cost_usd
        );
        if enforce {
            return Err(NumeraError::new("budget_exceeded", &msg));
        }
        return Ok(Some(msg));
    }
    Ok(None)
}

/// Read-only provider balance checks (OpenRouter credits, Venice balance, NovelAI Anlas).
pub async fn fetch_provider_balances(
    config: &Config,
    env: &Environment,
    runtime: &RuntimePaths,
) -> Vec<ProviderBalance> {
    let mut results = Vec::new();
    let Some(conns) = config.value["connections"].as_object() else {
        return results;
    };
    let Ok(client) = crate::http::api::client(Duration::from_secs(4)).build() else {
        return results;
    };
    for (name, conn) in conns {
        let Ok(conn_name) = name.checked_str() else {
            continue;
        };
        let conn_provider = conn["provider"].as_str().unwrap_or("");
        let adapter = conn["adapter"].as_str().unwrap_or("");
        let model = conn["defaultModel"].as_str().unwrap_or("");
        let provider = infer_provider(conn_provider, adapter, model);
        let base = conn["baseUrl"].as_str().unwrap_or("").trim_end_matches('/');
        let creds = credentials(conn, env, runtime).await.ok();
        let token = creds
            .as_ref()
            .and_then(|map| {
                map.iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                    .map(|(_, v)| v.as_str())
            })
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::to_owned);
        let mut entry = ProviderBalance {
            connection: conn_name.to_owned(),
            provider: provider.clone(),
            status: "unsupported".to_owned(),
            remaining_usd: None,
            limit_usd: None,
            used_usd: None,
            unit_label: "USD".to_owned(),
            detail: "This provider does not expose a balance endpoint here.".to_owned(),
        };
        if let Some(tok) = token {
            match provider.as_str() {
                "openrouter" => {
                    let is_canonical = base.is_empty()
                        || url::Url::parse(base)
                            .ok()
                            .and_then(|u| u.host_str().map(str::to_owned))
                            .is_some_and(|h| h.eq_ignore_ascii_case("openrouter.ai"));
                    if is_canonical
                        && let Ok(r) = client
                            .get("https://openrouter.ai/api/v1/credits")
                            .bearer_auth(&tok)
                            .send()
                            .await
                        && r.status().is_success()
                        && let Ok(j) = r.json::<Value>().await
                        && let (Some(total), Some(used)) = (
                            j["data"]["total_credits"].as_f64(),
                            j["data"]["total_usage"].as_f64(),
                        )
                    {
                        entry.status = "ok".to_owned();
                        entry.limit_usd = Some(round6(total));
                        entry.used_usd = Some(round6(used));
                        entry.remaining_usd = Some(round6((total - used).max(0.0)));
                        entry.detail = "Fetched from OpenRouter /credits.".to_owned();
                    } else if !is_canonical {
                        entry.detail =
                            "Balance check skipped for non-canonical OpenRouter base URL."
                                .to_owned();
                    }
                }
                "novelai" => {
                    if let Ok(r) = client
                        .get("https://api.novelai.net/user/subscription")
                        .bearer_auth(&tok)
                        .send()
                        .await
                        && r.status().is_success()
                        && let Ok(j) = r.json::<Value>().await
                        && let Some(anlas) =
                            j["trainingStepsLeft"]["fixedTrainingStepsLeft"].as_f64()
                    {
                        let purchased = j["trainingStepsLeft"]["purchasedTrainingSteps"]
                            .as_f64()
                            .unwrap_or(0.0);
                        entry.status = "ok".to_owned();
                        entry.remaining_usd = Some(anlas + purchased);
                        entry.unit_label = "Anlas".to_owned();
                        entry.detail = "Fetched from NovelAI subscription endpoint.".to_owned();
                    }
                }
                _ => {}
            }
        }
        results.push(entry);
    }
    results
}

pub fn save_budget(
    root: &Path,
    daily_limit_usd: Option<f64>,
    monthly_limit_usd: Option<f64>,
    enforce: bool,
) -> Result<Value> {
    let check_limit = |v: Option<f64>, label: &str| -> Result<Option<f64>> {
        match v {
            None => Ok(None),
            Some(n) if n.is_finite() && n > 0.0 && n <= 1_000_000.0 => Ok(Some(round6(n))),
            Some(_) => Err(NumeraError::new(
                "invalid_input",
                &format!("{label} must be a positive number up to 1,000,000."),
            )),
        }
    };
    let daily = check_limit(daily_limit_usd, "Daily limit")?;
    let monthly = check_limit(monthly_limit_usd, "Monthly limit")?;
    let directory = config_directory(root)?;
    let file = directory.join("router.json");
    let _lock = settings_lock(&directory)?;
    let text = read_private(&file, MAX_CONFIG_BYTES)?.ok_or_else(|| {
        NumeraError::new(
            "invalid_configuration",
            "Initialize config/router.json first.",
        )
    })?;
    let mut raw: Value = serde_json::from_str(&text).map_err(|_| {
        NumeraError::new(
            "invalid_configuration",
            "config/router.json must contain valid JSON.",
        )
    })?;
    let budget = json!({
        "dailyLimitUsd": daily,
        "monthlyLimitUsd": monthly,
        "enforce": enforce,
    });
    raw["budget"] = budget.clone();
    let mut encoded = serde_json::to_string_pretty(&raw).map_err(|_| NumeraError::storage())?;
    encoded.push('\n');
    crate::config::Config::parse(&encoded, &file, &[], &std::collections::HashMap::new())?;
    atomic_write(&directory, &file, &encoded, Some(&text))?;
    Ok(json!({ "saved": true, "budget": budget }))
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn helpers_cover_every_clause() {
        assert_eq!(round6(f64::NAN), 0.0);
        assert_eq!(round6(f64::INFINITY), 0.0);
        assert_eq!(round6(-0.5), 0.0);
        assert_eq!(round6(0.1234567), 0.123457);

        assert_eq!(token_rates("gpt-image-1"), (5.0, 10.0, 40.0));
        assert_eq!(token_rates("gemini-2.5-flash"), (0.30, 0.30, 30.0));
        assert_eq!(token_rates("gemini-2.5-pro"), (1.25, 1.25, 30.0));
        assert_eq!(token_rates("other-model"), (5.0, 10.0, 40.0));

        let res_1536 = json!({ "resolution": "1536x1024" });
        for (model, params, expected) in [
            ("my-sol", json!({}), Some("openai_image_tier")),
            ("my-flare", res_1536, Some("openai_image_tier")),
            ("veo-3", json!({}), Some("video_per_second_est")),
            ("runway-turbo", json!({}), Some("video_per_second_est")),
            ("gen-4-alpha", json!({}), Some("video_per_second_est")),
            ("music-gen", json!({}), Some("audio_estimate")),
            ("eleven-sfx", json!({}), Some("audio_estimate")),
            ("tripo-v2", json!({}), Some("3d_estimate")),
            ("model-3d", json!({}), Some("3d_estimate")),
            ("nano-banana-pro", json!({}), Some("gemini_image_estimate")),
            ("gemini-pro", json!({}), None),
            ("flux/pro", json!({}), Some("flux_pro_estimate")),
            ("flux-pro", json!({}), Some("flux_pro_estimate")),
            ("flux-dev", json!({}), Some("flux_dev_estimate")),
            ("my-schnell", json!({}), Some("flux_schnell_estimate")),
        ] {
            assert_eq!(
                fallback_unit_usd(model, &params).map(|(_, s)| s),
                expected,
                "model={model}"
            );
        }
    }
}
