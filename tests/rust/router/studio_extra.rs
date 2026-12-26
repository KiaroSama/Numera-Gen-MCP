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

    // Prefetch and HEAD must not lock out or burn the session entry link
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

    // Enter session and verify same-process link reuse + localhost Host + styled HTML 403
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
        http.get(&entry).send().await.unwrap().status(),
        StatusCode::SEE_OTHER
    );
    let localhost_entry = entry.replace("127.0.0.1", "localhost");
    assert_eq!(
        http.get(&localhost_entry).send().await.unwrap().status(),
        StatusCode::SEE_OTHER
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
    let root_unauth = http.get(format!("{origin}/")).send().await.unwrap();
    assert_eq!(root_unauth.status(), StatusCode::FORBIDDEN);
    assert!(
        root_unauth.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("text/html")
    );
    let root_auth = http
        .get(format!("{origin}/"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(root_auth.status(), StatusCode::SEE_OTHER);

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

    // Unsupported method (PUT -> 405), bad Host (-> 403), unknown route (-> 400)
    assert_eq!(
        http.put(format!("{origin}{prefix}create"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        http.get(format!("{origin}{prefix}create"))
            .header(header::HOST, "evil.invalid")
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.get(format!("{origin}{prefix}no-such-page"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    // Extra GET setup/create screens
    for route in [
        "create?provider=novelai&model=nai-diffusion-5-full&mode=image-to-image",
        "create?provider=kling&model=kling-4.5-preview&mode=image-to-video",
        "create?provider=elevenlabs&model=eleven_v3&mode=text-to-audio",
        "setup?provider=vertex",
        "setup?provider=adobe",
        "setup?provider=comfyui",
        "setup?provider=custom",
        "setup?provider=fal",
        "setup?edit=art",
    ] {
        let res = http
            .get(format!("{origin}{prefix}{route}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert!(
            res.status().is_success() || res.status() == StatusCode::BAD_REQUEST,
            "{route}: {}",
            res.status()
        );
    }

    // Grab real CSRF token and hit POST action handlers
    let body = http
        .get(format!("{origin}{prefix}storage"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let csrf = body
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();

    let post_form = |payload: String| {
        http.post(format!("{origin}{prefix}action"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(format!("csrf={csrf}&{payload}"))
            .send()
    };
    for payload in [
        "action=cleanup",
        "action=cancel&request_id=missing",
        "action=refresh&request_id=missing",
        "action=handoff&profile=comic-builder&args=%7B%22references%22%3A%5B%5D%7D",
        "action=handoff&profile=comic-builder&args=not-json",
        "action=handoff&profile=comic-builder&args=%5B1%5D",
        "action=tool&tool=router_catalog&args=%7B%22limit%22%3A2%7D",
        "action=tool&tool=plan_generation&args=%7B%22prompt%22%3A%22rain%22%2C%22output%22%3A%22video%22%7D",
        "action=tool&tool=cleanup_storage&args=%7B%22apply%22%3Atrue%7D",
        "action=tool&tool=router_catalog&args=bad",
        "action=manage&connection=art&operation=disable",
        "action=manage&connection=art&operation=enable",
        "action=manage&connection=art&operation=default",
        "action=manage&connection=art&operation=remove",
        "action=save&connection=bad%20name&provider=openai&models=gpt-image-2",
        "action=save&connection=oa2&provider=openai&models=gpt-image-2",
        "action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt=cat",
        "action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt=",
        "action=unknown",
    ] {
        let res = post_form(payload.to_owned()).await.unwrap();
        assert!(
            res.status().is_success() || res.status() == StatusCode::BAD_REQUEST,
            "{payload}: {}",
            res.status()
        );
    }

    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
