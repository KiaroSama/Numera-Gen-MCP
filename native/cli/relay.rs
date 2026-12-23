//! CLI handler for `Numera-Gen cloudflare-relay deploy | check`.
use crate::{
    config::{self},
    error::{NumeraError, Result},
    router::cloudflare_relay as relay,
    runtime_paths::RuntimePaths,
};
use serde_json::json;
use std::{collections::HashMap, path::Path};

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            return args.get(i + 1).map(String::as_str);
        }
        if let Some(val) = args[i].strip_prefix(&format!("{name}=")) {
            return Some(val);
        }
        i += 1;
    }
    None
}

fn bad(message: &str) -> NumeraError {
    NumeraError::new("invalid_input", message)
}

pub async fn run(
    args: &[String],
    root: &Path,
    env: &HashMap<String, String>,
    _runtime: &RuntimePaths,
) -> Result<serde_json::Value> {
    let action = args
        .first()
        .map(String::as_str)
        .ok_or_else(|| bad("Use cloudflare-relay deploy, set-domain, or check."))?;
    let connection = flag(args, "--connection")
        .ok_or_else(|| bad("Pass --connection <ID> to cloudflare-relay."))?;
    match action {
        "deploy" => {
            let account_id = flag(args, "--account-id")
                .ok_or_else(|| bad("Pass --account-id <ID> to cloudflare-relay deploy."))?;
            let worker_name = flag(args, "--worker-name").unwrap_or(relay::DEFAULT_WORKER_NAME);
            let custom_domain = flag(args, "--custom-domain");
            let zone_id = flag(args, "--zone-id");
            let token_env = flag(args, "--token-env").unwrap_or(relay::DEFAULT_TOKEN_ENV);
            let api_base = flag(args, "--api-base").unwrap_or(relay::CLOUDFLARE_API_BASE);
            let token = env.get(token_env).map(String::as_str).ok_or_else(|| {
                NumeraError::new(
                    "missing_credentials",
                    &format!("Set {token_env} in the environment before running deploy."),
                )
            })?;
            let deployed = relay::deploy_worker_with_domain(
                api_base,
                account_id,
                token,
                worker_name,
                custom_domain,
                zone_id,
            )
            .await?;
            let probe_auth = String::from_utf8(deployed.relay_auth.0.clone())
                .map_err(|_| NumeraError::runtime())?;
            let saved = relay::save_relay_for_connection(
                root,
                connection,
                &deployed.relay_url,
                deployed.relay_auth,
            )?;
            let health = relay::check_relay(&deployed.relay_url, &probe_auth).await?;
            Ok(json!({
                "deployed": true,
                "worker_name": deployed.worker_name,
                "saved": saved,
                "health": health,
            }))
        }
        "set-domain" => {
            let endpoint = flag(args, "--domain")
                .or_else(|| flag(args, "--relay-url"))
                .ok_or_else(|| {
                    bad("Pass --domain <hostname-or-url> to cloudflare-relay set-domain.")
                })?;
            let saved = relay::update_relay_url_for_connection(root, connection, endpoint)?;
            let relay_url = saved["relay_url"].as_str().unwrap_or(endpoint);
            let cfg_args: Vec<String> = flag(args, "--config")
                .map(|path| vec!["--config".to_owned(), path.to_owned()])
                .unwrap_or_default();
            let cfg = config::load_config(&cfg_args, env, root)?;
            let (_, conn) = cfg.select(Some(connection))?;
            let auth = config::resolve_proxy_auth(&conn, env)?.ok_or_else(|| {
                NumeraError::new(
                    "missing_credentials",
                    "Cloudflare Relay auth secret is missing.",
                )
            })?;
            let health = relay::check_relay(relay_url, &auth).await?;
            Ok(json!({
                "saved": saved,
                "health": health,
            }))
        }
        "check" => {
            let cfg_args: Vec<String> = flag(args, "--config")
                .map(|path| vec!["--config".to_owned(), path.to_owned()])
                .unwrap_or_default();
            let cfg = config::load_config(&cfg_args, env, root)?;
            let (_, conn) = cfg.select(Some(connection))?;
            if conn["proxy"]["type"].as_str() != Some("cloudflare-relay") {
                return Err(bad("Selected connection does not use a Cloudflare Relay."));
            }
            let relay_url = conn["proxy"]["url"]
                .as_str()
                .ok_or_else(|| bad("Cloudflare Relay URL is missing."))?;
            let auth = config::resolve_proxy_auth(&conn, env)?.ok_or_else(|| {
                NumeraError::new(
                    "missing_credentials",
                    "Cloudflare Relay auth secret is missing.",
                )
            })?;
            let health = relay::check_relay(relay_url, &auth).await?;
            Ok(json!({
                "connection": connection,
                "relay_url": relay_url,
                "health": health,
            }))
        }
        _ => Err(bad("Use cloudflare-relay deploy, set-domain, or check.")),
    }
}
