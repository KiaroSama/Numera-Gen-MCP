use super::{
    Form, Html, Result, Studio, Value,
    forms::url,
    gallery::paging,
    invalid,
    shell::{external, frame, hidden, icon, label, raw, rows, select, string, tag},
};
use crate::{
    config::media::MODES,
    router::{
        catalog::{self, Model},
        handoff::PROFILES,
    },
};
use maud::html;
use serde_json::json;

pub(super) fn limits(model: &Model) -> Html {
    let l = &model.limits;
    html! {
        dl.facts{
            @for (key,name) in [("resolutions","Resolution"),("sizes","Sizes"),("formats","Formats"),("aspect_ratios","Ratios"),("durations","Seconds")]{
                @if let Some(options)=l[key].as_array().filter(|v|!v.is_empty()){
                    dt{(name)}
                    dd{(options.iter().map(|s|s.as_str().map(str::to_string).unwrap_or_else(||s.to_string())).collect::<Vec<_>>().join(" · "))}
                }
            }
            @if let (Some(a),Some(b))=(l["min_duration"].as_u64(),l["max_duration"].as_u64()){dt{"Duration"}dd{(a)"–"(b)" seconds"}}
            @for (key,name) in [("max_side","Longest side (px)"),("max_pixels","Pixel limit"),("max_references","References"),("max_prompt","Prompt length")]{
                @if let Some(n)=l[key].as_u64(){dt{(name)}dd{(n)}}
            }
            @if let Some(value)=l["unit_usd"].as_f64(){dt{"Unit rate"}dd{(format!("USD {value}"))}}
        }
        @if l.get("resolutions").is_none()&&l.get("max_pixels").is_none()&&l.get("sizes").is_none()&&model.outputs().iter().any(|v|matches!(*v,"image"|"video")){
            p.hint{"The provider hasn’t confirmed a maximum size for this route. Verify the original after generation."}
        }
    }
}

pub(super) fn route_connections<'a>(
    config: &'a super::Compat,
    provider: &str,
    model: &str,
) -> Vec<&'a str> {
    if crate::router::catalog::get()
        .ok()
        .and_then(|cat| cat.model(provider, model).ok())
        .is_none_or(|row| {
            !matches!(
                row.availability(),
                "api" | "local_workflow" | "gflow" | "cookie"
            )
        })
    {
        return Vec::new();
    }
    config["connections"]
        .as_object()
        .into_iter()
        .flat_map(|map| map.iter())
        .filter_map(|(name, c)| {
            let serving = crate::router::brand::resolve_serving_provider(
                c["provider"].as_str().unwrap_or(""),
                c["adapter"].as_str().unwrap_or(""),
                c["baseUrl"].as_str().unwrap_or(""),
                "",
            );
            if c["enabled"] == true
                && serving == provider
                && crate::router::probe::eligible(c, model).is_ok()
            {
                name.as_str()
            } else {
                None
            }
        })
        .collect()
}

impl Studio {
    pub(super) fn route_actions(&self, config: &super::Compat, row: &Model, base: &str) -> Html {
        if !matches!(
            row.availability(),
            "api" | "cookie" | "local_workflow" | "gflow"
        ) {
            return html! {};
        }
        let names = route_connections(config, &row.provider, &row.id);
        html! {
            @if names.is_empty() {
                a.btn.small href=(url(&format!("{base}setup"), &[("provider",&row.provider),("model",&row.id)])){"Connect"}
            }
            @for name in &names {
                form method="post" action=(format!("{base}action")) {
                    (self.security("test_model"))
                    (hidden("provider", &row.provider))
                    (hidden("model", &row.id))
                    (hidden("connection", name))
                    button.btn.small.ghost type="submit" { "Test" @if names.len()>1 {" · " (name)} }
                }
                a.btn.small.primary href=(url(&format!("{base}create"), &[("connection", name), ("model", &row.id)])) {
                    "Use model" @if names.len()>1 {" · " (name)}
                }
            }
        }
    }

