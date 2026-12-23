use super::{
    Form, Html, Result, Studio, Value,
    forms::url,
    icons,
    shell::{frame, hidden, icon, raw, rows, select, string, tag},
};
use maud::html;
use serde_json::json;
use std::path::Path;

pub(super) fn paging(q: &Form, route: &str, total: &Value, page: usize) -> Html {
    let current = q.offset().unwrap_or(0);
    let path = |offset: usize| {
        let val = offset.to_string();
        let mut params = q
            .fields
            .iter()
            .filter(|(k, _)| {
                matches!(
                    k.as_str(),
                    "provider" | "mode" | "query" | "status" | "available_only" | "kind"
                )
            })
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<Vec<_>>();
        params.push(("offset", val.as_str()));
        url(route, &params)
    };
    html! {nav.pager aria-label="Pages"{
        @if current>0{a.btn href=(path(current.saturating_sub(page))){"Previous"}}
        @if current>0 || total["next_offset"].is_number(){span{"Page " (1+current/page)}}
        @if let Some(offset)=total["next_offset"].as_u64(){a.btn href=(path(offset as usize)){"Next"(icon("next"))}}
    }}
}

fn kind(v: &Value) -> &str {
    v["kind"].as_str().unwrap_or("image")
}

fn info(v: &Value) -> String {
    let meta = if v["media"].is_object() {
        &v["media"]
    } else {
        v
    };
    let mut label = string(v, "mime_type")
        .split('/')
        .next_back()
        .unwrap_or("")
        .to_uppercase();
    if let (Some(w), Some(h)) = (meta["width"].as_u64(), meta["height"].as_u64()) {
        label.push_str(&format!(" · {w} × {h}"));
    }
    if let Some(d) = meta["duration_ms"].as_u64() {
        label.push_str(&format!(" · {:.1} s", d as f64 / 1000.));
    }
    if let Some(n) = v["bytes"].as_u64() {
        label.push_str(&format!(" · {:.1} KiB", n as f64 / 1024.));
    }
    label
}

fn read_recent_logs(log_dir: &Path, limit: usize) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(log_dir) else {
        return Vec::new();
    };
    let mut files = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "log"))
        .filter_map(|e| {
            let modified = e.metadata().ok()?.modified().ok()?;
            Some((modified, e.path()))
        })
        .collect::<Vec<_>>();
    files.sort_by_key(|a| std::cmp::Reverse(a.0));
    let Some((_, latest)) = files.first() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(latest) else {
        return Vec::new();
    };
    text.lines()
        .rev()
        .take(limit)
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect()
}

fn cost_badge(v: &Value) -> Html {
    if let Some(usd) = v["cost_usd"].as_f64() {
        let formatted = if usd >= 0.01 {
            format!("${usd:.4}")
        } else {
            format!("${usd:.6}")
        };
        let src = string(v, "cost_source");
        html! { span.tag.info title=(src) { (formatted) } }
    } else {
        html! {}
    }
}

impl Studio {
    fn output_available(&self, id: &str) -> bool {
        let Ok(snapshot) = self.app.current() else {
            return false;
        };
        let Some(root_str) = snapshot.config.value["outputDir"].as_str() else {
            return false;
        };
        let Ok(root) = std::fs::canonicalize(root_str) else {
            return false;
        };
        let Ok(guard) = self.app.store.lock() else {
            return false;
        };
        let Ok(rec) = guard.output(id) else {
            return false;
        };
        let Some(raw_str) = rec["path"].as_str() else {
            return false;
        };
        std::fs::canonicalize(raw_str).is_ok_and(|p| p.starts_with(&root) && p.is_file())
    }

    pub(super) fn output_tile(&self, item: &Value) -> Html {
        let id = string(item, "output_id");
        let k = kind(item);
        let available = self.output_available(id);
        html! {
            a.tile href=(url("library", &[("id", id)])) {
                div.tilemedia {
                    @if !available {
                        div.missing-media {
                            (icon(k))
                            span { "File unavailable" }
                        }
                    } @else if k == "image" {
                        img loading="eager" decoding="async" src=(url("thumbnail", &[("id", id)])) alt="Image preview";
                    } @else {
                        (icon(k))
                    }
                }
                div.tile-meta {
                    strong { (info(item)) }
                    small { (id) }
                }
            }
        }
    }

