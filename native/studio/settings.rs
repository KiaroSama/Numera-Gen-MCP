use super::{
    Form, Html, Result, Studio, Value,
    forms::url,
    invalid,
    shell::{external, frame, hidden, icon, raw, rows, select, string, tag},
    typed,
};
use crate::{config::managed, router::catalog};
use maud::html;
use serde_json::json;

impl Studio {
    pub(super) async fn connections(&self) -> Result<Html> {
        let info = self.call("list_connections", json!({})).await?;
        let snapshot = self.app.current()?;
        let settings = &snapshot.config.value;
        let managed = managed::is_managed(&snapshot.config, &snapshot.runtime.root);
        let configured = rows(&info, "connections");
        Ok(frame(
            "connections",
            "Connections",
            html! {
                div.between{
                    p.lead{"Keep each account, model list and proxy together."}
                    @if managed{
                        div.actions{
                            a.btn href="relay"{"Cloudflare Relay"}
                            a.btn.primary href="setup"{(icon("plus")) "Add connection"}
                        }
                    }
                }
                @if !managed{p.warnbox{"This session uses an external profile. Start Studio with the managed router (run Numera-Gen studio without --config) to edit connections."}}
                @if configured.is_empty(){
                    section.blank{(icon("connections"))h2{"Choose your first service"}
                        p{"Add a provider key or connect a local ComfyUI workflow. You can browse the catalog first."}
                        div.actions{a.btn href="models"{"Browse models"}
                            @if managed{a.btn.primary href="setup"{"Choose a provider"}}}
                    }
                }
                @for row in configured {
                    @let id=string(row,"name");
                    @let provider=string(row,"provider");
                    @let c=&settings["connections"][id];
                    @let conn_serde = c.to_serde().ok();
                    @let conn_brand = crate::router::brand::resolve_route_brand(
                        conn_serde.as_ref(),
                        None,
                        c["defaultModel"].as_str().unwrap_or(""),
                    );
                    @let pid = conn_brand.provider_id.clone();
                    @let enabled=row["enabled"]==true;
                    article.account{
                        div.between{
                            div.modelhead{
                                (super::icons::route_badge(&conn_brand, "md", &pid))
                                @let cfg_n = crate::error::array(&c["configuredModels"]).len();
                                @let display_n = if cfg_n > 0 { cfg_n } else if c["defaultModel"].as_str().is_some_and(|s| !s.is_empty()) { 1 } else { 0 };
                                div{h2{(id)}p{(if provider.is_empty(){string(row,"adapter")}else{provider}) " · " (display_n) (if display_n == 1 { " model" } else { " models" })}}
                            }
                            div.actions{
                                @if settings["defaultConnection"]==id{(tag("default"))}
                                (tag(if enabled{"enabled"}else{"disabled"}))
                                @if c["auth"]["type"]!="none"{(tag(if row["credentials_ready"]==true{"key ready"}else{"setup_required"}))}
                            }
                        }
                        @if enabled{
                            @let model_list = crate::error::array(&c["configuredModels"]);
                            @let default_m = c["defaultModel"].as_str().unwrap_or("");
                            form.checkroute method="post" action="action"{
                                (self.security("check"))(hidden("connection",id))
                                label{"Model" select name="model" required{
                                    @if model_list.is_empty() && !default_m.is_empty() {
                                        option value=(default_m) selected {(default_m)}
                                    }
                                    @for model in model_list{
                                        @let key=model["id"].as_str().unwrap_or("");
                                        option value=(key) selected[c["defaultModel"]==key]{(key)}
                                    }
                                }}
                                @if model_list.is_empty() && default_m.is_empty() {
                                    button type="button" disabled title="Add a model to this connection before checking access." {"Check access"}
                                } @else {
                                    button type="submit"{"Check access"}
                                }
                                a.btn.primary href=(url("create",&[("connection",id)])){"Create"}
                            }
                            p.hint{"Access checks don’t start a generation. A paid sample requires your approval."}
                        }
                        @if managed{
                            div.actions{
                                @if !provider.is_empty(){
                                    a.btn.small href=(url("setup",&[("provider",provider),("connection",id)])){"Edit connection"}
                                }
                                @for (action,label) in [("default","Make default"),(if enabled{"disable"}else{"enable"},if enabled{"Disable"}else{"Enable"}),("remove","Remove")]{
                                    @if action!="default" || enabled&&settings["defaultConnection"]!=id{
                                        form method="post" action="action"{
                                            (self.security("manage"))(hidden("connection",id))(hidden("change",action))
                                            button.small.danger[action=="remove"] type="submit"{(label)}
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

    pub(super) fn setup(&self, q: &Form) -> Result<Html> {
        let cat = catalog::get()?;
        let snapshot = self.app.current()?;
        if !managed::is_managed(&snapshot.config, &snapshot.runtime.root) {
            return Err(invalid("Use the managed router to edit connections."));
        }
        let Some(provider) = q.opt("provider") else {
            return Ok(frame(
                "connections",
                "Add connection",
                html! {
                    p.lead{"Choose a service. Each key stays with its own endpoint."}
                    div.directory{
                        @for p in &cat.providers{
                            a.provider href=(url("setup",&[("provider",&p.id)])){
                                div.provider-info{
                                    (super::icons::badge(&p.id, "md", &p.name))
                                    div{strong{(p.name)}small{(p.base.as_deref().unwrap_or("Local / Session"))}}
                                }
                                (icon("next"))
                            }
                        }
                    }
                    p.hint{"Choose any provider to configure API key, browser Cookie session, OAuth, or local ComfyUI."}
                },
            ));
        };
        let p = cat.provider(provider)?;
        let id = q.get("connection");
        let root = &snapshot.config.value;
        let current = &root["connections"][id];
        if !id.is_empty() && (current.is_null() || current["provider"] != provider) {
            return Err(invalid("Choose an existing connection from this service."));
        }
        let raw = typed(current)?;
        let local = provider == "comfyui";
        let is_cookie = p.credential.as_deref() == Some("cookie");
        let is_gflow = provider == "flow" || p.credential.as_deref() == Some("gflow");
        let keyless_ok = p.credential.as_deref() == Some("none");
        let eligible: Vec<&crate::router::catalog::Model> = cat
            .group(provider)
            .filter(|m| {
                matches!(
                    m.availability(),
                    "api" | "cookie" | "local_workflow" | "gflow"
                )
            })
            .collect();
        let current_models = rows(&raw, "configuredModels")
            .iter()
            .map(|m| string(m, "id"))
            .collect::<Vec<_>>();
        let defaults = if eligible.is_empty() && !local && provider != "custom" {
            ""
        } else {
            q.opt("model")
                .or_else(|| raw["defaultModel"].as_str())
                .unwrap_or("")
        };
        let url_value = raw["baseUrl"].as_str().or(p.base.as_deref()).unwrap_or("");
        let identity = if id.is_empty() { provider } else { id };
        let action = if id.is_empty() {
            "Add connection"
        } else {
            "Edit connection"
        };
        Ok(frame(
            "connections",
            action,
            html! {
                form.sheet.setup action="action" method="post" enctype="multipart/form-data" autocomplete="off"{
                    (self.security("save"))(hidden("provider",provider))
                    div.between{div.modelhead{(super::icons::badge(&p.id, "lg", &p.name))div{h2{(p.name)}small.endpoint-row{"Endpoint: " code{(url_value)}}}}(external(&p.docs,"Official Docs"))}
                    @if let Some(note)=&p.note{p.hint{(note)}}
                    label{"Connection name" input name="connection" value=(identity) maxlength="64" required readonly[!id.is_empty()] pattern="[a-zA-Z0-9_\x5c-]+";}
                    @if local || is_cookie {
                        label{"Base URL" input type="url" name="base_url" required value=(url_value) placeholder="https://example.org/api";}
                    }
                    @if is_cookie {
                        div.cookie-guide {
                            strong { "How to get the session Cookie" }
                            ol {
                                li { "Sign in to " (p.name) " in your browser." }
                                li { "Fast path: open Cookie Editor on that tab, select Export, and copy as \"Cookie header\"." }
                                li { "Manual path: press F12 → Network, click an authenticated request, and copy the Cookie header value without the \"Cookie:\" prefix." }
                            }
                            small.hint { "Treat this Cookie like a password. It is stored encrypted locally and redacted from all logs and receipts." }
                        }
                        label{"Session Cookie header"
                            input type="password" name="key" autocomplete="new-password" maxlength="65536" placeholder=[(!id.is_empty()).then_some("Leave blank to keep the current cookie").or(Some("session=...; ..."))];
                        }
                    } @else if is_gflow {
                        div.cookie-guide {
                            strong { "Uses your local Google Flow session (gflow-cli)" }
                            p.hint { "No API key is required. Install the optional gflow-cli integration from Help or run " code { (crate::services::gflow::login_command()) } " to sign in locally." }
                        }
                    } @else if !local {
                        label{(if keyless_ok { "API key (optional for free tier)" } else { "API key" })
                            input type="password" name="key" autocomplete="new-password" maxlength="8192" placeholder=[(!id.is_empty()).then_some("Leave blank to keep the current key")];
                        }
                        p.hint{"Stored locally on this device and never included in tool responses or logs."}
                    }
                    @if provider=="vertex"{
                        div.pair{
                            label{"Google Cloud project" input name="project_id" required value=(string(&raw,"projectId"));}
                            label{"Location" input name="location" required value=(raw["location"].as_str().unwrap_or("us-central1"));}
                        }
                    }
                    @if provider=="adobe"{label{"Client ID" input name="client_id" required value=(string(&raw,"clientId"));}}
                    @if local{
                        (hidden("chosen","workflow"))
                        h3{"ComfyUI workflow"}
                        label{"API-format workflow" input type="file" name="graph_file" accept=".json,application/json" required[id.is_empty()];}
                        p.hint{"Export the graph in API format. Resolution: Unlimited (no artificial cap in local ComfyUI)."}
                        label{"Input bindings" textarea name="bindings" rows="4" required{
                            (raw["workflow"].get("bindings").cloned().unwrap_or_else(||json!({"prompt":{"node":"6","input":"text"}})).to_string())
                        }}
                        label{"Output node IDs, separated by commas" input name="outputs" value=(rows(&raw["workflow"],"outputNodes").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")) required placeholder="9";}
                        label.check{input type="checkbox" name="require_gpu" value="yes" checked[raw["workflow"]["requireGpu"]!=false];"Require a GPU on this server"}
                    }@else if eligible.is_empty(){
                        div.warnbox role="status" {
                            strong { "No automated API route available yet" }
                            p.hint { "Catalog entries for " (p.name) " remain browseable for reference and website handoff, but no executable API, cookie, or local workflow route is available to configure." }
                        }
                    }@else{
                        fieldset{legend{"Enabled models"}
                            @let check_all_by_default = current_models.is_empty();
                            div.bulk-bar {
                                p.hint{"Select up to 1,000 models. All available models are checked by default for new connections."}
                                div.actions {
                                    button.btn.small.ghost type="button" data-check-group="models" data-check-op="all" { "Select all" }
                                    button.btn.small.ghost type="button" data-check-group="models" data-check-op="none" { "Clear all" }
                                    span.hint data-check-count="models" {}
                                }
                            }
                            div.choices.choices-grid tabindex="0" aria-label="Available models"{
                                @for row in &eligible{
                                    label.choice-card{
                                        input type="checkbox" name="chosen" data-check-item="models" value=(row.id) checked[check_all_by_default||defaults==row.id||current_models.contains(&row.id.as_str())];
                                        div.choice-text{
                                            strong{(row.name)}
                                            @if row.id!=row.name{code.choice-id{(row.id)}}
                                        }
                                    }
                                }
                            }
                        }
                        label{"Default model ID (optional)" input name="first" value=(defaults) placeholder="Leave blank to use first selected model";}
                    }
                    details{
                        summary{"Network and proxy"}
                        label{"HTTP or HTTPS proxy" input type="url" name="proxy_url" value=(string(&raw["proxy"],"url")) placeholder="http://127.0.0.1:8080";}
                        (select("family","IP family",&["auto","ipv4","ipv6"],string(&raw["proxy"],"family"),""))
                        p.hint{"Leave the proxy blank for a direct connection. Keep credentials out of URLs."}
                    }
                    @if eligible.is_empty() && !local && provider != "custom" {
                        div.actions{a.btn.primary href="providers"{"Back to Providers"}}
                    } @else {
                        label.check{input type="checkbox" name="default" value="yes" checked[root["defaultConnection"]==id||root["connections"].as_object().is_some_and(|m|m.is_empty())];"Use this connection by default"}
                        div.actions{button.primary type="submit"{"Review connection"(icon("next"))}a.btn href="connections"{"Cancel"}}
                    }
                }
            },
        ))
    }

    fn change_fields(&self, form: &Form) -> Result<Value> {
        let id = form.required("connection")?;
        if form.get("action") == "manage" {
            return Ok(json!({"action":form.required("change")?,"connection":id}));
        }
        let provider = form.required("provider")?;
        let mut models = if provider == "custom" {
            form.required("custom_models")?
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        } else {
            form.chosen.clone()
        };
        if let Some(first) = form.opt("first") {
            let i = models.iter().position(|v| v == first).ok_or_else(|| {
                invalid("Select the default model in the list, or clear the default field.")
            })?;
            models[..=i].rotate_right(1);
        }
        let mut change = json!({"connection":id,"action":"save","provider":provider,"models":models,"default":form.get("default")=="yes"});
        for key in ["project_id", "location", "client_id", "base_url", "adapter"] {
            if let Some(value) = form.opt(key) {
                change[key] = json!(value);
            }
        }
        if let Some(url) = form.opt("proxy_url") {
            let prev = typed(&self.app.current()?.config.value["connections"][id]["proxy"])?;
            if prev.get("secretEnv").is_none()
                || prev["url"] != url
                || prev["family"].as_str().unwrap_or("auto") != form.get("family")
            {
                change["proxy"] = json!({"url":url,"family":form.get("family")});
            }
        } else {
            change["proxy"] = Value::Null;
        }
        if form.opt("edit").is_some() || form.get("adapter") == "openai-images" {
            change["edit"] = form.parse("edit", Value::Null)?;
        }
        if provider == "comfyui" {
            let old =
                typed(&self.app.current()?.config.value["connections"][id]["workflow"]["graph"])?;
            let graph = form.parse("graph_file", old)?;
            let bindings = form.parse("bindings", Value::Null)?;
            let outputs = form
                .required("outputs")?
                .split(',')
                .map(str::trim)
                .collect::<Vec<_>>();
            change["workflow"] = json!({"graph":graph,"bindings":bindings,"outputNodes":outputs,"requireGpu":form.get("require_gpu")=="yes"});
        }
        Ok(change)
    }

    pub(super) async fn settings_review(&self, mut form: Form) -> Result<Html> {
        let change = self.change_fields(&form)?;
        let review = self
            .call("configure_connection", json!({"change":change}))
            .await?;
        let args = json!({"change":change,"revision":review["revision"]});
        let details = html! {
            p{(string(&change,"connection")) " · " (string(&change,"action"))}
            @if change["action"]=="remove"{p.warnbox{"Removing this connection can interrupt access to pending jobs. Your existing output files stay in place."}}
            @if let Some(base)=change["base_url"].as_str(){p{"Destination " code{(base)}}}
            @if let Some(proxy)=change["proxy"]["url"].as_str(){p{"Proxy " code{(proxy)}}}
            @if let Some(w)=change.get("workflow"){details{summary{"ComfyUI bindings"}(raw(&w["bindings"]))}}
        };
        self.review_page("configure_connection", args, form.secret.take(), details)
    }
}
