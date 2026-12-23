//! Cloudflare Workers proxy relay — deploy, connect, health-check, and forward.
//! Adapted from OmniRoute's hardened relay design (MIT): random `x-relay-auth` secret,
//! nonce health check, inline SSRF guard, and raw multipart Service Worker upload.
use crate::{
    cli::http_settings::{atomic_write, config_directory, read_private, settings_lock},
    config::{MAX_CONFIG_BYTES, managed},
    devtools::private_files::Secret,
    error::{NumeraError, Result},
};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use url::Url;
use uuid::Uuid;

pub const CLOUDFLARE_API_BASE: &str = "https://api.cloudflare.com/client/v4";
pub const DEFAULT_WORKER_NAME: &str = "numera-gen-relay";
pub const DEFAULT_TOKEN_ENV: &str = "CLOUDFLARE_API_TOKEN";
pub const COMPATIBILITY_DATE: &str = "2026-03-20";
pub const CHECK_HEADER: &str = "x-numera-relay-check";

pub struct DeployedRelay {
    pub worker_name: String,
    pub relay_url: String,
    pub relay_auth: Secret,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RelayHealth {
    pub status: String,
    pub http_status: Option<u16>,
    pub detail: String,
}

fn bad(message: &str) -> NumeraError {
    NumeraError::new("invalid_configuration", message)
}

fn hex_random(bytes_len: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes_len];
    SystemRandom::new()
        .fill(&mut buf)
        .map_err(|_| NumeraError::runtime())?;
    let mut out = String::with_capacity(bytes_len * 2);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for b in buf {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
    }
    Ok(out)
}

pub fn validate_account_id(value: &str) -> Result<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(bad(
            "Enter a valid Cloudflare account ID (letters, numbers, hyphens, or underscores).",
        ));
    }
    Ok(trimmed)
}

pub fn validate_worker_name(value: &str) -> Result<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(bad(
            "Worker name must be 1-63 lowercase letters, digits, or inner hyphens.",
        ));
    }
    Ok(trimmed)
}

pub fn validate_api_base(value: &str) -> Result<String> {
    let parsed = Url::parse(value.trim()).map_err(|_| bad("Invalid Cloudflare API base URL."))?;
    let loopback = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !matches!(parsed.scheme(), "https" | "http")
        || (parsed.scheme() != "https" && !loopback)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(bad(
            "Cloudflare API base URL must use HTTPS (or loopback HTTP for tests) without credentials.",
        ));
    }
    Ok(value.trim().trim_end_matches('/').to_owned())
}

pub fn validate_relay_url(value: &str) -> Result<String> {
    let parsed =
        Url::parse(value.trim()).map_err(|_| bad("Enter a valid Cloudflare Relay URL."))?;
    let loopback = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !matches!(parsed.scheme(), "https" | "http")
        || (parsed.scheme() != "https" && !loopback)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(bad(
            "Cloudflare Relay URL must use HTTPS (or loopback HTTP for tests) without credentials, query, or fragment.",
        ));
    }
    Ok(value.trim().trim_end_matches('/').to_owned())
}

/// Validates and lowercases a custom domain hostname (bare or `https://hostname/`).
pub fn validate_custom_domain(value: &str) -> Result<String> {
    let raw = value.trim();
    if raw.is_empty() {
        return Err(bad(
            "Enter a custom domain hostname such as relay.example.com.",
        ));
    }
    let without_scheme = if let Some(rest) = raw.strip_prefix("https://") {
        rest.trim_end_matches('/')
    } else if raw.contains("://") {
        return Err(bad(
            "Custom domain must use HTTPS or be a bare hostname like relay.example.com.",
        ));
    } else {
        raw.trim_end_matches('/')
    };
    if without_scheme.is_empty()
        || without_scheme.len() > 253
        || without_scheme.contains(['/', '?', '#', '@', ':', ' ', '\t', '\r', '\n'])
        || without_scheme.contains("..")
        || without_scheme.starts_with('.')
        || without_scheme.ends_with('.')
    {
        return Err(bad(
            "Enter a valid custom domain hostname without paths, ports, queries, or credentials.",
        ));
    }
    let host = without_scheme.to_ascii_lowercase();
    if host == "localhost" || host.parse::<std::net::IpAddr>().is_ok() {
        return Err(bad(
            "Custom domain must be a public DNS hostname, not localhost or an IP address.",
        ));
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2
        || labels.iter().any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(bad(
            "Enter a valid DNS hostname with dot-separated labels (for example relay.example.com).",
        ));
    }
    Ok(host)
}

