use numera_gen_mcp::{
    cli::relay as cli_relay,
    compat::value::Value,
    config::{self, ConfigReload, managed, resolve_proxy_auth},
    devtools::private_files::Secret,
    http::api::{self, Body, Operation},
    logging::Logger,
    mcp::application::Application,
    router::cloudflare_relay as relay,
    runtime_paths::RuntimePaths,
};
use reqwest::Method;
use serde_json::json;
use std::{collections::HashMap, fs, path::PathBuf, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

struct TempDir(PathBuf);
impl TempDir {
    fn new(label: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".ci-work")
            .join("cf-relay-tmp")
            .join(format!("numera-cf-relay-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn read_http(
    socket: &mut tokio::net::TcpStream,
) -> (String, String, HashMap<String, String>, Vec<u8>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = socket.read(&mut tmp).await.unwrap();
        if n == 0 {
            break buf.len();
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let first = lines
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>();
    let method = first.first().copied().unwrap_or("").to_owned();
    let path = first.get(1).copied().unwrap_or("").to_owned();
    let mut headers = HashMap::new();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "content-length" {
                content_len = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }
    let body_start = (header_end + 4).min(buf.len());
    while buf.len() - body_start < content_len {
        let n = socket.read(&mut tmp).await.unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[body_start..].to_vec();
    (method, path, headers, body)
}

async fn send_http(
    socket: &mut tokio::net::TcpStream,
    status: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) {
    let mut raw = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        raw.push_str(&format!("{k}: {v}\r\n"));
    }
    raw.push_str("\r\n");
    socket.write_all(raw.as_bytes()).await.unwrap();
    socket.write_all(body).await.unwrap();
    let _ = socket.shutdown().await;
}

#[test]
fn worker_script_and_multipart_upload_match_hardened_relay_contract() {
    let script = relay::build_worker_script();
    assert!(script.contains("NUMERA_RELAY_AUTH"));
    assert!(script.contains("x-numera-relay-check"));
    assert!(script.contains("isPrivateHostname"));
    assert!(script.contains("resolveRelayTarget"));
    assert!(script.contains("timingSafeEqual"));
    assert!(script.contains("169"));
    assert!(script.contains("cf-"));

    let (ct, body) = relay::build_worker_upload_request(&script, "deadbeef");
    assert!(ct.starts_with("multipart/form-data; boundary=----NumeraCFWorker"));
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("name=\"index.js\"; filename=\"index.js\""));
    assert!(text.contains("Content-Type: application/javascript"));
    assert!(text.contains("\"body_part\":\"index.js\""));
    assert!(text.contains("\"name\":\"NUMERA_RELAY_AUTH\""));
    assert!(text.contains("\"text\":\"deadbeef\""));
}

#[test]
fn validators_and_relay_headers_reject_unsafe_inputs() {
    assert_eq!(
        relay::validate_account_id("abc_123-def").unwrap(),
        "abc_123-def"
    );
    assert!(relay::validate_account_id("").is_err());
    assert!(relay::validate_account_id("bad/id").is_err());

    assert_eq!(
        relay::validate_worker_name("numera-gen-relay").unwrap(),
        "numera-gen-relay"
    );
    assert!(relay::validate_worker_name("-leading").is_err());
    assert!(relay::validate_worker_name("UPPER").is_err());

    assert_eq!(
        relay::validate_relay_url("https://relay.example.workers.dev/").unwrap(),
        "https://relay.example.workers.dev"
    );
    assert!(relay::validate_relay_url("http://remote.example/").is_err());
    assert!(relay::validate_relay_url("https://user:pass@relay.example.workers.dev").is_err());
    assert!(relay::validate_relay_url("https://relay.example.workers.dev?a=1").is_err());

    assert!(relay::validate_api_base("http://evil.example").is_err());
    assert!(relay::validate_api_base("http://127.0.0.1:8080/").is_ok());

    let headers =
        relay::build_relay_headers("https://api.openai.com/v1/images/generations?foo=1", "tok")
            .unwrap();
    assert_eq!(
        headers[0],
        ("x-relay-target".into(), "https://api.openai.com".into())
    );
    assert_eq!(
        headers[1],
        ("x-relay-path".into(), "/v1/images/generations?foo=1".into())
    );
    assert_eq!(headers[2], ("x-relay-auth".into(), "tok".into()));
    assert!(relay::build_relay_headers("ftp://example.com/x", "tok").is_err());
    assert!(relay::build_relay_headers("https://example.com/x", "bad\ntok").is_err());
}

#[tokio::test]
async fn deploy_worker_executes_upload_enable_and_subdomain_lookup() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut seen = Vec::new();
        for _ in 0..3 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (method, path, headers, body) = read_http(&mut sock).await;
            seen.push((
                method.clone(),
                path.clone(),
                headers.get("authorization").cloned(),
            ));
            if method == "PUT" {
                assert!(String::from_utf8_lossy(&body).contains("NUMERA_RELAY_AUTH"));
                send_http(
                    &mut sock,
                    "200 OK",
                    &[("content-type", "application/json")],
                    br#"{"success":true}"#,
                )
                .await;
            } else if method == "POST" {
                send_http(
                    &mut sock,
                    "200 OK",
                    &[("content-type", "application/json")],
                    br#"{"success":true}"#,
                )
                .await;
            } else {
                send_http(
                    &mut sock,
                    "200 OK",
                    &[("content-type", "application/json")],
                    br#"{"success":true,"result":{"subdomain":"kiaro"}}"#,
                )
                .await;
            }
        }
        seen
    });
    let base = format!("http://{addr}");
    let deployed = relay::deploy_worker(&base, "acct123", "cf-tok-secret", "numera-gen-relay")
        .await
        .unwrap();
    assert_eq!(deployed.worker_name, "numera-gen-relay");
    assert_eq!(
        deployed.relay_url,
        "https://numera-gen-relay.kiaro.workers.dev"
    );
    assert_eq!(deployed.relay_auth.0.len(), 48);
    let seen = server.await.unwrap();
    assert_eq!(seen[0].0, "PUT");
    assert_eq!(
        seen[0].1,
        "/accounts/acct123/workers/scripts/numera-gen-relay"
    );
    assert_eq!(seen[0].2.as_deref(), Some("Bearer cf-tok-secret"));
    assert_eq!(seen[1].0, "POST");
    assert_eq!(seen[2].0, "GET");

    // Negative path: Cloudflare rejects upload with sanitized error message.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "403 Forbidden",
            &[("content-type", "application/json")],
            br#"{"errors":[{"message":"Authentication error"}]}"#,
        )
        .await;
    });
    let err = relay::deploy_worker(
        &format!("http://{addr}"),
        "acct123",
        "bad-tok",
        "numera-gen-relay",
    )
    .await
    .err()
    .unwrap();
    assert!(err.message.contains("Authentication error"));
    assert!(!err.message.contains("bad-tok"));
}

