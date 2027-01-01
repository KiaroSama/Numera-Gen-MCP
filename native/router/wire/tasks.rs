//! Poll the original handle. Provider URLs never select a new API, token or job.
use super::{
    Outcome,
    replies::{artifact, bytes, encoded, json_body, output, single, values},
    safe_id,
    transport::Session,
    unexpected,
};
use crate::{
    compat::value::Value as ConfigValue, config::PinnedConnection, error::Result,
    http::api::ApiResponse, media::Kind, router::catalog::Model,
};
use reqwest::Method;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

pub fn minimum_poll_ms(engine: &str, attempt: u32) -> u64 {
    match engine {
        "pixai-image" | "pixai-video" | "runway" | "runway-image" | "runway-video"
        | "runway-upscale" | "runway-audio" | "runway-3d" => 5_000,
        "civitai" => [2_000, 5_000, 10_000, 15_000, 30_000][(attempt as usize).min(4)],
        "meshy" | "tripo" | "tripo-image" | "veo" | "suno-music" => 5_000,
        "higgsfield" => 2_000,
        _ => 2_000,
    }
}

fn identifier<'a>(row: &Model, handle: &'a Value) -> Result<&'a str> {
    if handle["kind"] != "generator" || handle["engine"] != row.engine {
        return Err(unexpected());
    }
    handle["id"]
        .as_str()
        .filter(|s| safe_id(s))
        .ok_or_else(unexpected)
}

fn adobe_path<'a>(handle: &'a Value, id: &str) -> Result<&'a str> {
    let path = handle["detail"]["status"].as_str().ok_or_else(unexpected)?;
    if !["v3/status/", "v4/status/", "v4/jobs/", "v4/images/jobs/"]
        .iter()
        .any(|prefix| path.strip_prefix(prefix) == Some(id))
    {
        return Err(unexpected());
    }
    Ok(path)
}