    pub(super) fn preview(&self, item: &Value, latest: bool) -> Html {
        let id = string(item, "output_id");
        let src = url("original", &[("id", id)]);
        let job = string(item, "request_id");
        let available = self.app.original_media(id).is_ok();
        html! {section.stage{
            div.scopetop{strong{(if latest{"Latest output"}else{"Original"})}span{(info(item))}}
            div.media{
                @if !available {
                    div.blank {
                        (icon(kind(item)))
                        h2 { "Original file unavailable" }
                        p { "The receipt exists, but the file bytes could not be verified under outputs/." }
                    }
                } @else {
                    @match kind(item){
                        "video"=>video controls preload="metadata" src=(src) aria-label="Generated video"{"Video playback requires a browser with MP4 support."},
                        "audio"=>audio controls preload="metadata" src=(src) aria-label="Generated audio"{},
                        "3d"=>div.blank{(icon("3d"))h2{"3D model"}p{"Download the original GLB to inspect its geometry."}},
                        _=>a href=(src) target="_blank" rel="noreferrer"{img src=(src) alt="Open original image in a new tab";},
                    }
                }
            }
            div.scopebottom{
                @if !job.is_empty(){a href=(url("jobs",&[("id",job)])){(icon("jobs"))"Receipt"}}
                @if available {
                    a href=(url("create",&[("source_id",id)])){(icon("create"))"Use as source"}
                    a href=(url("download",&[("id",id)])) download{(icon("download"))"Download"}
                }
            }
        }}
    }

    pub(super) async fn library(&self, q: &Form) -> Result<Html> {
        if let Some(id) = q.opt("id") {
            let v = self
                .call("get_media_output_info", json!({"output_id":id}))
                .await?;
            return Ok(frame(
                "library",
                "Original file",
                html! {
                    div.studio{
                        section.sheet{h2{"File details"}p{(tag("verified"))}
                            dl.facts{dt{"Format"}dd{(info(&v))}dt{"Output ID"}dd{(id)}dt{"SHA-256"}dd.mono{(string(&v,"sha256"))}}
                            a.btn href="library"{"All files"}
                        }(self.preview(&v,false))
                    }
                },
            ));
        }
        let active_kind = q.opt("kind").unwrap_or("all");
        let results = self
            .call("list_outputs", json!({"limit":12,"offset":q.offset()?}))
            .await?;
        let all_rows = rows(&results, "outputs");
        let filtered: Vec<&Value> = all_rows
            .iter()
            .filter(|item| active_kind == "all" || kind(item) == active_kind)
            .collect();
        let pills = [
            ("all", "All"),
            ("image", "Images"),
            ("video", "Video"),
            ("audio", "Audio"),
            ("3d", "3D"),
        ];
        Ok(frame(
            "library",
            "Library",
            html! {
                nav.pillbar aria-label="Filter media kind" {
                    @for (k, lbl) in pills {
                        a.pill aria-current=[(k == active_kind).then_some("true")] href=(url("library", &[("kind", k)])) { (lbl) }
                    }
                }
                @if filtered.is_empty(){section.blank{(icon("library")) h2{"No files on this page"}p{"Completed jobs save their original files here."}a.btn href="jobs"{"View jobs"}}}
                @else{
                    p.lead{"Open a file to verify its bytes, review the receipt or use it in another request."}
                    div.gallery{
                        @for item in filtered {
                            (self.output_tile(item))
                        }
                    }
                }
                (paging(q,"library",&results,12))
            },
        ))
    }

