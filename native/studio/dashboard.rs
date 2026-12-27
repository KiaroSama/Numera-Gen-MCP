//! Overview (`/home`) page. Providers Hub lives in `providers.rs`.
use super::{
    Html, Result, Studio,
    forms::url,
    icons,
    shell::{frame, icon, rows, string, tag},
};
use crate::router::{catalog, usage};
use maud::html;
use serde_json::json;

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
        let total_providers = catalog::get().map_or(45, |c| c.providers.len());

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
                                p { "Pick any of the " (total_providers) " catalog providers or attach a local ComfyUI workflow." }
                                a.btn.primary href="providers" { "Browse providers" }
                            }
                        } @else {
                            div.prov-strip {
                                @for (name, c) in &enabled_conns {
                                    @let conn_serde = c.to_serde().ok();
                                    @let chip_brand = crate::router::brand::resolve_route_brand(
                                        conn_serde.as_ref(),
                                        None,
                                        c["defaultModel"].as_str().unwrap_or(""),
                                    );
                                    @let pid = chip_brand.provider_id.clone();
                                    @let cfg_count = crate::error::array(&c["configuredModels"]).len();
                                    @let count = if cfg_count > 0 { cfg_count } else if c["defaultModel"].as_str().is_some_and(|s| !s.is_empty()) { 1 } else { 0 };
                                    a.prov-chip href=(url("create", &[("connection", name)])) {
                                        (icons::route_badge(&chip_brand, "md", &pid))
                                        div {
                                            strong { (*name) }
                                            small { (pid) " · " (count) (if count == 1 { " model" } else { " models" }) }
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
                                    @let jconn = string(item, "connection");
                                    @let jconn_serde = snapshot.config.value["connections"][jconn].to_serde().ok();
                                    @let jrec_serde = self.app.store.lock().ok().and_then(|s| s.get(jid).ok()).and_then(|r| r.value.to_serde().ok());
                                    @let jmodel = jrec_serde.as_ref().and_then(|r| r["requested_model"].as_str()).unwrap_or("");
                                    @let jbrand = crate::router::brand::resolve_route_brand(jconn_serde.as_ref(), jrec_serde.as_ref(), jmodel);
                                    a.job href=(url("jobs", &[("id", jid)])) {
                                        div.job-id {
                                            (icons::route_badge(&jbrand, "sm", &jbrand.provider_id))
                                            div.job-meta {
                                                strong { (jconn) }
                                                small { (jid) }
                                            }
                                        }
                                        (tag(string(item, "status")))
                                        @let n_files = item["output_count"].as_u64().unwrap_or(0);
                                        span.hint { (n_files) (if n_files == 1 { " file" } else { " files" }) }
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
                        @let out_root = self.canonical_output_root();
                        div.gallery.compact {
                            @for item in recent_outputs {
                                (self.output_tile_with_root(item, out_root.as_deref()))
                            }
                        }
                    }
                }
            },
        ))
    }
}
