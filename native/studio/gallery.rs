use super::{
    Form, Html, Result, Studio, Value,
    forms::url,
    shell::{frame, hidden, icon, raw, rows, select, string, tag},
};
use maud::html;
use serde_json::json;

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
                    "provider" | "mode" | "query" | "status" | "available_only"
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

impl Studio {
    pub(super) fn preview(&self, item: &Value, latest: bool) -> Html {
        let id = string(item, "output_id");
        let src = url("original", &[("id", id)]);
        let job = string(item, "request_id");
        html! {section.stage{
            div.scopetop{strong{(if latest{"Latest output"}else{"Original"})}span{(info(item))}}
            div.media{
                @match kind(item){
                    "video"=>video controls preload="metadata" src=(src) aria-label="Generated video"{"Video playback requires a browser with MP4 support."},
                    "audio"=>audio controls preload="metadata" src=(src) aria-label="Generated audio"{},
                    "3d"=>div.blank{(icon("3d"))h2{"3D model"}p{"Download the original GLB to inspect its geometry."}},
                    _=>a href=(src) target="_blank" rel="noreferrer"{img src=(src) alt="Open original image in a new tab";},
                }
            }
            div.scopebottom{
                @if !job.is_empty(){a href=(url("jobs",&[("id",job)])){(icon("jobs"))"Receipt"}}
                a href=(url("create",&[("source_id",id)])){(icon("create"))"Use as source"}
                a href=(url("download",&[("id",id)])) download{(icon("download"))"Download"}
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
        let results = self
            .call("list_outputs", json!({"limit":12,"offset":q.offset()?}))
            .await?;
        Ok(frame(
            "library",
            "Library",
            html! {
                @if rows(&results,"outputs").is_empty(){section.blank{(icon("library")) h2{"No files on this page"}p{"Completed jobs save their original files here."}a.btn href="jobs"{"View jobs"}}}
                @else{
                    p.lead{"Open a file to verify its bytes, review the receipt or use it in another request."}
                    div.gallery{
                        @for item in rows(&results,"outputs"){
                            @let id=string(item,"output_id");
                            a.tile href=(url("library",&[("id",id)])){
                                div.tilemedia{
                                    @if kind(item)=="image"{
                                        img loading="lazy" src=(url("thumbnail",&[("id",id)])) alt="Image preview";
                                    }@else{(icon(kind(item)))}
                                }
                                strong{(info(item))}
                                small{(id)}
                            }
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
        let mut args = json!({"limit":20,"offset":q.offset()?});
        if let Some(status) = q.opt("status") {
            args["status"] = json!(status);
        }
        let result = self.call("list_jobs", args).await?;
        Ok(frame(
            "jobs",
            "Jobs",
            html! {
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
                        a.job href=(url("jobs",&[("id",id)])){
                            div{strong{(string(item,"connection"))} small{(id)}}
                            span{(tag(string(item,"status")))}
                            span{(item["output_count"].as_u64().unwrap_or(0)) " files"}
                            time{(string(item,"updated_at"))}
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
        frame(
            "jobs",
            "Job receipt",
            html! {
                section.sheet{
                    div.between{h2{(string(job,"requested_model"))}(tag(state))}
                    dl.facts{
                        dt{"Request ID"}dd.mono{(id)}
                        dt{"Connection"}dd{(string(job,"connection"))}
                        dt{"Last update"}dd{(string(job,"updated_at"))}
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
    }
}