    pub(super) async fn jobs(&self, q: &Form) -> Result<Html> {
        if let Some(id) = q.opt("id") {
            return Ok(self.receipt(
                &self
                    .call("get_job", json!({"request_id":id,"refresh":false}))
                    .await?,
            ));
        }
        let tab = q.opt("tab").unwrap_or("jobs");
        if tab == "logs" {
            let snapshot = self.app.current()?;
            let log_dir = snapshot.config.value["logging"]["directory"]
                .as_str()
                .map(Path::new)
                .unwrap_or_else(|| Path::new("logs"));
            let entries = read_recent_logs(log_dir, 120);
            return Ok(frame(
                "jobs",
                "Jobs & Logs",
                html! {
                    nav.pillbar aria-label="Jobs and Logs tabs" {
                        a.pill href="jobs" { "Jobs" }
                        a.pill aria-current="true" href="jobs?tab=logs" { "Logs" }
                    }
                    section.sheet {
                        div.between {
                            h2 { "Latest runtime log" }
                            a.btn.small href="jobs?tab=logs" { "Refresh" }
                        }
                        p.hint { "Showing the newest 120 redacted structured log entries from the active log file." }
                        @if entries.is_empty() {
                            div.blank { (icon("jobs")) h2 { "No log entries found" } p { "Runtime events appear here as Studio and MCP operate." } }
                        } @else {
                            div.log-list role="log" {
                                @for entry in &entries {
                                    @let lvl = string(entry, "level");
                                    @let ts = string(entry, "timestamp");
                                    div.log-row {
                                        span.log-ts { (ts.get(11..23).unwrap_or(ts)) }
                                        (tag(lvl))
                                        span.log-comp { "[" (string(entry, "component")) "]" }
                                        span.log-msg {
                                            (string(entry, "message"))
                                            @if let Some(code) = entry["code"].as_str() {
                                                " " code { "code=" (code) }
                                            }
                                            @if let Some(stage) = entry["stage"].as_str() {
                                                " " code { "stage=" (stage) }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
            ));
        }

        let mut args = json!({"limit":20,"offset":q.offset()?});
        if let Some(status) = q.opt("status") {
            args["status"] = json!(status);
        }
        let result = self.call("list_jobs", args).await?;
        let snapshot = self.app.current()?;
        Ok(frame(
            "jobs",
            "Jobs & Logs",
            html! {
                nav.pillbar aria-label="Jobs and Logs tabs" {
                    a.pill aria-current="true" href="jobs" { "Jobs" }
                    a.pill href="jobs?tab=logs" { "Logs" }
                }
                form.filters action="jobs" method="get"{
                    (select("status","Status",&["running","outcome_unknown","completed","partial","failed","cancelled"],q.get("status"),"All jobs"))
                    button type="submit"{"Filter"}
                }
                @if rows(&result,"jobs").is_empty(){
                    section.blank{(icon("jobs"))h2{"No matching jobs"}p{"Submitted requests appear here with a status and a receipt."}}
                }
                div.joblist{
                    @for item in rows(&result,"jobs"){
                        @let id=string(item,"request_id");
                        @let conn_name = string(item, "connection");
                        @let c = &snapshot.config.value["connections"][conn_name];
                        @let full_rec = self.app.store.lock().ok().and_then(|s| s.get(id).ok());
                        @let req_model = full_rec
                            .as_ref()
                            .and_then(|r| r.value["requested_model"].as_str().map(str::to_owned))
                            .unwrap_or_else(|| c["defaultModel"].as_str().unwrap_or("").to_owned());
                        @let pid = icons::infer_provider_id(
                            c["provider"].as_str().unwrap_or(""),
                            c["adapter"].as_str().unwrap_or(""),
                            &req_model,
                        );
                        @let cost_val = if item["cost_usd"].is_number() {
                            item.clone()
                        } else if let Some(ref r) = full_rec {
                            if let Some(usd) = r.value["cost_usd"].as_f64() {
                                json!({"cost_usd": usd, "cost_source": r.value["cost_source"].as_str().unwrap_or("")})
                            } else {
                                let out_n = r.value["outputs"].as_array().map_or(0usize, Vec::len);
                                if out_n > 0 {
                                    let rec = crate::router::usage::resolve_actual_cost(
                                        r.value.get("usage").and_then(|u| u.to_serde().ok()).as_ref(),
                                        crate::router::usage::lookup_catalog_model(&req_model),
                                        &req_model,
                                        &json!({}),
                                        out_n,
                                    );
                                    rec.cost_usd.map_or(json!({}), |u| json!({"cost_usd": u, "cost_source": rec.source}))
                                } else {
                                    json!({})
                                }
                            }
                        } else {
                            json!({})
                        };
                        a.job href=(url("jobs",&[("id",id)])){
                            div.job-id {
                                (icons::badge(&pid, "sm", &pid))
                                div {
                                    strong{(if req_model.is_empty() { conn_name } else { req_model.as_str() })}
                                    small{(conn_name) " · " (id)}
                                }
                            }
                            (cost_badge(&cost_val))
                            span{(tag(string(item,"status")))}
                            span{(item["output_count"].as_u64().unwrap_or(0)) " files"}
                            time{(string(item,"updated_at").get(..19).unwrap_or(string(item,"updated_at")))}
                            (icon("next"))
                        }
                    }
                }
                (paging(q,"jobs",&result,20))
            },
        ))
    }

    pub(super) fn receipt(&self, job: &Value) -> Html {
        let id = string(job, "request_id");
        let state = string(job, "status");
        let pid =
            icons::infer_provider_id("", string(job, "adapter"), string(job, "requested_model"));
        frame(
            "jobs",
            "Job receipt",
            html! {
                section.sheet{
                    div.between{
                        div.modelhead {
                            (icons::badge(&pid, "md", &pid))
                            h2{(string(job,"requested_model"))}
                        }
                        div.actions {
                            (cost_badge(job))
                            (tag(state))
                        }
                    }
                    dl.facts{
                        dt{"Request ID"}dd.mono{(id)}
                        dt{"Connection"}dd{(string(job,"connection"))}
                        dt{"Last update"}dd{(string(job,"updated_at"))}
                        @if let Some(usd) = job["cost_usd"].as_f64() {
                            dt{"Recorded cost"}
                            dd { (format!("${usd:.6}")) " · " (tag(string(job, "cost_source"))) }
                        }
                        @if let Some(draft)=job["draft_id"].as_str(){dt{"Draft ID"}dd{(draft)}}
                    }
                    @if state=="outcome_unknown"{
                        p.warnbox{"The service may have accepted this job. Check its status with this ID. Sending it again could cost more."}
                    }
                    @for warning in rows(job,"warnings").iter().filter_map(Value::as_str){p.notice{(warning)}}
                    @for error in rows(job,"errors"){p.warnbox{(string(error,"message"))}}
                    div.actions{
                        @if matches!(state,"running"|"outcome_unknown"|"partial"|"prepared"){
                            form method="post" action="action"{(self.security("refresh"))(hidden("request_id",id))button.primary{"Check existing job"}}
                            @if state=="running"{form method="post" action="action"{(self.security("cancel"))(hidden("request_id",id))button.danger{"Cancel job"}}}
                        }
                        a.btn href="jobs"{"All jobs"}
                    }
                    details{summary{"Receipt details"}(raw(job))}
                }
                @for item in rows(job,"outputs"){(self.preview(item,false))}
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_helpers_render_paging_kind_and_info() {
        assert_eq!(kind(&json!({})), "image");
        assert_eq!(kind(&json!({"kind":"3d"})), "3d");
        let label = info(&json!({
            "mime_type": "video/mp4",
            "media": {"width": 1280, "height": 720, "duration_ms": 4500},
            "bytes": 2048
        }));
        assert!(label.contains("MP4"));
        assert!(label.contains("1280 × 720"));
        assert!(label.contains("4.5 s"));
        assert!(label.contains("2.0 KiB"));

        let q = Form {
            fields: std::collections::BTreeMap::from([
                ("offset".into(), "12".into()),
                ("provider".into(), "openai".into()),
            ]),
            ..Form::default()
        };
        let rendered = paging(&q, "library", &json!({"next_offset": 24}), 12).into_string();
        assert!(rendered.contains("Previous"));
        assert!(rendered.contains("Next"));
        assert!(rendered.contains("Page 2"));
        assert!(
            cost_badge(&json!({"cost_usd": 0.0123, "cost_source": "provider_reported"}))
                .into_string()
                .contains("$0.0123")
        );
        assert!(
            cost_badge(&json!({"cost_usd": 0.0005}))
                .into_string()
                .contains("$0.000500")
        );
        assert!(cost_badge(&json!({})).into_string().is_empty());

        // info() without media object and without bytes, plus paging with all filter keys
        let bare = info(&json!({"mime_type": "image/png"}));
        assert_eq!(bare, "PNG");
        assert_eq!(kind(&json!({"kind": "video"})), "video");
        assert_eq!(kind(&json!({"kind": "audio"})), "audio");
        let full_q = Form {
            fields: std::collections::BTreeMap::from([
                ("offset".into(), "12".into()),
                ("provider".into(), "openai".into()),
                ("mode".into(), "text-to-image".into()),
                ("query".into(), "cat".into()),
                ("status".into(), "completed".into()),
                ("available_only".into(), "1".into()),
                ("kind".into(), "image".into()),
                ("ignored".into(), "x".into()),
            ]),
            ..Form::default()
        };
        let p_full = paging(&full_q, "library", &json!({"next_offset": 24}), 12).into_string();
        assert!(p_full.contains("Previous") && p_full.contains("Next"));
        let p_empty = paging(&Form::default(), "library", &json!({}), 12).into_string();
        assert!(!p_empty.contains("Previous") && !p_empty.contains("Next"));

        // read_recent_logs: missing dir, empty dir, non-.log only, invalid+valid JSON lines
        let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join(format!("gallery-tests-{}", uuid::Uuid::new_v4()));
        assert!(read_recent_logs(&base, 10).is_empty());
        std::fs::create_dir_all(&base).unwrap();
        assert!(read_recent_logs(&base, 10).is_empty());
        std::fs::write(base.join("ignore.txt"), "{}\n").unwrap();
        assert!(read_recent_logs(&base, 10).is_empty());
        std::fs::write(
            base.join("a.log"),
            "not-json\n{\"level\":\"INFO\",\"message\":\"first\"}\n",
        )
        .unwrap();
        std::fs::write(
            base.join("b.log"),
            "bad-line\n{\"level\":\"WARNING\",\"message\":\"second\"}\n",
        )
        .unwrap();
        let entries = read_recent_logs(&base, 10);
        assert_eq!(entries.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
}
