use super::current_theme;
use maud::{DOCTYPE, Html, html};
use serde_json::Value;

pub fn icon(key: &str) -> Html {
    let d = match key {
        "home" => "M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5.5v-6h-5v6H4a1 1 0 0 1-1-1z",
        "create" => "M3 17 15 5l4 4L7 21H3z M12 8l4 4 M20 2v4 M18 4h4 M5 3v6 M2 6h6",
        "providers" => "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
        "models" => "M12 3 2 8l10 5 10-5z M2 12l10 5 10-5 M2 16l10 5 10-5",
        "connections" => "M9 2v5m6-5v5M6 7h12v3a6 6 0 0 1-12 0z M12 16v6",
        "relay" => {
            "M4 15a4 4 0 0 1 3.7-4 5.5 5.5 0 0 1 10.6 1.2A3.5 3.5 0 0 1 18.5 19H6.5A3 3 0 0 1 4 15z"
        }
        "usage" => "M4 20V10m6 10V4m6 16v-7m4 7H2",
        "jobs" => "M3 11a9 9 0 1 1 2.6 7M3 5v6h6M12 7v5l3 2",
        "library" => {
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M3 17l5-5 4 4 4-5 5 5 M9 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0"
        }
        "handoff" => {
            "M12 6H4a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h13a2 2 0 0 0 2-2v-5M10 14 22 2m-8 0h8v8"
        }
        "storage" => "M5 4h14l3 11H2L5 4zM2 15v5h20v-5m-4 2.5h.1m-4 0h.1",
        "tools" => "m4 6 6 6-6 6m9 0h7",
        "help" => {
            "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zm-2.1-13a2.5 2.5 0 0 1 4.6 1.4c0 1.6-2.5 2-2.5 3.6m0 3.2h.01"
        }
        "image" => "M3 19V5h18v14H3z M3 16l5-5 4 4 4-5 5 5 M14 8h.2",
        "video" => "M3 5h12v14H3zM15 10l6-4v12l-6-4z",
        "audio" => "M2 10v4m4-8v12m4-16v20m4-16v12m4-10v8m4-6v4",
        "3d" => "M12 2 3 7v10l9 5 9-5V7zM12 22V12M3 7l9 5 9-5M8 4l9 5",
        "plus" => "M12 4v16M4 12h16",
        "cross" => "M6 6l12 12M18 6 6 18",
        "download" => "M12 3v12m-5-5 5 5 5-5M4 17v4h16v-4",
        "check" => "M3 12l6 6L21 6",
        "lock" => "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3m-4 4v3",
        "next" => "M4 12h16M14 6l6 6-6 6",
        "external" => "M6 18 18 6M8 6h10v10",
        "sun" => {
            "M12 3v2m0 14v2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M3 12h2m14 0h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0z"
        }
        "moon" => "M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z",
        "dollar" => {
            "M12 2v20m5-15.5c0-1.9-2.2-3.5-5-3.5S7 4.6 7 6.5 9.2 10 12 10s5 1.6 5 3.5S14.8 17 12 17s-5-1.6-5-3.5"
        }
        "search" => "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16zm10 2-4.35-4.35",
        "pin" => "M12 17v5M9 3h6l1 7 3 2v2H5v-2l3-2z",
        "arrow-left" => "M19 12H5m6 6-6-6 6-6",
        "copy" => "M9 9h10v10H9zM5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1",
        "zoom-in" => "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16zm10 2-4.35-4.35M11 8v6M8 11h6",
        "zoom-out" => "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16zm10 2-4.35-4.35M8 11h6",
        "sidebar" => {
            "M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z M9 4v16"
        }
        _ => "M4 12h16",
    };
    html! {svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"{path d=(d){}}}
}

const NAV: [(&str, &str); 13] = [
    ("home", "Overview"),
    ("create", "Create"),
    ("library", "Library"),
    ("providers", "Providers"),
    ("models", "Models"),
    ("connections", "Connections"),
    ("relay", "Proxy & Relay"),
    ("usage", "Usage & Costs"),
    ("jobs", "Jobs & Logs"),
    ("handoff", "Handoffs"),
    ("storage", "Storage"),
    ("tools", "Tools"),
    ("help", "Help & Support"),
];

pub fn frame(current: &str, title: &str, content: Html) -> Html {
    let theme = current_theme();
    let next_theme = if theme == "light" { "dark" } else { "light" };
    let next_theme_label = if theme == "light" { "Dark" } else { "Light" };
    let base_prefix = super::current_base();
    html! {
        (DOCTYPE)
        html lang="en" data-theme=(theme) data-studio-base=(base_prefix) {
            head{
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1";
                meta name="color-scheme" content=(theme);
                title{(title)" · Numera Gen"}
                link rel="stylesheet" href=(format!("{base_prefix}studio.css"));
                link rel="icon" href=(format!("{base_prefix}logo.png")) type="image/png";
                script src=(format!("{base_prefix}studio.js")) defer {}
            }
            body{
                a.skip href="#main"{"Skip to workspace"}
                div.layout{
                    aside.rail aria-label="Primary navigation"{
                        div.rail-head {
                            a.wordmark href=(format!("{base_prefix}home")){
                                img src=(format!("{base_prefix}logo.png")) alt="Numera Gen MCP logo" width="44" height="44";
                                div.brandtext{strong{"Numera " span.accent{"Gen"}}small{"Media Router Studio"}}
                            }
                            button.rail-toggle type="button" id="rail-toggle" aria-expanded="true" aria-controls="rail-nav" aria-label="Collapse sidebar" title="Collapse sidebar" {
                                (icon("sidebar"))
                            }
                            button.mobile-nav-toggle type="button" id="mobile-nav-toggle" aria-expanded="false" aria-controls="rail-nav" aria-label="Open navigation menu" title="Menu" {
                                (icon("sidebar"))
                                span { "Menu" }
                            }
                        }
                        div.rail-search {
                            input type="search" id="rail-filter" placeholder="Search menu…" aria-label="Filter navigation" autocomplete="off";
                        }
                        nav id="rail-nav" aria-label="Workspace"{
                            div.nav-group id="pinned-section" hidden {
                                p.navlabel{"Pinned"}
                                div id="pinned-list" {}
                            }
                            @let sections = [
                                ("Studio", 0usize, 3usize),
                                ("Providers & Models", 3usize, 7usize),
                                ("Usage & Ops", 7usize, 13usize),
                            ];
                            @for (heading, start, end) in sections {
                                details.nav-group open data-group=(heading) {
                                    summary.navlabel { (heading) }
                                    @for (key, label) in &NAV[start..end] {
                                        div.nav-row data-nav-key=(*key) data-nav-label=(*label) {
                                            a.nav-link href=(format!("{base_prefix}{key}")) title=(*label) aria-current=[(*key==current).then_some("page")] {
                                                (icon(key))
                                                span { (*label) }
                                            }
                                            button.pin-btn type="button" data-pin-key=(*key) aria-label=(format!("Pin {label}")) title="Pin to top" {
                                                (icon("pin"))
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        footer.rail-footer aria-label="Application version" {
                            div.rail-ver {
                                span.ver-dot aria-hidden="true" {}
                                strong { "Numera Gen" }
                            }
                            span.ver-pill { "v" (crate::build_identity::VERSION) }
                        }
                    }
                    div.shellmain{
                        header.top{
                            div.tophead{
                                h1.ts-title{(title)}
                                span.conn-status id="conn-status" data-state="ok" role="status" aria-live="polite" {
                                    span.conn-dot aria-hidden="true" {}
                                    span.conn-text { "Connected" }
                                }
                            }
                            div.actions{
                                button.btn.small.ghost.theme-toggle type="button" id="theme-toggle" data-next-theme=(next_theme) title="Switch theme" aria-label=(format!("Switch to {next_theme_label} mode")) {
                                    (icon(if theme == "light" { "moon" } else { "sun" }))
                                    span { (next_theme_label) }
                                }
                                @if current!="providers"{
                                    a.btn.small href=(format!("{base_prefix}providers")){(icon("providers")) "Providers"}
                                }
                                @if current!="create"{
                                    a.btn.primary.small href=(format!("{base_prefix}create")){(icon("plus")) "Create"}
                                }
                            }
                        }
                        main id="main" tabindex="-1"{
                            (content)
                        }
                    }
                }
                dialog.lightbox id="zoom-lightbox" aria-label="Image zoom viewer" {
                    div.lightbox-bar {
                        span.lightbox-title id="zoom-title" { "Preview" }
                        div.lightbox-tools {
                            button.btn.small.ghost type="button" data-zoom-op="out" aria-label="Zoom out" { (icon("zoom-out")) }
                            span.mono id="zoom-pct" { "100%" }
                            button.btn.small.ghost type="button" data-zoom-op="in" aria-label="Zoom in" { (icon("zoom-in")) }
                            button.btn.small.ghost type="button" data-zoom-op="fit" { "Fit" }
                            button.btn.small.ghost type="button" data-zoom-op="actual" { "1:1" }
                            button.btn.small.ghost type="button" data-close-modal="zoom-lightbox" aria-label="Close viewer" { (icon("cross")) }
                        }
                    }
                    div.lightbox-stage id="zoom-stage" {
                        img id="zoom-img" alt="";
                    }
                }
            }
        }
    }
}

pub fn error(e: &crate::error::NumeraError) -> Html {
    let raw_base = super::current_base();
    let base_prefix = if raw_base.starts_with('/') {
        raw_base
    } else {
        "/".to_owned()
    };
    frame(
        "",
        "Could not complete request",
        html! {
            section.sheet role="alert"{
                h2{(e.message)}
                p{(e.next_action)}
                p.hint{"Error code: " code{(e.code)}}
                p{"Go back to adjust the form and try again. If you already submitted a generation job, check Jobs & Logs before sending another."}
                div.actions {
                    button.btn.primary type="button" data-history-back="1" data-fallback-href=(format!("{base_prefix}connections")) { (icon("arrow-left")) "Go back" }
                    a.btn href=(format!("{base_prefix}connections")) { (icon("connections")) "Connections" }
                    a.btn href=(format!("{base_prefix}providers")) { (icon("providers")) "Providers" }
                    a.btn.ghost href=(format!("{base_prefix}jobs")) { (icon("jobs")) "Jobs & Logs" }
                }
            }
        },
    )
}

pub fn raw(value: &Value) -> Html {
    let code = serde_json::to_string_pretty(value).unwrap_or_default();
    html! {pre tabindex="0"{code{(code)}}}
}

pub fn tag(state: &str) -> Html {
    let style = match state {
        "completed" | "api" | "local_workflow" | "gflow" | "enabled" | "responded" | "ok"
        | "key ready" | "provider_reported" | "verified" => "ok",
        "failed" | "cancelled" | "unavailable" | "blocked" | "ERROR" | "exceeded" => "bad",
        "running" | "outcome_unknown" | "partial" | "needs_contract" | "setup_required"
        | "WARNING" | "WARN" | "token_pricing" | "warning" => "warn",
        "INFO" | "cloudflare-relay" => "info",
        _ => "neutral",
    };
    let label = match state {
        "api" => "API Key".into(),
        "cookie" => "Cookie".into(),
        "gflow" => "gflow CLI".into(),
        "local_workflow" => "Local".into(),
        "website" => "Cookie".into(),
        "needs_contract" => "Details only".into(),
        "outcome_unknown" => "Outcome unknown".into(),
        "provider_reported" => "Actual cost".into(),
        "token_pricing" => "Token priced".into(),
        "unit_estimate" | "fallback_estimate" | "catalog_unit_usd" => "Estimated".into(),
        "cloudflare-relay" => "CF Relay".into(),
        "no_cap" => "No cap set".into(),
        _ => label(state),
    };
    html! {span class=(format!("tag {style}")){(label)}}
}

pub fn label(name: &str) -> String {
    let mut display = name.replace(['_', '-'], " ");
    if let Some(first) = display.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    display.replace("3d", "3D").replace(" Id", " ID")
}

pub fn external(href: &str, text: &str) -> Html {
    html! {a.out href=(href) target="_blank" rel="noreferrer noopener"{(text)(icon("external"))}}
}

pub fn hidden(name: &str, value: &str) -> Html {
    html! {input type="hidden" name=(name) value=(value);}
}

impl super::Studio {
    pub(super) fn security(&self, action: &str) -> Html {
        html! {(hidden("csrf",&self.csrf))(hidden("action",action))}
    }
}

pub fn select(key: &str, title: &str, entries: &[&str], choice: &str, empty: &str) -> Html {
    html! {label{(title)
        select name=(key){
            @if !empty.is_empty(){option value=""{(empty)}}
            @for item in entries{option value=(*item) selected[*item==choice]{(label(item))}}
        }
    }}
}

pub fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

pub fn rows<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}
