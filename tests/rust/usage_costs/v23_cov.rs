use super::{TempDir, minimal_config, set_private};
use numera_gen_mcp::{
    cli::gif as gif_cli,
    compat::value::json as cjson,
    config::Config,
    files::{
        images::inspect,
        output::{self, Publication},
    },
    jobs::Store,
    logging::Logger,
    mcp::application::Application,
    runtime_paths::RuntimePaths,
    studio::Studio,
};
use serde_json::json;
use std::{collections::HashMap, fs, io::Cursor, sync::Arc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn tiny_png(r: u8, g: u8, b: u8) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([r, g, b, 255]));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn hidden_val(html: &str, name: &str) -> String {
    let pat = format!("name=\"{name}\" value=\"");
    let start = html
        .find(&pat)
        .unwrap_or_else(|| panic!("missing hidden {name}"))
        + pat.len();
    let end = html[start..].find('"').unwrap();
    html[start..start + end].to_owned()
}

fn post_body(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs.iter().copied())
        .finish()
}

async fn post_form(
    client: &reqwest::Client,
    url: &str,
    cookie: &str,
    origin: &str,
    pairs: &[(&str, &str)],
) -> reqwest::Response {
    client
        .post(url)
        .header(reqwest::header::COOKIE, cookie)
        .header(reqwest::header::ORIGIN, origin)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(post_body(pairs))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn v23_studio_gif_compatible_providers_and_import_models_flow() {
    let dir = TempDir::new("v23-studio");
    let cfg_dir = dir.path.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    set_private(&cfg_dir, true);

    // Start ephemeral loopback mock HTTP server returning OpenAI-compatible /models JSON.
    let mock_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_port = mock_listener.local_addr().unwrap().port();
    let mock_stop = CancellationToken::new();
    let mock_cancel = mock_stop.clone();
    let mock_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = mock_cancel.cancelled() => break,
                accepted = mock_listener.accept() => {
                    let Ok((mut sock, _)) = accepted else { break; };
                    let mut buf = [0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let body = r#"{"data":[{"id":"gpt-image-2"},{"id":"veo-3-video"},{"id":"gpt-4o-mini"}]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        }
    });

    let mut cfg_val = minimal_config(&dir.path);
    cfg_val["connections"]["oa"] = json!({
        "adapter": "generator",
        "provider": "openai",
        "enabled": true,
        "baseUrl": "https://api.openai.com/v1",
        "baseUrlMode": "api-prefix",
        "auth": { "type": "bearer", "secretEnv": "NUMERA_OPENAI_API_KEY", "origin": "https://api.openai.com" },
        "defaultModel": "gpt-image-2",
        "configuredModels": [{ "id": "gpt-image-2", "name": "GPT Image 2" }],
        "allowedModels": ["gpt-image-2"],
        "modelOverrides": { "gpt-image-2": { "modes": ["text-to-image"], "outputTypes": ["image"] } }
    });
    cfg_val["connections"]["gw"] = json!({
        "adapter": "openai-images",
        "provider": "custom",
        "displayName": "Local Test Gateway",
        "prefix": "ltg",
        "compatibleType": "openai-compatible",
        "iconUrl": "https://cdn.example.com/gw.png",
        "enabled": true,
        "baseUrl": format!("http://127.0.0.1:{mock_port}/v1"),
        "baseUrlMode": "api-prefix",
        "auth": { "type": "none" },
        "defaultModel": "m-existing",
        "configuredModels": [{ "id": "m-existing", "name": "Existing" }],
        "allowedModels": ["m-existing"],
        "modelOverrides": { "m-existing": { "modes": ["text-to-image"], "outputTypes": ["image"] } }
    });
    let cfg_path = cfg_dir.join("router.json");
    let cfg_text = serde_json::to_string_pretty(&cfg_val).unwrap();
    fs::write(&cfg_path, &cfg_text).unwrap();
    set_private(&cfg_path, false);
    let cfg = Config::parse(&cfg_text, &cfg_path, &[], &HashMap::new()).unwrap();
    let rt = RuntimePaths::new(&dir.path).unwrap();
    let store = Store::open(&dir.path.join("state")).unwrap();

    // Seed two tiny 4x4 PNG outputs into the Library.
    let mut seed_store = store;
    let p1 = inspect(tiny_png(255, 0, 0), &cfg.value, None).unwrap();
    let p2 = inspect(tiny_png(0, 128, 255), &cfg.value, None).unwrap();
    let r1 = Uuid::new_v4().to_string();
    let r2 = Uuid::new_v4().to_string();
    let saved1 = output::save(
        &p1,
        &cfg.value,
        &mut seed_store,
        Publication {
            id: &r1,
            index: 0,
            subdir: None,
            prefix: Some("f1"),
            deviations: &[],
            expected: None,
            stable: false,
        },
    )
    .unwrap();
    let saved2 = output::save(
        &p2,
        &cfg.value,
        &mut seed_store,
        Publication {
            id: &r2,
            index: 0,
            subdir: None,
            prefix: Some("f2"),
            deviations: &[],
            expected: None,
            stable: false,
        },
    )
    .unwrap();
    let id1 = saved1["output_id"].as_str().unwrap().to_owned();
    let id2 = saved2["output_id"].as_str().unwrap().to_owned();

    // Exercise direct gif_cli::build_and_save (frames + spritesheet + error).
    let cli_gif = gif_cli::build_and_save(
        &cfg.value,
        &mut seed_store,
        &[id1.clone(), id2.clone()],
        None,
        6,
        0,
        None,
    )
    .unwrap();
    assert_eq!(cli_gif["mime_type"], "image/gif");
    let sheet_gif = gif_cli::build_and_save(
        &cfg.value,
        &mut seed_store,
        std::slice::from_ref(&id1),
        Some((2, 2)),
        8,
        0,
        Some(64),
    )
    .unwrap();
    assert_eq!(sheet_gif["mime_type"], "image/gif");
    assert!(
        gif_cli::build_and_save(&cfg.value, &mut seed_store, &[], Some((2, 2)), 8, 0, None)
            .is_err()
    );

    // Exercise generate_media mode: "image-to-gif" via MCP Application (zero network).
    drop(seed_store);
    let logger = Arc::new(Logger::new(&dir.path.join("logs"), "INFO"));
    let stop = CancellationToken::new();
    let reload = numera_gen_mcp::config::ConfigReload::new(
        cfg.clone(),
        cfg_path.clone(),
        vec![],
        HashMap::new(),
    );
    let app = Arc::new(
        Application::new(cfg, Some(reload), logger, rt, HashMap::new(), stop.clone()).unwrap(),
    );
    let mcp_gif = app
        .call(
            "generate_media",
            cjson!({
                "request_id": Uuid::new_v4().to_string(),
                "connection": "gw",
                "model": "m-existing",
                "mode": "image-to-gif",
                "prompt": "animate frames",
                "references": [
                    {"kind": "image", "role": "image", "output_id": id1},
                    {"kind": "image", "role": "image", "output_id": id2}
                ]
            }),
            &stop,
        )
        .await;
    // Note: image-to-gif route runs locally when supported on config or returns a structured result/error.
    let _ = mcp_gif;

    // Launch Studio on an ephemeral port and exercise Studio routes & POST actions.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let studio = Studio::new(app.clone(), port).unwrap();
    let entry = studio.entry();
    let server = tokio::spawn(studio.serve(listener));
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let open = client.get(&entry).send().await.unwrap();
    let cookie = open.headers()[reqwest::header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let loc = open.headers()[reqwest::header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    let prefix = format!(
        "http://127.0.0.1:{port}{}",
        loc.rsplit_once('/')
            .map(|(base, _)| format!("{base}/"))
            .unwrap()
    );
    let origin = format!("http://127.0.0.1:{port}");

    // Check GET routes: providers, providers/gw, providers/google, providers/missing, library?id=, library?tab=gif
    let prov = client
        .get(format!("{prefix}providers"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(prov.contains("Local Test Gateway"));
    assert!(prov.contains("8K"));

    // Cover provider category filters & search queries + catalog provider with active connection
    for qstr in [
        "providers?cat=connected",
        "providers?cat=image",
        "providers?cat=video",
        "providers?cat=audio",
        "providers?cat=3d",
        "providers?cat=local",
        "providers?query=google",
        "providers?query=zzznomatch",
        "providers/openai",
    ] {
        let res = client
            .get(format!("{prefix}{qstr}"))
            .header(reqwest::header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), reqwest::StatusCode::OK, "route={qstr}");
    }

    let gw_detail = client
        .get(format!("{prefix}providers/gw"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(gw_detail.contains("Local Test Gateway"));
    assert!(gw_detail.contains("Import from /models"));
    let csrf = hidden_val(&gw_detail, "csrf");

    let missing = client
        .get(format!("{prefix}providers/does-not-exist"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), reqwest::StatusCode::BAD_REQUEST);

    let lib_detail = client
        .get(format!("{prefix}library?id={id1}"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(lib_detail.contains("Copy path"));
    assert!(lib_detail.contains("Make GIF"));
    assert!(lib_detail.contains("Delete file"));
    assert!(lib_detail.contains("zoom-trigger"));

    let gif_tab = client
        .get(format!("{prefix}library?tab=gif"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(gif_tab.contains("Build an animated GIF"));

    // POST action=gif_create (frames mode)
    let action_url = format!("{prefix}action");
    let gif_res = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("gif_mode", "frames"),
            ("fps", "8"),
            ("loop_count", "0"),
            ("frame_id", id1.as_str()),
            ("frame_id", id2.as_str()),
        ],
    )
    .await
    .text()
    .await
    .unwrap();
    assert!(gif_res.contains("Animated GIF saved to Library"));

    // POST action=gif_create (spritesheet mode)
    let sheet_res = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("gif_mode", "spritesheet"),
            ("cols", "2"),
            ("rows", "2"),
            ("fps", "10"),
            ("max_width", "64"),
            ("frame_id", id1.as_str()),
        ],
    )
    .await
    .text()
    .await
    .unwrap();
    assert!(sheet_res.contains("Animated GIF saved to Library"));

    // POST action=compatible_save (valid review + invalid http icon rejected)
    let compat_bad = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "compatible_save"),
            ("connection", "new-gw"),
            ("display_name", "New GW"),
            ("compatible_type", "anthropic-compatible"),
            ("adapter", "openai-images"),
            ("base_url", "https://api.example.com/v1"),
            ("icon_url", "http://insecure.example.com/icon.png"),
            ("models", "gpt-image-2"),
        ],
    )
    .await;
    assert_eq!(compat_bad.status(), reqwest::StatusCode::BAD_REQUEST);

    let compat_ok = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "compatible_save"),
            ("connection", "new-gw"),
            ("display_name", "New GW"),
            ("compatible_type", "anthropic-compatible"),
            ("adapter", "openai-images"),
            ("prefix", "ngw"),
            ("base_url", "https://api.example.com/v1"),
            ("icon_url", "https://cdn.example.com/icon.png"),
            ("models", "gpt-image-2"),
        ],
    )
    .await
    .text()
    .await
    .unwrap();
    assert!(compat_ok.contains("Review changes"));

    // POST action=import_models against loopback mock /models -> import_models_save review
    let imp_html = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "import_models"),
            ("connection", "gw"),
            ("back_provider", "gw"),
        ],
    )
    .await
    .text()
    .await
    .unwrap();
    assert!(imp_html.contains("import-models-panel"));
    assert!(imp_html.contains("gpt-image-2"));
    assert!(imp_html.contains("veo-3-video"));

    let imp_save = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "import_models_save"),
            ("connection", "gw"),
            ("back_provider", "gw"),
            ("import_model", "gpt-image-2"),
            ("import_model", "veo-3-video"),
        ],
    )
    .await
    .text()
    .await
    .unwrap();
    assert!(imp_save.contains("Review changes"));

    // Exercise validation error paths on gif_create, compatible_save, import_models_save
    for bad_pairs in [
        vec![
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("fps", "bad"),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("loop_count", "bad"),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("max_width", "bad"),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("fps", "8"),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("gif_mode", "spritesheet"),
            ("cols", "bad"),
            ("frame_id", id1.as_str()),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "gif_create"),
            ("gif_mode", "spritesheet"),
            ("cols", "2"),
            ("rows", "bad"),
            ("frame_id", id1.as_str()),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "compatible_save"),
            ("connection", "bad-gw"),
            ("display_name", "Bad"),
            ("base_url", "https://api.example.com/v1"),
            ("models", " , "),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "import_models_save"),
            ("connection", "gw"),
            ("back_provider", "gw"),
        ],
        vec![
            ("csrf", csrf.as_str()),
            ("action", "import_models_save"),
            ("connection", "missing-conn"),
            ("back_provider", "missing-conn"),
            ("import_model", "gpt-image-2"),
        ],
    ] {
        let res = post_form(&client, &action_url, &cookie, &origin, &bad_pairs).await;
        assert_eq!(
            res.status(),
            reqwest::StatusCode::BAD_REQUEST,
            "pairs={bad_pairs:?}"
        );
    }

    // Exercise POST providers/action route (relative ../ base prefix)
    let prov_action = post_form(
        &client,
        &format!("{prefix}providers/action"),
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "import_models"),
            ("connection", "gw"),
            ("back_provider", "gw"),
        ],
    )
    .await;
    assert_eq!(prov_action.status(), reqwest::StatusCode::OK);

    // Apply compatible_save so providers/new-gw renders configured metadata
    let apply_id = hidden_val(&compat_ok, "id");
    let apply_res = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "apply"),
            ("id", &apply_id),
        ],
    )
    .await;
    assert_eq!(apply_res.status(), reqwest::StatusCode::OK);

    // Cover providers/new-gw detail view and /providers listing with 2 compatibles
    let new_gw = client
        .get(format!("{prefix}providers/new-gw"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(new_gw.status(), reqwest::StatusCode::OK);

    // Cover v2.4.0 /usage CSV/JSON exports, custom range, test_model, and delete_output
    for (query, expected_ct) in [
        ("usage?export=csv&range=7d", "text/csv"),
        (
            "usage?export=json&range=custom&from=2020-01-01&to=2099-12-31",
            "application/json",
        ),
        ("usage?range=24h", "text/html"),
        ("usage?range=90d", "text/html"),
        ("usage?range=all", "text/html"),
    ] {
        let r = client
            .get(format!("{prefix}{query}"))
            .header(reqwest::header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), reqwest::StatusCode::OK, "{query}");
        assert!(
            r.headers()[reqwest::header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .contains(expected_ct)
        );
    }
    let test_missing = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "test_model"),
            ("provider", "flow"),
            ("model", "flow"),
        ],
    )
    .await;
    assert_eq!(test_missing.status(), reqwest::StatusCode::OK);
    assert!(
        test_missing
            .text()
            .await
            .unwrap()
            .contains("No enabled connection")
    );

    let test_connected = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "test_model"),
            ("provider", "openai"),
            ("model", "gpt-image-2"),
        ],
    )
    .await;
    assert_eq!(test_connected.status(), reqwest::StatusCode::OK);
    let test_body = test_connected.text().await.unwrap();
    assert!(test_body.contains("Route test for gpt-image-2"));
    assert!(!test_body.contains("Tool arguments do not match"));

    let bad_del = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "delete_output"),
            ("output_id", "not-a-uuid"),
        ],
    )
    .await;
    assert_eq!(bad_del.status(), reqwest::StatusCode::BAD_REQUEST);

    let ok_del = post_form(
        &client,
        &action_url,
        &cookie,
        &origin,
        &[
            ("csrf", csrf.as_str()),
            ("action", "delete_output"),
            ("output_id", &id1),
        ],
    )
    .await;
    assert_eq!(ok_del.status(), reqwest::StatusCode::OK);
    assert!(ok_del.text().await.unwrap().contains("Deleted output"));

    stop.cancel();
    mock_stop.cancel();
    let _ = server.await;
    let _ = mock_task.await;
}