pub fn validate_zone_id(value: &str) -> Result<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(bad(
            "Enter a valid Cloudflare Zone ID (letters, numbers, hyphens, or underscores).",
        ));
    }
    Ok(trimmed)
}

/// Accepts either a full relay URL (`https://...` or loopback test `http://...`) or a bare hostname.
pub fn normalize_relay_endpoint(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.contains("://") {
        validate_relay_url(trimmed)
    } else {
        Ok(format!("https://{}", validate_custom_domain(trimmed)?))
    }
}

/// Hardened classic Cloudflare Service Worker script matching OmniRoute's relay envelope.
pub fn build_worker_script() -> String {
    r#"// Numera Gen Cloudflare Worker proxy relay — generated at deploy time.
function isPrivateHostname(h) {
  if (!h) return true;
  let host = String(h).trim().toLowerCase().replace(/^\[|\]$/g, "");
  if (host.length > 1 && host.endsWith(".")) host = host.slice(0, -1);
  if (!host) return true;
  if (
    host === "localhost" ||
    host === "0.0.0.0" ||
    host === "127.0.0.1" ||
    host.endsWith(".localhost") ||
    host.endsWith(".local") ||
    host.endsWith(".internal")
  ) return true;
  if (host.startsWith("::")) return true;
  const v4 = host.match(/^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/);
  if (v4) {
    const a = Number(v4[1]);
    const b = Number(v4[2]);
    if (a === 0 || a === 10 || a === 127) return true;
    if (a === 169 && b === 254) return true;
    if (a === 192 && b === 168) return true;
    if (a === 172 && b >= 16 && b <= 31) return true;
    if (a === 100 && b >= 64 && b <= 127) return true;
    return false;
  }
  if (host.includes(":")) {
    if (host.startsWith("fc") || host.startsWith("fd")) return true;
    if (/^fe[89ab]/.test(host)) return true;
    return false;
  }
  return false;
}

function resolveRelayTarget(target, path) {
  const base = new URL(target);
  if (base.protocol !== "http:" && base.protocol !== "https:") return null;
  if (base.username || base.password) return null;
  const rawPath = path || "/";
  if (!rawPath.startsWith("/") || rawPath.startsWith("//")) return null;
  const resolved = new URL(rawPath, base.origin);
  if (resolved.origin !== base.origin) return null;
  return resolved;
}

function timingSafeEqual(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

async function handleRelay(request) {
  const auth = request.headers.get("x-relay-auth");
  const challenge = request.headers.get("x-numera-relay-check");
  const checking = request.method === "GET" && !request.headers.has("x-relay-target") &&
    challenge && /^[a-f0-9-]{36}$/.test(challenge);
  const proof = checking ? { "x-numera-relay-check": challenge, "cache-control": "no-store" } : {};
  if (typeof NUMERA_RELAY_AUTH !== "string" || !NUMERA_RELAY_AUTH || !timingSafeEqual(auth, NUMERA_RELAY_AUTH)) {
    return new Response("Unauthorized", { status: 401, headers: proof });
  }
  if (checking) {
    return new Response(null, { status: 204, headers: proof });
  }
  const target = request.headers.get("x-relay-target");
  if (!target) {
    return new Response("Missing x-relay-target", { status: 400 });
  }
  const relayPath = request.headers.get("x-relay-path") || "/";
  let upstream;
  try {
    upstream = resolveRelayTarget(target, relayPath);
  } catch {
    return new Response("Invalid relay target", { status: 400 });
  }
  if (!upstream || isPrivateHostname(upstream.hostname)) {
    return new Response("Forbidden relay target", { status: 403 });
  }
  const headers = new Headers(request.headers);
  for (const name of ["host", "x-relay-target", "x-relay-path", "x-relay-auth", "x-numera-relay-check"]) {
    headers.delete(name);
  }
  for (const key of Array.from(headers.keys())) {
    if (key.toLowerCase().startsWith("cf-")) headers.delete(key);
  }
  const init = { method: request.method, headers, redirect: "manual" };
  if (request.method !== "GET" && request.method !== "HEAD") {
    init.body = request.body;
  }
  return fetch(upstream.toString(), init);
}

addEventListener("fetch", (event) => {
  event.respondWith(handleRelay(event.request));
});
"#
    .to_owned()
}

/// Raw multipart/form-data payload using `body_part: "index.js"` and `application/javascript`.
pub fn build_worker_upload_request(script: &str, relay_auth: &str) -> (String, Vec<u8>) {
    let boundary = format!("----NumeraCFWorker{}", Uuid::new_v4().simple());
    let metadata = json!({
        "body_part": "index.js",
        "compatibility_date": COMPATIBILITY_DATE,
        "observability": {"enabled": true},
        "bindings": [{
            "type": "secret_text",
            "name": "NUMERA_RELAY_AUTH",
            "text": relay_auth,
        }]
    });
    let mut body = Vec::with_capacity(script.len() + 1024);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"index.js\"; filename=\"index.js\"\r\nContent-Type: application/javascript\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(script.as_bytes());
    body.extend_from_slice(
        format!(
            "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"metadata\"; filename=\"metadata.json\"\r\nContent-Type: application/json\r\n\r\n{}\r\n--{boundary}--\r\n",
            metadata
        )
        .as_bytes(),
    );
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// Builds the three relay forwarding headers from the full target upstream URL.
pub fn build_relay_headers(target_url: &str, relay_auth: &str) -> Result<[(String, String); 3]> {
    if relay_auth.is_empty() || relay_auth.contains(['\r', '\n', '\0']) {
        return Err(bad("Cloudflare Relay authentication secret is invalid."));
    }
    let parsed = Url::parse(target_url).map_err(|_| bad("Invalid upstream URL for relay."))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(bad(
            "Cloudflare Relay only supports HTTP/HTTPS upstream URLs.",
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| bad("Upstream URL is missing a host."))?;
    let target = match parsed.port() {
        Some(port) => format!("{}://{}:{}", parsed.scheme(), host, port),
        None => format!("{}://{}", parsed.scheme(), host),
    };
    let path = match parsed.query() {
        Some(query) => format!("{}?{query}", parsed.path()),
        None => parsed.path().to_owned(),
    };
    Ok([
        ("x-relay-target".to_owned(), target),
        ("x-relay-path".to_owned(), path),
        ("x-relay-auth".to_owned(), relay_auth.to_owned()),
    ])
}

fn sanitize_cf_error(bytes: &[u8]) -> String {
    let candidate = serde_json::from_slice::<Value>(bytes)
        .ok()
        .and_then(|v| v["errors"][0]["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "Cloudflare API rejected the Worker upload.".to_owned());
    let cleaned: String = candidate
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    if cleaned.is_empty() {
        "Cloudflare API rejected the Worker upload.".to_owned()
    } else {
        cleaned
    }
}

async fn resolve_zone_id(
    client: &reqwest::Client,
    base: &str,
    account: &str,
    token: &str,
    hostname: &str,
) -> Result<String> {
    let labels: Vec<&str> = hostname.split('.').collect();
    let max_probes = labels.len().saturating_sub(1).min(6);
    for start in 0..max_probes {
        let candidate = labels[start..].join(".");
        let mut query_url = Url::parse(&format!("{base}/zones"))
            .map_err(|_| bad("Invalid Cloudflare API base URL."))?;
        query_url
            .query_pairs_mut()
            .append_pair("name", &candidate)
            .append_pair("account.id", account);
        let resp = client
            .get(query_url)
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .map_err(|_| {
                NumeraError::new(
                    "network_error",
                    "Could not query Cloudflare zones for the custom domain.",
                )
            })?;
        if !resp.status().is_success() {
            let err_bytes = resp.bytes().await.unwrap_or_default();
            let message = sanitize_cf_error(&err_bytes);
            return Err(NumeraError::new(
                "upstream_error",
                &format!(
                    "Could not look up Cloudflare zone for {hostname}: {message}. Grant Zone:Read permission or pass a Zone ID."
                ),
            ));
        }
        let payload = resp.json::<Value>().await.unwrap_or(Value::Null);
        if let Some(id) = payload["result"][0]["id"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(id.to_owned());
        }
    }
    Err(NumeraError::new(
        "upstream_error",
        &format!(
            "No matching Cloudflare zone found for {hostname} in this account. Grant Zone:Read or provide Zone ID explicitly."
        ),
    ))
}

async fn attach_custom_domain(
    client: &reqwest::Client,
    base: &str,
    account: &str,
    token: &str,
    worker_name: &str,
    hostname: &str,
    zone_id: Option<&str>,
) -> Result<String> {
    let zone = match zone_id.map(str::trim).filter(|z| !z.is_empty()) {
        Some(explicit) => validate_zone_id(explicit)?.to_owned(),
        None => resolve_zone_id(client, base, account, token, hostname).await?,
    };
    let body = json!({
        "hostname": hostname,
        "service": worker_name,
        "zone_id": zone,
        "environment": "production",
        "override_existing_origin": true,
    });
    let resp = client
        .put(format!("{base}/accounts/{account}/workers/domains"))
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|_| {
            NumeraError::new(
                "network_error",
                "Worker deployed, but could not reach Cloudflare to attach the custom domain.",
            )
        })?;
    if !resp.status().is_success() {
        let err_bytes = resp.bytes().await.unwrap_or_default();
        let message = sanitize_cf_error(&err_bytes);
        return Err(NumeraError::new(
            "upstream_error",
            &format!("Cloudflare custom domain attachment failed: {message}"),
        ));
    }
    Ok(format!("https://{hostname}"))
}

pub async fn deploy_worker(
    api_base: &str,
    account_id: &str,
    api_token: &str,
    worker_name: &str,
) -> Result<DeployedRelay> {
    deploy_worker_with_domain(api_base, account_id, api_token, worker_name, None, None).await
}

pub async fn deploy_worker_with_domain(
    api_base: &str,
    account_id: &str,
    api_token: &str,
    worker_name: &str,
    custom_domain: Option<&str>,
    zone_id: Option<&str>,
) -> Result<DeployedRelay> {
    let base = validate_api_base(api_base)?;
    let account = validate_account_id(account_id)?;
    let name = validate_worker_name(worker_name)?;
    let validated_domain = match custom_domain.map(str::trim).filter(|d| !d.is_empty()) {
        Some(domain) => Some(validate_custom_domain(domain)?),
        None => None,
    };
    let validated_zone = match zone_id.map(str::trim).filter(|z| !z.is_empty()) {
        Some(zone) => Some(validate_zone_id(zone)?.to_owned()),
        None => None,
    };
    let token = api_token.trim();
    if token.is_empty() || token.len() > 8192 || token.chars().any(char::is_control) {
        return Err(bad("Provide a valid Cloudflare API token."));
    }
    let relay_auth = hex_random(24)?;
    let script = build_worker_script();
    let (content_type, body) = build_worker_upload_request(&script, &relay_auth);
    let client = crate::http::api::client(Duration::from_secs(30))
        .build()
        .map_err(|_| {
            NumeraError::new("network_error", "Cannot initialize Cloudflare HTTP client.")
        })?;
    let script_url = format!("{base}/accounts/{account}/workers/scripts/{name}");
    let upload = client
        .put(&script_url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", content_type)
        .body(body)
        .send()
        .await
        .map_err(|_| NumeraError::new("network_error", "Could not reach the Cloudflare API."))?;
    if !upload.status().is_success() {
        let err_bytes = upload.bytes().await.unwrap_or_default();
        let message = sanitize_cf_error(&err_bytes);
        return Err(NumeraError::new(
            "upstream_error",
            &format!("Cloudflare Worker upload failed: {message}"),
        ));
    }
    let relay_url = if let Some(hostname) = validated_domain.as_deref() {
        attach_custom_domain(
            &client,
            &base,
            account,
            token,
            name,
            hostname,
            validated_zone.as_deref(),
        )
        .await?
    } else {
        // Enable workers.dev route (non-fatal if already enabled on the account).
        let _ = client
            .post(format!("{script_url}/subdomain"))
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .body(r#"{"enabled":true}"#)
            .send()
            .await;
        let sub_res = client
            .get(format!("{base}/accounts/{account}/workers/subdomain"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .map_err(|_| {
                NumeraError::new(
                    "upstream_error",
                    "Worker deployed, but could not query the workers.dev subdomain.",
                )
            })?;
        if !sub_res.status().is_success() {
            return Err(NumeraError::new(
                "upstream_error",
                "Worker deployed, but failed to read workers.dev subdomain. Enable workers.dev in Cloudflare first.",
            ));
        }
        let sub_json = sub_res.json::<Value>().await.unwrap_or(Value::Null);
        let subdomain = sub_json["result"]["subdomain"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
            .ok_or_else(|| {
                NumeraError::new(
                    "upstream_error",
                    "Worker deployed, but no workers.dev subdomain was returned. Set up workers.dev in Cloudflare first.",
                )
            })?;
        format!("https://{name}.{subdomain}.workers.dev")
    };
    Ok(DeployedRelay {
        worker_name: name.to_owned(),
        relay_url,
        relay_auth: Secret(relay_auth.into_bytes()),
    })
}

pub async fn check_relay(relay_url: &str, relay_auth: &str) -> Result<RelayHealth> {
    let url = normalize_relay_endpoint(relay_url)?;
    if relay_auth.is_empty() || relay_auth.contains(['\r', '\n', '\0']) {
        return Ok(RelayHealth {
            status: "rejected".to_owned(),
            http_status: None,
            detail: "Relay auth secret is empty or invalid.".to_owned(),
        });
    }
    let challenge = Uuid::new_v4().to_string();
    let client = crate::http::api::client(Duration::from_secs(5))
        .build()
        .map_err(|_| NumeraError::new("network_error", "Cannot initialize relay probe client."))?;
    let response = match client
        .get(&url)
        .header("x-relay-auth", relay_auth)
        .header(CHECK_HEADER, &challenge)
        .header("cache-control", "no-store")
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => {
            return Ok(RelayHealth {
                status: "unreachable".to_owned(),
                http_status: None,
                detail: "Relay endpoint could not be reached within 5 seconds.".to_owned(),
            });
        }
    };
    let status = response.status().as_u16();
    let echoed = response
        .headers()
        .get(CHECK_HEADER)
        .and_then(|v| v.to_str().ok())
        == Some(challenge.as_str());
    let (state, detail) = if echoed && status == 204 {
        (
            "accepted",
            "Relay authenticated and responded to nonce probe.",
        )
    } else if echoed && status == 401 {
        ("rejected", "Relay rejected the stored x-relay-auth secret.")
    } else if !echoed {
        (
            "unexpected",
            "Endpoint did not echo the relay probe challenge.",
        )
    } else {
        ("unexpected", "Relay returned an unexpected HTTP status.")
    };
    Ok(RelayHealth {
        status: state.to_owned(),
        http_status: Some(status),
        detail: detail.to_owned(),
    })
}

/// Persists `relay_auth` (DPAPI on Windows, 0600 on Unix) and attaches the relay to `connection_id`.
pub fn save_relay_for_connection(
    root: &Path,
    connection_id: &str,
    relay_url: &str,
    relay_auth: Secret,
) -> Result<Value> {
    let url = normalize_relay_endpoint(relay_url)?;
    let directory = config_directory(root)?;
    let file = directory.join("router.json");
    let _lock = settings_lock(&directory)?;
    let text = read_private(&file, MAX_CONFIG_BYTES)?
        .ok_or_else(|| bad("Initialize config/router.json before attaching a Cloudflare Relay."))?;
    let mut raw: Value = serde_json::from_str(&text)
        .map_err(|_| bad("config/router.json must contain valid JSON."))?;
    let conn = raw["connections"]
        .get(connection_id)
        .cloned()
        .ok_or_else(|| bad("Select an existing connection before attaching a Cloudflare Relay."))?;
    if !conn.is_object() {
        return Err(bad("Selected connection is invalid."));
    }
    let key_path = managed::write_secret(&directory, relay_auth)?;
    let secret_key = if cfg!(windows) {
        "secretDpapiFile"
    } else {
        "secretFile"
    };
    let proxy = json!({
        "type": "cloudflare-relay",
        "url": url,
        secret_key: key_path.to_string_lossy(),
    });
    raw["connections"][connection_id]["proxy"] = proxy;
    let mut encoded = serde_json::to_string_pretty(&raw).map_err(|_| NumeraError::storage())?;
    encoded.push('\n');
    // Validate the resulting full config before committing atomically.
    crate::config::Config::parse(&encoded, &file, &[], &std::collections::HashMap::new())?;
    atomic_write(&directory, &file, &encoded, Some(&text))?;
    Ok(json!({
        "saved": true,
        "connection": connection_id,
        "relay_type": "cloudflare-relay",
        "relay_url": url,
    }))
}

/// Switches the URL/custom domain of an existing Cloudflare Relay without touching its stored secret.
pub fn update_relay_url_for_connection(
    root: &Path,
    connection_id: &str,
    new_endpoint: &str,
) -> Result<Value> {
    let url = normalize_relay_endpoint(new_endpoint)?;
    let directory = config_directory(root)?;
    let file = directory.join("router.json");
    let _lock = settings_lock(&directory)?;
    let text = read_private(&file, MAX_CONFIG_BYTES)?
        .ok_or_else(|| bad("Initialize config/router.json before updating a Cloudflare Relay."))?;
    let mut raw: Value = serde_json::from_str(&text)
        .map_err(|_| bad("config/router.json must contain valid JSON."))?;
    let proxy = raw["connections"]
        .get(connection_id)
        .and_then(|c| c.get("proxy"))
        .ok_or_else(|| bad("Selected connection does not have a Cloudflare Relay configured."))?;
    if proxy["type"].as_str() != Some("cloudflare-relay") {
        return Err(bad("Selected connection does not use a Cloudflare Relay."));
    }
    raw["connections"][connection_id]["proxy"]["url"] = json!(url);
    let mut encoded = serde_json::to_string_pretty(&raw).map_err(|_| NumeraError::storage())?;
    encoded.push('\n');
    crate::config::Config::parse(&encoded, &file, &[], &std::collections::HashMap::new())?;
    atomic_write(&directory, &file, &encoded, Some(&text))?;
    Ok(json!({
        "saved": true,
        "connection": connection_id,
        "relay_type": "cloudflare-relay",
        "relay_url": url,
    }))
}
