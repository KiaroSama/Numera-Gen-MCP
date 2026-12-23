//! OmniRoute-inspired Overview (`/home`) and Providers Hub (`/providers`) pages.
use super::{
    Form, Html, Result, Studio,
    forms::url,
    icons,
    shell::{external, frame, icon, rows, string, tag},
};
use crate::router::{catalog, usage};
use maud::html;
use serde_json::json;
use std::collections::BTreeSet;

fn provider_summary(id: &str) -> (usize, BTreeSet<String>, Option<String>, bool, bool) {
    let Ok(cat) = catalog::get() else {
        return (0, BTreeSet::new(), None, false, false);
    };
    let mut count = 0usize;
    let mut outputs = BTreeSet::new();
    let mut max_tier: Option<String> = None;
    let mut has_api = false;
    let mut has_local = false;
    for model in cat.group(id) {
        count += 1;
        for out in model.outputs() {
            outputs.insert(out.to_owned());
        }
        match model.availability() {
            "api" => has_api = true,
            "local_workflow" => has_local = true,
            _ => {}
        }
        if max_tier.is_none() {
            if let Some(arr) = model.limits["resolutions"].as_array()
                && let Some(last) = arr
                    .iter()
                    .rev()
                    .filter_map(|v| v.as_str())
                    .find(|s| !s.eq_ignore_ascii_case("auto"))
            {
                max_tier = Some(last.to_owned());
            } else if let Some(arr) = model.limits["sizes"].as_array()
                && let Some(last) = arr
                    .iter()
                    .rev()
                    .filter_map(|v| v.as_str())
                    .find(|s| !s.eq_ignore_ascii_case("auto"))
            {
                max_tier = Some(last.to_owned());
            } else if let Some(side) = model.limits["max_side"].as_u64() {
                max_tier = Some(format!("{side}px"));
            }
        }
    }
    (count, outputs, max_tier, has_api, has_local)
}

fn format_usd(v: f64) -> String {
    if v >= 1.0 {
        format!("${v:.2}")
    } else if v > 0.0 {
        format!("${v:.4}")
    } else {
        "$0.00".to_owned()
    }
}

