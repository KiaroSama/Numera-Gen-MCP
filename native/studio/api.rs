//! Core JSON API handlers for Studio bootstrap, library, usage, handoff, storage, tools, relay, and help.
use super::{Result, Studio, invalid};
use crate::{
    compat::value::json as compat_json,
    config::managed,
    error::NumeraError,
    files::output::strip_windows_unc,
    router::{catalog, storage, typed, usage},
    services::finalization::locked,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const REPO_URL: &str = "https://github.com/KiaroSama/Numera-Gen-MCP";

pub const WALLETS: [(&str, &str, &str); 8] = [
    (
        "Bitcoin",
        "BTC",
        "bc1qmth5m03pu5hujw5xw5jmywam3jj3sqwqupesdt",
    ),
    (
        "BEP20",
        "USDT / BNB / USDC",
        "0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef",
    ),
    (
        "TRC20",
        "USDT / TRX / USDC",
        "TWBA3xFTqgZAeAYMxqo85xWnzvty3DcAhw",
    ),
    ("ERC20", "ETH", "0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef"),
    (
        "TON",
        "TON",
        "UQCN8Umo_OfOWqImZetQsrNStPcmLkMAKajFyiCOhso23NDb",
    ),
    ("LTC", "LTC", "ltc1qntqnnrunadurnw4cshv3qgspywrueyyeyngwuy"),
    (
        "Solana",
        "SOL",
        "7B2wkczUjmkDhETwQuknBL8sUsbuV7nErxc317TmQuwR",
    ),
    (
        "Polygon",
        "POL",
        "0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef",
    ),
];

pub(super) fn clean_paths_in_json(value: &mut Value) {
    match value {
        Value::String(s) if s.starts_with(r"\\?\") => {
            *s = strip_windows_unc(s);
        }
        Value::Array(items) => {
            for item in items {
                clean_paths_in_json(item);
            }
        }
        Value::Object(map) => {
            for v in map.values_mut() {
                clean_paths_in_json(v);
            }
        }
        _ => {}
    }
}

fn compat_vec_to_json(items: Vec<crate::compat::value::Value>) -> Vec<Value> {
    items.into_iter().filter_map(|v| typed(&v).ok()).collect()
}

// The store returns one look-ahead row. Scan bounded pages without counting it twice.
fn library_page(
    mut read: impl FnMut(u32, u32) -> Result<Vec<Value>>,
    kind: Option<&str>,
    search: &str,
    offset: u32,
    limit: u32,
) -> Result<(usize, Vec<Value>)> {
    const PAGE: u32 = 128;
    let mut scanned = 0u32;
    let mut total = 0usize;
    let mut items = Vec::new();
    loop {
        let page = read(scanned, PAGE)?;
        let more = page.len() > PAGE as usize;
        for row in page.into_iter().take(PAGE as usize) {
            let kind_ok = kind.is_none_or(|k| k == "all" || row["kind"].as_str().unwrap_or("image") == k);
            let search_ok = search.is_empty() || ["prompt", "model", "provider", "output_id"]
                .iter()
                .any(|key| row[*key].as_str().unwrap_or("").to_ascii_lowercase().contains(search));
            if kind_ok && search_ok {
                if total >= offset as usize && items.len() < limit as usize {
                    items.push(row);
                }
                total += 1;
            }
        }
        if !more {
            break;
        }
        scanned = scanned.checked_add(PAGE).ok_or_else(NumeraError::runtime)?;
    }
    Ok((total, items))
}

fn filter_usage_window(summary: &mut usage::UsageSummary, from: Option<&str>, to: Option<&str>) {
    if from.is_none() && to.is_none() {
        return;
    }
    summary.recent.retain(|r| {
        let day = r.timestamp.get(..10).unwrap_or("");
        from.is_none_or(|f| day >= f) && to.is_none_or(|t| day <= t)
    });
    let mut by_provider: BTreeMap<String, usage::GroupSpend> = BTreeMap::new();
    let mut by_model: BTreeMap<String, usage::GroupSpend> = BTreeMap::new();
    let mut total = 0.0;
    let mut costed = 0u64;
    let mut outputs = 0u64;
    for r in &summary.recent {
        outputs = outputs.saturating_add(r.outputs);
        let cost = r.cost_usd.unwrap_or(0.0);
        if r.cost_usd.is_some() {
            total += cost;
            costed = costed.saturating_add(1);
        }
        let p = by_provider
            .entry(r.provider.clone())
            .or_insert_with(|| usage::GroupSpend {
                key: r.provider.clone(),
                provider: r.provider.clone(),
                requests: 0,
                outputs: 0,
                cost_usd: 0.0,
            });
        p.requests = p.requests.saturating_add(1);
        p.outputs = p.outputs.saturating_add(r.outputs);
        p.cost_usd += cost;
        let mk = format!("{}::{}", r.provider, r.model);
        let m = by_model.entry(mk).or_insert_with(|| usage::GroupSpend {
            key: r.model.clone(),
            provider: r.provider.clone(),
            requests: 0,
            outputs: 0,
            cost_usd: 0.0,
        });
        m.requests = m.requests.saturating_add(1);
        m.outputs = m.outputs.saturating_add(r.outputs);
        m.cost_usd += cost;
    }
    summary.total_cost_usd = (total * 1_000_000.0).round() / 1_000_000.0;
    summary.request_count = summary.recent.len() as u64;
    summary.costed_requests = costed;
    summary.output_count = outputs;
    summary.avg_cost_per_output_usd =
        (outputs > 0).then_some(summary.total_cost_usd / outputs as f64);
    summary.by_provider = by_provider.into_values().collect();
    summary.by_model = by_model.into_values().collect();
}

impl Studio {
    pub(super) async fn api_bootstrap(&self, theme: &str) -> Result<Value> {
        let cat = catalog::get()?;
        let snap = self.app.current()?;
        let root = snap.runtime.root.clone();
        let gflow = self.cached_or_fast_gflow_status(&root);
        let (jobs, outputs, summary) = {
            let store = locked(&self.app.store)?;
            let mut jobs = compat_vec_to_json(store.list_jobs(None, 0, 12)?);
            let mut outputs = compat_vec_to_json(store.list_outputs_enriched(0, 12)?);
            jobs.truncate(12);
            outputs.truncate(12);
            for row in jobs.iter_mut().chain(outputs.iter_mut()) {
                row["icon"] = super::icons::icon_meta(row["provider"].as_str().unwrap_or("generic"));
            }
            let summary = usage::summarize_usage(&store, &snap.config.value)?;
            (jobs, outputs, summary)
        };
        let conns = self
            .app
            .call("list_connections", compat_json!({}), &self.app.stop)
            .await
            .ok()
            .and_then(|v| typed(&v).ok())
            .unwrap_or_else(|| json!({"connections": []}));
        let mut connections = conns["connections"].as_array().cloned().unwrap_or_default();
        for c in &mut connections {
            super::api_providers::enrich_connection(c);
        }
        let mut out_clean = json!(outputs);
        clean_paths_in_json(&mut out_clean);
        Ok(json!({
            "version": crate::build_identity::VERSION,
            "product": crate::build_identity::PRODUCT,
            "repo_url": REPO_URL,
            "theme": theme,
            "csrf": self.csrf,
            "base": self.prefix,
            "provider_count": cat.providers.len(),
            "route_count": cat.all().count(),
            "connections": connections,
            "recent_jobs": jobs,
            "recent_outputs": out_clean,
            "usage_summary": summary,
            "gflow": gflow,
            "managed_config": managed::is_managed(&snap.config, &root),
        }))
    }

    pub(super) async fn api_library_list(
        &self,
        params: &BTreeMap<String, String>,
    ) -> Result<Value> {
        let offset = params
            .get("offset")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);
        let limit = params
            .get("limit")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(48)
            .clamp(1, 200);
        let filter_kind = params.get("kind").map(|s| s.to_ascii_lowercase());
        let search = params
            .get("q")
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let (total, mut items) = {
            let store = locked(&self.app.store)?;
            library_page(
                |start, size| {
                    store.list_outputs_enriched(start, size)?.into_iter().map(|v| typed(&v)).collect()
                },
                filter_kind.as_deref(),
                &search,
                offset,
                limit,
            )?
        };
        for item in &mut items {
            clean_paths_in_json(item);
            if let Some(prov) = item["provider"].as_str().map(str::to_owned) {
                item["icon"] = super::icons::icon_meta(&prov);
            }
        }
        Ok(json!({
            "total": total,
            "offset": offset,
            "limit": limit,
            "items": items,
        }))
    }

    pub(super) async fn api_library_detail(&self, id: &str) -> Result<Value> {
        if Uuid::parse_str(id).is_err() {
            return Err(invalid("Select a valid output ID."));
        }
        let store = locked(&self.app.store)?;
        let mut record = typed(&store.output(id)?)?;
        clean_paths_in_json(&mut record);
        let req_id = record["request_id"].as_str().unwrap_or("").to_owned();
        if !req_id.is_empty()
            && let Some(meta) = store.receipt_meta_for_request(&req_id)
        {
            let receipt = store.get(&req_id)?;
            let provider = receipt.value["provider"].as_str().unwrap_or("generic");
            let status = receipt.status();
            record["receipt_meta"] = json!({
                "provider": provider,
                "model": meta.0,
                "connection": meta.1,
                "cost_usd": meta.2,
                "cost_source": meta.3,
                "status": status,
            });
            for key in ["provider", "model", "connection", "cost_usd", "cost_source"] {
                if record.get(key).is_none_or(Value::is_null) {
                    record[key] = record["receipt_meta"][key].clone();
                }
            }
            if record.get("icon_url").is_none() {
                record["icon_url"] = json!(receipt.value["icon_url"].as_str()
                    .or_else(|| receipt.value["iconUrl"].as_str()));
            }
        }
        if let Some(prov) = record["provider"].as_str().map(str::to_owned) {
            record["icon"] = super::icons::icon_meta(&prov);
        }
        Ok(record)
    }

    pub(super) async fn api_library_delete(&self, id: &str) -> Result<Value> {
        if Uuid::parse_str(id).is_err() {
            return Err(invalid("Select a valid output ID."));
        }
        let snap = self.app.current()?;
        let store = locked(&self.app.store)?;
        let res = crate::files::output::delete_owned_output(&snap.config.value, &store, id)?;
        typed(&res)
    }

    pub(super) async fn api_usage(&self, params: &BTreeMap<String, String>) -> Result<Value> {
        let snap = self.app.current()?;
        let mut summary = {
            let store = locked(&self.app.store)?;
            usage::summarize_usage(&store, &snap.config.value)?
        };
        let from = params
            .get("from")
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        let to = params
            .get("to")
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        filter_usage_window(&mut summary, from, to);
        let balances = if params.get("balances").map(String::as_str) == Some("1") {
            usage::fetch_provider_balances(&snap.config, &snap.env, &snap.runtime).await
        } else {
            Vec::new()
        };
        let mut out = serde_json::to_value(&summary).map_err(|_| NumeraError::runtime())?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("balances".to_owned(), json!(balances));
        }
        Ok(out)
    }

    pub(super) async fn api_usage_save_budget(&self, body: &Value) -> Result<Value> {
        let snap = self.app.current()?;
        let daily = body["daily_limit_usd"].as_f64();
        let monthly = body["monthly_limit_usd"].as_f64();
        let enforce = body["enforce"].as_bool().unwrap_or(false);
        usage::save_budget(&snap.runtime.root, daily, monthly, enforce)
    }

    pub(super) async fn api_usage_csv(&self, params: &BTreeMap<String, String>) -> Result<String> {
        let snap = self.app.current()?;
        let mut summary = {
            let store = locked(&self.app.store)?;
            usage::summarize_usage(&store, &snap.config.value)?
        };
        let from = params
            .get("from")
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        let to = params
            .get("to")
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        filter_usage_window(&mut summary, from, to);
        let mut csv = String::from(
            "timestamp,provider,connection,model,outputs,cost_usd,cost_source,status\n",
        );
        let esc = |s: &str| {
            let safe = s.replace('"', "\"\"");
            format!("\"{safe}\"")
        };
        for r in summary.recent {
            let cost = r.cost_usd.map(|c| format!("{c:.6}")).unwrap_or_default();
            csv.push_str(&format!(
                "{},{},{},{},{},{},{},{}\n",
                esc(&r.timestamp),
                esc(&r.provider),
                esc(&r.connection),
                esc(&r.model),
                r.outputs,
                cost,
                esc(&r.cost_source),
                esc(&r.status)
            ));
        }
        Ok(csv)
    }

    pub(super) async fn api_storage(&self) -> Result<Value> {
        let snap = self.app.current()?;
        let mut v = storage::clean(&snap.runtime, false)?;
        clean_paths_in_json(&mut v);
        Ok(v)
    }

    pub(super) async fn api_storage_cleanup(&self) -> Result<Value> {
        let snap = self.app.current()?;
        let mut v = storage::clean(&snap.runtime, true)?;
        clean_paths_in_json(&mut v);
        Ok(v)
    }

    pub(super) async fn api_tools(&self) -> Result<Value> {
        let res = self
            .app
            .call("router_catalog", compat_json!({}), &self.app.stop)
            .await?;
        typed(&res)
    }

    pub(super) async fn api_handoff(&self, params: &BTreeMap<String, String>) -> Result<Value> {
        let profile = params
            .get("profile")
            .or_else(|| params.get("host"))
            .map(String::as_str)
            .filter(|s| {
                matches!(
                    *s,
                    "comic-builder"
                        | "comic-colorizer"
                        | "revayat-comic"
                        | "revayat-novel"
                        | "revayat-scientific"
                )
            })
            .unwrap_or("comic-builder");
        let args = match profile {
            "comic-builder" | "comic-colorizer" => {
                compat_json!({ "profile": profile, "references": [] })
            }
            "revayat-comic" => compat_json!({ "profile": profile, "variant": "clean", "zones": 0 }),
            "revayat-novel" => {
                compat_json!({ "profile": profile, "block_id": "sample-1", "asset_id": "asset-1" })
            }
            _ => compat_json!({ "profile": profile }),
        };
        let res = self.app.call("plan_handoff", args, &self.app.stop).await?;
        let mut v = typed(&res)?;
        clean_paths_in_json(&mut v);
        Ok(v)
    }

    pub(super) async fn api_help(&self) -> Result<Value> {
        let log_dir = self
            .app
            .current()
            .ok()
            .and_then(|s| {
                s.config.value["logging"]["directory"]
                    .as_str()
                    .map(strip_windows_unc)
            })
            .unwrap_or_default();
        let wallets: Vec<Value> = WALLETS
            .iter()
            .map(|(network, asset, address)| {
                json!({
                    "network": network,
                    "asset": asset,
                    "address": address,
                })
            })
            .collect();
        Ok(json!({
            "product": crate::build_identity::PRODUCT,
            "version": crate::build_identity::VERSION,
            "repo_url": REPO_URL,
            "releases_url": format!("{REPO_URL}/releases"),
            "issues_url": format!("{REPO_URL}/issues"),
            "log_dir": log_dir,
            "wallets": wallets,
            "diagnostics": [
                { "label": "Check readiness", "command": "Numera-Gen readiness" },
                { "label": "Google Flow status", "command": "Numera-Gen gflow status" },
                { "label": "MCP stdio server", "command": "Numera-Gen mcp" },
            ],
        }))
    }

    pub(super) async fn api_relay_status(&self) -> Result<Value> {
        let snap = self.app.current()?;
        let relay = snap
            .config
            .value
            .get("relay")
            .and_then(|v| typed(v).ok())
            .unwrap_or_else(|| json!({}));
        Ok(json!({
            "relay": relay,
            "managed": managed::is_managed(&snap.config, &snap.runtime.root),
        }))
    }

    pub(super) async fn api_relay_save(&self, body: &Value) -> Result<Value> {
        let snap = self.app.current()?;
        let enabled = body["enabled"].as_bool().unwrap_or(false);
        let url = body["url"].as_str().unwrap_or("").trim();
        let args = compat_json!({
            "action": "relay",
            "enabled": enabled,
            "url": url,
        });
        let res = self
            .app
            .call("configure_connection", args, &self.app.stop)
            .await;
        match res {
            Ok(v) => typed(&v),
            Err(_) => {
                let mut v = json!({
                    "saved": false,
                    "hint": "Use CLI `Numera-Gen relay configure` to update relay settings."
                });
                if !managed::is_managed(&snap.config, &snap.runtime.root) {
                    v["hint"] = json!("Unmanaged config file: edit config/router.json directly.");
                }
                Ok(v)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_page_finds_old_outputs_and_counts_without_lookahead_duplicates() {
        let rows: Vec<Value> = (0..650)
            .map(|i| json!({"output_id": i.to_string(), "kind": "image",
                "model": if i >= 600 { "old-model" } else { "new-model" }}))
            .collect();
        let read = |start: u32, size: u32| -> Result<Vec<Value>> {
            Ok(rows.iter().skip(start as usize).take(size as usize + 1).cloned().collect())
        };
        let (total, page) = library_page(read, Some("image"), "old-model", 10, 20).unwrap();
        assert_eq!(total, 50);
        assert_eq!(page.len(), 20);
        assert_eq!(page[0]["output_id"], "610");
        let (total, page) = library_page(read, None, "", 640, 20).unwrap();
        assert_eq!(total, 650);
        assert_eq!(page.len(), 10);
    }

    fn sample_summary() -> usage::UsageSummary {
        usage::UsageSummary {
            utc_date: "2026-12-29".into(),
            utc_month: "2026-12".into(),
            total_cost_usd: 0.05,
            daily_cost_usd: 0.05,
            monthly_cost_usd: 0.05,
            request_count: 2,
            costed_requests: 1,
            output_count: 1,
            avg_cost_per_output_usd: Some(0.05),
            by_provider: vec![],
            by_model: vec![],
            recent: vec![
                usage::RecentSpend {
                    request_id: "r1".into(),
                    timestamp: "2026-12-20T10:00:00Z".into(),
                    provider: "openai".into(),
                    icon_url: None,
                    connection: "oa".into(),
                    model: "gpt-image-2".into(),
                    outputs: 1,
                    cost_usd: Some(0.05),
                    cost_source: "provider".into(),
                    status: "completed".into(),
                },
                usage::RecentSpend {
                    request_id: "r2".into(),
                    timestamp: "2026-12-28T10:00:00Z".into(),
                    provider: "fal".into(),
                    icon_url: None,
                    connection: "fal".into(),
                    model: "fal-ai/flux/dev".into(),
                    outputs: 0,
                    cost_usd: None,
                    cost_source: "unknown".into(),
                    status: "failed".into(),
                },
            ],
            budget: usage::BudgetStatus {
                daily_limit_usd: None,
                monthly_limit_usd: None,
                enforce: false,
                daily_spent_usd: 0.0,
                monthly_spent_usd: 0.0,
                daily_pct: None,
                monthly_pct: None,
                daily_remaining_usd: None,
                monthly_remaining_usd: None,
                warning: false,
                exceeded: false,
            },
        }
    }

    #[test]
    fn clean_paths_and_usage_window_cover_all_branches() {
        let mut v = json!({
            "a": r"\\?\G:\out\1.png",
            "b": [r"\\?\C:\x.png", "plain", 12],
            "c": { "nested": r"\\?\D:\y.png" }
        });
        clean_paths_in_json(&mut v);
        assert_eq!(v["a"], r"G:\out\1.png");
        assert_eq!(v["b"][0], r"C:\x.png");
        assert_eq!(v["b"][1], "plain");
        assert_eq!(v["c"]["nested"], r"D:\y.png");

        let mut none = sample_summary();
        filter_usage_window(&mut none, None, None);
        assert_eq!(none.request_count, 2);

        let mut from_only = sample_summary();
        filter_usage_window(&mut from_only, Some("2026-12-25"), None);
        assert_eq!(from_only.request_count, 1);
        assert_eq!(from_only.output_count, 0);
        assert!(from_only.avg_cost_per_output_usd.is_none());

        let mut to_only = sample_summary();
        filter_usage_window(&mut to_only, None, Some("2026-12-25"));
        assert_eq!(to_only.request_count, 1);
        assert_eq!(to_only.output_count, 1);
        assert_eq!(to_only.by_provider.len(), 1);
        assert_eq!(to_only.by_model.len(), 1);
    }
}
