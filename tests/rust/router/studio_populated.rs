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
async fn studio_populated_connections_models_and_settings_branches() {
    let f = Fixture::new();
    let rt = RuntimePaths::new(&f.0).unwrap();
    let file = managed::initialize(&f.0).unwrap();

    // Seed diverse connections & models to exercise settings.rs, compose.rs, and actions.rs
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
        json!({"action":"save","connection":"vid","provider":"openrouter","models":["google/veo-3.1"]}),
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
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap();

    let r = http.get(&entry).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let cookie = r
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let loc = r
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let prefix = loc
        .trim_end_matches("create")
        .trim_end_matches("setup")
        .to_owned();

    let get_page = |path: &str| {
        let http = &http;
        let url = format!("{origin}{prefix}{path}");
        let cookie = &cookie;
        async move {
            let resp = http
                .get(&url)
                .header(header::COOKIE, cookie)
                .send()
                .await
                .unwrap();
            let status = resp.status();
            let body = resp.text().await.unwrap();
            (status, body)
        }
    };

    let (st, create_html) = get_page("create").await;
    assert_eq!(st, StatusCode::OK);
    let csrf = create_html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();

    // Hit populated pages across providers, modes, and settings editors
    for path in [
        "create?connection=art&model=gpt-image-2",
        "create?connection=fal-main&model=fal-ai%2Fflux%2Fdev",
        "create?connection=vid&model=google%2Fveo-3.1",
        "create?connection=aud&model=eleven_v3",
        "create?mode=image-to-image",
        "create?mode=text-to-video",
        "create?mode=text-to-audio",
        "create?mode=text-to-3d",
        "create?connection=missing&model=none",
        "connections",
        "connections?edit=art",
        "connections?edit=fal-main",
        "connections?edit=aud",
        "connections?edit=missing",
        "setup",
        "setup?provider=openai",
        "setup?provider=custom",
        "setup?provider=vertex",
        "setup?provider=adobe",
        "setup?provider=local",
        "models",
        "models?provider=openai",
        "models?provider=fal",
        "models?query=flux",
        "models?mode=text-to-video",
        "models?mode=bad-mode",
        "gallery",
        "jobs",
        "diagnostics",
    ] {
        let (status, _) = get_page(path).await;
        assert!(
            status == StatusCode::OK || status == StatusCode::BAD_REQUEST,
            "{path} -> {status}"
        );
    }

    // Exercise POST actions for review/save/manage/compose/handoff
    let post_form = |body: String| {
        let http = &http;
        let url = format!("{origin}{prefix}action");
        let cookie = &cookie;
        let origin = &origin;
        async move {
            http.post(&url)
                .header(header::COOKIE, cookie)
                .header(header::ORIGIN, origin)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(body)
                .send()
                .await
                .unwrap()
                .status()
        }
    };

    for form in [
        format!("csrf={csrf}&action=manage&connection=aud&change=enable"),
        format!("csrf={csrf}&action=manage&connection=art&change=default"),
        format!("csrf={csrf}&action=manage&connection=missing&change=enable"),
        format!(
            "csrf={csrf}&action=save&provider=openai&connection=new-oa&models=gpt-image-2&default=on"
        ),
        format!(
            "csrf={csrf}&action=save&provider=custom&connection=bad-custom&base_url=http://127.0.0.1&adapter=generator&models=m1"
        ),
        format!(
            "csrf={csrf}&action=save&provider=openai&connection=art&edit=1&proxy_url=http://127.0.0.1:8080"
        ),
        format!(
            "csrf={csrf}&action=save&provider=fal&connection=local-test&adapter=comfyui&require_gpu=on"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt=a+red+cube"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=image-to-image&prompt=edit"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=vid&model=google%2Fveo-3.1&mode=text-to-video&prompt=waves"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt="
        ),
        format!("csrf={csrf}&action=review&approve=1&id=missing"),
        format!("csrf={csrf}&action=review&discard=1&id=missing"),
        format!("csrf={csrf}&action=handoff&profile=revayat-novel&model=gpt-image-2"),
        format!("csrf={csrf}&action=handoff&profile=bad&model=gpt-image-2"),
        format!("csrf={csrf}&action=tool&tool=cancel_job&args=%7B%22job_id%22%3A%22j1%22%7D"),
        format!("csrf={csrf}&action=tool&tool=cleanup_storage&args=%7B%22apply%22%3Atrue%7D"),
        format!("csrf={csrf}&action=tool&tool=generate_image&args=%5B%5D"),
        format!("csrf={csrf}&action=tool&tool=generate_image&args=%7B%22prompt%22%3A%22hi%22%7D"),
    ] {
        let s = post_form(form.clone()).await;
        assert!(
            matches!(
                s,
                StatusCode::OK | StatusCode::SEE_OTHER | StatusCode::BAD_REQUEST
            ),
            "{form} -> {s}"
        );
    }

    // Obtain a real review ticket ID and exercise approve=no + discard=yes
    let review_resp = http
        .post(format!("{origin}{prefix}action"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(format!(
            "csrf={csrf}&action=tool&tool=generate_image&args=%7B%22prompt%22%3A%22hi%22%7D"
        ))
        .send()
        .await
        .unwrap();
    let review_html = review_resp.text().await.unwrap();
    if let Some((_, tail)) = review_html.split_once("name=\"id\" value=\"")
        && let Some(ticket) = tail.split('"').next()
    {
        let _ = post_form(format!("csrf={csrf}&action=review&id={ticket}&approve=no")).await;
        let _ = post_form(format!("csrf={csrf}&action=review&id={ticket}&discard=yes")).await;
    }

    // Exercise file/Range error paths
    for p in [
        "file/not-a-uuid",
        "file/00000000-0000-4000-8000-000000000001",
        "file/00000000-0000-4000-8000-000000000001?save=1",
    ] {
        let s = http
            .get(format!("{origin}{prefix}{p}"))
            .header(header::COOKIE, &cookie)
            .header(header::RANGE, "bytes=0-3")
            .send()
            .await
            .unwrap()
            .status();
        assert!(matches!(
            s,
            StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND | StatusCode::OK
        ));
    }

    // Exercise compose media_request clauses
    for form in [
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt=cat&p.size=1024x1024"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt=cat&p.size=1024x1024&parameters=%7B%22size%22%3A%22512x512%22%7D"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt=cat&parameters=%5B%5D"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=text-to-image&prompt=cat&source_id=bad-uuid"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=art&model=gpt-image-2&mode=image-to-image&prompt=cat&urls.image=https://example.com/a.png"
        ),
        format!(
            "csrf={csrf}&action=compose&connection=fal-main&model=fal-ai%2Fflux%2Fdev&mode=text-to-image&prompt=cat"
        ),
    ] {
        let _ = post_form(form).await;
    }

    // Exercise multipart uploads in forms.rs
    let tiny_png: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, b'I', b'D', b'A', b'T', 0x08, 0xd7, 0x63, 0xf8,
        0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xdd, 0x8d, 0xb0, 0x00, 0x00, 0x00,
        0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];
    let bad_first = reqwest::multipart::Form::new().text("action", "compose");
    assert_eq!(
        http.post(format!("{origin}{prefix}action"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, &origin)
            .multipart(bad_first)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    let bad_csrf = reqwest::multipart::Form::new()
        .text("csrf", "wrong")
        .text("action", "compose");
    let _ = http
        .post(format!("{origin}{prefix}action"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .multipart(bad_csrf)
        .send()
        .await
        .unwrap();
    let valid_mp = reqwest::multipart::Form::new()
        .text("csrf", csrf.clone())
        .text("action", "compose")
        .text("connection", "art")
        .text("model", "gpt-image-2")
        .text("mode", "image-to-image")
        .text("prompt", "edit")
        .part(
            "source",
            reqwest::multipart::Part::bytes(tiny_png.to_vec())
                .file_name("a.png")
                .mime_str("image/png")
                .unwrap(),
        )
        .part(
            "mask",
            reqwest::multipart::Part::bytes(tiny_png.to_vec())
                .file_name("m.png")
                .mime_str("image/png")
                .unwrap(),
        )
        .part(
            "reference",
            reqwest::multipart::Part::bytes(Vec::new())
                .file_name("")
                .mime_str("image/png")
                .unwrap(),
        );
    let _ = http
        .post(format!("{origin}{prefix}action"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .multipart(valid_mp)
        .send()
        .await
        .unwrap();
    let bad_role = reqwest::multipart::Form::new()
        .text("csrf", csrf.clone())
        .text("action", "compose")
        .part(
            "mask",
            reqwest::multipart::Part::bytes(b"glTF\x02\x00".to_vec())
                .file_name("m.glb")
                .mime_str("application/octet-stream")
                .unwrap(),
        );
    let _ = http
        .post(format!("{origin}{prefix}action"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .multipart(bad_role)
        .send()
        .await
        .unwrap();
    let graph_mp = reqwest::multipart::Form::new()
        .text("csrf", csrf)
        .text("action", "compose")
        .part(
            "graph_file",
            reqwest::multipart::Part::bytes(b"{}".to_vec())
                .file_name("g.json")
                .mime_str("application/json")
                .unwrap(),
        );
    let _ = http
        .post(format!("{origin}{prefix}action"))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, &origin)
        .multipart(graph_mp)
        .send()
        .await
        .unwrap();

    // Extra settings & gallery routes (settings.rs + gallery.rs branches)
    for path in [
        "setup?provider=comfyui",
        "setup?provider=openai&id=art",
        "setup?provider=openai&id=missing",
        "setup?provider=openai&id=fal-main",
        "library?id=00000000-0000-4000-8000-000000000001",
        "jobs?id=00000000-0000-4000-8000-000000000001",
        "jobs?status=completed",
    ] {
        let _ = get_page(path).await;
    }
    let csrf_now = get_page("create")
        .await
        .1
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    for form in [
        format!("csrf={csrf_now}&action=manage&connection=art&change=remove"),
        format!(
            "csrf={csrf_now}&action=save&provider=openai&connection=art&chosen=gpt-image-2&first=missing"
        ),
        format!(
            "csrf={csrf_now}&action=save&provider=custom&connection=c1&base_url=https://api.example.com/v1&adapter=openai-images&models=m1&edit=%7B%22mode%22%3A%22a%22%7D&proxy_url=http://127.0.0.1:8080&family=http"
        ),
        format!(
            "csrf={csrf_now}&action=save&provider=comfyui&connection=cf1&base_url=http://127.0.0.1:8188&models=m1&bindings=%7B%7D"
        ),
    ] {
        let _ = post_form(form).await;
    }

    stop.cancel();
    let _ = task.await;
}