#[tokio::test]
async fn check_relay_classifies_accepted_rejected_unexpected_and_unreachable() {
    for (status, echo, expected) in [
        ("204 No Content", true, "accepted"),
        ("401 Unauthorized", true, "rejected"),
        ("204 No Content", false, "unexpected"),
        ("500 Internal Server Error", true, "unexpected"),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (_m, _p, headers, _b) = read_http(&mut sock).await;
            let nonce = headers
                .get(relay::CHECK_HEADER)
                .cloned()
                .unwrap_or_default();
            if echo {
                send_http(&mut sock, status, &[(relay::CHECK_HEADER, &nonce)], b"").await;
            } else {
                send_http(&mut sock, status, &[], b"").await;
            }
        });
        let health = relay::check_relay(&format!("http://{addr}"), "secret-hex")
            .await
            .unwrap();
        assert_eq!(health.status, expected, "case {status} echo={echo}");
    }
    let bad = relay::check_relay("http://127.0.0.1:1", "").await.unwrap();
    assert_eq!(bad.status, "rejected");
}

#[tokio::test]
async fn http_transport_forwards_through_cloudflare_relay_with_saved_secret() {
    let temp = TempDir::new("forward");
    let cfg_dir = temp.0.join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let relay_url = format!("http://{addr}");
    let router = json!({
        "schemaVersion": 1,
        "defaultConnection": "demo",
        "outputDir": temp.0.join("outputs"),
        "stateDir": temp.0.join("state"),
        "logging": {"directory": temp.0.join("logs")},
        "connections": {
            "demo": {
                "adapter": "openai-images",
                "baseUrl": "https://api.openai.com/v1",
                "auth": {"type": "bearer", "origin": "https://api.openai.com", "secretEnv": "TEST_API_KEY"},
                "defaultModel": "gpt-image-2",
                "configuredModels": [{"id": "gpt-image-2", "name": "GPT Image 2"}]
            }
        }
    });
    fs::write(
        cfg_dir.join("router.json"),
        serde_json::to_string_pretty(&router).unwrap(),
    )
    .unwrap();
    let saved = relay::save_relay_for_connection(
        &temp.0,
        "demo",
        &relay_url,
        Secret(b"relay-tok-42".to_vec()),
    )
    .unwrap();
    assert_eq!(saved["saved"], true);
    assert_eq!(saved["relay_type"], "cloudflare-relay");

    let text = fs::read_to_string(cfg_dir.join("router.json")).unwrap();
    let parsed =
        config::Config::parse(&text, &cfg_dir.join("router.json"), &[], &HashMap::new()).unwrap();
    let (_, conn) = parsed.select(Some("demo")).unwrap();
    let resolved = resolve_proxy_auth(&conn, &HashMap::new()).unwrap();
    assert_eq!(resolved.as_deref(), Some("relay-tok-42"));

    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let (method, _path, headers, _body) = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "200 OK",
            &[("content-type", "application/json")],
            br#"{"data":[]}"#,
        )
        .await;
        (method, headers)
    });
    let res = api::json_with_proxy(
        &conn,
        &HashMap::new(),
        resolved.as_deref(),
        Operation {
            operation: "models",
            prefix: "/v1",
            method: Method::GET,
            body: Body::Empty,
            query: None,
        },
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(res["data"], Value::Array(vec![]));
    let (method, headers) = server.await.unwrap();
    assert_eq!(method, "GET");
    assert_eq!(
        headers.get("x-relay-target").map(String::as_str),
        Some("https://api.openai.com")
    );
    assert_eq!(
        headers.get("x-relay-path").map(String::as_str),
        Some("/v1/models")
    );
    assert_eq!(
        headers.get("x-relay-auth").map(String::as_str),
        Some("relay-tok-42")
    );
}

