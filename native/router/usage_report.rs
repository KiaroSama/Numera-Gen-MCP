//! Time-range filtered usage & cost analytics (OmniRoute Cost Overview / Analytics parity).
use super::usage::{
    BudgetStatus, ProviderBalance, RecentSpend, compute_budget_status, resolve_actual_cost,
};
use crate::{error::Result, jobs::Store};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;

fn round6(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 {
        0.0
    } else {
        (v * 1_000_000.0).round() / 1_000_000.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct UsageFilter {
    /// Preset: `"24h" | "7d" | "30d" | "90d" | "all" | "custom"`.
    pub range: String,
    /// Inclusive UTC start date `YYYY-MM-DD`.
    pub from_date: Option<String>,
    /// Inclusive UTC end date `YYYY-MM-DD`.
    pub to_date: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetailedGroupSpend {
    pub key: String,
    pub provider: String,
    pub requests: u64,
    pub outputs: u64,
    pub cost_usd: f64,
    pub avg_cost_usd: f64,
    pub share_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DailySpendBucket {
    pub date: String,
    pub requests: u64,
    pub outputs: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilteredUsageSummary {
    pub range: String,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub utc_date: String,
    pub utc_month: String,
    pub period_cost_usd: f64,
    pub daily_cost_usd: f64,
    pub monthly_cost_usd: f64,
    pub request_count: u64,
    pub costed_requests: u64,
    pub output_count: u64,
    pub avg_cost_per_output_usd: Option<f64>,
    pub by_provider: Vec<DetailedGroupSpend>,
    pub by_model: Vec<DetailedGroupSpend>,
    pub daily_series: Vec<DailySpendBucket>,
    pub available_providers: Vec<String>,
    pub available_models: Vec<String>,
    pub recent: Vec<RecentSpend>,
    pub budget: BudgetStatus,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub balances: Vec<ProviderBalance>,
}

pub(crate) fn is_valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && s.parse::<jiff::civil::Date>().is_ok()
}

fn days_ago_utc(days: i64) -> String {
    let now = jiff::Timestamp::now().as_second();
    let target = jiff::Timestamp::from_second(now.saturating_sub(days * 86_400))
        .unwrap_or_else(|_| jiff::Timestamp::now());
    target.to_string().get(..10).unwrap_or("").to_owned()
}

pub fn resolve_bounds(
    filter: &UsageFilter,
    today: &str,
) -> (String, Option<String>, Option<String>) {
    match filter.range.as_str() {
        "24h" | "1d" => (
            "24h".to_owned(),
            Some(today.to_owned()),
            Some(today.to_owned()),
        ),
        "7d" => (
            "7d".to_owned(),
            Some(days_ago_utc(6)),
            Some(today.to_owned()),
        ),
        "30d" => (
            "30d".to_owned(),
            Some(days_ago_utc(29)),
            Some(today.to_owned()),
        ),
        "90d" => (
            "90d".to_owned(),
            Some(days_ago_utc(89)),
            Some(today.to_owned()),
        ),
        "custom" => {
            let from = filter
                .from_date
                .as_deref()
                .filter(|s| is_valid_date(s))
                .map(str::to_owned);
            let to = filter
                .to_date
                .as_deref()
                .filter(|s| is_valid_date(s))
                .map(str::to_owned);
            ("custom".to_owned(), from, to)
        }
        _ => ("all".to_owned(), None, None),
    }
}

pub fn summarize_filtered(
    store: &Store,
    config: &crate::compat::value::Value,
    filter: &UsageFilter,
) -> Result<FilteredUsageSummary> {
    summarize_filtered_inner(store, config, filter, false)
}

pub(crate) fn summarize_filtered_for_export(
    store: &Store,
    config: &crate::compat::value::Value,
    filter: &UsageFilter,
) -> Result<FilteredUsageSummary> {
    summarize_filtered_inner(store, config, filter, true)
}

fn summarize_filtered_inner(
    store: &Store,
    config: &crate::compat::value::Value,
    filter: &UsageFilter,
    export_all: bool,
) -> Result<FilteredUsageSummary> {
    let now_rfc = crate::time_utc::rfc3339_millis();
    let utc_date = now_rfc.get(..10).unwrap_or("").to_owned();
    let utc_month = now_rfc.get(..7).unwrap_or("").to_owned();
    let (range_norm, from_opt, to_opt) = resolve_bounds(filter, &utc_date);
    let prov_filter = filter.provider.as_deref().filter(|s| !s.trim().is_empty());
    let model_filter = filter.model.as_deref().filter(|s| !s.trim().is_empty());

    let receipts = store.list_receipts_for_usage()?;
    let cfg_serde = config.to_serde().unwrap_or_else(|_| json!({}));
    let connections = cfg_serde["connections"].as_object();

    let mut period_cost = 0.0;
    let mut daily_cost = 0.0;
    let mut monthly_cost = 0.0;
    let mut request_count = 0u64;
    let mut costed_requests = 0u64;
    let mut output_count = 0u64;
    let mut by_provider: BTreeMap<String, (u64, u64, f64)> = BTreeMap::new();
    let mut by_model: BTreeMap<(String, String), (u64, u64, f64)> = BTreeMap::new();
    let mut daily_map: BTreeMap<String, (u64, u64, f64)> = BTreeMap::new();
    let mut avail_providers = std::collections::BTreeSet::new();
    let mut avail_models = std::collections::BTreeSet::new();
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
        let day = ts.get(..10).unwrap_or("").to_owned();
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

        let (cost_opt, source) = if let Some(stored) = r["cost_usd"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
        {
            (
                Some(stored),
                r["cost_source"].as_str().unwrap_or("stored").to_owned(),
            )
        } else if outputs > 0 || r.get("usage").is_some() {
            let usage_serde = r.get("usage").and_then(|u| u.to_serde().ok());
            let model_ref = crate::router::usage::lookup_catalog_model_for(&provider, &model_id);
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

        // Track global daily/monthly budget regardless of UI filters.
        if let Some(cost) = cost_opt {
            if ts.starts_with(&utc_date) {
                daily_cost += cost;
            }
            if ts.starts_with(&utc_month) {
                monthly_cost += cost;
            }
        }

        avail_providers.insert(provider.clone());
        avail_models.insert(model_id.clone());

        if let Some(pf) = prov_filter
            && !provider.eq_ignore_ascii_case(pf)
        {
            continue;
        }
        if let Some(mf) = model_filter
            && !model_id
                .to_ascii_lowercase()
                .contains(&mf.to_ascii_lowercase())
        {
            continue;
        }
        if let Some(ref from) = from_opt
            && (day.is_empty() || day.as_str() < from.as_str())
        {
            continue;
        }
        if let Some(ref to) = to_opt
            && (day.is_empty() || day.as_str() > to.as_str())
        {
            continue;
        }

        request_count += 1;
        output_count += outputs;
        let cost_val = cost_opt.unwrap_or(0.0);
        if cost_opt.is_some() {
            period_cost += cost_val;
            costed_requests += 1;
        }

        if !day.is_empty() {
            let d = daily_map.entry(day).or_insert((0, 0, 0.0));
            d.0 += 1;
            d.1 += outputs;
            d.2 = round6(d.2 + cost_val);
        }

        let pe = by_provider.entry(provider.clone()).or_insert((0, 0, 0.0));
        pe.0 += 1;
        pe.1 += outputs;
        pe.2 = round6(pe.2 + cost_val);

        let me = by_model
            .entry((model_id.clone(), provider.clone()))
            .or_insert((0, 0, 0.0));
        me.0 += 1;
        me.1 += outputs;
        me.2 = round6(me.2 + cost_val);

        if export_all || (recent.len() < 40 && (outputs > 0 || cost_opt.is_some())) {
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

    let denom = period_cost.max(0.0000001);
    let mut providers_vec: Vec<DetailedGroupSpend> = by_provider
        .into_iter()
        .map(|(p, (reqs, outs, cost))| DetailedGroupSpend {
            key: p.clone(),
            provider: p,
            requests: reqs,
            outputs: outs,
            cost_usd: round6(cost),
            avg_cost_usd: if outs > 0 {
                round6(cost / outs as f64)
            } else if reqs > 0 {
                round6(cost / reqs as f64)
            } else {
                0.0
            },
            share_pct: if period_cost > 0.0 {
                (cost / denom * 1000.0).round() / 10.0
            } else {
                0.0
            },
        })
        .collect();
    providers_vec.sort_by(|a, b| {
        b.cost_usd
            .total_cmp(&a.cost_usd)
            .then_with(|| b.requests.cmp(&a.requests))
    });

    let mut models_vec: Vec<DetailedGroupSpend> = by_model
        .into_iter()
        .map(|((m, p), (reqs, outs, cost))| DetailedGroupSpend {
            key: m,
            provider: p,
            requests: reqs,
            outputs: outs,
            cost_usd: round6(cost),
            avg_cost_usd: if outs > 0 {
                round6(cost / outs as f64)
            } else if reqs > 0 {
                round6(cost / reqs as f64)
            } else {
                0.0
            },
            share_pct: if period_cost > 0.0 {
                (cost / denom * 1000.0).round() / 10.0
            } else {
                0.0
            },
        })
        .collect();
    models_vec.sort_by(|a, b| {
        b.cost_usd
            .total_cmp(&a.cost_usd)
            .then_with(|| b.requests.cmp(&a.requests))
    });

    let daily_series: Vec<DailySpendBucket> = daily_map
        .into_iter()
        .rev()
        .take(31)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|(date, (requests, outputs, cost))| DailySpendBucket {
            date,
            requests,
            outputs,
            cost_usd: round6(cost),
        })
        .collect();

    let budget = compute_budget_status(&config["budget"], daily_cost, monthly_cost);
    let avg = if output_count > 0 && period_cost > 0.0 {
        Some(round6(period_cost / output_count as f64))
    } else {
        None
    };

    Ok(FilteredUsageSummary {
        range: range_norm,
        from_date: from_opt,
        to_date: to_opt,
        utc_date,
        utc_month,
        period_cost_usd: round6(period_cost),
        daily_cost_usd: round6(daily_cost),
        monthly_cost_usd: round6(monthly_cost),
        request_count,
        costed_requests,
        output_count,
        avg_cost_per_output_usd: avg,
        by_provider: providers_vec,
        by_model: models_vec,
        daily_series,
        available_providers: avail_providers.into_iter().collect(),
        available_models: avail_models.into_iter().collect(),
        recent,
        budget,
        balances: Vec::new(),
    })
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

pub fn export_csv(summary: &FilteredUsageSummary) -> String {
    let mut out = String::from(
        "type,provider,model,requests,outputs,avg_cost_usd,total_cost_usd,share_pct\n",
    );
    for m in &summary.by_model {
        out.push_str(&format!(
            "model,{},{},{},{},{:.6},{:.6},{:.1}\n",
            csv_escape(&m.provider),
            csv_escape(&m.key),
            m.requests,
            m.outputs,
            m.avg_cost_usd,
            m.cost_usd,
            m.share_pct
        ));
    }
    for p in &summary.by_provider {
        out.push_str(&format!(
            "provider,{},,{},{},{:.6},{:.6},{:.1}\n",
            csv_escape(&p.provider),
            p.requests,
            p.outputs,
            p.avg_cost_usd,
            p.cost_usd,
            p.share_pct
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_time_ranges_and_escapes_csv() {
        for (input, expected) in [
            ("24h", "24h"),
            ("1d", "24h"),
            ("7d", "7d"),
            ("30d", "30d"),
            ("90d", "90d"),
            ("all", "all"),
            ("other", "all"),
        ] {
            let (r, f, t) = resolve_bounds(
                &UsageFilter {
                    range: input.into(),
                    ..Default::default()
                },
                "2026-12-24",
            );
            assert_eq!(r, expected);
            if expected == "all" {
                assert!(f.is_none() && t.is_none());
            } else {
                assert!(f.is_some() && t.as_deref() == Some("2026-12-24"));
            }
        }
        let (r2, f2, t2) = resolve_bounds(
            &UsageFilter {
                range: "custom".into(),
                from_date: Some("2026-12-01".into()),
                to_date: Some("bad-date".into()),
                ..Default::default()
            },
            "2026-12-24",
        );
        assert_eq!(r2, "custom");
        assert_eq!(f2.as_deref(), Some("2026-12-01"));
        assert_eq!(t2, None);
        assert_eq!(round6(f64::NAN), 0.0);
        assert_eq!(round6(-1.0), 0.0);
        assert_eq!(round6(0.1234567), 0.123457);
        assert_eq!(csv_escape("plain"), "plain");
        assert_eq!(csv_escape("a,b\"c"), "\"a,b\"\"c\"");
    }

    #[test]
    fn summarize_filtered_groups_filters_and_exports_csv() {
        let dir = std::env::temp_dir().join(format!("numera-urep-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut store = Store::open(&dir).unwrap();
        let today = crate::time_utc::rfc3339_millis();
        let cfg = crate::compat::value::json!({
            "connections": {
                "oa": {"provider": "openai", "adapter": "openai-images"},
                "fal1": {"provider": "fal", "adapter": "fal-queue"},
            }
        });
        let r1 = crate::compat::value::json!({
            "request_id": "r1",
            "status": "completed",
            "connection": "oa",
            "requested_model": "gpt-image-2",
            "updated_at": today,
            "cost_usd": 0.04,
            "cost_source": "stored",
            "outputs": [{"output_id": "o1"}],
        });
        let r2 = crate::compat::value::json!({
            "request_id": "r2",
            "status": "failed",
            "connection": "fal1",
            "model": "fal-ai/flux/dev",
            "created_at": "2020-01-01T00:00:00.000Z",
            "outputs": [],
        });
        let r3 = crate::compat::value::json!({
            "request_id": "r3",
            "status": "completed",
            "connection": "fal1",
            "requested_model": "fal-ai/flux/dev",
            "updated_at": today,
            "outputs": [{"output_id": "o3"}],
            "usage": {"total_cost_usd": 0.02},
        });
        for (id, rec) in [("r1", r1), ("r2", r2), ("r3", r3)] {
            store
                .prepare(crate::jobs::Receipt::new(rec), id, id)
                .unwrap();
        }
        let all = summarize_filtered(&store, &cfg, &UsageFilter::default()).unwrap();
        assert_eq!(all.request_count, 3);
        assert_eq!(all.by_provider.len(), 2);
        assert_eq!(all.by_model.len(), 2);
        let csv = export_csv(&all);
        assert!(csv.contains("model,openai,gpt-image-2"));
        assert!(csv.contains("provider,fal,"));

        let filtered = summarize_filtered(
            &store,
            &cfg,
            &UsageFilter {
                range: "24h".into(),
                provider: Some("openai".into()),
                model: Some("gpt-image-2".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(filtered.request_count, 1);
        assert_eq!(filtered.by_provider.len(), 1);
        let custom_window = summarize_filtered(
            &store,
            &cfg,
            &UsageFilter {
                range: "custom".into(),
                from_date: Some("2025-01-01".into()),
                to_date: Some("2025-12-31".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(custom_window.request_count, 0);
        let mismatch = summarize_filtered(
            &store,
            &cfg,
            &UsageFilter {
                provider: Some("nonexistent".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(mismatch.request_count, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
#[path = "usage_report_tests.rs"]
mod extra_tests;
