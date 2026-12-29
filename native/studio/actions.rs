use super::{
    Compat, Form, Html, Result, Studio, Value,
    forms::url,
    invalid,
    shell::{self, frame, hidden, icon, raw, rows, string, tag},
    typed,
};
use crate::{
    compat::canonical_json::fingerprint, config::managed, devtools::private_files::Secret,
    error::NumeraError,
};
use maud::html;
use serde_json::json;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(super) struct Review {
    created: Instant,
    profile: String,
    operation: String,
    args: Value,
    key: Option<Secret>,
    bytes: usize,
}
const LIFETIME: Duration = Duration::from_secs(900);

fn cost(name: &str) -> bool {
    matches!(
        name,
        "generate_image" | "edit_image" | "generate_media" | "confirm_test"
    )
}
fn prompt(name: &str) -> &'static str {
    match name {
        "configure_connection" => "Save these changes",
        "cleanup_storage" => "Remove expired files",
        "cancel_job" => "Cancel this job",
        _ => "Approve one request",
    }
}

fn safe_preview(value: &Value) -> Value {
    match value {
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(key, val)| {
                    let shown = if matches!(
                        key.as_str(),
                        "path"
                            | "data_url"
                            | "url"
                            | "base64"
                            | "apiKey"
                            | "token"
                            | "secret"
                            | "secretFile"
                            | "secretDpapiFile"
                            | "workflow"
                    ) {
                        json!("[private]")
                    } else {
                        safe_preview(val)
                    };
                    (key.clone(), shown)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(safe_preview).collect()),
        Value::String(x) if x.starts_with("data:") || x.contains("://") => {
            json!("[private link or media]")
        }
        _ => value.clone(),
    }
}

impl Studio {
    pub(super) fn review_page(
        &self,
        operation: &str,
        args: Value,
        secret: Option<Secret>,
        details: Html,
    ) -> Result<Html> {
        crate::mcp::tools::validate_fields(operation, &Compat::from_serde(&args)?)?;
        let id = Uuid::new_v4();
        let profile = fingerprint(&self.app.current()?.config.value)?;
        let total = args.to_string().len();
        let title = if cost(operation) {
            "Review generation"
        } else {
            "Review changes"
        };
        let label = prompt(operation);
        let contents = html! {
            section.review{
                h2{(shell::label(operation))}
                (details)
                @if !string(&args,"connection").is_empty(){dl.facts{
                    dt{"Connection"}dd{(string(&args,"connection"))}
                    @for (key,label) in [("model","Model"),("mode","Mode"),("request_id","Request ID")] {
                        @if let Some(text)=args[key].as_str(){dt{(label)}dd{(text)}}
                    }
                    @if let Some(list)=args["references"].as_array(){dt{"Sources"}dd{(list.len())}}
                }}
                @if let Some(text)=args["prompt"].as_str(){blockquote dir="auto"{(text)}}
                @if secret.is_some(){p.notice{"The new key will be stored locally for this connection."}}
                @if cost(operation){p.warnbox{"This sends one request to the selected service. You may be charged for all requested outputs. Cancelling a job may not stop billing."}}
                @if operation=="cancel_job"{p.warnbox{"This stops local waiting. The provider may still finish the job and charge for it."}}
                details{summary{"Review request fields"}(raw(&safe_preview(&args)))}
                form method="post" action="action" data-generation-submit=(matches!(operation, "generate_image" | "edit_image" | "generate_media")) {
                    (self.security("apply")) (hidden("id",&id.to_string()))
                    @if cost(operation){
                        label.check{input type="checkbox" name="approve" value="yes" required;
                          "I approve this destination, all listed inputs and any cost for this request."}
                    }
                    div.actions{
                        button.primary type="submit"{(label)(icon("next"))}
                        button type="submit" name="discard" value="yes" formnovalidate{"Discard"}
                    }
                }
                @if matches!(operation, "generate_image" | "edit_image" | "generate_media") {
                    (super::gallery::generation_stage(super::gallery::generation_kind(string(&args, "mode"), operation), "submitting", true))
                }
                p.hint{"This review expires in 15 minutes. Refreshing a completed submission won’t send it again."}
            }
        };
        let mut tickets = self.review.lock().map_err(|_| NumeraError::runtime())?;
        tickets.retain(|_, entry| entry.created.elapsed() < LIFETIME);
        if tickets.len() >= 24
            || total + tickets.values().map(|r| r.bytes).sum::<usize>() > 128 * 1024 * 1024
        {
            return Err(invalid(
                "Too many open reviews. Discard an earlier review or wait for it to expire.",
            ));
        }
        tickets.insert(
            id,
            Review {
                created: Instant::now(),
                operation: operation.into(),
                args,
                profile,
                key: secret,
                bytes: total,
            },
        );
        Ok(frame(
            if cost(operation) {
                "create"
            } else {
                "connections"
            },
            title,
            contents,
        ))
    }