fn seed_managed(root: &std::path::Path, connections: serde_json::Value) -> PathBuf {
    let file = managed::initialize(root).unwrap();
    let mut raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    raw["connections"] = connections;
    fs::write(&file, serde_json::to_string_pretty(&raw).unwrap()).unwrap();
    file
}

fn demo_connection() -> serde_json::Value {
    json!({
        "demo": {
            "adapter": "openai-images",
            "baseUrl": "https://api.openai.com/v1",
            "auth": {"type": "bearer", "origin": "https://api.openai.com", "secretEnv": "TEST_API_KEY"},
            "defaultModel": "gpt-image-2",
            "configuredModels": [{"id": "gpt-image-2", "name": "GPT Image 2"}]
        }
    })
}

async fn mock_cf_api(mode: &'static str) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let max_reqs = match mode {
            "upload_403" | "upload_blank" => 1,
            _ => 3,
        };
        for _ in 0..max_reqs {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (method, path, _, _) = read_http(&mut sock).await;
            let (status, body) = match mode {
                "upload_403" => (
                    "403 Forbidden",
                    r#"{"success":false,"errors":[{"message":"Token lacks Workers permission"}]}"#,
                ),
                "upload_blank" => ("500 Internal Server Error", "not-json"),
                "sub_500" if method == "GET" && path.ends_with("/subdomain") => {
                    ("500 Internal Server Error", "{}")
                }
                "sub_missing" if method == "GET" && path.ends_with("/subdomain") => {
                    ("200 OK", r#"{"success":true,"result":{}}"#)
                }
                _ if method == "GET" && path.ends_with("/subdomain") => (
                    "200 OK",
                    r#"{"success":true,"result":{"subdomain":"team-ok"}}"#,
                ),
                _ => ("200 OK", r#"{"success":true}"#),
            };
            send_http(
                &mut sock,
                status,
                &[("content-type", "application/json")],
                body.as_bytes(),
            )
            .await;
        }
    });
    (base, task)
}

fn val(v: serde_json::Value) -> Value {
    Value::from_serde(&v).unwrap()
}

