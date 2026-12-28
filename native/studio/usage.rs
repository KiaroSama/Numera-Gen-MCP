//! OmniRoute-parity Usage & Costs analytics page (`/usage`) with time-range & per-model breakdown.
use super::{
    Form, Html, Reply, Result, Studio, binary,
    forms::url,
    icons,
    shell::{frame, icon, tag},
};
use crate::router::{
    usage::{self, ProviderBalance},
    usage_report::{self, UsageFilter},
};
use hyper::{body::Bytes, header};
use maud::html;
use serde_json::json;

fn money(v: f64) -> String {
    if v >= 100.0 {
        format!("${v:.2}")
    } else if v == 0.0 || v >= 0.001 {
        format!("${v:.4}")
    } else {
        format!("${v:.6}")
    }
}

fn bar_class(pct: f64) -> &'static str {
    if pct >= 100.0 {
        "budget-fill bad"
    } else if pct >= 80.0 {
        "budget-fill warn"
    } else {
        "budget-fill"
    }
}

fn parse_filter(q: &Form) -> UsageFilter {
    UsageFilter {
        range: q.opt("range").unwrap_or("30d").to_ascii_lowercase(),
        from_date: q.opt("from").map(str::to_owned),
        to_date: q.opt("to").map(str::to_owned),
        provider: q.opt("provider").map(str::to_owned),
        model: q.opt("model").map(str::to_owned),
    }
}

impl Studio {
    pub(super) fn usage_export(&self, q: &Form) -> Result<Reply> {
        let snapshot = self.app.current()?;
        let filter = parse_filter(q);
        let summary = {
            let store = self
                .app
                .store
                .lock()
                .map_err(|_| crate::error::NumeraError::storage())?;
            usage_report::summarize_filtered(&store, &snapshot.config.value, &filter)?
        };
        let (mime, filename, body) = if q.get("export") == "csv" {
            (
                "text/csv; charset=utf-8",
                "numera-usage.csv",
                usage_report::export_csv(&summary),
            )
        } else {
            (
                "application/json; charset=utf-8",
                "numera-usage.json",
                serde_json::to_string_pretty(&summary).unwrap_or_else(|_| "{}".to_owned()),
            )
        };
        let mut reply = binary(mime, Bytes::from(body))?;
        let cd = format!("attachment; filename=\"{filename}\"");
        super::insert(&mut reply, header::CONTENT_DISPOSITION, &cd)?;
        Ok(reply)
    }

    pub(super) async fn usage_page(&self, q: &Form) -> Result<Html> {
        self.usage_page_with_notice(q, None).await
    }

