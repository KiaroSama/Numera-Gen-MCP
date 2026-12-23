use super::{TempDir, minimal_config, set_private};
use numera_gen_mcp::{
    compat::value::json as cjson, config::Config, files::output, jobs::Receipt,
    logging::format_tty_line,
};
use serde_json::json;
use std::{collections::HashMap, fs};
use uuid::Uuid;

#[tokio::test]
async fn populated_studio_pages_cover_library_jobs_logs_usage_and_create() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use numera_gen_mcp::{
        logging::Logger, mcp::application::Application, runtime_paths::RuntimePaths, studio::Studio,
    };
    use std::sync::Arc;
    use tokio::net::TcpListener;
    use tokio_util::sync::CancellationToken;

    let dir = TempDir::new("pop-studio");
    let cfg_dir = dir.path.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    set_private(&cfg_dir, true);
    let mut cfg_val = minimal_config(&dir.path);
    cfg_val["connections"]["fal"] = json!({
        "adapter": "fal-queue",
        "provider": "fal",
        "enabled": true,
        "baseUrl": "https://queue.fal.run",
        "baseUrlMode": "origin",
        "defaultModel": "fal-ai/flux/dev",
        "configuredModels": [{ "id": "fal-ai/flux/dev", "name": "FLUX Dev" }],
        "modelOverrides": {
            "fal-ai/flux/dev": { "outputTypes": ["image"], "modes": ["text-to-image"] }
        },
        "auth": { "type": "key", "secretEnv": "FAL_KEY", "origin": "https://queue.fal.run" }
    });
    cfg_val["budget"] = json!({
        "dailyLimitUsd": 0.50,
        "monthlyLimitUsd": 0.40,
        "enforce": true
    });
    let cfg_path = cfg_dir.join("router.json");
    fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_val).unwrap()).unwrap();
    set_private(&cfg_path, false);

    let out_dir = dir.path.join("outputs");
    let day_dir = out_dir.join("2026-12-23");
    fs::create_dir_all(&day_dir).unwrap();
    let png = STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .unwrap();
    let real_file = day_dir.join("sample.png");
    fs::write(&real_file, &png).unwrap();
    let real_file = fs::canonicalize(&real_file).unwrap();
    let sha = numera_gen_mcp::compat::hash::sha256(&png);

    let log_dir = dir.path.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let log_file = log_dir.join("numera-gen-mcp_2026-12-23_UTC-1-test.log");
    fs::write(
        &log_file,
        concat!(
            "{\"timestamp\":\"2026-12-23T12:00:00.000Z\",\"level\":\"INFO\",\"component\":\"studio\",\"message\":\"Started\"}\n",
            "{\"timestamp\":\"2026-12-23T12:00:01.000Z\",\"level\":\"WARNING\",\"component\":\"studio\",\"message\":\"Warned\",\"code\":\"x\",\"stage\":\"validation\"}\n",
            "{\"timestamp\":\"2026-12-23T12:00:02.000Z\",\"level\":\"ERROR\",\"component\":\"studio\",\"message\":\"Failed\"}\n",
            "{\"timestamp\":\"2026-12-23T12:00:03.000Z\",\"level\":\"DEBUG\",\"component\":\"studio\",\"message\":\"Trace\"}\n"
        ),
    )
    .unwrap();

    let env_map = HashMap::new();
    let loaded = Config::parse(
        &fs::read_to_string(&cfg_path).unwrap(),
        &cfg_path,
        &[],
        &env_map,
    )
    .unwrap();
    let rt = RuntimePaths::new(&dir.path).unwrap();
    let stop = CancellationToken::new();
    let app = Arc::new(
        Application::new(
            loaded,
            None,
            Arc::new(Logger::new(&log_dir, "ERROR")),
            rt,
            env_map,
            stop.clone(),
        )
        .unwrap(),
    );

    let real_out_id = Uuid::new_v4().to_string();
    let missing_out_id = Uuid::new_v4().to_string();
    let req1 = Uuid::new_v4().to_string();
    let req2 = Uuid::new_v4().to_string();
    let req3 = Uuid::new_v4().to_string();
    let now = numera_gen_mcp::time_utc::rfc3339_millis();
    let limits = numera_gen_mcp::jobs::SubmissionLimits {
        queued: 8,
        global: 4,
        connection: 2,
        bytes: 10_000_000,
        journal: 20_000_000,
    };
    {
        let mut store = app.store.lock().unwrap();
        let real_out = cjson!({
            "output_id": real_out_id,
            "request_id": req1,
            "path": real_file.to_string_lossy().into_owned(),
            "mime_type": "image/png",
            "width": 1,
            "height": 1,
            "bytes": png.len(),
            "sha256": sha
        });
        store.add_output(&real_out).unwrap();
        let missing_out = cjson!({
            "output_id": missing_out_id,
            "request_id": req2,
            "path": day_dir.join("missing.png").to_string_lossy().into_owned(),
            "mime_type": "image/png",
            "width": 1,
            "height": 1,
            "bytes": 67,
            "sha256": sha
        });
        store.add_output(&missing_out).unwrap();

        let mut r1 = store
            .prepare_submission(
                Receipt::new(cjson!({
                    "request_id": req1, "connection": "openrouter", "adapter": "openrouter-images",
                    "requested_model": "antigravity/gemini-3.1-flash-image", "status": "completed",
                    "outputs": [], "errors": [], "warnings": [], "deviations": [],
                    "created_at": now, "updated_at": now
                })),
                "hash-pop-1",
                "id-pop-1",
                limits,
            )
            .unwrap()
            .receipt;
        r1.value["status"] = cjson!("completed");
        r1.value["cost_usd"] = cjson!(0.42);
        r1.value["cost_source"] = cjson!("provider_reported");
        r1.value["outputs"] = cjson!([real_out]);
        store.update(&mut r1).unwrap();

        let mut r2 = store
            .prepare_submission(
                Receipt::new(cjson!({
                    "request_id": req2, "connection": "openrouter", "adapter": "openrouter-images",
                    "requested_model": "openai/gpt-image-2.6-sunburst", "status": "partial",
                    "outputs": [], "errors": [], "warnings": [], "deviations": [],
                    "created_at": now, "updated_at": now
                })),
                "hash-pop-2",
                "id-pop-2",
                limits,
            )
            .unwrap()
            .receipt;
        r2.value["status"] = cjson!("partial");
        r2.value["outputs"] = cjson!([missing_out]);
        store.update(&mut r2).unwrap();

        let mut r3 = store
            .prepare_submission(
                Receipt::new(cjson!({
                    "request_id": req3, "connection": "fal", "adapter": "fal-queue",
                    "requested_model": "fal-ai/flux/dev", "status": "completed",
                    "outputs": [], "errors": [], "warnings": [], "deviations": [],
                    "created_at": now, "updated_at": now
                })),
                "hash-pop-3",
                "id-pop-3",
                limits,
            )
            .unwrap()
            .receipt;
        r3.value["status"] = cjson!("completed");
        r3.value["usage"] = cjson!({ "cost": 0.015 });
        r3.value["outputs"] = cjson!([{ "output_id": Uuid::new_v4().to_string() }]);
        store.update(&mut r3).unwrap();
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let studio = Studio::new(app.clone(), port).unwrap();
    let entry = studio.entry();
    let task = tokio::spawn(studio.serve(listener));

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let open = client.get(&entry).send().await.unwrap();
    let prefix = format!(
        "http://127.0.0.1:{port}{}",
        open.headers()[reqwest::header::LOCATION]
            .to_str()
            .unwrap()
            .strip_suffix("create")
            .unwrap()
    );
    let cookie = open.headers()[reqwest::header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();

    let routes = [
        ("home", "Connected providers"),
        ("providers", "All (32)"),
        ("providers?cat=connected", "Connected"),
        ("usage", "Spending cap reached"),
        ("usage?refresh_balance=1", "Provider balances"),
        ("create", "Aspect ratio"),
        ("create?tab=video", "Video controls"),
        ("create?tab=audio", "Audio controls"),
        ("create?tab=3d", "3D mesh controls"),
        ("create?connection=fal", "fal-ai/flux/dev"),
        ("library", "File unavailable"),
        ("library?kind=image", "File unavailable"),
        ("library?kind=video", "No files"),
        (&format!("library?id={real_out_id}"), "Verified"),
        ("jobs", "antigravity/gemini-3.1-flash-image"),
        (&format!("jobs?id={req1}"), "$0.4200"),
        (&format!("jobs?id={req2}"), "Original file unavailable"),
        ("jobs?tab=logs", "Latest runtime log"),
        ("relay", "Cloudflare Workers Relay"),
        ("connections", "openrouter"),
    ];
    for (route, needle) in routes {
        let resp = client
            .get(format!("{prefix}{route}"))
            .header(reqwest::header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK, "route={route}");
        let body = resp.text().await.unwrap();
        assert!(!body.contains("<script"), "script tag in {route}");
        assert!(body.contains(needle), "route={route} missing {needle}");
    }

    stop.cancel();
    tokio::time::timeout(std::time::Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[test]
fn tty_log_formatter_emits_ansi_levels_and_fields() {
    for (level, msg) in [
        ("INFO", "Studio ready"),
        ("WARNING", "Request rejected"),
        ("ERROR", "Fatal error"),
        ("DEBUG", "Trace detail"),
    ] {
        let line = format_tty_line(&cjson!({
            "timestamp": "2026-12-23T17:00:00.123Z",
            "level": level,
            "component": "studio",
            "message": msg,
            "code": "sample_code"
        }));
        assert!(line.contains("\x1b["), "expected ANSI escape in {line}");
        assert!(line.contains("[studio]"));
        assert!(line.contains(msg));
        assert!(line.contains("code=sample_code"));
    }
}

#[test]
fn relocated_output_recovery_stays_strictly_inside_output_root() {
    let dir = TempDir::new("reloc");
    let out = dir.path.join("outputs");
    let state = dir.path.join("state");
    fs::create_dir_all(out.join("2026-12-23")).unwrap();
    fs::create_dir_all(&state).unwrap();
    use base64::{Engine, engine::general_purpose::STANDARD};
    let img_bytes = STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .unwrap();
    let actual_file = out.join("2026-12-23/sample.png");
    fs::write(&actual_file, &img_bytes).unwrap();
    let sha = numera_gen_mcp::compat::hash::sha256(&img_bytes);
    let legacy_path =
        "C:\\old-install\\bin\\releases\\numera-gen-mcp-1.0.0\\outputs\\2026-12-23\\sample.png";
    let cfg = cjson!({ "outputDir": out.to_string_lossy().into_owned() });
    let rec = cjson!({
        "output_id": Uuid::new_v4().to_string(),
        "path": legacy_path,
        "sha256": sha,
        "bytes": img_bytes.len(),
        "mime_type": "image/png"
    });
    let recovered = output::owned_from_record(&cfg, rec);
    assert!(recovered.is_ok(), "relocated output should recover safely");

    // Traversal must be rejected!
    let bad = cjson!({
        "output_id": Uuid::new_v4().to_string(),
        "path": "C:\\old\\outputs\\..\\secret.png",
        "sha256": sha,
        "bytes": img_bytes.len(),
        "mime_type": "image/png"
    });
    assert!(output::owned_from_record(&cfg, bad).is_err());
}