#[tokio::test]
async fn deploy_save_and_check_error_branches() {
    assert!(
        relay::deploy_worker("http://127.0.0.1:9", "acct123456", "", "my-relay")
            .await
            .is_err()
    );
    assert!(
        relay::deploy_worker("http://127.0.0.1:9", "acct123456", "tok\nbad", "my-relay")
            .await
            .is_err()
    );
    for mode in ["upload_403", "upload_blank", "sub_500", "sub_missing"] {
        let (base, task) = mock_cf_api(mode).await;
        let err = relay::deploy_worker(&base, "acct123456", "tok-valid", "my-relay")
            .await
            .err()
            .unwrap();
        if mode == "upload_403" {
            assert!(err.message.contains("Workers permission"));
        }
        task.await.unwrap();
    }

    let empty = TempDir::new("save-empty");
    assert!(
        relay::save_relay_for_connection(
            &empty.0,
            "demo",
            "https://r.example.workers.dev",
            Secret(b"sec".to_vec()),
        )
        .is_err()
    );
    seed_managed(&empty.0, json!({"bad": "not-an-object"}));
    assert!(
        relay::save_relay_for_connection(
            &empty.0,
            "missing",
            "https://r.example.workers.dev",
            Secret(b"sec".to_vec()),
        )
        .is_err()
    );
    assert!(
        relay::save_relay_for_connection(
            &empty.0,
            "bad",
            "https://r.example.workers.dev",
            Secret(b"sec".to_vec()),
        )
        .is_err()
    );

    let rejected = relay::check_relay("https://r.example.workers.dev", "")
        .await
        .unwrap();
    assert_eq!(rejected.status, "rejected");

    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed_url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let unreachable = relay::check_relay(&closed_url, "sec-1").await.unwrap();
    assert_eq!(unreachable.status, "unreachable");
}