    pub(super) async fn usage_page_with_notice(
        &self,
        q: &Form,
        notice: Option<&str>,
    ) -> Result<Html> {
        let snapshot = self.app.current()?;
        let filter = parse_filter(q);
        let summary = {
            let store = self
                .app
                .store
                .lock()
                .map_err(|_| crate::error::NumeraError::storage())?;
            usage_report::summarize_filtered(&store, &snapshot.config.value, &filter)?
        };
        let balances: Vec<ProviderBalance> = if q.get("refresh_balance") == "1" {
            usage::fetch_provider_balances(&snapshot.config, &snapshot.env, &snapshot.runtime).await
        } else {
            Vec::new()
        };
        let b = &summary.budget;
        let max_day = summary
            .daily_series
            .iter()
            .map(|d| d.cost_usd)
            .fold(0.0_f64, f64::max)
            .max(0.000001);
        let range_pills = [
            ("24h", "24h"),
            ("7d", "7 Days"),
            ("30d", "30 Days"),
            ("90d", "90 Days"),
            ("all", "All Time"),
            ("custom", "Custom"),
        ];
        let export_csv_url = url(
            "usage",
            &[
                ("export", "csv"),
                ("range", &summary.range),
                ("from", summary.from_date.as_deref().unwrap_or("")),
                ("to", summary.to_date.as_deref().unwrap_or("")),
                ("provider", filter.provider.as_deref().unwrap_or("")),
                ("model", filter.model.as_deref().unwrap_or("")),
            ],
        );
        let export_json_url = url(
            "usage",
            &[
                ("export", "json"),
                ("range", &summary.range),
                ("from", summary.from_date.as_deref().unwrap_or("")),
                ("to", summary.to_date.as_deref().unwrap_or("")),
                ("provider", filter.provider.as_deref().unwrap_or("")),
                ("model", filter.model.as_deref().unwrap_or("")),
            ],
        );

        Ok(frame(
            "usage",
            "Usage & Costs",
            html! {
                @if let Some(msg) = notice {
                    p.okbox role="status" { (msg) }
                }
                @if b.exceeded {
                    p.warnbox role="alert" {
                        "Spending cap reached. "
                        @if b.enforce { "Hard enforcement is ON — new paid requests are blocked." }
                        @else { "Soft warning mode is active — requests proceed with a warning." }
                    }
                }

                section.sheet {
                    div.between {
                        nav.pillbar aria-label="Time range" {
                            @for (val, lbl) in range_pills {
                                a.pill aria-current=[(summary.range == val).then_some("true")] href=(url("usage", &[("range", val), ("provider", filter.provider.as_deref().unwrap_or("")), ("model", filter.model.as_deref().unwrap_or(""))])) { (lbl) }
                            }
                        }
                        div.actions {
                            a.btn.small.ghost href=(export_csv_url) download { (icon("download")) "CSV" }
                            a.btn.small.ghost href=(export_json_url) download { (icon("download")) "JSON" }
                        }
                    }
                    form.filters.filters-grid action="usage" method="get" {
                        input type="hidden" name="range" value=(summary.range);
                        @if summary.range == "custom" {
                            label { "From (UTC)" input type="date" name="from" value=(summary.from_date.as_deref().unwrap_or("")); }
                            label { "To (UTC)" input type="date" name="to" value=(summary.to_date.as_deref().unwrap_or("")); }
                        }
                        label { "Provider"
                            select name="provider" {
                                option value="" { "All providers" }
                                @for p in &summary.available_providers {
                                    option value=(p) selected[filter.provider.as_deref() == Some(p.as_str())] { (p) }
                                }
                            }
                        }
                        label.grow { "Model filter" input type="search" name="model" value=(filter.model.as_deref().unwrap_or("")) placeholder="Filter by model ID"; }
                        div.filter-actions {
                            button.primary type="submit" { "Apply" }
                            a.btn.small.ghost href="usage" { "Reset" }
                        }
                    }
                }

                section.kpi-grid aria-label="Spend summary" {
                    article.kpi {
                        div.kpi-top { span{"Selected period"} (icon("dollar")) }
                        strong { (money(summary.period_cost_usd)) }
                        small { (summary.costed_requests) " / " (summary.request_count) " jobs in window" }
                    }
                    article.kpi {
                        div.kpi-top { span{"Today (UTC)"} (icon("usage")) }
                        strong { (money(summary.daily_cost_usd)) }
                        small {
                            (summary.utc_date)
                            @if let Some(lim) = b.daily_limit_usd {
                                " · Cap " (money(lim)) " (" (b.daily_pct.unwrap_or(0.0).round()) "%)"
                            } @else { " · No daily cap set" }
                        }
                    }
                    article.kpi {
                        div.kpi-top { span{"This month (" (summary.utc_month) ")"} (icon("usage")) }
                        strong { (money(summary.monthly_cost_usd)) }
                        small {
                            @if let Some(lim) = b.monthly_limit_usd {
                                "Cap " (money(lim)) " · " (b.monthly_pct.unwrap_or(0.0).round()) "%"
                            } @else { "No monthly cap set" }
                        }
                    }
                    article.kpi {
                        div.kpi-top { span{"Avg cost / output"} (icon("image")) }
                        strong { (summary.avg_cost_per_output_usd.map_or("—".to_owned(), money)) }
                        small { (summary.output_count) " outputs in window" }
                    }
                }

                    @if !summary.daily_series.is_empty() {
                    section.sheet {
                        div.between {
                            h2 { "Daily spend trend" }
                            span.hint.mono { "Peak " (money(max_day)) }
                        }
                        div.chart-bars role="img" aria-label="Daily spend bar chart" {
                            @for day in &summary.daily_series {
                                @let h = (day.cost_usd / max_day * 100.0).clamp(4.0, 100.0);
                                div.chart-col title=(format!("{}: {} ({} req, {} out)", day.date, money(day.cost_usd), day.requests, day.outputs)) {
                                    div.chart-bar-wrap {
                                        @let pct_bucket = ((h.round() as u32).clamp(5, 100) + 2) / 5 * 5;
                                        @let bar_cls = format!("chart-bar bar-h-{}", pct_bucket.min(100));
                                        div class=(bar_cls) {}
                                    }
                                    span.chart-lbl { (day.date.get(5..).unwrap_or(&day.date)) }
                                }
                            }
                        }
                    }
                }

                section.sheet {
                    h2 { "Breakdown by model (" (summary.by_model.len()) ")" }
                    @if summary.by_model.is_empty() {
                        p.hint { "No requests match this time range and filter." }
                    } @else {
                        div.table-wrap {
                            table.data {
                                thead { tr { th{"Model"} th{"Provider"} th{"Requests"} th{"Outputs"} th{"Avg Cost"} th{"Total"} th{"Share"} } }
                                tbody {
                                    @for m in &summary.by_model {
                                        tr {
                                            td.mono { (m.key) }
                                            td { div.modelhead { (icons::badge(&m.provider, "sm", &m.provider)) span { (m.provider) } } }
                                            td { (m.requests) }
                                            td { (m.outputs) }
                                            td.mono { (money(m.avg_cost_usd)) }
                                            td.mono { strong { (money(m.cost_usd)) } }
                                            td {
                                                div.spend-cell {
                                                    span.mono { (format!("{:.1}%", m.share_pct)) }
                                                    progress.spend-meter aria-label=(format!("{:.1}% share", m.share_pct)) max="100" value=(format!("{:.1}", m.share_pct.clamp(0.0, 100.0))) {}
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div.dash-grid {
                    section.sheet {
                        h2 { "Breakdown by provider" }
                        @if summary.by_provider.is_empty() {
                            p.hint { "No provider spend in this period." }
                        } @else {
                            div.table-wrap {
                                table.data {
                                    thead { tr { th{"Provider"} th{"Jobs"} th{"Outputs"} th{"Avg"} th{"Total"} th{"Share"} } }
                                    tbody {
                                        @for p in &summary.by_provider {
                                            tr {
                                                td { div.modelhead { (icons::badge(&p.provider, "sm", &p.provider)) span { (p.provider) } } }
                                                td { (p.requests) }
                                                td { (p.outputs) }
                                                td.mono { (money(p.avg_cost_usd)) }
                                                td.mono { strong { (money(p.cost_usd)) } }
                                                td {
                                                    div.spend-cell {
                                                        span.mono { (format!("{:.1}%", p.share_pct)) }
                                                        progress.spend-meter aria-label=(format!("{:.1}% share", p.share_pct)) max="100" value=(format!("{:.1}", p.share_pct.clamp(0.0, 100.0))) {}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    section.sheet {
                        div.between {
                            h2 { "Spending caps" }
                            (tag(if b.daily_limit_usd.is_none() && b.monthly_limit_usd.is_none() {
                                "no_cap"
                            } else if b.enforce {
                                "enabled"
                            } else {
                                "warning"
                            }))
                        }
                        @if let Some(lim) = b.daily_limit_usd {
                            @let pct = b.daily_pct.unwrap_or(0.0).min(100.0);
                            div.budget-bar-wrap {
                                div.between { strong { "Daily budget" } span.mono { (money(b.daily_spent_usd)) " / " (money(lim)) } }
                                progress class=(bar_class(pct)) max="100" value=(format!("{pct:.1}")) { (format!("{pct:.0}%")) }
                            }
                        }
                        @if let Some(lim) = b.monthly_limit_usd {
                            @let pct = b.monthly_pct.unwrap_or(0.0).min(100.0);
                            div.budget-bar-wrap {
                                div.between { strong { "Monthly budget" } span.mono { (money(b.monthly_spent_usd)) " / " (money(lim)) } }
                                progress class=(bar_class(pct)) max="100" value=(format!("{pct:.1}")) { (format!("{pct:.0}%")) }
                            }
                        }
                        form.stack method="post" action="action" {
                            (self.security("budget_save"))
                            div.pair {
                                label { "Daily cap (USD)" input type="number" step="0.01" min="0" name="daily_limit_usd" value=[b.daily_limit_usd.map(|v| format!("{v:.2}"))] placeholder="e.g. 5.00"; }
                                label { "Monthly cap (USD)" input type="number" step="0.01" min="0" name="monthly_limit_usd" value=[b.monthly_limit_usd.map(|v| format!("{v:.2}"))] placeholder="e.g. 50.00"; }
                            }
                            label.check {
                                input type="checkbox" name="enforce" value="yes" checked[b.enforce];
                                "Hard-block new paid submissions when a cap is reached"
                            }
                            div.actions { button.primary type="submit" { "Save budget caps" } }
                        }
                    }
                }

                section.sheet {
                    div.between {
                        h2 { "Provider balances & credits" }
                        a.btn.small href="usage?refresh_balance=1" { "Refresh balances" }
                    }
                    @if balances.is_empty() {
                        p.hint { "Checks read-only credit endpoints (OpenRouter /credits, NovelAI Anlas) without sending any generation." }
                    } @else {
                        div.balance-grid {
                                    @for entry in &balances {
                                        @let conn_serde = snapshot.config.value["connections"][&entry.connection].to_serde().ok();
                                        @let bbrand = crate::router::brand::resolve_route_brand(conn_serde.as_ref(), None, "");
                                        article.balance-card {
                                            div.between {
                                                div.modelhead { (icons::route_badge(&bbrand, "sm", &entry.provider)) strong { (entry.connection) } }
                                        (tag(&entry.status))
                                    }
                                    @if let Some(rem) = entry.remaining_usd {
                                        strong { @if entry.unit_label == "USD" { (money(rem)) } @else { (format!("{rem:.0} {}", entry.unit_label)) } }
                                    } @else { strong { "—" } }
                                    small.hint { (entry.detail) }
                                }
                            }
                        }
                    }
                }

                section.sheet {
                    h2 { "Recent costed requests" }
                    @if summary.recent.is_empty() {
                        p.hint { "No costed receipts in this period." }
                    } @else {
                        div.table-wrap {
                            table.data {
                                thead { tr { th{"Connection"} th{"Model"} th{"Outputs"} th{"Cost"} th{"Source"} th{"Status"} th{"Time"} } }
                                tbody {
                                    @for r in &summary.recent {
                                        @let rrec = json!({"provider": &r.provider, "icon_url": &r.icon_url});
                                        @let rbrand = crate::router::brand::resolve_route_brand(None, Some(&rrec), &r.model);
                                        tr {
                                            td { div.modelhead { (icons::route_badge(&rbrand, "sm", &r.provider)) a href=(url("jobs", &[("id", &r.request_id)])) { (r.connection) } } }
                                            td.mono { (r.model) }
                                            td { (r.outputs) }
                                            td.mono { (r.cost_usd.map_or("—".to_owned(), money)) }
                                            td { (tag(&r.cost_source)) }
                                            td { (tag(&r.status)) }
                                            td.mono { (r.timestamp.get(..19).unwrap_or(&r.timestamp)) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            },
        ))
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn usage_formatters_cover_every_tier() {
        assert_eq!(money(0.0), "$0.0000");
        assert_eq!(money(0.0005), "$0.000500");
        assert_eq!(money(0.25), "$0.2500");
        assert_eq!(money(12.5), "$12.5000");
        assert_eq!(bar_class(50.0), "budget-fill");
        assert_eq!(bar_class(85.0), "budget-fill warn");
        assert_eq!(bar_class(100.0), "budget-fill bad");
    }
}