fn bfl_base(origin: &str) -> Result<String> {
    let url = url::Url::parse(origin).map_err(|_| unexpected())?;
    let allowed = url.host_str().is_some_and(|s| {
        s == "api.bfl.ai"
            || s.strip_prefix("api.")
                .and_then(|s| s.strip_suffix(".bfl.ai"))
                .is_some_and(|zone| {
                    !zone.is_empty()
                        && zone.len() <= 28
                        && zone.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
    });
    if !allowed
        || url.scheme() != "https"
        || url.port().is_some()
        || origin != url.origin().ascii_serialization()
    {
        return Err(unexpected());
    }
    Ok(format!("{origin}/v1"))
}

async fn fetch(s: &Session<'_>, id: &str, handle: &Value) -> Result<ApiResponse> {
    let engine = s.model.engine.as_str();
    let detail = &handle["detail"];
    let path = match engine {
        "kling" | "kling-draft" => {
            return s
                .read(Method::GET, "tasks", json!({"task_ids":id}), Value::Null)
                .await;
        }
        "higgsfield" => format!("requests/{id}/status"),
        "venice-video" | "venice-music" | "venice-voice-changer" => {
            let kind = match engine {
                "venice-music" => "audio",
                "venice-voice-changer" => "audio/voice-changer",
                _ => "video",
            };
            return s
                .read(
                    Method::POST,
                    &format!("{kind}/retrieve"),
                    json!({}),
                    json!({"model":s.model.id,"queue_id":id,"delete_media_on_completion":false}),
                )
                .await;
        }
        "bfl-image" | "bfl-video" => {
            let mut conn = s.pinned.value().clone();
            conn["baseUrl"] = bfl_base(detail["origin"].as_str().ok_or_else(unexpected)?)?.into();
            return s
                .read_at(
                    &conn,
                    Method::GET,
                    "get_result",
                    json!({"id":id}),
                    Value::Null,
                )
                .await;
        }
        "veo" => {
            let operation = detail["operation"].as_str().ok_or_else(unexpected)?;
            if s.model.provider == "google" {
                if !operation.starts_with(&format!("models/{}/operations/", s.model.id))
                    || operation.contains("..")
                {
                    return Err(unexpected());
                }
                return s.get(operation).await;
            }
            let conn = s.pinned.value();
            let project = conn["projectId"].as_str().ok_or_else(unexpected)?;
            let region = conn["location"].as_str().ok_or_else(unexpected)?;
            let prefix = format!(
                "projects/{project}/locations/{region}/publishers/google/models/{}",
                s.model.id
            );
            if operation != format!("{prefix}/operations/{id}") {
                return Err(unexpected());
            }
            return s
                .read(
                    Method::POST,
                    &format!("{prefix}:fetchPredictOperation"),
                    json!({}),
                    json!({"operationName":operation}),
                )
                .await;
        }
        "pixai-image" | "pixai-video" => format!("task/{id}"),
        "meta-video" | "relay-video" | "openrouter-video" | "grok-edit" | "grok-video" => {
            format!("videos/{id}")
        }
        "meshy" | "tripo" | "tripo-image" | "runway" | "runway-image" | "runway-video"
        | "runway-upscale" | "runway-audio" | "runway-3d" => format!("tasks/{id}"),
        "suno-music" => {
            return s
                .read(
                    Method::GET,
                    "generate/record-info",
                    json!({"taskId": id}),
                    Value::Null,
                )
                .await;
        }
        "deep-bria-video" => format!("status/{id}"),
        "gemini-interactions-video" => format!("interactions/{id}"),
        "luma-image" | "luma-video" => format!("generations/{id}"),
        "minimax-video" => {
            return s
                .read(
                    Method::GET,
                    "query/video_generation",
                    json!({"task_id": id}),
                    Value::Null,
                )
                .await;
        }
        "topaz-image" => format!("status/{id}"),
        "vidu-video" => format!("tasks/{id}/creations"),
        "pika-video" => format!("media/jobs/{id}"),
        "qwen-image" | "qwen-video" => format!("tasks/{id}"),
        "replicate" => format!("predictions/{id}"),
        "civitai" => format!("consumer/workflows/{id}"),
        "uncensored-image" => format!("images/generation/jobs/{id}"),
        "surplus-video" => format!("video/generations/{id}"),
        "surplus-music" => format!("music/generations/{id}"),
        "firefly-image" | "firefly-video" => adobe_path(handle, id)?.to_owned(),
        _ => return Err(unexpected()),
    };
    s.get(&path).await
}

fn status(response: &Value) -> Result<Option<Outcome>> {
    let status = response["status"]
        .as_str()
        .or_else(|| response["state"].as_str())
        .or_else(|| response["output"]["task_status"].as_str())
        .ok_or_else(unexpected)?
        .to_ascii_lowercase();
    match status.as_str() {
        "pending" | "submitted" | "waiting" | "running" | "starting" | "processing"
        | "in_progress" | "queued" | "created" | "preparing" | "executing" | "moderating"
        | "pending_processing" | "pending_queued" | "dreaming" | "queueing" => {
            Ok(Some(Outcome::Pending(Value::Null)))
        }
        "failed" | "failure" | "error" | "expired" | "timeout" | "banned" | "nsfw"
        | "content moderated" | "request moderated" | "content_moderated" | "rejected" => {
            Ok(Some(Outcome::Failed("failed")))
        }
        "cancelled" | "canceled" | "stopped" => Ok(Some(Outcome::Failed("cancelled"))),
        "success" | "succeeded" | "complete" | "completed" | "ready" | "done" => Ok(None),
        _ => Err(unexpected()),
    }
}

fn row_for_job<'a>(engine: &str, id: &str, obj: &'a Value) -> Result<&'a Value> {
    let item = match engine {
        "kling" | "kling-draft" => values(&obj["data"])?
            .iter()
            .find(|t| t["id"] == id)
            .ok_or_else(unexpected)?,
        "tripo" => &obj["data"],
        _ => obj,
    };
    let key = match engine {
        "firefly-video" | "firefly-image" => "jobId",
        "uncensored-image" => "job_id",
        "tripo" => "task_id",
        "higgsfield" | "grok-video" | "grok-edit" | "deep-bria-video" => "request_id",
        "venice-video" | "venice-music" | "venice-voice-changer" => "queue_id",
        _ => "id",
    };
    if item.get(key).is_some_and(|v| v != id) || item["is_fallback"] == true {
        return Err(unexpected());
    }
    Ok(item)
}

