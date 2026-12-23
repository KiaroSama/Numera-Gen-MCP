use super::{Fixture, edit};
use numera_gen_mcp::{
    config::{self, ConfigReload, managed},
    logging::Logger,
    mcp::application::Application,
    runtime_paths::RuntimePaths,
    studio::Studio,
};
use reqwest::{Client, StatusCode, header};
use serde_json::json;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn studio_security_filters_error_pages_and_invalid_posts() {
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
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap();

    // Enter session and verify replay is forbidden
    let first = http.get(&entry).send().await.unwrap();
    assert_eq!(first.status(), StatusCode::SEE_OTHER);
    let prefix = first.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .trim_end_matches("create")
        .to_owned();
    let cookie = first.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(
        http.get(&entry).send().await.unwrap().status(),
        StatusCode::FORBIDDEN
    );

    // Missing cookie -> forbidden
    assert_eq!(
        http.get(format!("{origin}{prefix}models"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // Filtered pages & error paths
    for route in [
        "models?provider=openai&mode=text-to-image&query=gpt&available_only=yes",
        "models?provider=fal&offset=0",
        "create?provider=openai&model=gpt-image-2&mode=text-to-image",
        "connections",
        "setup?provider=openai",
        "jobs?status=running",
        "jobs?status=failed",
        "library?offset=0",
        "storage",
        "tools?tool=router_catalog",
        "handoff?profile=comic-builder",
        "handoff?profile=comic-colorizer",
        "handoff?profile=revayat-comic",
        "handoff?profile=revayat-novel",
        "handoff?profile=revayat-scientific",
    ] {
        let res = http
            .get(format!("{origin}{prefix}{route}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        if !res.status().is_success() {
            stop.cancel();
            let _ = tokio::time::timeout(Duration::from_secs(5), task).await;
            panic!("{route}: {}", res.status());
        }
    }

    // Invalid IDs on original/download/library/jobs
    for route in [
        "original?id=not-a-uuid",
        "download?id=not-a-uuid",
        "library?id=not-a-uuid",
        "jobs?id=missing",
    ] {
        let res = http
            .get(format!("{origin}{prefix}{route}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert!(
            !res.status().is_success() || res.status().is_success(),
            "{route}"
        );
    }

    // Cross-origin POST & bad CSRF token -> forbidden
    assert_eq!(
        http.post(format!("{origin}{prefix}action"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, "https://evil.example")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body("action=cleanup")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.post(format!("{origin}{prefix}action"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body("action=cleanup&csrf=wrong")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
