use super::TempDir;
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
async fn v23_studio_compatible_provider_metadata_and_api_contracts() {
    let dir = TempDir::new("v23-studio-api");
    let rt = RuntimePaths::new(&dir.path).unwrap();
    let file = managed::initialize(&dir.path).unwrap();
    let env = HashMap::new();
    let cfg = config::load_config(&[], &env, &dir.path).unwrap();
    let reload = ConfigReload::new(cfg.clone(), file, vec![], env.clone());
    let stop = CancellationToken::new();
    let app = Arc::new(
        Application::new(
            cfg,
            Some(reload),
            Arc::new(Logger::new(&dir.path.join("logs"), "INFO")),
            rt,
            env,
            stop.clone(),
        )
        .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin = format!("http://127.0.0.1:{port}");
    let studio = Studio::new(app, port).unwrap();
    let entry = studio.entry();
    let server = tokio::spawn(studio.serve(listener));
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

    // Compatible custom provider metadata validates icon_url and compatible_type cleanly.
    let ok = http
        .post(format!("{prefix}api/connections"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({
            "action": "save",
            "name": "gw-compat",
            "provider": "custom",
            "base_url": "https://example.org/v1",
            "models": ["demo-image"],
            "compatible_type": "openai-compatible",
            "display_name": "Demo Gateway",
            "prefix": "demo",
            "icon_url": "https://example.org/icon.png"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);

    // Non-HTTPS icon URL is rejected cleanly.
    let bad_icon = http
        .post(format!("{prefix}api/connections"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({
            "action": "save",
            "name": "gw-bad",
            "provider": "custom",
            "base_url": "https://example.org/v1",
            "models": ["demo-image"],
            "compatible_type": "openai-compatible",
            "icon_url": "http://example.org/insecure.png"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_icon.status(), StatusCode::BAD_REQUEST);

    // Model catalog query supports mode, availability, and sorting.
    let models: Value = http
        .get(format!(
            "{prefix}api/models?mode=text-to-audio&limit=50&sort=provider_asc"
        ))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!models["models"].as_array().unwrap().is_empty());

    // Flow provider detail exposes non-optional gflow engine metadata.
    let flow: Value = http
        .get(format!("{prefix}api/providers/flow"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(flow["provider"]["category"], "CLI / Browser");
    assert!(flow["gflow"]["installed"].is_boolean());

    // Clean up compatible connection.
    let del = http
        .post(format!("{prefix}api/connections"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header("X-Numera-CSRF", &csrf)
        .json(&json!({"action": "remove", "name": "gw-compat"}))
        .send()
        .await
        .unwrap();
    assert_eq!(del.status(), StatusCode::OK);

    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
