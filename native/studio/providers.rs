//! OmniRoute-style Providers Hub (`/providers`) and provider detail view (`/providers/<id>`).
use super::{
    Form, Html, Result, Studio,
    forms::url,
    icons, invalid,
    pages::limits,
    shell::{external, frame, hidden, icon, label, tag},
};
use crate::{
    config::managed,
    router::{catalog, import_models},
};
use maud::html;
use std::collections::{BTreeMap, BTreeSet};

fn host_of(base: &str) -> &str {
    base.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(base)
}

fn provider_icon_or_custom(id: &str, custom_icon: Option<&str>, alt: &str, size: &str) -> Html {
    if let Some(src) = custom_icon.filter(|u| managed::check_icon_url(u).is_ok()) {
        let cls = format!("prov-icon {size}");
        return html! {
            span class=(cls) data-provider=(id) {
                img src=(src) alt=(alt) loading="lazy" referrerpolicy="no-referrer" decoding="async";
            }
        };
    }
    icons::badge(id, size, alt)
}

impl Studio {
    pub(super) fn providers_page(&self, q: &Form) -> Result<Html> {
        let cat = catalog::get()?;
        let snapshot = self.app.current()?;
        let connections = snapshot.config.value["connections"].as_object();
        let active_filter = q.opt("cat").unwrap_or("all").to_ascii_lowercase();
        let search = q.get("query").trim().to_ascii_lowercase();

        let mut connected_providers: BTreeSet<String> = BTreeSet::new();
        let mut conn_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut compatibles: Vec<(String, String, String, String, Option<String>, bool)> =
            Vec::new();
        if let Some(map) = connections {
            for (k, v) in map {
                let Ok(name) = k.checked_str() else {
                    continue;
                };
                let enabled = v["enabled"] == true;
                let raw_p = v["provider"].as_str().unwrap_or("");
                let pid = crate::router::brand::resolve_serving_provider(
                    raw_p,
                    v["adapter"].as_str().unwrap_or(""),
                    v["baseUrl"].as_str().unwrap_or(""),
                    "",
                );
                if enabled {
                    connected_providers.insert(pid.clone());
                    *conn_counts.entry(pid.clone()).or_insert(0) += 1;
                    if !raw_p.is_empty() && raw_p != pid {
                        connected_providers.insert(raw_p.to_owned());
                        *conn_counts.entry(raw_p.to_owned()).or_insert(0) += 1;
                    }
                }
                if raw_p == "custom" || v.get("compatibleType").is_some() {
                    let display = v["displayName"].as_str().unwrap_or(name).to_owned();
                    let kind = v["compatibleType"]
                        .as_str()
                        .or_else(|| v["adapter"].as_str())
                        .unwrap_or("openai-compatible")
                        .to_owned();
                    let base = v["baseUrl"].as_str().unwrap_or("").to_owned();
                    let icon_url = v["iconUrl"].as_str().map(str::to_owned);
                    compatibles.push((name.to_owned(), display, kind, base, icon_url, enabled));
                }
            }
        }
        compatibles.sort_by_key(|a| a.1.to_ascii_lowercase());

        let total = cat.providers.len();
        let mut api_total = 0usize;
        let mut web_total = 0usize;
        let mut cards = Vec::with_capacity(total);
        for p in &cat.providers {
            let sum = cat.summary(&p.id);
            let mcount = sum.map_or(0, |s| s.model_count);
            let outputs = sum.map_or_else(BTreeSet::new, |s| s.outputs.clone());
            let max_tier = sum.and_then(|s| s.max_tier.clone());
            let has_api = sum.is_some_and(|s| s.has_api);
            let has_local = sum.is_some_and(|s| s.has_local);
            if p.credential.as_deref() == Some("cookie") {
                web_total += 1;
            } else if has_api || has_local || p.base.is_some() {
                api_total += 1;
            }
            let is_connected = connected_providers.contains(&p.id);
            let matches_cat = match active_filter.as_str() {
                "connected" => is_connected,
                "image" => outputs.contains("image"),
                "video" => outputs.contains("video"),
                "audio" => outputs.contains("audio"),
                "3d" => outputs.contains("3d"),
                "cookie" => p.credential.as_deref() == Some("cookie"),
                "local" => {
                    has_local
                        || matches!(
                            p.id.as_str(),
                            "comfyui"
                                | "openrouter"
                                | "deepinfra"
                                | "together"
                                | "fireworks"
                                | "nebius"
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
            ("cookie", "Cookie".into()),
            ("local", "Local & Gateways".into()),
        ];

        Ok(frame(
            "providers",
            "Providers",
            html! {
                section.kpi-grid aria-label="Provider inventory" {
                    article.kpi {
                        div.kpi-top { span{"Total providers"} (icon("providers")) }
                        strong { (total + compatibles.len()) }
                        small { (total) " catalog · " (compatibles.len()) " compatible" }
                    }
                    article.kpi {
                        div.kpi-top { span{"Connected now"} (icon("connections")) }
                        strong { (connected_providers.len()) }
                        small { a href="connections" { "Manage connections →" } }
                    }
                    article.kpi {
                        div.kpi-top { span{"API & Local"} (icon("check")) }
                        strong { (api_total) }
                        small { "API key, OAuth, or ComfyUI" }
                    }
                    article.kpi {
                        div.kpi-top { span{"Cookie Sessions"} (icon("lock")) }
                        strong { (web_total) }
                        small { "Browser Cookie auth" }
                    }
                }

                section.sheet {
                    div.between {
                        div {
                            h2 { "API Key Compatible Providers" }
                            p.hint { "Add any OpenAI-compatible or Anthropic-compatible gateway, attach a custom HTTPS Icon URL, and import media models from /models." }
                        }
                        div.actions {
                            button.btn.small.primary type="button" data-open-compatible="openai-compatible" {
                                (icon("plus")) "Add OpenAI Compatible"
                            }
                            button.btn.small type="button" data-open-compatible="anthropic-compatible" {
                                (icon("plus")) "Add Anthropic Compatible"
                            }
                        }
                    }
                    @if compatibles.is_empty() {
                        p.hint { "No custom compatible gateways saved yet. Click either button above to add one." }
                    } @else {
                        div.provider-grid.compat-grid {
                            @for (cid, display, kind, base, icon_url, enabled) in &compatibles {
                                a.provider-card.card-link href=(format!("providers/{cid}")) {
                                    div.provider-card-head {
                                        div.provider-card-id {
                                            (provider_icon_or_custom("custom", icon_url.as_deref(), display, "md"))
                                            div {
                                                strong { (display) }
                                                small { (cid) " · " (host_of(base)) }
                                            }
                                        }
                                        span class=(if *enabled { "status-dot ok" } else { "status-dot" }) title=(if *enabled { "Connected" } else { "Disabled" }) {}
                                    }
                                    div.modes {
                                        span { (label(kind)) }
                                        span { (if *enabled { "Enabled" } else { "Disabled" }) }
                                    }
                                }
                            }
                        }
                    }
                }

                form.filters action="providers" method="get" {
                    label.grow {
                        "Search providers"
                        input type="search" id="provider-search-input" name="query" placeholder="Type 2+ characters (e.g. openai, relay, flow)…" value=(q.get("query")) maxlength="120" autocomplete="off";
                    }
                    input type="hidden" name="cat" value=(active_filter);
                    button.primary type="submit" { "Filter" }
                    a.btn href="relay" { (icons::badge("cloudflare", "sm", "Cloudflare")) "Cloudflare Relay" }
                }
                p.hint id="provider-search-count" aria-live="polite" hidden {}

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
                    section.blank id="provider-search-empty" hidden {
                        (icon("providers"))
                        h2 { "No matching providers" }
                        p { "Try a shorter search or switch category." }
                        button.btn type="button" id="provider-search-clear" { "Clear search" }
                    }
                    section.provider-grid id="provider-directory-grid" aria-label="Provider directory (A–Z)" {
                        @for (p, mcount, outputs, max_tier, has_api, has_local, is_connected) in cards {
                            @let dot_class = if is_connected {
                                "status-dot ok"
                            } else {
                                "status-dot"
                            };
                            @let n_conns = conn_counts.get(&p.id).copied().unwrap_or(0);
                            @let auth_label = match p.credential.as_deref() {
                                Some("cookie") => "Cookie",
                                Some("gflow") => "gflow CLI",
                                Some("none") => "Local",
                                _ if p.id == "vertex" || p.id == "adobe" => "OAuth",
                                _ if has_local => "Local",
                                _ if has_api || p.base.is_some() => "API Key",
                                _ => "Cookie",
                            };
                            @let search_hay = format!("{} {} {} {}", p.name, p.id, p.base.as_deref().unwrap_or(""), auth_label).to_ascii_lowercase();
                            a.provider-card.card-link href=(format!("providers/{}", p.id)) data-provider-search=(search_hay) {
                                div.provider-card-head {
                                    div.provider-card-id {
                                        (icons::badge(&p.id, "md", &p.name))
                                        div {
                                            strong { (p.name) }
                                            small { (p.id) @if let Some(base) = &p.base { " · " (host_of(base)) } }
                                        }
                                    }
                                    span class=(dot_class) title=(if is_connected { "Connected" } else { "Not connected" }) aria-label=(if is_connected { "Connected" } else { "Not connected" }) {}
                                }
                                div.modes {
                                    @for out in &outputs {
                                        span { (label(out)) }
                                    }
                                    @if p.id == "comfyui" {
                                        span.tier-badge { "Unlimited" }
                                    } @else if let Some(tier) = &max_tier {
                                        span.tier-badge { (tier.to_ascii_uppercase()) }
                                    }
                                }
                                div.provider-card-meta {
                                    @if n_conns > 0 {
                                        span.conn-pill.ok { (n_conns) " Connected" }
                                    } @else {
                                        span.muted-status { "No connections" }
                                    }
                                    span.auth-chip { (auth_label) }
                                    span { (mcount) (if mcount == 1 { " model" } else { " models" }) }
                                }
                            }
                        }
                    }
                }

                (self.compatible_modal())
            },
        ))
    }

    fn compatible_modal(&self) -> Html {
        html! {
            dialog.modal id="compatible-modal" aria-labelledby="compat-title" {
                form.stack method="post" action="action" {
                    div.between {
                        h2 id="compat-title" { "Add Compatible Provider" }
                        button.btn.small.ghost type="button" data-close-modal="compatible-modal" aria-label="Close modal" { (icon("cross")) }
                    }
                    (self.security("compatible_save"))
                    div.ctrl-grid-2 {
                        label { "Connection ID"
                            input name="connection" required maxlength="64" pattern="[A-Za-z0-9_-]+" placeholder="my-openai-relay";
                        }
                        label { "Display name"
                            input name="display_name" required maxlength="80" placeholder="My Gateway";
                        }
                    }
                    div.ctrl-grid-2 {
                        label { "Compatible type"
                            select name="compatible_type" id="compat-type-select" {
                                option value="openai-compatible" { "OpenAI Compatible" }
                                option value="anthropic-compatible" { "Anthropic Compatible" }
                            }
                        }
                        label { "Protocol adapter"
                            select name="adapter" {
                                option value="openai-images" { "OpenAI Images (/images/generations)" }
                                option value="openai-responses" { "OpenAI Responses (/responses)" }
                                option value="openrouter-images" { "OpenRouter Images" }
                                option value="gemini" { "Gemini generateContent" }
                                option value="gemini-interactions" { "Gemini Interactions" }
                            }
                        }
                    }
                    div.ctrl-grid-2 {
                        label { "Prefix (optional)"
                            input name="prefix" maxlength="40" pattern="[A-Za-z0-9_-]+" placeholder="gw";
                        }
                        label { "Icon URL (optional, HTTPS only)"
                            input type="url" name="icon_url" maxlength="512" placeholder="https://example.com/icon.png";
                        }
                    }
                    label { "Base URL (HTTPS or loopback)"
                        input type="url" name="base_url" required placeholder="https://api.example.com/v1";
                    }
                    div.ctrl-grid-2 {
                        label { "Initial model ID"
                            input name="models" required placeholder="gpt-image-2";
                        }
                        label { "API key (stored securely on device)"
                            input type="password" name="key" autocomplete="off" placeholder="Optional for local servers";
                        }
                    }
                    div.actions {
                        button.primary type="submit" { "Review & Save" }
                        button.btn type="button" data-close-modal="compatible-modal" { "Cancel" }
                    }
                }
            }
        }
    }

    pub(super) async fn provider_detail(
        &self,
        id: &str,
        imported: Option<&[import_models::DiscoveredModel]>,
        import_conn: Option<&str>,
    ) -> Result<Html> {
        self.provider_detail_with_notice(id, imported, import_conn, None)
            .await
    }

    pub(super) async fn provider_detail_with_notice(
        &self,
        id: &str,
        imported: Option<&[import_models::DiscoveredModel]>,
        import_conn: Option<&str>,
        notice: Option<&str>,
    ) -> Result<Html> {
        self.provider_detail_with_alert(id, imported, import_conn, notice, false)
            .await
    }

    pub(super) async fn provider_detail_with_alert(
        &self,
        id: &str,
        imported: Option<&[import_models::DiscoveredModel]>,
        import_conn: Option<&str>,
        notice: Option<&str>,
        is_warning: bool,
    ) -> Result<Html> {
        self.provider_detail_with_gflow(id, imported, import_conn, notice, is_warning, None)
            .await
    }

    pub(super) async fn provider_detail_with_gflow(
        &self,
        id: &str,
        imported: Option<&[import_models::DiscoveredModel]>,
        import_conn: Option<&str>,
        notice: Option<&str>,
        is_warning: bool,
        gflow_override: Option<&crate::services::gflow::Status>,
    ) -> Result<Html> {
        let cat = catalog::get()?;
        let snapshot = self.app.current()?;
        let conns = snapshot.config.value["connections"].as_object();

        let b = super::current_base();
        let action_url = format!("{b}action");
        let providers_url = format!("{b}providers");
        let connections_url = format!("{b}connections");
        let setup_url = format!("{b}setup");
        let create_url = format!("{b}create");

        // Check if `id` is a catalog provider OR a saved custom/compatible connection name.
        if let Ok(p) = cat.provider(id) {
            let sum = cat.summary(&p.id);
            let max_tier = sum.and_then(|s| s.max_tier.as_deref());
            let models: Vec<_> = cat.group(&p.id).collect();
            let matched: Vec<(&str, &crate::compat::value::Value)> = conns
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| {
                            let name = k.checked_str().ok()?;
                            let inferred = crate::router::brand::resolve_serving_provider(
                                v["provider"].as_str().unwrap_or(""),
                                v["adapter"].as_str().unwrap_or(""),
                                v["baseUrl"].as_str().unwrap_or(""),
                                "",
                            );
                            (v["provider"].as_str() == Some(&p.id) || inferred == p.id)
                                .then_some((name, v))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let gflow_panel = if p.id == "flow" {
                let st = gflow_override
                    .cloned()
                    .unwrap_or_else(|| self.cached_or_fast_gflow_status(&snapshot.runtime.root));
                Some(super::help::gflow_panel(
                    &self.security("gflow_check"),
                    &self.security("gflow_install"),
                    &self.security("gflow_update"),
                    &action_url,
                    &st,
                ))
            } else {
                None
            };
            return Ok(frame(
                "providers",
                &p.name,
                html! {
                    div.detail-top {
                        a.btn.small.ghost href=(providers_url) { (icon("arrow-left")) "Back to Providers" }
                        (external(&p.docs, "Official Docs"))
                    }
                    @if let Some(msg) = notice {
                        @if is_warning {
                            p.warnbox role="alert" { (msg) }
                        } @else {
                            p.okbox role="status" { (msg) }
                        }
                    }
                    @if let Some(panel) = gflow_panel { (panel) }
                    section.sheet {
                        div.provider-hero {
                            (icons::badge(&p.id, "lg", &p.name))
                            div {
                                h2 { (p.name) }
                                p.hint {
                                    (p.id)
                                    @if let Some(base) = &p.base { " · " (base) }
                                    @if let Some(tier) = max_tier { " · Max " (tier) }
                                }
                                @if let Some(note) = &p.note { p { (note) } }
                            }
                            div.actions {
                                a.btn.primary href=(url(&setup_url, &[("provider", &p.id)])) { (icon("plus")) "Add Connection" }
                            }
                        }
                    }

                    section.sheet {
                        div.between {
                            h2 { "Connections (" (matched.len()) ")" }
                            a.btn.small href=(connections_url) { "Manage all" }
                        }
                        @if matched.is_empty() {
                            p.hint { "No saved connections for " (p.name) " yet." }
                        } @else {
                            div.conn-list {
                                @for (cname, c) in &matched {
                                    @let enabled = c["enabled"] == true;
                                    div.conn-row {
                                        div {
                                            div.conn-title {
                                                strong { (*cname) }
                                                (tag(if enabled { "enabled" } else { "disabled" }))
                                            }
                                            @let cfg_n = crate::error::array(&c["configuredModels"]).len();
                                            small { (c["baseUrl"].as_str().unwrap_or("")) " · " (cfg_n) (if cfg_n == 1 { " configured model" } else { " configured models" }) }
                                        }
                                        div.actions {
                                            form method="post" action=(action_url) {
                                                (self.security("check"))
                                                (hidden("connection", cname))
                                                button.btn.small type="submit" { "Check" }
                                            }
                                            form method="post" action=(action_url) {
                                                (self.security("import_models"))
                                                (hidden("connection", cname))
                                                (hidden("back_provider", &p.id))
                                                button.btn.small type="submit" { "Import from /models" }
                                            }
                                            a.btn.small.primary href=(url(&create_url, &[("connection", cname)])) { "Create" }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    @if let (Some(list), Some(cname)) = (imported, import_conn) {
                        (self.import_models_panel(cname, &p.id, list, &action_url))
                    }

                    section.sheet {
                        div.between {
                            h2 { "Available Models (" (models.len()) ")" }
                            input.model-search type="search" id="detail-model-filter" placeholder="Search models…" aria-label="Filter available models" autocomplete="off";
                        }
                        div.catalog {
                            @for row in models {
                                @let availability = row.availability();
                                @let ready = matched.iter().find(|(_, c)| {
                                    c["enabled"] == true
                                        && crate::error::array(&c["configuredModels"]).iter().any(|v| v["id"] == row.id.as_str())
                                });
                                article.catalogrow data-model-search=(format!("{} {}", row.name.to_ascii_lowercase(), row.id.to_ascii_lowercase())) {
                                    div.between {
                                        div {
                                            h3 { (row.name) }
                                            div.model-id-row {
                                                code.mono { (row.id) }
                                                button.btn.small.ghost.copy-btn type="button" data-copy=(row.id) { "Copy" }
                                            }
                                        }
                                        div.actions {
                                            (tag(availability))
                                            @if matches!(availability, "api" | "cookie" | "local_workflow" | "gflow") {
                                                form method="post" action=(action_url) {
                                                    (self.security("test_model"))
                                                    (hidden("provider", &p.id))
                                                    (hidden("model", &row.id))
                                                    button.btn.small.ghost type="submit" { "Test" }
                                                }
                                                @if let Some((cname, _)) = ready {
                                                    a.btn.small.primary href=(url(&create_url, &[("connection", cname), ("model", &row.id)])) { "Use model" }
                                                } @else {
                                                    a.btn.small href=(url(&setup_url, &[("provider", &p.id), ("model", &row.id)])) { "Connect" }
                                                }
                                            }
                                        }
                                    }
                                    div.modes { @for m in &row.modes { span { (label(m)) } } }
                                    @if let Some(note) = &row.note { p { (note) } }
                                    details { summary { "Limits & controls" } (limits(row)) }
                                }
                            }
                        }
                    }
                },
            ));
        }

        // Custom / compatible connection detail page
        let Some(conn) = conns.and_then(|m| m.get(id)) else {
            return Err(invalid("Provider or connection not found."));
        };
        let display = conn["displayName"].as_str().unwrap_or(id);
        let icon_url = conn["iconUrl"].as_str();
        let enabled = conn["enabled"] == true;
        let base = conn["baseUrl"].as_str().unwrap_or("");
        let ctype = conn["compatibleType"]
            .as_str()
            .or_else(|| conn["adapter"].as_str())
            .unwrap_or("custom");
        let configured = crate::error::array(&conn["configuredModels"]);

        Ok(frame(
            "providers",
            display,
            html! {
                div.detail-top {
                    a.btn.small.ghost href=(providers_url) { (icon("arrow-left")) "Back to Providers" }
                    (tag(if enabled { "enabled" } else { "disabled" }))
                }
                section.sheet {
                    div.provider-hero {
                        (provider_icon_or_custom("custom", icon_url, display, "lg"))
                        div {
                            h2 { (display) }
                            p.hint {
                                (id) " · " (label(ctype)) " · " (base)
                                @if let Some(pfx) = conn["prefix"].as_str() { " · Prefix: " (pfx) }
                            }
                        }
                        div.actions {
                            form method="post" action=(action_url) {
                                (self.security("import_models"))
                                (hidden("connection", id))
                                (hidden("back_provider", id))
                                button.btn.small type="submit" { "Import from /models" }
                            }
                            a.btn.small.primary href=(url(&create_url, &[("connection", id)])) { "Create" }
                        }
                    }
                }
                @if let Some(list) = imported {
                    (self.import_models_panel(id, id, list, &action_url))
                }
                section.sheet {
                    h2 { "Configured Models (" (configured.len()) ")" }
                    @if configured.is_empty() {
                        p.hint { "No models configured yet. Click Import from /models to discover models." }
                    } @else {
                        div.catalog {
                            @for m in configured {
                                @let mid = m["id"].as_str().unwrap_or("");
                                article.catalogrow {
                                    div.between {
                                        div {
                                            h3 { (m["name"].as_str().unwrap_or(mid)) }
                                            small.mono { (mid) }
                                        }
                                        a.btn.small.primary href=(url(&create_url, &[("connection", id), ("model", mid)])) { "Use model" }
                                    }
                                }
                            }
                        }
                    }
                }
            },
        ))
    }

    fn import_models_panel(
        &self,
        conn_id: &str,
        back_provider: &str,
        list: &[import_models::DiscoveredModel],
        action_url: &str,
    ) -> Html {
        let media_count = list.iter().filter(|m| m.is_media).count();
        html! {
            section.sheet id="import-models-panel" data-import-total=(list.len()) data-import-media=(media_count) {
                div.between {
                    div {
                        h2 { "Imported from /models (" (list.len()) " found)" }
                        p.hint id="import-filter-status" {
                            (format!("Showing {media_count} media of {} discovered. Uncheck \"Media generation only\" to show all.", list.len()))
                        }
                    }
                    div.actions {
                        input.model-search type="search" id="import-model-search" placeholder="Search discovered models…" aria-label="Search discovered models" autocomplete="off";
                        label.check {
                            input type="checkbox" id="import-media-only" checked;
                            "Media generation only"
                        }
                    }
                }
                @if list.is_empty() {
                    p.hint { "The upstream /models endpoint returned no usable model identifiers." }
                } @else {
                    form.stack method="post" action=(action_url) {
                        (self.security("import_models_save"))
                        (hidden("connection", conn_id))
                        (hidden("back_provider", back_provider))
                        div.bulk-bar {
                            span.hint data-check-count="import-models" {}
                            div.actions {
                                button.btn.small.ghost type="button" data-check-group="import-models" data-check-op="all" { "Select visible" }
                                button.btn.small.ghost type="button" data-check-group="import-models" data-check-op="none" { "Clear all" }
                            }
                        }
                        div.import-list {
                            @for m in list {
                                label.import-row data-is-media=(if m.is_media { "1" } else { "0" }) data-import-search=(format!("{} {}", m.id.to_ascii_lowercase(), m.display_name.to_ascii_lowercase())) {
                                    input type="checkbox" name="import_model" data-check-item="import-models" value=(m.id) checked[m.is_media];
                                    span.mono { (m.id) }
                                    @if m.is_media {
                                        (tag(m.modality))
                                    }
                                }
                            }
                        }
                        div.actions {
                            button.primary type="submit" { "Add Selected Models" }
                            a.btn href=(format!("{}providers/{back_provider}", super::current_base())) { "Dismiss" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_icon_helpers_cover_valid_and_fallback_paths() {
        assert_eq!(host_of("https://api.example.com/v1"), "api.example.com");
        assert_eq!(host_of("http://127.0.0.1:8188/api"), "127.0.0.1:8188");
        assert_eq!(host_of("example.org"), "example.org");
        let valid_html =
            provider_icon_or_custom("custom", Some("https://cdn.example.com/a.png"), "A", "md")
                .into_string();
        assert!(valid_html.contains("https://cdn.example.com/a.png"));
        let fallback_html = provider_icon_or_custom(
            "openai",
            Some("http://insecure.example.com/a.png"),
            "OA",
            "md",
        )
        .into_string();
        assert!(fallback_html.contains("provider-icon/openai.svg"));
        let none_html = provider_icon_or_custom("google", None, "G", "sm").into_string();
        assert!(none_html.contains("provider-icon/google.png"));
    }
}