async fn authenticated(s: &Session<'_>, id: &str, obj: &Value) -> Result<Outcome> {
    let kind = output(s.model)?;
    let mut artifacts = vec![];
    if matches!(s.model.engine.as_str(), "meta-video" | "relay-video") {
        let response = s.get(&format!("videos/{id}/content")).await?;
        artifacts.push(bytes(kind, &response.bytes)?);
    } else if s.model.engine == "openrouter-video" {
        let path = format!("videos/{id}/content");
        for (i, link) in values(&obj["unsigned_urls"])?.iter().enumerate() {
            if link.as_str() != Some(format!("{}/{path}?index={i}", s.base()?).as_str()) {
                return Err(unexpected());
            }
            let content = s
                .read(
                    Method::GET,
                    &path,
                    json!({"index":i.to_string()}),
                    Value::Null,
                )
                .await?;
            artifacts.push(bytes(kind, &content.bytes)?);
        }
    } else {
        for (i, part) in values(&obj["results"])?.iter().enumerate() {
            let path = format!("media/artifacts/{id}/{i}");
            if part["url"] != format!("{}/{path}", s.base()?)
                || part["artifact_index"]
                    .as_u64()
                    .is_some_and(|n| n != i as u64)
            {
                return Err(unexpected());
            }
            let content = s.get(&path).await?;
            artifacts.push(bytes(kind, &content.bytes)?);
        }
    }
    Ok(Outcome::Complete(artifacts))
}

fn finished(model: &Model, obj: &Value, handle: &Value) -> Result<Outcome> {
    let kind = output(model)?;
    let mut items = vec![];
    match model.engine.as_str() {
        "kling" | "kling-draft" => {
            for entry in values(&obj["outputs"])? {
                if entry["type"] != "video" {
                    return Err(unexpected());
                }
                items.push(artifact(
                    kind,
                    entry["url"].as_str().ok_or_else(unexpected)?,
                )?);
            }
            if let Some(id) = obj["outputs"][0]["id"].as_str().filter(|v| safe_id(v)) {
                return Ok(Outcome::Draft(items, id.to_owned()));
            }
        }
        "higgsfield" | "grok-video" | "grok-edit" => return single(kind, &obj["video"]["url"]),
        "luma-image" => return single(kind, &obj["assets"]["image"]),
        "luma-video" => return single(kind, &obj["assets"]["video"]),
        "minimax-video" => return single(kind, &obj["video_url"]),
        "topaz-image" => {
            return single(
                kind,
                obj["result"]
                    .get("download_url")
                    .unwrap_or(&obj["download_url"]),
            );
        }
        "vidu-video" => {
            for item in values(&obj["creations"])? {
                items.push(artifact(
                    kind,
                    item["url"].as_str().ok_or_else(unexpected)?,
                )?);
            }
        }
        "pika-video" => {
            return single(
                kind,
                obj["output"]
                    .get("url")
                    .or_else(|| obj.get("video_url"))
                    .unwrap_or(&obj["url"]),
            );
        }
        "qwen-image" => {
            if model.provider == "qwen"
                && model.id == "wan2.5-i2i-preview"
                && handle["detail"]["wan25_edit"] == true
            {
                let results = values(&obj["output"]["results"])?;
                let mut failures = 0u64;
                for item in results {
                    if let Some(url) = item["url"].as_str() {
                        if item.get("code").is_some() {
                            return Err(unexpected());
                        }
                        items.push(artifact(kind, url)?);
                    } else if item["code"].as_str().is_some_and(|code| !code.is_empty()) {
                        failures += 1;
                    } else {
                        return Err(unexpected());
                    }
                }
                let metrics = &obj["output"]["task_metrics"];
                let success = items.len() as u64;
                if !(1..=4).contains(&(success + failures))
                    || success == 0
                    || metrics["TOTAL"].as_u64() != Some(success + failures)
                    || metrics["SUCCEEDED"].as_u64() != Some(success)
                    || metrics["FAILED"].as_u64() != Some(failures)
                    || obj["usage"]["image_count"].as_u64() != Some(success)
                {
                    return Err(unexpected());
                }
                return Ok(Outcome::Complete(items));
            }
            for item in values(&obj["output"]["results"])? {
                items.push(artifact(
                    kind,
                    item["url"].as_str().ok_or_else(unexpected)?,
                )?);
            }
        }
        "qwen-video" => return single(kind, &obj["output"]["video_url"]),
        "bfl-image" | "bfl-video" => return single(kind, &obj["result"]["sample"]),
        "meshy" => return single(kind, &obj["output"]["model_urls"]["glb"]),
        "tripo" => return single(kind, &obj["output"]["model_url"]),
        "uncensored-image" => return single(kind, &obj["image_url"]),
        "venice-video" => return single(kind, &handle["detail"]["download"]),
        "venice-voice-changer" => {
            return single(
                kind,
                obj.get("audio_url")
                    .unwrap_or(&handle["detail"]["download"]),
            );
        }
        "deep-bria-video" => return single(kind, &obj["video_url"]),
        "pixai-image" | "pixai-video" => {
            for item in values(&obj["outputs"]["mediaUrls"])? {
                items.push(artifact(kind, item.as_str().ok_or_else(unexpected)?)?);
            }
        }
        "replicate" | "runway" | "runway-image" | "runway-video" | "runway-upscale"
        | "runway-audio" | "runway-3d" => {
            if obj["output"].is_string() {
                return single(kind, &obj["output"]);
            }
            for item in values(&obj["output"])? {
                items.push(artifact(kind, item.as_str().ok_or_else(unexpected)?)?);
            }
        }
        "civitai" => {
            for step in values(&obj["steps"])? {
                for image in values(&step["output"]["images"])? {
                    let url = image["url"]
                        .as_str()
                        .or_else(|| image["blob"]["url"].as_str())
                        .ok_or_else(unexpected)?;
                    items.push(artifact(kind, url)?);
                }
            }
        }
        "firefly-image" | "firefly-video" => {
            let outputs = obj["result"].get("outputs").unwrap_or(&obj["outputs"]);
            for item in values(outputs)? {
                let href = item[kind.as_str()]["url"]
                    .as_str()
                    .or_else(|| item["url"].as_str())
                    .or_else(|| item["image"]["presignedUrl"].as_str())
                    .ok_or_else(unexpected)?;
                items.push(artifact(kind, href)?);
            }
        }
        _ => return Err(unexpected()),
    }
    Ok(Outcome::Complete(items))
}

