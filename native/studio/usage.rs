//! OmniRoute-inspired Usage, Costs, Provider Balances & Spending Caps page (`/usage`).
use super::{
    Form, Html, Result, Studio,
    forms::url,
    icons,
    shell::{frame, icon, tag},
};
use crate::router::usage::{self, ProviderBalance};
use maud::html;

fn money(v: f64) -> String {
    if v >= 10.0 {
        format!("${v:.2}")
    } else if v >= 0.01 {
        format!("${v:.4}")
    } else if v > 0.0 {
        format!("${v:.6}")
    } else {
        "$0.00".to_owned()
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

impl Studio {
    pub(super) async fn usage_page(&self, q: &Form) -> Result<Html> {
        self.usage_page_with_notice(q, None).await
    }

    pub(super) async fn usage_page_with_notice(
        &self,
        q: &Form,
        notice: Option<&str>,
    ) -> Result<Html> {
        let snapshot = self.app.current()?;
        let summary = {
            let store = self
                .app
                .store
                .lock()
                .map_err(|_| crate::error::NumeraError::storage())?;
            usage::summarize_usage(&store, &snapshot.config.value)?
        };
        let balances: Vec<ProviderBalance> = if q.get("refresh_balance") == "1" {
            usage::fetch_provider_balances(&snapshot.config, &snapshot.env, &snapshot.runtime).await
        } else {
            Vec::new()
        };
        let b = &summary.budget;
        let max_prov = summary
            .by_provider
            .first()
            .map_or(0.0_f64, |p| p.cost_usd)
            .max(0.000001);
        let max_model = summary
            .by_model
            .first()
            .map_or(0.0_f64, |m| m.cost_usd)
            .max(0.000001);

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
                        @if b.enforce { "Hard enforcement is ON — new paid requests will be blocked." }
                        @else { "Soft warning mode is active — requests still proceed with a warning." }
                    }
                }

                section.kpi-grid aria-label="Spend summary" {
                    article.kpi {
                        div.kpi-top { span{"Today (UTC " (summary.utc_date) ")"} (icon("dollar")) }
                        strong { (money(summary.daily_cost_usd)) }
                        small {
                            @if let Some(lim) = b.daily_limit_usd {
                                "Cap " (money(lim)) " · " (b.daily_pct.unwrap_or(0.0).round()) "%"
                            } @else {
                                "No daily cap set"
                            }
                        }
                    }
                    article.kpi {
                        div.kpi-top { span{"This month (" (summary.utc_month) ")"} (icon("usage")) }
                        strong { (money(summary.monthly_cost_usd)) }
                        small {
                            @if let Some(lim) = b.monthly_limit_usd {
                                "Cap " (money(lim)) " · " (b.monthly_pct.unwrap_or(0.0).round()) "%"
                            } @else {
                                "No monthly cap set"
                            }
                        }
                    }
                    article.kpi {
                        div.kpi-top { span{"Avg cost / output"} (icon("image")) }
                        strong { (summary.avg_cost_per_output_usd.map_or("—".to_owned(), money)) }
                        small { (summary.output_count) " total outputs" }
                    }
                    article.kpi {
                        div.kpi-top { span{"Total tracked spend"} (icon("check")) }
                        strong { (money(summary.total_cost_usd)) }
                        small { (summary.costed_requests) " / " (summary.request_count) " costed jobs" }
                    }
                }

                div.dash-grid {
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
                                div.between {
                                    strong { "Daily budget" }
                                    span.mono { (money(b.daily_spent_usd)) " / " (money(lim)) }
                                }
                                progress class=(bar_class(pct)) max="100" value=(format!("{pct:.1}")) { (format!("{pct:.0}%")) }
                            }
                        }
                        @if let Some(lim) = b.monthly_limit_usd {
                            @let pct = b.monthly_pct.unwrap_or(0.0).min(100.0);
                            div.budget-bar-wrap {
                                div.between {
                                    strong { "Monthly budget" }
                                    span.mono { (money(b.monthly_spent_usd)) " / " (money(lim)) }
                                }
                                progress class=(bar_class(pct)) max="100" value=(format!("{pct:.1}")) { (format!("{pct:.0}%")) }
                            }
                        }
                        form.stack method="post" action="action" {
                            (self.security("budget_save"))
                            div.pair {
                                label {
                                    "Daily cap (USD, blank = none)"
                                    input type="number" step="0.01" min="0" name="daily_limit_usd" value=[b.daily_limit_usd.map(|v| format!("{v:.2}"))] placeholder="e.g. 5.00";
                                }
                                label {
                                    "Monthly cap (USD, blank = none)"
                                    input type="number" step="0.01" min="0" name="monthly_limit_usd" value=[b.monthly_limit_usd.map(|v| format!("{v:.2}"))] placeholder="e.g. 50.00";
                                }
                            }
                            label.check {
                                input type="checkbox" name="enforce" value="yes" checked[b.enforce];
                                "Hard-block new paid submissions when a cap would be exceeded"
                            }
                            div.actions {
                                button.primary type="submit" { "Save budget caps" }
                            }
                        }
                    }

                    section.sheet {
                        div.between {
                            h2 { "Provider balances & credits" }
                            a.btn.small href="usage?refresh_balance=1" { "Refresh balances" }
                        }
                        p.hint { "Checks read-only endpoints where supported (OpenRouter /credits, NovelAI Anlas). Other providers do not expose balance APIs here." }
                        @if balances.is_empty() {
                            div.blank {
                                (icon("dollar"))
                                p { "Click Refresh balances to query configured accounts without sending any generation." }
                            }
                        } @else {
                            div.balance-grid {
                                @for entry in &balances {
                                    article.balance-card {
                                        div.between {
                                            div.modelhead {
                                                (icons::badge(&entry.provider, "sm", &entry.provider))
                                                strong { (entry.connection) }
                                            }
                                            (tag(&entry.status))
                                        }
                                        @if let Some(rem) = entry.remaining_usd {
                                            strong {
                                                @if entry.unit_label == "USD" { (money(rem)) }
                                                @else { (format!("{rem:.0} {}", entry.unit_label)) }
                                            }
                                        } @else {
                                            strong { "—" }
                                        }
                                        small.hint { (entry.detail) }
                                    }
                                }
                            }
                        }
                    }
                }

                div.dash-grid {
                    section.sheet {
                        h2 { "Spend by provider" }
                        @if summary.by_provider.is_empty() {
                            p.hint { "No costed requests recorded yet." }
                        } @else {
                            div.table-wrap {
                                table.data {
                                    thead { tr { th{"Provider"} th{"Jobs"} th{"Outputs"} th{"Spend"} } }
                                    tbody {
                                        @for p in &summary.by_provider {
                                            @let w = (p.cost_usd / max_prov * 100.0).clamp(2.0, 100.0);
                                            tr {
                                                td { div.modelhead { (icons::badge(&p.provider, "sm", &p.provider)) span { (p.provider) } } }
                                                td { (p.requests) }
                                                td { (p.outputs) }
                                                td {
                                                    div.spend-cell {
                                                        span { (money(p.cost_usd)) }
                                                        progress.spend-meter max="100" value=(format!("{w:.1}")) { (format!("{w:.0}%")) }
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
                        h2 { "Top models by spend" }
                        @if summary.by_model.is_empty() {
                            p.hint { "Model breakdown appears once outputs are recorded." }
                        } @else {
                            div.table-wrap {
                                table.data {
                                    thead { tr { th{"Model"} th{"Outputs"} th{"Spend"} } }
                                    tbody {
                                        @for m in &summary.by_model {
                                            @let w = (m.cost_usd / max_model * 100.0).clamp(2.0, 100.0);
                                            tr {
                                                td { div.modelhead { (icons::badge(&m.provider, "sm", &m.provider)) span.mono { (m.key) } } }
                                                td { (m.outputs) }
                                                td {
                                                    div.spend-cell {
                                                        span { (money(m.cost_usd)) }
                                                        progress.spend-meter max="100" value=(format!("{w:.1}")) { (format!("{w:.0}%")) }
                                                    }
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
                    h2 { "Recent costed requests" }
                    p.hint { "Sources: Actual cost (provider usage.cost, e.g. OpenRouter), Token priced (OpenAI/Gemini usage tokens), or Estimated (catalog/published rate table)." }
                    @if summary.recent.is_empty() {
                        p.hint { "No costed receipts found." }
                    } @else {
                        div.table-wrap {
                            table.data {
                                thead { tr { th{"Provider"} th{"Model"} th{"Outputs"} th{"Cost"} th{"Source"} th{"Status"} th{"Time"} } }
                                tbody {
                                    @for r in &summary.recent {
                                        tr {
                                            td { div.modelhead { (icons::badge(&r.provider, "sm", &r.provider)) a href=(url("jobs", &[("id", &r.request_id)])) { (r.connection) } } }
                                            td.mono { (r.model) }
                                            td { (r.outputs) }
                                            td { (r.cost_usd.map_or("—".to_owned(), money)) }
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
        assert_eq!(money(0.0), "$0.00");
        assert_eq!(money(0.0005), "$0.000500");
        assert_eq!(money(0.25), "$0.2500");
        assert_eq!(money(12.5), "$12.50");

        assert_eq!(bar_class(50.0), "budget-fill");
        assert_eq!(bar_class(85.0), "budget-fill warn");
        assert_eq!(bar_class(100.0), "budget-fill bad");
    }
}