    async fn approve(&self, form: Form) -> Result<Html> {
        let missing = || {
            invalid(
                "This review expired or was already used. Check Jobs before starting another request.",
            )
        };
        let id = Uuid::parse_str(form.get("id")).map_err(|_| missing())?;
        let item = self
            .review
            .lock()
            .map_err(|_| NumeraError::runtime())?
            .remove(&id)
            .ok_or_else(missing)?;
        if form.get("discard") == "yes" {
            return Ok(frame(
                "create",
                "Review discarded",
                html! {p{"Nothing was sent or saved."}a.btn href="create"{"Return to Studio"}},
            ));
        }
        let snapshot = self.app.current()?;
        if item.created.elapsed() >= LIFETIME
            || item.profile != fingerprint(&snapshot.config.value)?
        {
            return Err(missing());
        }
        let name = item.operation.as_str();
        if cost(name) && form.get("approve") != "yes" {
            return Err(invalid("Approve the cost before submitting this job."));
        }
        let value = if name == "configure_connection" {
            if !managed::is_managed(&snapshot.config, &snapshot.runtime.root) {
                return Err(invalid("Use the managed router for this change."));
            }
            let revision = item.args["revision"].as_str().ok_or_else(missing)?;
            managed::change(
                &snapshot.runtime.root,
                &item.args["change"],
                Some(revision),
                item.key,
            )?
        } else {
            typed(
                &self
                    .app
                    .call_snapshot(
                        snapshot,
                        name,
                        Compat::from_serde(&item.args)?,
                        &self.app.stop.child_token(),
                    )
                    .await?,
            )?
        };
        self.result(name, value)
    }

    pub(super) async fn handle_form(&self, mut form: Form) -> Result<Html> {
        match form.get("action"){
            "apply"=>self.approve(form).await,
            "save"|"manage"=>self.settings_review(form).await,
            "relay_deploy"=>self.relay_deploy(form).await,
            "relay_connect"=>self.relay_connect(form).await,
            "relay_update_url"=>self.relay_update_url(form).await,
            "relay_check"=>self.relay_check(form).await,
            "gif_create"=>self.gif_create(form).await,
            "delete_output"=>self.delete_output_action(form).await,
            "test_model"=>self.test_model_action(form).await,
            "gflow_check"=>self.gflow_action("status").await,
            "gflow_install"=>self.gflow_action("install").await,
            "gflow_update"=>self.gflow_action("update").await,
            "compatible_save"=>self.compatible_save(form).await,
            "import_models"=>self.import_models_action(form).await,
            "import_models_save"=>self.import_models_save(form).await,
            "compose"=>self.composition_review(form).await,
            "budget_save"=>{
                let parse_opt = |k: &str| -> Result<Option<f64>> {
                    match form.opt(k) {
                        None => Ok(None),
                        Some(raw) => {
                            let n = raw.parse::<f64>().map_err(|_| invalid("Enter a valid positive USD amount."))?;
                            if n == 0.0 {
                                Ok(None)
                            } else if !n.is_finite() || n < 0.0 || n > 1_000_000.0 {
                                Err(invalid("Budget limit must be between 0 and 1,000,000 USD."))
                            } else {
                                Ok(Some(n))
                            }
                        }
                    }
                };
                let daily = parse_opt("daily_limit_usd")?;
                let monthly = parse_opt("monthly_limit_usd")?;
                let enforce = form.get("enforce") == "yes";
                let root = self.app.current()?.runtime.root.clone();
                crate::router::usage::save_budget(&root, daily, monthly, enforce)?;
                self.usage_page_with_notice(&Form::default(), Some("Spending caps saved to config/router.json.")).await
            }
            "check"=>{
                let mut args=json!({"connection":form.required("connection")?});
                if let Some(model)=form.opt("model"){args["model"]=json!(model);}
                self.result("check_route",self.call("check_route",args).await?)
            }
            "refresh"=>{
                let args=json!({"request_id":form.required("request_id")?,"refresh":true});
                self.result("get_job",self.call("get_job",args).await?)
            }
            "cancel"=>self.review_page("cancel_job",json!({"request_id":form.required("request_id")?}),None,html!{}),
            "cleanup"=>self.review_page("cleanup_storage",json!({"apply":true}),None,html!{p{"Only expired access checks, previews and uploads are eligible. Saved media and receipts stay in place."}}),
            "handoff"=>{
                let mut args=form.parse("args",json!({}))?;
                if !args.is_object(){return Err(invalid("Enter a JSON object."));}
                args["profile"]=json!(form.required("profile")?);
                self.result("plan_handoff",self.call("plan_handoff",args).await?)
            }
            "tool"=>{
                let name=form.fields.remove("tool").ok_or_else(||invalid("Select a tool."))?;
                let mut args=form.parse("args",json!({}))?;
                if !args.is_object(){return Err(invalid("Enter a JSON object."));}
                if cost(&name) || name=="cancel_job" || (name=="cleanup_storage"&&args["apply"]==true) ||
                    (name=="configure_connection" && args.get("revision").is_some()){
                    if matches!(name.as_str(),"generate_image"|"edit_image"|"generate_media")&&args.get("request_id").is_none(){
                        args["request_id"]=json!(Uuid::new_v4());
                    }
                    self.review_page(&name,args,None,html!{})
                }else{self.result(&name,self.call(&name,args).await?)}
            }
            _=>Err(invalid("Choose an action from Studio.")),
        }
    }

