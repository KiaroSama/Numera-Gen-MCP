use numera_gen_mcp::{
    cli::relay as cli_relay,
    compat::value::Value,
    config::{self, ConfigReload, managed, resolve_proxy_auth},
    devtools::private_files::Secret,
    logging::Logger,
    mcp::application::Application,
    router::cloudflare_relay as relay,
    runtime_paths::RuntimePaths,
};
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
            .join(format!("numera-cf-domain-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn val(v: serde_json::Value) -> Value {
    Value::from_serde(&v).unwrap()
}

fn seed_managed(root: &std::path::Path, connections: serde_json::Value) -> PathBuf {
    let file = managed::initialize(root).unwrap();
    let mut raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    raw["connections"] = connections;
    fs::write(&file, serde_json::to_string_pretty(&raw).unwrap()).unwrap();
    file
}

fn demo_conn() -> serde_json::Value {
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

async fn read_http(
    sock: &mut tokio::net::TcpStream,
) -> (String, String, HashMap<String, String>, Vec<u8>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = sock.read(&mut chunk).await.unwrap();
        if n == 0 {
            panic!("unexpected EOF reading HTTP headers");
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("").to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = header_end + 4;
    while buf.len() < body_start + content_len {
        let n = sock.read(&mut chunk).await.unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    (method, path, headers, buf[body_start..].to_vec())
}

async fn send_http(
    sock: &mut tokio::net::TcpStream,
    status: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) {
    let mut raw = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\n", body.len());
    for (k, v) in headers {
        raw.push_str(&format!("{k}: {v}\r\n"));
    }
    raw.push_str("connection: close\r\n\r\n");
    sock.write_all(raw.as_bytes()).await.unwrap();
    sock.write_all(body).await.unwrap();
}

#[test]
fn custom_domain_and_zone_validators_normalize_and_reject_unsafe_inputs() {
    assert_eq!(
        relay::validate_custom_domain("Relay.Example.COM").unwrap(),
        "relay.example.com"
    );
    assert_eq!(
        relay::validate_custom_domain("https://api.relay.example.com/").unwrap(),
        "api.relay.example.com"
    );
    assert_eq!(
        relay::normalize_relay_endpoint("relay.example.com").unwrap(),
        "https://relay.example.com"
    );
    assert_eq!(
        relay::normalize_relay_endpoint("https://custom.example.org/").unwrap(),
        "https://custom.example.org"
    );
    assert_eq!(
        relay::normalize_relay_endpoint("http://127.0.0.1:18080").unwrap(),
        "http://127.0.0.1:18080"
    );
    for bad_domain in [
        "",
        "http://relay.example.com",
        "ftp://relay.example.com",
        "relay.example.com/path",
        "relay.example.com:8443",
        "relay.example.com?x=1",
        "user@relay.example.com",
        "localhost",
        "127.0.0.1",
        "::1",
        "singlelabel",
        "-bad.example.com",
        "bad-.example.com",
        "relay..example.com",
        ".relay.example.com",
        "relay.example.com.",
        "bad host.example.com",
    ] {
        assert!(
            relay::validate_custom_domain(bad_domain).is_err(),
            "expected reject for {bad_domain}"
        );
    }
    assert_eq!(
        relay::validate_zone_id("zone_123-abc").unwrap(),
        "zone_123-abc"
    );
    for bad_zone in ["", "zone with space", "zone/123", &"a".repeat(65)] {
        assert!(relay::validate_zone_id(bad_zone).is_err());
    }
}

#[tokio::test]
async fn deploy_worker_with_custom_domain_auto_resolves_zone_and_attaches() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut seen = Vec::new();
        for _ in 0..4 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (method, path, _, body) = read_http(&mut sock).await;
            let body_str = String::from_utf8_lossy(&body).to_string();
            let resp = if method == "PUT" && path.contains("/workers/scripts/") {
                r#"{"success":true}"#
            } else if method == "GET" && path.starts_with("/zones?name=relay.example.com") {
                r#"{"success":true,"result":[]}"#
            } else if method == "GET" && path.starts_with("/zones?name=example.com") {
                r#"{"success":true,"result":[{"id":"zone-apex-42"}]}"#
            } else if method == "PUT" && path == "/accounts/acct123456/workers/domains" {
                let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap();
                assert_eq!(parsed["hostname"], "relay.example.com");
                assert_eq!(parsed["service"], "my-relay");
                assert_eq!(parsed["zone_id"], "zone-apex-42");
                assert_eq!(parsed["override_existing_origin"], true);
                r#"{"success":true,"result":{"hostname":"relay.example.com"}}"#
            } else {
                panic!("unexpected request: {method} {path}");
            };
            seen.push((method, path));
            send_http(
                &mut sock,
                "200 OK",
                &[("content-type", "application/json")],
                resp.as_bytes(),
            )
            .await;
        }
        seen
    });
    let deployed = relay::deploy_worker_with_domain(
        &base,
        "acct123456",
        "cf-token-ok",
        "my-relay",
        Some("Relay.Example.COM"),
        None,
    )
    .await
    .unwrap();
    assert_eq!(deployed.relay_url, "https://relay.example.com");
    assert_eq!(server.await.unwrap().len(), 4);
}

