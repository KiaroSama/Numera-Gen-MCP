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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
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

/// Explicit per-route rates in USD per million tokens; never infer from a model name.
fn token_rates(model: Option<&Model>, model_id: &str) -> Option<(f64, f64, f64)> {
    let model = model.filter(|m| m.id == model_id)?;
    let rates = &model.limits["token_rates_usd"];
    let rate = |key: &str| rates[key].as_f64().filter(|v| v.is_finite() && *v >= 0.0);
    Some((
        rate("input_text")?,
        rate("input_image")?,
        rate("output_image")?,
    ))
}

pub fn infer_provider(conn_provider: &str, adapter: &str, _model_id: &str) -> String {
    crate::router::brand::resolve_serving_provider(conn_provider, adapter, "", "")
}

pub fn estimate_cost(model: Option<&Model>, model_id: &str, params: &Value) -> CostEstimate {
    let count = params["n"]
        .as_u64()
        .or_else(|| params["num_images"].as_u64())
        .or_else(|| params["number_of_images"].as_u64())
        .or_else(|| params["variants"].as_u64())
        .or_else(|| params["batchSize"].as_u64())
        .or_else(|| params["n_samples"].as_u64())
        .or_else(|| params["num_outputs"].as_u64())
        .unwrap_or(1)
        .max(1) as f64;
    if let Some(unit) = model
        .filter(|m| m.id == model_id)
        .and_then(|m| m.limits["unit_usd"].as_f64())
        && unit.is_finite()
        && unit >= 0.0
    {
        return CostEstimate {
            estimated_usd: Some(round6(unit * count)),
            source: "catalog_unit_usd".to_owned(),
            breakdown: format!("${unit:.4} × {count:.0} output(s)"),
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
    // Apply only explicit per-route rates to a complete, typed image-token breakdown.
    if let Some(u) = usage
        && let Some((text_in_rate, img_in_rate, img_out_rate)) = token_rates(model, model_id)
        && let (Some(text_in), Some(img_in), Some(img_out)) = (
            u["input_tokens_details"]["text_tokens"].as_u64(),
            u["input_tokens_details"]["image_tokens"].as_u64(),
            u["output_tokens_details"]["image_tokens"].as_u64(),
        )
    {
        let total = (text_in as f64 * text_in_rate
            + img_in as f64 * img_in_rate
            + img_out as f64 * img_out_rate)
            / 1_000_000.0;
        if total.is_finite() {
            return CostRecord {
                cost_usd: Some(round6(total)),
                source: "token_pricing".to_owned(),
                input_tokens,
                output_tokens,
            };
        }
    }
    // Only completed outputs can support an output-count estimate.
    let mut scaled_params = params.clone();
    scaled_params["n"] = json!(outputs_count);
    let est = if outputs_count == 0 {
        estimate_cost(None, model_id, &scaled_params)
    } else {
        estimate_cost(model, model_id, &scaled_params)
    };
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

/// Search-only helper for discovery. Billing and capabilities require the serving provider.
pub fn lookup_catalog_model(model_id: &str) -> Option<&'static Model> {
    catalog::get().ok()?.find_any(model_id)
}

/// Strictly resolve the exact `(serving_provider, model_id)` catalog entry without cross-provider borrowing.
pub fn lookup_catalog_model_for(provider: &str, model_id: &str) -> Option<&'static Model> {
    let cat = catalog::get().ok()?;
    let p = provider.trim();
    if p.is_empty() || p.eq_ignore_ascii_case("generic") || p.eq_ignore_ascii_case("custom") {
        return None;
    }
    cat.model(p, model_id).ok()
}

pub fn summarize_usage(
    store: &Store,
    config: &crate::compat::value::Value,
) -> Result<UsageSummary> {
    summarize_usage_inner(store, config, false).map(|(summary, _)| summary)
}

// The dashboard keeps historical spend separate from prospective admission exposure.
fn summarize_usage_inner(
    store: &Store,
    config: &crate::compat::value::Value,
    admission: bool,
) -> Result<(UsageSummary, (bool, bool))> {
    let today = crate::time_utc::rfc3339_millis();
    let utc_date = today.get(..10).unwrap_or("").to_owned();
    let utc_month = today.get(..7).unwrap_or("").to_owned();
    let receipts = store.list_receipts_for_usage()?;
    let cfg_serde = config.to_serde().unwrap_or_else(|_| json!({}));
    let connections = cfg_serde["connections"].as_object();

    let mut total_cost = 0.0;
    let mut daily_cost = 0.0;
    let mut monthly_cost = 0.0;
    let mut unknown_daily = false;
    let mut unknown_monthly = false;
    let mut costed_requests = 0u64;
    let mut total_outputs = 0u64;
    let mut by_provider: BTreeMap<String, GroupSpend> = BTreeMap::new();
    let mut by_model: BTreeMap<(String, String), GroupSpend> = BTreeMap::new();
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
        let mut ts = r["updated_at"]
            .as_str()
            .or_else(|| r["created_at"].as_str())
            .unwrap_or("")
            .to_owned();
        let outputs = r["outputs"].as_array().map_or(0u64, |a| a.len() as u64);
        let conn_obj = connections.and_then(|m| m.get(&connection));
        let receipt_provider = r["provider"].as_str().unwrap_or("");
        let conn_provider = conn_obj.and_then(|c| c["provider"].as_str()).unwrap_or("");
        let adapter = r["adapter"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| conn_obj.and_then(|c| c["adapter"].as_str()))
            .unwrap_or("");
        let base_url = conn_obj.and_then(|c| c["baseUrl"].as_str()).unwrap_or("");
        let engine = r["upstream_job"]["engine"].as_str().unwrap_or("");
        let provider = if receipt_provider.eq_ignore_ascii_case("generic") {
            "generic".to_owned()
        } else if !receipt_provider.is_empty() {
            crate::router::brand::resolve_serving_provider(
                receipt_provider,
                r["adapter"].as_str().unwrap_or(""),
                r["base_url"].as_str().unwrap_or(""),
                engine,
            )
        } else {
            crate::router::brand::resolve_serving_provider(conn_provider, adapter, base_url, engine)
        };

        let (mut cost_opt, source) = if let Some(stored) = r["cost_usd"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
        {
            (
                Some(stored),
                r["cost_source"].as_str().unwrap_or("stored").to_owned(),
            )
        } else if outputs > 0 || r.get("usage").is_some() {
            let usage_serde = r.get("usage").and_then(|u| u.to_serde().ok());
            let model_ref = lookup_catalog_model_for(&provider, &model_id);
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

        if admission && !r["budget_reservation"].is_null() {
            let outcome = r["generation_outcome"].as_str().unwrap_or("");
            let settled = matches!(outcome, "completed" | "failed" | "cancelled" | "incomplete")
                && matches!(source.as_str(), "provider_reported" | "token_pricing")
                && cost_opt.is_some();
            // A transport/response failure is not evidence of zero billing. Keep the
            // original estimate for the admission period; carry live jobs into the
            // current period as well. Never replace historical reported spend with a hold.
            if outcome != "not_submitted" && !settled {
                if matches!(status, "submitting" | "running" | "finalizing") {
                    ts = today.clone();
                } else {
                    let admitted = r["budget_reservation"]["admitted_at"]
                        .as_str()
                        .unwrap_or(&today);
                    if admitted > ts.as_str() || cost_opt.is_none() {
                        ts = admitted.to_owned();
                    }
                }
                if let Some(estimate) = r["budget_reservation"]["estimated_usd"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                {
                    cost_opt = Some(cost_opt.map_or(estimate, |cost| cost.max(estimate)));
                } else {
                    unknown_daily |= ts.starts_with(&utc_date);
                    unknown_monthly |= ts.starts_with(&utc_month);
                }
            }
        }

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

            let me = by_model
                .entry((provider.clone(), model_id.clone()))
                .or_insert(GroupSpend {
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
            let icon_url = r["icon_url"]
                .as_str()
                .or_else(|| r["iconUrl"].as_str())
                .filter(|s| crate::config::managed::check_icon_url(s).is_ok())
                .map(str::to_owned);
            recent.push(RecentSpend {
                request_id: req_id,
                timestamp: ts,
                provider,
                icon_url,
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

    Ok((
        UsageSummary {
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
        },
        (unknown_daily, unknown_monthly),
    ))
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
    check_budget_opt(store, config, Some(est_usd))
}

/// Checks daily/monthly caps with explicit unknown-price handling.
/// When `enforce == true` and a hard cap is active, an unknown price estimate blocks submission.
pub fn check_budget_opt(
    store: &Store,
    config: &crate::compat::value::Value,
    est_usd: Option<f64>,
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
    let Some(est_usd) = est_usd.filter(|v| v.is_finite() && *v >= 0.0) else {
        let msg = "No published price estimate exists for this model, so spending cap cannot be verified.";
        if enforce {
            return Err(NumeraError::new("budget_exceeded", msg));
        }
        return Ok(Some(msg.to_owned()));
    };
    let (summary, (unknown_daily, unknown_monthly)) = summarize_usage_inner(store, config, true)?;
    if (daily_lim.is_some() && unknown_daily) || (monthly_lim.is_some() && unknown_monthly) {
        let msg = "A previously admitted request has unresolved pricing; spending cap cannot be verified.";
        if enforce {
            return Err(NumeraError::new("budget_exceeded", msg));
        }
        return Ok(Some(msg.to_owned()));
    }
    if let Some(limit) = daily_lim
        && summary.daily_cost_usd + est_usd > limit
    {
        let msg = format!(
            "Daily budget cap (${limit:.2}) would be exceeded (spent or reserved ${:.4}, est. ${est_usd:.4}).",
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
            "Monthly budget cap (${limit:.2}) would be exceeded (spent or reserved ${:.4}, est. ${est_usd:.4}).",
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
        let base = conn["baseUrl"].as_str().unwrap_or("").trim_end_matches('/');
        let provider =
            crate::router::brand::resolve_serving_provider(conn_provider, adapter, base, "");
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
#[path = "usage_tests.rs"]
mod branch_tests;