#[test]
fn credentials_and_validation_cover_all_proxy_secret_sources() {
    let env = HashMap::from([("PROXY_TOK".to_owned(), "env-secret-1".to_owned())]);
    assert_eq!(resolve_proxy_auth(&val(json!({})), &env).unwrap(), None);
    let url_only = val(json!({"proxy":{"url":"https://r.workers.dev"}}));
    assert_eq!(resolve_proxy_auth(&url_only, &env).unwrap(), None);
    let from_env = val(json!({"proxy":{"secretEnv":"PROXY_TOK"}}));
    assert_eq!(
        resolve_proxy_auth(&from_env, &env).unwrap().as_deref(),
        Some("env-secret-1")
    );

    let temp = TempDir::new("creds");
    let key_file = temp.0.join("proxy.key");
    let key_str = key_file.to_string_lossy().into_owned();
    for bad in [
        json!({"proxy":{"secretEnv":""}}),
        json!({"proxy":{"secretEnv":"MISSING_TOK"}}),
        json!({"proxy":{"secretFile":""}}),
        json!({"proxy":{"secretFile":"relative.key"}}),
        json!({"proxy":{"secretFile":key_str}}),
        json!({"proxy":{"secretDpapiFile":""}}),
        json!({"proxy":{"secretDpapiFile":"rel.dpapi"}}),
    ] {
        assert!(resolve_proxy_auth(&val(bad), &env).is_err());
    }
    fs::write(&key_file, "file-secret-2\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&key_file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let _ = resolve_proxy_auth(&val(json!({"proxy":{"secretFile":key_str}})), &env);
    assert!(resolve_proxy_auth(&val(json!({"proxy":{"secretDpapiFile":key_str}})), &env).is_err());

    let cfg_path = temp.0.join("router.json");
    let make = |proxy: serde_json::Value| {
        serde_json::to_string(&json!({
            "schemaVersion":1,
            "defaultConnection":"demo",
            "stateDir":temp.0.join("state").to_string_lossy(),
            "outputDir":temp.0.join("outputs").to_string_lossy(),
            "logging":{"level":"ERROR","directory":temp.0.join("logs").to_string_lossy()},
            "connections":{"demo":{
                "adapter":"openai-images","baseUrl":"https://api.openai.com/v1",
                "auth":{"type":"bearer","origin":"https://api.openai.com","secretEnv":"TEST_API_KEY"},
                "defaultModel":"gpt-image-2","configuredModels":[{"id":"gpt-image-2","name":"GPT Image 2"}],
                "proxy":proxy
            }}
        })).unwrap()
    };
    for bad_proxy in [
        json!({"type":"cloudflare-relay","url":"http://relay.example.com","secretEnv":"PROXY_TOK"}),
        json!({"type":"cloudflare-relay","url":"https://r.example.workers.dev"}),
        json!({"type":"cloudflare-relay","url":"https://r.example.workers.dev","secretEnv":"A","secretFile":"B"}),
        json!({"type":"http","url":"http://127.0.0.1:8080","secretEnv":"A","secretFile":"B"}),
    ] {
        assert!(config::Config::parse(&make(bad_proxy), &cfg_path, &[], &env).is_err());
    }
    let ok =
        json!({"type":"cloudflare-relay","url":"http://127.0.0.1:8080","secretEnv":"PROXY_TOK"});
    assert!(config::Config::parse(&make(ok), &cfg_path, &[], &env).is_ok());
}

#[tokio::test]
async fn cli_and_mcp_relay_actions_cover_happy_and_error_paths() {
    let temp = TempDir::new("cli-mcp");
    let rt = RuntimePaths::new(&temp.0).unwrap();
    let cfg_file = seed_managed(&temp.0, demo_connection());
    let env = HashMap::from([("CLOUDFLARE_API_TOKEN".to_owned(), "cf-tok-test".to_owned())]);

    // CLI error branches
    assert!(cli_relay::run(&[], &temp.0, &env, &rt).await.is_err());
    assert!(
        cli_relay::run(
            &["unknown".into(), "--connection=demo".into()],
            &temp.0,
            &env,
            &rt
        )
        .await
        .is_err()
    );
    assert!(
        cli_relay::run(&["deploy".into()], &temp.0, &env, &rt)
            .await
            .is_err()
    );
    assert!(
        cli_relay::run(
            &["deploy".into(), "--connection".into(), "demo".into()],
            &temp.0,
            &env,
            &rt
        )
        .await
        .is_err()
    );
    assert!(
        cli_relay::run(
            &[
                "deploy".into(),
                "--connection=demo".into(),
                "--account-id=acct123456".into()
            ],
            &temp.0,
            &HashMap::new(),
            &rt
        )
        .await
        .is_err()
    );
    assert!(
        cli_relay::run(
            &["check".into(), "--connection=demo".into()],
            &temp.0,
            &env,
            &rt
        )
        .await
        .is_err()
    );

    // CLI deploy happy path
    let (cf_base, cf_task) = mock_cf_api("ok").await;
    let dep = cli_relay::run(
        &[
            "deploy".into(),
            "--connection".into(),
            "demo".into(),
            "--account-id=acct123456".into(),
            format!("--api-base={cf_base}"),
        ],
        &temp.0,
        &env,
        &rt,
    )
    .await
    .unwrap();
    assert_eq!(dep["deployed"], true);
    cf_task.await.unwrap();

    // Attach loopback relay and verify CLI + MCP check
    let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let probe_url = format!("http://{}", probe.local_addr().unwrap());
    let probe_task = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut s, _) = probe.accept().await.unwrap();
            let (_, _, headers, _) = read_http(&mut s).await;
            let ch = headers
                .get(relay::CHECK_HEADER)
                .cloned()
                .unwrap_or_default();
            send_http(&mut s, "204 No Content", &[(relay::CHECK_HEADER, &ch)], &[]).await;
        }
    });
    relay::save_relay_for_connection(&temp.0, "demo", &probe_url, Secret(b"chk-sec".to_vec()))
        .unwrap();
    let chk = cli_relay::run(
        &["check".into(), "--connection=demo".into()],
        &temp.0,
        &env,
        &rt,
    )
    .await
    .unwrap();
    assert_eq!(chk["health"]["status"], "accepted");

    let cfg = config::load_config(&[], &env, &temp.0).unwrap();
    let reload = ConfigReload::new(cfg.clone(), cfg_file, vec![], env.clone());
    let app = Application::new(
        cfg,
        Some(reload),
        Arc::new(Logger::new(&temp.0.join("logs"), "ERROR")),
        rt,
        env,
        CancellationToken::new(),
    )
    .unwrap();
    let mcp_chk = app
        .call(
            "configure_connection",
            val(json!({"change":{"action":"check_cloudflare_relay","connection":"demo"}})),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_chk["health"]["status"], val(json!("accepted")));
    probe_task.await.unwrap();

    // MCP deploy error + happy branches
    assert!(
        app.call(
            "configure_connection",
            val(json!({"change":{"action":"deploy_cloudflare_relay"}})),
            &CancellationToken::new(),
        )
        .await
        .is_err()
    );
    assert!(
        app.call(
            "configure_connection",
            val(json!({"change":{"action":"deploy_cloudflare_relay","connection":"demo","account_id":"acct123456","token_env":"MISSING_CF"}})),
            &CancellationToken::new(),
        )
        .await
        .is_err()
    );
    let (cf_base2, cf_task2) = mock_cf_api("ok").await;
    let mcp_dep = app
        .call(
            "configure_connection",
            val(json!({"change":{"action":"deploy_cloudflare_relay","connection":"demo","account_id":"acct123456","api_base":cf_base2}})),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_dep["deployed"], val(json!(true)));
    cf_task2.await.unwrap();
}
