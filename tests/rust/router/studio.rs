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

struct Browser {
    http: Client,
    origin: String,
    prefix: String,
    cookie: String,
    csrf: String,
    stop: CancellationToken,
    task: tokio::task::JoinHandle<numera_gen_mcp::error::Result<()>>,
}

fn assert_no_inline_executable_scripts(html: &str) {
    let lower = html.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(start) = rest.find("<script") {
        let after = &rest[start + 7..];
        let Some(tag_end) = after.find('>') else {
            break;
        };
        let attrs = &after[..tag_end];
        let body_start = &after[tag_end + 1..];
        let Some(close) = body_start.find("</script>") else {
            break;
        };
        let body = body_start[..close].trim();
        if !attrs.contains("src=") && !body.is_empty() && !attrs.contains("application/ld+json") {
            panic!("Found inline executable script in served Studio HTML: {attrs}");
        }
        rest = &body_start[close + 9..];
    }
}

impl Browser {
    async fn start(f: &Fixture) -> Self {
        let rt = RuntimePaths::new(&f.0).unwrap();
        let file = managed::initialize(&f.0).unwrap();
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
        assert_eq!(
            http.get(&entry)
                .header(header::HOST, "unrelated.invalid")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            http.get(&entry)
                .header("Sec-Purpose", "prefetch")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        let local_entry = entry.replace("127.0.0.1", "localhost");
        assert_eq!(
            http.get(&local_entry).send().await.unwrap().status(),
            StatusCode::SEE_OTHER
        );
        let reply = http.get(&entry).send().await.unwrap();
        assert_eq!(reply.status(), StatusCode::SEE_OTHER);
        let location = reply.headers()[header::LOCATION].to_str().unwrap();
        let prefix = format!("{origin}{}", location.strip_suffix("home").unwrap());
        let cookie = reply.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        let cookie = cookie.split(';').next().unwrap().to_owned();
        // Same-process reopen succeeds cleanly.
        assert_eq!(
            http.get(&entry).send().await.unwrap().status(),
            StatusCode::SEE_OTHER
        );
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
        assert!(!csrf.is_empty());
        Self {
            http,
            origin,
            prefix,
            cookie,
            csrf,
            stop,
            task,
        }
    }

    async fn get_json(&self, path: &str) -> (StatusCode, Value) {
        let resp = self
            .http
            .get(format!("{}{path}", self.prefix))
            .header(header::COOKIE, &self.cookie)
            .send()
            .await
            .unwrap();
        let status = resp.status();
        let val = resp.json().await.unwrap_or_else(|_| json!({}));
        (status, val)
    }

    async fn post_json(&self, path: &str, body: Value) -> (StatusCode, Value) {
        let resp = self
            .http
            .post(format!("{}{path}", self.prefix))
            .header(header::COOKIE, &self.cookie)
            .header(header::ORIGIN, &self.origin)
            .header("X-Numera-CSRF", &self.csrf)
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = resp.status();
        let val = resp.json().await.unwrap_or_else(|_| json!({}));
        (status, val)
    }

    async fn stop(self) {
        self.stop.cancel();
        tokio::time::timeout(Duration::from_secs(10), self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}

#[tokio::test]
async fn studio_spa_strict_csp_assets_and_core_apis() {
    let f = Fixture::new();
    let b = Browser::start(&f).await;

    // 1. SPA shell serves Next.js export with strict CSP and zero inline scripts.
    for route in [
        "home",
        "create",
        "library",
        "providers",
        "models",
        "connections",
        "usage",
        "jobs",
        "help",
    ] {
        let resp = b
            .http
            .get(format!("{}{route}", b.prefix))
            .header(header::COOKIE, &b.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{route}");
        let csp = resp.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        let script_src = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("script-src "))
            .unwrap_or("");
        assert_eq!(script_src, "script-src 'self'", "CSP: {csp}");
        assert_eq!(resp.headers()[header::X_FRAME_OPTIONS], "DENY");
        assert_eq!(resp.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        let html = resp.text().await.unwrap();
        assert!(!html.contains("/__NUMERA_BASE__"), "unreplaced base prefix");
        assert_no_inline_executable_scripts(&html);
    }

    // 2. Static Next.js chunk supports ETag + 304.
    let home_html = b
        .http
        .get(format!("{}home", b.prefix))
        .header(header::COOKIE, &b.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let chunk_path = home_html
        .split("_next/static/")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let chunk_url = format!("{}_next/static/{chunk_path}", b.prefix);
    let first = b
        .http
        .get(&chunk_url)
        .header(header::COOKIE, &b.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let etag = first.headers()[header::ETAG].to_str().unwrap().to_owned();
    let not_mod = b
        .http
        .get(&chunk_url)
        .header(header::COOKIE, &b.cookie)
        .header(header::IF_NONE_MATCH, &etag)
        .send()
        .await
        .unwrap();
    assert_eq!(not_mod.status(), StatusCode::NOT_MODIFIED);

    // Every JS chunk referenced by the HTML shell must rewrite __NUMERA_BASE__ cleanly.
    let mut scan = home_html.as_str();
    let mut checked_js = 0usize;
    while let Some(pos) = scan.find("_next/static/chunks/") {
        let rest = &scan[pos..];
        let end = rest.find('"').unwrap_or(rest.len());
        let rel = &rest[..end];
        scan = &rest[end..];
        if !rel.ends_with(".js") {
            continue;
        }
        let resp = b
            .http
            .get(format!("{}{rel}", b.prefix))
            .header(header::COOKIE, &b.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{rel}");
        let js_etag = resp.headers()[header::ETAG].to_str().unwrap().to_owned();
        let body = resp.text().await.unwrap();
        assert!(
            !body.contains("__NUMERA_BASE__"),
            "served chunk still contains placeholder: {rel}"
        );
        let reval = b
            .http
            .get(format!("{}{rel}", b.prefix))
            .header(header::COOKIE, &b.cookie)
            .header(header::IF_NONE_MATCH, &js_etag)
            .send()
            .await
            .unwrap();
        assert_eq!(reval.status(), StatusCode::NOT_MODIFIED, "{rel}");
        checked_js += 1;
    }
    assert!(checked_js >= 5, "expected multiple JS chunks in HTML shell");

    // 3. Static assets: ping, font.css, logo.png, provider-icon, missing icon/chunk.
    assert_eq!(b.get_json("ping").await.0, StatusCode::OK);
    for (asset, ct) in [
        ("font.css", "text/css"),
        ("logo.png", "image/png"),
        ("provider-icon/openai.svg", "image/svg+xml"),
    ] {
        let resp = b
            .http
            .get(format!("{}{asset}", b.prefix))
            .header(header::COOKIE, &b.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{asset}");
        assert!(
            resp.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .contains(ct)
        );
    }
    let bad_icon = b
        .http
        .get(format!("{}provider-icon/bad%2Fpath.svg", b.prefix))
        .header(header::COOKIE, &b.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(bad_icon.status(), StatusCode::NOT_FOUND);
    let bad_chunk = b
        .http
        .get(format!("{}_next/static/missing.js", b.prefix))
        .header(header::COOKIE, &b.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(bad_chunk.status(), StatusCode::NOT_FOUND);

    // 4. Providers search filters only at >=2 chars; Flow detail exposes gflow status.
    let (st_all, all_p) = b.get_json("api/providers").await;
    assert_eq!(st_all, StatusCode::OK);
    let total_p = all_p["total"].as_u64().unwrap();
    assert!(total_p >= 20);
    let (_, one_char) = b.get_json("api/providers?q=o").await;
    assert_eq!(one_char["total"].as_u64().unwrap(), total_p);
    let (_, two_char) = b.get_json("api/providers?q=open").await;
    let filtered = two_char["total"].as_u64().unwrap();
    assert!(filtered > 0 && filtered < total_p);
    let (st_flow, flow) = b.get_json("api/providers/flow").await;
    assert_eq!(st_flow, StatusCode::OK);
    assert_eq!(flow["provider"]["id"], "flow");
    assert!(flow["gflow"].is_object());

    // 5. Models sort/filter + Help wallets + Theme cookie.
    let (st_m, models) = b
        .get_json("api/models?provider=openai&limit=50&sort=provider_asc")
        .await;
    assert_eq!(st_m, StatusCode::OK);
    assert!(!models["models"].as_array().unwrap().is_empty());

    let (st_h, help) = b.get_json("api/help").await;
    assert_eq!(st_h, StatusCode::OK);
    assert_eq!(help["wallets"].as_array().unwrap().len(), 8);
    assert_eq!(
        help["repo_url"],
        "https://github.com/KiaroSama/Numera-Gen-MCP"
    );

    let theme_resp = b
        .http
        .post(format!("{}api/theme", b.prefix))
        .header(header::COOKIE, &b.cookie)
        .header(header::ORIGIN, &b.origin)
        .header("X-Numera-CSRF", &b.csrf)
        .json(&json!({"theme": "light"}))
        .send()
        .await
        .unwrap();
    assert_eq!(theme_resp.status(), StatusCode::OK);
    assert!(
        theme_resp.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("numera_theme=light")
    );

    // 6. Connections save auto-populates default models & supports removal.
    let (st_save, saved) = b
        .post_json(
            "api/connections",
            json!({"action": "upsert", "name": "oa-auto", "provider": "openai"}),
        )
        .await;
    assert_eq!(st_save, StatusCode::OK);
    assert_eq!(saved["saved"], true);
    let (_, conns) = b.get_json("api/connections").await;
    assert!(
        conns["connections"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "oa-auto")
    );
    let (st_del, _) = b
        .post_json(
            "api/connections",
            json!({"action": "delete", "name": "oa-auto"}),
        )
        .await;
    assert_eq!(st_del, StatusCode::OK);

    // Also confirm seed edit works via existing helper.
    edit(
        &f.0,
        json!({"action":"save","connection":"art","provider":"openai","models":["gpt-image-2"],"default":true}),
    )
    .unwrap();
    let (_, after_edit) = b.get_json("api/bootstrap").await;
    assert_eq!(after_edit["connections"].as_array().unwrap().len(), 1);
    assert_eq!(
        after_edit["version"],
        numera_gen_mcp::build_identity::VERSION
    );

    b.stop().await;
}