#[tokio::test]
async fn deploy_worker_with_explicit_zone_and_error_branches() {
    // Validation fails before network call
    assert!(
        relay::deploy_worker_with_domain(
            "http://127.0.0.1:9",
            "acct123456",
            "tok",
            "w",
            Some("http://bad.example.com"),
            None,
        )
        .await
        .is_err()
    );
    assert!(
        relay::deploy_worker_with_domain(
            "http://127.0.0.1:9",
            "acct123456",
            "tok",
            "w",
            Some("relay.example.com"),
            Some("bad/zone"),
        )
        .await
        .is_err()
    );

    // Explicit zone skips GET /zones
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        for expected_put in ["/workers/scripts/", "/workers/domains"] {
            let (mut sock, _) = listener.accept().await.unwrap();
            let (method, path, _, _) = read_http(&mut sock).await;
            assert_eq!(method, "PUT");
            assert!(path.contains(expected_put), "got {path}");
            send_http(
                &mut sock,
                "200 OK",
                &[("content-type", "application/json")],
                br#"{"success":true}"#,
            )
            .await;
        }
        // Error mode: zone lookup 403
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "200 OK",
            &[("content-type", "application/json")],
            br#"{"success":true}"#,
        )
        .await;
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "403 Forbidden",
            &[("content-type", "application/json")],
            br#"{"errors":[{"message":"Missing Zone:Read"}]}"#,
        )
        .await;
        // Error mode: domain attach 409
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "200 OK",
            &[("content-type", "application/json")],
            br#"{"success":true}"#,
        )
        .await;
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "409 Conflict",
            &[("content-type", "application/json")],
            br#"{"errors":[{"message":"Domain already assigned"}]}"#,
        )
        .await;
        // Error mode: no matching zone found
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "200 OK",
            &[("content-type", "application/json")],
            br#"{"success":true}"#,
        )
        .await;
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_http(&mut sock).await;
        send_http(
            &mut sock,
            "200 OK",
            &[("content-type", "application/json")],
            br#"{"success":true,"result":[]}"#,
        )
        .await;
    });

    let ok = relay::deploy_worker_with_domain(
        &base,
        "acct123456",
        "tok",
        "w",
        Some("relay.example.com"),
        Some("explicit-zone-1"),
    )
    .await
    .unwrap();
    assert_eq!(ok.relay_url, "https://relay.example.com");

    let e_zone_403 = relay::deploy_worker_with_domain(
        &base,
        "acct123456",
        "tok",
        "w",
        Some("relay.example.com"),
        None,
    )
    .await
    .err()
    .unwrap();
    assert!(e_zone_403.message.contains("Zone:Read"));

    let e_attach = relay::deploy_worker_with_domain(
        &base,
        "acct123456",
        "tok",
        "w",
        Some("relay.example.com"),
        Some("z1"),
    )
    .await
    .err()
    .unwrap();
    assert!(e_attach.message.contains("Domain already assigned"));

    let e_no_zone = relay::deploy_worker_with_domain(
        &base,
        "acct123456",
        "tok",
        "w",
        Some("example.com"),
        None,
    )
    .await
    .err()
    .unwrap();
    assert!(e_no_zone.message.contains("No matching Cloudflare zone"));
    server.await.unwrap();
}

#[tokio::test]
async fn update_relay_url_preserves_secret_across_router_cli_and_mcp() {
    let temp = TempDir::new("switch");
    let rt = RuntimePaths::new(&temp.0).unwrap();
    let cfg_file = seed_managed(&temp.0, demo_conn());
    let env = HashMap::from([("CLOUDFLARE_API_TOKEN".to_owned(), "cf-tok".to_owned())]);

    // Rejects non-relay connection and missing connection
    assert!(relay::update_relay_url_for_connection(&temp.0, "demo", "relay.example.com").is_err());
    assert!(
        relay::update_relay_url_for_connection(&temp.0, "missing", "relay.example.com").is_err()
    );

    // Save initial relay secret, then swap domain preserving the stored secret
    relay::save_relay_for_connection(
        &temp.0,
        "demo",
        "https://old.example.workers.dev",
        Secret(b"keep-me-secret".to_vec()),
    )
    .unwrap();
    let swapped =
        relay::update_relay_url_for_connection(&temp.0, "demo", "Relay.MyDomain.com").unwrap();
    assert_eq!(swapped["relay_url"], "https://relay.mydomain.com");
    let cfg = config::load_config(&[], &env, &temp.0).unwrap();
    let (_, conn) = cfg.select(Some("demo")).unwrap();
    assert_eq!(
        resolve_proxy_auth(&conn, &env).unwrap().as_deref(),
        Some("keep-me-secret")
    );

    // CLI deploy --custom-domain + set-domain
    assert!(
        cli_relay::run(
            &["set-domain".into(), "--connection=demo".into()],
            &temp.0,
            &env,
            &rt
        )
        .await
        .is_err()
    );
    let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let probe_url = format!("http://{}", probe.local_addr().unwrap());
    let probe_task = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut s, _) = probe.accept().await.unwrap();
            let (_, _, h, _) = read_http(&mut s).await;
            let ch = h.get(relay::CHECK_HEADER).cloned().unwrap_or_default();
            send_http(&mut s, "204 No Content", &[(relay::CHECK_HEADER, &ch)], &[]).await;
        }
    });
    let cli_set = cli_relay::run(
        &[
            "set-domain".into(),
            "--connection=demo".into(),
            format!("--domain={probe_url}"),
        ],
        &temp.0,
        &env,
        &rt,
    )
    .await
    .unwrap();
    assert_eq!(cli_set["health"]["status"], "accepted");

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
    let cancel = CancellationToken::new();
    assert!(
        app.call(
            "configure_connection",
            val(json!({"change":{"action":"update_cloudflare_relay_domain","connection":"demo"}})),
            &cancel,
        )
        .await
        .is_err()
    );
    let mcp_set = app
        .call(
            "configure_connection",
            val(json!({"change":{"action":"update_cloudflare_relay_domain","connection":"demo","custom_domain":probe_url}})),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(mcp_set["health"]["status"], val(json!("accepted")));
    probe_task.await.unwrap();
}
