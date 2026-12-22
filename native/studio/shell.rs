use super::Studio;
use maud::{DOCTYPE, Html, html};
use serde_json::Value;

pub fn icon(key: &str) -> Html {
    let d = match key {
        "create" => "M3 17 15 5l4 4L7 21H3z M12 8l4 4 M20 2v4 M18 4h4 M5 3v6 M2 6h6",
        "models" => "M12 3 2 8l10 5 10-5z M2 12l10 5 10-5 M2 16l10 5 10-5",
        "connections" => "M9 2v5m6-5v5M6 7h12v3a6 6 0 0 1-12 0z M12 16v6",
        "jobs" => "M3 11a9 9 0 1 1 2.6 7M3 5v6h6M12 7v5l3 2",
        "library" => {
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M3 17l5-5 4 4 4-5 5 5 M9 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0"
        }
        "handoff" => {
            "M12 6H4a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h13a2 2 0 0 0 2-2v-5M10 14 22 2m-8 0h8v8"
        }
        "storage" => "M5 4h14l3 11H2L5 4zM2 15v5h20v-5m-4 2.5h.1m-4 0h.1",
        "tools" => "m4 6 6 6-6 6m9 0h7",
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
        _ => "M4 12h16",
    };
    html! {svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"{path d=(d){}}}
}

const NAV: [(&str, &str); 8] = [
    ("create", "Create"),
    ("library", "Library"),
    ("jobs", "Jobs"),
    ("models", "Models"),
    ("connections", "Connections"),
    ("handoff", "Handoffs"),
    ("storage", "Storage"),
    ("tools", "Tools"),
];

pub fn frame(current: &str, title: &str, content: Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en"{
            head{
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1";meta name="color-scheme" content="dark";
                title{(title)" · Numera Gen"}
                link rel="stylesheet" href="studio.css";
                link rel="icon" href="logo.png" type="image/png";
            }
            body{
                a.skip href="#main"{"Skip to workspace"}
                div.layout{
                    aside.rail{
                        a.wordmark href="create"{img src="logo.png" alt="" width="42" height="42";span{"Numera " b{"Gen"}}}
                        nav aria-label="Workspace"{
                            @for (index,(key,label)) in NAV.iter().enumerate(){
                                @if index==0{p.navlabel{"Studio"}}
                                @if index==3{p.navlabel{"Manage"}}
                                @if index==5{p.navlabel{"Utilities"}}
                                a href=(*key) aria-current=[(*key==current).then_some("page")]{(icon(key))(*label)}
                            }
                        }
                        div.local{(icon("lock")) div{strong{"Local workspace"}small{"Numera Gen " (crate::build_identity::VERSION)}}}
                    }
                    main id="main" tabindex="-1"{
                        header.top{
                            h1.ts-title{(title)}
                            div.actions{
                                @if current!="connections"{
                                    a.btn.small href="connections"{(icon("connections")) "Connections"}
                                }
                                @if current!="create"{a.btn.primary.small href="create"{(icon("plus")) "Create"}}
                            }
                        }
                        (content)
                    }
                }
            }
        }
    }
}
pub fn error(e: &crate::error::NumeraError) -> Html {
    frame(
        "",
        "Check this request",
        html! {
            section.sheet role="alert"{
                h2{(e.message)}
                p{(e.next_action)}
                code{(e.code)}
                p{"Use your browser’s Back button to review the form. If you already submitted a request, check Jobs before sending another."}
                a.btn href="jobs"{"Check jobs"}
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
        "completed" | "api" | "local_workflow" | "enabled" | "responded" => "ok",
        "failed" | "cancelled" | "unavailable" | "blocked" => "bad",
        "running" | "outcome_unknown" | "partial" | "needs_contract" | "setup_required" => "warn",
        _ => "neutral",
    };
    let label = match state {
        "api" => "API route".into(),
        "local_workflow" => "Local workflow".into(),
        "website" => "Website only".into(),
        "needs_contract" => "Details only".into(),
        "outcome_unknown" => "Outcome unknown".into(),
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
impl Studio {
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