    pub(super) async fn screen(&self, route: &str, q: &Form) -> Result<Html> {
        match route {
            "home" => self.home_page().await,
            "create" => self.composer(q, None).await,
            "providers" => self.providers_page(q),
            r if r.starts_with("providers/") && r.len() > "providers/".len() => {
                let id = &r["providers/".len()..];
                if id.contains('/')
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    return Err(invalid("Invalid provider identifier."));
                }
                Box::pin(self.provider_detail(id, None, None)).await
            }
            "models" => self.catalog_page(q),
            "connections" => self.connections().await,
            "relay" => self.relay_page(q),
            "setup" => self.setup(q),
            "usage" => self.usage_page(q).await,
            "library" => self.library(q).await,
            "jobs" => self.jobs(q).await,
            "storage" => self.storage().await,
            "tools" => self.explorer(q),
            "help" => self.help_page().await,
            "handoff" => handoff(self, q),
            _ => Err(invalid("Choose a page from the workspace.")),
        }
    }

    fn catalog_page(&self, q: &Form) -> Result<Html> {
        let cat = catalog::get()?;
        let snapshot = self.app.current()?;
        let sort = q.opt("sort").unwrap_or("provider_asc");
        let mut args = json!({"limit":20,"offset":q.offset()?,"available_only":q.get("available_only")=="yes","sort":sort});
        for key in ["mode", "provider", "query"] {
            if let Some(text) = q.opt(key) {
                args[key] = json!(text);
            }
        }
        let result = cat.list(&args)?;
        let total = result["total"].as_u64().unwrap_or(0);
        let sort_options = [
            ("provider_asc", "Provider (A–Z)"),
            ("name_asc", "Name (A–Z)"),
            ("name_desc", "Name (Z–A)"),
            ("price_asc", "Price (Low → High)"),
            ("price_desc", "Price (High → Low)"),
            ("resolution_desc", "Max Resolution"),
            ("modes_desc", "Most Modes"),
        ];
        Ok(frame(
            "models",
            "Model catalog",
            html! {
                form.filters.filters-grid action="models" method="get"{
                    label.grow{"Search" input type="search" name="query" placeholder="Model name or ID" value=(q.get("query")) maxlength="300";}
                    label{"Provider" select name="provider"{
                        option value=""{"All providers"}
                        @for p in &cat.providers{option value=(p.id) selected[q.get("provider")==p.id]{(p.name)}}
                    }}
                    (select("mode","Mode",MODES,q.get("mode"),"All modes"))
                    label{"Sort by" select name="sort"{
                        @for (val, text) in sort_options {
                            option value=(val) selected[sort==val] { (text) }
                        }
                    }}
                    div.filter-actions {
                        label.check{input type="checkbox" name="available_only" value="yes" checked[q.get("available_only")=="yes"];"Connectable only"}
                        button.primary type="submit"{"Apply"}
                    }
                }
                div.between{
                    p{strong{(total)} " routes · Catalog checked " (catalog::CHECKED)}
                    a href="models"{"Clear filters"}
                }
                @if let Some(id)=q.opt("provider"){
                    @let p=cat.provider(id)?;
                    div.notice{
                        div.modelhead { (super::icons::badge(&p.id, "md", &p.name)) p{(p.note.as_deref().unwrap_or("Check the provider’s terms and model limits."))} }
                        (external(&p.docs,"Official guide"))
                    }
                }
                @if rows(&result,"models").is_empty(){
                    section.blank{(icon("models"))h2{"No matching models"}p{"Try fewer filters or clear your search."}a.btn href="models"{"Show all models"}}
                }
                div.catalog{
                    @for item in rows(&result,"models"){
                        @let row=cat.model(string(item,"provider"),string(item,"id"))?;
                        @let p=cat.provider(&row.provider)?;
                        @let availability=row.availability();
                        article.catalogrow{
                            div.between{
                                div.modelhead{
                                    (super::icons::badge(&p.id, "md", &p.name))
                                    div{h2{(row.name)}small{(p.name)" · "(row.id)}}
                                }
                                div.actions{
                                    (tag(availability))
                                    (self.route_actions(&snapshot.config.value, row, ""))
                                }
                            }
                            div.modes{@for mode in &row.modes{span{(label(mode))}}}
                            @if let Some(note)=&row.note{p{(note)}}
                            details{
                                summary{"Limits & controls"}
                                (limits(row))
                                (external(&p.docs,"Provider documentation"))
                                (raw(&row.limits))
                            }
                        }
                    }
                }
                (paging(q,"models",&result,20))
            },
        ))
    }

    async fn storage(&self) -> Result<Html> {
        let value = self.call("cleanup_storage", json!({})).await?;
        let n = value["eligible_files"].as_u64().unwrap_or(0);
        Ok(frame(
            "storage",
            "Storage",
            html! {
                section.sheet{
                    h2{"Automatic cleanup"}
                    p{"Studio checks for expired files at startup and during use. Unused cost approvals expire after 15 minutes. Temporary uploads and previews expire after a day."}
                    p.notice{"Cleanup keeps your original outputs, saved connections, credentials and job history."}
                    dl.facts{
                        dt{"Eligible files"}dd{(n)}
                        dt{"Reclaimable space"}dd{(value["eligible_bytes"].as_u64().unwrap_or(0))" bytes"}
                    }
                    @if value["limited"]==true{p.warnbox{"The scan reached its file limit. Some folders need another check."}}
                    div.actions{
                        form action="action" method="post"{(self.security("cleanup"))button disabled[n==0]{"Review cleanup"}}
                        a.btn href="storage"{"Scan again"}
                    }
                }
            },
        ))
    }

    fn explorer(&self, q: &Form) -> Result<Html> {
        let tools = crate::mcp::tools::definitions()?;
        let name = q.opt("tool").unwrap_or("router_catalog");
        let tool = tools
            .iter()
            .find(|t| t.name == name)
            .ok_or_else(|| invalid("Select a tool from the list."))?;
        Ok(frame(
            "tools",
            "Tool explorer",
            html! {
                p.lead{"Run the same operations as the CLI and MCP. Paid requests, cancellations and changes require a second step."}
                div.studio{
                    section.compose{
                        form.pick action="tools" method="get"{
                            label{"Operation" select name="tool"{@for entry in &tools{option value=(entry.name.as_ref()) selected[entry.name==name]{(entry.name.as_ref())}}}}
                            button{"Load"}
                        }
                        p{(tool.description.as_deref().unwrap_or(""))}
                        form.stack action="action" method="post"{
                            (self.security("tool"))(hidden("tool",name))
                            label{"Arguments (JSON)" textarea.code name="args" rows="10" spellcheck="false" required{
                                (match name{"router_catalog"=>"{\"available_only\":true,\"limit\":5}","plan_generation"=>"{\"prompt\":\"A short film about rain\",\"output\":\"video\"}",_=>"{}"})
                            }}
                            p.hint{"Keep keys out of JSON. Enter credentials under Connections."}
                            button.primary{"Continue"(icon("next"))}
                        }
                    }
                    div.schema{h2{"Input schema"}(raw(&Value::Object((*tool.input_schema).clone())))}
                }
                section.sheet {
                    h2 { "Connect an MCP client" }
                    p.hint { "Paste this entry into Claude Desktop, Claude Code (.mcp.json), Cursor, or Codex." }
                    @let mcp_json = r#"{"mcpServers":{"numera-gen":{"command":"Numera-Gen","args":["bridge"]}}}"#;
                    @let codex_toml = "[mcp_servers.numera-gen]\ncommand = \"Numera-Gen\"\nargs = [\"bridge\"]";
                    div.tools-snippet-grid {
                        div.tools-snippet-card {
                            div.between {
                                strong { "JSON (Claude / Cursor / .mcp.json)" }
                                button.btn.small.ghost.copy-btn type="button" data-copy=(mcp_json) { "Copy" }
                            }
                            pre tabindex="0" { code { (mcp_json) } }
                        }
                        div.tools-snippet-card {
                            div.between {
                                strong { "TOML (Codex)" }
                                button.btn.small.ghost.copy-btn type="button" data-copy=(codex_toml) { "Copy" }
                            }
                            pre tabindex="0" { code { (codex_toml) } }
                        }
                    }
                }
            },
        ))
    }
}