    fn result(&self, name: &str, value: Value) -> Result<Html> {
        if !string(&value, "request_id").is_empty()
            && (cost(name) || name == "get_job" || name == "cancel_job")
        {
            return Ok(self.receipt(&value));
        }
        if name == "check_route" {
            let test = &value["test"];
            let access = string(&value["probe"], "access");
            let result = html! {
                div.between{h2{(string(&value,"model"))}(tag(access))}
                dl.facts{
                    dt{"Connection"}dd{(string(&value,"connection"))}
                    dt{"Access check"}dd{(match access{"setup_required"=>"Provide a service key.","responded"=>"The service replied.","failed"=>"The service did not return a usable response.",_=>"Access is still unknown."})}
                    @if let Some(listed)=value["probe"]["model_listed"].as_bool(){dt{"Model listing"}dd{(if listed{"Listed"}else{"Absent from this response"})}}
                    dt{"Generation"}dd{"Untested. This check sent no job."}
                    @if let Some(reason)=value["probe"]["reason"].as_str(){dt{"Details"}dd{(reason)}}
                    @if let Some(rate)=value["unit_usd"].as_f64(){dt{"Published unit rate"}dd{(format!("USD {rate} per provider unit"))}}
                }
                @if let Some(page)=value["docs"].as_str(){(shell::external(page,"Check the provider’s terms"))}
            };
            if let Some(id) = test["test_id"].as_str() {
                return self.review_page("confirm_test",json!({"test_id":id,"confirm_cost":true}),None,html!{
                    (result)h3{"Optional cost test"}p{"This is the complete test request. It uses a fixed sample."}
                    (raw(&test["request"]))
                });
            }
            return Ok(frame(
                "connections",
                "Access check",
                html! {section.sheet{(result)
                    p{"No automatic test is available for this setup. Review the model’s required inputs and your key."}
                    a.btn href="connections"{"Back to connections"}
                }},
            ));
        }
        if name == "configure_connection" && value["saved"] == true {
            return Ok(frame(
                "connections",
                "Connection saved",
                html! {
                    section.sheet{
                        h2{(string(&value,"connection"))}
                        p{"The router saved your changes. A running job keeps its original connection."}
                        div.actions{
                            @if !matches!(string(&value,"action"),"disable"|"remove"){
                                a.btn.primary href=(url("create",&[("connection",string(&value,"connection"))])){"Use connection"}
                            }
                            a.btn href="connections"{"View connections"}
                        }
                    }
                },
            ));
        }
        let back = match name {
            "cleanup_storage" => "storage",
            "plan_handoff" => "handoff",
            _ => "tools",
        };
        Ok(frame(
            back,
            &shell::label(name),
            html! {section.sheet{
                @if name=="cleanup_storage"{h2{(value["removed"].as_u64().unwrap_or(0))" files removed"}}
                @if name=="plan_handoff"{
                    h2{(shell::label(string(&value,"action")))}
                    p{(string(&value,"review"))}
                    @if !rows(&value,"crops").is_empty(){p{"Coordinates use displayed PDF points."}}
                }
                (raw(&value))
                a.btn href=(back){"Back to " (back)}
            }},
        ))
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn actions_helpers_cover_every_clause() {
        assert!(cost("generate_image"));
        assert!(cost("edit_image"));
        assert!(cost("generate_media"));
        assert!(cost("confirm_test"));
        assert!(!cost("list_models"));

        assert_eq!(prompt("configure_connection"), "Save these changes");
        assert_eq!(prompt("cleanup_storage"), "Remove expired files");
        assert_eq!(prompt("cancel_job"), "Cancel this job");
        assert_eq!(prompt("generate_image"), "Approve one request");

        let p = safe_preview(&json!({
            "prompt": "hello",
            "apiKey": "secret-val",
            "token": "tok",
            "secret": "sec",
            "path": "C:/private",
            "data_url": "data:image/png;base64,AA==",
            "nested": ["https://example.com/x", "data:image/png;base64,BB==", 42, true]
        }));
        assert_eq!(p["prompt"], "hello");
        assert_eq!(p["apiKey"], "[private]");
        assert_eq!(p["token"], "[private]");
        assert_eq!(p["nested"][0], "[private link or media]");
        assert_eq!(p["nested"][1], "[private link or media]");
        assert_eq!(p["nested"][2], 42);
    }
}