pub async fn poll(
    row: &Model,
    handle: &Value,
    pinned: &PinnedConnection,
    max: usize,
    cancel: &CancellationToken,
) -> Result<Outcome> {
    let session = Session {
        model: row,
        pinned,
        cancel,
        max,
    };
    let id = identifier(row, handle)?;
    let response = match fetch(&session, id, handle).await {
        Err(e) if e.http_status == Some(404) && row.provider == "pixai" => {
            return Ok(Outcome::Pending(Value::Null));
        }
        result => result?,
    };
    if response.status == 202 && response.bytes.is_empty() {
        return Ok(Outcome::Pending(Value::Null));
    }
    if matches!(
        row.engine.as_str(),
        "venice-video" | "venice-music" | "venice-voice-changer"
    ) && let Ok(file) = bytes(output(row)?, &response.bytes)
    {
        return Ok(Outcome::Complete(vec![file]));
    }
    let data = json_body(&response)?;
    if let Some(outcome) = super::contracts_ext::parse_poll(row, &data)? {
        return Ok(outcome);
    }
    if row.engine == "veo" {
        if data["name"]
            .as_str()
            .is_some_and(|name| handle["detail"]["operation"] != name)
        {
            return Err(unexpected());
        }
        if data.get("error").is_some() {
            return Ok(Outcome::Failed("failed"));
        }
        if data["done"] != true {
            return Ok(Outcome::Pending(Value::Null));
        }
        let files = values(&data["response"]["videos"])?
            .iter()
            .map(|v| {
                encoded(
                    Kind::Video,
                    v["bytesBase64Encoded"].as_str().ok_or_else(unexpected)?,
                )
            })
            .collect::<Result<Vec<_>>>()?;
        return Ok(Outcome::Complete(files));
    }
    let obj = row_for_job(&row.engine, id, &data)?;
    if row.provider == "qwen"
        && row.id == "wan2.5-i2i-preview"
        && handle["detail"]["wan25_edit"] == true
        && obj["output"]["task_id"].as_str() != Some(id)
    {
        return Err(unexpected());
    }
    if let Some(state) = status(obj)? {
        return Ok(state);
    }
    if matches!(
        row.engine.as_str(),
        "meta-video" | "relay-video" | "openrouter-video" | "surplus-video" | "surplus-music"
    ) {
        return authenticated(&session, id, obj).await;
    }
    finished(row, obj, handle)
}