fn handoff(studio: &Studio, q: &Form) -> Result<Html> {
    let profile = q.opt("profile").unwrap_or(PROFILES[0]);
    let example = match profile {
        "comic-builder" | "comic-colorizer" => json!({"references":[]}),
        "revayat-comic" => json!({"variant":"clean","zones":1}),
        "revayat-novel" => json!({"block_id":"chapter-1","asset_id":"illustration-1"}),
        "revayat-scientific" => {
            json!({"dpi":300,"figures":[{"figure_id":"fig1","pdf_page":1,"x0":10,"y0":10,"x1":82,"y1":154}]})
        }
        _ => return Err(invalid("Choose a handoff profile.")),
    };
    Ok(frame(
        "handoff",
        "Handoffs",
        html! {
            p.lead{"Check the receiving project’s limits before generating or editing media. These checks stay on your device."}
            nav.pillbar aria-label="Handoff profiles" {
                @for p in PROFILES {
                    a.pill aria-current=[(*p == profile).then_some("true")] href=(url("handoff", &[("profile", p)])) { (label(p)) }
                }
            }
            div.studio{
                div.compose{
                    form.pick action="handoff" method="get"{
                        (select("profile","Destination",PROFILES,profile,""))
                        button{"Load"}
                    }
                    form.stack action="action" method="post"{
                        (studio.security("handoff"))(hidden("profile",profile))
                        label{"Project inputs (JSON)" textarea.code name="args" rows="12"{(serde_json::to_string_pretty(&example).unwrap_or_default())}}
                        button.primary{"Check handoff"(icon("next"))}
                    }
                }
                section.sheet{
                    h2{(label(profile))}
                    @match profile{
                        "comic-builder"=>p{"Include the connection and model. List each reference by SHA-256. Review any page with more than five distinct references before splitting panels."},
                        "comic-colorizer"=>p{"Reserve the first slot for the clean source. Supply an opaque ID and SHA-256 for each patch. Keep the label raster with your project."},
                        "revayat-comic"=>p{"Choose clean or lettered artwork. For two to four regions, specify the square sheet_size in pixels. Leave a four-pixel divider between cells."},
                        "revayat-novel"=>p{"Bind the illustration to a single block and asset. Check the source and the flattened PNG against the approval mask."},
                        _=>p{"Preserve the original figure. Enter the displayed PDF coordinates in points, with page numbering starting at one. This profile cannot request a generated replacement."},
                    }
                    @if matches!(profile,"comic-colorizer"|"revayat-novel"){
                        p{"For a local pixel check, add pixel_check with source, edited and mask paths inside an approved input directory. The mask must use 0 for protected pixels and 255 for editable ones."}
                    }
                    p.notice{"The receiving project still owns final approval and export."}
                }
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_exact_routes_are_offered() {
        let model = "gpt-image-2";
        let base = json!({"enabled":true,"provider":"openai","adapter":"generator","configuredModels":[{"id":model}]});
        let mut config = json!({"connections":{"missing":base,"first":base,"second":base,"disabled":base,"denied":base,"limited":base,"other":base}});
        let c = &mut config["connections"];
        c["missing"]["configuredModels"][0]["id"] = json!("other");
        c["disabled"]["enabled"] = json!(false);
        c["denied"]["deniedModels"] = json!([model]);
        c["limited"]["allowedModels"] = json!(["other"]);
        c["other"]["provider"] = json!("venice");
        let cfg = super::super::Compat::from_serde(&config).unwrap();
        assert_eq!(
            route_connections(&cfg, "openai", model),
            ["first", "second"]
        );
        assert!(route_connections(&cfg, "openai", "no-such-id").is_empty());
    }
}
