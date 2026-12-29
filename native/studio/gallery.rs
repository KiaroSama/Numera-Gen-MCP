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
                    "provider" | "mode" | "query" | "status" | "available_only" | "kind" | "sort"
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

/// Classify by output modality, not the reference media type.
pub(super) fn generation_kind(mode: &str, operation: &str) -> &'static str {
    match mode.rsplit("-to-").next().unwrap_or("") {
        "image" => "image",
        "video" => "video",
        "audio" => "audio",
        "3d" => "3d",
        _ if matches!(operation, "generate_image" | "edit_image" | "generate" | "edit") => "image",
        _ => "generic",
    }
}

pub(super) fn generation_stage(kind: &str, state: &str, initially_hidden: bool) -> Html {
    let label = match kind {
        "image" => "Image",
        "video" => "Video",
        "audio" => "Audio",
        "3d" => "3D model",
        _ => "Media",
    };
    html! {
        section.generation-stage data-generation-stage="" data-generation-kind=(kind) hidden[initially_hidden] aria-label="Generation status" {
            div.generation-art aria-hidden="true" {
                div.generation-orb {}
                div.generation-sweep {}
                @if kind == "audio" {
                    div.generation-wave {
                        @for _ in 0..9 { span {} }
                    }
                }
                @if kind == "video" { div.generation-film { span {} span {} span {} } }
                @if kind == "3d" { div.generation-ring {} }
            }
            div.generation-caption role="status" {
                strong { (label) " · " (if state == "submitting" {"Submitting request"} else {"Generation pending"}) }
                small { "Waiting for provider updates. Decorative animation, not a live preview or progress estimate." }
            }
        }
    }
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
    fn output_available_in(&self, root: Option<&Path>, id: &str) -> bool {
        let Some(root) = root else {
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
        std::fs::canonicalize(raw_str).is_ok_and(|p| p.starts_with(root) && p.is_file())
    }

    pub(super) fn canonical_output_root(&self) -> Option<std::path::PathBuf> {
        let snapshot = self.app.current().ok()?;
        let root_str = snapshot.config.value["outputDir"].as_str()?;
        std::fs::canonicalize(root_str).ok()
    }

    fn output_available_for(&self, root: Option<&Path>, item: &Value, id: &str) -> bool {
        let Some(root) = root else {
            return false;
        };
        if let Some(raw_str) = item["path"].as_str() {
            return std::fs::canonicalize(raw_str)
                .is_ok_and(|p| p.starts_with(root) && p.is_file());
        }
        self.output_available_in(Some(root), id)
    }

    pub(super) fn output_tile_with_root(&self, item: &Value, root: Option<&Path>) -> Html {
        let id = string(item, "output_id");
        let k = kind(item);
        let available = self.output_available_for(root, item, id);
        let model = string(item, "model");
        let conn_name = string(item, "connection");
        let conn_serde = self
            .app
            .current()
            .ok()
            .and_then(|s| s.config.value["connections"][conn_name].to_serde().ok());
        let tile_brand =
            crate::router::brand::resolve_route_brand(conn_serde.as_ref(), Some(item), model);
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
                    div.between {
                        div.modelhead {
                            (icons::route_badge(&tile_brand, "sm", &tile_brand.provider_id))
                            strong { (info(item)) }
                        }
                    }
                    div.tile-tags {
                        @if !model.is_empty() {
                            span.tile-model.mono { (model) }
                        }
                        (cost_badge(item))
                    }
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
                        _ => div.zoom-wrap {
                            button.zoom-trigger type="button" data-zoom-src=(src) data-zoom-alt=(info(item)) aria-label="Open fullscreen zoom viewer" {
                                img src=(src) alt="Generated image preview";
                                span.zoom-hint aria-hidden="true" { (icon("search")) " Zoom" }
                            }
                        },
                    }
                }
            }
            div.scopebottom{
                @if !job.is_empty(){a href=(url("jobs",&[("id",job)])){(icon("jobs"))"Receipt"}}
                @if available {
                    a href=(url("create",&[("source_id",id)])){(icon("create"))"Use as source"}
                    @if kind(item) == "image" {
                        a href=(url("library",&[("tab","gif"),("spritesheet",id)])){(icon("image"))"Make GIF"}
                    }
                    a href=(url("download",&[("id",id)])) download{(icon("download"))"Download"}
                }
            }
        }}
    }

    pub(super) async fn library(&self, q: &Form) -> Result<Html> {
        self.library_with_notice(q, None).await
    }

    pub(super) async fn library_with_notice(&self, q: &Form, notice: Option<&str>) -> Result<Html> {
        if let Some(id) = q.opt("id") {
            let v = self
                .call("get_media_output_info", json!({"output_id":id}))
                .await?;
            let clean_path = crate::files::output::strip_windows_unc(string(&v, "path"));
            let req_id = string(&v, "request_id");
            let meta = {
                let guard = self.app.store.lock().ok();
                guard
                    .as_ref()
                    .and_then(|s| s.receipt_meta_for_request(req_id))
            };
            let (model_name, conn_name, cost_opt, cost_src) = meta.unwrap_or_default();
            return Ok(frame(
                "library",
                "Original file",
                html! {
                    div.studio{
                        section.sheet{
                            h2{"File details"}
                            div.actions {
                                (tag("verified"))
                                @if let Some(usd) = cost_opt {
                                    span.tag.info title=(cost_src) { (format!("${usd:.4}")) }
                                }
                            }
                            dl.facts{
                                dt{"Format"}dd{(info(&v))}
                                @if !model_name.is_empty() {
                                    dt{"Model"}dd.mono{(model_name)}
                                }
                                @if !conn_name.is_empty() {
                                    dt{"Connection"}dd{(conn_name)}
                                }
                                @if let Some(usd) = cost_opt {
                                    dt{"Cost"}
                                    dd {
                                        strong { (if usd >= 0.01 { format!("${usd:.4}") } else { format!("${usd:.6}") }) }
                                        @if !cost_src.is_empty() { span.hint { " (" (cost_src) ")" } }
                                    }
                                }
                                dt{"Output ID"}dd.mono{(id)}
                                @if !clean_path.is_empty() {
                                    dt{"Path"}
                                    dd.path-row {
                                        code.path-text {(clean_path)}
                                        button.btn.small.ghost.copy-btn type="button" data-copy=(clean_path) { "Copy path" }
                                    }
                                }
                                dt{"SHA-256"}dd.mono{(string(&v,"sha256"))}
                            }
                            div.actions {
                                a.btn href="library"{"All files"}
                                @if kind(&v) == "image" {
                                    a.btn href=(url("library",&[("tab","gif"),("spritesheet",id)])){"Make GIF"}
                                }
                                form method="post" action="action" data-confirm="Delete this output file and remove it from the library?" {
                                    (self.security("delete_output"))
                                    (hidden("output_id", id))
                                    button.danger type="submit" { "Delete file" }
                                }
                            }
                        }(self.preview(&v,false))
                    }
                },
            ));
        }
        let tab = q.opt("tab").unwrap_or("files");
        if tab == "gif" {
            return self.gif_maker(q).await;
        }
        let active_kind = q.opt("kind").unwrap_or("all");
        let offset = q.offset()?;
        let enriched = self
            .app
            .store
            .lock()
            .map_err(|_| crate::error::NumeraError::storage())?
            .list_outputs_enriched(offset as u32, 12)?;
        let results = json!({
            "outputs": enriched.iter().take(12).collect::<Vec<_>>(),
            "next_offset": if enriched.len() > 12 { json!(offset + 12) } else { Value::Null },
        });
        let all_rows = rows(&results, "outputs");
        let filtered: Vec<&Value> = all_rows
            .iter()
            .filter(|item| active_kind == "all" || kind(item) == active_kind)
            .collect();
        let out_root = self.canonical_output_root();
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
                @if let Some(msg) = notice {
                    p.okbox role="status" { (msg) }
                }
                nav.pillbar aria-label="Filter media kind" {
                    @for (k, lbl) in pills {
                        a.pill aria-current=[(k == active_kind).then_some("true")] href=(url("library", &[("kind", k)])) { (lbl) }
                    }
                    a.pill href="library?tab=gif" { (icon("image")) "GIF Maker" }
                }
                @if filtered.is_empty(){section.blank{(icon("library")) h2{(if q.offset().unwrap_or(0) == 0 && active_kind == "all" { "Your library is empty" } else { "No files match this view" })}p{"Completed jobs save their original files here."}a.btn href="jobs"{"View jobs"}}}
                @else{
                    p.lead{"Open a file to inspect its path, verify bytes, zoom fullscreen, or build an animated GIF."}
                    div.gallery{
                        @for item in filtered {
                            (self.output_tile_with_root(item, out_root.as_deref()))
                        }
                    }
                }
                (paging(q,"library",&results,12))
            },
        ))
    }

    async fn gif_maker(&self, q: &Form) -> Result<Html> {
        let results = self
            .call("list_outputs", json!({"limit":48,"offset":0}))
            .await?;
        let images: Vec<&Value> = rows(&results, "outputs")
            .iter()
            .filter(|item| kind(item) == "image")
            .collect();
        let preselect = q.opt("spritesheet").unwrap_or("");
        let out_root = self.canonical_output_root();
        Ok(frame(
            "library",
            "GIF Maker",
            html! {
                nav.pillbar aria-label="Library tabs" {
                    a.pill href="library" { "All files" }
                    a.pill aria-current="true" href="library?tab=gif" { (icon("image")) "GIF Maker" }
                }
                section.sheet {
                    h2 { "Build an animated GIF" }
                    p.lead { "Select multiple images to combine as frames, or pick one spritesheet image and enter its grid dimensions. Processing runs locally in pure Rust with zero network calls." }
                    @if images.is_empty() {
                        div.blank {
                            (icon("image"))
                            h2 { "No images available yet" }
                            p { "Generate or save PNG/JPEG/WebP images first, then build animated GIFs here." }
                            a.btn.primary href="create" { "Open Create" }
                        }
                    } @else {
                        form.stack method="post" action="action" {
                            (self.security("gif_create"))
                            div.ctrl-grid-4 {
                                label { "Mode"
                                    select name="gif_mode" {
                                        option value="frames" selected[preselect.is_empty()] { "Multi-frame sequence" }
                                        option value="spritesheet" selected[!preselect.is_empty()] { "Spritesheet grid slicer" }
                                    }
                                }
                                label { "FPS (1–30)" input type="number" name="fps" min="1" max="30" value="8"; }
                                label { "Loop (0 = forever)" input type="number" name="loop_count" min="0" max="65535" value="0"; }
                                label { "Max width (px)" input type="number" name="max_width" min="32" max="1024" placeholder="Original"; }
                            }
                            div.ctrl-grid-2 {
                                label { "Spritesheet columns (1–16)" input type="number" name="cols" min="1" max="16" value="2"; }
                                label { "Spritesheet rows (1–16)" input type="number" name="rows" min="1" max="16" value="2"; }
                            }
                            h3 { "Choose source image(s)" }
                            div.gif-picker {
                                @for item in &images {
                                    @let id = string(item, "output_id");
                                    @let avail = self.output_available_in(out_root.as_deref(), id);
                                    @if avail {
                                        label.gif-choice {
                                            input type="checkbox" name="frame_id" value=(id) checked[id == preselect];
                                            img loading="lazy" src=(url("thumbnail", &[("id", id)])) alt="Frame candidate";
                                            span { (info(item)) }
                                        }
                                    }
                                }
                            }
                            div.actions {
                                button.primary type="submit" { (icon("image")) "Create animated GIF" }
                                a.btn href="library" { "Cancel" }
                            }
                        }
                    }
                }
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
                        @let conn_serde = c.to_serde().ok();
                        @let job_rec_serde = full_rec.as_ref().and_then(|r| r.value.to_serde().ok());
                        @let job_brand = crate::router::brand::resolve_route_brand(
                            conn_serde.as_ref(),
                            job_rec_serde.as_ref(),
                            &req_model,
                        );
                        @let pid = job_brand.provider_id.clone();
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
                                        crate::router::usage::lookup_catalog_model_for(r.value["provider"].as_str().unwrap_or(""), &req_model),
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
                                (icons::route_badge(&job_brand, "sm", &pid))
                                div {
                                    strong{(if req_model.is_empty() { conn_name } else { req_model.as_str() })}
                                    small{(conn_name) " · " (id)}
                                }
                            }
                            (cost_badge(&cost_val))
                            span{(tag(string(item,"status")))}
                            @let out_n = item["output_count"].as_u64().unwrap_or(0);
                            span{(out_n) (if out_n == 1 { " file" } else { " files" })}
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
        fn strip_unc_paths(v: &mut Value) {
            match v {
                Value::String(s) if s.starts_with(r"\\?\") => {
                    *s = crate::files::output::strip_windows_unc(s);
                }
                Value::Array(items) => items.iter_mut().for_each(strip_unc_paths),
                Value::Object(map) => map.values_mut().for_each(strip_unc_paths),
                _ => {}
            }
        }
        let mut clean_job = job.clone();
        strip_unc_paths(&mut clean_job);
        let id = string(&clean_job, "request_id");
        let state = string(&clean_job, "status");
        let conn_name = string(&clean_job, "connection");
        let conn_serde = self
            .app
            .current()
            .ok()
            .and_then(|s| s.config.value["connections"][conn_name].to_serde().ok());
        let receipt_brand = crate::router::brand::resolve_route_brand(
            conn_serde.as_ref(),
            Some(&clean_job),
            string(&clean_job, "requested_model"),
        );
        let pid = receipt_brand.provider_id.clone();
        frame(
            "jobs",
            "Job receipt",
            html! {
                section.sheet{
                    div.between{
                        div.modelhead {
                            (icons::route_badge(&receipt_brand, "md", &pid))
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
                    details{summary{"Receipt details"}(raw(&clean_job))}
                }
                @if matches!(state, "prepared" | "submitting" | "running" | "finalizing") {
                    (generation_stage(generation_kind(string(job, "mode"), string(job, "operation")), state, false))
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
        assert_eq!(generation_kind("video-to-audio", "media"), "audio");
        assert_eq!(generation_kind("image-to-video", "media"), "video");
        assert_eq!(generation_kind("3d-to-3d", "media"), "3d");
        assert_eq!(generation_kind("", "edit"), "image");
        assert_eq!(generation_kind("unknown", "media"), "generic");
        let stage = generation_stage("video", "running", false).into_string();
        assert!(stage.contains("Decorative animation"));
        assert!(stage.contains("data-generation-kind=\"video\""));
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