#[tokio::test]
async fn v24_cookie_auth_header_strips_prefix_and_preserves_value() {
    let dir = TempDir::new("v24-cookie-auth");
    let rt = numera_gen_mcp::runtime_paths::RuntimePaths::new(&dir.path).unwrap();
    let env = HashMap::new();
    let conn = numera_gen_mcp::compat::value::json!({
        "auth": { "type": "cookie", "apiKey": "Cookie: sid=abc; theme=dark" }
    });
    let headers = numera_gen_mcp::config::credentials(&conn, &env, &rt)
        .await
        .unwrap();
    assert_eq!(
        headers.get("Cookie").map(String::as_str),
        Some("sid=abc; theme=dark")
    );
    let conn2 = numera_gen_mcp::compat::value::json!({
        "auth": { "type": "cookie", "apiKey": "sid=xyz" }
    });
    let headers2 = numera_gen_mcp::config::credentials(&conn2, &env, &rt)
        .await
        .unwrap();
    assert_eq!(headers2.get("Cookie").map(String::as_str), Some("sid=xyz"));
}

#[test]
fn v23_gif_cli_validation_errors_are_explicit() {
    let dir = TempDir::new("v23-gif-cli");
    let env = HashMap::new();
    assert!(gif_cli::run(&["--unknown".into()], &dir.path, &env).is_err());
    assert!(gif_cli::run(&["--outputs".into(), "not-a-uuid".into()], &dir.path, &env).is_err());
    assert!(gif_cli::run(&["--cols".into(), "2".into()], &dir.path, &env).is_err());
    assert!(gif_cli::run(&["--fps".into(), "bad".into()], &dir.path, &env).is_err());
    assert!(gif_cli::run(&["--loop".into(), "bad".into()], &dir.path, &env).is_err());
    assert!(gif_cli::run(&["--width".into(), "bad".into()], &dir.path, &env).is_err());
}