pub async fn cancel(
    row: &Model,
    handle: &Value,
    pinned: &PinnedConnection,
    signal: &CancellationToken,
) -> Result<ConfigValue> {
    let session = Session {
        model: row,
        pinned,
        cancel: signal,
        max: 1024 * 1024,
    };
    let id = identifier(row, handle)?;
    let (method, path) = match row.engine.as_str() {
        "runway" | "runway-image" | "runway-video" | "runway-upscale" | "runway-audio"
        | "runway-3d" => (Method::DELETE, format!("tasks/{id}")),
        "replicate" => (Method::POST, format!("predictions/{id}/cancel")),
        _ => {
            return Ok(
                crate::compat::value::json!({"upstream_cancellation":"not_supported","refund_verified":false}),
            );
        }
    };
    session.read(method, &path, json!({}), Value::Null).await?;
    Ok(crate::compat::value::json!({"upstream_cancellation":"requested","refund_verified":false}))
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn wan25_mixed_result_keeps_successful_images_and_rejects_wrong_usage() {
        let m = Model {
            provider: "qwen".into(), id: "wan2.5-i2i-preview".into(), name: "Wan".into(),
            modes: vec!["image-to-image".into()], engine: "qwen-image".into(),
            limits: json!({}), note: None,
        };
        let handle = super::super::replies::job(&m, "https://dashscope-intl.aliyuncs.com/api/v1",
            &json!({"output":{"task_id":"task-1","task_status":"PENDING"}})).unwrap();
        assert_eq!(handle["detail"]["wan25_edit"], true);
        let mut response = json!({
            "output":{"task_id":"task-1","task_status":"SUCCEEDED",
                "results":[{"url":"https://example.com/a.png"},{"code":"Rejected","message":"Failed"}],
                "task_metrics":{"TOTAL":2,"FAILED":1,"SUCCEEDED":1}},
            "usage":{"image_count":1}
        });
        match finished(&m, &response, &handle).unwrap() {
            Outcome::Complete(items) => assert_eq!(items.len(),1),
            _ => panic!("expected successful artifact"),
        }
        response["usage"]["image_count"] = json!(2);
        assert!(finished(&m,&response,&handle).is_err());
        response["output"]["results"][1] = json!({"url":"https://example.com/b.png"});
        response["output"]["task_metrics"] = json!({"TOTAL":2,"FAILED":0,"SUCCEEDED":2});
        // Old handles remain usable without the marker.
        let legacy = json!({"kind":"generator","id":"task-1","engine":"qwen-image","detail":{}});
        assert!(matches!(finished(&m,&response,&legacy),Ok(Outcome::Complete(_))));
    }

    #[test]
    fn task_helpers_cover_every_clause() {
        for (eng, ms) in [
            ("pixai-image", 5_000),
            ("civitai", 2_000),
            ("meshy", 5_000),
            ("higgsfield", 2_000),
            ("other", 2_000),
        ] {
            assert_eq!(minimum_poll_ms(eng, 0), ms);
        }
        assert_eq!(minimum_poll_ms("civitai", 9), 30_000);

        let row = Model {
            provider: "adobe".into(),
            id: "m".into(),
            name: "m".into(),
            modes: vec!["text-to-image".into()],
            engine: "firefly-image".into(),
            limits: json!({}),
            note: None,
        };
        assert!(
            identifier(
                &row,
                &json!({"kind":"other","engine":"firefly-image","id":"j1"})
            )
            .is_err()
        );
        assert!(
            identifier(
                &row,
                &json!({"kind":"generator","engine":"other","id":"j1"})
            )
            .is_err()
        );
        assert!(
            identifier(
                &row,
                &json!({"kind":"generator","engine":"firefly-image","id":"../bad"})
            )
            .is_err()
        );
        assert_eq!(
            identifier(
                &row,
                &json!({"kind":"generator","engine":"firefly-image","id":"j1"})
            )
            .unwrap(),
            "j1"
        );

        assert!(adobe_path(&json!({"detail":{}}), "j1").is_err());
        assert!(adobe_path(&json!({"detail":{"status":"v9/bad/j1"}}), "j1").is_err());
        assert!(adobe_path(&json!({"detail":{"status":"v4/status/j2"}}), "j1").is_err());
        assert_eq!(
            adobe_path(&json!({"detail":{"status":"v4/status/j1"}}), "j1").unwrap(),
            "v4/status/j1"
        );

        for bad in [
            "http://api.bfl.ai",
            "https://api.bfl.ai:8080",
            "https://api.bfl.ai/extra",
            "https://evil.example",
            "https://api.aaaaaaaaaaaaaaaaaaaaaaaaaaaaa.bfl.ai",
            "https://api.bad_char.bfl.ai",
        ] {
            assert!(bfl_base(bad).is_err(), "{bad}");
        }
        assert_eq!(
            bfl_base("https://api.bfl.ai").unwrap(),
            "https://api.bfl.ai/v1"
        );
        assert_eq!(
            bfl_base("https://api.us1.bfl.ai").unwrap(),
            "https://api.us1.bfl.ai/v1"
        );
    }
}
