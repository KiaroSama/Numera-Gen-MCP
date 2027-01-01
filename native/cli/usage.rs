//! CLI entry for `Numera-Gen usage` (spend summary, provider balances, and budget caps).
use crate::{
    config::{self, Environment},
    error::{NumeraError, Result},
    jobs::Store,
    router::usage,
    runtime_paths::RuntimePaths,
};
use std::{collections::HashMap, path::Path};

fn parse_opt_usd(value: &str, flag: &str) -> Result<Option<f64>> {
    if value.eq_ignore_ascii_case("none")
        || value.eq_ignore_ascii_case("off")
        || value.eq_ignore_ascii_case("clear")
    {
        return Ok(None);
    }
    let parsed = value.parse::<f64>().map_err(|_| {
        NumeraError::new(
            "invalid_input",
            &format!("{flag} requires a positive USD number or 'none'."),
        )
    })?;
    if !parsed.is_finite() || parsed <= 0.0 || parsed > 1_000_000.0 {
        return Err(NumeraError::new(
            "invalid_input",
            &format!("{flag} must be between 0 and 1,000,000."),
        ));
    }
    Ok(Some(parsed))
}

pub async fn run(
    args: &[String],
    root: &Path,
    env: &HashMap<String, String>,
    runtime: &RuntimePaths,
) -> Result<String> {
    let mut show_balance = false;
    let mut set_daily: Option<Option<f64>> = None;
    let mut set_monthly: Option<Option<f64>> = None;
    let mut set_enforce: Option<bool> = None;
    let mut passthrough = Vec::new();
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--balance" => show_balance = true,
            "--set-daily" => {
                idx += 1;
                let raw = args.get(idx).ok_or_else(|| {
                    NumeraError::new("invalid_input", "--set-daily requires a value.")
                })?;
                set_daily = Some(parse_opt_usd(raw, "--set-daily")?);
            }
            "--set-monthly" => {
                idx += 1;
                let raw = args.get(idx).ok_or_else(|| {
                    NumeraError::new("invalid_input", "--set-monthly requires a value.")
                })?;
                set_monthly = Some(parse_opt_usd(raw, "--set-monthly")?);
            }
            "--enforce" => {
                idx += 1;
                let raw = args.get(idx).ok_or_else(|| {
                    NumeraError::new("invalid_input", "--enforce requires true or false.")
                })?;
                set_enforce = Some(match raw.as_str() {
                    "true" | "1" | "yes" | "on" => true,
                    "false" | "0" | "no" | "off" => false,
                    _ => {
                        return Err(NumeraError::new(
                            "invalid_input",
                            "--enforce requires true or false.",
                        ));
                    }
                });
            }
            "--config" => {
                passthrough.push(args[idx].clone());
                idx += 1;
                if let Some(val) = args.get(idx) {
                    passthrough.push(val.clone());
                }
            }
            other if other.starts_with("--config=") => passthrough.push(other.to_owned()),
            other => {
                return Err(NumeraError::new(
                    "invalid_input",
                    &format!("Unknown usage flag: {other}"),
                ));
            }
        }
        idx += 1;
    }

    let config = config::load_config(&passthrough, env, root)?;
    if set_daily.is_some() || set_monthly.is_some() || set_enforce.is_some() {
        if !config::managed::is_managed(&config, &runtime.root) {
            return Err(NumeraError::new(
                "permission_denied",
                "Open the managed router to change its spending caps.",
            ));
        }
        let cur = &config.value["budget"];
        let daily = set_daily.unwrap_or_else(|| cur["dailyLimitUsd"].as_f64());
        let monthly = set_monthly.unwrap_or_else(|| cur["monthlyLimitUsd"].as_f64());
        let enforce = set_enforce.unwrap_or_else(|| cur["enforce"].as_bool().unwrap_or(false));
        let saved = usage::save_budget(&runtime.root, daily, monthly, enforce)?;
        return serde_json::to_string_pretty(&saved).map_err(|_| NumeraError::runtime());
    }

    let state_dir = config.value["stateDir"]
        .as_str()
        .ok_or_else(NumeraError::runtime)?;
    let store = Store::open(Path::new(state_dir))?;
    let summary = usage::summarize_usage(&store, &config.value)?;
    let mut output = serde_json::to_value(&summary).map_err(|_| NumeraError::runtime())?;
    if show_balance {
        let env_obj = Environment::from(env.clone());
        let balances = usage::fetch_provider_balances(&config, &env_obj, runtime).await;
        output["balances"] = serde_json::to_value(&balances).map_err(|_| NumeraError::runtime())?;
    }
    serde_json::to_string_pretty(&output).map_err(|_| NumeraError::runtime())
}
