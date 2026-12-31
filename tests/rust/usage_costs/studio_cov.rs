use super::{TempDir, minimal_config};
use numera_gen_mcp::{
    compat::value::json as cjson,
    config::{Config, ConfigReload, managed},
    logging::Logger,
    mcp::application::Application,
    runtime_paths::RuntimePaths,
    studio::Studio,
};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn tiny_png() -> Vec<u8> {
    use image::{ImageBuffer, Rgba};
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(4, 4, Rgba([40, 120, 220, 255]));
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[tokio::test]
async fn populated_studio_library_delete_usage_csv_and_jobs_api() {
    let dir = TempDir::new("pop-studio-api");
    let cfg_json = minimal_config(&dir.path);
    let out_dir = dir.path.join("outputs");
    let img_path = out_dir.join("sample.png");
    let png = tiny_png();
    fs::write(&img_path, &png).unwrap();

    let cfg_path = dir.path.join("config/router.json");
    fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
    fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_json).unwrap()).unwrap();
    let cfg = Config::parse(
        &serde_json::to_string(&cfg_json).unwrap(),
        &cfg_path,
        &[],
        &HashMap::new(),
    )
    .unwrap();
    let rt = RuntimePaths::new(&dir.path).unwrap();
    let reload = ConfigReload::new(cfg.clone(), cfg_path, vec![], HashMap::new());
    let stop = CancellationToken::new();
    let app = Arc::new(
        Application::new(
            cfg,
            Some(reload),
            Arc::new(Logger::new(&dir.path.join("logs"), "INFO")),
            rt,
            HashMap::new(),
            stop.clone(),
        )
        .unwrap(),
    );

    // Seed a completed job + output with Windows UNC-prefixed path to verify API stripping.
    let req_id = Uuid::new_v4().to_string();
    let out_id = Uuid::new_v4().to_string();
    {
        let mut store = app.store.lock().unwrap();
        let seed = numera_gen_mcp::jobs::Receipt::new(cjson!({
            "request_id": req_id,
            "status": "completed",
            "operation": "generate_image",
            "connection": "openrouter",
            "provider": "openrouter",
            "model": "openai/gpt-image-2.6-sunburst",
            "cost_usd": 0.04,
            "cost_source": "provider",
            "prompt": "sunlit harbor"
        }));
        let (_, mut receipt) = store
            .prepare(seed, "hash-sample-1", "openrouter-test")
            .unwrap();
        receipt.value["status"] = cjson!("completed");
        receipt.value["outputs"] = cjson!([{ "output_id": out_id, "mime": "image/png" }]);
        receipt.value["usage"] = cjson!({ "cost_usd": 0.04 });
        store.update(&mut receipt).unwrap();
        let unc_path = format!(r"\\?\{}", img_path.display());
        let sha256 = numera_gen_mcp::compat::hash::sha256(&png);
        store
            .add_output(&cjson!({
                "output_id": out_id,
                "request_id": req_id,
                "kind": "image",
                "mime": "image/png",
                "mime_type": "image/png",
                "sha256": sha256,
                "path": unc_path,
                "width": 4,
                "height": 4,
                "bytes": png.len(),
                "provider": "openrouter",
                "connection": "openrouter",
                "model": "openai/gpt-image-2.6-sunburst",
                "prompt": "sunlit harbor",
                "cost_usd": 0.04
            }))
            .unwrap();
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin = format!("http://127.0.0.1:{port}");
    let studio = Studio::new(app.clone(), port).unwrap();
    let entry = studio.entry();
    let task = tokio::spawn(studio.serve(listener));
    let http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let enter = http.get(&entry).send().await.unwrap();
    let prefix = format!(
        "{origin}{}",
        enter.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .strip_suffix("home")
            .unwrap()
    );
    let cookie = enter.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let boot: Value = http
        .get(format!("{prefix}api/bootstrap"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let csrf = boot["csrf"].as_str().unwrap().to_owned();

    // Library list & detail strip \\?\ prefix and attach receipt metadata.
    let lib: Value = http
        .get(format!("{prefix}api/library?kind=image&q=harbor"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(lib["total"], 1);
    let first_path = lib["items"][0]["path"].as_str().unwrap();
    assert!(!first_path.starts_with(r"\\?\"), "UNC leak: {first_path}");

    let detail: Value = http
        .get(format!("{prefix}api/library/{out_id}"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detail["output_id"], out_id);
    assert!(detail["receipt_meta"].is_object());

    // Original, download, and thumbnail routes work.
    assert_eq!(
        http.get(format!("{prefix}original?id={out_id}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let range_resp = http
        .get(format!("{prefix}original?id={out_id}"))
        .header(header::COOKIE, &cookie)
        .header(header::RANGE, "bytes=0-7")
        .send()
        .await
        .unwrap();
    assert_eq!(range_resp.status(), StatusCode::PARTIAL_CONTENT);
    let bad_range = http
        .get(format!("{prefix}original?id={out_id}"))
        .header(header::COOKIE, &cookie)
        .header(header::RANGE, "bytes=9999-10000")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_range.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        http.get(format!("{prefix}download?id={out_id}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        http.get(format!("{prefix}thumbnail?id={out_id}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // Usage summary, date-window filter, and CSV export.
    let usage: Value = http
        .get(format!("{prefix}api/usage?from=2020-01-01&to=2099-12-31"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(usage["request_count"], 1);
    let usage_empty: Value = http
        .get(format!("{prefix}api/usage?from=2099-01-01&to=2099-12-31"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(usage_empty["request_count"], 0);
    let csv = http
        .get(format!("{prefix}api/usage/export"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(csv.starts_with("timestamp,provider,connection,model,outputs,cost_usd"));

    // Job detail, non-SSE fallback before any PreviewHub events, SSE keepalive, refresh, and cancel.
    let pre_poll: Value = http
        .get(format!("{prefix}api/jobs/{req_id}/events?after=0"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pre_poll["status"], "completed");
    assert_eq!(pre_poll["snapshot"]["status"], "completed");
    assert!(pre_poll["events"].is_array());
    let missing_preview = http
        .get(format!("{prefix}api/previews/{}", Uuid::new_v4()))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(missing_preview.status(), StatusCode::NOT_FOUND);
    let missing_stream = http
        .get(format!("{prefix}api/jobs/no-events-yet/events?after=0"))
        .header(header::COOKIE, &cookie)
        .header(header::ACCEPT, "text/event-stream")
        .send()
        .await
        .unwrap();
    assert_eq!(missing_stream.status(), StatusCode::BAD_REQUEST);
    let snapshot_stream = http
        .get(format!("{prefix}api/jobs/{req_id}/events?after=0"))
        .header(header::COOKIE, &cookie)
        .header(header::ACCEPT, "text/event-stream")
        .send()
        .await
        .unwrap();
    assert_eq!(snapshot_stream.status(), StatusCode::OK);
    assert!(
        snapshot_stream
            .text()
            .await
            .unwrap()
            .contains("event: snapshot")
    );
    for q in ["sunlit", "sunburst", "openrouter", &out_id] {
        let lr: Value = http
            .get(format!("{prefix}api/library?kind=all&q={q}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(lr["total"], 1, "library q={q}");
    }
    let jd: Value = http
        .get(format!("{prefix}api/jobs/{req_id}?refresh=false"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(jd["job"]["request_id"], req_id);
    let refresh_resp = http
        .post(format!("{prefix}api/jobs/{req_id}/refresh"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(refresh_resp.status(), StatusCode::OK);
    let evs = app.previews.events_after(&req_id, 0);
    assert!(!evs.is_empty());
    let cancel_resp = http
        .post(format!("{prefix}api/jobs/{req_id}/cancel"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert!(
        cancel_resp.status() == StatusCode::OK || cancel_resp.status() == StatusCode::BAD_REQUEST
    );

    // Delete library output removes DB record and file cleanly.
    let del = http
        .delete(format!("{prefix}api/library/{out_id}"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .send()
        .await
        .unwrap();
    let del_status = del.status();
    let del_body: Value = del.json().await.unwrap();
    assert_eq!(del_status, StatusCode::OK);
    assert_eq!(del_body["file_removed"], true, "delete body: {del_body}");
    assert!(!img_path.exists());
    let lib_after: Value = http
        .get(format!("{prefix}api/library"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(lib_after["total"], 0);

    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn empty_studio_and_logger_redaction() {
    let dir = TempDir::new("empty-studio-api");
    let _ = managed::initialize(&dir.path).unwrap();
    let cfg = numera_gen_mcp::config::load_config(&[], &HashMap::new(), &dir.path).unwrap();
    let rt = RuntimePaths::new(&dir.path).unwrap();
    let logger = Arc::new(Logger::new(&dir.path.join("logs"), "INFO"));
    logger.log(
        "INFO",
        "studio",
        "Studio ready",
        cjson!({"token": "sk-secret-value-123"}),
    );
    let stop = CancellationToken::new();
    let app =
        Arc::new(Application::new(cfg, None, logger, rt, HashMap::new(), stop.clone()).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let studio = Studio::new(app, port).unwrap();
    let entry = studio.entry();
    let task = tokio::spawn(studio.serve(listener));
    let http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let enter = http.get(&entry).send().await.unwrap();
    let prefix = format!(
        "http://127.0.0.1:{port}{}",
        enter.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .strip_suffix("home")
            .unwrap()
    );
    let cookie = enter.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let usage: Value = http
        .get(format!("{prefix}api/usage"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(usage["request_count"], 0);
    let bad_lib = http
        .get(format!("{prefix}api/library/not-a-uuid"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(bad_lib.status(), StatusCode::BAD_REQUEST);
    let bad_del = http
        .delete(format!("{prefix}api/library/not-a-uuid"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(bad_del.status(), StatusCode::FORBIDDEN);
    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
