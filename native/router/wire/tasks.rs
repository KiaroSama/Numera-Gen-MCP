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

fn row_for_job<'a>(row: &Model, base: &str, id: &str, obj: &'a Value) -> Result<&'a Value> {
    let engine = row.engine.as_str();
    // The documented direct Vidu status response carries the original task ID.
    // Without it, a successful response cannot be bound to the polled handle.
    // Leave nonofficial gateway contracts and other engines unchanged.
    if row.provider == "vidu"
        && engine == "vidu-video"
        && matches!(
            base,
            "https://api.vidu.com/ent/v2" | "https://api.vidu.com/ent/v2/"
        )
        && obj["id"].as_str() != Some(id)
    {
        return Err(unexpected());
    }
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
    let obj = row_for_job(row, session.base()?, id, &data)?;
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
    fn direct_vidu_video_poll_requires_the_original_task_identity() {
        let row = crate::router::catalog::get()
            .unwrap()
            .model("vidu", "viduq2")
            .unwrap();
        let expected = "job1";
        let handle = json!({"kind":"generator","engine":"vidu-video","id":expected});
        let complete = json!({
            "id":expected,
            "state":"success",
            "creations":[
                {"id":"creation1","url":"https://media.example/video.mp4"}
            ]
        });
        for base in ["https://api.vidu.com/ent/v2", "https://api.vidu.com/ent/v2/"] {
            let item = row_for_job(row, base, expected, &complete).unwrap();
            assert!(status(item).unwrap().is_none());
            let Outcome::Complete(items) = finished(row, item, &handle).unwrap() else {
                panic!("Expected the original video result");
            };
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].kind, Kind::Video);
            assert_eq!(items[0].url, "https://media.example/video.mp4");

            for state in ["success", "processing", "failed"] {
                let mut missing = complete.clone();
                missing["state"] = json!(state);
                missing.as_object_mut().unwrap().remove("id");
                assert!(row_for_job(row, base, expected, &missing).is_err());
                for invalid_id in [json!("job2"), json!(42), Value::Null, json!("")] {
                    missing["id"] = invalid_id;
                    assert!(row_for_job(row, base, expected, &missing).is_err());
                }
            }
            let pending = json!({"id":expected,"state":"processing"});
            let item = row_for_job(row, base, expected, &pending).unwrap();
            assert!(matches!(status(item).unwrap(), Some(Outcome::Pending(_))));
        }
        // Gateway contracts historically permit omitted IDs; retain that behavior.
        let relay = "https://relay.example/v1";
        let mut missing = complete.clone();
        missing.as_object_mut().unwrap().remove("id");
        assert!(row_for_job(row, relay, expected, &missing).is_ok());
        missing["id"] = json!("job2");
        assert!(row_for_job(row, relay, expected, &missing).is_err());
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
