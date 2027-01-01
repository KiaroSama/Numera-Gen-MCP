use super::{Fixture, edit};
use numera_gen_mcp::{
    config::{self, ConfigReload, managed},
    logging::Logger,
    mcp::application::Application,
    runtime_paths::RuntimePaths,
    studio::Studio,
};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn studio_security_create_batch_events_and_preview_coverage() {
    let f = Fixture::new();
    let rt = RuntimePaths::new(&f.0).unwrap();
    let file = managed::initialize(&f.0).unwrap();
    edit(
        &f.0,
        json!({"action":"save","connection":"art","provider":"openai","models":["gpt-image-2"],"default":true}),
    )
    .unwrap();
    let env = HashMap::new();
    let cfg = config::load_config(&[], &env, &f.0).unwrap();
    let reload = ConfigReload::new(cfg.clone(), file, vec![], env.clone());
    let stop = CancellationToken::new();
    let app = Arc::new(
        Application::new(
            cfg,
            Some(reload),
            Arc::new(Logger::new(&f.0.join("logs"), "INFO")),
            rt,
            env,
            stop.clone(),
        )
        .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let studio = Studio::new(app.clone(), addr.port()).unwrap();
    let entry = studio.entry();
    let task = tokio::spawn(studio.serve(listener));
    let http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();

    // Prefetch & HEAD return 204 without burning the entry link.
    assert_eq!(
        http.get(&entry)
            .header("Sec-Purpose", "prefetch")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        http.head(&entry).send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    let bad_open = http
        .get(format!("{origin}/open/invalid-token"))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_open.status(), StatusCode::FORBIDDEN);
    assert!(
        bad_open.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("text/html")
    );
    assert_eq!(
        http.get(format!("{origin}/"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    let first = http.get(&entry).send().await.unwrap();
    assert_eq!(first.status(), StatusCode::SEE_OTHER);
    let prefix = first.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .rsplit_once('/')
        .map(|(base, _)| format!("{base}/"))
        .unwrap();
    let cookie = first.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(
        http.get(format!("{origin}/"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::SEE_OTHER
    );
    let boot: Value = http
        .get(format!("{origin}{prefix}api/bootstrap"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let csrf = boot["csrf"].as_str().unwrap().to_owned();

    // Conflicting security headers are refused, even when the first value
    // would otherwise be valid. The alternate loopback alias is not same-origin.
    for (name, first, second) in [
        ("origin", origin.as_str(), "https://example.invalid"),
        ("x-numera-csrf", csrf.as_str(), "invalid"),
        ("sec-fetch-site", "same-origin", "cross-site"),
    ] {
        let mut headers = header::HeaderMap::new();
        headers.insert(header::ORIGIN, origin.parse().unwrap());
        headers.insert("x-numera-csrf", csrf.parse().unwrap());
        headers.insert(name, first.parse().unwrap());
        headers.append(name, second.parse().unwrap());
        let response = http
            .post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .headers(headers)
            .json(&json!({"theme": "light"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{name}");
    }
    assert_eq!(
        http.post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, origin.replace("127.0.0.1", "localhost"))
            .header("x-numera-csrf", &csrf)
            .json(&json!({"theme": "light"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // Missing cookie, wrong origin, wrong CSRF, unsupported method, bad host, unknown API route.
    assert_eq!(
        http.get(format!("{origin}{prefix}api/providers"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, "https://evil.example")
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({"theme": "light"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", "wrong")
            .json(&json!({"theme": "light"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.put(format!("{origin}{prefix}api/providers"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        http.get(format!("{origin}{prefix}api/providers"))
            .header(header::HOST, "evil.invalid")
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.get(format!("{origin}{prefix}api/no-such-route"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/no-such-route"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Preview coverage manifest endpoint matches catalog size.
    let cov: Value = http
        .get(format!("{origin}{prefix}api/preview-coverage"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let cat_count = numera_gen_mcp::router::catalog::get()
        .unwrap()
        .all()
        .count();
    assert_eq!(cov["routes"].as_array().unwrap().len(), cat_count);

    let configured: Value = http
        .get(format!(
            "{origin}{prefix}api/models?connection=art&mode=text-to-image"
        ))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let rows = configured["models"].as_array().unwrap();
    assert!(rows.iter().all(|m| m["provider"] == "openai"));
    assert!(rows.iter().any(|m| m["id"] == "gpt-image-2"
        && m["controls"].is_array()
        && m["prompt_rule"] == "required"));
    for fields in [
        json!({"provider":"google"}),
        json!({"model":"missing"}),
        json!({"parameters":{"invalid_control":true}}),
        json!({"mode":"text-to-video"}),
    ] {
        let mut item = json!({"connection":"art","model":"gpt-image-2","prompt":"Test"});
        item.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let response = http
            .post(format!("{origin}{prefix}api/create/plan"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&item)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    // Missing credentials must fail before claiming an unpersisted accepted job.
    let plan: Value = http
        .post(format!("{origin}{prefix}api/create/plan"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({
            "connection": "art",
            "provider": "openai",
            "model": "gpt-image-2",
            "mode": "text-to-image",
            "prompt": "A quiet lighthouse at dawn"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ticket_id = plan["ticket_id"].as_str().unwrap();
    assert_eq!(plan["modality"], "image");
    assert_eq!(plan["operation"], "generate_media");

    assert_eq!(plan["provider"], "openai");
    let duplicate=http.post(format!("{origin}{prefix}api/create/plan"))
            .header(header::COOKIE,&cookie).header(header::ORIGIN,&origin)
            .header("X-Numera-CSRF",&csrf)
            .json(&json!({"connection":"art","model":"gpt-image-2","prompt":"Duplicate","request_id":plan["request_id"]}))
            .send().await.unwrap();
    assert_eq!(duplicate.status(), StatusCode::BAD_REQUEST);
    for bad in [ticket_id, "invalid", "00000000-0000-0000-0000-000000000000"] {
        let response = http
            .post(format!("{origin}{prefix}api/create/batch/submit"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({"ticket_ids":[ticket_id,bad]}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    // Failed batch submissions must leave the first ticket usable.
    let submit_res = http
        .post(format!("{origin}{prefix}api/create/submit"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({ "ticket_id": ticket_id }))
        .send()
        .await
        .unwrap();
    assert_eq!(submit_res.status(), StatusCode::BAD_REQUEST);
    let submitted: Value = submit_res.json().await.unwrap();
    assert!(submitted["submitted"].is_null());
    let req_id = plan["request_id"].as_str().unwrap().to_owned();
    assert!(app.store.lock().unwrap().get(&req_id).is_err());

    // Reusing consumed ticket is rejected.
    let replay = http
        .post(format!("{origin}{prefix}api/create/submit"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({ "ticket_id": ticket_id }))
        .send()
        .await
        .unwrap();
    assert_eq!(replay.status(), StatusCode::BAD_REQUEST);

    // Batch plan (2 items) + role normalization check for image-to-image reference.
    let batch: Value = http
        .post(format!("{origin}{prefix}api/create/batch/plan"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({
            "items": [
                {
                    "connection": "art",
                    "provider": "openai",
                    "model": "gpt-image-2",
                    "mode": "text-to-image",
                    "prompt": "One"
                },
                {
                    "connection": "art",
                    "provider": "openai",
                    "model": "gpt-image-2",
                    "mode": "image-to-image",
                    "prompt": "Two",
                    "references": [{"kind": "image", "role": "reference", "data_url": "data:image/png;base64,AA=="}]
                }
            ]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(batch["count"], 2);
    assert_eq!(batch["items"][1]["operation"], "generate_media");

    let discarded: Value = http
        .post(format!("{origin}{prefix}api/create/discard"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(
            &json!({"ticket_ids":[batch["items"][0]["ticket_id"],batch["items"][1]["ticket_id"]]}),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(discarded["discarded"], 2);
    // Batch submit rejects empty list.
    assert_eq!(
        http.post(format!("{origin}{prefix}api/create/batch/submit"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({ "ticket_ids": [] }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    // Re-plan after discard so invalid ticket lists are rejected atomically against live tickets.
    let batch2: Value = http
        .post(format!("{origin}{prefix}api/create/batch/plan"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({
            "items": [
                {
                    "connection": "art",
                    "provider": "openai",
                    "model": "gpt-image-2",
                    "mode": "text-to-image",
                    "prompt": "One"
                },
                {
                    "connection": "art",
                    "provider": "openai",
                    "model": "gpt-image-2",
                    "mode": "image-to-image",
                    "prompt": "Two",
                    "references": [{"kind": "image", "role": "reference", "data_url": "data:image/png;base64,AA=="}]
                }
            ]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let first_ticket = batch2["items"][0]["ticket_id"].clone();
    let second_ticket = batch2["items"][1]["ticket_id"].clone();
    let invalid_batch = http
        .post(format!("{origin}{prefix}api/create/batch/submit"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({"ticket_ids":[first_ticket, uuid::Uuid::new_v4().to_string()]}))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid_batch.status(), StatusCode::BAD_REQUEST);
    let valid_batch: Value = http
        .post(format!("{origin}{prefix}api/create/batch/submit"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({"ticket_ids":[first_ticket, second_ticket]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(valid_batch["count"], 0);
    assert_eq!(valid_batch["partial_admission"], false);
    assert_eq!(valid_batch["errors"].as_array().unwrap().len(), 2);
    assert!(
        valid_batch["errors"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["request_id"].is_string())
    );

    // Preview assets: opaque UUID, served with private no-store, cleared on terminal.
    // Supply an explicit stored fixture for the read-only preview transport tests.
    app.store.lock().unwrap().prepare(numera_gen_mcp::jobs::Receipt::new(
        numera_gen_mcp::compat::value::json!({"request_id": req_id, "connection":"art",
            "operation":"generate", "status":"running", "outputs":[],
            "generation_outcome":"running", "created_at":"2026-12-30T00:00:00Z", "updated_at":"2026-12-30T00:00:00Z"})),
        "fixture", "fixture").unwrap();
    // GET remains a local read even if a caller requests provider refresh.
    let detail = http
        .get(format!("{origin}{prefix}api/jobs/{req_id}"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(detail.status(), StatusCode::OK);
    let forbidden_refresh = http
        .get(format!("{origin}{prefix}api/jobs/{req_id}?refresh=true"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden_refresh.status(), StatusCode::BAD_REQUEST);
    let refusal: Value = forbidden_refresh.json().await.unwrap();
    assert_eq!(
        refusal["error"]["message"],
        "Use the protected POST job refresh endpoint."
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/jobs/{req_id}/refresh"))
            .header(header::COOKIE, &cookie)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let (asset_id, mime) = app.previews.store_asset(&req_id, PNG.to_vec()).unwrap();
    app.previews.publish(
        &req_id,
        "image",
        "running",
        None,
        Some((asset_id.clone(), mime)),
        "Frame 1 ready.",
        true,
        None,
    );
    let asset_resp = http
        .get(format!("{origin}{prefix}api/previews/{asset_id}"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(asset_resp.status(), StatusCode::OK);
    assert_eq!(asset_resp.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        http.get(format!("{origin}{prefix}api/previews/not-a-uuid"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Polling JSON and SSE both deliver preview events.
    let poll: Value = http
        .get(format!("{origin}{prefix}api/jobs/{req_id}/events?after=0"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        poll["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["is_real_preview"] == true)
    );
    let sse = http
        .get(format!("{origin}{prefix}api/jobs/{req_id}/events?after=0"))
        .header(header::COOKIE, &cookie)
        .header(header::ACCEPT, "text/event-stream")
        .send()
        .await
        .unwrap();
    assert_eq!(sse.status(), StatusCode::OK);
    let sse_text = sse.text().await.unwrap();
    assert!(sse_text.contains("event: preview"));
    assert!(sse_text.contains("event: snapshot"));
    assert_eq!(poll["status"], "running");
    assert_eq!(poll["snapshot"]["request_id"], req_id);
    let reset: Value = http
        .get(format!(
            "{origin}{prefix}api/jobs/{req_id}/events?after=9000000"
        ))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(reset["cursor_reset"], true);
    assert!(!reset["events"].as_array().unwrap().is_empty());

    app.previews.publish(
        &req_id,
        "image",
        "completed",
        None,
        None,
        "Done",
        false,
        None,
    );
    assert_eq!(
        http.get(format!("{origin}{prefix}api/previews/{asset_id}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Exercise extra validation and API branches across create, handoff, models, and jobs.
    for (path, body, expected) in [
        ("api/create/plan", json!({}), StatusCode::BAD_REQUEST),
        (
            "api/create/plan",
            json!({"connection": "art"}),
            StatusCode::BAD_REQUEST,
        ),
        ("api/create/submit", json!({}), StatusCode::BAD_REQUEST),
        (
            "api/create/submit",
            json!({"ticket_id": "not-a-uuid"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/create/batch/plan",
            json!({"items": []}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/providers/flow/action",
            json!({"action": "unknown"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/models/test",
            json!({"connection": "art"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/connections",
            json!({"action": "save", "name": "bad name"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/jobs/missing-id/cancel",
            json!({}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/jobs/missing-id/refresh",
            json!({}),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let resp = http
            .post(format!("{origin}{prefix}{path}"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), expected, "{path} {body}");
    }
    for prof in [
        "comic-builder",
        "comic-colorizer",
        "revayat-comic",
        "revayat-novel",
        "revayat-scientific",
    ] {
        let resp = http
            .get(format!("{origin}{prefix}api/handoff?profile={prof}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "handoff {prof}");
    }
    for get_path in [
        "api/jobs?status=running&offset=0&limit=5",
        "api/library?kind=video&q=zzznomatch&offset=0&limit=5",
        "api/providers?q=comfy",
        "api/providers?q=x",
        "api/models?provider=openai&mode=text-to-image&available_only=true&limit=10",
        "api/usage?from=2026-01-01&to=2026-12-31",
        "api/usage/export?from=2026-01-01&to=2026-12-31",
        "api/preview-coverage",
    ] {
        let resp = http
            .get(format!("{origin}{prefix}{get_path}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "get {get_path}");
    }

    // Extra studio/mod.rs branch coverage: trailing-slash redirect, 304 static assets, cross-site fetch, dark theme, valid-CSRF invalid DELETE.
    let no_slash = prefix.trim_end_matches('/');
    assert_eq!(
        http.get(format!("{origin}{no_slash}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::SEE_OTHER
    );
    for static_asset in ["font.css", "logo.png"] {
        let first = http
            .get(format!("{origin}{prefix}{static_asset}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(first.status(), StatusCode::OK, "{static_asset}");
        let etag = first.headers()[header::ETAG].to_str().unwrap().to_owned();
        let cached = http
            .get(format!("{origin}{prefix}{static_asset}"))
            .header(header::COOKIE, &cookie)
            .header(header::IF_NONE_MATCH, &etag)
            .send()
            .await
            .unwrap();
        assert_eq!(cached.status(), StatusCode::NOT_MODIFIED, "{static_asset}");
    }
    assert_eq!(
        http.post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("Sec-Fetch-Site", "cross-site")
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({"theme": "dark"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({"theme": "dark"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        http.delete(format!("{origin}{prefix}api/library/not-a-uuid"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    // Invalid JSON body, relay with URL, and empty/huge batch submit cover extra Studio branches.
    assert_eq!(
        http.post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .header(header::CONTENT_TYPE, "application/json")
            .body("{invalid json")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/theme"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .header(header::CONTENT_TYPE, "application/json")
            .body("")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/relay"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({"enabled": true, "url": "https://relay.example.org"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}api/usage/budget"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header("X-Numera-CSRF", &csrf)
            .json(&json!({"daily_limit_usd": 1.0, "monthly_limit_usd": 10.0, "enforce": true}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        http.get(format!(
            "{origin}{prefix}api/models?offset=0&limit=5&sort=name_asc&query=veo"
        ))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        http.get(format!("{origin}{prefix}unknown-spa-route"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        http.get(format!("{origin}{prefix}api/providers/no-such-provider"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