impl Studio {
    pub(super) async fn home_page(&self) -> Result<Html> {
        let snapshot = self.app.current()?;
        let cfg = &snapshot.config.value;
        let conns = cfg["connections"].as_object();
        let enabled_conns: Vec<(&str, &crate::compat::value::Value)> = conns
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        let name = k.checked_str().ok()?;
                        (v["enabled"] == true).then_some((name, v))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let summary = self
            .app
            .store
            .lock()
            .ok()
            .and_then(|s| usage::summarize_usage(&s, cfg).ok());
        let outputs_resp = self.call("list_outputs", json!({"limit": 6})).await?;
        let jobs_resp = self.call("list_jobs", json!({"limit": 6})).await?;
        let recent_outputs = rows(&outputs_resp, "outputs");
        let recent_jobs = rows(&jobs_resp, "jobs");
        let total_providers = catalog::get().map_or(32, |c| c.providers.len());

        let today_spend = summary.as_ref().map_or(0.0, |s| s.daily_cost_usd);
        let month_spend = summary.as_ref().map_or(0.0, |s| s.monthly_cost_usd);
        let avg_cost = summary.as_ref().and_then(|s| s.avg_cost_per_output_usd);
        let total_outputs = summary.as_ref().map_or(0, |s| s.output_count);

        Ok(frame(
            "home",
            "Overview",
            html! {
                section.kpi-grid aria-label="Workspace metrics" {
                    article.kpi {
                        div.kpi-top { span{"Connected providers"} (icon("providers")) }
                        strong { (enabled_conns.len()) " / " (total_providers) }
                        small { a href="providers" { "Open Providers Hub →" } }
                    }
                    article.kpi {
                        div.kpi-top { span{"Today's spend (UTC)"} (icon("dollar")) }
                        strong { (format_usd(today_spend)) }
                        small { "Month: " (format_usd(month_spend)) }
                    }
                    article.kpi {
                        div.kpi-top { span{"Saved originals"} (icon("library")) }
                        strong { (total_outputs) }
                        small { a href="library" { "Browse Library →" } }
                    }
                    article.kpi {
                        div.kpi-top { span{"Avg cost / output"} (icon("usage")) }
                        strong { (avg_cost.map_or("—".to_owned(), format_usd)) }
                        small { a href="usage" { "Usage & Caps →" } }
                    }
                }

                div.dash-grid {
                    section.sheet {
                        div.between {
                            h2 { "Connected routes" }
                            div.actions {
                                a.btn.small href="providers" { "All " (total_providers) " providers" }
                                a.btn.small.primary href="setup" { (icon("plus")) "Add" }
                            }
                        }
                        @if enabled_conns.is_empty() {
                            div.blank {
                                (icon("connections"))
                                h2 { "Connect your first provider" }
                                p { "Pick any of the 32 catalog providers or attach a local ComfyUI workflow." }
                                a.btn.primary href="providers" { "Browse providers" }
                            }
                        } @else {
                            div.prov-strip {
                                @for (name, c) in &enabled_conns {
                                    @let pid = icons::infer_provider_id(
                                        c["provider"].as_str().unwrap_or(""),
                                        c["adapter"].as_str().unwrap_or(""),
                                        c["defaultModel"].as_str().unwrap_or(""),
                                    );
                                    @let count = crate::error::array(&c["configuredModels"]).len();
                                    a.prov-chip href=(url("create", &[("connection", name)])) {
                                        (icons::badge(&pid, "md", &pid))
                                        div {
                                            strong { (*name) }
                                            small { (pid) " · " (count) " models" }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    section.sheet {
                        div.between {
                            h2 { "Recent jobs" }
                            a.btn.small href="jobs" { "Jobs & Logs" }
                        }
                        @if recent_jobs.is_empty() {
                            p.hint { "No submitted jobs yet." }
                        } @else {
                            div.joblist {
                                @for item in recent_jobs {
                                    @let jid = string(item, "request_id");
                                    a.job href=(url("jobs", &[("id", jid)])) {
                                        div.job-id {
                                            strong { (string(item, "connection")) }
                                            small { (jid) }
                                        }
                                        (tag(string(item, "status")))
                                        span.hint { (item["output_count"].as_u64().unwrap_or(0)) " files" }
                                    }
                                }
                            }
                        }
                    }
                }

                section.sheet {
                    div.between {
                        h2 { "Recent outputs" }
                        a.btn.small href="library" { "Open Library" }
                    }
                    @if recent_outputs.is_empty() {
                        p.hint { "Completed generations appear here with verified byte previews." }
                    } @else {
                        div.gallery.compact {
                            @for item in recent_outputs {
                                (self.output_tile(item))
                            }
                        }
                    }
                }
            },
        ))
    }

    pub(super) fn providers_page(&self, q: &Form) -> Result<Html> {
        let cat = catalog::get()?;
        let snapshot = self.app.current()?;
        let connections = snapshot.config.value["connections"].as_object();
        let active_filter = q.opt("cat").unwrap_or("all").to_ascii_lowercase();
        let search = q.get("query").trim().to_ascii_lowercase();

        let mut connected_providers: BTreeSet<String> = BTreeSet::new();
        let mut conn_by_provider: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        if let Some(map) = connections {
            for (k, v) in map {
                if v["enabled"] != true {
                    continue;
                }
                let Ok(name) = k.checked_str() else {
                    continue;
                };
                let pid = icons::infer_provider_id(
                    v["provider"].as_str().unwrap_or(""),
                    v["adapter"].as_str().unwrap_or(""),
                    v["defaultModel"].as_str().unwrap_or(""),
                );
                connected_providers.insert(pid.clone());
                conn_by_provider
                    .entry(pid)
                    .or_insert_with(|| name.to_owned());
                if let Some(raw_p) = v["provider"].as_str().filter(|s| !s.is_empty()) {
                    connected_providers.insert(raw_p.to_owned());
                    conn_by_provider
                        .entry(raw_p.to_owned())
                        .or_insert_with(|| name.to_owned());
                }
            }
        }

        let total = cat.providers.len();
        let mut api_total = 0usize;
        let mut web_total = 0usize;
        let mut cards = Vec::new();
        for p in &cat.providers {
            let (mcount, outputs, max_tier, has_api, has_local) = provider_summary(&p.id);
            if has_api || has_local || p.base.is_some() {
                api_total += 1;
            } else {
                web_total += 1;
            }
            let is_connected = connected_providers.contains(&p.id);
            let matches_cat = match active_filter.as_str() {
                "connected" => is_connected,
                "image" => outputs.contains("image"),
                "video" => outputs.contains("video"),
                "audio" => outputs.contains("audio"),
                "3d" => outputs.contains("3d"),
                "local" => {
                    has_local
                        || matches!(
                            p.id.as_str(),
                            "comfyui" | "openrouter" | "deepinfra" | "custom"
                        )
                }
                _ => true,
            };
            let matches_search = search.is_empty()
                || p.name.to_ascii_lowercase().contains(&search)
                || p.id.to_ascii_lowercase().contains(&search)
                || p.note
                    .as_deref()
                    .is_some_and(|n| n.to_ascii_lowercase().contains(&search));
            if matches_cat && matches_search {
                cards.push((
                    p,
                    mcount,
                    outputs,
                    max_tier,
                    has_api,
                    has_local,
                    is_connected,
                ));
            }
        }

        let pills = [
            ("all", format!("All ({total})")),
            (
                "connected",
                format!("Connected ({})", connected_providers.len()),
            ),
            ("image", "Image".into()),
            ("video", "Video".into()),
            ("audio", "Audio".into()),
            ("3d", "3D".into()),
            ("local", "Local & Gateways".into()),
        ];

        Ok(frame(
            "providers",
            "Providers",
            html! {
                section.kpi-grid aria-label="Provider inventory" {
                    article.kpi {
                        div.kpi-top { span{"Total providers"} (icon("providers")) }
                        strong { (total) }
                        small { "Catalog checked " (catalog::CHECKED) }
                    }
                    article.kpi {
                        div.kpi-top { span{"Connected now"} (icon("connections")) }
                        strong { (connected_providers.len()) }
                        small { a href="connections" { "Manage connections →" } }
                    }
                    article.kpi {
                        div.kpi-top { span{"API / local ready"} (icon("check")) }
                        strong { (api_total) }
                        small { "Direct HTTP or ComfyUI" }
                    }
                    article.kpi {
                        div.kpi-top { span{"Website / docs"} (icon("external")) }
                        strong { (web_total) }
                        small { "Manual or pending contract" }
                    }
                }

                form.filters action="providers" method="get" {
                    label.grow {
                        "Search providers"
                        input type="search" name="query" placeholder="OpenAI, fal, Kling, NovelAI, 3D..." value=(q.get("query")) maxlength="120";
                    }
                    input type="hidden" name="cat" value=(active_filter);
                    button.primary type="submit" { "Filter" }
                    a.btn href="relay" { (icons::badge("cloudflare", "sm", "Cloudflare")) "Cloudflare Relay" }
                }

                nav.pillbar aria-label="Provider categories" {
                    @for (key, lbl) in &pills {
                        @let href = if q.get("query").is_empty() {
                            url("providers", &[("cat", key)])
                        } else {
                            url("providers", &[("cat", key), ("query", q.get("query"))])
                        };
                        a.pill aria-current=[(*key == active_filter.as_str()).then_some("true")] href=(href) { (lbl) }
                    }
                }

                @if cards.is_empty() {
                    section.blank {
                        (icon("providers"))
                        h2 { "No matching providers" }
                        p { "Clear your search or choose another category filter." }
                        a.btn href="providers" { "Show all providers" }
                    }
                } @else {
                    section.provider-grid aria-label="Provider directory" {
                        @for (p, mcount, outputs, max_tier, has_api, has_local, is_connected) in cards {
                            @let dot_class = if is_connected {
                                "status-dot ok"
                            } else if has_api || has_local || p.base.is_some() {
                                "status-dot warn"
                            } else {
                                "status-dot"
                            };
                            @let status_text = if is_connected {
                                "Connected"
                            } else if has_local {
                                "Local server"
                            } else if has_api || p.base.is_some() {
                                "API ready"
                            } else {
                                "Website only"
                            };
                            @let existing_conn = conn_by_provider.get(&p.id);
                            article.provider-card {
                                div.provider-card-head {
                                    div.provider-card-id {
                                        (icons::badge(&p.id, "md", &p.name))
                                        div {
                                            strong { (p.name) }
                                            small { (p.id) @if let Some(base) = &p.base { " · " (base.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("")) } }
                                        }
                                    }
                                    span class=(dot_class) title=(status_text) aria-label=(status_text) {}
                                }
                                div.modes {
                                    @for out in &outputs {
                                        span { (super::shell::label(out)) }
                                    }
                                    @if outputs.is_empty() {
                                        span { "Custom" }
                                    }
                                    @if let Some(tier) = &max_tier {
                                        span { (tier) }
                                    }
                                }
                                div.provider-card-meta {
                                    span { (mcount) " catalog models" }
                                    span { "· " (status_text) }
                                }
                                div.provider-card-foot {
                                    div.actions {
                                        @if let Some(cname) = existing_conn {
                                            a.btn.small.primary href=(url("create", &[("connection", cname)])) { "Create" }
                                        } @else if has_api || has_local || p.base.is_some() || p.id == "custom" {
                                            a.btn.small.primary href=(url("setup", &[("provider", &p.id)])) { "Configure" }
                                        }
                                        a.btn.small href=(url("models", &[("provider", &p.id)])) { "Models" }
                                    }
                                    (external(&p.docs, "Docs"))
                                }
                            }
                        }
                    }
                }
            },
        ))
    }
}
