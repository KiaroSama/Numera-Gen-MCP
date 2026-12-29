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
async fn studio_populated_connections_models_ops_and_flow_actions() {
    let f = Fixture::new();
    let rt = RuntimePaths::new(&f.0).unwrap();
    let file = managed::initialize(&f.0).unwrap();
    edit(
        &f.0,
        json!({"action":"save","connection":"art","provider":"openai","models":["gpt-image-2"],"default":true}),
    )
    .unwrap();
    edit(
        &f.0,
        json!({"action":"save","connection":"fal-main","provider":"fal","models":["fal-ai/flux/dev"]}),
    )
    .unwrap();
    edit(
        &f.0,
        json!({"action":"save","connection":"aud","provider":"elevenlabs","models":["eleven_v3"]}),
    )
    .unwrap();
    edit(&f.0, json!({"action":"disable","connection":"aud"})).unwrap();

    let env = HashMap::new();
    let cfg = config::load_config(&[], &env, &f.0).unwrap();
    let reload = ConfigReload::new(cfg.clone(), file, vec![], env.clone());
    let stop = CancellationToken::new();
    let app = Application::new(
        cfg,
        Some(reload),
        Arc::new(Logger::new(&f.0.join("logs"), "INFO")),
        rt,
        env,
        stop.clone(),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let studio = Studio::new(Arc::new(app), addr.port()).unwrap();
    let entry = studio.entry();
    let task = tokio::spawn(studio.serve(listener));
    let http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let enter = http.get(&entry).send().await.unwrap();
    let prefix = enter.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .rsplit_once('/')
        .map(|(b, _)| format!("{b}/"))
        .unwrap();
    let cookie = enter.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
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
    assert_eq!(boot["connections"].as_array().unwrap().len(), 3);

    // Populated GET API endpoints.
    for path in [
        "api/providers",
        "api/providers/openai",
        "api/providers/fal",
        "api/providers/flow",
        "api/models?provider=fal&limit=50",
        "api/models?mode=image-to-image&query=gpt&available_only=true",
        "api/connections",
        "api/jobs?status=all",
        "api/library?offset=0&limit=20",
        "api/usage",
        "api/storage",
        "api/tools",
        "api/handoff?profile=comic-builder",
        "api/relay",
        "api/help",
    ] {
        let resp = http
            .get(format!("{origin}{prefix}{path}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
    }

    // models/test route check validates route cleanly without paid submit.
    let test_res = http
        .post(format!("{origin}{prefix}api/models/test"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({"connection": "art", "model": "gpt-image-2"}))
        .send()
        .await
        .unwrap();
    assert_eq!(test_res.status(), StatusCode::OK);

    // Storage cleanup, relay save fallback, budget save, and invalid Flow action.
    for (path, body, expected) in [
        ("api/storage/cleanup", json!({}), StatusCode::OK),
        (
            "api/relay",
            json!({"enabled": false, "url": ""}),
            StatusCode::OK,
        ),
        (
            "api/usage/budget",
            json!({"daily_limit_usd": 5.0, "monthly_limit_usd": 20.0, "enforce": false}),
            StatusCode::OK,
        ),
        (
            "api/providers/flow/action",
            json!({"action": "bogus"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/connections",
            json!({"action": "save", "name": ""}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "api/models/test",
            json!({"connection": "", "model": ""}),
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

    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
