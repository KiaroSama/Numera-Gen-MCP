use super::{Fixture, edit};
use numera_gen_mcp::{
    config::{self, ConfigReload, managed},
    logging::Logger,
    mcp::application::Application,
    runtime_paths::RuntimePaths,
    studio::Studio,
};
use reqwest::{Client, StatusCode, header, multipart};
use serde_json::json;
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

fn hidden(html: &str, key: &str) -> String {
    let marker = format!("name=\"{key}\" value=\"");
    html.split_once(&marker)
        .unwrap_or_else(|| panic!("Missing {key}"))
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned()
}

impl Browser {
    async fn start(f: &Fixture) -> Self {
        let rt = RuntimePaths::new(&f.0).unwrap();
        let file = managed::initialize(&f.0).unwrap();
        let env = HashMap::new();
        let config = config::load_config(&[], &env, &f.0).unwrap();
        let reload = ConfigReload::new(config.clone(), file, vec![], env.clone());
        let stop = CancellationToken::new();
        let app = Application::new(
            config,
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
        assert_eq!(
            http.get(&entry)
                .header(header::HOST, "unrelated.invalid")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        // Prefetch must return 204 without disturbing the session link.
        assert_eq!(
            http.get(&entry)
                .header("Sec-Purpose", "prefetch")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        // localhost alias must be accepted cleanly.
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
        // Reopening the valid session link in the same running Studio process succeeds.
        assert_eq!(
            http.get(&entry).send().await.unwrap().status(),
            StatusCode::SEE_OTHER
        );
        // Invalid token still returns 403.
        assert_eq!(
            http.get(format!("{origin}/open/invalid-token"))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        // Unauthenticated root returns styled HTML 403 recovery page.
        let root_403 = http.get(format!("{origin}/")).send().await.unwrap();
        assert_eq!(root_403.status(), StatusCode::FORBIDDEN);
        assert!(
            root_403.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .contains("text/html")
        );
        assert_eq!(
            http.get(format!("{prefix}jobs"))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let mut b = Self {
            http,
            origin,
            prefix,
            cookie,
            csrf: String::new(),
            stop,
            task,
        };
        let setup = b.get("setup?provider=kling").await;
        b.csrf = hidden(&setup, "csrf");
        b
    }
    fn request(&self, route: &str) -> reqwest::RequestBuilder {
        self.http
            .get(format!("{}{route}", self.prefix))
            .header(header::COOKIE, &self.cookie)
    }
    async fn get(&self, route: &str) -> String {
        let reply = self.request(route).send().await.unwrap();
        assert!(reply.status().is_success(), "{route} {}", reply.status());
        let expected_cc = if matches!(route, "studio.css" | "studio.js" | "logo.png") {
            "private, max-age=3600, immutable"
        } else {
            "private, no-store"
        };
        assert_eq!(reply.headers()[header::CACHE_CONTROL], expected_cc);
        assert!(
            reply.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("frame-ancestors 'none'")
        );
        reply.text().await.unwrap()
    }
    fn action(&self) -> reqwest::RequestBuilder {
        self.http
            .post(format!("{}action", self.prefix))
            .header(header::COOKIE, &self.cookie)
            .header(header::ORIGIN, &self.origin)
    }
    async fn post(&self, fields: &[(&str, &str)]) -> reqwest::Response {
        let text = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("csrf", &self.csrf)
            .extend_pairs(fields.iter().copied())
            .finish();
        self.action()
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(text)
            .send()
            .await
            .unwrap()
    }
    async fn html(&self, fields: &[(&str, &str)]) -> String {
        let res = self.post(fields).await;
        let status = res.status();
        let html = res.text().await.unwrap();
        assert_eq!(
            status,
            StatusCode::OK,
            "{}",
            html.split("role=\"alert\"")
                .nth(1)
                .unwrap_or("No details")
                .chars()
                .take(250)
                .collect::<String>()
        );
        html
    }
    async fn finish(self) {
        self.stop.cancel();
        tokio::time::timeout(Duration::from_secs(10), self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}

#[tokio::test]
async fn local_studio_session_and_all_read_only_pages() {
    let f = Fixture::new();
    let b = Browser::start(&f).await;
    for (route, match_text) in [
        ("home", "Connected providers"),
        ("providers", "All (45)"),
        ("help", "Help &amp; Support"),
        ("help", "https://github.com/KiaroSama/Numera-Gen-MCP"),
        ("help", "bc1qmth5m03pu5hujw5xw5jmywam3jj3sqwqupesdt"),
        ("providers/relay-fast", "Relay Fast"),
        ("providers/flow", "gflow-cli"),
        (
            "providers/civitai-red",
            "CIVITAI_BASE_URL=https://civitai.red",
        ),
        ("providers?cat=cookie", "Cookie"),
        ("providers?cat=connected", "Connected"),
        ("providers?cat=image", "OpenAI"),
        ("providers?cat=video", "Kling"),
        ("providers?cat=audio", "ElevenLabs"),
        ("providers?cat=3d", "Meshy"),
        ("providers?cat=local", "ComfyUI"),
        ("providers?query=novelai", "NovelAI"),
        ("providers?query=zzznomatch", "No matching providers"),
        ("usage", "Spending caps"),
        ("usage?refresh_balance=1", "Provider balances"),
        ("usage?theme=light", "data-theme=\"light\""),
        ("home?theme=dark", "data-theme=\"dark\""),
        ("create", "Connect a model"),
        ("models", "Model catalog"),
        ("models?mode=unknown", "No matching models"),
        ("models?provider=lovart", "Cookie"),
        ("models?sort=price_asc", "Sort by"),
        ("usage?range=7d", "Breakdown by model"),
        ("models?provider=kling", "Kling 4.5 Preview"),
        ("models?provider=fal&offset=20", "Previous"),
        ("models?available_only=yes&query=veo", "routes"),
        ("jobs", "No matching jobs"),
        ("jobs?tab=logs", "Latest runtime log"),
        ("library", "Your library is empty"),
        ("library?kind=image", "No files"),
        ("storage", "Automatic cleanup"),
        ("connections", "Choose your first service"),
        ("setup", "Choose a service"),
        ("setup?provider=comfyui", "Input bindings"),
        ("setup?provider=flow", "gflow-cli"),
        ("setup?provider=civitai-red", "CIVITAI_API_KEY"),
        ("setup?provider=vertex", "Google Cloud project"),
        ("setup?provider=adobe", "Client ID"),
        ("tools", "Tool explorer"),
        ("tools?tool=plan_generation", "Input schema"),
        ("handoff", "Comic builder"),
        ("handoff?profile=revayat-scientific", "PDF coordinates"),
        ("handoff?profile=revayat-novel", "approval mask"),
        ("handoff?profile=revayat-comic", "lettered"),
        ("handoff?profile=comic-colorizer", "patch"),
        ("studio.css", "Instrument Sans"),
        ("studio.js", "initThemeSweep"),
        ("ping", "\"ok\":true"),
        ("providers/google", "provider-icon/google.png"),
        ("library?tab=gif", "Build an animated GIF"),
    ] {
        let page = b.get(route).await;
        assert!(page.contains(match_text), "{route}: expected {match_text}");
        let base_path = b.prefix.strip_prefix(&b.origin).unwrap_or("");
        let script_tag = format!("<script src=\"{base_path}studio.js\" defer></script>");
        let stripped = page
            .replace("<script src=\"studio.js\" defer></script>", "")
            .replace("<script src=\"../studio.js\" defer></script>", "")
            .replace(&script_tag, "");
        assert!(
            !stripped.contains("<script"),
            "unexpected inline script in {route}"
        );
        if !matches!(route, "studio.css" | "studio.js" | "ping") {
            assert!(!page.contains("Loopback only"), "obsolete pill in {route}");
            assert!(
                !page.contains("Local · Private"),
                "obsolete pill in {route}"
            );
        }
    }
    let providers_html = b.get("providers").await;
    assert!(
        providers_html.contains("8K"),
        "Google Gemini 8K badge missing"
    );
    assert!(
        providers_html.contains("rail-footer"),
        "bottom-left version footer missing"
    );
    assert!(
        providers_html.contains("v2.9.0"),
        "v2.9.0 version pill missing"
    );
    assert!(providers_html.contains(
        "<button class=\"btn small ghost theme-toggle\" type=\"button\" id=\"theme-toggle\""
    ));
    assert!(
        !providers_html.contains("API ready"),
        "obsolete API ready label found"
    );
    assert!(
        !providers_html.contains("Custom provider"),
        "removed Custom provider card found"
    );
    assert!(
        providers_html.contains("Unlimited"),
        "ComfyUI Unlimited badge missing"
    );
    assert!(providers_html.contains("Add OpenAI Compatible"));
    assert!(providers_html.contains("Add Anthropic Compatible"));
    assert!(providers_html.contains("Icon URL"));
    let grid = providers_html
        .split("Provider directory (A–Z)")
        .nth(1)
        .expect("provider grid missing");
    assert!(grid.find("Adobe").unwrap() < grid.find("Google").unwrap());
    assert!(grid.find("Google").unwrap() < grid.find("OpenAI").unwrap());
    assert_eq!(
        b.request("logo.png").send().await.unwrap().headers()[header::CONTENT_TYPE],
        "image/png"
    );
    assert_eq!(
        b.request("provider-icon/openai.svg")
            .send()
            .await
            .unwrap()
            .headers()[header::CONTENT_TYPE],
        "image/svg+xml; charset=utf-8"
    );
    assert_eq!(
        b.request("provider-icon/cloudflare.svg")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        b.request("provider-icon/nonexistent.svg")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert!(
        matches!(
            b.request("provider-icon/..%2Fsecret.svg")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
        ),
        "path traversal icon request must be rejected"
    );
    for route in [
        "missing",
        "models?offset=-1",
        "models?query=a&query=b",
        "setup?provider=missing",
        "handoff?profile=missing",
        "tools?tool=unknown",
        "original?id=123",
        "thumbnail?id=x",
    ] {
        assert_eq!(
            b.request(route).send().await.unwrap().status(),
            StatusCode::BAD_REQUEST,
            "{route}"
        );
    }
    let foreign = b
        .http
        .post(format!("{}action", b.prefix))
        .header(header::COOKIE, &b.cookie)
        .header(header::ORIGIN, "https://other.invalid")
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    let wrong = b
        .action()
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("csrf=wrong&action=cleanup")
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::FORBIDDEN);
    assert!(
        b.html(&[
            ("action", "budget_save"),
            ("daily_limit_usd", "5.00"),
            ("monthly_limit_usd", "50.00"),
            ("enforce", "yes"),
        ])
        .await
        .contains("Spending caps saved")
    );
    assert!(
        b.html(&[
            ("action", "budget_save"),
            ("daily_limit_usd", "0"),
            ("monthly_limit_usd", ""),
        ])
        .await
        .contains("No cap set")
    );
    assert_eq!(
        b.post(&[("action", "budget_save"), ("daily_limit_usd", "-1")])
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        b.post(&[("action", "budget_save"), ("daily_limit_usd", "abc")])
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        b.post(&[("action", "missing")]).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert!(
        b.html(&[
            ("action", "handoff"),
            ("profile", "revayat-comic"),
            ("args", r#"{"zones":0}"#)
        ])
        .await
        .contains("Keep source")
    );
    assert!(
        b.html(&[
            ("action", "tool"),
            ("tool", "router_catalog"),
            ("args", "{\"limit\":1}")
        ])
        .await
        .contains("models")
    );
    let review = b.html(&[("action", "cleanup")]).await;
    let id = hidden(&review, "id");
    assert!(
        b.html(&[("action", "apply"), ("id", &id)])
            .await
            .contains("files removed")
    );
    assert_eq!(
        b.post(&[("action", "apply"), ("id", &id)]).await.status(),
        StatusCode::BAD_REQUEST
    );
    b.finish().await;
}

#[tokio::test]
async fn model_review_uploads_and_commit_are_separate() {
    let f = Fixture::new();
    let b = Browser::start(&f).await;
    let form = multipart::Form::new()
        .text("csrf", b.csrf.clone())
        .text("action", "save")
        .text("connection", "motion")
        .text("provider", "kling")
        .text("chosen", "kling-4.5-preview")
        .text("default", "yes");
    let res = b.action().multipart(form).send().await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let review = res.text().await.unwrap();
    let id = hidden(&review, "id");
    assert!(
        b.get("connections")
            .await
            .contains("Choose your first service")
    );
    assert!(
        b.html(&[("action", "apply"), ("id", &id)])
            .await
            .contains("Connection saved")
    );
    assert!(b.get("connections").await.contains("Edit connection"));
    assert!(
        b.get("setup?provider=kling&connection=motion")
            .await
            .contains("Leave blank")
    );
    assert!(b.get("create").await.contains("Duration (seconds)"));
    assert!(
        b.html(&[("action", "check"), ("connection", "motion")])
            .await
            .contains("Provide a service key")
    );
    let fields = [
        ("action", "compose"),
        ("connection", "motion"),
        ("model", "kling-4.5-preview"),
        ("prompt", "A blue ball rolls <script> & stops."),
        ("p.duration", "3"),
        ("p.resolution", "480p"),
    ];
    let review = b.html(&fields).await;
    assert!(review.contains("Approve one request") && !review.contains("<script>"));
    let id = hidden(&review, "id");
    assert_eq!(
        b.post(&[("action", "apply"), ("id", &id)]).await.status(),
        StatusCode::BAD_REQUEST
    );
    let mut fields = fields;
    fields[4].1 = "2";
    assert!(b.html(&fields).await.contains("role=\"alert\""));
    let res = b
        .html(&[
            ("action", "manage"),
            ("connection", "motion"),
            ("change", "disable"),
        ])
        .await;
    let id = hidden(&res, "id");
    assert!(
        b.html(&[("action", "apply"), ("id", &id), ("discard", "yes")])
            .await
            .contains("Nothing was sent")
    );
    edit(&f.0,json!({"action":"save","connection":"cinema","provider":"higgsfield","models":["higgsfield/cinema-studio/4.0"]})).unwrap();
    let studio = b.get("create?connection=cinema").await;
    for label in [
        "Camera, lighting and direction",
        "camera_movement",
        "color_palette",
        "Public HTTPS",
        "4.0",
    ] {
        assert!(
            studio.to_lowercase().contains(&label.to_lowercase()),
            "{label}"
        );
    }
    let broken = multipart::Form::new()
        .text("csrf", b.csrf.clone())
        .text("action", "compose")
        .part(
            "sources",
            multipart::Part::bytes(vec![1, 2, 3])
                .file_name("bad.txt")
                .mime_str("text/plain")
                .unwrap(),
        );
    assert_eq!(
        b.action().multipart(broken).send().await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    b.finish().await;
}

#[tokio::test]
async fn studio_v29_combobox_novalidate_tts_hint_and_etag_304() {
    let f = Fixture::new();
    managed::initialize(&f.0).unwrap();
    edit(
        &f.0,
        json!({
            "action": "save",
            "connection": "google",
            "provider": "google",
            "models": ["gemini-2.5-flash-preview-tts", "gemini-nano-banana-3"],
            "default": true
        }),
    )
    .unwrap();
    let b = Browser::start(&f).await;
    let create_html = b
        .get("create?connection=google&model=gemini-2.5-flash-preview-tts&tab=audio")
        .await;
    for (field, key) in [("connection", "create-conn"), ("model", "create-model")] {
        let marker = format!(r#"data-picker-form="{field}""#);
        let (_, rest) = create_html.split_once(&marker).expect("picker form");
        let (form, _) = rest.split_once("</form>").expect("picker end");
        for part in [
            format!(r#"label for="{key}-select""#),
            format!(r#"data-combo="{key}""#),
            format!(r#"select name="{field}" id="{key}-select" required"#),
            format!(r#"id="{key}-status" aria-live="polite""#),
            format!(r#"data-picker-submit="{key}-select""#),
            r#"type="hidden" name="tab" value="audio""#.to_owned(),
        ] {
            assert!(form.contains(&part), "{field} picker missing {part}");
        }
    }
    assert!(
        create_html.contains("novalidate"),
        "create-compose-form must use novalidate"
    );
    assert!(
        create_html.contains("Spoken script") || create_html.contains("Say cheerfully"),
        "TTS placeholder hint missing"
    );

    let flow_html = b.get("providers/flow").await;
    assert!(flow_html.contains("Latest release") || flow_html.contains("gflow"));

    let css_resp = b.request("studio.css").send().await.unwrap();
    assert_eq!(css_resp.status(), StatusCode::OK);
    let etag = css_resp
        .headers()
        .get(header::ETAG)
        .expect("studio.css missing ETag")
        .to_str()
        .unwrap()
        .to_owned();
    let cc = css_resp
        .headers()
        .get(header::CACHE_CONTROL)
        .expect("studio.css missing Cache-Control")
        .to_str()
        .unwrap()
        .to_owned();
    assert!(cc.contains("immutable"), "Cache-Control={cc}");

    let not_mod = b
        .request("studio.css")
        .header(header::IF_NONE_MATCH, etag)
        .send()
        .await
        .unwrap();
    assert_eq!(not_mod.status(), StatusCode::NOT_MODIFIED);
    b.finish().await;
}
