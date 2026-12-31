//! Core JSON API handlers for Studio bootstrap, library, usage, handoff, storage, tools, relay, and help.
use super::{Result, Studio, invalid};
use crate::{
    compat::value::json as compat_json,
    config::managed,
    error::NumeraError,
    files::output::strip_windows_unc,
    router::{catalog, storage, typed, usage, usage_report},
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

fn usage_filter(params: &BTreeMap<String, String>) -> Result<usage_report::UsageFilter> {
    let date = |key: &str| -> Result<Option<String>> {
        let Some(value) = params.get(key).filter(|v| !v.is_empty()) else {
            return Ok(None);
        };
        if !usage_report::is_valid_date(value) {
            return Err(invalid("Usage dates must be valid YYYY-MM-DD dates."));
        }
        Ok(Some(value.clone()))
    };
    let from_date = date("from")?;
    let to_date = date("to")?;
    if let (Some(from), Some(to)) = (&from_date, &to_date)
        && from > to
    {
        return Err(invalid("Usage start date must not follow the end date."));
    }
    Ok(usage_report::UsageFilter {
        range: "custom".into(),
        from_date,
        to_date,
        ..Default::default()
    })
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
            let kind_ok =
                kind.is_none_or(|k| k == "all" || row["kind"].as_str().unwrap_or("image") == k);
            let search_ok = search.is_empty()
                || ["prompt", "model", "provider", "output_id"]
                    .iter()
                    .any(|key| {
                        row[*key]
                            .as_str()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .contains(search)
                    });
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

fn escape_usage_csv_cell(s: &str) -> String {
    // Quoting alone does not prevent spreadsheet formula execution.
    let formula =
        s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r', '\n']);
    let escaped = s.replace('"', "\"\"");
    format!("\"{}{}\"", if formula { "'" } else { "" }, escaped)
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
                row["icon"] =
                    super::icons::icon_meta(row["provider"].as_str().unwrap_or("generic"));
            }
            let summary = usage::summarize_usage(&store, &snap.config.value)?;
            (jobs, outputs, summary)
        };
        let connections = self.api_connections().await?["connections"].take();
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
                    store
                        .list_outputs_enriched(start, size)?
                        .into_iter()
                        .map(|v| typed(&v))
                        .collect()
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
                record["icon_url"] = json!(
                    receipt.value["icon_url"]
                        .as_str()
                        .or_else(|| receipt.value["iconUrl"].as_str())
                );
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
        let filter = usage_filter(params)?;
        let summary = {
            let store = locked(&self.app.store)?;
            usage_report::summarize_filtered(&store, &snap.config.value, &filter)?
        };
        let balances = if params.get("balances").map(String::as_str) == Some("1") {
            usage::fetch_provider_balances(&snap.config, &snap.env, &snap.runtime).await
        } else {
            Vec::new()
        };
        let mut out = serde_json::to_value(&summary).map_err(|_| NumeraError::runtime())?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("total_cost_usd".to_owned(), json!(summary.period_cost_usd));
            obj.insert("history_complete".to_owned(), json!(true));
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
        let filter = usage_filter(params)?;
        let summary = {
            let store = locked(&self.app.store)?;
            usage_report::summarize_filtered_for_export(&store, &snap.config.value, &filter)?
        };
        let mut csv = String::from(
            "timestamp,provider,connection,model,outputs,cost_usd,cost_source,status\n",
        );
        let esc = escape_usage_csv_cell;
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
            .map(|i| {
                json!({"output_id": i.to_string(), "kind": "image",
                "model": if i >= 600 { "old-model" } else { "new-model" }})
            })
            .collect();
        let read = |start: u32, size: u32| -> Result<Vec<Value>> {
            Ok(rows
                .iter()
                .skip(start as usize)
                .take(size as usize + 1)
                .cloned()
                .collect())
        };
        let (total, page) = library_page(read, Some("image"), "old-model", 10, 20).unwrap();
        assert_eq!(total, 50);
        assert_eq!(page.len(), 20);
        assert_eq!(page[0]["output_id"], "610");
        let (total, page) = library_page(read, None, "", 640, 20).unwrap();
        assert_eq!(total, 650);
        assert_eq!(page.len(), 10);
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

        let empty = BTreeMap::new();
        assert!(usage_filter(&empty).unwrap().from_date.is_none());
        let mut params = BTreeMap::from([("from".into(), "2026-12-25".into())]);
        assert_eq!(
            usage_filter(&params).unwrap().from_date.as_deref(),
            Some("2026-12-25")
        );
        params.insert("to".into(), "2026-12-20".into());
        assert!(usage_filter(&params).is_err());
        params.insert("to".into(), "2026-13-40".into());
        assert!(usage_filter(&params).is_err());
        assert_eq!(escape_usage_csv_cell("=1+1"), "\"'=1+1\"");
        assert_eq!(escape_usage_csv_cell("a,b"), "\"a,b\"");
    }
}
